//! Writes the blocks that are tables or are set apart: admonitions, sidebars and tables

use super::{Context, append};
use docx_rs::{
    AlignmentType, DocumentChild, Docx, LineSpacing, LineSpacingType, Paragraph, Run, Table,
    TableBorder, TableBorderPosition, TableBorders, TableCell, TableCellContent, TableCellMargins,
    TableRow, VAlignType, VMergeType, WidthType,
};

use crate::errors::DocxRenderError;
use crate::graph::blocks::{
    Block, LeafBlockName, ParentBlock, ParentBlockName, TableCell as GraphCell,
};
use crate::graph::tables::{CellStyle, HorizontalAlignment, VerticalAlignment, even_widths, grid};

use crate::backends::docx::page::TEXT_WIDTH;
use crate::backends::docx::styles::DocumentStyles;

use super::indent::*;
use super::*;

/// The space between a box's sides and its text
const BOX_SIDE_MARGIN: usize = 144;

/// The space Word leaves on either side of a table cell's text
const CELL_SIDE_MARGIN: usize = 108;

/// An empty line, so that what follows a table doesn't sit against it
fn space_after_table() -> Paragraph {
    Paragraph::new()
        .style(&DocumentStyles::NoSpacing.style_id())
        .line_spacing(single_spacing())
}

/// 1pt black lines around a table and between its cells
fn table_borders() -> TableBorders {
    [TableBorderPosition::InsideH, TableBorderPosition::InsideV]
        .into_iter()
        .fold(box_borders(), |borders, position| {
            borders.set(TableBorder::new(position).size(8))
        })
}

/// A 1pt black line around a table of one cell
fn box_borders() -> TableBorders {
    [
        TableBorderPosition::Top,
        TableBorderPosition::Left,
        TableBorderPosition::Bottom,
        TableBorderPosition::Right,
    ]
    .into_iter()
    // (border widths are in eighths of a point)
    .fold(TableBorders::new(), |borders, position| {
        borders.set(TableBorder::new(position).size(8))
    })
}

/// Single line spacing, with nothing added after the paragraph
fn single_spacing() -> LineSpacing {
    LineSpacing::new().line(240).after(0)
}

/// Moves what was written to the document from `start` on into a cell, with its paragraphs aligned
/// if they are to be
fn move_into_cell(
    docx: &mut Docx,
    start: usize,
    mut cell: TableCell,
    alignment: Option<AlignmentType>,
) -> TableCell {
    let mut ends_with_paragraph = false;
    for child in docx.document.children.split_off(start) {
        match child {
            DocumentChild::Paragraph(para) => {
                cell = cell.add_paragraph(match alignment {
                    Some(alignment) => para.align(alignment),
                    None => *para,
                });
                ends_with_paragraph = true;
            }
            DocumentChild::Table(table) => {
                cell = cell.add_table(*table);
                ends_with_paragraph = false;
            }
            DocumentChild::StructuredDataTag(control) => {
                cell.children
                    .push(TableCellContent::StructuredDataTag(control));
                ends_with_paragraph = false;
            }
            other => docx.document.children.push(other),
        }
    }
    // (a cell has to end with a paragraph)
    if !ends_with_paragraph {
        cell = cell.add_paragraph(Paragraph::new());
    }
    cell
}

