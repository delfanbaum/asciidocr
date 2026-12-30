//! How a table's cells, which the graph has in one list, make up rows

use std::ops::Range;

use super::blocks::{Block, ParentBlock, TableCell};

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

    fn has_option(&self, name: &str) -> bool {
        self.metadata
            .as_ref()
            .is_some_and(|metadata| metadata.has_option(name))
    }
}
