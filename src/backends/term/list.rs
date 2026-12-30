//! Lists and description lists

use anstyle::Style;
use unicode_width::UnicodeWidthStr;

use crate::graph::blocks::Block;
use crate::graph::lists::{DList, List, ListVariant, NumeralStyle};
use crate::graph::sections::roman;

use super::block::{Renderer, append, indent, spaces};
use super::inline::{Context, circled};
use super::line::{Line, Run};
use super::style;
use super::wrap::wrap;

/// The bullets, by depth
const BULLETS: [&str; 3] = ["•", "◦", "▪"];

/// What a checklist's items have for a bullet: to do, and done
const CHECKBOXES: [&str; 2] = ["☐", "☑"];

impl Renderer<'_> {
    /// An item's blocks under its text. Nested lists follow it directly, and other attached
    /// blocks have a blank line before them, as does a list after one of those
    fn attached(&mut self, lines: &mut Vec<Line>, blocks: &[Block], width: usize, base: Style) {
        let mut after_block = false;
        for block in blocks {
            let rendered = self.block(block, width, base);
            let is_list = matches!(block, Block::List(_) | Block::DList(_));
            if is_list && !after_block {
                lines.extend(rendered);
            } else {
                append(lines, rendered);
            }
            after_block = !is_list;
        }
    }

    pub(super) fn list(
        &mut self,
        list: &List,
        block: &Block,
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        // callout lists are told apart by their role
        let callouts = block
            .metadata()
            .is_some_and(|metadata| metadata.roles.iter().any(|role| role == "colist"));
        let bulleted = !callouts && list.variant == ListVariant::Unordered;
        let numbering = list.numeral_style().unwrap_or(NumeralStyle::Arabic);
        let markers: Vec<String> = list
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                if let Block::ListItem(item) = item
                    && let Some(checked) = item.checked()
                {
                    return CHECKBOXES[usize::from(checked)].to_string();
                }
                let number = list.item_number(index);
                if callouts {
                    circled(u32::try_from(number).unwrap_or(u32::MAX))
                } else if bulleted {
                    BULLETS[self.bullet_depth % BULLETS.len()].to_string()
                } else {
                    format!("{}.", numeral(number, numbering))
                }
            })
            .collect();
        let column = markers
            .iter()
            .map(|marker| marker.width())
            .max()
            .unwrap_or(0)
            + 1;
        let inner = width.saturating_sub(column);

        let mut lines = self.title(&list.title, width);
        self.bullet_depth += usize::from(bulleted);
        for (item, marker) in list.items.iter().zip(markers) {
            let Block::ListItem(item) = item else {
                continue;
            };
            let line = item.location.first().map_or(0, |start| start.line);
            let text = self.runs(&item.principal, Context::new(base));
            let mut body = wrap(&text, inner);
            if body.is_empty() {
                body.push(Line::blank());
            }
            body[0].source = body[0].source.or(Some(line));
            self.attached(&mut body, &item.blocks, inner, base);
            let padding = " ".repeat(column.saturating_sub(marker.width()));
            let first = [
                Run::new(marker, style::BULLET),
                Run::new(padding, style::PLAIN),
            ];
            indent(&mut body, &first, &spaces(column));
            lines.extend(body);
        }
        self.bullet_depth -= usize::from(bulleted);
        lines
    }

    pub(super) fn description_list(
        &mut self,
        list: &DList,
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        const INDENT: usize = 2;
        let inner = width.saturating_sub(INDENT);
        let mut lines = self.title(&list.title, width);
        let mut described = false;
        for item in &list.items {
            let Block::DListItem(item) = item else {
                continue;
            };
            // a blank line between entries, but not between terms that share a description
            if described {
                lines.push(Line::blank());
            }
            for term in &item.terms {
                let runs = self.runs(term, Context::new(style::over(base, style::BOLD)));
                lines.extend(wrap(&runs, width));
            }
            let text = self.runs(&item.principal, Context::new(base));
            let mut body = wrap(&text, inner);
            self.attached(&mut body, &item.blocks, inner, base);
            described = !body.is_empty();
            indent(&mut body, &spaces(INDENT), &spaces(INDENT));
            lines.extend(body);
        }
        lines
    }
}

/// An ordered list's number, in the list's numbering. As in a browser, one that the numbering
/// doesn't have (0, or less) is in digits
fn numeral(number: i64, numbering: NumeralStyle) -> String {
    let Some(number) = u32::try_from(number).ok().filter(|number| *number > 0) else {
        return number.to_string();
    };
    match numbering {
        NumeralStyle::Arabic => number.to_string(),
        NumeralStyle::LowerAlpha => letters(number, LATIN),
        NumeralStyle::LowerGreek => letters(number, GREEK),
        NumeralStyle::UpperAlpha => letters(number, LATIN).to_uppercase(),
        NumeralStyle::LowerRoman => roman(number),
        NumeralStyle::UpperRoman => roman(number).to_uppercase(),
    }
}

const LATIN: &str = "abcdefghijklmnopqrstuvwxyz";
const GREEK: &str = "αβγδεζηθικλμνξοπρστυφχψω";

/// `a` to `z`, then `aa`, `ab`, etc.
fn letters(number: u32, alphabet: &str) -> String {
    let alphabet: Vec<char> = alphabet.chars().collect();
    let mut number = number as usize;
    let mut letters = vec![];
    while number > 0 {
        number -= 1;
        letters.push(alphabet[number % alphabet.len()]);
        number /= alphabet.len();
    }
    letters.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::arabic(12, NumeralStyle::Arabic, "12")]
    #[case::alpha_carries(27, NumeralStyle::LowerAlpha, "aa")]
    #[case::upper_alpha(2, NumeralStyle::UpperAlpha, "B")]
    #[case::greek(18, NumeralStyle::LowerGreek, "σ")]
    #[case::zero(0, NumeralStyle::LowerAlpha, "0")]
    #[case::negative(-2, NumeralStyle::UpperRoman, "-2")]
    #[case::roman(14, NumeralStyle::LowerRoman, "xiv")]
    #[case::upper_roman(1999, NumeralStyle::UpperRoman, "MCMXCIX")]
    fn test_numeral(#[case] number: i64, #[case] style: NumeralStyle, #[case] expected: &str) {
        assert_eq!(numeral(number, style), expected);
    }
}
