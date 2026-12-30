//! Blocks: the header, sections, paragraphs and the blocks that hold other blocks

use anstyle::Style;

use crate::graph::asg::Asg;
use crate::graph::blocks::{
    Block, BlockMacro, BlockMacroName, Break, BreakVariant, LeafBlock, LeafBlockName, ParentBlock,
    ParentBlockName, ParentBlockVariant, Section,
};
use crate::graph::header::Header;
use crate::graph::inlines::Inline;
use crate::graph::toc::Toc;

use super::TermOptions;
use super::inline::{Context, decode, image_link};
use super::line::{Line, Run};
use super::style;
use super::wrap::wrap;
use crate::backends::html::default_image_alt;

/// Walks the graph, keeping count of what is numbered
pub(super) struct Renderer<'a> {
    pub(super) options: &'a TermOptions,
    /// The notes met so far, to be listed at the end
    pub(super) footnotes: Vec<Vec<Run>>,
    /// How many unordered lists the current one is in
    pub(super) bullet_depth: usize,
    examples: usize,
    figures: usize,
    /// the table of contents, if the document has one and it's to be shown
    pub(super) contents: Option<Toc>,
}

/// A block's attribute, as text
pub(super) fn attribute<'a>(block: &'a Block, name: &str) -> Option<&'a str> {
    block
        .metadata()?
        .attributes
        .get(name)
        .map(String::as_str)
        .filter(|value| !value.is_empty())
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

/// How far the numbering has got
pub(super) struct Counts {
    footnotes: usize,
    examples: usize,
    figures: usize,
}

impl<'a> Renderer<'a> {
    pub(super) fn counts(&self) -> Counts {
        Counts {
            footnotes: self.footnotes.len(),
            examples: self.examples,
            figures: self.figures,
        }
    }

    /// Goes back to where the numbering was, to lay something out again
    pub(super) fn set_counts(&mut self, counts: Counts) {
        self.footnotes.truncate(counts.footnotes);
        self.examples = counts.examples;
        self.figures = counts.figures;
    }

    pub(super) fn new(options: &'a TermOptions) -> Self {
        Renderer {
            options,
            footnotes: vec![],
            bullet_depth: 0,
            examples: 0,
            figures: 0,
            contents: None,
        }
    }

