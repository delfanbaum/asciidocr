//! Tables of contents: what the document header asks for (`:toc:` and the attributes that go with
//! it), and the outline of the document's sections.
//!
//! It follows Asciidoctor. Nothing here is part of the graph's JSON (TCK) output, in which a
//! `toc::[]` macro is only a block.

use serde::Serialize;

use super::asg::Asg;
use super::attributes::Attributes;
use super::blocks::{Block, Section};
use super::inlines::{Inline, without_footnotes, without_ids};

/// The attributes that say whether there is a table of contents, where, and how it looks
const ATTRIBUTES: [&str; 6] = [
    "toc",
    "toc-class",
    "toc-placement",
    "toc-position",
    "toc-title",
    "toclevels",
];

/// The header's table of contents attributes, by name. As in Asciidoctor, entries in the body
/// don't count
#[derive(Debug, Clone, Default)]
pub(crate) struct TocAttributes(Attributes);

impl TocAttributes {
    /// Notes an attribute entry from the header, if it's one of these; with no value, it unsets
    pub(crate) fn note(&mut self, name: &str, value: Option<&str>) {
        if ATTRIBUTES.contains(&name) {
            match value {
                Some(value) => self.0.set(name, value),
                None => self.0.unset(name),
            }
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name)
    }

    /// Whether the table of contents goes where a `toc::[]` macro is
    pub(crate) fn wants_macro(&self) -> bool {
        matches!(self.place(), Some((TocPlacement::Macro, _)))
    }

    /// Where the table of contents goes, and the side of the page asked for, if there is one
    fn place(&self) -> Option<(TocPlacement, Option<&'static str>)> {
        let toc = self.get("toc")?;
        // the older attributes for the place win over the value of `toc` itself
        let place = self
            .get("toc-placement")
            .filter(|placement| !matches!(*placement, "" | "auto"))
            .or_else(|| self.get("toc-position"))
            .filter(|place| !place.is_empty())
            .unwrap_or(toc);
        Some(match place {
            "left" => (TocPlacement::Header, Some("left")),
            "right" => (TocPlacement::Header, Some("right")),
            "top" => (TocPlacement::Header, Some("top")),
            "bottom" => (TocPlacement::Header, Some("bottom")),
            "preamble" => (TocPlacement::Preamble, None),
            "macro" => (TocPlacement::Macro, None),
            _ => (TocPlacement::Header, None),
        })
    }
}

/// Where the table of contents goes
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TocPlacement {
    /// Under the document's title
    Header,
    /// After the text before the first section, if there is any
    Preamble,
    /// Where the `toc::[]` macro is
    Macro,
}

/// A document's table of contents, as the templates see it
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Toc {
    pub(crate) placement: TocPlacement,
    /// the side of the page it was asked to be on (`left`, `right`, `top` or `bottom`)
    position: Option<&'static str>,
    /// `toc-class`
    class: Option<String>,
    pub(crate) title: String,
    /// the deepest section level to list
    pub(crate) levels: usize,
    /// every section, whatever `levels` says: a macro can have its own
    pub(crate) entries: Vec<TocEntry>,
}

/// A section in the table of contents
#[derive(Debug, Clone, Serialize)]
pub(crate) struct TocEntry {
    pub(crate) id: Option<String>,
    /// an appendix's label, or a number
    pub(crate) caption: Option<String>,
    /// whether that label is only a number
    pub(crate) caption_is_number: bool,
    /// (without its footnotes and IDs, which belong to the heading)
    pub(crate) title: Vec<Inline>,
    pub(crate) level: usize,
    /// whether the section has the `[epigraph]` style
    #[serde(skip)]
    #[cfg_attr(not(feature = "docx"), allow(dead_code))]
    pub(crate) epigraph: bool,
    pub(crate) entries: Vec<TocEntry>,
}

impl Toc {
    /// The document's table of contents, if it asked for one and has sections to list
    pub(crate) fn of(graph: &Asg) -> Option<Self> {
        let attributes = &graph.toc;
        let entries = entries(&graph.blocks);
        if entries.is_empty() {
            return None;
        }
        let (placement, position) = attributes.place()?;
        Some(Toc {
            placement,
            position,
            class: attributes.get("toc-class").map(str::to_string),
            title: attributes
                .get("toc-title")
                .unwrap_or("Table of Contents")
                .to_string(),
            levels: attributes.get("toclevels").map_or(2, parse_levels),
            entries,
        })
    }
}

impl Toc {
    /// The number of the document's block that the table of contents goes ahead of, unless it
    /// goes where a macro is (or nowhere, with no text before the first section to follow)
    #[cfg(any(feature = "docx", feature = "term"))]
    pub(crate) fn goes_before(&self, blocks: &[Block]) -> Option<usize> {
        match self.placement {
            TocPlacement::Header => Some(0),
            TocPlacement::Preamble => blocks
                .iter()
                .position(|block| matches!(block, Block::Section(_)))
                .filter(|leading| *leading > 0),
            TocPlacement::Macro => None,
        }
    }
}

/// A number of levels as Asciidoctor reads it: the digits it starts with, or else 0 (which still
/// lists the top level)
pub(crate) fn parse_levels(text: &str) -> usize {
    let text = text.trim();
    let digits = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text[..digits].parse().unwrap_or(0)
}

fn entries(blocks: &[Block]) -> Vec<TocEntry> {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Section(section) => Some(entry(block, section)),
            _ => None,
        })
        .collect()
}

fn entry(block: &Block, section: &Section) -> TocEntry {
    TocEntry {
        id: block.section_id(),
        caption: section.caption().map(str::to_string),
        caption_is_number: section.caption_is_number,
        title: without_ids(&without_footnotes(&section.title())),
        level: section.level,
        epigraph: section.style() == Some("epigraph"),
        entries: entries(&section.blocks),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::number("3", 3)]
    #[case::zero("0", 0)]
    #[case::trailing_text("2x", 2)]
    #[case::not_a_number("x", 0)]
    #[case::empty("", 0)]
    fn levels(#[case] text: &str, #[case] expected: usize) {
        assert_eq!(parse_levels(text), expected);
    }

    #[test]
    fn unset_attributes_are_forgotten() {
        let mut attributes = TocAttributes::default();
        attributes.note("toc", Some("left"));
        attributes.note("toclevels", Some("3"));
        attributes.note("toc", None);
        attributes.note("toclevels", None);
        assert_eq!(attributes.get("toc"), None);
        assert_eq!(attributes.get("toclevels"), None);
    }
}
