//! Writes the graph's blocks into a DOCX document

mod bookmarks;
mod boxes;
mod images;
mod indent;
mod inlines;
mod lists;
mod verse;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use docx_rs::{Docx, Paragraph, Run, SpecialIndentType, Style};

use crate::errors::DocxRenderError;
use crate::graph::{
    blocks::{Block, BreakVariant, ParentBlock, ParentBlockName, Section},
    inlines::Inline,
};

use super::page::TEXT_WIDTH;
use super::styles::DocumentStyles;

pub(super) use self::inlines::FOOTNOTE_NUMBER;

/// The block's ID: the one it was given, or the one generated for a section
pub(super) fn target_id(block: &Block) -> Option<String> {
    block.section_id().or_else(|| block.id())
}

// holds some state for us
pub struct DocxWriter {
    page_break_before: bool,
    line_break_before: bool,
    /// whether the text being written keeps its line breaks (code, literal text and poems)
    verbatim: bool,
    /// whether the text being written is a footnote's
    in_footnote: bool,
    /// whether the blocks being written are an admonition's
    in_admonition: bool,
    /// how far the blocks being written are indented, as blocks attached to a list item are;
    /// tables need to know this when they're written
    block_indent: i32,
    /// the width of the text where blocks are being written: the page's, or a box's
    line_width: usize,
    /// the IDs that cross references can jump to
    targets: HashSet<String>,
    /// the number in the name of each ID's bookmark
    bookmarks: HashMap<String, usize>,
    /// IDs of blocks that wrote nothing, whose bookmarks go on what comes next
    waiting_bookmarks: Vec<String>,
    // docx-rs numbers these across all the files a process writes, so we number them ourselves
    footnote_count: usize,
    link_count: usize,
    picture_count: usize,
    /// the IDs whose bookmarks are in the document
    bookmarked: HashSet<String>,
    /// how many captioned images have been written, to number them
    figure_count: usize,
    /// how many titled tables have been written, to number them
    table_count: usize,
    /// the id for the next numbering definition (docx-rs writes a default one with id 1)
    next_numbering_id: usize,
    /// the definition all bulleted lists share, once there is one
    bullet_numbering: Option<usize>,
    /// the numbering of the list being written
    numbering: usize,
    /// how deeply the list being written is nested (0 at the top level)
    list_depth: usize,
    current_style: DocumentStyles,
    /// the directory the document's images are found from
    base_directory: PathBuf,
}

impl Default for DocxWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl DocxWriter {
    pub fn new() -> Self {
        DocxWriter {
            page_break_before: false,
            line_break_before: false,
            verbatim: false,
            in_footnote: false,
            in_admonition: false,
            block_indent: 0,
            line_width: TEXT_WIDTH,
            targets: HashSet::new(),
            bookmarks: HashMap::new(),
            waiting_bookmarks: vec![],
            footnote_count: 0,
            link_count: 0,
            picture_count: 0,
            bookmarked: HashSet::new(),
            figure_count: 0,
            table_count: 0,
            next_numbering_id: 2,
            bullet_numbering: None,
            numbering: 0,
            list_depth: 0,
            current_style: DocumentStyles::Normal,
            base_directory: PathBuf::new(),
        }
    }

    /// Finds the document's images from this directory
    pub fn set_base_directory(&mut self, directory: PathBuf) {
        self.base_directory = directory;
    }

    pub fn add_block_to_doc(
        &mut self,
        mut docx: Docx,
        block: &Block,
    ) -> Result<Docx, DocxRenderError> {
        self.write_block(&mut docx, block)?;
        Ok(docx)
    }

    /// Runs a step that takes the document by value, as docx-rs's builder methods do
    pub(super) fn update(
        docx: &mut Docx,
        step: impl FnOnce(Docx) -> Result<Docx, DocxRenderError>,
    ) -> Result<(), DocxRenderError> {
        *docx = step(std::mem::take(docx))?;
        Ok(())
    }

