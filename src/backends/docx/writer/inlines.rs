//! Writes text: runs, links and footnotes

use super::verse::is_verbatim;
use crate::graph::inlines::without_footnotes;
use crate::graph::references::{converted_path, other_document};
use crate::graph::substitutions::decode_references;
use docx_rs::{
    BreakType, Footnote, Hyperlink, HyperlinkData, HyperlinkType, Paragraph, Run, RunChild,
    VertAlignType,
};
use once_cell::sync::Lazy;
use regex::Regex;

use crate::graph::{
    blocks::LeafBlock,
    inlines::{Inline, InlineRef, InlineRefVariant, InlineSpanVariant},
};

use crate::backends::docx::styles::font;

use super::*;

static RE_WHITESPACE_NEWLINE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"\s*\n"#).unwrap());

/// Stands for a note's own number until the file is written (see
/// `finish_footnotes` in `postprocess`); a character from Unicode's private use area, which no text needs
pub const FOOTNOTE_NUMBER: &str = "\u{F8FF}\u{E000}";

/// Where a link goes
#[derive(Clone)]
pub(super) enum LinkTarget {
    /// a URL (or another file)
    Address(String),
    /// a bookmark in this document
    Bookmark(String),
}

/// A piece of a paragraph
pub(super) enum Piece {
    Run(Box<Run>),
    Link(LinkTarget, Vec<Run>),
    /// where cross references to inline text jump to
    Bookmark(usize, String),
}

impl Piece {
    pub(super) fn run(run: Run) -> Self {
        Piece::Run(Box::new(run))
    }

    pub(super) fn runs(&self) -> &[Run] {
        match self {
            Piece::Run(run) => std::slice::from_ref(run),
            Piece::Link(_, runs) => runs,
            Piece::Bookmark(..) => &[],
        }
    }

    pub(super) fn into_runs(self) -> Vec<Run> {
        match self {
            Piece::Run(run) => vec![*run],
            Piece::Link(_, runs) => runs,
            Piece::Bookmark(..) => vec![],
        }
    }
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

/// The sizes of `[.big]` and `[.small]` text, in half points (the body's is 24)
const BIG: usize = 28;
const SMALL: usize = 20;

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

/// Stands in for small capitals, which docx-rs can't write (see `write_small_caps` in
/// `postprocess`)
fn small_caps(mut run: Run) -> Run {
    run.run_property = run.run_property.spec_vanish();
    run
}

/// Gives a run the formatting that a role on its text asks for. Roles that are Asciidoctor's
/// (`underline`, `line-through`, `big`, `small`, `yellow-background`) and `small-caps`; any
/// other is a name for a stylesheet, which there isn't one of
fn format_for_role(run: Run, role: &str) -> Run {
    match role {
        "underline" => run.underline("single"),
        "line-through" => run.strike(),
        "small-caps" => small_caps(run),
        "big" => run.size(BIG),
        "small" => run.size(SMALL),
        "yellow-background" => run.highlight("yellow"),
        _ => run,
    }
}

/// Gives all the runs of a span the formatting its roles ask for
fn format_for_roles(pieces: &mut [Piece], roles: &[String]) {
    let format = |run: &mut Run| {
        *run = roles
            .iter()
            .fold(std::mem::take(run), |run, role| format_for_role(run, role));
    };
    for piece in pieces {
        match piece {
            Piece::Run(run) => format(run),
            Piece::Link(_, runs) => runs.iter_mut().for_each(format),
            Piece::Bookmark(..) => {}
        }
    }
}

impl DocxWriter {
    /// Adds inlines to a given paragraph
    pub fn add_inlines_to_para(&mut self, mut para: Paragraph, inlines: &[Inline]) -> Paragraph {
        for inline in inlines.iter() {
            let pieces = self.pieces_from_inline(inline, &[]);
            para = self.add_pieces(para, pieces);
        }
        // (a line break at the end doesn't reach into what is written next)
        self.text.after_line_break = false;
        para
    }

