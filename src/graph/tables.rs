//! How a table's cells, which the graph has in one list, make up rows

use std::ops::Range;

use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;

use super::blocks::{Block, ParentBlock, TableCell};
use super::inlines::InlineSpanVariant;

/// A column in a table's `cols`: a repeat count, alignment, width and style, all optional
static RE_COLUMN_SPEC: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^(?:(\d+)\*)?([<^>]?(?:\.[<^>])?)(\d+(?:\.\d+)?%?|~)?([adehlms]?)$").unwrap()
});
/// More columns than this are taken for a mistake
pub(super) const MAX_COLUMNS: usize = 1000;
/// The most rows that HTML lets a cell span
const MAX_ROWSPAN: usize = 65534;

/// Where a cell's text is, from side to side
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum HorizontalAlignment {
    /// `<`
    #[default]
    Left,
    /// `^`
    Center,
    /// `>`
    Right,
}

/// Where a cell's text is, from top to bottom
#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum VerticalAlignment {
    /// `.<`
    #[default]
    Top,
    /// `.^`
    Middle,
    /// `.>`
    Bottom,
}

/// What kind of cell one is, if it isn't one of ordinary text. (There is none for a cell whose text
/// is all emphasized, monospaced or strong: that is formatting around its text)
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum CellStyle {
    /// A header, like those in a header row (`h|`)
    Header,
    /// Text that is kept as it is written (`l|`)
    Literal,
    /// AsciiDoc: the cell has blocks, and no inlines of its own (`a|`)
    AsciiDoc,
}

/// The style and alignment in a cell's or a column's specifier: those it has
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Appearance {
    halign: Option<HorizontalAlignment>,
    valign: Option<VerticalAlignment>,
    /// The style's letter
    style: Option<char>,
}

impl Appearance {
    /// Reads alignments (`^.>`) and a style's letter
    fn new(alignments: &str, style: &str) -> Self {
        let (horizontal, vertical) = alignments.split_once('.').unwrap_or((alignments, ""));
        Appearance {
            halign: match horizontal {
                "<" => Some(HorizontalAlignment::Left),
                "^" => Some(HorizontalAlignment::Center),
                ">" => Some(HorizontalAlignment::Right),
                _ => None,
            },
            valign: match vertical {
                "<" => Some(VerticalAlignment::Top),
                "^" => Some(VerticalAlignment::Middle),
                ">" => Some(VerticalAlignment::Bottom),
                _ => None,
            },
            style: style.chars().next(),
        }
    }

    /// Whether the style is one whose text isn't ordinary text: literal or AsciiDoc
    pub fn keeps_source(&self) -> bool {
        matches!(self.style, Some('a' | 'l'))
    }

    /// A cell's own, or else its column's
    fn or(self, column: Self) -> Self {
        Appearance {
            halign: self.halign.or(column.halign),
            valign: self.valign.or(column.valign),
            style: self.style.or(column.style),
        }
    }
}

/// What `cols` says about a column
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Column {
    /// Its share of the table's width, or none if it's as wide as its cells need (`~`)
    width: Option<f64>,
    appearance: Appearance,
}