impl DocxWriter {
    /// Writes an admonition, whose first line starts with its label
    pub(super) fn add_admonition(
        &mut self,
        docx: &mut Docx,
        parent: &ParentBlock,
    ) -> Result<(), DocxRenderError> {
        // the content of a delimited admonition is wrapped in an example (or an open) block
        let (mut title, mut blocks) = (&parent.title, &parent.blocks[..]);
        if let [Block::ParentBlock(wrapper)] = blocks
            && matches!(
                wrapper.name,
                ParentBlockName::Example | ParentBlockName::Open
            )
        {
            if title.is_empty() {
                title = &wrapper.title;
            }
            blocks = &wrapper.blocks;
        }
        let label = parent
            .variant
            .as_ref()
            .map_or_else(String::new, |variant| variant.to_string().to_uppercase());

        let start = docx.document.children.len();
        self.add_style(docx, DocumentStyles::AdmonitionText.generate());
        let inside = |context: &mut Context| {
            context.in_admonition = true;
            context.style = DocumentStyles::AdmonitionText;
        };
        self.with_context(inside, |writer| {
            let mut para =
                Paragraph::new().add_run(Run::new().add_text(format!("{label}:")).bold());
            // the label shares its line with the title, or else with the first paragraph
            let mut merged_id = None;
            let first_line = if !title.is_empty() {
                Some(title.clone())
            } else if let Some((Block::LeafBlock(first), rest)) = blocks.split_first()
                && first.name == LeafBlockName::Paragraph
            {
                blocks = rest;
                merged_id = first
                    .metadata
                    .as_ref()
                    .and_then(|metadata| metadata.attributes.get("id").cloned());
                Some(first.inlines())
            } else {
                None
            };
            para = match first_line {
                Some(inlines) => {
                    writer.add_inlines_to_para(para.add_run(Run::new().add_text(" ")), &inlines)
                }
                None => para.keep_next(true),
            };
            let label_start = docx.document.children.len();
            writer.add_paragraph(docx, para);
            writer.place_bookmark(docx, label_start, merged_id);
            writer.write_blocks(docx, blocks)
        })?;

        // lists and the like have styles of their own, but are single-spaced and indented
        // with the admonition here
        for child in docx.document.children.iter_mut().skip(start) {
            if let DocumentChild::Paragraph(para) = child {
                if para.property.line_spacing.is_none() {
                    para.property.line_spacing = Some(LineSpacing::new().line(240));
                }
                indent_with_admonition(para, &docx.styles);
            }
        }
        Ok(())
    }

    /// Writes a sidebar as a box: a table of one cell, which can hold any kind of block
    pub(super) fn add_sidebar(
        &mut self,
        docx: &mut Docx,
        parent: &ParentBlock,
    ) -> Result<(), DocxRenderError> {
        self.break_page_before_table(docx);
        let start = docx.document.children.len();
        let indent = self.context.block_indent;
        let width = self.room(indent);
        let inside = |context: &mut Context| {
            // a box inside an admonition is spaced as any other box is
            context.in_admonition = false;
            // what's in the box is placed from its sides
            context.block_indent = 0;
            context.line_width = width - 2 * BOX_SIDE_MARGIN;
        };
        self.with_context(inside, |writer| {
            writer.in_style(docx, DocumentStyles::SidebarText, |writer, docx| {
                if !parent.title.is_empty() {
                    writer.in_style(docx, DocumentStyles::SidebarTitle, |writer, docx| {
                        let para = Paragraph::new().keep_next(true);
                        let para = writer.add_inlines_to_para(para, &parent.title);
                        writer.add_paragraph(docx, para);
                        Ok(())
                    })?;
                }
                writer.write_blocks(docx, &parent.blocks)
            })
        })?;

        let cell = TableCell::new().width(width, WidthType::Dxa);
        let cell = move_into_cell(docx, start, cell, None);
        let side = BOX_SIDE_MARGIN;
        let table = Table::new(vec![TableRow::new(vec![cell])])
            .indent(indent)
            .set_grid(vec![width])
            .set_borders(box_borders())
            // 6pt above the text and 7pt beside it; its last paragraph leaves space below
            .margins(TableCellMargins::new().margin(120, side, 0, side));
        append(docx, |docx| {
            docx.add_table(table).add_paragraph(space_after_table())
        });
        Ok(())
    }

