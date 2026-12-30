//! Numbering definitions for lists. A list's items are numbered at the list's nesting depth, so
//! each definition has a level for every depth, indented further at each one.

use crate::graph::lists::NumeralStyle;
use docx_rs::{
    AbstractNumbering, Level, LevelJc, LevelText, NumberFormat, SpecialIndentType, Start,
};

/// How many levels of nesting the definitions cover (Word's maximum)
pub const LEVELS: usize = 9;

/// How much further in each level of nesting is: half an inch
pub const LEVEL_STEP: i32 = 720;

/// How far a list item's marker hangs to the left of its text
pub const MARKER_HANG: i32 = 360;

/// The left indent of a list item's text at this depth
pub fn level_indent(level: usize) -> i32 {
    LEVEL_STEP * (level as i32 + 1)
}

fn level(level: usize, format: &str, text: String, start: usize) -> Level {
    Level::new(
        level,
        Start::new(start),
        NumberFormat::new(format),
        LevelText::new(text),
        LevelJc::new("start"),
    )
    .indent(
        Some(level_indent(level)),
        Some(SpecialIndentType::Hanging(MARKER_HANG)),
        None,
        None,
    )
}

/// Bullets by depth
pub const BULLETS: [&str; 3] = ["•", "◦", "▪"];
/// What a checklist's items have for a bullet, at any depth: to do, and done
pub const CHECKBOXES: [&str; 2] = ["☐", "☑"];

/// Bullets, which alternate by depth
pub fn bullet_abstract_numbering(id: usize, bullets: [&str; 3]) -> AbstractNumbering {
    (0..LEVELS).fold(AbstractNumbering::new(id), |numbering, depth| {
        numbering.add_level(level(depth, "bullet", bullets[depth % 3].to_string(), 1))
    })
}

/// Numbers from `start` in the style the list asks for. Like Asciidoctor, the style follows the
/// attributes or the marker, not the depth (see [`NumeralStyle`]), so every level has the same
/// style.
pub fn ordered_abstract_numbering(
    id: usize,
    style: NumeralStyle,
    start: usize,
) -> AbstractNumbering {
    let format = match style {
        // (Word has no numbering with Greek letters)
        NumeralStyle::Arabic | NumeralStyle::LowerGreek => "decimal",
        NumeralStyle::LowerAlpha => "lowerLetter",
        NumeralStyle::LowerRoman => "lowerRoman",
        NumeralStyle::UpperAlpha => "upperLetter",
        NumeralStyle::UpperRoman => "upperRoman",
    };
    (0..LEVELS).fold(AbstractNumbering::new(id), |numbering, depth| {
        numbering.add_level(level(depth, format, format!("%{}.", depth + 1), start))
    })
}
