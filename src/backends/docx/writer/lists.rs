//! Writes lists, description lists and the blocks attached to their items

use super::verse::is_verbatim;
use super::{Context, append, target_id};
use crate::backends::docx::numbering::LEVEL_STEP;
use crate::graph::inlines::Inline;
use docx_rs::{DocumentChild, Docx, IndentLevel, LineSpacing, Numbering, NumberingId, Paragraph};

use crate::errors::DocxRenderError;
use crate::graph::{
    blocks::{Block, ParentBlockName},
    lists::{DListItem, List, ListItem, ListVariant, NumeralStyle},
};

use crate::backends::docx::numbering::{
    BULLETS, CHECKBOXES, LEVELS, bullet_abstract_numbering, level_indent,
    ordered_abstract_numbering,
};
use crate::backends::docx::styles::DocumentStyles;

use super::indent::*;
use super::*;

impl DocxWriter {
    /// Writes a list or a description list under its title; what follows is styled as the
    /// block around the list is
    pub(super) fn in_list(
        &mut self,
        docx: &mut Docx,
        title: &[Inline],
        write: impl FnOnce(&mut Self, &mut Docx) -> Result<(), DocxRenderError>,
    ) -> Result<(), DocxRenderError> {
        self.with_context(
            |_| {},
            |writer| {
                writer.add_title(docx, title, None)?;
                write(writer, docx)
            },
        )?;
        self.space_after_list(docx);
        Ok(())
    }

    /// Each list gets its own numbering, so that an ordered list starts at its own number, and its
    /// items are numbered at the list's depth. Word can't count down, so in a reversed list each
    /// item has a numbering that starts at the item's number
    pub(super) fn add_list(&mut self, docx: &mut Docx, list: &List) -> Result<(), DocxRenderError> {
        let numbering = self.next_numbering_id;
        self.next_numbering_id += 1;
        let abstract_numbering = match list.variant {
            ListVariant::Ordered | ListVariant::Callout => {
                define_ordered_numbering(docx, list, numbering, 0);
                numbering
            }
            ListVariant::Unordered => match self.bullet_numbering {
                Some(id) => id,
                None => {
                    let definition = bullet_abstract_numbering(numbering, BULLETS);
                    append(docx, |docx| docx.add_abstract_numbering(definition));
                    self.bullet_numbering = Some(numbering);
                    numbering
                }
            },
        };
        append(docx, |docx| {
            docx.add_numbering(Numbering::new(numbering, abstract_numbering))
        });

        // (a nested list, written among these items, puts the numbering back when it ends)
        self.context.numbering = numbering;
        for (index, item) in list.items.iter().enumerate() {
            if index > 0 && list.variant == ListVariant::Ordered && list.is_reversed() {
                let numbering = self.next_numbering_id;
                self.next_numbering_id += 1;
                define_ordered_numbering(docx, list, numbering, index);
                append(docx, |docx| {
                    docx.add_numbering(Numbering::new(numbering, numbering))
                });
                self.context.numbering = numbering;
            }
            match (item, &list.variant) {
                (Block::ListItem(item), ListVariant::Unordered) => {
                    self.context.numbering = match item.checked() {
                        Some(checked) => self.checkbox_numbering(docx, checked),
                        None => numbering,
                    };
                    self.add_list_item(docx, item, DocumentStyles::ListParagraph)?
                }
                (Block::ListItem(item), _) => {
                    self.add_list_item(docx, item, DocumentStyles::OrderedListParagraph(numbering))?
                }
                _ => self.write_block(docx, item)?,
            }
        }
        Ok(())
    }

    /// The numbering that has a checkbox for a bullet, which is defined when it's first needed
    fn checkbox_numbering(&mut self, docx: &mut Docx, checked: bool) -> usize {
        let kind = usize::from(checked);
        if let Some(id) = self.checkbox_numbering[kind] {
            return id;
        }
        let id = self.next_numbering_id;
        self.next_numbering_id += 1;
        let definition = bullet_abstract_numbering(id, [CHECKBOXES[kind]; 3]);
        append(docx, |docx| {
            docx.add_abstract_numbering(definition)
                .add_numbering(Numbering::new(id, id))
        });
        self.checkbox_numbering[kind] = Some(id);
        id
    }

