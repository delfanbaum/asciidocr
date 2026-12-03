use std::collections::{HashMap, HashSet};
use std::{fs, path::PathBuf};

use docx_rs::{
    AlignmentType, BookmarkEnd, BookmarkStart, BreakType, DocumentChild, Docx, Footnote, Header,
    Hyperlink, HyperlinkData, HyperlinkType, Indent, IndentLevel, LineSpacing, LineSpacingType,
    Numbering, NumberingId, PageMargin, PageNum, Paragraph, ParagraphChild, Pic, Run, RunChild,
    SpecialIndentType, Style, Styles, Table, TableBorder, TableBorderPosition, TableBorders,
    TableCell, TableCellContent, TableCellMargins, TableChild, TableRow, TableRowChild, Text,
    VertAlignType, WidthType,
};
use once_cell::sync::Lazy;
use regex::Regex;

use crate::backends::html::without_footnotes;
use crate::graph::{
    blocks::{
        Block, BlockMacro, BlockMacroName, BreakVariant, LeafBlock, LeafBlockName, ParentBlock,
        ParentBlockName, Section,
    },
    inlines::{Inline, InlineRef, InlineRefVariant, InlineSpanVariant},
    lists::{DListItem, List, ListItem, ListVariant, NumeralStyle},
};

use super::numbering::{
    LEVELS, bullet_abstract_numbering, level_indent, ordered_abstract_numbering,
};
use super::picture::read_picture;
use super::styles::{DocumentStyles, font};

/// Word's standard measuring unit ("twentieths of a point") in an inch
const DXA_INCH: i32 = 1440;

/// Stands for a note's own number until the file is written (see
/// [`super::finish_footnotes`]); a character from Unicode's private use area, which no text needs
pub const FOOTNOTE_NUMBER: &str = "\u{F8FF}\u{E000}";

/// How far admonitions are indented, on each side
pub const ADMONITION_INDENT: i32 = 720;

/// The height of the text on the page, less a line for a caption
const TEXT_HEIGHT: usize = 12480;

/// The width of the text on the page: US Letter less an inch on each side
pub(super) const TEXT_WIDTH: usize = (DXA_INCH as usize * 13) / 2;

/// The narrowest a table, box or image gets, however far it is indented
const NARROWEST: usize = DXA_INCH as usize;

pub(super) fn inches(i: f32) -> u32 {
    (DXA_INCH as f32 * i) as u32
}

static RE_WHITESPACE_NEWLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"\s*\n"#).unwrap());

/// An empty document with our page setup and base styles. The running header names the author,
/// if there is one, ahead of the page number.
pub fn asciidocr_default_docx(author: Option<&str>) -> Docx {
    let mut page_number = Paragraph::new().align(AlignmentType::Right);
    if let Some(author) = author {
        page_number = page_number.add_run(Run::new().add_text(format!("{author} ")));
    }
    Docx::new()
        .add_style(DocumentStyles::normal())
        .add_style(DocumentStyles::no_spacing())
        .add_style(DocumentStyles::title())
        .add_style(DocumentStyles::footnote_text())
        .add_style(DocumentStyles::footnote_reference())
        .add_style(DocumentStyles::hyperlink())
        .add_style(DocumentStyles::contact())
        .add_style(DocumentStyles::byline())
        // Right-justify the page number rather than placing it in a right-aligned text frame:
        // Word honors the frame, but LibreOffice ignores its alignment and puts the number on
        // the left.
        .header(Header::new().add_paragraph(page_number.add_page_num(PageNum::new())))
        .page_size(inches(8.5), inches(11.0))
        .page_margin(page_margins())
}

/// One-inch margins
pub(super) fn page_margins() -> PageMargin {
    PageMargin::new()
        .top(DXA_INCH)
        .left(DXA_INCH)
        .right(DXA_INCH)
        .bottom(DXA_INCH)
        .header(720)
        .footer(720)
}

