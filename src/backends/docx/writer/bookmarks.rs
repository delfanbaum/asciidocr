//! Bookmarks, where cross references jump to

use docx_rs::{
    BookmarkEnd, BookmarkStart, DocumentChild, Docx, Paragraph, ParagraphChild, TableCellContent,
    TableChild, TableRowChild,
};

use crate::graph::blocks::Block;

use super::*;

/// The paragraph that something starts with: itself, or a table's first
fn first_paragraph(child: &mut DocumentChild) -> Option<&mut Paragraph> {
    match child {
        DocumentChild::Paragraph(para) => Some(para),
        DocumentChild::Table(table) => {
            let TableChild::TableRow(row) = table.rows.first_mut()?;
            let TableRowChild::TableCell(cell) = row.cells.first_mut()?;
            cell.children.iter_mut().find_map(|content| match content {
                TableCellContent::Paragraph(para) => Some(&mut **para),
                _ => None,
            })
        }
        _ => None,
    }
}

impl DocxWriter {
    /// Notes what the document's cross references can jump to: call this with its blocks before
    /// writing them
    pub fn set_cross_reference_targets(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.targets.extend(target_id(block));
            self.set_cross_reference_targets(block.child_blocks());
        }
    }

    /// Notes the IDs of inline text, which cross references can jump to as well
    pub fn add_inline_targets(&mut self, ids: &HashSet<String>) {
        self.targets.extend(ids.iter().cloned());
    }

    /// The name of the bookmark for an ID. (An ID itself may not be a name Word allows.)
    pub(super) fn bookmark_name(&mut self, id: &str) -> (usize, String) {
        let next = self.bookmarks.len();
        let number = *self.bookmarks.entry(id.to_string()).or_insert(next);
        (number, format!("ref{number}"))
    }

    /// Puts the bookmark for an ID at the start of what has been written since `start`. If
    /// that is nothing, the bookmark waits for what comes next.
    pub(super) fn place_bookmark(&mut self, docx: &mut Docx, start: usize, id: Option<String>) {
        self.add_to_waiting_bookmarks(id);
        if self.waiting_bookmarks.is_empty() {
            return;
        }
        if let Some(para) = docx
            .document
            .children
            .iter_mut()
            .skip(start)
            .find_map(first_paragraph)
        {
            self.add_waiting_bookmarks(para);
        }
    }

    /// Has the bookmark for an ID wait for the next paragraph, unless it has a place already
    pub(super) fn add_to_waiting_bookmarks(&mut self, id: Option<String>) {
        if let Some(id) = id
            && !self.bookmarked.contains(&id)
            && !self.waiting_bookmarks.contains(&id)
        {
            self.waiting_bookmarks.push(id);
        }
    }

    pub(super) fn add_waiting_bookmarks(&mut self, para: &mut Paragraph) {
        for id in std::mem::take(&mut self.waiting_bookmarks) {
            let (number, name) = self.bookmark_name(&id);
            para.children.splice(
                0..0,
                [
                    ParagraphChild::BookmarkStart(BookmarkStart::new(number, name)),
                    ParagraphChild::BookmarkEnd(BookmarkEnd::new(number)),
                ],
            );
            self.bookmarked.insert(id);
        }
    }

    /// Finishes the document, once all its blocks are written: bookmarks still waiting go at
    /// its end
    pub fn finish(&mut self, docx: &mut Docx) {
        if self.waiting_bookmarks.is_empty() {
            return;
        }
        match docx.document.children.last_mut() {
            Some(DocumentChild::Paragraph(para)) => self.add_waiting_bookmarks(para),
            _ => {
                let mut para = Paragraph::new();
                self.add_waiting_bookmarks(&mut para);
                *docx = std::mem::take(docx).add_paragraph(para);
            }
        }
    }
}
