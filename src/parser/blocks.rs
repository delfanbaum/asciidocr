//! Blocks: sections, delimited blocks, tables, admonitions, breaks, block images and the
//! attribute lines above blocks

use std::collections::VecDeque;

use log::warn;

use crate::graph::asg::Doctype;
use crate::scanner::{Token, TokenKind, TokenType, width};
use crate::{errors::ParserError, scanner::Scanner};
use crate::{
    graph::metadata::target_and_attrs_from_token,
    graph::{
        asg::Asg,
        blocks::{
            Block, BlockMacro, BlockMacroName, Break, CellSource, Heading, LeafBlock,
            LeafBlockName, ParentBlock, ParentBlockName, Section, TableCell,
        },
        header::Header,
        location::Location,
        metadata::ElementMetadata,
        sections::Numbering,
    },
};

use super::{HeaderLine, Parser};

/// Reports a delimited block that has no closing delimiter
fn warn_unclosed(block: &Block) {
    let line = block.locations().first().map_or(0, |start| start.line);
    warn!("Line {line}: Delimited block is never closed; it runs to the end of the document");
}

/// Whether this block is one that the delimiter (read as a new block) would close, if it is open:
/// one of the same kind, whose delimiter is as long
fn is_closed_by(block: &Block, delimiter: &ParentBlock) -> bool {
    matches!(
        block,
        // (its style may have made it another kind than its delimiter does)
        Block::ParentBlock(open)
            if !open.delimiter.is_empty() && open.delimiter == delimiter.delimiter
    )
}

/// The kind of block that this style makes of an open block or a paragraph, which hold other blocks.
/// (An abstract is an open block in the ASG)
pub(super) fn styled_parent(style: Option<&str>) -> Option<ParentBlockName> {
    match style? {
        "quote" => Some(ParentBlockName::Quote),
        "sidebar" => Some(ParentBlockName::Sidebar),
        "example" => Some(ParentBlockName::Example),
        "abstract" => Some(ParentBlockName::Open),
        _ => None,
    }
}

/// The kind of verbatim block (or verse) that this style makes of a block with this delimiter, if
/// it isn't the delimiter's own
pub(super) fn styled_leaf(delimiter: TokenType, style: Option<&str>) -> Option<LeafBlockName> {
    match (delimiter, style?) {
        (TokenType::OpenBlock | TokenType::LiteralBlock, "source" | "listing") => {
            Some(LeafBlockName::Listing)
        }
        (TokenType::OpenBlock | TokenType::SourceBlock, "literal") => Some(LeafBlockName::Literal),
        (TokenType::OpenBlock, "pass") => Some(LeafBlockName::Pass),
        (TokenType::OpenBlock, "verse") => Some(LeafBlockName::Verse),
        _ => None,
    }
}

/// How the text of this kind of block is read (see `open_parse_after_as_text_type`): as in a block
/// with this kind of delimiter
pub(super) fn text_mode(name: &LeafBlockName) -> TokenType {
    match name {
        LeafBlockName::Listing => TokenType::SourceBlock,
        LeafBlockName::Literal => TokenType::LiteralBlock,
        LeafBlockName::Pass => TokenType::PassthroughBlock,
        _ => TokenType::QuoteVerseBlock,
    }
}

/// The deepest section level, an `h6` in HTML
const MAX_SECTION_LEVEL: i32 = 5;

impl Parser {
    pub(super) fn parse_block_anchor_attributes(
        &mut self,
        token: Token,
    ) -> Result<(), ParserError> {
        self.add_metadata_from_token(token);
        self.force_new_block = true;
        Ok(())
    }

    /// parses element attribute lists into self.block_metadata, which then is applied later
    pub(super) fn parse_block_element_attributes(
        &mut self,
        token: Token,
    ) -> Result<(), ParserError> {
        if ["[stem]", "[latexmath]", "[asciimath]"].contains(&token.lexeme.as_str()) {
            warn!(
                "Line {}: Equations ({}) are not supported",
                token.line, token.lexeme
            );
        }
        self.add_metadata_from_token(token);
        self.force_new_block = true;
        Ok(())
    }

