//! Tables, drawn with line characters

use anstyle::Style;

use crate::graph::blocks::{ParentBlock, TableCell};
use crate::graph::tables::{CellStyle, HorizontalAlignment, Place, grid, rows};

use super::block::Renderer;
use super::inline::Context;
use super::line::{Line, Run};
use super::style;
use super::wrap::wrap;

/// A column that would have to be narrower than this (or than its content) means the table
/// doesn't fit
const NARROWEST: usize = 8;

/// A cell's runs
type Cell = Vec<Run>;

impl Renderer<'_> {
    pub(super) fn table(&mut self, table: &ParentBlock, width: usize, base: Style) -> Vec<Line> {
        let mut lines = self.title(&table.title, width);
        let places = table.places();
        let Some(last) = places.last().map(|place| place.row) else {
            return lines;
        };
        let (header, footer) = (table.has_header(), table.has_footer());
        let cells: Vec<Cell> = table
            .cells()
            .into_iter()
            .zip(&places)
            .map(|(cell, place)| {
                let is_bold = cell.style == Some(CellStyle::Header)
                    || (header && place.row == 0)
                    || (footer && place.row == last);
                let style = if is_bold {
                    style::over(base, style::BOLD)
                } else {
                    base
                };
                self.cell(cell, style)
            })
            .collect();
        let alignments: Vec<HorizontalAlignment> =
            table.cells().iter().map(|cell| cell.halign).collect();
        // (a column that no row reaches isn't drawn)
        let columns = places
            .iter()
            .map(|place| place.column + place.colspan)
            .max()
            .unwrap_or(1);
        let natural = natural_widths(&cells, &places, columns);
        // each column has a line before it and a space on either side, and one line ends the row
        let room = width.saturating_sub(3 * columns + 1);
        let narrowest: usize = natural.iter().map(|width| (*width).min(NARROWEST)).sum();
        if narrowest > room {
            lines.extend(records(&cells, &places, header, width));
        } else {
            let grid = Grid {
                alignments: &alignments,
                cells: &cells,
                places: &places,
                slots: grid(&places, columns),
                widths: fit(&natural, room),
                double_rules: [
                    header.then_some(1),
                    footer.then_some(last).filter(|last| *last > 0),
                ],
            };
            lines.extend(grid.draw());
        }
        lines
    }

    fn cell(&mut self, cell: &TableCell, style: Style) -> Cell {
        let mut runs = Cell::new();
        for paragraph in cell.paragraphs() {
            if !runs.is_empty() {
                // a blank line between paragraphs
                runs.extend([Run::hard_break(), Run::hard_break()]);
            }
            runs.extend(trimmed(self.runs(paragraph, Context::new(style))));
        }
        runs
    }
}

/// Without the space around a cell's text, which would show before the colon of a label
fn trimmed(mut cell: Cell) -> Cell {
    if let Some(first) = cell.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = cell.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    cell
}

/// Column widths that add up to no more than the room: columns keep their natural widths, but
/// the widest shrink, to the same width, until the table fits
fn fit(natural: &[usize], room: usize) -> Vec<usize> {
    if natural.iter().sum::<usize>() <= room {
        return natural.to_vec();
    }
    let total = |cap: usize| natural.iter().map(|width| (*width).min(cap)).sum::<usize>();
    let mut cap = 1;
    while total(cap + 1) <= room {
        cap += 1;
    }
    let mut spare = room.saturating_sub(total(cap));
    natural
        .iter()
        .map(|width| {
            if *width > cap && spare > 0 {
                spare -= 1;
                cap + 1
            } else {
                (*width).min(cap)
            }
        })
        .collect()
}

/// The width of each column's widest line, if nothing were wrapped. A cell that spans columns makes
/// the last of them wider, if they don't have room for it
fn natural_widths(cells: &[Cell], places: &[Place], columns: usize) -> Vec<usize> {
    let mut widths = vec![1; columns];
    let mut placed: Vec<(&Cell, &Place)> = cells.iter().zip(places).collect();
    placed.sort_by_key(|(_, place)| place.colspan);
    for (cell, place) in placed {
        let wanted = wrap(cell, usize::MAX)
            .iter()
            .map(Line::width)
            .max()
            .unwrap_or(0);
        let missing = wanted.saturating_sub(spanned_width(&widths, place));
        widths[place.column + place.colspan - 1] += missing;
    }
    widths
}

/// How wide the text of a cell can be: as its columns, and what is between them
fn spanned_width(widths: &[usize], place: &Place) -> usize {
    let columns = &widths[place.column..place.column + place.colspan];
    columns.iter().sum::<usize>() + 3 * (place.colspan - 1)
}

/// A table that fits the page
struct Grid<'a> {
    cells: &'a [Cell],
    places: &'a [Place],
    /// each cell's
    alignments: &'a [HorizontalAlignment],
    /// the cell in each column of each row
    slots: Vec<Vec<Option<usize>>>,
    widths: Vec<usize>,
    /// the rows that have a double line above them: the one after the header, and the footer
    double_rules: [Option<usize>; 2],
}