/// Why a graph couldn't be written as DOCX
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum DocxRenderError {
    /// Reading or writing a file failed
    #[error(transparent)]
    FileError(#[from] std::io::Error),
    /// An image couldn't be read, or isn't in a format the backend reads (BMP, GIF, JPEG, PNG
    /// or TIFF); holds its path and the reason
    #[error("Docx error: unable to read image {0:?}: {1}")]
    ImageError(String, std::io::Error),
    /// A table's column count isn't a number
    #[error("Docx error: Invalid column designation")]
    ColumnError,
    /// The DOCX file (a zip archive) couldn't be written
    #[error("Docx error: error writing file")]
    ZipFileError,
    /// The graph has a block the DOCX backend can't render
    #[error("Docx error: {0} blocks are not supported")]
    UnsupportedBlock(String),
}

/// Where a link goes
#[derive(Clone)]
enum LinkTarget {
    /// a URL (or another file)
    Address(String),
    /// a bookmark in this document
    Bookmark(String),
}

/// A piece of a paragraph
enum Piece {
    Run(Box<Run>),
    Link(LinkTarget, Vec<Run>),
}

impl Piece {
    fn run(run: Run) -> Self {
        Piece::Run(Box::new(run))
    }

    fn runs(&self) -> &[Run] {
        match self {
            Piece::Run(run) => std::slice::from_ref(run),
            Piece::Link(_, runs) => runs,
        }
    }

    fn into_runs(self) -> Vec<Run> {
        match self {
            Piece::Run(run) => vec![*run],
            Piece::Link(_, runs) => runs,
        }
    }
}

/// Splits a poem's text into its lines. A link that runs over a line break becomes a link on each
/// line.
fn split_into_lines(pieces: Vec<Piece>) -> Vec<Vec<Piece>> {
    fn starts_a_line(run: &mut Run) -> bool {
        let starts = matches!(run.children.first(), Some(RunChild::Break(_)));
        if starts {
            run.children.remove(0);
        }
        starts
    }
    let mut lines: Vec<Vec<Piece>> = vec![];
    let mut line: Vec<Piece> = vec![];
    for piece in pieces {
        match piece {
            Piece::Run(mut run) => {
                if starts_a_line(&mut run) {
                    lines.push(std::mem::take(&mut line));
                }
                line.push(Piece::Run(run));
            }
            Piece::Link(target, runs) => {
                let mut part = vec![];
                for mut run in runs {
                    if starts_a_line(&mut run) {
                        if !part.is_empty() {
                            line.push(Piece::Link(target.clone(), std::mem::take(&mut part)));
                        }
                        lines.push(std::mem::take(&mut line));
                    }
                    part.push(run);
                }
                line.push(Piece::Link(target, part));
            }
        }
    }
    lines.push(line);
    lines
}

/// The block's ID: the one it was given, or the one generated for a section
fn target_id(block: &Block) -> Option<String> {
    block.section_id().or_else(|| block.id())
}

/// The paragraph that something starts with: itself, or a table's first
fn first_paragraph(child: &mut DocumentChild) -> Option<&mut Paragraph> {
    match child {
        DocumentChild::Paragraph(para) => Some(para),
        DocumentChild::Table(table) => {
            let TableChild::TableRow(row) = table.rows.first_mut()?;
            let TableRowChild::TableCell(cell) = row.cells.first_mut()?;
            cell.children.iter_mut().find_map(|content| match content {
                TableCellContent::Paragraph(para) => Some(&mut **para),
                _ => None,
            })
        }
        _ => None,
    }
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

    /// Notes what the document's cross references can jump to: call this with its blocks before
    /// writing them
    pub fn set_cross_reference_targets(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.targets.extend(target_id(block));
            self.set_cross_reference_targets(block.child_blocks());
        }
    }

    /// The name of the bookmark for an ID. (An ID itself may not be a name Word allows.)
    fn bookmark_name(&mut self, id: &str) -> (usize, String) {
        let next = self.bookmarks.len();
        let number = *self.bookmarks.entry(id.to_string()).or_insert(next);
        (number, format!("ref{number}"))
    }

    /// Puts the bookmark for an ID at the start of what has been written since `start`. If
    /// that is nothing, the bookmark waits for what comes next.
    fn place_bookmark(&mut self, docx: &mut Docx, start: usize, id: Option<String>) {
        if let Some(id) = id
            && !self.bookmarked.contains(&id)
            && !self.waiting_bookmarks.contains(&id)
        {
            self.waiting_bookmarks.push(id);
        }
        if self.waiting_bookmarks.is_empty() {
            return;
        }
        if let Some(para) = docx
            .document
            .children
            .iter_mut()
            .skip(start)
            .find_map(first_paragraph)
        {
            self.add_waiting_bookmarks(para);
        }
    }

    fn add_waiting_bookmarks(&mut self, para: &mut Paragraph) {
        for id in std::mem::take(&mut self.waiting_bookmarks) {
            let (number, name) = self.bookmark_name(&id);
            para.children.splice(
                0..0,
                [
                    ParagraphChild::BookmarkStart(BookmarkStart::new(number, name)),
                    ParagraphChild::BookmarkEnd(BookmarkEnd::new(number)),
                ],
            );
            self.bookmarked.insert(id);
        }
    }

    /// Finishes the document, once all its blocks are written: bookmarks still waiting go at
    /// its end
    pub fn finish(&mut self, docx: &mut Docx) {
        if self.waiting_bookmarks.is_empty() {
            return;
        }
        match docx.document.children.last_mut() {
            Some(DocumentChild::Paragraph(para)) => self.add_waiting_bookmarks(para),
            _ => {
                let mut para = Paragraph::new();
                self.add_waiting_bookmarks(&mut para);
                *docx = std::mem::take(docx).add_paragraph(para);
            }
        }
    }

    /// Puts pieces of text at the end of a paragraph
    fn add_pieces(&mut self, para: Paragraph, pieces: Vec<Piece>) -> Paragraph {
        pieces.into_iter().fold(para, |para, piece| match piece {
            Piece::Run(run) => para.add_run(*run),
            Piece::Link(target, runs) => {
                let link = match target {
                    LinkTarget::Address(address) => {
                        self.link_count += 1;
                        let mut link = Hyperlink::new(address, HyperlinkType::External);
                        if let HyperlinkData::External { rid, .. } = &mut link.link {
                            *rid = format!("rIdLink{}", self.link_count);
                        }
                        link
                    }
                    LinkTarget::Bookmark(name) => Hyperlink::new(name, HyperlinkType::Anchor),
                };
                para.add_hyperlink(runs.into_iter().fold(link, Hyperlink::add_run))
            }
        })
    }

    /// A page break goes on the paragraph that follows it, which a table doesn't have, so one
    /// that is waiting gets a paragraph of its own, as small as can be, ahead of the table
    fn break_page_before_table(&mut self, docx: Docx) -> Docx {
        if !std::mem::take(&mut self.page_break_before) {
            return docx;
        }
        let spacing = LineSpacing::new()
            .line_rule(LineSpacingType::Exact)
            .line(20)
            .after(0);
        docx.add_paragraph(
            Paragraph::new()
                .style(&DocumentStyles::NoSpacing.style_id())
                .line_spacing(spacing)
                .page_break_before(true),
        )
    }

    fn add_paragraph(&mut self, docx: Docx, mut para: Paragraph) -> Result<Docx, DocxRenderError> {
        if self.page_break_before {
            para = para.page_break_before(true);
            self.page_break_before = false;
        }

        // set current style
        para = para.style(&self.current_style.style_id());

        Ok(docx.add_paragraph(para))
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
    fn update(
        docx: &mut Docx,
        step: impl FnOnce(Docx) -> Result<Docx, DocxRenderError>,
    ) -> Result<(), DocxRenderError> {
        *docx = step(std::mem::take(docx))?;
        Ok(())
    }

    /// List items have no space between them, so in an admonition, whose paragraphs are set
    /// apart by space, the outermost list gets some after its last line
    fn space_after_list(&self, docx: &mut Docx) {
        if self.in_admonition
            && self.list_depth == 0
            && let Some(DocumentChild::Paragraph(para)) = docx.document.children.last_mut()
        {
            para.property.line_spacing = Some(LineSpacing::new().line(240).after(240));
        }
    }

    /// Writes a block. Lists nest as deeply as their author likes, so the document goes down
    /// through them by reference: a `Docx` is a large value, and (in a debug build) passing it by
    /// value through each level of a deeply nested list overflows a small stack.
    fn write_block(&mut self, docx: &mut Docx, block: &Block) -> Result<(), DocxRenderError> {
        let start = docx.document.children.len();
        self.write_block_content(docx, block)?;
        self.place_bookmark(docx, start, target_id(block));
        Ok(())
    }

    fn write_block_content(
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

    /// Each list gets its own numbering, so that an ordered list starts at 1, and its items are
    /// numbered at the list's depth
    fn add_list(&mut self, docx: &mut Docx, list: &List) -> Result<(), DocxRenderError> {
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

    fn add_list_item(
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
    fn list_level(&self) -> usize {
        self.list_depth.min(LEVELS - 1)
    }

    /// Writes a block attached to a list item, indented to the item's text: a list nests one
    /// level deeper, a paragraph continues the item, and any other block looks as it does
    /// elsewhere
    fn add_block_to_list_item(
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
    fn add_indented_block(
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

    fn add_dlist_item(&mut self, docx: &mut Docx, item: &DListItem) -> Result<(), DocxRenderError> {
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

    fn add_leaf_block(&mut self, docx: Docx, block: &LeafBlock) -> Result<Docx, DocxRenderError> {
        let style = match block.name {
            LeafBlockName::Verse => DocumentStyles::Verse,
            LeafBlockName::Listing | LeafBlockName::Literal => DocumentStyles::Monospace,
            // anything else takes the style of what it's in
            _ => {
                let para = self.add_leaf_inlines(Paragraph::new(), block);
                return self.add_paragraph(docx, para);
            }
        };
        // (a poem's title is part of its heading)
        let docx = if block.name == LeafBlockName::Verse {
            docx
        } else {
            self.add_title(docx, &block.title, None)?
        };
        self.in_style(docx, style, |writer, mut docx| {
            if block.name == LeafBlockName::Verse {
                docx = writer.add_verse_heading(docx, block)?;
                return writer.add_verse_lines(docx, block);
            }
            let para = writer.add_leaf_inlines(Paragraph::new(), block);
            writer.add_paragraph(docx, para)
        })
    }

    /// Writes a poem's title and author above it: the block title, or else the citation title,
    /// then the author in parentheses (followed by the citation title, if both titles are there)
    fn add_verse_heading(
        &mut self,
        docx: Docx,
        block: &LeafBlock,
    ) -> Result<Docx, DocxRenderError> {
        let attribute = |name: &str| {
            block
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.attributes.get(name))
                .filter(|value| !value.is_empty())
                .cloned()
        };
        let author = attribute("attribution");
        let mut citation = attribute("citation");

        let mut para = Paragraph::new();
        let mut has_title = true;
        if !block.title.is_empty() {
            for inline in block.title.iter() {
                let pieces = self.pieces_from_inline(inline, &[&InlineSpanVariant::Strong]);
                para = self.add_pieces(para, pieces);
            }
        } else if let Some(title) = citation.take() {
            para = para.add_run(Run::new().add_text(title).bold());
        } else {
            has_title = false;
        }

        let credits: Vec<String> = author.into_iter().chain(citation).collect();
        if !credits.is_empty() {
            let space = if has_title { " " } else { "" };
            let credits = format!("{space}({})", credits.join(", "));
            para = para.add_run(Run::new().add_text(credits).italic());
        } else if !has_title {
            return Ok(docx);
        }
        // the heading stays on the poem's page
        self.add_paragraph(docx, para.keep_next(true))
    }

    /// Writes each line of a poem as a paragraph, so that a long one wraps with a hanging indent.
    /// A blank line, an empty paragraph, ends a stanza; a stanza's lines are kept on one page.
    fn add_verse_lines(
        &mut self,
        mut docx: Docx,
        block: &LeafBlock,
    ) -> Result<Docx, DocxRenderError> {
        let lines = split_into_lines(self.verbatim_pieces(block));
        let blank: Vec<bool> = lines
            .iter()
            .map(|line| {
                line.iter().flat_map(Piece::runs).all(|run| {
                    run.children.iter().all(|child| match child {
                        RunChild::Text(text) => *text == Text::new(""),
                        _ => false,
                    })
                })
            })
            .collect();
        for (i, pieces) in lines.into_iter().enumerate() {
            let stanza_goes_on = !blank[i] && blank.get(i + 1) == Some(&false);
            let mut para = self.add_pieces(Paragraph::new(), pieces);
            if stanza_goes_on {
                para = para.keep_next(true);
            }
            docx = self.add_paragraph(docx, para)?;
        }
        // an empty line, so that what follows doesn't sit against the poem
        self.add_paragraph(docx, Paragraph::new())
    }

    /// The text of a verbatim block, with its line breaks
    fn verbatim_pieces(&mut self, block: &LeafBlock) -> Vec<Piece> {
        let mut inlines = block.inlines();
        // the newlines next to the delimiters aren't part of the text
        if let Some(Inline::InlineLiteral(first)) = inlines.first_mut()
            && first.value().starts_with('\n')
        {
            first.remove_first_character();
        }
        if let Some(Inline::InlineLiteral(last)) = inlines.last_mut()
            && last.value().ends_with('\n')
        {
            last.remove_from_end(1);
        }
        // a line break that ended the text before this isn't one of its own
        self.line_break_before = false;
        self.verbatim = true;
        let runs = inlines
            .iter()
            .flat_map(|inline| self.pieces_from_inline(inline, &[]))
            .collect();
        self.verbatim = false;
        self.line_break_before = false;
        runs
    }

    /// Adds a leaf block's text to a paragraph, keeping its lines if it's verbatim
    fn add_leaf_inlines(&mut self, para: Paragraph, block: &LeafBlock) -> Paragraph {
        if !matches!(
            block.name,
            LeafBlockName::Verse | LeafBlockName::Listing | LeafBlockName::Literal
        ) {
            return self.add_inlines_to_para(para, block.inlines());
        }
        let pieces = self.verbatim_pieces(block);
        self.add_pieces(para, pieces)
    }

    fn add_section(&mut self, mut docx: Docx, section: &Section) -> Result<Docx, DocxRenderError> {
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
    fn add_title(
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

    /// Writes an admonition, whose first line starts with its label
    fn add_admonition(
        &mut self,
        docx: Docx,
        parent: &ParentBlock,
    ) -> Result<Docx, DocxRenderError> {
        // the content of a delimited admonition is wrapped in an example block
        let (mut title, mut blocks) = (&parent.title, &parent.blocks[..]);
        if let [Block::ParentBlock(wrapper)] = blocks
            && wrapper.name == ParentBlockName::Example
        {
            if title.is_empty() {
                title = &wrapper.title;
            }
            blocks = &wrapper.blocks;
        }
        let label = parent
            .variant
            .as_ref()
            .map_or_else(String::new, |variant| variant.to_string().to_uppercase());

        let start = docx.document.children.len();
        let surrounding = std::mem::replace(&mut self.in_admonition, true);
        let mut docx =
            self.in_style(docx, DocumentStyles::AdmonitionText, |writer, mut docx| {
                let mut para =
                    Paragraph::new().add_run(Run::new().add_text(format!("{label}:")).bold());
                // the label shares its line with the title, or else with the first paragraph
                let mut merged_id = None;
                let first_line = if !title.is_empty() {
                    Some(title.clone())
                } else if let Some((Block::LeafBlock(first), rest)) = blocks.split_first()
                    && first.name == LeafBlockName::Paragraph
                {
                    blocks = rest;
                    merged_id = first
                        .metadata
                        .as_ref()
                        .and_then(|metadata| metadata.attributes.get("id").cloned());
                    Some(first.inlines())
                } else {
                    None
                };
                para = match first_line {
                    Some(inlines) => {
                        writer.add_inlines_to_para(para.add_run(Run::new().add_text(" ")), inlines)
                    }
                    None => para.keep_next(true),
                };
                let label_start = docx.document.children.len();
                docx = writer.add_paragraph(docx, para)?;
                writer.place_bookmark(&mut docx, label_start, merged_id);
                for child in blocks {
                    docx = writer.add_block_to_doc(docx, child)?
                }
                Ok(docx)
            })?;
        self.in_admonition = surrounding;

        // lists and the like have styles of their own, but are single-spaced and indented
        // with the admonition here
        for child in docx.document.children.iter_mut().skip(start) {
            if let DocumentChild::Paragraph(para) = child {
                if para.property.line_spacing.is_none() {
                    para.property.line_spacing = Some(LineSpacing::new().line(240));
                }
                indent_with_admonition(para, &docx.styles);
            }
        }
        Ok(docx)
    }

    fn add_example(&mut self, docx: Docx, parent: &ParentBlock) -> Result<Docx, DocxRenderError> {
        let docx = self.add_title(docx, &parent.title, None)?;
        self.in_style(docx, DocumentStyles::ExampleText, |writer, mut docx| {
            for child in parent.blocks.iter() {
                docx = writer.add_block_to_doc(docx, child)?
            }
            Ok(docx)
        })
    }

    /// Writes a sidebar as a box: a table of one cell, which can hold any kind of block
    fn add_sidebar(&mut self, docx: Docx, parent: &ParentBlock) -> Result<Docx, DocxRenderError> {
        let docx = self.break_page_before_table(docx);
        let start = docx.document.children.len();
        // a box inside an admonition is spaced as any other box is
        let surrounding = std::mem::replace(&mut self.in_admonition, false);
        // what's in the box is placed from its sides
        let indent = std::mem::take(&mut self.block_indent);
        let width = self
            .line_width
            .saturating_sub(indent as usize)
            .max(NARROWEST);
        // (the box's sides take 144 each)
        let line_width = std::mem::replace(&mut self.line_width, width - 288);
        let mut docx = self.in_style(docx, DocumentStyles::SidebarText, |writer, mut docx| {
            if !parent.title.is_empty() {
                docx = writer.in_style(docx, DocumentStyles::SidebarTitle, |writer, docx| {
                    let para = Paragraph::new().keep_next(true);
                    let para = writer.add_inlines_to_para(para, parent.title.clone());
                    writer.add_paragraph(docx, para)
                })?;
            }
            for child in parent.blocks.iter() {
                docx = writer.add_block_to_doc(docx, child)?
            }
            Ok(docx)
        })?;
        self.in_admonition = surrounding;
        self.block_indent = indent;
        self.line_width = line_width;

        // what was just written moves into the box
        let mut cell = TableCell::new().width(width, WidthType::Dxa);
        let mut ends_with_paragraph = false;
        for child in docx.document.children.split_off(start) {
            match child {
                DocumentChild::Paragraph(para) => {
                    cell = cell.add_paragraph(*para);
                    ends_with_paragraph = true;
                }
                DocumentChild::Table(table) => {
                    cell = cell.add_table(*table);
                    ends_with_paragraph = false;
                }
                other => docx.document.children.push(other),
            }
        }
        // (a cell has to end with a paragraph)
        if !ends_with_paragraph {
            cell = cell.add_paragraph(Paragraph::new());
        }
        let table = Table::new(vec![TableRow::new(vec![cell])])
            .indent(indent)
            .set_grid(vec![width])
            .set_borders(box_borders())
            // 6pt above the text and 7pt beside it; its last paragraph leaves space below
            .margins(TableCellMargins::new().margin(120, 144, 0, 144));
        Ok(docx.add_table(table).add_paragraph(space_after_table()))
    }

    fn add_quote(&mut self, docx: Docx, parent: &ParentBlock) -> Result<Docx, DocxRenderError> {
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

    fn add_table(&mut self, mut docx: Docx, table: &ParentBlock) -> Result<Docx, DocxRenderError> {
        docx = self.add_style(docx, DocumentStyles::Table.generate())?;
        docx = self.add_style(docx, DocumentStyles::TableHeader.generate())?;
        let has_header = table
            .metadata
            .as_ref()
            .is_some_and(|metadata| metadata.options.iter().any(|option| option == "header"));
        let mut cols: usize = 0;
        if let Some(ref metadata) = table.metadata
            && let Some(col_num) = metadata.attributes.get("cols")
        {
            cols = match col_num.parse() {
                Ok(c) => c,
                Err(_) => return Err(DocxRenderError::ColumnError),
            }
        }
        let mut rows: Vec<TableRow> = vec![];
        // the cells are in one list; the last row may be short
        for (row_number, row) in table.blocks.chunks(cols.max(1)).enumerate() {
            let style = if has_header && row_number == 0 {
                DocumentStyles::TableHeader
            } else {
                DocumentStyles::Table
            };
            let mut cells: Vec<TableCell> = vec![];
            for block in row {
                let mut para = Paragraph::new().style(&style.style_id());
                para = self.add_inlines_to_para(para, block.inlines());
                cells.push(TableCell::new().add_paragraph(para));
            }
            rows.push(TableRow::new(cells));
        }
        // (an empty table has nothing to write)
        if rows.is_empty() {
            return Ok(docx);
        }
        if !table.title.is_empty() {
            self.table_count += 1;
            let number = format!("Table {}. ", self.table_count);
            docx = self.in_style(docx, DocumentStyles::BlockTitle, |writer, docx| {
                let title = Paragraph::new()
                    .keep_next(true)
                    .add_run(Run::new().add_text(number));
                let title = writer.add_inlines_to_para(title, table.title.clone());
                writer.add_paragraph(docx, title)
            })?;
        }
        let mut table = Table::new(rows).set_borders(table_borders());
        if self.block_indent > 0 || self.line_width < TEXT_WIDTH {
            // (the columns share what's left of the line)
            let width = self
                .line_width
                .saturating_sub(self.block_indent as usize)
                .max(NARROWEST);
            let columns = cols.max(1);
            table = table
                .indent(self.block_indent)
                .width(width, WidthType::Dxa)
                .set_grid(vec![width / columns; columns]);
        }
        let docx = self.break_page_before_table(docx);
        Ok(docx.add_table(table).add_paragraph(space_after_table()))
    }

    fn add_block_macro(&mut self, docx: Docx, block: &BlockMacro) -> Result<Docx, DocxRenderError> {
        if !matches!(block.name, BlockMacroName::Image) {
            return Err(DocxRenderError::UnsupportedBlock(format!(
                "{:?}",
                block.name
            )));
        }
        let buf = fs::read(self.base_directory.join(&block.target))
            .map_err(|e| DocxRenderError::ImageError(block.target.clone(), e))?;
        let mut image = read_picture(buf).map_err(|e| {
            let reason = std::io::Error::new(std::io::ErrorKind::InvalidData, e);
            DocxRenderError::ImageError(block.target.clone(), reason)
        })?;
        self.picture_count += 1;
        image.id = format!("rIdImage{}", self.picture_count);
        let image = self.fit_to_page(image);
        let docx = self.in_style(docx, DocumentStyles::Figure, |writer, docx| {
            let para = Paragraph::new().add_run(Run::new().add_image(image));
            let para = if block.caption.is_empty() {
                para.line_spacing(LineSpacing::new().line(240).after(240))
            } else {
                para.keep_next(true)
            };
            writer.add_paragraph(docx, para)
        })?;
        if block.caption.is_empty() {
            return Ok(docx);
        }
        self.figure_count += 1;
        let number = format!("Figure {}. ", self.figure_count);
        self.in_style(docx, DocumentStyles::Caption, |writer, docx| {
            let para = Paragraph::new().add_run(Run::new().add_text(number));
            let para = writer.add_inlines_to_para(para, block.caption.clone());
            writer.add_paragraph(docx, para)
        })
    }

    /// Scales an image that is wider or taller than the room for it, keeping its shape
    fn fit_to_page(&self, image: Pic) -> Pic {
        let mut indent = self.block_indent;
        if self.in_admonition {
            indent += 2 * ADMONITION_INDENT;
        }
        // (image sizes are in EMUs, 635 to a twentieth of a point)
        let room = |twips: usize| twips as u64 * 635;
        let max_width = room(
            self.line_width
                .saturating_sub(indent as usize)
                .max(NARROWEST),
        );
        let max_height = room(TEXT_HEIGHT);
        let (mut width, mut height) = (u64::from(image.size.0), u64::from(image.size.1));
        if width > max_width {
            (width, height) = (max_width, height * max_width / width);
        }
        if height > max_height {
            (width, height) = (width * max_height / height, max_height);
        }
        image.size(width as u32, height as u32)
    }

    fn add_style(&self, mut docx: Docx, style: Style) -> Result<Docx, DocxRenderError> {
        if docx.styles.find_style_by_id(&style.style_id).is_none() {
            docx = docx.add_style(style)
        }
        Ok(docx)
    }

    fn set_style(&mut self, docx: Docx, style: DocumentStyles) -> Result<Docx, DocxRenderError> {
        self.current_style = style;
        self.add_style(docx, self.current_style.generate())
    }

    /// Writes something in a style of its own, then goes back to the style around it
    fn in_style(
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

    fn reset_style(&mut self) {
        self.current_style = DocumentStyles::Normal;
    }

    /// Adds inlines to a given paragraph
    pub fn add_inlines_to_para(&mut self, mut para: Paragraph, inlines: Vec<Inline>) -> Paragraph {
        for inline in inlines.iter() {
            let pieces = self.pieces_from_inline(inline, &[]);
            para = self.add_pieces(para, pieces);
        }
        // (a line break at the end doesn't reach into what is written next)
        self.line_break_before = false;
        para
    }

    /// Writes a footnote, and returns the run that refers to it
    fn footnote_run(&mut self, inlines: &[Inline]) -> Run {
        let verbatim = std::mem::replace(&mut self.verbatim, false);
        let line_break_before = std::mem::replace(&mut self.line_break_before, false);
        self.in_footnote = true;
        let para = Paragraph::new()
            .style("FootnoteText")
            .add_run(
                Run::new()
                    .style("FootnoteReference")
                    .add_text(FOOTNOTE_NUMBER),
            )
            .add_run(Run::new().add_text(" "));
        let para = self.add_inlines_to_para(para, inlines.to_vec());
        self.in_footnote = false;
        self.verbatim = verbatim;
        self.line_break_before = line_break_before;
        self.footnote_count += 1;
        let mut footnote = Footnote {
            id: self.footnote_count,
            ..Default::default()
        };
        Run::new().add_footnote_reference(footnote.add_content(para))
    }

    /// Creates runs and links from an inline. The `variants` slice holds the spans enclosing this inline;
    /// each recursion gets its own extended copy, so a span's formatting never leaks into the
    /// siblings that follow it.
    fn pieces_from_inline<'a>(
        &mut self,
        inline: &'a Inline,
        variants: &[&'a InlineSpanVariant],
    ) -> Vec<Piece> {
        match inline {
            Inline::InlineLiteral(lit) => {
                let mut literal_text = lit.value_or_refd_char();
                if self.line_break_before {
                    // (in verbatim text, the spaces that start a line are kept)
                    literal_text = if self.verbatim {
                        literal_text.trim_start_matches('\n').into()
                    } else {
                        literal_text.trim_start().into()
                    };
                    self.line_break_before = false;
                }
                if self.verbatim {
                    literal_text
                        .split('\n')
                        .enumerate()
                        .map(|(i, line)| {
                            let run = styled_run(line, variants);
                            Piece::run(match i {
                                0 => run,
                                _ => break_before(run),
                            })
                        })
                        .collect()
                } else {
                    let text = RE_WHITESPACE_NEWLINE.replace_all(&literal_text, " ");
                    vec![Piece::run(styled_run(&text, variants))]
                }
            }
            Inline::InlineSpan(span) => {
                // (a footnote inside a footnote stays in its text, as a note can't hold one)
                if matches!(span.variant, InlineSpanVariant::Footnote) && !self.in_footnote {
                    return vec![Piece::run(self.footnote_run(&span.inlines))];
                }
                let mut nested = variants.to_vec();
                nested.push(&span.variant);
                span.inlines
                    .iter()
                    .flat_map(|inline| self.pieces_from_inline(inline, &nested))
                    .collect()
            }
            Inline::InlineBreak(_) => {
                self.line_break_before = true;
                vec![Piece::run(Run::new().add_break(BreakType::TextWrapping))]
            }
            Inline::InlineRef(iref) => self.pieces_from_reference(iref, variants),
        }
    }

    /// A link or a cross reference. (Inline images aren't written yet.)
    fn pieces_from_reference<'a>(
        &mut self,
        iref: &'a InlineRef,
        variants: &[&'a InlineSpanVariant],
    ) -> Vec<Piece> {
        let is_xref = matches!(iref.variant, InlineRefVariant::Xref);
        let mut runs: Vec<Run> = if is_xref {
            // a section's title, say, whose footnotes stay where they are
            without_footnotes(&iref.inlines)
                .iter()
                .flat_map(|inline| self.pieces_from_inline(inline, variants))
                .flat_map(Piece::into_runs)
                .collect()
        } else {
            iref.inlines
                .iter()
                .flat_map(|inline| self.pieces_from_inline(inline, variants))
                .flat_map(Piece::into_runs)
                .collect()
        };
        let target = match iref.variant {
            InlineRefVariant::Link => {
                if iref.inlines.is_empty() {
                    runs = vec![styled_run(&iref.target, variants)];
                }
                // (the footnotes part can't hold addresses of its own)
                (!self.in_footnote).then(|| {
                    runs = std::mem::take(&mut runs)
                        .into_iter()
                        .map(as_link_text)
                        .collect();
                    LinkTarget::Address(iref.target.clone())
                })
            }
            InlineRefVariant::Xref => {
                let id = iref.target.trim_start_matches('#');
                if runs.is_empty() {
                    runs = vec![styled_run(&format!("[{id}]"), variants)];
                }
                self.targets
                    .contains(id)
                    .then(|| LinkTarget::Bookmark(self.bookmark_name(id).1))
            }
            _ => None,
        };
        match target {
            Some(target) => vec![Piece::Link(target, runs)],
            None => runs.into_iter().map(Piece::run).collect(),
        }
    }
}

/// An empty line, so that what follows a table doesn't sit against it
fn space_after_table() -> Paragraph {
    Paragraph::new()
        .style(&DocumentStyles::NoSpacing.style_id())
        .line_spacing(single_spacing())
}

/// Styles a run as a link's text. (A footnote's number keeps its own style.)
fn as_link_text(run: Run) -> Run {
    let is_footnote = run
        .children
        .iter()
        .any(|child| matches!(child, RunChild::FootnoteReference(_)));
    if is_footnote {
        run
    } else {
        run.style("Hyperlink")
    }
}

/// Indents a paragraph inside an admonition by the admonition's indent, on both sides
fn indent_with_admonition(para: &mut Paragraph, styles: &Styles) {
    // the admonition's own paragraphs have it from their style
    let admonition_style = DocumentStyles::AdmonitionText.style_id();
    if para.property.indent.is_none()
        && para
            .property
            .style
            .as_ref()
            .is_some_and(|style| style.val == admonition_style)
    {
        return;
    }
    shift_paragraph(para, styles, ADMONITION_INDENT, Some(ADMONITION_INDENT));
}

/// Moves a paragraph to the right of where it is (by its own indent, its list level's or its
/// style's), and sets its right indent if one is given
fn shift_paragraph(para: &mut Paragraph, styles: &Styles, by: i32, right: Option<i32>) {
    let style = para
        .property
        .style
        .as_ref()
        .and_then(|style| styles.find_style_by_id(&style.val));
    let level = para
        .property
        .numbering_property
        .as_ref()
        .and_then(|numbering| numbering.level.as_ref());
    let (left, special, end) = match (&para.property.indent, level) {
        (Some(own), _) => (own.start, own.special_indent, own.end),
        // (a paragraph's indent replaces its list level's, so that is repeated here)
        (None, Some(level)) => (
            Some(level_indent(level.val)),
            Some(SpecialIndentType::Hanging(360)),
            None,
        ),
        (None, None) => match style {
            Some(style) => style
                .paragraph_property
                .indent
                .as_ref()
                .map_or((None, None, None), |indent| {
                    (indent.start, indent.special_indent, indent.end)
                }),
            // (an image, say, which shouldn't take the body's first-line indent here)
            None => (None, Some(SpecialIndentType::FirstLine(0)), None),
        },
    };
    para.property.indent = Some(Indent::new(
        Some(left.unwrap_or(0) + by),
        special,
        right.or(end),
        None,
    ));
}

/// 1pt black lines around a table and between its cells
fn table_borders() -> TableBorders {
    [TableBorderPosition::InsideH, TableBorderPosition::InsideV]
        .into_iter()
        .fold(box_borders(), |borders, position| {
            borders.set(TableBorder::new(position).size(8))
        })
}

/// A 1pt black line around a table of one cell
fn box_borders() -> TableBorders {
    [
        TableBorderPosition::Top,
        TableBorderPosition::Left,
        TableBorderPosition::Bottom,
        TableBorderPosition::Right,
    ]
    .into_iter()
    // (border widths are in eighths of a point)
    .fold(TableBorders::new(), |borders, position| {
        borders.set(TableBorder::new(position).size(8))
    })
}

/// Single line spacing, with nothing added after the paragraph
fn single_spacing() -> LineSpacing {
    LineSpacing::new().line(240).after(0)
}

/// Puts a line break ahead of a run's text
fn break_before(mut run: Run) -> Run {
    let text = std::mem::take(&mut run.children);
    run = run.add_break(BreakType::TextWrapping);
    run.children.extend(text);
    run
}

/// Builds a run of text with the formatting of every enclosing span applied together.
fn styled_run(text: &str, variants: &[&InlineSpanVariant]) -> Run {
    let mut run = Run::new().add_text(text);
    for variant in variants {
        run = match variant {
            InlineSpanVariant::Strong => run.bold(),
            InlineSpanVariant::Emphasis => run.italic(),
            InlineSpanVariant::Code => run.fonts(font("Courier New")),
            InlineSpanVariant::Mark => run.highlight("yellow"),
            InlineSpanVariant::Subscript => {
                run.run_property = run.run_property.vert_align(VertAlignType::SubScript);
                run
            }
            InlineSpanVariant::Superscript => {
                run.run_property = run.run_property.vert_align(VertAlignType::SuperScript);
                run
            }
            // (only a footnote within a footnote gets here, and it is plain text)
            InlineSpanVariant::Footnote => run,
        };
    }
    run
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::blocks::BlockMacro;

    #[test]
    fn unsupported_block_macros_are_an_error() {
        let block = BlockMacro::new(BlockMacroName::Toc, String::new(), None, vec![]);
        let result = DocxWriter::new().add_block_macro(Docx::new(), &block);
        assert!(matches!(result, Err(DocxRenderError::UnsupportedBlock(_))));
    }
}