    pub(super) fn parse_thematic_break(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        self.ignore_attributes_above_break();
        self.add_to_block_stack_or_graph(
            asg,
            Block::Break(Break::new(
                crate::graph::blocks::BreakVariant::Thematic,
                token.locations(),
            )),
        )
    }

    pub(super) fn parse_page_break(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        self.ignore_attributes_above_break();
        self.add_to_block_stack_or_graph(
            asg,
            Block::Break(Break::new(
                crate::graph::blocks::BreakVariant::Page,
                token.locations(),
            )),
        )
    }

    /// Like Asciidoctor, attributes and a title above a break do nothing (nor do they pass to the
    /// next block)
    fn ignore_attributes_above_break(&mut self) {
        self.metadata = None;
        self.block_title = None;
        self.pending_admonition = None;
    }

    /// Only a paragraph under a `[NOTE]` is a list item's without a `+`: as in Asciidoctor, a
    /// delimited block there ends the list
    pub(super) fn detach_delimited_block_from_label(&mut self, next: TokenType) {
        if !self.label_attached
            || matches!(
                next.kind(),
                TokenKind::NewLine | TokenKind::Comment | TokenKind::BlockAttributes
            )
        {
            return;
        }
        self.label_attached = false;
        if next.kind() == TokenKind::Delimiter
            && let Some(scope) = self.lists.active(self.block_stack.len())
        {
            scope.attach_next = false;
        }
    }

    // Comments
    pub(super) fn parse_comment(&self) -> Result<(), ParserError> {
        // for now, do nothing
        Ok(())
    }

    //fn parse_block_label(&mut self, token: Token, asg: &mut Asg) {}

    pub(super) fn parse_title(&mut self, token: Token, asg: &mut Asg) -> Result<(), ParserError> {
        // Check offsets
        if self.level_offset != 0 {
            return self.parse_section_headings(token, asg);
        }

        // the title can have comments, attribute entries and blank lines above it, but no content
        if self.document_header.is_none()
            && asg.header.is_none()
            && asg.blocks.is_empty()
            && self.block_stack.is_empty()
            && self.lists.is_empty()
            && self.inline_stack.is_empty()
        {
            self.in_block_line = true;
            // the newlines above the title aren't part of it
            self.dangling_newline = None;
            self.header_line = HeaderLine::Title;
            self.header_line_text.clear();
            // (they would otherwise end up on the first block)
            if self.metadata.take().is_some() {
                warn!(
                    "Line {}: Attributes above the document title are not supported; ignoring them",
                    token.line
                );
            }
            let mut header = Header::new();
            header.location.extend(token.locations());

            self.document_header = Some(header);
            Ok(())
        } else {
            self.parse_section_headings(token, asg)
        }
    }

    pub(super) fn parse_section_headings(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        self.drop_admonition_label();
        let level = self.get_heading_level(&token)?;
        // like Asciidoctor, report it and carry on (only a book may have these, as parts)
        if level == 0 && asg.doctype != Doctype::Book {
            warn!(
                "Line {}: Level 0 headings are only allowed at the top of a document",
                token.line
            );
        }

        if self.discrete_pending() {
            return self.open_discrete_heading(level, token, asg);
        }

        // if the last section is at the same level, we need to push that up, otherwise the
        // accordion effect gets screwy with section levels
        if let Some(Block::Section(_)) = self.block_stack.last() {
            self.add_last_to_block_stack_or_graph(asg)?
        }
        //if let Some(Block::Section(last_section)) = self.block_stack.last() {
        //    if last_section.level >= level {
        //        self.add_last_to_block_stack_or_graph(asg)
        //    }
        //}
        // add the new section to the stack
        let mut section = Section::new("".to_string(), level, token.first_location());
        section.numbering = Numbering::from_attributes(&self.document_attributes);
        self.push_block_to_stack(Block::Section(section))?;
        // let us know we're in a block line
        self.in_block_line = true;
        self.section_title_open = true;
        // clear any dangling newlines, since we don't want these added to the title
        self.dangling_newline = None;
        // let us know that we want to add to the section title for a little bit
        self.force_new_block = false;
        Ok(())
    }

