//! How a table's cells, which the graph has in one list, make up rows

use std::ops::Range;

use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;

use super::blocks::{Block, ParentBlock, TableCell};

/// A column in a table's `cols`: a repeat count, alignment, width and style, all optional
static RE_COLUMN_SPEC: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:(\d+)\*)?[<^>]?(?:\.[<^>])?(\d+(?:\.\d+)?%?|~)?[adehlms]?$").unwrap()
});
/// More columns than this are taken for a mistake
const MAX_COLUMNS: usize = 1000;

/// What `cols` says about a column
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Column {
    /// Its share of the table's width, or none if it's as wide as its cells need (`~`)
    width: Option<f64>,
}

impl Column {
    const DEFAULT: Self = Column { width: Some(1.0) };
}

/// Reads a `cols` value: a number of columns, or a list of columns (`1,2`, `2*a;>1`). None if it
/// can't be read, or has too many
fn parse_columns(cols: &str) -> Option<Vec<Column>> {
    let is_allowed = |count: usize| (1..=MAX_COLUMNS).contains(&count);
    if cols.is_empty() {
        return None;
    }
    // a lone number is the number of columns
    if let Ok(count) = cols.parse() {
        return is_allowed(count).then(|| vec![Column::DEFAULT; count]);
    }
    let separator = if cols.contains(',') { ',' } else { ';' };
    let mut columns = vec![];
    for spec in cols.split(separator) {
        let captures = RE_COLUMN_SPEC.captures(spec.trim())?;
        // `3*` repeats a specifier
        let repeats: usize = match captures.get(1) {
            Some(repeats) => repeats.as_str().parse().ok()?,
            None => 1,
        };
        if repeats > MAX_COLUMNS || columns.len() + repeats > MAX_COLUMNS {
            return None;
        }
        let width = match captures.get(2).map(|width| width.as_str()) {
            None => Some(1.0),
            Some("~") => None,
            Some(width) => Some(width.trim_end_matches('%').parse().ok()?),
        };
        columns.extend(std::iter::repeat_n(Column { width }, repeats));
    }
    is_allowed(columns.len()).then_some(columns)
}

/// Cuts a percentage off after four decimals, as Asciidoctor does
fn truncate(percentage: f64) -> f64 {
    // (12.5 can be 12.499999...)
    (percentage * 10_000.0 + 1e-6).trunc() / 10_000.0
}

/// The columns' widths, in percent of the table's. Like Asciidoctor, columns with no width of their
/// own (`~`) have none, but the others then have to be percentages; and the last makes up for what
/// rounding leaves
fn widths(columns: &[Column]) -> Vec<Option<f64>> {
    let given: f64 = columns.iter().filter_map(|column| column.width).sum();
    let has_automatic = columns.iter().any(|column| column.width.is_none());
    let total = if has_automatic { 100.0 } else { given };
    let mut widths: Vec<Option<f64>> = columns
        .iter()
        .map(|column| {
            let width = column.width?;
            Some(truncate(if total > 0.0 {
                width * 100.0 / total
            } else {
                100.0 / columns.len() as f64
            }))
        })
        .collect();
    if !has_automatic {
        let sum: f64 = widths.iter().flatten().sum();
        if let Some(Some(last)) = widths.last_mut() {
            *last = ((*last + 100.0 - sum) * 10_000.0).round() / 10_000.0;
        }
    }
    widths
}

/// The widths of this many columns that share the table evenly
pub(crate) fn even_widths(columns: usize) -> Vec<Option<f64>> {
    widths(&vec![Column::DEFAULT; columns])
}

/// The rows of a table, by what they are
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sections<T> {
    pub head: Option<T>,
    pub body: Vec<T>,
    pub foot: Option<T>,
}

impl<T> Sections<T> {
    /// The first row is the header, and the last the footer, if there is one
    pub fn new(mut rows: Vec<T>, has_header: bool, has_footer: bool) -> Self {
        let head = (has_header && !rows.is_empty()).then(|| rows.remove(0));
        let foot = if has_footer { rows.pop() } else { None };
        Sections {
            head,
            body: rows,
            foot,
        }
    }
}

