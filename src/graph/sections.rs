//! What each section is in its document: a book's parts and chapters, and the sections a style
//! marks out (`[preface]`, `[appendix]`, etc.).
//!
//! It follows Asciidoctor. In a book, level 0 sections are parts and level 1 sections are
//! chapters, unless their style says otherwise, and a level 0 section with a style is no part:
//! it is moved to level 1, outside the part before it. Appendixes are lettered through the
//! document, and `:sectnums:` numbers the rest.

use std::collections::HashMap;

use log::warn;

use super::asg::Doctype;
use super::blocks::{Block, Section};
use super::toc::parse_levels;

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

/// Gives every section its kind and its label (an appendix's letter, or a number), and reports parts with no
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
    let signifier = |name: &str| match attributes.get(name).map(String::as_str) {
        None | Some("") => String::new(),
        Some(signifier) => format!("{signifier} "),
    };
    Classifier {
        doctype,
        caption,
        part_signifier: signifier("part-signifier"),
        chapter_signifier: signifier("chapter-signifier"),
        appendixes: 0,
        parts: 0,
        chapters: 0,
    }
    .classify(blocks, &Parent::default());
}

/// How sections are numbered, which can change from one part of a document to the next
#[derive(Debug, Clone, Default)]
pub(crate) struct Numbering {
    /// `:sectnums:`
    sections: bool,
    /// `:sectnums: all`, for prefaces, glossaries and the like
    special_sections: bool,
    /// `:partnums:`
    parts: bool,
    /// `:sectnumlevels:`, the deepest level whose number is shown
    levels: usize,
}

impl Numbering {
    pub(crate) fn from_attributes(attributes: &HashMap<String, String>) -> Self {
        let sectnums = attributes.get("sectnums");
        Numbering {
            sections: sectnums.is_some(),
            special_sections: sectnums.is_some_and(|value| value == "all"),
            parts: attributes.contains_key("partnums"),
            levels: attributes
                .get("sectnumlevels")
                .map_or(3, |levels| parse_levels(levels)),
        }
    }
}

/// What a section's own place means for the sections in it
#[derive(Default)]
struct Parent {
    /// What their numbers start with (`1.2.`)
    number: String,
    is_numbered: bool,
    /// Whether it is, or is in, a section with a style
    is_special: bool,
}

struct Classifier<'a> {
    doctype: Doctype,
    /// the word before an appendix's letter, if any
    caption: &'a str,
    /// the word before a part's number, and the space after it, if any
    part_signifier: String,
    /// the same for a chapter's
    chapter_signifier: String,
    /// how many there have been
    appendixes: usize,
    /// how many numbered ones there have been
    parts: u32,
    chapters: usize,
}

impl Classifier<'_> {
    fn classify(&mut self, blocks: &mut [Block], parent: &Parent) {
        // how many numbered sections there have been in this one
        let mut siblings = 0;
        for block in blocks {
            let Block::Section(section) = block else {
                if let Some(children) = block.child_blocks_mut() {
                    self.classify(children, parent);
                }
                continue;
            };
            section.kind = SectionKind::of(section, self.doctype);
            if section.kind == SectionKind::Part
                && !section.blocks.iter().any(|block| block.is_section())
            {
                warn!(
                    "Line {}: A part must have at least one section",
                    section.line()
                );
            }
            let place = self.label(section, parent, &mut siblings);
            self.classify(&mut section.blocks, &place);
        }
    }

    /// Gives a section its label, if it has one
    fn label(&mut self, section: &mut Section, parent: &Parent, siblings: &mut usize) -> Parent {
        if section.kind == SectionKind::Appendix {
            let letter = letters(self.appendixes);
            self.appendixes += 1;
            section.caption = Some(match self.caption {
                "" => format!("{letter}. "),
                caption => format!("{caption} {letter}: "),
            });
            return Parent {
                number: format!("{letter}."),
                is_numbered: true,
                is_special: true,
            };
        }
        let numbering = &section.numbering;
        // like Asciidoctor, any style but `sect1`, etc. makes a section a special one
        let has_style = section
            .style()
            .is_some_and(|style| !style.starts_with("sect"));
        let is_numbered = if has_style {
            numbering.special_sections
        } else if section.level == 0 {
            section.kind == SectionKind::Part && numbering.parts
        } else {
            numbering.sections && (parent.is_numbered || !parent.is_special)
        };
        let mut place = Parent {
            number: String::new(),
            is_numbered,
            is_special: has_style || parent.is_special,
        };
        if !is_numbered {
            return place;
        }
        let label = if section.kind == SectionKind::Part {
            self.parts += 1;
            format!(
                "{}{}: ",
                self.part_signifier,
                roman(self.parts).to_uppercase()
            )
        } else {
            // chapters are numbered through the whole book
            let count = if self.doctype == Doctype::Book && section.level == 1 {
                &mut self.chapters
            } else {
                siblings
            };
            *count += 1;
            place.number = format!("{}{count}.", parent.number);
            match section.kind {
                SectionKind::Chapter => format!("{}{} ", self.chapter_signifier, place.number),
                _ => format!("{} ", place.number),
            }
        };
        if section.level <= numbering.levels {
            section.caption = Some(label);
            section.caption_is_number = true;
        }
        place
    }
}

/// A number in lowercase Roman numerals
pub(crate) fn roman(mut number: u32) -> String {
    // Roman numerals stop at 3999
    if number == 0 || number > 3999 {
        return number.to_string();
    }
    const VALUES: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut numeral = String::new();
    for (value, digits) in VALUES {
        while number >= value {
            numeral.push_str(digits);
            number -= value;
        }
    }
    numeral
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