impl Column {
    const DEFAULT: Self = Column {
        width: Some(1.0),
        appearance: Appearance {
            halign: None,
            valign: None,
            style: None,
        },
    };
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
        let width = match captures.get(3).map(|width| width.as_str()) {
            None => Some(1.0),
            Some("~") => None,
            Some(width) => Some(width.trim_end_matches('%').parse().ok()?),
        };
        columns.extend(std::iter::repeat_n(
            Column {
                width,
                appearance: Appearance::new(&captures[2], &captures[4]),
            },
            repeats,
        ));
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

/// What a cell's specifier (`2.3+^|`) says
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellSpecifier {
    /// How many cells there are of this one (`3*|`)
    pub repeats: usize,
    pub colspan: usize,
    pub rowspan: usize,
    pub appearance: Appearance,
}

impl CellSpecifier {
    /// Reads a specifier, which the scanner has checked. The numbers that make no sense (0) or are
    /// more than a table can have are the nearest that do
    pub fn new(specifier: &str) -> Self {
        static PARTS: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"^(?:(\d+)?(?:\.(\d+))?[+*])?([<^>.]*)([a-z]?)$").unwrap());
        let captures = PARTS.captures(specifier);
        let part = |group: usize| {
            let part = captures.as_ref().and_then(|captures| captures.get(group));
            part.map_or("", |part| part.as_str())
        };
        let appearance = Appearance::new(part(3), part(4));
        let number = |group: usize, most: usize| match part(group) {
            "" => 1,
            digits => digits.parse().unwrap_or(most).clamp(1, most),
        };
        if specifier.contains('*') {
            CellSpecifier {
                repeats: number(1, MAX_COLUMNS),
                colspan: 1,
                rowspan: 1,
                appearance,
            }
        } else {
            CellSpecifier {
                repeats: 1,
                colspan: number(1, MAX_COLUMNS),
                rowspan: number(2, MAX_ROWSPAN),
                appearance,
            }
        }
    }
}

/// Where a cell is in its table
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub row: usize,
    pub column: usize,
    /// The columns it takes, which are no more than there are
    pub colspan: usize,
    /// The rows it takes, without any that no cell starts in
    pub rowspan: usize,
}

/// Places cells, given how many columns and rows each one spans, in rows of this many columns: each
/// goes in the next column that no cell in an earlier row reaches down into. The last row may be
/// short. (Asciidoctor drops a short row, and one with a cell that's too wide; here, that cell takes
/// the columns that are left)
pub(crate) fn place(spans: impl IntoIterator<Item = (usize, usize)>, columns: usize) -> Vec<Place> {
    let columns = columns.max(1);
    let mut places: Vec<Place> = vec![];
    // for each column, the rows its last cell still takes, this one included, and that cell
    let mut taken: Vec<(usize, usize)> = vec![(0, 0); columns];
    let (mut row, mut column) = (0, 0);
    for (colspan, rowspan) in spans {
        while column < columns && taken[column].0 > 0 {
            column += 1;
        }
        if column == columns {
            // every column has a cell, so the rows until the first one ends are only this one
            let shortest = taken.iter().map(|(rows, _)| *rows).min().unwrap_or(1);
            if shortest > 1 {
                let mut reduced = None;
                for (_, cell) in &taken {
                    if reduced != Some(*cell) {
                        places[*cell].rowspan -= shortest - 1;
                        reduced = Some(*cell);
                    }
                }
            }
            for (rows, _) in &mut taken {
                *rows -= shortest;
            }
            row += 1;
            column = taken.iter().position(|(rows, _)| *rows == 0).unwrap_or(0);
        }
        let free = taken[column..]
            .iter()
            .take_while(|(rows, _)| *rows == 0)
            .count();
        let place = Place {
            row,
            column,
            colspan: colspan.clamp(1, free),
            rowspan: rowspan.max(1),
        };
        taken[column..column + place.colspan].fill((place.rowspan, places.len()));
        column += place.colspan;
        places.push(place);
    }
    places
}

/// The cells in each row
pub(crate) fn rows(places: &[Place]) -> Vec<Range<usize>> {
    let mut rows: Vec<Range<usize>> = vec![];
    for (cell, place) in places.iter().enumerate() {
        match rows.get_mut(place.row) {
            Some(row) => row.end = cell + 1,
            None => rows.push(cell..cell + 1),
        }
    }
    rows
}

/// For each row, the cell that is in each column, if there is one
#[cfg_attr(not(any(feature = "docx", feature = "term")), allow(dead_code))]
pub(crate) fn grid(places: &[Place], columns: usize) -> Vec<Vec<Option<usize>>> {
    let rows = places.last().map_or(0, |place| place.row + 1);
    let mut grid = vec![vec![None; columns]; rows];
    for (cell, place) in places.iter().enumerate() {
        for row in grid.iter_mut().skip(place.row).take(place.rowspan) {
            row[place.column..place.column + place.colspan].fill(Some(cell));
        }
    }
    grid
}

