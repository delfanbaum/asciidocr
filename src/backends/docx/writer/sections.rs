//! Sections: headings, and the page layout of a book's parts, chapters and special sections

use docx_rs::{AlignmentType, Docx, LineSpacing, Paragraph, Run};

use crate::errors::DocxRenderError;
use crate::graph::{
    asg::{Asg, Doctype},
    blocks::{Block, Heading, Section},
    sections::SectionKind,
    substitutions::decode_references,
};

use super::super::page::TITLE_DEPTH;
use super::super::styles::DocumentStyles;
use super::DocxWriter;

/// What the shape of the whole document means for its sections
#[derive(Default, Clone, Copy)]
pub(super) struct Layout {
    /// whether the document is a book
    book: bool,
    /// whether it has parts, which take the top heading level
    parts: bool,
}

impl Layout {
    fn of(graph: &Asg) -> Self {
        let book = graph.doctype == Doctype::Book;
        let parts = book && graph.blocks.iter().any(
            |block| matches!(block, Block::Section(section) if section.kind == SectionKind::Part),
        );
        Layout { book, parts }
    }

    pub(super) fn is_book(&self) -> bool {
        self.book
    }

    /// Whether a section starts a page: in a book, a part, a chapter or a special section at
    /// either of their levels
    fn starts_page(&self, section: &Section) -> bool {
        self.book && section.level <= 1 && section.kind != SectionKind::Section
    }

    /// The level of a section's heading style, counting from 1
    pub(super) fn heading_level(&self, level: usize) -> usize {
        if self.parts {
            level + 1
        } else {
            // (a level 0 section outside a book is out of place, but needs a real heading)
            level.max(1)
        }
    }
}

impl DocxWriter {
    /// Notes whether the document is a book, and whether it has parts: call this before
    /// writing its blocks
    pub fn set_layout(&mut self, graph: &Asg) {
        self.layout = Layout::of(graph);
    }

    pub(super) fn add_section(
        &mut self,
        docx: &mut Docx,
        section: &Section,
    ) -> Result<(), DocxRenderError> {
        if self.layout.starts_page(section) && self.has_written_blocks(docx) {
            self.page_break_before = true;
        }
        if self.is_epigraph_page(section) {
            return self.with_context(
                |context| context.in_epigraphs = true,
                |writer| writer.write_blocks(docx, &section.blocks),
            );
        }
        let title = section.title();
        if !title.is_empty() {
            // (the space above a paragraph that starts a page is dropped, in LibreOffice at
            // least, so a part's title can't be the one to start it)
            if section.kind == SectionKind::Part {
                self.add_small_paragraph(docx);
            }
            let style = DocumentStyles::Heading(self.layout.heading_level(section.level));
            self.in_style(docx, style, |writer, docx| {
                let mut para = Paragraph::new().keep_next(true);
                // a part's title has its page to itself, or shares it with the part's
                // introduction
                if section.kind == SectionKind::Part {
                    para = para
                        .align(AlignmentType::Center)
                        .line_spacing(LineSpacing::new().line(480).before(TITLE_DEPTH));
                }
                if let Some(caption) = section.caption() {
                    para = para.add_run(Run::new().add_text(decode_references(caption)));
                }
                para = writer.add_inlines_to_para(para, &title);
                writer.add_paragraph(docx, para);
                Ok(())
            })?;
        }
        self.write_blocks(docx, &section.blocks)
    }

    /// A discrete heading: a heading like a section's, with nothing under it
    pub(super) fn add_heading(
        &mut self,
        docx: &mut Docx,
        heading: &Heading,
    ) -> Result<(), DocxRenderError> {
        let title = heading.title();
        let style = DocumentStyles::Heading(self.layout.heading_level(heading.level));
        self.in_style(docx, style, |writer, docx| {
            let para = writer.add_inlines_to_para(Paragraph::new().keep_next(true), &title);
            writer.add_paragraph(docx, para);
            Ok(())
        })
    }

    /// Whether any of the document's blocks have written something, as a title, or a title
    /// page (which ends its page itself), doesn't count
    fn has_written_blocks(&self, docx: &Docx) -> bool {
        self.blocks_start
            .is_some_and(|start| docx.document.children.len() > start)
    }
}
