//! Table cells that aren't ordinary text: literal (`l|`) and AsciiDoc (`a|`) ones. What a cell is
//! can depend on its column, and on whether it is in the header, which isn't known until the table
//! is complete, so where a table can have such cells, their text is kept as it is written until then

use crate::errors::ParserError;
use crate::graph::{
    asg::Asg,
    blocks::{Block, CellSource, TableCell},
    inlines::{Inline, InlineLiteral, InlineLiteralName},
    location::Location,
    tables::CellStyle,
};
use crate::scanner::conditionals::Conditional;
use crate::scanner::{Scanner, Token, TokenType, is_escaped_line, width};

use super::Parser;
use super::conditionals::warn_stray_endif;

impl Parser {
    /// Adds this to the open cell's source, if the cell keeps it. What a conditional or an include
    /// stands for is added instead of the directive
    pub(super) fn add_to_cell_source(&mut self, token: &Token) -> bool {
        let Some(Block::TableCell(cell)) = self.block_stack.last_mut() else {
            return false;
        };
        let Some(source) = &mut cell.source else {
            return false;
        };
        let text = &mut source.text;
        let mut kept = true;
        match token.token_type() {
            TokenType::TableCell | TokenType::Table | TokenType::Include | TokenType::Eof => {
                return false;
            }
            TokenType::Conditional if !token.lexeme.starts_with("endif::") => return false,
            // the end of a conditional that starts on the cell's first line, so in its source; any
            // other is a stray one, for the parser to report
            TokenType::Conditional => {
                kept = source.kept_ends.is_empty() && ends_first_line(text, &token.lexeme);
                if kept {
                    source.kept_ends.push((text.len(), token.line));
                    text.push_str(&token.lexeme);
                }
            }
            TokenType::NewLineChar => {
                text.push('\n');
                // (an empty first line isn't a blank line)
                if text.ends_with("\n\n") {
                    cell.end_paragraph();
                }
                return true;
            }
            _ => text.push_str(&token.lexeme),
        }
        // (an included file counts its own lines, but they are after the cell's first)
        if let Some(start) = cell.location.first() {
            let line = match start.file == token.file_stack {
                true => token.line,
                false => start.line + 1,
            };
            source.last_line = source.last_line.max(line);
        }
        kept
    }

    /// Parses the text of a complete table's cells that kept it, as the kind of cell each one is
    pub(super) fn parse_cell_sources(
        &mut self,
        table: &mut Block,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let Block::ParentBlock(table) = table else {
            return Ok(());
        };
        let start = table.location.first().cloned().unwrap_or_default();
        let mut frame = table.clone();
        frame.blocks.clear();
        for block in &mut table.blocks {
            let Block::TableCell(cell) = block else {
                continue;
            };
            let Some(source) = cell.source.take() else {
                continue;
            };
            match cell.style {
                Some(CellStyle::Literal) => {
                    // a literal cell has no conditionals, so what ends one is stray after all
                    let mut text = source.text;
                    for &(at, line) in source.kept_ends.iter().rev() {
                        let length = text[at..].find('\n').map_or(text.len() - at, |end| end + 1);
                        warn_stray_endif(line, text[at..at + length].trim_end());
                        text.replace_range(at..at + length, "");
                    }
                    cell.inlines = literal_text(&text, &cell.location)
                }
                Some(CellStyle::AsciiDoc) => {
                    cell.blocks = self.parse_cell_blocks(&source, cell, asg)?;
                    if let Some(last) = cell.blocks.last() {
                        // the cell ends where its last block does
                        cell.location =
                            Location::reconcile(cell.location.clone(), last.locations());
                    }
                }
                _ => {
                    let mut inner = self.parser_for_cell();
                    inner.open_delimited_block_lines.push(start.line);
                    inner.open_delimited_block_files.push(start.file.clone());
                    inner.block_stack.push(Block::ParentBlock(frame.clone()));
                    let result = inner.parse_cell_text(&source, cell, asg);
                    self.take_back_from(inner);
                    (cell.inlines, cell.paragraph_starts) = result?;
                }
            }
        }
        table.format_cells();
        Ok(())
    }

    /// A parser with this one's settings and attributes, but nothing open
    fn parser_for_cell(&mut self) -> Parser {
        let mut inner = Parser::new(std::mem::take(&mut self.origin_file));
        inner.origin_directory = self.origin_directory.clone();
        inner.active_includes = self.active_includes.clone();
        inner.file_stack = self.file_stack.clone();
        inner.document_attributes = self.document_attributes.clone();
        // (what the caller has locked; `token_into` doesn't apply them again, so a default that
        // the document has changed keeps the document's value)
        inner.preset_attributes = self.preset_attributes.clone();
        inner.conditional_depth = self.conditional_depth;
        inner.level_offset = self.level_offset;
        inner.line = self.line;
        inner.included_files = std::mem::take(&mut self.included_files);
        inner.unresolved_includes = std::mem::take(&mut self.unresolved_includes);
        inner.resolve_targets = self.resolve_targets;
        inner.skip_unresolved_includes = self.skip_unresolved_includes;
        inner.read_includes = self.read_includes;
        inner
    }

