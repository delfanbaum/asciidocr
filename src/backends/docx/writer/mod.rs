//! Writes the graph's blocks into a DOCX document

mod bookmarks;
mod boxes;
mod contents;
mod epigraphs;
mod images;
mod indent;
mod inlines;
mod lists;
mod sections;
mod verse;

use crate::graph::substitutions::decode_references;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use docx_rs::{Docx, Paragraph, Run, Style};

use crate::errors::DocxRenderError;
use crate::graph::{
    blocks::{Block, BreakVariant, ParentBlock, ParentBlockName},
    inlines::Inline,
    toc::Toc,
};

use super::page::{NARROWEST, TEXT_WIDTH};
use super::styles::DocumentStyles;

use self::indent::indented;

pub(super) use self::contents::CONTENTS_CONTROL;
pub(super) use self::inlines::FOOTNOTE_NUMBER;

/// The block's ID: the one it was given, or the one generated for a section
pub(super) fn target_id(block: &Block) -> Option<String> {
    block.section_id().or_else(|| block.id())
}

/// Where blocks are being written, and so how they're to look. A block that changes it does so
/// with [`DocxWriter::with_context`], which puts the surrounding context back afterwards.
#[derive(Clone)]
struct Context {
    /// the style of the paragraphs being written
    style: DocumentStyles,
    /// whether the blocks being written are an admonition's
    in_admonition: bool,
    /// whether the blocks being written are an epigraph's, or on a page of them
    in_epigraphs: bool,
    /// how far the blocks being written are indented, as blocks attached to a list item are;
    /// tables need to know this when they're written
    block_indent: i32,
    /// the width of the text where blocks are being written: the page's, or a box's
    line_width: usize,
    /// the numbering of the list being written
    numbering: usize,
    /// how deeply the list being written is nested (0 at the top level)
    list_depth: usize,
}

impl Default for Context {
    fn default() -> Self {
        Context {
            style: DocumentStyles::Normal,
            in_admonition: false,
            in_epigraphs: false,
            block_indent: 0,
            line_width: TEXT_WIDTH,
            numbering: 0,
            list_depth: 0,
        }
    }
}

/// The state of the text being written, which a footnote starts afresh
#[derive(Default)]
struct TextState {
    /// whether a line break was just written, so the next text starts a line
    after_line_break: bool,
    /// whether the text keeps its line breaks (code, literal text and poems)
    verbatim: bool,
    /// whether the text is a footnote's
    in_footnote: bool,
}

/// Writes blocks into a document, keeping track of what it has written
pub struct DocxWriter {
    context: Context,
    text: TextState,
    /// whether a page break is waiting for something to go ahead of
    page_break_before: bool,
    /// what the document's shape means for its sections
    layout: sections::Layout,
    /// the document's table of contents, if it has one
    contents: Option<Toc>,
    /// how much the document held before its first block was written
    blocks_start: Option<usize>,
    /// the IDs that cross references can jump to
    targets: HashSet<String>,
    /// the number in the name of each ID's bookmark
    bookmarks: HashMap<String, usize>,
    /// the IDs whose bookmarks are in the document
    bookmarked: HashSet<String>,
    /// IDs of blocks that wrote nothing, whose bookmarks go on what comes next
    waiting_bookmarks: Vec<String>,
    /// how many captioned images have been written, to number them
    figure_count: usize,
    /// how many titled tables have been written, to number them
    table_count: usize,
    // docx-rs numbers these across all the files a process writes, so we number them ourselves
    footnote_count: usize,
    link_count: usize,
    picture_count: usize,
    /// the id for the next numbering definition (docx-rs writes a default one with id 1)
    next_numbering_id: usize,
    /// the definition all bulleted lists share, once there is one
    bullet_numbering: Option<usize>,
    /// The numberings of checklist items that are to do, and done
    checkbox_numbering: [Option<usize>; 2],
    /// the directory the document's images are found from
    base_directory: PathBuf,
    /// whether to leave images out rather than read their files
    skip_images: bool,
}