    /// Whether the attributes waiting for a block say a heading is a discrete one
    pub(super) fn discrete_pending(&self) -> bool {
        self.metadata.as_ref().is_some_and(|metadata| {
            metadata
                .attributes
                .get("positional_1")
                .is_some_and(|style| style == "discrete" || style == "float")
        })
    }

    /// A discrete heading takes the rest of its line, as a section's does, and is then complete
    /// (see `parse_new_line_char`)
    fn open_discrete_heading(
        &mut self,
        level: usize,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        self.add_inlines_to_block_stack()?;
        self.emit_completed_block(asg)?;
        self.push_block_to_stack(Block::Heading(Heading::new(level, token.first_location())))?;
        self.in_block_line = true;
        self.section_title_open = true;
        self.dangling_newline = None;
        self.force_new_block = false;
        Ok(())
    }

    /// Returns the level of a heading, with the level offset applied. Like Asciidoctor, an
    /// offset never stops the conversion; a level it puts out of range is brought into it
    fn get_heading_level(&self, token: &Token) -> Result<usize, ParserError> {
        let level: i32 = match token.token_type() {
            TokenType::Heading1 => 0,
            TokenType::Heading2 => 1,
            TokenType::Heading3 => 2,
            TokenType::Heading4 => 3,
            TokenType::Heading5 => 4,
            TokenType::Heading6 => 5,
            _ => {
                return Err(ParserError::InternalError(
                    self.line,
                    "Inavlid token given to parse_section_headings".to_string(),
                ));
            }
        };
        let level = level.saturating_add(self.level_offset);
        if level > MAX_SECTION_LEVEL {
            warn!(
                "Line {}: Heading level {level} is out of range; using {MAX_SECTION_LEVEL}",
                token.line
            );
        }
        // (a level below 0 is reported as the level 0 it becomes)
        Ok(level.clamp(0, MAX_SECTION_LEVEL) as usize)
    }

    pub(super) fn parse_admonition_para_syntax(&mut self, token: Token) -> Result<(), ParserError> {
        self.pending_label = token.is_admonition_label_line().then(|| {
            token
                .lexeme
                .chars()
                .skip(1)
                .take_while(char::is_ascii_alphabetic)
                .collect()
        });
        // attributes on the label line (`[NOTE,id=x]`) join those of the lines around it
        if let Some(label) = ElementMetadata::new_admonition_meta_from_token(&token) {
            self.metadata
                .get_or_insert_with(|| ElementMetadata {
                    location: token.locations(),
                    line: token.line,
                    ..Default::default()
                })
                .add_label_metadata(label);
        }
        let mut admonition = ParentBlock::new_from_token(token)?;
        // a block title above an inline-style admonition (`NOTE: text`) belongs to the admonition
        if let Some(title) = self.block_title.take() {
            admonition.title = title;
        }
        // the admonition holds the paragraph that follows (see `add_inlines_to_block_stack`), or
        // the delimited block (see `open_pending_admonition`). It isn't pushed onto the block
        // stack yet, so that a paragraph in a list item is still the item's
        self.pending_admonition = Some(admonition);
        Ok(())
    }

    /// Drops a `[NOTE]` that is above something it can't make an admonition of: as in
    /// Asciidoctor, only a paragraph, an example or an open block can be one. The rest of its
    /// attributes (an ID, say) are the block's
    pub(super) fn drop_admonition_label(&mut self) {
        if self.pending_label.take().is_some() {
            self.pending_admonition = None;
        }
    }

    /// `[NOTE]` above a list is the list's role, as in Asciidoctor. (`NOTE:` with nothing after it
    /// is dropped)
    pub(super) fn drop_admonition_above_list(&mut self) {
        if let Some(label) = self.pending_label.take()
            && self.pending_admonition.is_some()
        {
            self.metadata
                .get_or_insert_with(ElementMetadata::default)
                .roles
                .push(label);
        }
        self.pending_admonition = None;
    }

    /// A `[NOTE]` directly under a list item's text is the item's, as if a `+` came before it
    pub(super) fn attach_admonition_to_list_item(
        &mut self,
        line: usize,
    ) -> Result<(), ParserError> {
        let depth = self.block_stack.len();
        if self.lists.active(depth).is_some_and(|scope| {
            !scope.after_blank && !scope.attach_next && !scope.has_description_list()
        }) {
            self.dangling_newline = None;
            self.parse_block_continuation(line)?;
            self.label_attached = true;
        }
        Ok(())
    }