impl Grid<'_> {
    fn draw(&self) -> Vec<Line> {
        let mut lines = vec![];
        for row in 0..self.slots.len() {
            lines.push(self.rule(row));
            lines.extend(self.row(row));
        }
        lines.push(self.rule(self.slots.len()));
        lines
    }

    /// Whether there is a line on the left of this column in this row (or, for the column after
    /// the last, at the end of the row), which there isn't inside a cell
    fn has_bar(&self, row: Option<usize>, column: usize) -> bool {
        let Some(slots) = row.and_then(|row| self.slots.get(row)) else {
            return false;
        };
        column == 0
            || column == slots.len()
            || slots[column].is_none()
            || slots[column] != slots[column - 1]
    }

    /// Whether there is a line above this column in this row
    fn has_rule(&self, row: usize, column: usize) -> bool {
        if column >= self.widths.len() {
            return false;
        }
        let above = row.checked_sub(1).and_then(|above| self.slots.get(above));
        match (above, self.slots.get(row)) {
            (Some(above), Some(below)) => above[column].is_none() || above[column] != below[column],
            _ => true,
        }
    }

    /// The line above a row, or below the last
    fn rule(&self, row: usize) -> Line {
        let is_double = self.double_rules.contains(&Some(row));
        let mut text = String::new();
        for column in 0..=self.widths.len() {
            let up = self.has_bar(row.checked_sub(1), column);
            let down = self.has_bar(Some(row), column);
            let left = column > 0 && self.has_rule(row, column - 1);
            let right = self.has_rule(row, column);
            text.push(corner(up, down, left, right, is_double));
            if let Some(width) = self.widths.get(column) {
                let fill = match (right, is_double) {
                    (false, _) => " ",
                    (true, false) => "─",
                    (true, true) => "═",
                };
                text.push_str(&fill.repeat(width + 2));
            }
        }
        Line::new(vec![Run::new(text, style::DIM)])
    }

    /// The lines of a row's text. A cell that spans rows has its text in the first
    fn row(&self, row: usize) -> Vec<Line> {
        let mut parts: Vec<(usize, HorizontalAlignment, Vec<Line>)> = vec![];
        let mut column = 0;
        while let Some(slot) = self.slots[row].get(column) {
            match slot.map(|cell| (cell, &self.places[cell])) {
                Some((cell, place)) => {
                    let width = spanned_width(&self.widths, place);
                    let lines = if place.row == row {
                        wrap(&self.cells[cell], width)
                    } else {
                        vec![]
                    };
                    parts.push((width, self.alignments[cell], lines));
                    column += place.colspan;
                }
                None => {
                    parts.push((self.widths[column], HorizontalAlignment::Left, vec![]));
                    column += 1;
                }
            }
        }
        let bar = || Run::new("│", style::DIM);
        let height = parts.iter().map(|(_, _, lines)| lines.len()).max();
        (0..height.unwrap_or(0).max(1))
            .map(|at| {
                let mut runs = vec![bar()];
                let mut source = None;
                for (width, alignment, lines) in &parts {
                    let line = lines.get(at);
                    let spare = width.saturating_sub(line.map_or(0, Line::width));
                    let before = match alignment {
                        HorizontalAlignment::Left => 0,
                        HorizontalAlignment::Center => spare / 2,
                        HorizontalAlignment::Right => spare,
                    };
                    runs.push(Run::new(" ".repeat(before + 1), style::PLAIN));
                    if let Some(line) = line {
                        source = source.or(line.source);
                        runs.extend(line.runs.iter().cloned());
                    }
                    runs.push(Run::new(" ".repeat(spare - before + 1), style::PLAIN));
                    runs.push(bar());
                }
                Line { runs, source }
            })
            .collect()
    }
}

/// The character where lines meet, given which sides have one, and whether the level ones are double
fn corner(up: bool, down: bool, left: bool, right: bool, is_double: bool) -> char {
    match (up, down, left, right) {
        (false, false, false, false) => ' ',
        (false, false, _, _) => {
            if is_double {
                '═'
            } else {
                '─'
            }
        }
        (_, _, false, false) => '│',
        (false, true, false, true) => {
            if is_double {
                '╒'
            } else {
                '┌'
            }
        }
        (false, true, true, false) => {
            if is_double {
                '╕'
            } else {
                '┐'
            }
        }
        (false, true, true, true) => {
            if is_double {
                '╤'
            } else {
                '┬'
            }
        }
        (true, false, false, true) => {
            if is_double {
                '╘'
            } else {
                '└'
            }
        }
        (true, false, true, false) => {
            if is_double {
                '╛'
            } else {
                '┘'
            }
        }
        (true, false, true, true) => {
            if is_double {
                '╧'
            } else {
                '┴'
            }
        }
        (true, true, false, true) => {
            if is_double {
                '╞'
            } else {
                '├'
            }
        }
        (true, true, true, false) => {
            if is_double {
                '╡'
            } else {
                '┤'
            }
        }
        (true, true, true, true) => {
            if is_double {
                '╪'
            } else {
                '┼'
            }
        }
    }
}

/// A table too wide to draw: each row as a list of its cells, so that nothing is cut off. A cell
/// that spans rows is only in the first
fn records(cells: &[Cell], places: &[Place], header: bool, width: usize) -> Vec<Line> {
    let rows = rows(places);
    let labels = if header && rows.len() > 1 {
        rows[0].clone()
    } else {
        0..0
    };
    let label = |column: usize| {
        labels.clone().find(|cell| {
            let place = &places[*cell];
            (place.column..place.column + place.colspan).contains(&column)
        })
    };
    let mut lines = vec![];
    for row in rows.iter().filter(|row| row.start >= labels.end) {
        if !lines.is_empty() {
            lines.push(Line::blank());
        }
        for cell in row.clone() {
            let mut runs = vec![];
            if let Some(label) = label(places[cell].column) {
                runs.extend(cells[label].iter().cloned().map(|mut run| {
                    // the label is from the header's line, not this row's
                    run.line = 0;
                    run
                }));
                runs.push(Run::new(": ", style::BOLD));
            }
            runs.extend(cells[cell].iter().cloned());
            lines.extend(wrap(&runs, width));
        }
    }
    lines
}