    pub(super) fn add_list_item(
        &mut self,
        docx: &mut Docx,
        item: &ListItem,
        style: DocumentStyles,
    ) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        // the style is set for each item, since the blocks of the item before may have changed
        // it
        self.set_style(docx, style);
        let para = Paragraph::new().numbering(
            NumberingId::new(self.context.numbering),
            IndentLevel::new(self.list_level()),
        );
        let para = self.add_inlines_to_para(para, &item.principal());
        self.add_paragraph(docx, para);
        let id = item
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.attributes.get("id").cloned());
        self.place_bookmark(docx, start, id);
        for block in item.blocks.iter() {
            self.add_block_to_list_item(docx, block)?
        }
        Ok(())
    }

    /// The numbering level of the list being written: its depth, except that lists nested
    /// deeper than the numbering definitions go (nine levels, Word's maximum) stay at the last
    pub(super) fn list_level(&self) -> usize {
        self.context.list_depth.min(LEVELS - 1)
    }

    /// Writes a block attached to a list item, indented to the item's text: a list nests one
    /// level deeper, a paragraph continues the item, and any other block looks as it does
    /// elsewhere
    pub(super) fn add_block_to_list_item(
        &mut self,
        docx: &mut Docx,
        block: &Block,
    ) -> Result<(), DocxRenderError> {
        let indent = level_indent(self.list_level());
        let start = docx.document.children.len();
        match block {
            Block::List(_) | Block::DList(_) => self.with_context(
                |context| context.list_depth += 1,
                |writer| writer.write_block(docx, block),
            )?,
            // an open block only groups its contents
            Block::ParentBlock(parent) if parent.name == ParentBlockName::Open => {
                self.add_title(docx, &parent.title, Some(indent))?;
                for child in parent.blocks.iter() {
                    self.add_block_to_list_item(docx, child)?
                }
            }
            Block::LeafBlock(leaf) if !is_verbatim(leaf) => {
                self.add_title(docx, &leaf.title, Some(indent))?;
                self.set_style(docx, DocumentStyles::ListParagraphContinue);
                let para = self.add_leaf_inlines(indented(Paragraph::new(), indent), leaf);
                self.add_paragraph(docx, para);
            }
            _ => self.add_indented_block(docx, block, indent)?,
        }
        self.place_bookmark(docx, start, target_id(block));
        Ok(())
    }

    /// Writes a block as it would be written outside any list, then moves it all to the right
    fn add_indented_block(
        &mut self,
        docx: &mut Docx,
        block: &Block,
        indent: i32,
    ) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        let outside = |context: &mut Context| {
            context.style = DocumentStyles::Normal;
            context.list_depth = 0;
            context.block_indent += indent;
        };
        self.with_context(outside, |writer| writer.write_block(docx, block))?;

        for child in docx.document.children.iter_mut().skip(start) {
            if let DocumentChild::Paragraph(para) = child {
                shift_paragraph(para, &docx.styles, indent, None);
            }
        }
        Ok(())
    }

    pub(super) fn add_dlist_item(
        &mut self,
        docx: &mut Docx,
        item: &DListItem,
    ) -> Result<(), DocxRenderError> {
        // a nested description list (or one in a list item) is indented a level further
        let depth = self.list_level();
        let at_depth = |para: Paragraph, left: i32| match depth {
            0 => para,
            _ => indented(para, left),
        };
        // add terms, each in its own paragraph
        self.set_style(docx, DocumentStyles::DefinitionTerm);
        for term in item.terms() {
            let para = self.add_inlines_to_para(Paragraph::new(), &term);
            self.add_paragraph(docx, at_depth(para, level_indent(depth) - LEVEL_STEP));
        }

        // add principal and anything else
        self.set_style(docx, DocumentStyles::Definition);
        if !item.principal.is_empty() {
            let para = at_depth(Paragraph::new(), level_indent(depth));
            let para = self.add_inlines_to_para(para, &item.principal());
            self.add_paragraph(docx, para);
        }

        // attached blocks are indented to the definition's text, and a list past it
        for block in item.blocks.iter() {
            self.add_block_to_list_item(docx, block)?
        }
        Ok(())
    }

    /// List items have no space between them, so in an admonition, whose paragraphs are set
    /// apart by space, the outermost list gets some after its last line
    fn space_after_list(&self, docx: &mut Docx) {
        if self.context.in_admonition
            && self.context.list_depth == 0
            && let Some(DocumentChild::Paragraph(para)) = docx.document.children.last_mut()
        {
            para.property.line_spacing = Some(LineSpacing::new().line(240).after(240));
        }
    }
}

/// Defines the numbering of an ordered list, from the item at `index` on (Word has no numbers below
/// 0)
fn define_ordered_numbering(docx: &mut Docx, list: &List, id: usize, index: usize) {
    let style = list.numeral_style().unwrap_or(NumeralStyle::Arabic);
    let start = usize::try_from(list.item_number(index)).unwrap_or(0);
    let definition = ordered_abstract_numbering(id, style, start);
    append(docx, |docx| docx.add_abstract_numbering(definition));
}