/// The cells in each row, for a table of `cells` cells. The last row may be short
pub(crate) fn rows(cells: usize, columns: usize) -> Vec<Range<usize>> {
    let columns = columns.max(1);
    (0..cells)
        .step_by(columns)
        .map(|start| start..(start + columns).min(cells))
        .collect()
}

impl ParentBlock {
    /// Works out a table's columns from its `cols`, which becomes their number. Without one (or with
    /// one that can't be read, which is reported), as in Asciidoctor, they are the first row's cells
    pub(super) fn set_columns(&mut self, first_row: usize) {
        let line = self.location.first().map_or(0, |start| start.line);
        let metadata = self.metadata.get_or_insert_with(Default::default);
        let value = metadata.attributes.get("cols");
        let value = value.map_or("", |value| value.trim());
        let columns = parse_columns(value).unwrap_or_else(|| {
            if !value.is_empty() {
                warn!("Line {line}: Invalid cols \"{value}\"; using the first row's cells");
            }
            vec![Column::DEFAULT; first_row.max(1)]
        });
        metadata
            .attributes
            .insert("cols".to_string(), columns.len().to_string());
        if columns.iter().any(|column| *column != Column::DEFAULT) {
            self.column_widths = widths(&columns);
        }
    }

    /// The widths of a table's columns, in percent of the table's (or none for a column that is as
    /// wide as its cells need)
    pub fn widths(&self) -> Vec<Option<f64>> {
        if self.column_widths.is_empty() {
            even_widths(self.columns())
        } else {
            self.column_widths.clone()
        }
    }

    /// The number of columns, if this is a table
    pub fn columns(&self) -> usize {
        self.metadata
            .as_ref()
            .and_then(|metadata| metadata.attributes.get("cols"))
            .and_then(|columns| columns.parse().ok())
            .unwrap_or(1usize)
            .max(1)
    }

    /// A table's cells, row by row
    pub fn rows(&self) -> Vec<Vec<&TableCell>> {
        let cells: Vec<&TableCell> = self
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::TableCell(cell) => Some(cell),
                _ => None,
            })
            .collect();
        rows(cells.len(), self.columns())
            .into_iter()
            .map(|row| cells[row].to_vec())
            .collect()
    }

    /// Whether a table's first row is a header
    pub fn has_header(&self) -> bool {
        self.has_option("header")
    }

    /// Whether a table's last row is a footer (unless the header is its only row)
    pub fn has_footer(&self) -> bool {
        self.has_option("footer")
    }

    /// Whether the block has this option (`%name`)
    pub(crate) fn has_option(&self, name: &str) -> bool {
        self.metadata
            .as_ref()
            .is_some_and(|metadata| metadata.has_option(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::number("3", &[Some(33.3333), Some(33.3333), Some(33.3334)])]
    #[case::shares("3,1,1", &[Some(60.0), Some(20.0), Some(20.0)])]
    #[case::percentages("25%,75%", &[Some(25.0), Some(75.0)])]
    #[case::semicolons("1;2", &[Some(33.3333), Some(66.6667)])]
    #[case::repeated("2*,2", &[Some(25.0), Some(25.0), Some(50.0)])]
    #[case::other_parts("<.^2e,>h", &[Some(66.6666), Some(33.3334)])]
    #[case::automatic("~,20%", &[None, Some(20.0)])]
    #[case::zeros("0,0", &[Some(50.0), Some(50.0)])]
    fn test_widths(#[case] cols: &str, #[case] expected: &[Option<f64>]) {
        assert_eq!(widths(&parse_columns(cols).unwrap()), expected);
    }

    #[rstest]
    #[case::empty("")]
    #[case::none("0")]
    #[case::unreadable("x")]
    #[case::too_many("1001")]
    #[case::too_many_repeats("99999999999999999999*")]
    #[case::too_many_together("600*,600*")]
    fn test_unreadable_cols(#[case] cols: &str) {
        assert_eq!(parse_columns(cols), None);
    }
}
