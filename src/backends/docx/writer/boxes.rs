//! Writes the blocks that are tables or are set apart: admonitions, sidebars and tables

use docx_rs::{
    DocumentChild, Docx, LineSpacing, LineSpacingType, Paragraph, Run, Table, TableBorder,
    TableBorderPosition, TableBorders, TableCell, TableCellMargins, TableRow, WidthType,
};

use crate::errors::DocxRenderError;
use crate::graph::blocks::{Block, LeafBlockName, ParentBlock, ParentBlockName};

use crate::backends::docx::page::{NARROWEST, TEXT_WIDTH};
use crate::backends::docx::styles::DocumentStyles;

use super::indent::*;
use super::*;

/// An empty line, so that what follows a table doesn't sit against it
pub(super) fn space_after_table() -> Paragraph {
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
        docx: Docx,
        parent: &ParentBlock,
    ) -> Result<Docx, DocxRenderError> {
        // the content of a delimited admonition is wrapped in an example block
        let (mut title, mut blocks) = (&parent.title, &parent.blocks[..]);
        if let [Block::ParentBlock(wrapper)] = blocks
            && wrapper.name == ParentBlockName::Example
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
        let surrounding = std::mem::replace(&mut self.in_admonition, true);
        let mut docx =
            self.in_style(docx, DocumentStyles::AdmonitionText, |writer, mut docx| {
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
                        writer.add_inlines_to_para(para.add_run(Run::new().add_text(" ")), inlines)
                    }
                    None => para.keep_next(true),
                };
                let label_start = docx.document.children.len();
                docx = writer.add_paragraph(docx, para)?;
                writer.place_bookmark(&mut docx, label_start, merged_id);
                for child in blocks {
                    docx = writer.add_block_to_doc(docx, child)?
                }
                Ok(docx)
            })?;
        self.in_admonition = surrounding;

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
        Ok(docx)
    }

    /// Writes a sidebar as a box: a table of one cell, which can hold any kind of block
    pub(super) fn add_sidebar(
        &mut self,
        docx: Docx,
        parent: &ParentBlock,
    ) -> Result<Docx, DocxRenderError> {
        let docx = self.break_page_before_table(docx);
        let start = docx.document.children.len();
        // a box inside an admonition is spaced as any other box is
        let surrounding = std::mem::replace(&mut self.in_admonition, false);
        // what's in the box is placed from its sides
        let indent = std::mem::take(&mut self.block_indent);
        let width = self
            .line_width
            .saturating_sub(indent as usize)
            .max(NARROWEST);
        // (the box's sides take 144 each)
        let line_width = std::mem::replace(&mut self.line_width, width - 288);
        let mut docx = self.in_style(docx, DocumentStyles::SidebarText, |writer, mut docx| {
            if !parent.title.is_empty() {
                docx = writer.in_style(docx, DocumentStyles::SidebarTitle, |writer, docx| {
                    let para = Paragraph::new().keep_next(true);
                    let para = writer.add_inlines_to_para(para, parent.title.clone());
                    writer.add_paragraph(docx, para)
                })?;
            }
            for child in parent.blocks.iter() {
                docx = writer.add_block_to_doc(docx, child)?
            }
            Ok(docx)
        })?;
        self.in_admonition = surrounding;
        self.block_indent = indent;
        self.line_width = line_width;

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
                other => docx.document.children.push(other),
            }
        }
        // (a cell has to end with a paragraph)
        if !ends_with_paragraph {
            cell = cell.add_paragraph(Paragraph::new());
        }
        let table = Table::new(vec![TableRow::new(vec![cell])])
            .indent(indent)
            .set_grid(vec![width])
            .set_borders(box_borders())
            // 6pt above the text and 7pt beside it; its last paragraph leaves space below
            .margins(TableCellMargins::new().margin(120, 144, 0, 144));
        Ok(docx.add_table(table).add_paragraph(space_after_table()))
    }

    pub(super) fn add_table(
        &mut self,
        mut docx: Docx,
        table: &ParentBlock,
    ) -> Result<Docx, DocxRenderError> {
        docx = self.add_style(docx, DocumentStyles::Table.generate())?;
        docx = self.add_style(docx, DocumentStyles::TableHeader.generate())?;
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
                let mut para = Paragraph::new().style(&style.style_id());
                para = self.add_inlines_to_para(para, block.inlines());
                cells.push(TableCell::new().add_paragraph(para));
            }
            rows.push(TableRow::new(cells));
        }
        // (an empty table has nothing to write)
        if rows.is_empty() {
            return Ok(docx);
        }
        if !table.title.is_empty() {
            self.table_count += 1;
            let number = format!("Table {}. ", self.table_count);
            docx = self.in_style(docx, DocumentStyles::BlockTitle, |writer, docx| {
                let title = Paragraph::new()
                    .keep_next(true)
                    .add_run(Run::new().add_text(number));
                let title = writer.add_inlines_to_para(title, table.title.clone());
                writer.add_paragraph(docx, title)
            })?;
        }
        let mut table = Table::new(rows).set_borders(table_borders());
        if self.block_indent > 0 || self.line_width < TEXT_WIDTH {
            // (the columns share what's left of the line)
            let width = self
                .line_width
                .saturating_sub(self.block_indent as usize)
                .max(NARROWEST);
            let columns = cols.max(1);
            table = table
                .indent(self.block_indent)
                .width(width, WidthType::Dxa)
                .set_grid(vec![width / columns; columns]);
        }
        let docx = self.break_page_before_table(docx);
        Ok(docx.add_table(table).add_paragraph(space_after_table()))
    }

    /// A page break goes on the paragraph that follows it, which a table doesn't have, so one
    /// that is waiting gets a paragraph of its own, as small as can be, ahead of the table
    pub(super) fn break_page_before_table(&mut self, docx: Docx) -> Docx {
        if !std::mem::take(&mut self.page_break_before) {
            return docx;
        }
        let spacing = LineSpacing::new()
            .line_rule(LineSpacingType::Exact)
            .line(20)
            .after(0);
        docx.add_paragraph(
            Paragraph::new()
                .style(&DocumentStyles::NoSpacing.style_id())
                .line_spacing(spacing)
                .page_break_before(true),
        )
    }
}