/// For serializing only the spans that are
pub(super) fn is_one(span: &usize) -> bool {
    *span == 1
}

/// For serializing only the alignments that aren't the default
pub(super) fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl ParentBlock {
    /// Works out a table's columns from its `cols`, which becomes their number. Without one (or with
    /// one that can't be read, which is reported), as in Asciidoctor, they are the first row's cells
    pub(super) fn set_columns(&mut self, first_row: usize) -> Vec<Column> {
        let line = self.location.first().map_or(0, |start| start.line);
        let metadata = self.metadata.get_or_insert_with(Default::default);
        let value = metadata.attributes.get("cols");
        let value = value.map_or("", |value| value.trim());
        let columns = parse_columns(value).unwrap_or_else(|| {
            if !value.is_empty() {
                warn!("Line {line}: Invalid cols \"{value}\"; using the first row's cells");
            }
            vec![Column::DEFAULT; first_row.clamp(1, MAX_COLUMNS)]
        });
        metadata
            .attributes
            .insert("cols".to_string(), columns.len().to_string());
        if columns.iter().any(|column| column.width != Some(1.0)) {
            self.column_widths = widths(&columns);
        }
        columns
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

    /// Repeats the cells that ask for it (`3*|`)
    pub(super) fn repeat_cells(&mut self) {
        let cells = std::mem::take(&mut self.blocks);
        for cell in cells {
            let repeats = match &cell {
                Block::TableCell(cell) => cell.specifier.repeats,
                _ => 1,
            };
            self.blocks.extend(std::iter::repeat_n(cell, repeats));
        }
    }

    /// Makes the cells' spans what there is room for
    pub(super) fn fit_spans(&mut self) {
        let places = self.places();
        for (block, place) in self.blocks.iter_mut().zip(places) {
            let Block::TableCell(cell) = block else {
                continue;
            };
            if cell.colspan > place.colspan {
                warn!(
                    "Line {}: A table cell spans more columns than are left in its row",
                    cell.location.first().map_or(0, |start| start.line)
                );
            }
            cell.colspan = place.colspan;
            cell.rowspan = place.rowspan;
        }
    }

    /// Gives the cells their own style and alignment, or their column's. Like in Asciidoctor, the
    /// cells in a header row only have the alignment
    pub(super) fn set_appearances(&mut self, columns: &[Column]) {
        let has_header = self.has_header();
        let places = self.places();
        for (block, place) in self.blocks.iter_mut().zip(places) {
            let Block::TableCell(cell) = block else {
                continue;
            };
            let appearance = cell
                .specifier
                .appearance
                .or(columns[place.column].appearance);
            cell.halign = appearance.halign.unwrap_or_default();
            cell.valign = appearance.valign.unwrap_or_default();
            cell.specifier.appearance = appearance;
            if has_header && place.row == 0 {
                cell.specifier.appearance.style = None;
            }
            cell.style = match cell.specifier.appearance.style {
                Some('h') => Some(CellStyle::Header),
                Some('l') => Some(CellStyle::Literal),
                Some('a') => Some(CellStyle::AsciiDoc),
                _ => None,
            };
        }
    }

    /// Formats the text of the cells whose style is formatting
    pub(crate) fn format_cells(&mut self) {
        for block in &mut self.blocks {
            let Block::TableCell(cell) = block else {
                continue;
            };
            match cell.specifier.appearance.style {
                Some('e') => cell.format(InlineSpanVariant::Emphasis),
                Some('m') => cell.format(InlineSpanVariant::Code),
                Some('s') => cell.format(InlineSpanVariant::Strong),
                _ => {}
            }
        }
    }

    /// Whether any column's cells are literal or AsciiDoc, unless they say otherwise
    pub(crate) fn has_source_columns(&self) -> bool {
        self.metadata
            .as_ref()
            .and_then(|metadata| parse_columns(metadata.attributes.get("cols")?))
            .is_some_and(|columns| {
                columns
                    .iter()
                    .any(|column| column.appearance.keeps_source())
            })
    }

    /// A table's cells, in order
    pub(crate) fn cells(&self) -> Vec<&TableCell> {
        self.blocks
            .iter()
            .filter_map(|block| match block {
                Block::TableCell(cell) => Some(cell),
                _ => None,
            })
            .collect()
    }

    /// Where each of a table's cells is
    pub(crate) fn places(&self) -> Vec<Place> {
        let spans = self
            .cells()
            .into_iter()
            .map(|cell| (cell.colspan, cell.rowspan));
        place(spans, self.columns())
    }

    /// A table's cells, by the row they start in
    pub fn rows(&self) -> Vec<Vec<&TableCell>> {
        let cells = self.cells();
        rows(&self.places())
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

    /// Cells as (colspan, rowspan), and where they go as (row, column, colspan, rowspan)
    #[rstest]
    #[case::none(&[], &[])]
    #[case::plain(&[(1, 1), (1, 1), (1, 1)], &[(0, 0, 1, 1), (0, 1, 1, 1), (1, 0, 1, 1)])]
    #[case::colspan(&[(2, 1), (1, 1)], &[(0, 0, 2, 1), (1, 0, 1, 1)])]
    #[case::rowspan(&[(1, 2), (1, 1), (1, 1)], &[(0, 0, 1, 2), (0, 1, 1, 1), (1, 1, 1, 1)])]
    #[case::rowspan_at_the_end(
        &[(1, 1), (1, 2), (1, 1), (1, 1)],
        &[(0, 0, 1, 1), (0, 1, 1, 2), (1, 0, 1, 1), (2, 0, 1, 1)]
    )]
    #[case::too_wide(&[(1, 1), (5, 1), (1, 1)], &[(0, 0, 1, 1), (0, 1, 1, 1), (1, 0, 1, 1)])]
    #[case::rows_without_cells(&[(1, 3), (1, 2), (1, 1)], &[(0, 0, 1, 2), (0, 1, 1, 1), (1, 1, 1, 1)])]
    #[case::one_cell_of_rows_without_cells(&[(2, 9), (1, 1)], &[(0, 0, 2, 1), (1, 0, 1, 1)])]
    fn test_place(
        #[case] spans: &[(usize, usize)],
        #[case] expected: &[(usize, usize, usize, usize)],
    ) {
        let places: Vec<_> = place(spans.iter().copied(), 2)
            .into_iter()
            .map(|place| (place.row, place.column, place.colspan, place.rowspan))
            .collect();
        assert_eq!(places, expected);
    }

    #[test]
    fn test_grid() {
        let places = place([(1, 2), (1, 1), (1, 1), (1, 5)], 2);
        let expected = [[Some(0), Some(1)], [Some(0), Some(2)], [Some(3), None]];
        assert_eq!(grid(&places, 2), expected);
    }

    #[test]
    fn test_cell_specifier() {
        let expected = CellSpecifier {
            repeats: 1,
            colspan: 2,
            rowspan: 3,
            appearance: Appearance {
                halign: Some(HorizontalAlignment::Center),
                valign: Some(VerticalAlignment::Bottom),
                style: Some('s'),
            },
        };
        assert_eq!(CellSpecifier::new("2.3+^.>s"), expected);
        assert_eq!(CellSpecifier::new("4*").repeats, 4);
        assert_eq!(CellSpecifier::new(".2+").rowspan, 2);
        assert_eq!(CellSpecifier::new("0+").colspan, 1);
        assert_eq!(CellSpecifier::new("").appearance, Appearance::default());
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