    /// Takes back what is the whole document's from a cell's parser. (Like in Asciidoctor, the
    /// attributes that a cell sets are only for that cell)
    fn take_back_from(&mut self, inner: Parser) {
        self.origin_file = inner.origin_file;
        self.included_files = inner.included_files;
        self.unresolved_includes = inner.unresolved_includes;
    }

    /// The blocks in an AsciiDoc cell
    fn parse_cell_blocks(
        &mut self,
        source: &CellSource,
        cell: &TableCell,
        asg: &mut Asg,
    ) -> Result<Vec<Block>, ParserError> {
        let start = cell.location.first().cloned().unwrap_or_default();
        let unescaped = source.text.replace("\\|", "|");
        // (the first line's indentation is only space after the `|`)
        let text = unescaped.trim_end();
        let text = match text.trim_start_matches([' ', '\t']) {
            rest if rest.starts_with('\n') => rest.trim_start_matches('\n'),
            rest => rest,
        };
        let skipped = &unescaped[..unescaped.trim_end().len() - text.len()];
        let lines_skipped = skipped.matches('\n').count();
        let column = match lines_skipped {
            0 => source.column + width(skipped),
            _ => 0,
        };
        let first_line = start.line + lines_skipped;

        let mut scanner = Scanner::new_with_stack(text, start.file);
        scanner.start_at_line(first_line);
        let mut inner = self.parser_for_cell();
        let mut contents = Asg::new();
        contents.doctype = asg.doctype;
        // (the files that the cell includes are the document's)
        std::mem::swap(&mut contents.documents, &mut asg.documents);
        let mut parse = || {
            for token in &mut scanner {
                let mut token = token.map_err(ParserError::Scanner)?;
                if token.line == first_line {
                    token.update_token_loc_offsets_by(1, column);
                }
                inner.token_into(token, &mut contents)?;
            }
            inner.finish_blocks(&mut contents)
        };
        let result = parse();
        std::mem::swap(&mut contents.documents, &mut asg.documents);
        self.take_back_from(inner);
        result.map(|()| contents.blocks)
    }

    /// The text of a cell that turned out to be an ordinary one, and where its paragraphs start.
    /// The table it is in has to be open
    fn parse_cell_text(
        &mut self,
        source: &CellSource,
        cell: &TableCell,
        asg: &mut Asg,
    ) -> Result<(Vec<Inline>, Vec<usize>), ParserError> {
        let start = cell.location.first().cloned().unwrap_or_default();
        let text = &source.text;
        let (first, rest) = text.split_at(text.find('\n').unwrap_or(text.len()));
        let mut token = Token {
            token_type: TokenType::TableCell,
            lexeme: format!("|{first}"),
            line: start.line,
            startcol: source.column,
            endcol: source.column + width(first),
            file_stack: start.file.clone(),
            ..Token::default()
        };
        token.literal = Some(token.lexeme.clone());
        self.token_into(token, asg)?;
        if !rest.is_empty() {
            let mut scanner = Scanner::new_with_stack(rest, start.file);
            scanner.start_at_line(start.line);
            // (the delimiter's length only matters for the end of the table, which isn't here)
            scanner.set_table_delimiter(Some(usize::MAX));
            // the rest starts where the first line's text ends, not in the first column
            let column = source.column + width(first);
            for token in scanner {
                let mut token = token.map_err(ParserError::Scanner)?;
                if token.line == start.line {
                    token.update_token_loc_offsets_by(1, column);
                }
                if token.token_type() != TokenType::Eof {
                    self.token_into(token, asg)?;
                }
            }
        }
        self.add_inlines_to_block_stack()?;
        match self.block_stack.pop() {
            Some(Block::TableCell(cell)) => Ok((cell.inlines, cell.paragraph_starts)),
            _ => Err(ParserError::BlockStack(self.line)),
        }
    }
}

/// Whether this `endif::[]` ends a conditional on the first line of this cell's text
fn ends_first_line(text: &str, endif: &str) -> bool {
    let first = text.split('\n').next().unwrap_or_default();
    let lines = format!("{}\n{endif}", first.trim_start_matches([' ', '\t']));
    Conditional::at_start(&lines)
        .is_some_and(|conditional| conditional.body_offset == 1 && conditional.is_closed)
}

/// A literal cell's text, without the blank lines around it
fn literal_text(source: &str, location: &[Location]) -> Vec<Inline> {
    let text: String = source
        .split_inclusive('\n')
        .map(|line| match is_escaped_line(line.trim_end()) {
            true => &line[1..],
            false => line,
        })
        .collect();
    let text = text.replace("\\|", "|");
    let text = text.trim_end();
    let text = text.trim_start_matches('\n');
    if text.is_empty() {
        return vec![];
    }
    vec![Inline::InlineLiteral(InlineLiteral::new(
        InlineLiteralName::Text,
        text.to_string(),
        location.to_vec(),
    ))]
}