impl Default for DocxWriter {
    fn default() -> Self {
        Self::new()
    }
}

/// Changes a document with one of docx-rs's builder methods, which take it by value. The
/// writer itself passes the document down by reference: lists nest as deeply as their author
/// likes, a `Docx` is a large value, and (in a debug build) passing it by value through each
/// level of a deeply nested list overflows a small stack.
fn append(docx: &mut Docx, add: impl FnOnce(Docx) -> Docx) {
    *docx = add(std::mem::take(docx));
}

impl DocxWriter {
    pub fn new() -> Self {
        DocxWriter {
            context: Context::default(),
            text: TextState::default(),
            page_break_before: false,
            layout: sections::Layout::default(),
            contents: None,
            blocks_start: None,
            targets: HashSet::new(),
            bookmarks: HashMap::new(),
            bookmarked: HashSet::new(),
            waiting_bookmarks: vec![],
            figure_count: 0,
            table_count: 0,
            footnote_count: 0,
            link_count: 0,
            picture_count: 0,
            next_numbering_id: 2,
            bullet_numbering: None,
            checkbox_numbering: [None, None],
            base_directory: PathBuf::new(),
            skip_images: false,
        }
    }

    /// Finds the document's images from this directory
    pub fn set_base_directory(&mut self, directory: PathBuf) {
        self.base_directory = directory;
    }

    /// Whether to leave images out rather than read their files
    pub fn set_skip_images(&mut self, skip: bool) {
        self.skip_images = skip;
    }