    /// An admonition with nothing after it (`NOTE:` then a blank line) is empty
    pub(super) fn add_empty_admonition(&mut self, asg: &mut Asg) -> Result<(), ParserError> {
        // (a `[NOTE]` waits for its block, whatever blank lines are in between)
        if self.pending_label.is_some() {
            return Ok(());
        }
        match self.pending_admonition.take() {
            Some(admonition) => {
                let mut admonition = Block::ParentBlock(admonition);
                if let Some(metadata) = self.metadata.take() {
                    admonition.add_metadata(metadata)?;
                }
                self.add_to_block_stack_or_graph(asg, admonition)
            }
            None => Ok(()),
        }
    }

    /// `[NOTE]` above a delimited block: the admonition holds the block, once it is complete (see
    /// `wrap_in_admonition`). It stays off the block stack, so that a list item the block is
    /// attached to is still the open one when the block closes.
    fn open_pending_admonition(&mut self) {
        if let Some(admonition) = self.pending_admonition.take() {
            self.admonitions_around_blocks
                .push((self.block_stack.len(), admonition));
        }
    }

    /// A delimited block that is complete goes into the admonition opened with it, if any (its
    /// depth is the block stack's once the block is off it)
    pub(super) fn wrap_in_admonition(&mut self, block: Block) -> Result<Block, ParserError> {
        match self.admonitions_around_blocks.last() {
            Some((depth, _)) if *depth == self.block_stack.len() => {
                let Some((_, admonition)) = self.admonitions_around_blocks.pop() else {
                    return Ok(block);
                };
                let mut admonition = Block::ParentBlock(admonition);
                admonition.push_block(block)?;
                Ok(admonition)
            }
            _ => Ok(block),
        }
    }

    pub(super) fn parse_block_image(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        self.drop_admonition_label();
        let (target, metadata) = target_and_attrs_from_token(&token)?;
        let target = self.image_target(token.line, target);
        let image_block = BlockMacro::new_image_block(target, metadata, token.locations());
        self.add_block_macro(image_block, asg)
    }

    pub(super) fn parse_toc_macro(
        &mut self,
        mut token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        // as in Asciidoctor, a line of a paragraph is no macro
        if !self.inline_stack.is_empty() {
            token.make_text();
            return self.parse_text(token);
        }
        self.drop_admonition_label();
        if !asg.toc.wants_macro() {
            warn!(
                "Line {}: The toc:: block macro does nothing without \":toc: macro\" in the document header",
                token.line
            );
        }
        let (target, metadata) = target_and_attrs_from_token(&token)?;
        let toc = BlockMacro::new(BlockMacroName::Toc, target, metadata, token.locations());
        self.add_block_macro(toc, asg)
    }

    /// Adds a block macro, with the attributes and the title above it
    fn add_block_macro(&mut self, mut block: BlockMacro, asg: &mut Asg) -> Result<(), ParserError> {
        if let Some(metadata) = self.metadata.take() {
            block = block.add_metadata(&metadata);
        }
        if let Some(caption) = self.block_title.take() {
            block.caption = caption;
        }
        self.add_to_block_stack_or_graph(asg, Block::BlockMacro(block))
    }

    /// Works out what the attributes above a listing say about it
    pub(super) fn apply_listing_attributes(&mut self) {
        if let Some(metadata) = &mut self.metadata {
            metadata.apply_listing_style();
        }
        // (a comment block is parsed as a listing, but has no use for a language)
        if self.open_parse_after_as_text_type != Some(TokenType::CommentBlock)
            && let Some(language) = self.document_attributes.get("source-language")
            && !language.is_empty()
        {
            self.metadata
                .get_or_insert_default()
                .set_default_language(language);
        }
    }

    /// Whether this is the closing delimiter of a block whose style makes it another kind than its
    /// delimiter does (`[source]` above `....`, say)
    pub(super) fn closes_styled_leaf(&self, token: &Token) -> bool {
        token.token_type().kind() == TokenKind::Delimiter
            && self
                .open_parse_after_as_text_type
                .is_some_and(|mode| mode != token.token_type())
            && matches!(
                self.block_stack.last(),
                Some(Block::LeafBlock(LeafBlock { delimiter: Some(delimiter), .. }))
                    if *delimiter == token.text()
            )
    }