    pub(super) fn add_table(
        &mut self,
        docx: &mut Docx,
        table: &ParentBlock,
    ) -> Result<(), DocxRenderError> {
        self.add_style(docx, DocumentStyles::Table.generate());
        self.add_style(docx, DocumentStyles::TableHeader.generate());
        let columns = self.column_widths(table);
        let cells = table.cells();
        let places = table.places();
        let grid = grid(&places, table.columns());
        let last = grid.len().saturating_sub(1);
        let mut rows: Vec<TableRow> = vec![];
        for (row_number, row) in grid.iter().enumerate() {
            let is_header = table.has_header() && row_number == 0;
            let is_footer = table.has_footer() && row_number == last;
            let row_style = if is_header || is_footer {
                DocumentStyles::TableHeader
            } else {
                DocumentStyles::Table
            };
            let mut written: Vec<TableCell> = vec![];
            let mut column = 0;
            // (the last row may be short)
            for slots in row.chunk_by(|a, b| a.is_some() && a == b) {
                let is_after_the_last = row[column..].iter().all(Option::is_none);
                if is_after_the_last {
                    break;
                }
                let mut cell = TableCell::new();
                if slots.len() > 1 {
                    cell = cell.grid_span(slots.len());
                }
                if let Some(columns) = &columns {
                    let width = columns[column..column + slots.len()].iter().sum();
                    cell = cell.width(width, WidthType::Dxa);
                }
                column += slots.len();
                let mut paragraphs = vec![];
                let mut style = &row_style;
                let mut alignment = None;
                if let Some(index) = slots[0] {
                    alignment = match cells[index].halign {
                        HorizontalAlignment::Left => None,
                        HorizontalAlignment::Center => Some(AlignmentType::Center),
                        HorizontalAlignment::Right => Some(AlignmentType::Right),
                    };
                    cell = match cells[index].valign {
                        VerticalAlignment::Top => cell,
                        VerticalAlignment::Middle => cell.vertical_align(VAlignType::Center),
                        VerticalAlignment::Bottom => cell.vertical_align(VAlignType::Bottom),
                    };
                    if cells[index].style == Some(CellStyle::Header) {
                        style = &DocumentStyles::TableHeader;
                    }
                    let starts_here = places[index].row == row_number;
                    if places[index].rowspan > 1 {
                        // Word has the lower part of a cell that spans rows as cells of their own
                        cell = cell.vertical_merge(if starts_here {
                            VMergeType::Restart
                        } else {
                            VMergeType::Continue
                        });
                    }
                    if starts_here && !cells[index].blocks.is_empty() {
                        let width = columns.as_ref().map_or(self.room(0), |columns| {
                            columns[column - slots.len()..column].iter().sum()
                        });
                        let cell =
                            self.add_cell_blocks(docx, cells[index], width, cell, alignment)?;
                        written.push(cell);
                        continue;
                    }
                    if starts_here && cells[index].style == Some(CellStyle::Literal) {
                        let mut para = self.literal_paragraph(docx, cells[index]);
                        if let Some(alignment) = alignment {
                            para = para.align(alignment);
                        }
                        written.push(cell.add_paragraph(para));
                        continue;
                    }
                    if starts_here {
                        paragraphs = cells[index].paragraphs();
                    }
                }
                // an empty cell still needs a paragraph
                if paragraphs.is_empty() {
                    paragraphs.push(&[]);
                }
                for inlines in paragraphs {
                    let mut para = Paragraph::new().style(&style.style_id());
                    if let Some(alignment) = alignment {
                        para = para.align(alignment);
                    }
                    cell = cell.add_paragraph(self.add_inlines_to_para(para, inlines));
                }
                written.push(cell);
            }
            rows.push(TableRow::new(written));
        }
        // (an empty table has nothing to write)
        if rows.is_empty() {
            return Ok(());
        }
        if !table.title.is_empty() {
            self.table_count += 1;
            let number = format!("Table {}. ", self.table_count);
            self.in_style(docx, DocumentStyles::BlockTitle, |writer, docx| {
                let title = Paragraph::new()
                    .keep_next(true)
                    .add_run(Run::new().add_text(number));
                let title = writer.add_inlines_to_para(title, &table.title);
                writer.add_paragraph(docx, title);
                Ok(())
            })?;
        }
        let mut table = Table::new(rows).set_borders(table_borders());
        let indent = self.context.block_indent;
        if let Some(columns) = columns {
            table = table
                .indent(indent)
                .width(columns.iter().sum(), WidthType::Dxa)
                .set_grid(columns);
        }
        self.break_page_before_table(docx);
        append(docx, |docx| {
            docx.add_table(table).add_paragraph(space_after_table())
        });
        Ok(())
    }

