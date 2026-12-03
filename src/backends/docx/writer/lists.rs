//! Writes lists, description lists and the blocks attached to their items

use docx_rs::{
    DocumentChild, Docx, IndentLevel, LineSpacing, Numbering, NumberingId, Paragraph,
    SpecialIndentType,
};

use crate::errors::DocxRenderError;
use crate::graph::{
    blocks::{Block, LeafBlockName, ParentBlockName},
    lists::{DListItem, List, ListItem, ListVariant, NumeralStyle},
};

use crate::backends::docx::numbering::{
    LEVELS, bullet_abstract_numbering, level_indent, ordered_abstract_numbering,
};
use crate::backends::docx::styles::DocumentStyles;

use super::indent::*;
use super::*;

impl DocxWriter {
    /// Each list gets its own numbering, so that an ordered list starts at 1, and its items are
    /// numbered at the list's depth
    pub(super) fn add_list(&mut self, docx: &mut Docx, list: &List) -> Result<(), DocxRenderError> {
        let numbering = self.next_numbering_id;
        self.next_numbering_id += 1;
        let abstract_numbering = match list.variant {
            ListVariant::Ordered | ListVariant::Callout => {
                Self::update(docx, |d| {
                    Ok(d.add_abstract_numbering(ordered_abstract_numbering(
                        numbering,
                        NumeralStyle::from_marker(list.marker()),
                    )))
                })?;
                numbering
            }
            ListVariant::Unordered => match self.bullet_numbering {
                Some(id) => id,
                None => {
                    Self::update(docx, |d| {
                        Ok(d.add_abstract_numbering(bullet_abstract_numbering(numbering)))
                    })?;
                    self.bullet_numbering = Some(numbering);
                    numbering
                }
            },
        };
        Self::update(docx, |d| {
            Ok(d.add_numbering(Numbering::new(numbering, abstract_numbering)))
        })?;

        // a nested list is written in the middle of its parent's items
        let parent_numbering = std::mem::replace(&mut self.numbering, numbering);
        for item in list.items.iter() {
            match (item, &list.variant) {
                (Block::ListItem(item), ListVariant::Unordered) => {
                    self.add_list_item(docx, item, DocumentStyles::ListParagraph)?
                }
                (Block::ListItem(item), _) => {
                    self.add_list_item(docx, item, DocumentStyles::OrderedListParagraph(numbering))?
                }
                _ => self.write_block(docx, item)?,
            }
        }
        self.numbering = parent_numbering;
        Ok(())
    }

    pub(super) fn add_list_item(
        &mut self,
        docx: &mut Docx,
        item: &ListItem,
        style: DocumentStyles,
    ) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        Self::update(docx, |d| {
            // the style is set for each item, since the blocks of the item before may have
            // changed it
            let d = self.set_style(d, style)?;
            let mut para = Paragraph::new().numbering(
                NumberingId::new(self.numbering),
                IndentLevel::new(self.list_level()),
            );
            para = self.add_inlines_to_para(para, item.principal());
            self.add_paragraph(d, para)
        })?;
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
        self.list_depth.min(LEVELS - 1)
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
            Block::List(_) | Block::DList(_) => {
                self.list_depth += 1;
                self.write_block(docx, block)?;
                self.list_depth -= 1;
            }
            // an open block only groups its contents
            Block::ParentBlock(parent) if parent.name == ParentBlockName::Open => {
                Self::update(docx, |d| self.add_title(d, &parent.title, Some(indent)))?;
                for child in parent.blocks.iter() {
                    self.add_block_to_list_item(docx, child)?
                }
            }
            Block::LeafBlock(leaf)
                if !matches!(
                    leaf.name,
                    LeafBlockName::Verse | LeafBlockName::Listing | LeafBlockName::Literal
                ) =>
            {
                Self::update(docx, |d| {
                    let d = self.add_title(d, &leaf.title, Some(indent))?;
                    let d = self.set_style(d, DocumentStyles::ListParagraphContinue)?;
                    let para = Paragraph::new().indent(
                        Some(indent),
                        Some(SpecialIndentType::FirstLine(0)),
                        None,
                        None,
                    );
                    let para = self.add_leaf_inlines(para, leaf);
                    self.add_paragraph(d, para)
                })?
            }
            _ => self.add_indented_block(docx, block, indent)?,
        }
        self.place_bookmark(docx, start, target_id(block));
        Ok(())
    }

    /// Writes a block as it would be written outside any list, then moves it all to the right
    pub(super) fn add_indented_block(
        &mut self,
        docx: &mut Docx,
        block: &Block,
        indent: i32,
    ) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        let style = std::mem::replace(&mut self.current_style, DocumentStyles::Normal);
        let list_depth = std::mem::take(&mut self.list_depth);
        let numbering = self.numbering;
        self.block_indent += indent;
        let result = self.write_block(docx, block);
        self.block_indent -= indent;
        self.numbering = numbering;
        self.list_depth = list_depth;
        self.current_style = style;
        result?;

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
        Self::update(docx, |mut d| {
            // a nested description list (or one in a list item) is indented a level further
            let depth = self.list_level();
            let indent = |para: Paragraph, left: i32| match depth {
                0 => para,
                _ => para.indent(
                    Some(left),
                    Some(SpecialIndentType::FirstLine(0)),
                    None,
                    None,
                ),
            };
            // add terms, each in its own paragraph
            d = self.set_style(d, DocumentStyles::DefinitionTerm)?;
            for term in item.terms() {
                let terms_para = self.add_inlines_to_para(Paragraph::new(), term);
                d = self.add_paragraph(d, indent(terms_para, level_indent(depth) - 720))?;
            }

            // add principal and anything else
            d = self.set_style(d, DocumentStyles::Definition)?;
            if item.principal.is_empty() {
                return Ok(d);
            }
            let mut para = indent(
                Paragraph::new().style(&self.current_style.style_id()),
                level_indent(depth),
            );
            para = self.add_inlines_to_para(para, item.principal());
            self.add_paragraph(d, para)
        })?;

        // attached blocks are indented to the definition's text, and a list past it
        for block in item.blocks.iter() {
            self.add_block_to_list_item(docx, block)?
        }
        Ok(())
    }

    /// List items have no space between them, so in an admonition, whose paragraphs are set
    /// apart by space, the outermost list gets some after its last line
    pub(super) fn space_after_list(&self, docx: &mut Docx) {
        if self.in_admonition
            && self.list_depth == 0
            && let Some(DocumentChild::Paragraph(para)) = docx.document.children.last_mut()
        {
            para.property.line_spacing = Some(LineSpacing::new().line(240).after(240));
        }
    }
}
