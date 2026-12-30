//! Blocks whose line breaks are kept: code, verse and passthroughs

use anstyle::Style;
use unicode_width::UnicodeWidthStr;

use crate::graph::blocks::{Block, LeafBlock};
use crate::graph::inlines::Inline;

use super::block::{Renderer, attribute};
use super::inline::{Context, decode};
use super::line::{Line, Run, sanitize};
use super::style;
use super::wrap::{cut, split_lines};

/// Drops the blank lines at the start and end
fn trim_blank(lines: &mut Vec<Vec<Run>>) {
    let blank = |line: &Vec<Run>| line.iter().all(|run| run.text.trim().is_empty());
    while lines.last().is_some_and(blank) {
        lines.pop();
    }
    let leading = lines.iter().take_while(|line| blank(line)).count();
    lines.drain(..leading);
}

impl Renderer<'_> {
    /// A code or literal block between two rules
    pub(super) fn code(&mut self, leaf: &LeafBlock, block: &Block, width: usize) -> Vec<Line> {
        let context = Context {
            verbatim: true,
            ..Context::new(style::PLAIN)
        };
        let mut source = split_lines(&self.runs(&leaf.inlines(), context));
        trim_blank(&mut source);
        let language = attribute(block, "language").map(|name| sanitize(name).replace('\n', ""));

        let top = match &language {
            Some(language) => {
                let head = format!("──── {language} ");
                // a name too long for the rule is cut off
                let head: String = cut(&[Run::new(head, style::DIM)], width, 0, false)
                    .into_iter()
                    .next()
                    .map(|line| line.runs.into_iter().map(|run| run.text).collect())
                    .unwrap_or_default();
                let rest = width.saturating_sub(head.width());
                format!("{head}{}", "─".repeat(rest))
            }
            None => "─".repeat(width),
        };
        let mut lines = self.title(&leaf.title, width);
        lines.push(Line::new(vec![Run::new(top, style::DIM)]));
        // only source blocks are numbered
        let is_source = language.is_some() || attribute(block, "style") == Some("source");
        let digits =
            (is_source && self.options.code_numbers).then(|| source.len().to_string().len());
        for (index, text) in source.iter().enumerate() {
            let (first, rest) = match digits {
                Some(digits) => (
                    format!(" {:>digits$} │ ", index + 1),
                    format!(" {:>digits$} │ ↪ ", ""),
                ),
                None => (String::new(), "↪ ".to_string()),
            };
            let room = width.saturating_sub(first.width());
            let hang = rest.width() - first.width();
            for (at, mut line) in cut(text, room, hang, false).into_iter().enumerate() {
                let prefix = if at == 0 { &first } else { &rest };
                line.prefix(&[Run::new(prefix, style::DIM)]);
                lines.push(line);
            }
        }
        lines.push(Line::new(vec![Run::new("─".repeat(width), style::DIM)]));
        lines
    }

    /// Text whose line breaks and spaces are kept, in a table's cell
    pub(super) fn preformatted(
        &mut self,
        inlines: &[Inline],
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        let context = Context {
            verbatim: true,
            ..Context::new(base)
        };
        split_lines(&self.runs(inlines, context))
            .iter()
            .flat_map(|line| cut(line, width, 0, false))
            .collect()
    }

    /// Passthrough content, as written
    pub(super) fn passthrough(&mut self, leaf: &LeafBlock, width: usize) -> Vec<Line> {
        let context = Context {
            verbatim: true,
            ..Context::new(style::DIM)
        };
        let mut source = split_lines(&self.runs(&leaf.inlines(), context));
        trim_blank(&mut source);
        source
            .iter()
            .flat_map(|line| cut(line, width, 0, false))
            .collect()
    }

    /// A verse, under a heading that says what it is and whose
    pub(super) fn verse(&mut self, leaf: &LeafBlock, block: &Block, width: usize) -> Vec<Line> {
        const HANG: usize = 4;
        let author = attribute(block, "attribution").map(decode);
        let citation = attribute(block, "citation").map(decode);
        let mut heading = self.runs(&leaf.title, Context::new(style::HEADING));
        let parenthesized = if heading.is_empty() {
            // the citation is the title, if there is no other
            if let Some(citation) = &citation {
                heading.push(Run::new(citation, style::HEADING));
            }
            author
        } else {
            let parts: Vec<String> = [author, citation].into_iter().flatten().collect();
            (!parts.is_empty()).then(|| parts.join(", "))
        };
        if let Some(text) = parenthesized {
            if !heading.is_empty() {
                heading.push(Run::new(" ", style::PLAIN));
            }
            heading.push(Run::new(format!("({text})"), style::ITALIC));
        }
        let mut lines = super::wrap::wrap(&heading, width);

        let mut source = split_lines(&self.runs(&leaf.inlines(), Context::new(style::VERSE)));
        trim_blank(&mut source);
        if !lines.is_empty() && !source.is_empty() {
            lines.push(Line::blank());
        }
        for text in &source {
            for (at, mut line) in cut(text, width, HANG, true).into_iter().enumerate() {
                if at > 0 {
                    line.prefix(&[Run::new(" ".repeat(HANG), style::PLAIN)]);
                }
                lines.push(line);
            }
        }
        lines
    }
}
