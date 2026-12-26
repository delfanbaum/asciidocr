//! Tables, drawn with line characters

use anstyle::Style;

use crate::graph::blocks::{Block, ParentBlock};
use crate::graph::inlines::Inline;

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
    pub(super) fn table(
        &mut self,
        table: &ParentBlock,
        block: &Block,
        width: usize,
        base: Style,
    ) -> Vec<Line> {
        let mut lines = self.title(&table.title, width);
        let columns = block
            .metadata()
            .and_then(|metadata| metadata.attributes.get("cols"))
            .and_then(|columns| columns.parse().ok())
            .unwrap_or(1usize)
            .max(1);
        let header = block
            .metadata()
            .is_some_and(|metadata| metadata.options.iter().any(|option| option == "header"));
        let cells: Vec<Vec<&[Inline]>> = table
            .blocks
            .iter()
            .filter_map(|cell| match cell {
                Block::TableCell(cell) => Some(cell.paragraphs()),
                _ => None,
            })
            .collect();
        let rows: Vec<Vec<Cell>> = cells
            .chunks(columns)
            .enumerate()
            .map(|(row, cells)| {
                let style = if header && row == 0 {
                    style::over(base, style::BOLD)
                } else {
                    base
                };
                cells
                    .iter()
                    .map(|paragraphs| {
                        let mut cell = Cell::new();
                        for paragraph in paragraphs {
                            if !cell.is_empty() {
                                // a blank line between paragraphs
                                cell.extend([Run::hard_break(), Run::hard_break()]);
                            }
                            cell.extend(trimmed(self.runs(paragraph, Context::new(style))));
                        }
                        cell
                    })
                    .collect()
            })
            .collect();
        let Some(columns) = rows.iter().map(Vec::len).max() else {
            return lines;
        };
        // the width of each column's widest line, if nothing were wrapped
        let natural: Vec<usize> = (0..columns)
            .map(|column| {
                rows.iter()
                    .filter_map(|row| row.get(column))
                    .flat_map(|cell| wrap(cell, usize::MAX))
                    .map(|line| line.width())
                    .max()
                    .unwrap_or(0)
                    .max(1)
            })
            .collect();
        // each column has a line before it and a space on either side, and one line ends the row
        let room = width.saturating_sub(3 * columns + 1);
        let narrowest: usize = natural.iter().map(|width| (*width).min(NARROWEST)).sum();
        if narrowest > room {
            lines.extend(records(&rows, header, width));
        } else {
            lines.extend(grid(&rows, header, &fit(&natural, room)));
        }
        lines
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

fn grid(rows: &[Vec<Cell>], header: bool, widths: &[usize]) -> Vec<Line> {
    let rule = |left: &str, fill: &str, joint: &str, right: &str| {
        let parts: Vec<String> = widths.iter().map(|width| fill.repeat(width + 2)).collect();
        Line::new(vec![Run::new(
            format!("{left}{}{right}", parts.join(joint)),
            style::DIM,
        )])
    };
    let bar = |text: &str| Run::new(text, style::DIM);
    let mut lines = vec![rule("┌", "─", "┬", "┐")];
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            if header && index == 1 {
                lines.push(rule("╞", "═", "╪", "╡"));
            } else {
                lines.push(rule("├", "─", "┼", "┤"));
            }
        }
        let cells: Vec<Vec<Line>> = widths
            .iter()
            .enumerate()
            .map(|(column, width)| row.get(column).map_or(vec![], |cell| wrap(cell, *width)))
            .collect();
        let height = cells.iter().map(Vec::len).max().unwrap_or(0).max(1);
        for at in 0..height {
            let mut runs = vec![bar("│")];
            let mut source = None;
            for (cell, width) in cells.iter().zip(widths) {
                runs.push(Run::new(" ", style::PLAIN));
                let mut used = 0;
                if let Some(line) = cell.get(at) {
                    used = line.width();
                    source = source.or(line.source);
                    runs.extend(line.runs.iter().cloned());
                }
                let padding = width.saturating_sub(used) + 1;
                runs.push(Run::new(" ".repeat(padding), style::PLAIN));
                runs.push(bar("│"));
            }
            lines.push(Line { runs, source });
        }
    }
    lines.push(rule("└", "─", "┴", "┘"));
    lines
}

/// A table too wide to draw: each row as a list of its cells, so that nothing is cut off
fn records(rows: &[Vec<Cell>], header: bool, width: usize) -> Vec<Line> {
    let (labels, rows) = match rows.split_first() {
        Some((labels, rest)) if header && !rest.is_empty() => (Some(labels), rest),
        _ => (None, rows),
    };
    let mut lines = vec![];
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            lines.push(Line::blank());
        }
        for (column, cell) in row.iter().enumerate() {
            let mut runs = vec![];
            if let Some(label) = labels.and_then(|labels| labels.get(column)) {
                runs.extend(label.iter().cloned().map(|mut run| {
                    // the label is from the header's line, not this row's
                    run.line = 0;
                    run
                }));
                runs.push(Run::new(": ", style::BOLD));
            }
            runs.extend(cell.iter().cloned());
            lines.extend(wrap(&runs, width));
        }
    }
    lines
}
