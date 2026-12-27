//! The table of contents, as Word's own: a `TOC` field over the heading styles, in the content
//! control Word puts its automatic tables in, so that Word offers to update it.
//!
//! The entries are written too, as links to their headings, for an application that doesn't
//! update the field. They have no page numbers, which only a word processor can know: the field
//! is marked as out of date, which asks Word to fill it in when it opens the file.

use docx_rs::{
    FieldCharType, Hyperlink, HyperlinkType, InstrText, InstrToC, Paragraph, ParagraphChild, Run,
    StructuredDataTag,
};

use crate::graph::blocks::BlockMacro;
use crate::graph::toc::{Toc, TocEntry, TocPlacement, parse_levels};

use super::inlines::Piece;
use super::*;

/// The name of the content control, until `mark_contents` in `postprocess` replaces it with
/// what says that it holds a table of contents, which docx-rs can't write
pub const CONTENTS_CONTROL: &str = "asciidocr-table-of-contents";

/// The deepest level a table of contents can have in Word
const DEEPEST: usize = 9;

impl DocxWriter {
    /// Notes the table of contents the document asks for, if any: call this before writing its
    /// blocks
    pub fn set_contents(&mut self, contents: Option<Toc>) {
        self.contents = contents;
    }

    /// Writes the table of contents if it goes ahead of the block with this number, rather than
    /// where a macro is
    pub fn write_contents_before(&mut self, docx: &mut Docx, block: usize, leading_blocks: usize) {
        let Some(contents) = &self.contents else {
            return;
        };
        let place = match contents.placement {
            TocPlacement::Header => Some(0),
            TocPlacement::Preamble if leading_blocks > 0 => Some(leading_blocks),
            _ => None,
        };
        if place != Some(block) {
            return;
        }
        let title = Run::new().add_text(decode_references(&contents.title));
        let levels = contents.levels;
        // (a chapter after it starts a page, as it does after any block)
        self.blocks_start
            .get_or_insert(docx.document.children.len());
        self.add_contents(docx, Paragraph::new().add_run(title), levels);
        // a book's text starts on a page of its own
        if self.layout.is_book() {
            self.page_break_before = true;
        }
    }

    /// Writes a `toc::[]` macro, which is nothing unless `:toc: macro` is set
    pub(super) fn add_contents_macro(&mut self, docx: &mut Docx, block: &BlockMacro) {
        let Some(contents) = &self.contents else {
            return;
        };
        if contents.placement != TocPlacement::Macro {
            return;
        }
        let attribute = |name: &str| block.metadata()?.attributes.get(name);
        let levels = attribute("levels").map_or(contents.levels, |levels| parse_levels(levels));
        let title = if block.caption.is_empty() {
            let title = attribute("title").unwrap_or(&contents.title);
            Paragraph::new().add_run(Run::new().add_text(decode_references(title)))
        } else {
            self.add_inlines_to_para(Paragraph::new(), &block.caption)
        };
        self.add_contents(docx, title, levels);
    }

    fn add_contents(&mut self, docx: &mut Docx, title: Paragraph, levels: usize) {
        let entries = match &self.contents {
            Some(contents) => contents.entries.clone(),
            None => return,
        };
        // the field goes by the levels of the heading styles, so the entries do too
        let deepest = self.layout.heading_level(levels).clamp(1, DEEPEST);
        for level in 1..=deepest {
            self.add_style(docx, DocumentStyles::Contents(level).generate());
        }
        self.add_style(docx, DocumentStyles::ContentsTitle.generate());

        let mut title = title
            .style(&DocumentStyles::ContentsTitle.style_id())
            .keep_next(true);
        if std::mem::take(&mut self.page_break_before) {
            title = title.page_break_before(true);
        }
        self.add_waiting_bookmarks(&mut title);

        let mut lines = vec![];
        self.contents_lines(&entries, deepest, &mut lines);
        let field = Run::new()
            .add_field_char(FieldCharType::Begin, true)
            .add_instr_text(InstrText::TOC(
                InstrToC::new()
                    .heading_styles_range(1, deepest)
                    .hyperlink()
                    .hide_tab_and_page_numbers_in_webview(),
            ))
            .add_field_char(FieldCharType::Separate, false);
        // the field starts in the first entry's paragraph, and ends after the last's
        if lines.is_empty() {
            lines.push(Paragraph::new().style(&DocumentStyles::Contents(1).style_id()));
        }
        let mut first = lines.remove(0);
        first
            .children
            .insert(0, ParagraphChild::Run(Box::new(field)));
        let end = Paragraph::new()
            .style(&DocumentStyles::NoSpacing.style_id())
            .add_run(Run::new().add_field_char(FieldCharType::End, false));

        let mut control = StructuredDataTag::new()
            .add_paragraph(title)
            .add_paragraph(first);
        control.property = control.property.alias(CONTENTS_CONTROL);
        control = lines
            .into_iter()
            .chain([end])
            .fold(control, StructuredDataTag::add_paragraph);
        append(docx, |docx| docx.add_structured_data_tag(control));
    }

    /// A paragraph for each entry whose heading is within the levels to list
    fn contents_lines(&mut self, entries: &[TocEntry], deepest: usize, lines: &mut Vec<Paragraph>) {
        for entry in entries {
            let level = self.layout.heading_level(entry.level);
            if level <= deepest {
                let mut runs: Vec<Run> = entry
                    .caption
                    .iter()
                    .map(|caption| Run::new().add_text(decode_references(caption)))
                    .collect();
                for inline in &entry.title {
                    let pieces = self.pieces_from_inline(inline, &[]);
                    runs.extend(pieces.into_iter().flat_map(|piece| {
                        match piece {
                            Piece::Run(run) => vec![*run],
                            // the entry is the link; one in the title is only its text
                            Piece::Link(_, runs) => runs
                                .into_iter()
                                .map(|mut run| {
                                    run.run_property.style = None;
                                    run
                                })
                                .collect(),
                        }
                    }));
                }
                self.text.after_line_break = false;
                let para = Paragraph::new().style(&DocumentStyles::Contents(level).style_id());
                lines.push(match &entry.id {
                    Some(id) => {
                        let link = Hyperlink::new(self.bookmark_name(id).1, HyperlinkType::Anchor);
                        para.add_hyperlink(runs.into_iter().fold(link, Hyperlink::add_run))
                    }
                    None => runs.into_iter().fold(para, Paragraph::add_run),
                });
            }
            self.contents_lines(&entry.entries, deepest, lines);
        }
    }
}