    /// Writes a block. Lists nest as deeply as their author likes, so the document goes down
    /// through them by reference: a `Docx` is a large value, and (in a debug build) passing it by
    /// value through each level of a deeply nested list overflows a small stack.
    pub(super) fn write_block(
        &mut self,
        docx: &mut Docx,
        block: &Block,
    ) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        self.write_block_content(docx, block)?;
        self.place_bookmark(docx, start, target_id(block));
        Ok(())
    }

    pub(super) fn write_block_content(
        &mut self,
        docx: &mut Docx,
        block: &Block,
    ) -> Result<(), DocxRenderError> {
        match block {
            Block::Section(section) => Self::update(docx, |d| self.add_section(d, section))?,
            Block::List(list) => {
                let surrounding = self.current_style.clone();
                Self::update(docx, |d| self.add_title(d, &list.title, None))?;
                self.add_list(docx, list)?;
                // what follows is styled as the block around the list is
                self.current_style = surrounding;
                self.space_after_list(docx);
            }
            Block::ListItem(item) => {
                self.add_list_item(docx, item, DocumentStyles::ListParagraph)?
            }
            Block::DList(list) => {
                let surrounding = self.current_style.clone();
                Self::update(docx, |d| self.add_title(d, &list.title, None))?;
                for item in list.items.iter() {
                    self.write_block(docx, item)?
                }
                self.current_style = surrounding;
                self.space_after_list(docx);
            }
            Block::DListItem(item) => self.add_dlist_item(docx, item)?,
            Block::Break(block) => match block.variant {
                BreakVariant::Page => {
                    self.page_break_before = true;
                }
                BreakVariant::Thematic => Self::update(docx, |d| {
                    self.in_style(d, DocumentStyles::ThematicBreak, |writer, d| {
                        writer.add_paragraph(d, Paragraph::new().add_run(Run::new().add_text("#")))
                    })
                })?,
            },
            Block::LeafBlock(block) => Self::update(docx, |d| self.add_leaf_block(d, block))?,
            Block::ParentBlock(parent) => match parent.name {
                ParentBlockName::Admonition => {
                    Self::update(docx, |d| self.add_admonition(d, parent))?
                }
                ParentBlockName::Example => Self::update(docx, |d| self.add_example(d, parent))?,
                ParentBlockName::Sidebar => Self::update(docx, |d| self.add_sidebar(d, parent))?,
                ParentBlockName::Open => {
                    Self::update(docx, |d| self.add_title(d, &parent.title, None))?;
                    for child in parent.blocks.iter() {
                        self.write_block(docx, child)?
                    }
                }
                ParentBlockName::Quote => Self::update(docx, |d| self.add_quote(d, parent))?,
                ParentBlockName::Table => Self::update(docx, |d| self.add_table(d, parent))?,
            },
            Block::BlockMacro(block) => Self::update(docx, |d| self.add_block_macro(d, block))?,
            Block::TableCell(_) => {} // handled directly in the parent block
        }
        Ok(())
    }

    pub(super) fn add_section(
        &mut self,
        mut docx: Docx,
        section: &Section,
    ) -> Result<Docx, DocxRenderError> {
        if !section.title().is_empty() {
            docx = self.set_style(docx, DocumentStyles::Heading(section.level))?;
            let mut para = Paragraph::new().keep_next(true);
            para = self.add_inlines_to_para(para, section.title());
            docx = self.add_paragraph(docx, para)?;
            // to ensure we go back
            self.reset_style();
        }

        for block in section.blocks.iter() {
            docx = self.add_block_to_doc(docx, block)?
        }
        Ok(docx)
    }

    /// Writes a block title above its block, if there is one. `indent` is for a block that is
    /// indented, such as one attached to a list item.
    pub(super) fn add_title(
        &mut self,
        docx: Docx,
        title: &[Inline],
        indent: Option<i32>,
    ) -> Result<Docx, DocxRenderError> {
        if title.is_empty() {
            return Ok(docx);
        }
        self.in_style(docx, DocumentStyles::BlockTitle, |writer, docx| {
            let mut para = Paragraph::new().keep_next(true);
            if let Some(left) = indent {
                para = para.indent(
                    Some(left),
                    Some(SpecialIndentType::FirstLine(0)),
                    None,
                    None,
                );
            }
            para = writer.add_inlines_to_para(para, title.to_vec());
            writer.add_paragraph(docx, para)
        })
    }

    pub(super) fn add_example(
        &mut self,
        docx: Docx,
        parent: &ParentBlock,
    ) -> Result<Docx, DocxRenderError> {
        let docx = self.add_title(docx, &parent.title, None)?;
        self.in_style(docx, DocumentStyles::ExampleText, |writer, mut docx| {
            for child in parent.blocks.iter() {
                docx = writer.add_block_to_doc(docx, child)?
            }
            Ok(docx)
        })
    }

    pub(super) fn add_quote(
        &mut self,
        docx: Docx,
        parent: &ParentBlock,
    ) -> Result<Docx, DocxRenderError> {
        let docx = self.add_title(docx, &parent.title, None)?;
        self.in_style(docx, DocumentStyles::Quote, |writer, mut docx| {
            for child in parent.blocks.iter() {
                docx = writer.add_block_to_doc(docx, child)?
            }
            let credits: Vec<&str> = ["attribution", "citation"]
                .into_iter()
                .filter_map(|name| parent.metadata.as_ref()?.attributes.get(name))
                .map(String::as_str)
                .filter(|credit| !credit.is_empty())
                .collect();
            if credits.is_empty() {
                return Ok(docx);
            }
            let attribution = format!("— {}", credits.join(", "));
            writer.add_paragraph(
                docx,
                Paragraph::new().add_run(Run::new().add_text(attribution)),
            )
        })
    }

    pub(super) fn add_paragraph(
        &mut self,
        docx: Docx,
        mut para: Paragraph,
    ) -> Result<Docx, DocxRenderError> {
        if self.page_break_before {
            para = para.page_break_before(true);
            self.page_break_before = false;
        }

        // set current style
        para = para.style(&self.current_style.style_id());

        Ok(docx.add_paragraph(para))
    }

    pub(super) fn add_style(&self, mut docx: Docx, style: Style) -> Result<Docx, DocxRenderError> {
        if docx.styles.find_style_by_id(&style.style_id).is_none() {
            docx = docx.add_style(style)
        }
        Ok(docx)
    }

    pub(super) fn set_style(
        &mut self,
        docx: Docx,
        style: DocumentStyles,
    ) -> Result<Docx, DocxRenderError> {
        self.current_style = style;
        self.add_style(docx, self.current_style.generate())
    }

    /// Writes something in a style of its own, then goes back to the style around it
    pub(super) fn in_style(
        &mut self,
        docx: Docx,
        style: DocumentStyles,
        write: impl FnOnce(&mut Self, Docx) -> Result<Docx, DocxRenderError>,
    ) -> Result<Docx, DocxRenderError> {
        let surrounding = std::mem::replace(&mut self.current_style, DocumentStyles::Normal);
        let docx = self.set_style(docx, style)?;
        let result = write(self, docx);
        self.current_style = surrounding;
        result
    }

    pub(super) fn reset_style(&mut self) {
        self.current_style = DocumentStyles::Normal;
    }
}
