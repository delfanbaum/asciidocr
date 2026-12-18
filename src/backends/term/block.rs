//! Blocks: the header, sections, paragraphs and the blocks that hold other blocks

use anstyle::Style;

use crate::graph::asg::Asg;
use crate::graph::blocks::{Block, LeafBlock, LeafBlockName, Section};
use crate::graph::header::Header;
use crate::graph::inlines::Inline;

use super::TermOptions;
use super::inline::{Context, decode};
use super::line::{Line, Run};
use super::style;
use super::wrap::wrap;

/// Walks the graph, keeping count of what is numbered
pub(super) struct Renderer<'a> {
    pub(super) options: &'a TermOptions,
    /// The notes met so far, to be listed at the end
    pub(super) footnotes: Vec<Vec<Run>>,
    /// How many unordered lists the current one is in
    pub(super) bullet_depth: usize,
}

/// Puts `first` before the first line and `rest` before the others
pub(super) fn indent(lines: &mut [Line], first: &[Run], rest: &[Run]) {
    for (index, line) in lines.iter_mut().enumerate() {
        line.prefix(if index == 0 { first } else { rest });
    }
}

pub(super) fn spaces(count: usize) -> Vec<Run> {
    vec![Run::new(" ".repeat(count), style::PLAIN)]
}

/// Adds a block's lines, after a blank line if there is something before them
pub(super) fn append(lines: &mut Vec<Line>, block: Vec<Line>) {
    if block.is_empty() {
        return;
    }
    if !lines.is_empty() {
        lines.push(Line::blank());
    }
    lines.extend(block);
}

impl<'a> Renderer<'a> {
    pub(super) fn new(options: &'a TermOptions) -> Self {
        Renderer {
            options,
            footnotes: vec![],
            bullet_depth: 0,
        }
    }

    pub(super) fn document(mut self, graph: &Asg, width: usize) -> Vec<Line> {
        let mut lines = vec![];
        if let Some(header) = &graph.header {
            lines = self.header(header, width);
        }
        let body = self.blocks(&graph.blocks, width, style::PLAIN);
        append(&mut lines, body);
        let footnotes = self.footnote_lines(width);
        append(&mut lines, footnotes);
        lines
    }

    fn header(&mut self, header: &Header, width: usize) -> Vec<Line> {
        let title = self.runs(&header.title, Context::new(style::HEADING));
        let mut lines = wrap(&title, width);
        let authors: Vec<String> = header
            .authors
            .iter()
            .flatten()
            .filter(|author| !author.fullname.is_empty())
            .map(|author| match author.address.as_str() {
                "" => author.fullname.clone(),
                address => format!("{} <{address}>", author.fullname),
            })
            .collect();
        if !authors.is_empty() {
            // (authors can come from the author line or an attribute, so which line isn't known)
            let authors = Run::new(decode(&authors.join(" · ")), style::DIM);
            lines.extend(wrap(&[authors], width));
        }
        if let Some(revision) = &header.revision {
            let number = match revision.number.as_str() {
                "" => String::new(),
                number => format!("v{number}"),
            };
            let mut text: Vec<&str> = [number.as_str(), revision.date.as_str()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect();
            let mut text = std::mem::take(&mut text).join(", ");
            if !revision.remark.is_empty() {
                if !text.is_empty() {
                    text.push_str(": ");
                }
                text.push_str(&revision.remark);
            }
            if !text.is_empty() {
                lines.extend(wrap(&[Run::new(decode(&text), style::DIM)], width));
            }
        }
        if !lines.is_empty() {
            lines.push(Line::new(vec![Run::new("─".repeat(width), style::DIM)]));
        }
        lines
    }

    /// Blocks one after another, with a blank line between them. `base` is the style of the text
    /// in them
    pub(super) fn blocks(&mut self, blocks: &[Block], width: usize, base: Style) -> Vec<Line> {
        let mut lines = vec![];
        for block in blocks {
            let rendered = self.block(block, width, base);
            append(&mut lines, rendered);
        }
        lines
    }

    pub(super) fn block(&mut self, block: &Block, width: usize, base: Style) -> Vec<Line> {
        match block {
            Block::Section(section) => self.section(section, block, width, base),
            Block::List(list) => self.list(list, block, width, base),
            Block::DList(list) => self.description_list(list, width, base),
            // (items are rendered by their lists)
            Block::ListItem(_) | Block::DListItem(_) => {
                self.blocks(block.child_blocks(), width, base)
            }
            Block::LeafBlock(leaf) => self.leaf(leaf, width, base),
            // (breaks, images and the blocks that hold others are still to come)
            Block::Break(_) | Block::BlockMacro(_) | Block::ParentBlock(_) => vec![],
            Block::TableCell(cell) => {
                let runs = self.runs(&cell.inlines, Context::new(base));
                wrap(&runs, width)
            }
        }
    }

    /// The lines of a block's title, if it has one
    pub(super) fn title(&mut self, title: &[Inline], width: usize) -> Vec<Line> {
        let runs = self.runs(title, Context::new(style::TITLE));
        wrap(&runs, width)
    }

    fn section(
        &mut self,
        section: &Section,
        block: &Block,
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        let line = section.line();
        let marker = format!(
            "{} {}",
            "=".repeat(section.level + 1),
            section.caption().unwrap_or_default()
        );
        let mut runs = vec![Run::new(marker, style::HEADING).at(line)];
        let title = block.title().unwrap_or_default();
        runs.extend(self.runs(&title, Context::new(style::HEADING)));
        let mut lines = wrap(&runs, width);
        let body = self.blocks(block.child_blocks(), width, base);
        append(&mut lines, body);
        lines
    }

    fn leaf(&mut self, leaf: &LeafBlock, width: usize, base: Style) -> Vec<Line> {
        match leaf.name {
            LeafBlockName::Paragraph => {
                let mut lines = self.title(&leaf.title, width);
                let runs = self.runs(&leaf.inlines(), Context::new(base));
                lines.extend(wrap(&runs, width));
                lines
            }
            // (blocks whose line breaks are kept are still to come)
            _ => vec![],
        }
    }
}
