//! Blocks: sections, paragraphs, delimited blocks, tables and so on

use log::warn;
use std::{collections::HashMap, fmt::Display};

use serde::Serialize;

use crate::errors::BlockError;
use crate::graph::{
    NodeTypes,
    ids::{IdSettings, TakenIds, generate_id, title_for_id},
    inlines::{
        Inline, InlineRefVariant, InlineSpan, InlineSpanForm, InlineSpanVariant, take_title_anchor,
    },
    lists::{DList, DListItem, List, ListItem},
    location::Location,
    metadata::ElementMetadata,
    sections::{Numbering, SectionKind},
    tables::{
        CellSpecifier, CellStyle, HorizontalAlignment, VerticalAlignment, is_default, is_one,
    },
};
use crate::scanner::{Token, TokenType};

/// Blocks Enum, containing all possible document blocks
#[derive(Serialize, PartialEq, Clone, Debug)]
#[serde(untagged)]
#[non_exhaustive]
pub enum Block {
    /// A section: a heading and what is under it
    Section(Section),
    /// A `[discrete]` (or `[float]`) heading, which is no section: nothing is under it
    Heading(Heading),
    /// An ordered or unordered list
    List(List),
    /// An item of a [`Block::List`]
    ListItem(ListItem),
    /// A description list (`term:: description`)
    DList(DList),
    /// An item of a [`Block::DList`]
    DListItem(DListItem),
    /// A page break or thematic break
    Break(Break),
    /// A block macro, such as a block image
    BlockMacro(BlockMacro),
    /// A block that holds text: a paragraph, listing, verse, etc.
    LeafBlock(LeafBlock),
    /// Parent blocks also include admonition elements
    ParentBlock(ParentBlock),
    /// Tables aren't explicitly specified in the official schema yet, so this is a temporary
    /// workaround for convenience
    TableCell(TableCell),
}

impl Display for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Block::Section(_) => write!(f, "Section"),
            Block::Heading(_) => write!(f, "Heading"),
            Block::List(_) => write!(f, "List"),
            Block::ListItem(_) => write!(f, "ListItem"),
            Block::DList(_) => write!(f, "DList"),
            Block::DListItem(_) => write!(f, "DListItem"),
            Block::Break(_) => write!(f, "Break"),
            Block::BlockMacro(_) => write!(f, "BlockMacro"),
            Block::LeafBlock(_) => write!(f, "LeafBlock"),
            Block::ParentBlock(_) => write!(f, "ParentBlock"),
            Block::TableCell(_) => write!(f, "TableCell"),
        }
    }
}

impl Block {
    pub(crate) fn push_block(&mut self, block: Block) -> Result<(), BlockError> {
        match self {
            Block::Section(section) => {
                if block.is_section() {
                    if let Some(possible_section) = section.blocks.last_mut() {
                        // only a (higher-level) section can contain this section; other blocks
                        // that take children (sidebars, tables, etc.) are complete by now
                        if possible_section.is_section()
                            && possible_section.takes_block_of_type(&block)
                        {
                            possible_section.push_block(block)?;
                        } else {
                            section.blocks.push(block);
                        }
                    } else {
                        section.blocks.push(block);
                    }
                } else {
                    section.blocks.push(block)
                }
            }
            Block::List(list) => list.add_item(block),
            Block::DList(list) => list.add_item(block),
            Block::ListItem(list_item) => list_item.blocks.push(block),
            Block::DListItem(list_item) => list_item.blocks.push(block),
            Block::ParentBlock(parent_block) => {
                if matches!(block, Block::ListItem(_)) {
                    let Some(last) = parent_block.blocks.last_mut() else {
                        return Err(BlockError::DanglingList);
                    };
                    if matches!(last, Block::List(_)) {
                        last.push_block(block)?;
                        last.consolidate_locations();
                    } else {
                        return Err(BlockError::DanglingList);
                    }
                } else if matches!(parent_block.name, ParentBlockName::Table)
                    && !matches!(block, Block::TableCell(_))
                {
                    // sanity-guard
                    return Err(BlockError::TableCell);
                } else {
                    parent_block.blocks.push(block)
                }
            }
            _ => return Err(BlockError::NotImplemented(format!("{}", self))),
        }
        self.consolidate_locations();
        Ok(())
    }

    pub(crate) fn takes_inlines(&self) -> bool {
        matches!(
            self,
            Block::Section(_)
                | Block::Heading(_)
                | Block::LeafBlock(_)
                | Block::ListItem(_)
                | Block::DListItem(_)
                | Block::TableCell(_)
        )
    }

    pub(crate) fn push_inline(&mut self, inline: Inline) -> Result<(), BlockError> {
        match self {
            Block::Section(section) => section.inlines.push(inline),
            Block::Heading(heading) => heading.inlines.push(inline),
            Block::LeafBlock(block) => block.inlines.push(inline),
            Block::ListItem(list_item) => list_item.add_inline(inline),
            Block::DListItem(list_item) => list_item.add_inline(inline),
            Block::TableCell(table_cell) => table_cell.push_inline(inline),
            _ => return Err(BlockError::NotImplemented(format!("{}", self))),
        }
        Ok(())
    }

    pub(crate) fn takes_block_of_type(&self, block: &Block) -> bool {
        match self {
            Block::Section(check) => {
                if let Some(block_level) = block.level_check() {
                    // higher-level sections can take lower-level sections
                    check.level < block_level
                } else {
                    true
                }
            }
            Block::List(_) => matches!(block, Block::ListItem(_)),
            Block::DList(_) => matches!(block, Block::DListItem(_)),
            Block::ParentBlock(_) | Block::ListItem(_) | Block::DListItem(_) => true,
            _ => false,
        }
    }

    /// Whether this is a section
    pub fn is_section(&self) -> bool {
        matches!(self, Block::Section(_))
    }

    pub(crate) fn is_source_block(&self) -> bool {
        match self {
            Block::LeafBlock(block) => block.name == LeafBlockName::Listing,
            _ => false,
        }
    }

    pub(crate) fn level_check(&self) -> Option<usize> {
        match self {
            Block::Section(section) => Some(section.level),
            _ => None,
        }
    }

    /// Whether this is a list item (of an ordered or unordered list)
    pub fn is_list_item(&self) -> bool {
        matches!(self, Block::ListItem(_))
    }

    /// Whether this is a table
    pub fn is_table(&self) -> bool {
        if let Block::ParentBlock(parent_block) = self {
            parent_block.name == ParentBlockName::Table
        } else {
            false
        }
    }