    pub(super) fn document(mut self, graph: &Asg, width: usize) -> Vec<Line> {
        let mut lines = vec![];
        if let Some(header) = &graph.header {
            lines = self.header(header, width);
        }
        self.contents = Toc::of(graph).filter(|_| self.options.toc);
        let contents_at = self
            .contents
            .as_ref()
            .and_then(|contents| contents.goes_before(&graph.blocks));
        for (i, block) in graph.blocks.iter().enumerate() {
            if contents_at == Some(i) {
                let contents = self.contents(width);
                append(&mut lines, contents);
            }
            let rendered = self.block(block, width, style::PLAIN);
            append(&mut lines, rendered);
        }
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
            Block::Heading(heading) => {
                let marker = format!("{} ", "=".repeat(heading.level + 1));
                let mut runs = vec![Run::new(marker, style::HEADING).at(heading.line())];
                runs.extend(self.runs(&heading.title(), Context::new(style::HEADING)));
                wrap(&runs, width)
            }
            Block::List(list) => self.list(list, width, base),
            Block::DList(list) => self.description_list(list, width, base),
            // (items are rendered by their lists)
            Block::ListItem(_) | Block::DListItem(_) => {
                self.blocks(block.child_blocks(), width, base)
            }
            Block::Break(breaking) => vec![self.break_line(breaking, width)],
            Block::BlockMacro(toc) if toc.name == BlockMacroName::Toc => {
                self.contents_macro(toc, block, width)
            }
            Block::BlockMacro(image) => self.image(image, block, width),
            Block::LeafBlock(leaf) => self.leaf(leaf, block, width, base),
            Block::ParentBlock(parent) => self.parent(parent, block, width, base),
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

    fn break_line(&mut self, breaking: &Break, width: usize) -> Line {
        match breaking.variant {
            BreakVariant::Thematic => {
                let before = width.saturating_sub(1) / 2;
                Line::new(vec![Run::new(
                    format!("{}#", " ".repeat(before)),
                    style::PLAIN,
                )])
            }
            BreakVariant::Page => Line::new(vec![Run::new("╌".repeat(width), style::DIM)]),
        }
    }

    fn image(&mut self, image: &BlockMacro, block: &Block, width: usize) -> Vec<Line> {
        let alt = attribute(block, "alt")
            .or_else(|| attribute(block, "positional_1"))
            .map_or_else(|| default_image_alt(&image.target), str::to_string);
        let line = block.locations().first().map_or(0, |start| start.line);
        let alt = format!("[image: {}]", decode(&alt));
        let runs = match image_link(block.metadata()) {
            Some(link) => {
                let mut runs = vec![Run::new(alt, style::LINK).at(line)];
                let address = if self.make_clickable(&mut runs, &link) {
                    format!(" ({})", image.target)
                } else {
                    format!(" ({}, links to {link})", image.target)
                };
                runs.push(Run::new(address, style::DIM));
                runs
            }
            None => vec![Run::new(format!("{alt} ({})", image.target), style::DIM).at(line)],
        };
        let mut lines = wrap(&runs, width);
        if !image.caption.is_empty() {
            self.figures += 1;
            let number = format!("Figure {}. ", self.figures);
            let mut runs = vec![Run::new(number, style::TITLE)];
            runs.extend(self.runs(&image.caption, Context::new(style::TITLE)));
            lines.extend(wrap(&runs, width));
        }
        lines
    }

    fn leaf(&mut self, leaf: &LeafBlock, block: &Block, width: usize, base: Style) -> Vec<Line> {
        match leaf.name {
            LeafBlockName::Verse => self.verse(leaf, block, width),
            LeafBlockName::Paragraph => {
                let mut lines = self.title(&leaf.title, width);
                let runs = self.runs(&leaf.inlines(), Context::new(base));
                lines.extend(wrap(&runs, width));
                lines
            }
            LeafBlockName::Pass => self.passthrough(leaf, width),
            LeafBlockName::Listing | LeafBlockName::Literal | LeafBlockName::Stem => {
                self.code(leaf, block, width)
            }
        }
    }

    fn parent(
        &mut self,
        parent: &ParentBlock,
        block: &Block,
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        match parent.name {
            ParentBlockName::Admonition => self.admonition(parent, width, base),
            ParentBlockName::Example => self.example(parent, width, base),
            ParentBlockName::Sidebar => self.sidebar(parent, width, base),
            ParentBlockName::Quote => self.quote(parent, block, width, base),
            ParentBlockName::Table => self.table(parent, width, base),
            ParentBlockName::Open => {
                let mut lines = self.title(&parent.title, width);
                lines.extend(self.blocks(&parent.blocks, width, base));
                lines
            }
        }
    }

    fn admonition(&mut self, parent: &ParentBlock, width: usize, base: Style) -> Vec<Line> {
        let (label, color) = match parent.variant {
            Some(ParentBlockVariant::Caution) => ("CAUTION", style::CAUTION),
            Some(ParentBlockVariant::Important) => ("IMPORTANT", style::IMPORTANT),
            Some(ParentBlockVariant::Tip) => ("TIP", style::TIP),
            Some(ParentBlockVariant::Warning) => ("WARNING", style::WARNING),
            Some(ParentBlockVariant::Note) | None => ("NOTE", style::NOTE),
        };
        let bar = Run::new("▌ ", color);
        let inner = width.saturating_sub(bar.width());
        // a delimited admonition's blocks, and its title, are in an example (or an open) block
        let (title, blocks) = match parent.blocks.as_slice() {
            [Block::ParentBlock(wrapped)]
                if matches!(
                    wrapped.name,
                    ParentBlockName::Example | ParentBlockName::Open
                ) =>
            {
                let title = if parent.title.is_empty() {
                    &wrapped.title
                } else {
                    &parent.title
                };
                (title, &wrapped.blocks)
            }
            _ => (&parent.title, &parent.blocks),
        };
        let mut heading = vec![Run::new(label, style::over(color, style::BOLD))];
        if !title.is_empty() {
            heading.push(Run::new(": ", style::over(color, style::BOLD)));
            heading.extend(self.runs(title, Context::new(style::TITLE)));
        }
        let mut lines = wrap(&heading, inner);
        lines.extend(self.blocks(blocks, inner, base));
        indent(
            &mut lines,
            std::slice::from_ref(&bar),
            std::slice::from_ref(&bar),
        );
        lines
    }

    fn example(&mut self, parent: &ParentBlock, width: usize, base: Style) -> Vec<Line> {
        let mut lines = vec![];
        if !parent.title.is_empty() {
            self.examples += 1;
            let number = format!("Example {}. ", self.examples);
            let mut runs = vec![Run::new(number, style::TITLE)];
            runs.extend(self.runs(&parent.title, Context::new(style::TITLE)));
            lines = wrap(&runs, width);
        }
        let bar = [Run::new("│ ", style::DIM)];
        let mut body = self.blocks(&parent.blocks, width.saturating_sub(2), base);
        indent(&mut body, &bar, &bar);
        lines.extend(body);
        lines
    }

    fn sidebar(&mut self, parent: &ParentBlock, width: usize, base: Style) -> Vec<Line> {
        let inner = width.saturating_sub(4);
        let mut body = self.title(&parent.title, inner);
        let blocks = self.blocks(&parent.blocks, inner, base);
        append(&mut body, blocks);
        let edge = |left: char, right: char| {
            let middle = "─".repeat(width.saturating_sub(2));
            Line::new(vec![Run::new(
                format!("{left}{middle}{right}"),
                style::SIDEBAR,
            )])
        };
        let mut lines = vec![edge('┌', '┐')];
        for mut line in body {
            let padding = inner.saturating_sub(line.width());
            line.prefix(&[Run::new("│ ", style::SIDEBAR)]);
            line.runs.push(Run::new(" ".repeat(padding), style::PLAIN));
            line.runs.push(Run::new(" │", style::SIDEBAR));
            lines.push(line);
        }
        lines.push(edge('└', '┘'));
        lines
    }

    fn quote(
        &mut self,
        parent: &ParentBlock,
        block: &Block,
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        const INDENT: usize = 4;
        let inner = width.saturating_sub(INDENT);
        let color = style::over(base, style::QUOTE);
        let mut lines = self.title(&parent.title, inner);
        lines.extend(self.blocks(&parent.blocks, inner, color));
        let attribution: Vec<&str> = ["attribution", "citation"]
            .iter()
            .filter_map(|name| attribute(block, name))
            .collect();
        if !attribution.is_empty() {
            let text = format!("— {}", decode(&attribution.join(", ")));
            lines.extend(wrap(&[Run::new(text, style::ITALIC)], inner));
        }
        indent(&mut lines, &spaces(INDENT), &spaces(INDENT));
        lines
    }
}
