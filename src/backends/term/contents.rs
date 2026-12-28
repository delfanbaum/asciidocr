//! The table of contents: the document's headings, indented by how deep they are. There are no
//! pages to number

use crate::graph::blocks::{Block, BlockMacro};
use crate::graph::toc::{TocEntry, TocPlacement, parse_levels};

use super::block::{Renderer, attribute, indent, spaces};
use super::inline::{Context, decode};
use super::line::{Line, Run};
use super::style;
use super::wrap::wrap;

/// How much further in each level is
const STEP: usize = 2;

impl Renderer<'_> {
    /// The table of contents, where the document's header asked for it
    pub(super) fn contents(&mut self, width: usize) -> Vec<Line> {
        let Some(contents) = self.contents.clone() else {
            return vec![];
        };
        let mut lines = wrap(&[Run::new(decode(&contents.title), style::TITLE)], width);
        self.headings(&contents.entries, contents.levels, 0, width, &mut lines);
        lines
    }

    /// A `toc::[]` macro, which is nothing unless `:toc: macro` is set
    pub(super) fn contents_macro(
        &mut self,
        toc: &BlockMacro,
        block: &Block,
        width: usize,
    ) -> Vec<Line> {
        let Some(contents) = self
            .contents
            .clone()
            .filter(|contents| contents.placement == TocPlacement::Macro)
        else {
            return vec![];
        };
        let mut lines = if toc.caption.is_empty() {
            let title = attribute(block, "title").unwrap_or(&contents.title);
            wrap(&[Run::new(decode(title), style::TITLE)], width)
        } else {
            self.title(&toc.caption, width)
        };
        let levels = attribute(block, "levels").map_or(contents.levels, parse_levels);
        self.headings(&contents.entries, levels, 0, width, &mut lines);
        lines
    }

    fn headings(
        &mut self,
        entries: &[TocEntry],
        levels: usize,
        depth: usize,
        width: usize,
        lines: &mut Vec<Line>,
    ) {
        for entry in entries {
            // (the headings have the numbers; the list doesn't)
            let caption = entry
                .caption
                .as_deref()
                .filter(|_| !entry.caption_is_number);
            let caption = caption.map(decode).unwrap_or_default();
            let mut runs = vec![Run::new(caption, style::PLAIN)];
            runs.extend(self.runs(&entry.title, Context::new(style::PLAIN)));
            // (a wrapped line hangs under its heading)
            let margin = (STEP * depth).min(width / 2);
            let hang = STEP.min(width - margin);
            let mut heading = wrap(&runs, width - margin - hang);
            indent(&mut heading, &spaces(margin), &spaces(margin + hang));
            lines.extend(heading);
            if entry.level < levels {
                self.headings(&entry.entries, levels, depth + 1, width, lines);
            }
        }
    }
}