    /// A literal cell's text, set as code is, but without the space around that
    fn literal_paragraph(&mut self, docx: &mut Docx, cell: &GraphCell) -> Paragraph {
        self.add_style(docx, DocumentStyles::Monospace.generate());
        let para = Paragraph::new()
            .style(&DocumentStyles::Monospace.style_id())
            .indent(Some(0), None, None, None)
            .line_spacing(LineSpacing::new().line(240).after(0));
        let pieces = self.pieces_as_written(&cell.inlines);
        self.add_pieces(para, pieces)
    }

    /// Writes an AsciiDoc cell's blocks into it, which is this wide
    fn add_cell_blocks(
        &mut self,
        docx: &mut Docx,
        source: &GraphCell,
        width: usize,
        cell: TableCell,
        alignment: Option<AlignmentType>,
    ) -> Result<TableCell, DocxRenderError> {
        let start = docx.document.children.len();
        // a page break before the table isn't the cell's
        let page_break_before = std::mem::take(&mut self.page_break_before);
        let inside = |context: &mut Context| {
            context.in_admonition = false;
            context.block_indent = 0;
            context.line_width = width.saturating_sub(2 * CELL_SIDE_MARGIN);
        };
        self.with_context(inside, |writer| {
            writer.in_style(docx, DocumentStyles::Table, |writer, docx| {
                writer.write_blocks(docx, &source.blocks)
            })
        })?;
        self.page_break_before = page_break_before;
        Ok(move_into_cell(docx, start, cell, alignment))
    }

    /// The widths of a table's columns, in twentieths of a point, if it has to have any: its own,
    /// or, where the line is short, even ones. Without them, Word fits the columns to their text
    fn column_widths(&self, table: &ParentBlock) -> Option<Vec<usize>> {
        let indent = self.context.block_indent;
        let has_widths = !table.column_widths.is_empty() && !table.has_option("autowidth");
        // (the blocks in a cell have to know how wide it is)
        let has_blocks = table.cells().iter().any(|cell| !cell.blocks.is_empty());
        if !has_widths && !has_blocks && indent == 0 && self.context.line_width >= TEXT_WIDTH {
            return None;
        }
        let room = self.room(indent);
        let widths = if has_widths {
            table.widths()
        } else {
            even_widths(table.columns())
        };
        // columns with no width of their own share what the others leave
        let given: f64 = widths.iter().flatten().sum();
        let automatic = widths.iter().filter(|width| width.is_none()).count().max(1);
        let rest = (100.0 - given).max(0.0) / automatic as f64;
        let in_twips = |width: f64| ((room as f64 * width / 100.0) as usize).max(1);
        Some(
            widths
                .into_iter()
                .map(|width| in_twips(width.unwrap_or(rest)))
                .collect(),
        )
    }

    /// A page break goes on the paragraph that follows it, which a table doesn't have, so one
    /// that is waiting gets a paragraph of its own ahead of the table
    fn break_page_before_table(&mut self, docx: &mut Docx) {
        if self.page_break_before {
            self.add_small_paragraph(docx);
        }
    }

    /// Adds an empty paragraph, as small as can be, which takes a page break that is waiting
    pub(super) fn add_small_paragraph(&mut self, docx: &mut Docx) {
        let spacing = LineSpacing::new()
            .line_rule(LineSpacingType::Exact)
            .line(20)
            .after(0);
        let para = Paragraph::new()
            .style(&DocumentStyles::NoSpacing.style_id())
            .line_spacing(spacing)
            .page_break_before(std::mem::take(&mut self.page_break_before));
        append(docx, |docx| docx.add_paragraph(para));
    }
}