    /// Writes a block
    pub fn write_block(&mut self, docx: &mut Docx, block: &Block) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        self.blocks_start.get_or_insert(start);
        self.write_block_content(docx, block)?;
        self.place_bookmark(docx, start, target_id(block));
        Ok(())
    }

    fn write_blocks(&mut self, docx: &mut Docx, blocks: &[Block]) -> Result<(), DocxRenderError> {
        blocks
            .iter()
            .try_for_each(|block| self.write_block(docx, block))
    }

    fn write_block_content(
        &mut self,
        docx: &mut Docx,
        block: &Block,
    ) -> Result<(), DocxRenderError> {
        match block {
            Block::Section(section) => self.add_section(docx, section)?,
            Block::Heading(heading) => self.add_heading(docx, heading)?,
            Block::List(list) => self.in_list(docx, &list.title, |writer, docx| {
                writer.add_list(docx, list)
            })?,
            Block::ListItem(item) => {
                self.add_list_item(docx, item, DocumentStyles::ListParagraph)?
            }
            Block::DList(list) => self.in_list(docx, &list.title, |writer, docx| {
                writer.write_blocks(docx, &list.items)
            })?,
            Block::DListItem(item) => self.add_dlist_item(docx, item)?,
            Block::Break(block) => match block.variant {
                BreakVariant::Page => self.page_break_before = true,
                BreakVariant::Thematic => {
                    self.in_style(docx, DocumentStyles::ThematicBreak, |writer, docx| {
                        let mark = Paragraph::new().add_run(Run::new().add_text("#"));
                        writer.add_paragraph(docx, mark);
                        Ok(())
                    })?
                }
            },
            Block::LeafBlock(block) => self.add_leaf_block(docx, block)?,
            Block::ParentBlock(parent) => match parent.name {
                ParentBlockName::Admonition => self.add_admonition(docx, parent)?,
                ParentBlockName::Example => self.add_example(docx, parent)?,
                ParentBlockName::Sidebar => self.add_sidebar(docx, parent)?,
                ParentBlockName::Open => {
                    self.add_title(docx, &parent.title, None)?;
                    self.write_blocks(docx, &parent.blocks)?
                }
                ParentBlockName::Quote if self.is_epigraph(parent.metadata.as_ref()) => {
                    self.add_epigraph(docx, parent)?
                }
                ParentBlockName::Quote => self.add_quote(docx, parent)?,
                ParentBlockName::Table => self.add_table(docx, parent)?,
            },
            Block::BlockMacro(block) => self.add_block_macro(docx, block)?,
            Block::TableCell(_) => {} // handled directly in the parent block
        }
        Ok(())
    }

    /// Writes a block title above its block, if there is one. `indent` is for a block that is
    /// indented, such as one attached to a list item.
    fn add_title(
        &mut self,
        docx: &mut Docx,
        title: &[Inline],
        indent: Option<i32>,
    ) -> Result<(), DocxRenderError> {
        if title.is_empty() {
            return Ok(());
        }
        self.in_style(docx, DocumentStyles::BlockTitle, |writer, docx| {
            let mut para = Paragraph::new().keep_next(true);
            if let Some(left) = indent {
                para = indented(para, left);
            }
            para = writer.add_inlines_to_para(para, title);
            writer.add_paragraph(docx, para);
            Ok(())
        })
    }

    fn add_example(
        &mut self,
        docx: &mut Docx,
        parent: &ParentBlock,
    ) -> Result<(), DocxRenderError> {
        self.add_title(docx, &parent.title, None)?;
        self.in_style(docx, DocumentStyles::ExampleText, |writer, docx| {
            writer.write_blocks(docx, &parent.blocks)
        })
    }

    fn add_quote(&mut self, docx: &mut Docx, parent: &ParentBlock) -> Result<(), DocxRenderError> {
        self.add_title(docx, &parent.title, None)?;
        self.in_style(docx, DocumentStyles::Quote, |writer, docx| {
            writer.write_blocks(docx, &parent.blocks)?;
            let credits: Vec<&str> = ["attribution", "citation"]
                .into_iter()
                .filter_map(|name| parent.metadata.as_ref()?.attributes.get(name))
                .map(String::as_str)
                .filter(|credit| !credit.is_empty())
                .collect();
            if !credits.is_empty() {
                let attribution = format!("— {}", decode_references(&credits.join(", ")));
                let para = Paragraph::new().add_run(Run::new().add_text(attribution));
                writer.add_paragraph(docx, para);
            }
            Ok(())
        })
    }

    /// The width left on a line that starts this far in
    fn room(&self, indent: i32) -> usize {
        self.context
            .line_width
            .saturating_sub(indent as usize)
            .max(NARROWEST)
    }

    /// Adds a paragraph to the document, in the current style
    fn add_paragraph(&mut self, docx: &mut Docx, mut para: Paragraph) {
        if std::mem::take(&mut self.page_break_before) {
            para = para.page_break_before(true);
        }
        para = para.style(&self.context.style.style_id());
        append(docx, |docx| docx.add_paragraph(para));
    }

    /// Defines a style in the document, if it isn't yet
    fn add_style(&self, docx: &mut Docx, style: Style) {
        if docx.styles.find_style_by_id(&style.style_id).is_none() {
            append(docx, |docx| docx.add_style(style));
        }
    }

    /// Changes the style of what is written from here to the end of the current context
    fn set_style(&mut self, docx: &mut Docx, style: DocumentStyles) {
        self.add_style(docx, style.generate());
        self.context.style = style;
    }

    /// Writes something with the context changed, then puts back the context around it,
    /// whether or not the writing succeeds
    fn with_context<T>(
        &mut self,
        change: impl FnOnce(&mut Context),
        write: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let surrounding = self.context.clone();
        change(&mut self.context);
        let result = write(self);
        self.context = surrounding;
        result
    }

    /// Writes something in a style of its own
    fn in_style(
        &mut self,
        docx: &mut Docx,
        style: DocumentStyles,
        write: impl FnOnce(&mut Self, &mut Docx) -> Result<(), DocxRenderError>,
    ) -> Result<(), DocxRenderError> {
        self.add_style(docx, style.generate());
        self.with_context(
            |context| context.style = style,
            |writer| write(writer, docx),
        )
    }
}