    /// Puts pieces of text at the end of a paragraph
    pub(super) fn add_pieces(&mut self, para: Paragraph, pieces: Vec<Piece>) -> Paragraph {
        pieces.into_iter().fold(para, |para, piece| match piece {
            Piece::Run(run) => para.add_run(*run),
            Piece::Bookmark(number, name) => para
                .add_bookmark_start(number, name)
                .add_bookmark_end(number),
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

    /// Adds a leaf block's text to a paragraph, keeping its lines if it's verbatim
    pub(super) fn add_leaf_inlines(&mut self, para: Paragraph, block: &LeafBlock) -> Paragraph {
        if !is_verbatim(block) {
            return self.add_inlines_to_para(para, &block.inlines());
        }
        let pieces = self.verbatim_pieces(block);
        self.add_pieces(para, pieces)
    }

    /// The text of a verbatim block, with its line breaks
    pub(super) fn verbatim_pieces(&mut self, block: &LeafBlock) -> Vec<Piece> {
        self.pieces_as_written(&block.inlines())
    }

    /// Text whose line breaks and spaces are kept
    pub(super) fn pieces_as_written(&mut self, inlines: &[Inline]) -> Vec<Piece> {
        // a line break that ended the text before this isn't one of its own
        self.text.after_line_break = false;
        self.text.verbatim = true;
        let runs = inlines
            .iter()
            .flat_map(|inline| self.pieces_from_inline(inline, &[]))
            .collect();
        self.text.verbatim = false;
        self.text.after_line_break = false;
        runs
    }

    /// Writes a footnote, and returns the run that refers to it
    fn footnote_run(&mut self, inlines: &[Inline]) -> Run {
        let surrounding = std::mem::take(&mut self.text);
        self.text.in_footnote = true;
        let para = Paragraph::new()
            .style("FootnoteText")
            .add_run(
                Run::new()
                    .style("FootnoteReference")
                    .add_text(FOOTNOTE_NUMBER),
            )
            .add_run(Run::new().add_text(" "));
        let para = self.add_inlines_to_para(para, inlines);
        self.text = surrounding;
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
    pub(super) fn pieces_from_inline<'a>(
        &mut self,
        inline: &'a Inline,
        variants: &[&'a InlineSpanVariant],
    ) -> Vec<Piece> {
        match inline {
            Inline::InlineLiteral(lit) => {
                // (code shows what was written; other text has the characters that its
                // references stand for, of which the parser makes many)
                let mut literal_text = if self.text.verbatim {
                    lit.value_or_refd_char()
                } else {
                    decode_references(&lit.value())
                };
                if self.text.after_line_break {
                    // (in verbatim text, the spaces that start a line are kept)
                    literal_text = if self.text.verbatim {
                        literal_text.trim_start_matches('\n').into()
                    } else {
                        literal_text.trim_start().into()
                    };
                    self.text.after_line_break = false;
                }
                if self.text.verbatim {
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
                if matches!(span.variant, InlineSpanVariant::Footnote) && !self.text.in_footnote {
                    return vec![Piece::run(self.footnote_run(&span.inlines))];
                }
                let roles = span.metadata.as_ref().map_or(&[][..], |m| &m.roles);
                let mut nested = variants.to_vec();
                // like Asciidoctor, `#text#` with a role or an ID isn't highlighted: it is only
                // the text that they are on
                let is_plain_mark = roles.is_empty() && inline.id().is_none();
                if !matches!(span.variant, InlineSpanVariant::Mark) || is_plain_mark {
                    nested.push(&span.variant);
                }
                let mut pieces: Vec<Piece> = inline
                    .id()
                    .and_then(|id| self.bookmark(id))
                    .into_iter()
                    .collect();
                for inline in &span.inlines {
                    pieces.extend(self.pieces_from_inline(inline, &nested));
                }
                format_for_roles(&mut pieces, roles);
                pieces
            }
            Inline::InlineBreak(_) => {
                self.text.after_line_break = true;
                vec![Piece::run(Run::new().add_break(BreakType::TextWrapping))]
            }
            // (not written yet)
            Inline::InlineRef(iref) if iref.variant == InlineRefVariant::Image => {
                let line = inline.locations().first().map_or(0, |start| start.line);
                log::warn!(
                    "Line {line}: Images in text can't be in DOCX files yet; leaving out {}",
                    iref.target
                );
                vec![]
            }
            Inline::InlineRef(iref) if iref.variant == InlineRefVariant::Anchor => {
                self.bookmark(&iref.target).into_iter().collect()
            }
            Inline::InlineRef(iref) => {
                let mut pieces: Vec<Piece> = inline
                    .id()
                    .and_then(|id| self.bookmark(id))
                    .into_iter()
                    .collect();
                pieces.extend(self.pieces_from_reference(iref, variants));
                pieces
            }
        }
    }

    /// The bookmark for an inline's ID, unless something before it has the same one
    fn bookmark(&mut self, id: &str) -> Option<Piece> {
        if !self.bookmarked.insert(id.to_string()) {
            return None;
        }
        let (number, name) = self.bookmark_name(id);
        Some(Piece::Bookmark(number, name))
    }

    /// A link or a cross reference
    fn pieces_from_reference<'a>(
        &mut self,
        iref: &'a InlineRef,
        variants: &[&'a InlineSpanVariant],
    ) -> Vec<Piece> {
        let is_xref = matches!(iref.variant, InlineRefVariant::Xref);
        let inside: Vec<Piece> = if is_xref {
            // a section's title, say, whose footnotes stay where they are
            without_footnotes(&iref.inlines)
                .iter()
                .flat_map(|inline| self.pieces_from_inline(inline, variants))
                .collect()
        } else {
            iref.inlines
                .iter()
                .flat_map(|inline| self.pieces_from_inline(inline, variants))
                .collect()
        };
        // a link only holds text, so the bookmarks in it go ahead of it
        let (mut pieces, inside): (Vec<Piece>, Vec<Piece>) = inside
            .into_iter()
            .partition(|piece| matches!(piece, Piece::Bookmark(..)));
        let mut runs: Vec<Run> = inside.into_iter().flat_map(Piece::into_runs).collect();
        let target = match iref.variant {
            InlineRefVariant::Link => {
                // (a browser reads the references in an address too)
                let address = decode_references(&iref.target);
                if iref.inlines.is_empty() {
                    runs = vec![styled_run(&address, variants)];
                }
                // (the footnotes part can't hold addresses of its own)
                (!self.text.in_footnote).then(|| {
                    runs = std::mem::take(&mut runs)
                        .into_iter()
                        .map(as_link_text)
                        .collect();
                    LinkTarget::Address(address)
                })
            }
            InlineRefVariant::Xref if other_document(&iref.target).is_some() => {
                let path = other_document(&iref.target).map_or("", |(path, _)| path);
                let path = converted_path(path, "docx");
                if runs.is_empty() {
                    runs = vec![styled_run(&path, variants)];
                }
                // (without the ID: bookmarks have names of their own)
                (!self.text.in_footnote).then(|| {
                    runs = std::mem::take(&mut runs)
                        .into_iter()
                        .map(as_link_text)
                        .collect();
                    LinkTarget::Address(path)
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
            Some(target) => pieces.push(Piece::Link(target, runs)),
            None => pieces.extend(runs.into_iter().map(Piece::run)),
        }
        pieces
    }
}