    pub(super) fn parse_delimited_leaf_block(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        if self.open_parse_after_as_text_type.is_some() {
            // ensure inlines are added appropriately
            self.add_inlines_to_block_stack()?;
            match self.block_stack.pop() {
                Some(mut open_leaf) => {
                    open_leaf.add_locations(token.locations().clone());
                    if let Block::LeafBlock(leaf) = &mut open_leaf {
                        leaf.trim_delimiter_newlines();
                    }
                    self.complete_block(open_leaf, asg)?;
                    self.open_parse_after_as_text_type = None;
                    Ok(())
                }
                None => Err(ParserError::OpenParse(token.line)),
            }
        } else {
            let is_comment = token.token_type() == TokenType::CommentBlock;
            let style = self.metadata.as_ref().and_then(ElementMetadata::style);
            let mut block = match styled_leaf(token.token_type(), style) {
                Some(name) => {
                    self.open_parse_after_as_text_type = Some(text_mode(&name));
                    LeafBlock::new_delimited_block(token, name)
                }
                None => {
                    self.open_parse_after_as_text_type = Some(token.token_type());
                    LeafBlock::new_from_token(token)?
                }
            };
            // a pending block title belongs to this block (and must not linger, or it will
            // swallow the inlines that follow)
            if let Some(title) = self.block_title.take() {
                block.title = title;
            }
            // (a comment is no block for a `[NOTE]` to be above)
            if !is_comment {
                self.drop_admonition_label();
            }
            // the block is open (it takes the text that follows), so even after a `+` it stays
            // on the stack until it closes; only then is it attached
            self.open_pending_admonition();
            if block.name == LeafBlockName::Listing {
                self.apply_listing_attributes();
            }
            self.push_block_to_stack(Block::LeafBlock(block))?;
            // note that we're to just add
            self.force_new_block = false;
            Ok(())
        }
    }

    pub(super) fn parse_delimited_parent_block(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let delimiter_line = token.first_location().line;
        let mut block = ParentBlock::new_from_token(token)?;
        // clear the dangling newline
        self.dangling_newline = None;

        if self.block_title.is_some() {
            block.title = self.block_title.as_ref().unwrap().clone();
            self.block_title = None;
        }

        if self.is_open_delimited_block(&block) {
            // like Asciidoctor, blocks inside it that were never closed end with it
            while let Some(parent_block_idx) = self.innermost_open_block() {
                if is_closed_by(&self.block_stack[parent_block_idx], &block) {
                    return self.close_delimited_block(parent_block_idx, Some(block.location), asg);
                }
                let line = self.open_delimited_block_lines.last().unwrap_or(&0);
                warn!(
                    "Line {line}: Delimited block is never closed; it ends with the block around it"
                );
                self.close_delimited_block(parent_block_idx, None, asg)?;
            }
        }
        // note the open block line
        self.open_delimited_block_lines.push(delimiter_line);
        self.open_delimited_block_files.push(
            block
                .location
                .first()
                .map(|start| start.file.clone())
                .unwrap_or_default(),
        );
        let style = self.metadata.as_ref().and_then(ElementMetadata::style);
        if block.name == ParentBlockName::Open
            && let Some(name) = styled_parent(style)
        {
            block.name = name;
        }
        if !matches!(block.name, ParentBlockName::Example | ParentBlockName::Open) {
            self.drop_admonition_label();
        }
        // a title under the label is the admonition's, like one above it
        if let Some(admonition) = &mut self.pending_admonition
            && self.pending_label.is_some()
            && !block.title.is_empty()
        {
            admonition.title = std::mem::take(&mut block.title);
        }
        // the attributes above are the admonition's, if there is one
        if let Some(admonition) = &mut self.pending_admonition
            && let Some(metadata) = self.metadata.take()
        {
            admonition.metadata = Some(metadata).filter(|metadata| !metadata.is_empty());
        }
        self.open_pending_admonition();
        self.push_block_to_stack(Block::ParentBlock(block))?;
        if let Some(Block::ParentBlock(block)) = self.block_stack.last()
            && block.name == ParentBlockName::Table
        {
            self.table_has_source_columns = block.has_source_columns();
        }
        Ok(())
    }