    /// A delimited block's delimiter, as written, if it holds blocks
    pub(crate) fn delimiter(&self) -> Option<&str> {
        match self {
            Block::ParentBlock(block) => Some(&block.delimiter),
            _ => None,
        }
    }

    /// Works out a table's columns and whether its first row is a header.
    /// `starts_with_blank_line`: there is one right after its opening delimiter
    pub(crate) fn consolidate_table_info(
        &mut self,
        starts_with_blank_line: bool,
    ) -> Result<(), BlockError> {
        let Block::ParentBlock(table) = self else {
            return Err(BlockError::IncorrectCall);
        };
        let Some(first_cell) = table.blocks.first() else {
            // (`cols` still has to be a number)
            if let Some(metadata) = &table.metadata
                && metadata.attributes.contains_key("cols")
            {
                table.set_columns(0);
            }
            return Ok(());
        };
        let first_cell_start = first_cell.locations().first().cloned().unwrap_or_default();
        let first_cell_line = first_cell_start.line;
        // the first row is the cells on the first line, and on the lines a cell there runs onto
        let mut first_row_end = first_cell_line;
        let mut cells_in_first_row = 0;
        let mut columns_in_first_row = 0;
        for cell in &table.blocks {
            let start = cell.locations().first().cloned().unwrap_or_default();
            // (an included file counts its own lines)
            if start.file != first_cell_start.file
                || !(first_cell_line..=first_row_end).contains(&start.line)
            {
                break;
            }
            cells_in_first_row += 1;
            if let Block::TableCell(cell) = cell {
                columns_in_first_row += cell.specifier.repeats * cell.colspan;
                if let Some(source) = &cell.source {
                    first_row_end = first_row_end.max(source.last_line);
                }
            }
            first_row_end = cell
                .inlines()
                .iter()
                .flat_map(|inline| inline.locations())
                .map(|location| location.line)
                .fold(first_row_end, usize::max);
        }
        // (this can't go by the lines' numbers: comments, conditionals and includes have lines too)
        let blank_line_after = matches!(
            table.blocks.get(cells_in_first_row - 1),
            Some(Block::TableCell(cell)) if cell.before_blank_line
        );
        // `[%header]`, `[options="header"]` or `[opts="header"]`
        let asks_for = |wanted: &str| {
            table
                .metadata
                .as_ref()
                .is_some_and(|metadata| metadata.has_option(wanted))
        };
        // an implicit header: a first row on one line, directly under the
        // delimiter, with a blank line after it
        let implicit_header = !starts_with_blank_line
            && first_row_end == first_cell_line
            && blank_line_after
            && !asks_for("noheader");
        // or one asked for: `[%header]` or `[options="header"]`
        let explicit_header = asks_for("header");
        if implicit_header || explicit_header {
            table
                .metadata
                .get_or_insert_with(ElementMetadata::default)
                .options
                .push("header".to_string());
        }
        let columns = table.set_columns(columns_in_first_row);
        table.repeat_cells();
        table.fit_spans();
        table.set_appearances(&columns);
        Ok(())
    }

    /// The block's attributes, roles and options, if it was given any
    pub fn metadata(&self) -> Option<&ElementMetadata> {
        match self {
            Block::Section(block) => block.metadata.as_ref(),
            Block::Heading(block) => block.metadata.as_ref(),
            Block::List(block) => block.metadata.as_ref(),
            Block::ListItem(block) => block.metadata.as_ref(),
            Block::DList(block) => block.metadata.as_ref(),
            Block::DListItem(block) => block.metadata.as_ref(),
            Block::BlockMacro(block) => block.metadata.as_ref(),
            Block::LeafBlock(block) => block.metadata.as_ref(),
            Block::ParentBlock(block) => block.metadata.as_ref(),
            Block::TableCell(block) => block.metadata.as_ref(),
            Block::Break(_) => None,
        }
    }

    /// The title of a section, a delimited block that holds blocks, a list or description list, or
    /// a block macro (its caption); `None` for other blocks. A [`LeafBlock`]'s title is its
    /// `title` field
    pub fn title(&self) -> Option<Vec<Inline>> {
        match self {
            Block::Section(block) => Some(block.inlines.clone()),
            Block::Heading(block) => Some(block.inlines.clone()),
            Block::ParentBlock(block) => Some(block.title.clone()),
            Block::BlockMacro(block) => Some(block.caption.clone()),
            Block::List(block) => Some(block.title.clone()),
            Block::DList(block) => Some(block.title.clone()),
            Block::LeafBlock(block) => Some(block.title.clone()),
            _ => None,
        }
    }

