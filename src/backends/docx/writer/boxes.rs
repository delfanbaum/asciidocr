//! Writes the blocks that are tables or are set apart: admonitions, sidebars and tables

use super::{Context, append};
use docx_rs::{
    DocumentChild, Docx, LineSpacing, LineSpacingType, Paragraph, Run, Table, TableBorder,
    TableBorderPosition, TableBorders, TableCell, TableCellContent, TableCellMargins, TableRow,
    WidthType,
};

use crate::errors::DocxRenderError;
use crate::graph::blocks::{Block, LeafBlockName, ParentBlock, ParentBlockName};

use crate::backends::docx::page::TEXT_WIDTH;
use crate::backends::docx::styles::DocumentStyles;

use super::indent::*;
use super::*;

/// The space between a box's sides and its text
const BOX_SIDE_MARGIN: usize = 144;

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

        // what was just written moves into the box
        let mut cell = TableCell::new().width(width, WidthType::Dxa);
        let mut ends_with_paragraph = false;
        for child in docx.document.children.split_off(start) {
            match child {
                DocumentChild::Paragraph(para) => {
                    cell = cell.add_paragraph(*para);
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
        let has_header = table
            .metadata
            .as_ref()
            .is_some_and(|metadata| metadata.options.iter().any(|option| option == "header"));
        let mut cols: usize = 0;
        if let Some(ref metadata) = table.metadata
            && let Some(col_num) = metadata.attributes.get("cols")
        {
            cols = match col_num.parse() {
                Ok(c) => c,
                Err(_) => return Err(DocxRenderError::ColumnError),
            }
        }
        let mut rows: Vec<TableRow> = vec![];
        // the cells are in one list; the last row may be short
        for (row_number, row) in table.blocks.chunks(cols.max(1)).enumerate() {
            let style = if has_header && row_number == 0 {
                DocumentStyles::TableHeader
            } else {
                DocumentStyles::Table
            };
            let mut cells: Vec<TableCell> = vec![];
            for block in row {
                // an empty cell still needs a paragraph
                let mut paragraphs = match block {
                    Block::TableCell(cell) => cell.paragraphs(),
                    _ => vec![],
                };
                if paragraphs.is_empty() {
                    paragraphs.push(&[]);
                }
                let mut cell = TableCell::new();
                for inlines in paragraphs {
                    let para = Paragraph::new().style(&style.style_id());
                    cell = cell.add_paragraph(self.add_inlines_to_para(para, inlines));
                }
                cells.push(cell);
            }
            rows.push(TableRow::new(cells));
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
        if indent > 0 || self.context.line_width < TEXT_WIDTH {
            // (the columns share what's left of the line)
            let width = self.room(indent);
            let columns = cols.max(1);
            table = table
                .indent(indent)
                .width(width, WidthType::Dxa)
                .set_grid(vec![width / columns; columns]);
        }
        self.break_page_before_table(docx);
        append(docx, |docx| {
            docx.add_table(table).add_paragraph(space_after_table())
        });
        Ok(())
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
