//! Inline elements as runs of styled text

use crate::graph::references::other_document;
use std::rc::Rc;

use anstyle::Style;

use crate::backends::html::default_image_alt;
use crate::graph::inlines::{
    Inline, InlineLiteralName, InlineRef, InlineRefVariant, InlineSpan, InlineSpanVariant,
    without_footnotes,
};
use crate::graph::metadata::ElementMetadata;
use crate::graph::substitutions::decode_references;

use super::LinkStyle;
use super::block::Renderer;
use super::line::{Line, Run, sanitize};
use super::style;

/// What the text around an inline says about how to show it
#[derive(Clone, Copy)]
pub(super) struct Context {
    pub(super) style: Style,
    /// In a listing or literal block, references the author wrote are shown as written
    pub(super) verbatim: bool,
    /// In a link, an image can't have one of its own
    pub(super) in_link: bool,
}

impl Context {
    pub(super) fn new(style: Style) -> Self {
        Context {
            style,
            verbatim: false,
            in_link: false,
        }
    }
}

/// The characters that character references stand for, keeping no-break spaces apart from
/// ordinary ones
pub(super) fn decode(text: &str) -> String {
    decode_references(&text.replace("&nbsp;", "\u{a0}").replace("&#160;", "\u{a0}"))
}

impl Renderer<'_> {
    /// The runs for a title, a paragraph, a cell, etc.
    pub(super) fn runs(&mut self, inlines: &[Inline], context: Context) -> Vec<Run> {
        let mut runs = vec![];
        for inline in inlines {
            self.inline(inline, context, &mut runs);
        }
        runs
    }

    fn inline(&mut self, inline: &Inline, context: Context, runs: &mut Vec<Run>) {
        let line = inline.locations().first().map_or(0, |start| start.line);
        match inline {
            Inline::InlineBreak(_) => runs.push(Run::hard_break()),
            Inline::InlineLiteral(literal) => {
                let run = match literal.name {
                    // passthroughs are shown as written
                    InlineLiteralName::Raw => {
                        Run::new(literal.value(), style::over(context.style, style::DIM))
                    }
                    InlineLiteralName::Text if context.verbatim => {
                        Run::new(literal.value(), context.style)
                    }
                    InlineLiteralName::Text | InlineLiteralName::Charref => {
                        Run::new(decode(&literal.value()), context.style)
                    }
                };
                runs.push(run.at(line));
            }
            Inline::InlineSpan(span) => self.span(span, context, line, runs),
            Inline::InlineRef(reference) => self.reference(reference, context, line, runs),
        }
    }

    fn span(&mut self, span: &InlineSpan, context: Context, line: usize, runs: &mut Vec<Run>) {
        let roles = span
            .metadata
            .as_ref()
            .map(|metadata| metadata.roles.as_slice())
            .unwrap_or_default();
        let has_id = span
            .metadata
            .as_ref()
            .is_some_and(|metadata| metadata.attributes.contains_key("id"));
        let styled = |top: Style| Context {
            style: style::over(context.style, top),
            ..context
        };
        if roles.iter().any(|role| role == "conum") {
            let text: String = span
                .inlines
                .iter()
                .map(Inline::extract_values_to_string)
                .collect();
            let number = text.trim_matches(['(', ')']);
            let marker = number.parse().map_or_else(|_| text.clone(), circled);
            runs.push(Run::new(marker, styled(style::BOLD).style).at(line));
            return;
        }
        match span.variant {
            InlineSpanVariant::Footnote => {
                // numbered where it is met, which is before any footnote inside it
                let number = self.footnotes.len() + 1;
                self.footnotes.push(vec![]);
                runs.push(Run::new(format!("[{number}]"), styled(style::FOOTNOTE).style).at(line));
                let note = self.runs(&span.inlines, Context::new(style::PLAIN));
                self.footnotes[number - 1] = note;
            }
            InlineSpanVariant::Strong => {
                runs.extend(self.runs(&span.inlines, styled(style::STRONG)))
            }
            InlineSpanVariant::Emphasis => {
                runs.extend(self.runs(&span.inlines, styled(style::EMPHASIS)))
            }
            InlineSpanVariant::Code => runs.extend(self.runs(&span.inlines, styled(style::CODE))),
            // a mark with a role is for a stylesheet to make something of, and one with an ID is
            // for cross references
            InlineSpanVariant::Mark if !roles.is_empty() || has_id => {
                runs.extend(self.runs(&span.inlines, context))
            }
            InlineSpanVariant::Mark if self.options.color => {
                runs.extend(self.runs(&span.inlines, styled(style::HIGHLIGHT)))
            }
            InlineSpanVariant::Mark => {
                runs.push(Run::new("#", context.style).at(line));
                runs.extend(self.runs(&span.inlines, context));
                runs.push(Run::new("#", context.style));
            }
            InlineSpanVariant::Superscript => {
                let inner = self.runs(&span.inlines, context);
                runs.extend(raised(inner, superscript, "^", context.style));
            }
            InlineSpanVariant::Subscript => {
                let inner = self.runs(&span.inlines, context);
                runs.extend(raised(inner, subscript, "_", context.style));
            }
        }
    }

    fn reference(
        &mut self,
        reference: &InlineRef,
        context: Context,
        line: usize,
        runs: &mut Vec<Run>,
    ) {
        let styled = |top: Style| Context {
            style: style::over(context.style, top),
            ..context
        };
        match reference.variant {
            InlineRefVariant::Image => {
                let alt = reference
                    .metadata
                    .as_ref()
                    .and_then(|metadata| {
                        let attributes = &metadata.attributes;
                        attributes
                            .get("alt")
                            .or(attributes.get("positional_1"))
                            .cloned()
                    })
                    .unwrap_or_else(|| default_image_alt(&reference.target));
                let link = image_link(reference.metadata.as_ref()).filter(|_| !context.in_link);
                let look = link.as_ref().map_or(style::DIM, |_| style::LINK);
                let mut text = vec![Run::new(decode(&alt), styled(look).style).at(line)];
                if let Some(link) = link {
                    self.link_to(&mut text, &link, styled(style::DIM).style);
                }
                runs.extend(text);
            }
            // only somewhere to go to
            InlineRefVariant::Anchor => {}
            InlineRefVariant::Xref => {
                // the title referred to may have footnotes of its own, which are its business
                let text = without_footnotes(&reference.inlines);
                let context = styled(style::UNDERLINE);
                if text.is_empty() {
                    let text = match other_document(&reference.target) {
                        Some((path, _)) => sanitize(path).to_string(),
                        None => format!("[{}]", reference.target),
                    };
                    runs.push(Run::new(text, context.style).at(line));
                } else {
                    let mut text = self.runs(&text, context);
                    // the text is from the title, not from this line
                    text.iter_mut().for_each(|run| run.line = line);
                    runs.extend(text);
                }
            }
            InlineRefVariant::Link => {
                let target = sanitize(&decode(&reference.target)).replace('\n', "");
                let context = Context {
                    in_link: true,
                    ..styled(style::LINK)
                };
                let mut text = if reference.inlines.is_empty() {
                    vec![Run::new(&target, context.style).at(line)]
                } else {
                    self.runs(&reference.inlines, context)
                };
                self.link_to(&mut text, &target, styled(style::DIM).style);
                runs.extend(text);
            }
        }
    }

    /// Links text to an address: it can be clicked, or the address follows it
    fn link_to(&self, text: &mut Vec<Run>, target: &str, dim: Style) {
        if self.make_clickable(text, target) {
            return;
        }
        let shown: String = text.iter().map(|run| run.text.as_str()).collect();
        // (an email address says what it is)
        let address = target.strip_prefix("mailto:").unwrap_or(target);
        if shown != target && shown != address {
            text.push(Run::new(" ", dim));
            text.push(Run::new(format!("({target})"), dim));
        }
    }

    /// Makes text a link, if links can be clicked. Returns whether they can
    pub(super) fn make_clickable(&self, text: &mut [Run], target: &str) -> bool {
        let clickable = self.options.links == LinkStyle::Clickable;
        if clickable {
            let link: Rc<str> = target.into();
            for run in text {
                run.link = Some(Rc::clone(&link));
            }
        }
        clickable
    }

    /// The notes, numbered, under a short rule
    pub(super) fn footnote_lines(&mut self, width: usize) -> Vec<Line> {
        if self.footnotes.is_empty() {
            return vec![];
        }
        let mut lines = vec![Line::new(vec![Run::new(
            "─".repeat(16.min(width)),
            style::DIM,
        )])];
        for (index, note) in std::mem::take(&mut self.footnotes).into_iter().enumerate() {
            let marker = format!("[{}] ", index + 1);
            let hang = marker.len();
            let mut note = super::wrap::wrap(&note, width.saturating_sub(hang));
            if note.is_empty() {
                note.push(Line::blank());
            }
            for (at, line) in note.iter_mut().enumerate() {
                if at == 0 {
                    line.prefix(&[Run::new(&marker, style::FOOTNOTE)]);
                } else {
                    line.prefix(&[Run::new(" ".repeat(hang), style::PLAIN)]);
                }
            }
            lines.extend(note);
        }
        lines
    }
}