    /// All the inlines of this block, followed down through the blocks inside it, in document
    /// order (including most blocks' titles)
    pub fn inlines(&self) -> Vec<Inline> {
        let mut inlines: Vec<Inline> = vec![];
        match self {
            // parents
            Block::Section(block) => {
                inlines.extend(block.inlines.clone());
                for child in block.blocks.iter() {
                    inlines.extend(child.inlines())
                }
            }
            Block::Heading(block) => inlines.extend(block.inlines.clone()),
            Block::ParentBlock(block) => {
                inlines.extend(block.title.clone());
                for child in block.blocks.iter() {
                    inlines.extend(child.inlines())
                }
            }
            Block::List(block) => {
                inlines.extend(block.title.clone());
                for child in block.items.iter() {
                    inlines.extend(child.inlines())
                }
            }
            Block::DList(block) => {
                inlines.extend(block.title.clone());
                for child in block.items.iter() {
                    inlines.extend(child.inlines())
                }
            }
            Block::ListItem(block) => {
                inlines.extend(block.principal.clone());
                for child in block.blocks.iter() {
                    inlines.extend(child.inlines())
                }
            }
            Block::DListItem(block) => {
                inlines.extend(block.principal.clone());
                for child in block.blocks.iter() {
                    inlines.extend(child.inlines())
                }
            }
            Block::LeafBlock(block) => {
                inlines.extend(block.title.clone());
                inlines.extend(block.inlines.clone())
            }
            Block::TableCell(block) => {
                inlines.extend(block.inlines.clone());
                for child in block.blocks.iter() {
                    inlines.extend(child.inlines())
                }
            }
            _ => {} // remaining blocks don't have inlines
        }

        inlines
    }
    pub(crate) fn inlines_mut(&mut self) -> Vec<&mut Inline> {
        let mut inlines: Vec<&mut Inline> = vec![];
        match self {
            // parents
            Block::Section(block) => {
                inlines.extend(block.inlines.iter_mut());
                for child in block.blocks.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::Heading(block) => inlines.extend(block.inlines.iter_mut()),
            Block::ParentBlock(block) => {
                inlines.extend(block.title.iter_mut());
                for child in block.blocks.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::List(block) => {
                inlines.extend(block.title.iter_mut());
                for child in block.items.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::DList(block) => {
                inlines.extend(block.title.iter_mut());
                for child in block.items.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::ListItem(block) => {
                inlines.extend(block.principal.iter_mut());
                for child in block.blocks.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::DListItem(block) => {
                inlines.extend(block.terms.iter_mut().flatten());
                inlines.extend(block.principal.iter_mut());
                for child in block.blocks.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::LeafBlock(block) => {
                inlines.extend(block.title.iter_mut());
                inlines.extend(block.inlines.iter_mut())
            }
            Block::TableCell(block) => {
                inlines.extend(block.inlines.iter_mut());
                for child in block.blocks.iter_mut() {
                    inlines.extend(child.inlines_mut())
                }
            }
            Block::BlockMacro(block) => inlines.extend(block.caption.iter_mut()),
            _ => {} // remaining blocks don't have inlines
        }

        inlines
    }

    /// The blocks directly inside this one (a section's, a list's items, ...)
    pub fn child_blocks(&self) -> &[Block] {
        match self {
            Block::Section(block) => &block.blocks,
            Block::ParentBlock(block) => &block.blocks,
            Block::List(block) => &block.items,
            Block::DList(block) => &block.items,
            Block::ListItem(block) => &block.blocks,
            Block::DListItem(block) => &block.blocks,
            Block::TableCell(block) => &block.blocks,
            _ => &[],
        }
    }

    /// Whether this is a paragraph or an open block in the `comment` style, which (as in
    /// Asciidoctor) comments it out
    fn is_commented_out(&self) -> bool {
        let can_be = match self {
            Block::LeafBlock(block) => matches!(block.name, LeafBlockName::Paragraph),
            Block::ParentBlock(block) => matches!(block.name, ParentBlockName::Open),
            _ => false,
        };
        can_be
            && self.metadata().is_some_and(|metadata| {
                metadata
                    .attributes
                    .get("positional_1")
                    .is_some_and(|style| style == "comment")
            })
    }

    /// The blocks directly inside this one, to change them
    pub(super) fn child_blocks_mut(&mut self) -> Option<&mut Vec<Block>> {
        match self {
            Block::Section(block) => Some(&mut block.blocks),
            Block::ParentBlock(block) => Some(&mut block.blocks),
            Block::List(block) => Some(&mut block.items),
            Block::DList(block) => Some(&mut block.items),
            Block::ListItem(block) => Some(&mut block.blocks),
            Block::DListItem(block) => Some(&mut block.blocks),
            Block::TableCell(block) => Some(&mut block.blocks),
            _ => None,
        }
    }

    /// A section's (or discrete heading's) ID: the one it was given, or the one generated for it
    pub fn section_id(&self) -> Option<String> {
        match self {
            Block::Section(section) => self.id().or_else(|| section.generated_id.clone()),
            Block::Heading(heading) => self.id().or_else(|| heading.generated_id.clone()),
            _ => None,
        }
    }

    /// Generates IDs for the sections in this block (itself included) that weren't given one, in
    /// document order, unique among the IDs in `taken` (which they are added to, as are the
    /// explicit IDs met on the way); each generated ID and its section's title go in `titles`, for
    /// cross references
    pub(crate) fn generate_section_ids(
        &mut self,
        settings: &IdSettings,
        taken: &mut TakenIds,
        titles: &mut HashMap<String, Vec<Inline>>,
    ) {
        if let Some(id) = self.id() {
            taken.insert(id);
        } else if settings.enabled {
            let heading = match self {
                Block::Section(section) => Some((&section.inlines, &mut section.generated_id)),
                Block::Heading(heading) => Some((&heading.inlines, &mut heading.generated_id)),
                _ => None,
            };
            if let Some((inlines, generated_id)) = heading {
                let id = generate_id(&title_for_id(inlines), settings);
                let id = taken.take_unique(id, settings);
                titles.insert(id.clone(), inlines.clone());
                *generated_id = Some(id);
            }
        }
        for child in self.child_blocks_mut().into_iter().flatten() {
            child.generate_section_ids(settings, taken, titles);
        }
    }

    /// Says what line this starts on, if it has no better place (see [`build`](super::build))
    pub(super) fn set_line(&mut self, line: usize) {
        let location = vec![Location::new(line, 1, vec![])];
        match self {
            Block::Section(block) => block.location = location,
            Block::Heading(block) => block.location = location,
            Block::List(block) => block.location = location,
            Block::ListItem(block) => block.location = location,
            Block::DList(block) => block.location = location,
            Block::DListItem(block) => block.location = location,
            Block::Break(block) => block.location = location,
            Block::BlockMacro(block) => block.location = location,
            Block::LeafBlock(block) => block.location = location,
            Block::ParentBlock(block) => block.location = location,
            Block::TableCell(block) => block.location = location,
        }
    }

    /// Gives the sections and headings of a document that wasn't parsed what the parser gives them
    /// as it goes: how they are numbered, and a start of their own, which the HTML backends find
    /// them by. The line is the one they were given, or else the last heading's, and the column is
    /// the heading's number in the document (see [`build`](super::build))
    pub(super) fn place_headings(
        &mut self,
        numbering: &Numbering,
        line: &mut usize,
        count: &mut usize,
    ) {
        let location = match self {
            Block::Section(section) => {
                section.numbering = numbering.clone();
                Some(&mut section.location)
            }
            Block::Heading(heading) => Some(&mut heading.location),
            _ => None,
        };
        if let Some(location) = location {
            *count += 1;
            if let Some(start) = location.first() {
                *line = start.line;
            }
            *location = vec![Location::new(*line, *count, vec![])];
        }
        for block in self.child_blocks_mut().into_iter().flatten() {
            block.place_headings(numbering, line, count);
        }
    }

    /// An anchor that ends a section's title (`== Title [[id]]`) gives the section its ID, unless
    /// it has one, as in Asciidoctor. Does the same for the sections and headings inside
    pub(crate) fn take_title_anchors(&mut self) {
        let heading = match self {
            Block::Section(section) => Some((&mut section.inlines, &mut section.metadata)),
            Block::Heading(heading) => Some((&mut heading.inlines, &mut heading.metadata)),
            _ => None,
        };
        if let Some((title, metadata)) = heading
            && !metadata
                .as_ref()
                .is_some_and(|metadata| metadata.attributes.contains_key("id"))
            && let Some(anchor) = take_title_anchor(title)
        {
            let from_anchor = anchor.into_block_metadata();
            match metadata {
                Some(metadata) => metadata.attributes.extend(from_anchor.attributes),
                None => *metadata = Some(from_anchor),
            }
        }
        for child in self.child_blocks_mut().into_iter().flatten() {
            child.take_title_anchors();
        }
    }

    /// The terms in this block that start with an anchor (`[[id]]term:: ...`), by its ID: cross
    /// references to it show the term
    pub(crate) fn anchored_terms(&self, terms: &mut HashMap<String, Vec<Inline>>) {
        if let Block::DListItem(item) = self {
            for term in &item.terms {
                if let Some(Inline::InlineRef(anchor)) = term.first()
                    && anchor.variant == InlineRefVariant::Anchor
                {
                    terms
                        .entry(anchor.target.clone())
                        .or_insert_with(|| term[1..].to_vec());
                }
            }
        }
        for child in self.child_blocks() {
            child.anchored_terms(terms);
        }
    }

    pub(crate) fn id_hashes(&self) -> HashMap<String, Vec<Inline>> {
        let mut block_id_hash = HashMap::new();
        if let Some(id) = self.id() {
            if let Some(mut title) = self.title() {
                // the title above a delimited admonition is on the block inside it
                if title.is_empty()
                    && let Block::ParentBlock(admonition) = self
                    && admonition.name == ParentBlockName::Admonition
                    && let [Block::ParentBlock(inner)] = admonition.blocks.as_slice()
                {
                    title = inner.title.clone();
                }
                block_id_hash.insert(id, title);
            } else {
                block_id_hash.insert(id, vec![]);
            }
        }
        match self {
            Block::Section(block) => {
                for child in block.blocks.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            Block::ParentBlock(block) => {
                for child in block.blocks.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            Block::List(block) => {
                for child in block.items.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            Block::DList(block) => {
                for child in block.items.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            Block::ListItem(block) => {
                for child in block.blocks.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            Block::TableCell(block) => {
                for child in block.blocks.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            Block::DListItem(block) => {
                for child in block.blocks.iter() {
                    block_id_hash.extend(child.id_hashes());
                }
            }
            _ => {}
        }
        block_id_hash
    }

    /// The ID the block was given (`[[id]]` or `id=`), if any; see also [`Block::section_id`]
    pub fn id(&self) -> Option<String> {
        match self {
            Block::Heading(block) => block
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.attributes.get("id").cloned()),
            Block::Section(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::List(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::ListItem(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::DList(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::DListItem(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::BlockMacro(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::LeafBlock(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::ParentBlock(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            Block::TableCell(block) => {
                if let Some(metadata) = &block.metadata {
                    metadata.attributes.get("id").cloned()
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Where the block starts and ends in the source
    pub fn locations(&self) -> Vec<Location> {
        match self {
            Block::Section(block) => block.location.clone(),
            Block::Heading(block) => block.location.clone(),
            Block::List(block) => block.location.clone(),
            Block::ListItem(block) => block.location.clone(),
            Block::DList(block) => block.location.clone(),
            Block::DListItem(block) => block.location.clone(),
            Block::Break(block) => block.location.clone(),
            Block::BlockMacro(block) => block.location.clone(),
            Block::LeafBlock(block) => block.location.clone(),
            Block::ParentBlock(block) => block.location.clone(),
            Block::TableCell(block) => block.location.clone(),
        }
    }

    /// adds and reconciles a block location; specifically useful for delimited blocks
    pub(crate) fn add_locations(&mut self, locations: Vec<Location>) {
        match self {
            Block::LeafBlock(block) => {
                block.location = Location::reconcile(block.location.clone(), locations)
            }
            _ => warn!("Unresolved locations at {}", self),
        }
    }

    pub(crate) fn consolidate_locations(&mut self) {
        match self {
            Block::Section(block) => {
                // consolidate the inlines/title
                if let Some(last_inline) = block.inlines.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
                if let Some(last_block) = block.blocks.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_block.locations())
                }
            }
            Block::Heading(block) => {
                if let Some(last_inline) = block.inlines.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
            }
            Block::LeafBlock(block) => {
                let is_closed =
                    block.delimiter.is_some() && Location::are_of_closed_block(&block.location);
                if let Some(last_inline) = block.inlines.last()
                    && !is_closed
                {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
            }
            Block::List(list) => {
                for block in &mut list.items {
                    block.consolidate_locations()
                }
                if let Some(last_block) = list.items.last() {
                    list.location =
                        Location::reconcile(list.location.clone(), last_block.locations())
                }
            }
            Block::DList(list) => {
                for block in &mut list.items {
                    block.consolidate_locations()
                }
                if let Some(last_block) = list.items.last() {
                    list.location =
                        Location::reconcile(list.location.clone(), last_block.locations())
                }
            }
            Block::ListItem(block) => {
                if let Some(last_block) = block.blocks.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_block.locations())
                } else if let Some(last_inline) = block.principal.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
            }
            Block::DListItem(block) => {
                if let Some(last_block) = block.blocks.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_block.locations())
                } else if let Some(last_inline) = block.principal.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
            }
            Block::ParentBlock(block) => {
                let is_closed =
                    !block.delimiter.is_empty() && Location::are_of_closed_block(&block.location);
                if let Some(last_inline) = block.blocks.last()
                    && !is_closed
                {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
            }
            Block::TableCell(block) => {
                if let Some(last_inline) = block.inlines.last() {
                    block.location =
                        Location::reconcile(block.location.clone(), last_inline.locations())
                }
            }
            Block::Break(_) => {} // do nothing, since there is nothing to do!
            Block::BlockMacro(_) => {} // do nothing for now; maybe we include the meta
                                   // locations?
        }
    }

    /// The line the block starts on
    pub fn line(&self) -> Result<usize, BlockError> {
        let locs = self.locations();
        match locs.first() {
            Some(first_location) => Ok(first_location.line),
            None => Err(BlockError::Location),
        }
    }

    pub(crate) fn add_metadata(&mut self, metadata: ElementMetadata) -> Result<(), BlockError> {
        if metadata.is_empty() {
            return Ok(());
        }
        // guard against invalid inline use
        if metadata.inline_metadata {
            // TODO this is a warning, not a panic
            warn!("Invalid inline class markup.")
        }
        match self {
            Block::Section(block) => block.metadata = Some(metadata),
            Block::Heading(block) => block.metadata = Some(metadata),
            Block::List(block) => block.metadata = Some(metadata),
            Block::ListItem(block) => block.metadata = Some(metadata),
            Block::DList(block) => block.metadata = Some(metadata),
            Block::DListItem(block) => block.metadata = Some(metadata),
            Block::BlockMacro(block) => block.metadata = Some(metadata),
            Block::LeafBlock(block) => block.metadata = Some(metadata),
            Block::ParentBlock(block) => block.metadata = Some(metadata),
            Block::TableCell(block) => block.metadata = Some(metadata),
            _ => {
                return Err(BlockError::InvalidMetadata(format!("{}", self)));
            }
        }
        Ok(())
    }

    /// Returns all literal text in a block
    pub fn block_text(&self) -> String {
        let mut block_text = String::new();
        match self {
            Block::Section(block) => {
                for inline in block.title() {
                    block_text.push_str(&inline.extract_values_to_string())
                }

                for block in block.blocks.iter() {
                    block_text.push_str(&block.block_text())
                }
            }
            Block::Heading(block) => {
                for inline in block.title() {
                    block_text.push_str(&inline.extract_values_to_string())
                }
            }
            Block::List(list) => {
                for item in list.items.iter() {
                    block_text.push_str(&item.block_text())
                }
            }
            Block::ListItem(block) => {
                for inline in block.principal.iter() {
                    block_text.push_str(&inline.extract_values_to_string())
                }

                for block in block.blocks.iter() {
                    block_text.push_str(&block.block_text())
                }
            }
            Block::DList(list) => {
                for item in list.items.iter() {
                    block_text.push_str(&item.block_text())
                }
            }
            Block::DListItem(block) => {
                for inline in block.principal.iter() {
                    block_text.push_str(&inline.extract_values_to_string())
                }

                for block in block.blocks.iter() {
                    block_text.push_str(&block.block_text())
                }
            }
            Block::Break(_) => {} // break doesn't have literals
            Block::BlockMacro(block) => {
                for inline in block.caption.iter() {
                    block_text.push_str(&inline.extract_values_to_string())
                }
            }
            Block::LeafBlock(block) => {
                for inline in block.inlines.iter() {
                    block_text.push_str(&inline.extract_values_to_string())
                }
            }
            Block::ParentBlock(block) => {
                for block in block.blocks.iter() {
                    block_text.push_str(&block.block_text())
                }
            }
            Block::TableCell(block) => {
                for inline in block.inlines.iter() {
                    block_text.push_str(&inline.extract_values_to_string())
                }
                for block in block.blocks.iter() {
                    block_text.push_str(&block.block_text())
                }
            }
        }
        block_text
    }
}

/// A heading and the blocks under it
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct Section {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    /// The ASG schema's `id`, which nothing fills in yet, so it is empty; use
    /// [`Block::section_id`] for the ID the section has
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(rename = "title")]
    inlines: Vec<Inline>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reftext: Vec<Inline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<ElementMetadata>,
    /// The heading level: 1 for `==`, up to 5 for `======`, and 0 for a `= Title` that isn't the
    /// document's
    pub level: usize,
    /// The blocks in the section, subsections included
    pub blocks: Vec<Block>,
    /// What the section is in its document (not part of the JSON (TCK) output)
    #[serde(skip)]
    pub kind: SectionKind,
    /// the label that goes before the title (see [`Section::caption`])
    #[serde(skip)]
    pub(crate) caption: Option<String>,
    /// whether that label is only a number
    #[serde(skip)]
    pub(crate) caption_is_number: bool,
    /// how sections were being numbered where this one starts
    #[serde(skip)]
    pub(crate) numbering: Numbering,
    location: Vec<Location>,
    /// the ID generated for a section that wasn't given one (see [`crate::graph::ids`]); not part
    /// of the JSON (TCK) output
    #[serde(skip)]
    pub(crate) generated_id: Option<String>,
}

impl PartialEq for Section {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Section {
    // generated as a result of a heading
    pub(crate) fn new(id: String, level: usize, first_location: Location) -> Self {
        Section {
            name: "section".to_string(),
            node_type: NodeTypes::Block,
            id,
            inlines: vec![], // added later
            reftext: vec![], // added later
            metadata: None,
            level,
            blocks: vec![],
            kind: SectionKind::default(),
            caption: None,
            caption_is_number: false,
            numbering: Numbering::default(),
            location: vec![first_location],
            generated_id: None,
        }
    }

    /// A section that isn't from a token, with its title but no place yet
    pub(super) fn new_with_title(level: usize, title: Vec<Inline>) -> Self {
        let mut section = Self::new(String::new(), level, Location::default());
        section.inlines = title;
        section.location.clear();
        section
    }

    /// The label that goes before the title, such as an appendix's `Appendix A: ` or the `1.2. `
    /// that `:sectnums:` asks for, if the section has one
    pub fn caption(&self) -> Option<&str> {
        self.caption.as_deref()
    }

    /// The style in the attribute list above the heading (`[appendix]`), if there is one
    pub(crate) fn style(&self) -> Option<&str> {
        let style = self.metadata.as_ref()?.attributes.get("positional_1")?;
        Some(style.as_str())
    }

    /// The line of the heading
    pub(crate) fn line(&self) -> usize {
        self.location.first().map_or(0, |location| location.line)
    }

    /// The heading's text
    pub fn title(&self) -> Vec<Inline> {
        self.inlines.clone()
    }
}

/// A `[discrete]` (or `[float]`) heading: it looks like a section's, but it is a block of its
/// own, which ends nothing and holds nothing
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct Heading {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    #[serde(rename = "title")]
    inlines: Vec<Inline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<ElementMetadata>,
    /// The heading level: 1 for `==`, up to 5 for `======`
    pub level: usize,
    location: Vec<Location>,
    /// as a section's (see [`Section`])
    #[serde(skip)]
    pub(crate) generated_id: Option<String>,
}

impl PartialEq for Heading {
    fn eq(&self, other: &Self) -> bool {
        self.level == other.level && self.location == other.location
    }
}

impl Heading {
    pub(crate) fn new(level: usize, first_location: Location) -> Self {
        Heading {
            name: "heading".to_string(),
            node_type: NodeTypes::Block,
            inlines: vec![], // added later
            metadata: None,
            level,
            location: vec![first_location],
            generated_id: None,
        }
    }

    /// A heading that isn't from a token, with its title but no place yet
    pub(super) fn new_with_title(level: usize, title: Vec<Inline>) -> Self {
        let mut heading = Self::new(level, Location::default());
        heading.inlines = title;
        heading.location.clear();
        heading
    }

    /// The line the heading is on
    #[cfg(feature = "term")]
    pub(crate) fn line(&self) -> usize {
        self.location.first().map_or(0, |location| location.line)
    }

    /// The heading's text
    pub fn title(&self) -> Vec<Inline> {
        self.inlines.clone()
    }
}

/// A page break (`<<<`) or thematic break (`'''`)
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct Break {
    name: String,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    /// Which kind of break
    pub variant: BreakVariant,
    location: Vec<Location>,
}

impl PartialEq for Break {
    fn eq(&self, other: &Self) -> bool {
        self.variant == other.variant
    }
}

/// The kinds of break
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum BreakVariant {
    /// A page break
    Page,
    /// A thematic break (a horizontal rule)
    Thematic,
}

impl Break {
    pub(crate) fn new(variant: BreakVariant, location: Vec<Location>) -> Self {
        Break {
            name: "break".to_string(),
            node_type: NodeTypes::Block,
            variant,
            location,
        }
    }
}

/// A macro on a line of its own, such as `image::target[]`
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct BlockMacro {
    /// Which macro
    pub name: BlockMacroName,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    form: String,
    /// What the macro points at (an image's path or URL)
    pub target: String,
    /// The caption, from a block title above the macro
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caption: Vec<Inline>,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<ElementMetadata>,
    location: Vec<Location>,
}

impl PartialEq for BlockMacro {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// The block macros
#[derive(Serialize, PartialEq, Clone, Debug)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum BlockMacroName {
    /// An audio clip (not parsed yet)
    Audio,
    /// A video (not parsed yet)
    Video,
    /// An image
    Image,
    /// A table of contents
    Toc,
}

impl BlockMacro {
    pub(crate) fn new(
        name: BlockMacroName,
        target: String,
        metadata: Option<ElementMetadata>,
        location: Vec<Location>,
    ) -> Self {
        BlockMacro {
            name,
            node_type: NodeTypes::Block,
            form: "macro".to_string(),
            target,
            caption: vec![],
            metadata,
            location,
        }
    }

    pub(crate) fn new_image_block(
        target: String,
        metadata: Option<ElementMetadata>,
        locations: Vec<Location>,
    ) -> Self {
        BlockMacro::new(BlockMacroName::Image, target, metadata, locations)
    }

    pub(crate) fn add_metadata(mut self, incoming_metadata: &ElementMetadata) -> Self {
        match self.metadata {
            Some(ref mut metadata) => metadata.add_metadata_from_other(incoming_metadata),
            None => self.metadata = Some(incoming_metadata.clone()),
        }
        self
    }

    /// The macro's attributes, its own and those above it
    #[cfg(feature = "docx")]
    pub(crate) fn metadata(&self) -> Option<&ElementMetadata> {
        self.metadata.as_ref()
    }

    /// The line the macro is on, for messages about it
    #[cfg(feature = "docx")]
    pub(crate) fn line(&self) -> usize {
        self.location.first().map_or(0, |start| start.line)
    }
}

/// A block that holds text rather than other blocks
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct LeafBlock {
    /// Which kind of block
    pub name: LeafBlockName,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    #[serde(skip_serializing_if = "LeafBlockForm::is_paragraph")]
    form: LeafBlockForm,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) delimiter: Option<String>, // if it's a delimited block, then we provide the delimiter
    /// The block title above it, if any
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title: Vec<Inline>,
    inlines: Vec<Inline>,
    /// The block's attributes, roles and options
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    location: Vec<Location>,
}

/// The kinds of block that hold text
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum LeafBlockName {
    /// A source or listing block (`----`)
    Listing,
    /// A literal block (`....`)
    Literal,
    /// A paragraph
    Paragraph,
    /// A passthrough block (`++++`), whose content is output as written
    Pass,
    /// Equations (not parsed yet)
    Stem, // TK not handling now
    /// A verse (`[verse]` above `____`)
    Verse,
}
/// How a block was written
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum LeafBlockForm {
    /// Between delimiter lines
    Delimited,
    /// As indented lines, which are a literal paragraph
    Indented,
    /// As a plain paragraph
    Paragraph,
}

impl LeafBlockForm {
    fn is_paragraph(&self) -> bool {
        matches!(self, LeafBlockForm::Paragraph)
    }
}

impl PartialEq for LeafBlock {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl LeafBlock {
    pub(crate) fn last_inline(&self) -> Option<&Inline> {
        self.inlines.last()
    }

    /// Takes off the newlines after the opening delimiter and before the closing one, which aren't
    /// part of the text
    pub(crate) fn trim_delimiter_newlines(&mut self) {
        if self.delimiter.is_none() {
            return;
        }
        let is_empty = |inline: &Inline| matches!(inline, Inline::InlineLiteral(text) if text.value().is_empty());
        if let Some(Inline::InlineLiteral(first)) = self.inlines.first_mut() {
            first.remove_leading_newline();
            if self.inlines.first().is_some_and(is_empty) {
                self.inlines.remove(0);
            }
        }
        if let Some(Inline::InlineLiteral(last)) = self.inlines.last_mut()
            && last.value().ends_with('\n')
        {
            last.remove_from_end(1);
            if self.inlines.last().is_some_and(is_empty) {
                self.inlines.pop();
            }
        }
    }

    pub(crate) fn new(
        // note that the locations must be calculated later
        name: LeafBlockName,
        form: LeafBlockForm,
        delimiter: Option<String>, // if it's a delimited block, then we provide the delimiter
        location: Vec<Location>,
        inlines: Vec<Inline>,
    ) -> Self {
        LeafBlock {
            name,
            node_type: NodeTypes::Block,
            form,
            delimiter,
            title: vec![],
            inlines,
            metadata: None,
            location,
        }
    }

    /// Creates a delimited block of this kind, whichever kind of delimiter it has
    pub(crate) fn new_delimited_block(token: Token, name: LeafBlockName) -> Self {
        LeafBlock {
            name,
            node_type: NodeTypes::Block,
            form: LeafBlockForm::Delimited,
            delimiter: Some(token.text()),
            title: vec![],
            inlines: vec![],
            metadata: None,
            location: token.locations(),
        }
    }

    /// Creates a delimited block from based on the token type
    pub(crate) fn new_from_token(token: Token) -> Result<Self, BlockError> {
        match token.token_type() {
            TokenType::PassthroughBlock => {
                Ok(Self::new_delimited_block(token, LeafBlockName::Pass))
            }
            TokenType::LiteralBlock => Ok(Self::new_delimited_block(token, LeafBlockName::Literal)),
            TokenType::SourceBlock => Ok(Self::new_delimited_block(token, LeafBlockName::Listing)),
            TokenType::CommentBlock => Ok(Self::new_delimited_block(token, LeafBlockName::Listing)),
            TokenType::QuoteVerseBlock => {
                Ok(Self::new_delimited_block(token, LeafBlockName::Verse))
            }
            _ => Err(BlockError::InvalidToken),
        }
    }

    /// Whether this is a literal paragraph that only its indentation makes one
    pub(crate) fn is_indented(&self) -> bool {
        matches!(self.form, LeafBlockForm::Indented)
    }

    /// Takes off the indentation that all the lines have
    pub(crate) fn remove_indentation(&mut self) {
        let text: String = self
            .inlines
            .iter()
            .map(Inline::extract_values_to_string)
            .collect();
        let is_space = |c: &char| matches!(c, ' ' | '\t');
        let indent = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.chars().take_while(is_space).count())
            .min()
            .unwrap_or(0);
        // how much is still to go from the line that the last inline ended on
        let mut left = indent;
        for inline in self.inlines.iter_mut() {
            let Inline::InlineLiteral(literal) = inline else {
                left = 0;
                continue;
            };
            let mut value = String::new();
            for c in literal.value().chars() {
                if c == '\n' {
                    left = indent;
                } else if left > 0 && is_space(&c) {
                    left -= 1;
                    continue;
                } else {
                    left = 0;
                }
                value.push(c);
            }
            *literal = literal.with_value(value);
        }
    }

    /// The block's text, to change it (an inline image's path, say) before rendering the graph
    pub fn inlines_mut(&mut self) -> &mut Vec<Inline> {
        &mut self.inlines
    }

    /// The block's text
    pub fn inlines(&self) -> Vec<Inline> {
        self.inlines.clone()
    }
}

/// A block that holds other blocks
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct ParentBlock {
    /// Which kind of block
    pub name: ParentBlockName,
    /// An admonition's label (note, tip, etc.)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<ParentBlockVariant>,
    #[serde(rename = "type")]
    node_type: NodeTypes,
    form: String, // required as "delimited", but really could also be "paragraph"
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) delimiter: String, // required, but if it should be "paragraph" it's empty
    /// The blocks inside; for a table, its cells, row after row
    pub blocks: Vec<Block>,
    /// The block title above it, if any
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title: Vec<Inline>,
    /// The block's attributes, roles and options
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    /// The widths of a table's columns, in percent of the table's, if its `cols` gives any (see
    /// [`ParentBlock::widths`])
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub column_widths: Vec<Option<f64>>,
    /// Where the block starts and ends in the source
    pub location: Vec<Location>,
}

impl PartialEq for ParentBlock {
    fn eq(&self, other: &Self) -> bool {
        if let Some(variant) = &self.variant {
            if let Some(other_variant) = &other.variant {
                variant == other_variant && self.name == other.name
            } else {
                false
            }
        } else {
            self.name == other.name
        }
    }
}

/// The kinds of block that hold blocks
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ParentBlockName {
    /// An admonition (`NOTE: text`, or `[NOTE]` above a block)
    Admonition,
    /// An example (`====`)
    Example,
    /// A sidebar (`****`)
    Sidebar,
    /// An open block (`--`)
    Open,
    /// A quote (`____`)
    Quote,
    /// A table (`|===`)
    Table, // Tables function basically the same in terms of delimiter, so I'm going to reuse
           // ParentBlock until someone convinces me otherwise
}

/// The labels of admonitions
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum ParentBlockVariant {
    /// `CAUTION`
    Caution,
    /// `IMPORTANT`
    Important,
    /// `NOTE`
    Note,
    /// `TIP`
    Tip,
    /// `WARNING`
    Warning,
}

impl Display for ParentBlockVariant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParentBlockVariant::Caution => write!(f, "Caution"),
            ParentBlockVariant::Important => write!(f, "Important"),
            ParentBlockVariant::Note => write!(f, "Note"),
            ParentBlockVariant::Tip => write!(f, "Tip"),
            ParentBlockVariant::Warning => write!(f, "Warning"),
        }
    }
}

impl ParentBlock {
    pub(crate) fn new(
        name: ParentBlockName,
        variant: Option<ParentBlockVariant>,
        delimiter: String,
        blocks: Vec<Block>,
        location: Vec<Location>,
    ) -> Self {
        ParentBlock {
            name,
            variant,
            node_type: NodeTypes::Block,
            form: "delimited".to_string(),
            delimiter,
            blocks,
            title: vec![],
            metadata: None,
            column_widths: vec![],
            location,
        }
    }

    pub(crate) fn new_from_token(token: Token) -> Result<Self, BlockError> {
        match token.token_type() {
            TokenType::SidebarBlock => Ok(ParentBlock::new(
                ParentBlockName::Sidebar,
                None,
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::ExampleBlock => Ok(ParentBlock::new(
                ParentBlockName::Example,
                None,
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::QuoteVerseBlock => Ok(ParentBlock::new(
                ParentBlockName::Quote,
                None,
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::OpenBlock => Ok(ParentBlock::new(
                ParentBlockName::Open,
                None,
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::NotePara => Ok(ParentBlock::new(
                ParentBlockName::Admonition,
                Some(ParentBlockVariant::Note),
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::TipPara => Ok(ParentBlock::new(
                ParentBlockName::Admonition,
                Some(ParentBlockVariant::Tip),
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::ImportantPara => Ok(ParentBlock::new(
                ParentBlockName::Admonition,
                Some(ParentBlockVariant::Important),
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::CautionPara => Ok(ParentBlock::new(
                ParentBlockName::Admonition,
                Some(ParentBlockVariant::Caution),
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::WarningPara => Ok(ParentBlock::new(
                ParentBlockName::Admonition,
                Some(ParentBlockVariant::Warning),
                token.text(),
                vec![],
                token.locations(),
            )),
            TokenType::Table => Ok(ParentBlock::new(
                ParentBlockName::Table,
                None,
                token.text(),
                vec![],
                token.locations(),
            )),

            _ => Err(BlockError::InvalidToken),
        }
    }

    pub(crate) fn opening_line(&self) -> Result<usize, BlockError> {
        match self.location.first() {
            Some(first_location) => Ok(first_location.line),
            None => Err(BlockError::Location),
        }
    }
}

/// A cell's text as written
#[derive(Clone, Debug)]
pub(crate) struct CellSource {
    pub text: String,
    /// The column of the cell's `|`
    pub column: usize,
    /// The last line of the cell's file that has any of it
    pub last_line: usize,
    /// Where in the text the `endif::[]`s it kept start, and the lines they are on: they end a
    /// conditional on the cell's first line, which only an AsciiDoc cell reads as one
    pub kept_ends: Vec<(usize, usize)>,
}

/// A table cell
#[derive(Serialize, Clone, Debug)]
#[non_exhaustive]
pub struct TableCell {
    /// Always `tableCell`
    pub name: String,
    node_type: NodeTypes,
    /// The cell's text, all of its paragraphs
    pub inlines: Vec<Inline>,
    /// What is in an AsciiDoc cell (`a|`)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<Block>,
    /// The cell's text as written, until the parser knows what kind of cell it is, if it can be a
    /// literal or an AsciiDoc one
    #[serde(skip)]
    pub(crate) source: Option<CellSource>,
    /// Where in `inlines` each paragraph after the first starts (see [`TableCell::paragraphs`])
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paragraph_starts: Vec<usize>,
    /// A blank line has ended a paragraph, so any more text starts another
    #[serde(skip)]
    paragraph_ended: bool,
    /// There is a blank line in or after the cell
    #[serde(skip)]
    before_blank_line: bool,
    /// What was before the cell's `|`; the parser applies it when the table is complete
    #[serde(skip)]
    pub(super) specifier: CellSpecifier,
    /// How many columns the cell takes (`2+|`)
    #[serde(skip_serializing_if = "is_one")]
    pub colspan: usize,
    /// How many rows the cell takes (`.2+|`)
    #[serde(skip_serializing_if = "is_one")]
    pub rowspan: usize,
    /// Where the text is, from side to side (`^|`)
    #[serde(skip_serializing_if = "is_default")]
    pub halign: HorizontalAlignment,
    /// Where the text is, from top to bottom (`.^|`)
    #[serde(skip_serializing_if = "is_default")]
    pub valign: VerticalAlignment,
    /// What kind of cell it is, if it isn't an ordinary one
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<CellStyle>,
    /// The cell's attributes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ElementMetadata>,
    /// Where the cell is in the source
    pub location: Vec<Location>,
}

impl PartialEq for TableCell {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl TableCell {
    /// Adds an inline, joining text to the text before it (a cell's later lines, say)
    fn push_inline(&mut self, inline: Inline) {
        if std::mem::take(&mut self.paragraph_ended) {
            self.paragraph_starts.push(self.inlines.len());
            self.inlines.push(inline)
        } else if let (Some(Inline::InlineLiteral(last)), Inline::InlineLiteral(literal)) =
            (self.inlines.last_mut(), &inline)
            && last.can_merge_with(literal)
            && literal.value().starts_with('\n')
        {
            last.combine_literals(literal.clone());
        } else {
            self.inlines.push(inline)
        }
    }

    /// An ordinary cell, with one paragraph (see [`build`](super::build))
    pub(super) fn new(
        inlines: Vec<Inline>,
        halign: HorizontalAlignment,
        location: Vec<Location>,
    ) -> Self {
        TableCell {
            name: "tableCell".to_string(),
            node_type: NodeTypes::Block,
            inlines,
            blocks: vec![],
            source: None,
            paragraph_starts: vec![],
            paragraph_ended: false,
            before_blank_line: false,
            specifier: CellSpecifier::new(""),
            colspan: 1,
            rowspan: 1,
            halign,
            valign: VerticalAlignment::default(),
            style: None,
            metadata: None,
            location,
        }
    }

    /// The cell's text, a paragraph at a time; an empty cell has none
    pub fn paragraphs(&self) -> Vec<&[Inline]> {
        let starts = std::iter::once(0).chain(self.paragraph_starts.iter().copied());
        let ends = self
            .paragraph_starts
            .iter()
            .copied()
            .chain([self.inlines.len()]);
        starts
            .zip(ends)
            .map(|(start, end)| &self.inlines[start..end])
            .filter(|paragraph| !paragraph.is_empty())
            .collect()
    }

    /// Puts formatting around each of the cell's paragraphs, less the space around its text
    pub(super) fn format(&mut self, variant: InlineSpanVariant) {
        // only these, as in the AsciiDoc specification (SDR-13): a non-breaking or wide space
        // is part of the text. Each is one byte, so a count of bytes is one of characters too
        const TRIMMED: [char; 3] = [' ', '\t', '\n'];
        let mut formatted = vec![];
        for paragraph in self.paragraphs() {
            let mut inlines = paragraph.to_vec();
            if let Some(Inline::InlineLiteral(first)) = inlines.first_mut() {
                first.trim_start_of(|c| TRIMMED.contains(&c));
            }
            if let Some(Inline::InlineLiteral(last)) = inlines.last_mut() {
                let spaces = last.value().len() - last.value().trim_end_matches(TRIMMED).len();
                last.remove_from_end(spaces);
            }
            let locations = inlines.iter().fold(vec![], |locations, inline| {
                Location::reconcile(locations, inline.locations())
            });
            let mut span =
                InlineSpan::new(variant.clone(), InlineSpanForm::Unconstrained, locations);
            span.inlines = inlines;
            span.open = false;
            formatted.push(Inline::InlineSpan(span));
        }
        self.paragraph_starts = (1..formatted.len()).collect();
        self.inlines = formatted;
    }

    /// Whether the cell's own specifier says it is a literal or an AsciiDoc one
    pub(crate) fn asks_for_source(&self) -> bool {
        self.specifier.appearance.keeps_source()
    }

    /// Ends the current paragraph at a blank line; one before any text ends nothing
    pub(crate) fn end_paragraph(&mut self) {
        self.paragraph_ended = !self.inlines.is_empty();
        self.before_blank_line = true;
    }

    /// A cell without its text, from its token, which starts with its specifier, if it has one
    pub(crate) fn new_from_token(token: Token) -> Self {
        let text = token.text();
        let specifier = CellSpecifier::new(text.split('|').next().unwrap_or_default());
        TableCell {
            name: "tableCell".to_string(),
            node_type: NodeTypes::Block,
            inlines: vec![],
            blocks: vec![],
            source: None,
            paragraph_starts: vec![],
            paragraph_ended: false,
            before_blank_line: false,
            specifier,
            colspan: specifier.colspan,
            rowspan: specifier.rowspan,
            halign: HorizontalAlignment::default(),
            valign: VerticalAlignment::default(),
            style: None,
            metadata: None,
            location: token.locations(),
        }
    }
}
/// Takes out the blocks that are commented out, wherever they are
pub(crate) fn remove_commented_out(blocks: &mut Vec<Block>) {
    blocks.retain(|block| !block.is_commented_out());
    for block in blocks {
        if let Some(children) = block.child_blocks_mut() {
            remove_commented_out(children);
        }
    }
}