    /// Whether a delimited block with this one's delimiter is still open
    fn is_open_delimited_block(&self, delimiter: &ParentBlock) -> bool {
        self.block_stack
            .iter()
            .filter(|open| is_closed_by(open, delimiter))
            .filter_map(|open| open.locations().into_iter().next())
            .any(|start| {
                self.open_delimited_block_lines
                    .iter()
                    .zip(&self.open_delimited_block_files)
                    .any(|(line, file)| start.line == *line && &start.file == file)
            })
    }

    /// Where the innermost delimited block that is still open is on the block stack: the one that
    /// opened on the line (in the file) `open_delimited_block_lines` ends with (other parent
    /// blocks on the stack, a sidebar that has closed inside an example, say, are complete, and
    /// waiting for the example to close)
    fn innermost_open_block(&self) -> Option<usize> {
        let line = *self.open_delimited_block_lines.last()?;
        let file = self.open_delimited_block_files.last()?;
        self.block_stack.iter().rposition(|parent_block| {
            matches!(parent_block, Block::ParentBlock(open)
            if open.location.first().is_some_and(|start| {
                start.line == line && &start.file == file
            }))
        })
    }

    /// Closes the delimited block at this place on the block stack, with the blocks above it as
    /// its contents. `end` is where its closing delimiter is; without one, the block ends where
    /// its contents do
    fn close_delimited_block(
        &mut self,
        parent_block_idx: usize,
        end: Option<Vec<Location>>,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        // close any dangling inlines BEFORE opening the delimited block lines (while the open
        // block is still on the stack, so they can't go to a list outside it)
        self.add_inlines_to_block_stack()?;
        // (nothing is left in the block for a `[NOTE]` to be above)
        self.drop_admonition_label();
        // the closing delimiter normally closes the lists inside the block already; any left open
        // (inside a block that was never closed, say) are collected with the rest of the block's
        // contents
        for (depth, list) in self.lists.close_deeper_than(parent_block_idx)? {
            let position = depth.min(self.block_stack.len());
            self.block_stack.insert(position, list);
        }
        let Block::ParentBlock(mut matched) = self.block_stack.remove(parent_block_idx) else {
            return Err(ParserError::ParentBlock(self.line));
        };
        // remove the open delimiter line from the count and confirm we're nested properly
        let Some(line) = self.open_delimited_block_lines.pop() else {
            return Err(ParserError::DelimitedBlock(matched.opening_line()?));
        };
        self.open_delimited_block_files.pop();
        if line != matched.opening_line()? {
            warn!("Error nesting delimited blocks, see line {}", line)
        }
        // update the final location
        let is_closed = end.is_some();
        if let Some(end) = end {
            matched.location = Location::reconcile(matched.location.clone(), end);
        }
        // collect subsequent blocks to be added to the parent block
        let mut blocks_to_add = VecDeque::from_iter(self.block_stack.drain(parent_block_idx..));
        //
        let mut delimited_block = Block::ParentBlock(matched);
        while !blocks_to_add.is_empty() {
            delimited_block.push_block(blocks_to_add.pop_front().unwrap())?
        }
        if !is_closed {
            delimited_block.consolidate_locations();
        }
        if delimited_block.is_table() {
            let starts_with_blank_line = std::mem::take(&mut self.table_starts_with_blank_line);
            delimited_block.consolidate_table_info(starts_with_blank_line)?;
            self.parse_cell_sources(&mut delimited_block, asg)?;
        }
        self.complete_block(delimited_block, asg)
    }

    /// Throws away the open comment block and its text
    pub(super) fn discard_comment_block(&mut self) {
        self.inline_stack.clear();
        self.block_stack.pop();
        self.force_new_block = true;
        self.open_parse_after_as_text_type = None;
    }