/// Where an image links to (`link=`), if it does
pub(super) fn image_link(metadata: Option<&ElementMetadata>) -> Option<String> {
    let link = metadata?.attributes.get("link")?;
    let link = sanitize(&decode(link)).replace('\n', "");
    (!link.is_empty()).then_some(link)
}

/// The text as superscript or subscript characters, or, if some character has none, as
/// `^(text)` or `_(text)`
fn raised(
    mut runs: Vec<Run>,
    character: fn(char) -> Option<char>,
    mark: &str,
    around: Style,
) -> Vec<Run> {
    let converted: Option<Vec<String>> = runs
        .iter()
        .map(|run| run.text.chars().map(character).collect())
        .collect();
    match converted {
        Some(converted) => {
            for (run, text) in runs.iter_mut().zip(converted) {
                run.text = text;
            }
        }
        None => {
            let line = runs.first().map_or(0, |run| run.line);
            runs.insert(0, Run::new(format!("{mark}("), around).at(line));
            runs.push(Run::new(")", around));
        }
    }
    runs
}

fn superscript(character: char) -> Option<char> {
    const FROM: &str = "0123456789+-=()abcdefghijklmnoprstuvwxyz";
    const TO: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻ";
    FROM.chars()
        .zip(TO.chars())
        .find_map(|(from, to)| (from == character).then_some(to))
}

fn subscript(character: char) -> Option<char> {
    const FROM: &str = "0123456789+-=()aehijklmnoprstuvx";
    const TO: &str = "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ";
    FROM.chars()
        .zip(TO.chars())
        .find_map(|(from, to)| (from == character).then_some(to))
}

/// A callout's number in a circle, where Unicode has one
pub(super) fn circled(number: u32) -> String {
    let first = match number {
        1..=20 => 0x2460 + number - 1,
        21..=35 => 0x3251 + number - 21,
        36..=50 => 0x32b1 + number - 36,
        _ => return format!("({number})"),
    };
    char::from_u32(first).map_or_else(|| format!("({number})"), String::from)
}
