//! What each section is in its document: a book's parts and chapters, and the sections a style
//! marks out (`[preface]`, `[appendix]`, etc.).
//!
//! It follows Asciidoctor. In a book, level 0 sections are parts and level 1 sections are
//! chapters, unless their style says otherwise, and a level 0 section with a style is no part:
//! it is moved to level 1, outside the part before it. Appendixes are lettered through the
//! document.

use std::collections::HashMap;

use log::warn;

use super::asg::Doctype;
use super::blocks::{Block, Section};

/// What a section is in its document
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum SectionKind {
    /// A section with no special part to play
    #[default]
    Section,
    /// A part of a book
    Part,
    /// A chapter of a book
    Chapter,
    /// `[preface]`
    Preface,
    /// `[dedication]`
    Dedication,
    /// `[appendix]`
    Appendix,
    /// `[glossary]`
    Glossary,
    /// `[bibliography]`
    Bibliography,
    /// `[index]`
    Index,
    /// `[colophon]`
    Colophon,
    /// `[acknowledgments]`
    Acknowledgments,
}

impl SectionKind {
    fn of(section: &Section, doctype: Doctype) -> Self {
        match section.style() {
            Some("preface") => Self::Preface,
            Some("dedication") => Self::Dedication,
            Some("appendix") => Self::Appendix,
            Some("glossary") => Self::Glossary,
            Some("bibliography") => Self::Bibliography,
            Some("index") => Self::Index,
            Some("colophon") => Self::Colophon,
            Some("acknowledgments") => Self::Acknowledgments,
            // a heading that stands apart from the document's structure
            Some("discrete" | "float") => Self::Section,
            _ => match (doctype, section.level) {
                (Doctype::Book, 0) => Self::Part,
                (Doctype::Book, 1) => Self::Chapter,
                _ => Self::Section,
            },
        }
    }
}

/// Moves a book's level 0 section that has a style to level 1, as it isn't a part. Returns
/// whether it did: such a section goes at the top of the document, outside any part
pub(crate) fn demote_special_part(block: &mut Block, doctype: Doctype) -> bool {
    match block {
        Block::Section(section)
            if doctype == Doctype::Book
                && section.level == 0
                && !matches!(section.style(), None | Some("discrete" | "float")) =>
        {
            section.level = 1;
            true
        }
        _ => false,
    }
}

/// Gives every section its kind, and every appendix its label, and reports parts with no
/// sections
pub(crate) fn classify(
    blocks: &mut [Block],
    doctype: Doctype,
    attributes: &HashMap<String, String>,
) {
    let unset = ["appendix-caption!", "!appendix-caption"]
        .iter()
        .any(|name| attributes.contains_key(*name));
    let caption = match attributes.get("appendix-caption") {
        _ if unset => "",
        Some(caption) => caption,
        None => "Appendix",
    };
    Classifier {
        doctype,
        caption,
        appendixes: 0,
    }
    .classify(blocks);
}

struct Classifier<'a> {
    doctype: Doctype,
    /// the word before an appendix's letter, if any
    caption: &'a str,
    /// how many there have been
    appendixes: usize,
}

impl Classifier<'_> {
    fn classify(&mut self, blocks: &mut [Block]) {
        for block in blocks {
            if let Block::Section(section) = block {
                section.kind = SectionKind::of(section, self.doctype);
                if section.kind == SectionKind::Appendix {
                    let letter = letters(self.appendixes);
                    self.appendixes += 1;
                    section.caption = Some(match self.caption {
                        "" => format!("{letter}. "),
                        caption => format!("{caption} {letter}: "),
                    });
                }
                if section.kind == SectionKind::Part
                    && !section.blocks.iter().any(|block| block.is_section())
                {
                    warn!(
                        "Line {}: A part must have at least one section",
                        section.line()
                    );
                }
            }
            if let Some(children) = block.child_blocks_mut() {
                self.classify(children);
            }
        }
    }
}

/// The letters for a number counting from 0: `A` to `Z`, then `AA`, `AB`, etc.
fn letters(mut number: usize) -> String {
    let mut letters = vec![];
    loop {
        letters.push(char::from(b'A' + (number % 26) as u8));
        if number < 26 {
            break;
        }
        number = number / 26 - 1;
    }
    letters.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_carry_over() {
        let numbered: Vec<String> = [0, 25, 26, 27, 52, 701, 702].map(letters).into();
        assert_eq!(numbered, ["A", "Z", "AA", "AB", "BA", "ZZ", "AAA"]);
    }
}
