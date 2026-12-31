//! The page: its size, margins and running header

use crate::graph::substitutions::decode_references;
use docx_rs::{AlignmentType, Docx, Header, PageMargin, PageNum, Paragraph, Run};

use super::styles::DocumentStyles;

/// The space between an epigraph's paragraphs, and above its attribution
pub(super) const EPIGRAPH_GAP: u32 = 120;

/// The space below an epigraph
pub(super) const EPIGRAPH_SPACE: u32 = 480;

/// Word's standard measuring unit ("twentieths of a point") in an inch
pub(super) const DXA_INCH: i32 = 1440;

/// How far admonitions are indented, on each side
pub(super) const ADMONITION_INDENT: i32 = 720;

/// How far epigraphs are indented, on each side
pub(super) const EPIGRAPH_INDENT: i32 = 1440;

/// The height of the text on the page, less a line for a caption
pub(super) const TEXT_HEIGHT: usize = 12480;

/// The width of the text on the page: US Letter less an inch on each side
pub(super) const TEXT_WIDTH: usize = (DXA_INCH as usize * 13) / 2;

/// The narrowest a table, box or image gets, however far it is indented
pub(super) const NARROWEST: usize = DXA_INCH as usize;

/// An empty document with our page setup and base styles. The running header names the author,
/// if there is one, ahead of the page number.
pub(super) fn asciidocr_default_docx(author: Option<&str>) -> Docx {
    let mut page_number = Paragraph::new().align(AlignmentType::Right);
    if let Some(author) = author {
        page_number =
            page_number.add_run(Run::new().add_text(format!("{} ", decode_references(author))));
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
        .page_size(PAGE_WIDTH, PAGE_HEIGHT)
        .page_margin(page_margins())
}

/// US Letter
pub(super) const PAGE_WIDTH: u32 = DXA_INCH as u32 * 17 / 2;
pub(super) const PAGE_HEIGHT: u32 = DXA_INCH as u32 * 11;
/// Where a title with a page of its own starts, below the top margin: about a third of the way
/// down the page
pub(super) const TITLE_DEPTH: u32 = 3840;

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