    /// A comment block still open at the end of the document is discarded, and reported
    pub(super) fn discard_unclosed_comment(&mut self) {
        if self.open_parse_after_as_text_type == Some(TokenType::CommentBlock)
            && let Some(comment) = self.block_stack.last()
        {
            warn_unclosed(comment);
            self.discard_comment_block();
        }
    }

    /// At the end of the document, closes the delimited blocks still open, innermost first, so
    /// that each holds what follows its opening delimiter, in order
    pub(super) fn close_unclosed_blocks(&mut self, asg: &mut Asg) -> Result<(), ParserError> {
        // a verbatim block (a listing, say) is the innermost one
        if self.open_parse_after_as_text_type.is_some()
            && let Some(leaf) = self.block_stack.last_mut()
        {
            warn_unclosed(leaf);
            if let Block::LeafBlock(leaf) = leaf {
                leaf.trim_delimiter_newlines();
            }
            // inside other blocks, it is complete before they are
            if !self.open_delimited_block_lines.is_empty()
                && let Some(mut leaf) = self.block_stack.pop()
            {
                self.open_parse_after_as_text_type = None;
                leaf.consolidate_locations();
                self.complete_block(leaf, asg)?;
            }
        }
        while let Some(parent_block_idx) = self.innermost_open_block() {
            warn_unclosed(&self.block_stack[parent_block_idx]);
            self.close_delimited_block(parent_block_idx, None, asg)?;
        }
        Ok(())
    }

    /// The length of the innermost open delimited block's delimiter, if that block is a table
    pub(super) fn open_table_delimiter(&self) -> Option<usize> {
        if !self.in_open_table() {
            return None;
        }
        let table = &self.block_stack[self.innermost_open_block()?];
        table.delimiter().map(str::len)
    }

    /// Whether the innermost open delimited block is a table
    pub(super) fn in_open_table(&self) -> bool {
        let (Some(line), Some(file)) = (
            self.open_delimited_block_lines.last(),
            self.open_delimited_block_files.last(),
        ) else {
            return false;
        };
        self.block_stack.iter().rev().any(|block| {
            block.is_table()
                && block
                    .locations()
                    .first()
                    .is_some_and(|start| start.line == *line && &start.file == file)
        })
    }

    pub(super) fn parse_table_cell(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        // the text after the cell's `|`, which can have a specifier (`2+`) before it
        let text = token.text();
        let (specifier, contents) = text.split_once('|').unwrap_or(("", &text));
        let cell_contents = contents.replace("\\|", "|");
        let cell_line = token.first_location().line;
        let cell_col = token.first_location().col + width(specifier);

        // text on the lines since the last cell is the rest of that cell's
        if matches!(self.block_stack.last(), Some(Block::TableCell(_))) {
            self.add_inlines_to_block_stack()?;
        }
        let mut cell = TableCell::new_from_token(token);
        if self.table_has_source_columns || cell.asks_for_source() {
            cell.source = Some(CellSource {
                text: contents.to_string(),
                column: cell_col,
                last_line: cell_line,
                kept_ends: vec![],
            });
            self.dangling_newline = None;
            return self.push_block_to_stack(Block::TableCell(cell));
        }
        self.push_block_to_stack(Block::TableCell(cell))?;

        // create new inlines from the stack, clearing any dangling newlines
        self.dangling_newline = None;
        for result in Scanner::new_fragment(&cell_contents) {
            match result {
                Ok(mut inline_token) => {
                    // update the line numbering for the token to match the table cell mathematically, in
                    // case my vague memory of multi-line cells is correct
                    inline_token.update_token_loc_offsets_by(cell_line, cell_col);
                    // the cell is scanned as if it started a line, but its text is only text
                    // (see `token_into`), a `|` that was escaped included, and an include,
                    // which is only one at the start of a line of the document
                    if matches!(
                        inline_token.token_type(),
                        TokenType::TableCell | TokenType::Include
                    ) {
                        inline_token.make_text();
                    }
                    self.token_into(inline_token, asg)?;
                }
                Err(e) => return Err(ParserError::Scanner(e)),
            }
        }
        // clear all the things to ensure inlines get added appropriately
        self.in_block_line = false;
        self.force_new_block = false;
        // then add them to the stack, i.e., to the recently added TableCell
        self.add_inlines_to_block_stack()?;
        Ok(())
    }
}
