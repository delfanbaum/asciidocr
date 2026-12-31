//! Writes leaf blocks, poems among them

use crate::graph::substitutions::decode_references;
use docx_rs::{Docx, Paragraph, Run, RunChild, Text};

use crate::errors::DocxRenderError;
use crate::graph::{
    blocks::{LeafBlock, LeafBlockName},
    inlines::InlineSpanVariant,
};

use crate::backends::docx::styles::DocumentStyles;

use super::inlines::*;
use super::*;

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
            Piece::Bookmark(..) => line.push(piece),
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

/// Whether a leaf block's text keeps its line breaks
pub(super) fn is_verbatim(block: &LeafBlock) -> bool {
    matches!(
        block.name,
        LeafBlockName::Verse | LeafBlockName::Listing | LeafBlockName::Literal
    )
}

impl DocxWriter {
    pub(super) fn add_leaf_block(
        &mut self,
        docx: &mut Docx,
        block: &LeafBlock,
    ) -> Result<(), DocxRenderError> {
        if block.name == LeafBlockName::Verse && self.is_epigraph(block.metadata.as_ref()) {
            return self.add_verse_epigraph(docx, block);
        }
        let style = match block.name {
            LeafBlockName::Verse => DocumentStyles::Verse,
            LeafBlockName::Listing | LeafBlockName::Literal => DocumentStyles::Monospace,
            // anything else takes the style of what it's in
            _ => {
                let para = self.add_leaf_inlines(Paragraph::new(), block);
                self.add_paragraph(docx, para);
                return Ok(());
            }
        };
        // (a poem's title is part of its heading)
        if block.name != LeafBlockName::Verse {
            self.add_title(docx, &block.title, None)?;
        }
        self.in_style(docx, style, |writer, docx| {
            if block.name == LeafBlockName::Verse {
                writer.add_verse_heading(docx, block);
                writer.add_verse_lines(docx, block);
                // an empty line, so that what follows doesn't sit against the poem
                writer.add_paragraph(docx, Paragraph::new());
            } else {
                let para = writer.add_leaf_inlines(Paragraph::new(), block);
                writer.add_paragraph(docx, para);
            }
            Ok(())
        })
    }

    /// Writes a poem's title and author above it: the block title, or else the citation title,
    /// then the author in parentheses (followed by the citation title, if both titles are there)
    fn add_verse_heading(&mut self, docx: &mut Docx, block: &LeafBlock) {
        let attribute = |name: &str| {
            block
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.attributes.get(name))
                .filter(|value| !value.is_empty())
                .map(|value| decode_references(value))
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
            return;
        }
        // the heading stays on the poem's page
        self.add_paragraph(docx, para.keep_next(true));
    }

    /// Writes each line of a poem as a paragraph, so that a long one wraps with a hanging indent.
    /// A blank line, an empty paragraph, ends a stanza; a stanza's lines are kept on one page.
    pub(super) fn add_verse_lines(&mut self, docx: &mut Docx, block: &LeafBlock) {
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
            self.add_paragraph(docx, para);
        }
    }
}
