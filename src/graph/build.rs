//! Building a graph without AsciiDoc, so that other programs can use the [backends](crate::backends).
//!
//! **This is experimental.** It can change in any release, and will until at least 1.0.
//!
//! [`Inline`]s and [`Block`]s are put together from the inside out, and a [`DocumentBuilder`] makes
//! the finished [`Asg`] of them:
//!
//! ```
//! use asciidocr::backends::htmlbook::render_htmlbook_embedded;
//! use asciidocr::graph::build::{Block, DocumentBuilder, Inline};
//!
//! let mut document = DocumentBuilder::new();
//! document.title([Inline::text("Tide Tables")]).author("Jane Doe", None);
//! document.push(Block::section(
//!     1,
//!     [Inline::text("Lights")],
//!     [Block::paragraph([
//!         Inline::emphasis([Inline::text("Every")]),
//!         Inline::text(" light."),
//!     ])],
//! ));
//! let graph = document.finish()?;
//!
//! let html = render_htmlbook_embedded(&graph)?;
//! assert!(html.contains("<em>Every</em> light."));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Text is never read as markup: `*a*` is an `a` between two asterisks, and `&copy;` is those six
//! characters.
//!
//! # Lines
//!
//! Blocks and inlines can say what line of their source they are on, with `at_line`, for the
//! warnings that backends log. Without one, a warning can say "Line 0".
//!
//! The sections (and other headings) of a built document have **made-up columns**: the backends tell sections apart by
//! where they start, and sections from several files, say, can all start on line 1. So each one's
//! [`Location::col`](super::location::Location::col) is its number in the document. This shows in
//! the document's JSON.

use std::path::PathBuf;

use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;

use super::asg::{Asg, Doctype};
use super::attributes::Attributes;
use super::blocks::{
    Block as Node, BlockMacro, Break, BreakVariant, Heading, LeafBlock, LeafBlockForm,
    LeafBlockName, ParentBlock, ParentBlockName, Section, TableCell,
};
use super::header::{Author, Header};
use super::inlines::{
    Inline as InlineNode, InlineLiteral, InlineLiteralName, InlineRef, InlineRefVariant,
    InlineSpan, InlineSpanForm, InlineSpanVariant, LineBreak,
};
use super::lists::{List, ListItem as ItemNode, ListVariant};
use super::location::Location;
use super::metadata::ElementMetadata;
use super::sections::Numbering;
pub use super::tables::HorizontalAlignment;
use super::tables::MAX_COLUMNS;
use crate::errors::BuildError;

/// The deepest level of section (`======`)
const MAX_LEVEL: usize = 5;

/// What a backend could take for a character reference
static REFERENCE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"&(?:[A-Za-z][A-Za-z0-9]*|#[0-9]+|#[xX][0-9A-Fa-f]+);").expect("a valid pattern")
});

/// Text, or something in it: formatting, a link, a footnote, a line break
///
/// (This isn't the [graph's own](super::inlines::Inline), of which there can be several in it.)
#[derive(Clone, Debug)]
pub struct Inline(Vec<InlineNode>);

impl Inline {
    /// Text, as it is to be read. A newline in it is a space, except in text that keeps its lines
    pub fn text(text: &str) -> Self {
        Inline(text_nodes(text))
    }

    /// Strong (bold) text
    pub fn strong(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Strong, inlines)
    }

    /// Emphasized (italic) text
    pub fn emphasis(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Emphasis, inlines)
    }

    /// Code (monospaced text)
    pub fn code(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Code, inlines)
    }

    /// Highlighted text
    pub fn highlight(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Mark, inlines)
    }

    /// Superscript
    pub fn superscript(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Superscript, inlines)
    }

    /// Subscript
    pub fn subscript(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Subscript, inlines)
    }

    /// Text with a role, which is a class in HTML. Other backends know some roles:
    /// `line-through` (struck through), `underline`, `small-caps`, `big` and `small`
    pub fn styled(role: &str, inlines: impl IntoIterator<Item = Inline>) -> Self {
        let mut span = Self::span(InlineSpanVariant::Mark, inlines);
        for node in &mut span.0 {
            node.add_metadata(ElementMetadata {
                roles: vec![role.to_string()],
                ..Default::default()
            });
        }
        span
    }

    /// A footnote, where its mark goes. It holds only text: one inside another stays in the other's
    /// text in DOCX
    pub fn footnote(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::span(InlineSpanVariant::Footnote, inlines)
    }

    /// A link to an address. Without text, it shows the address
    pub fn link(address: &str, inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::reference(InlineRefVariant::Link, encoded(address), inlines)
    }

    /// A reference to what has this ID in the document, or, as in AsciiDoc, in another
    /// (`other.adoc#id`). Without text, it shows the title of what it refers to. An ID that nothing
    /// has is reported in the log
    pub fn cross_reference(id: &str, inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::reference(InlineRefVariant::Xref, id.to_string(), inlines)
    }

    /// An image in text. The path is from the document's base directory (or it is a URL). Without alt
    /// text, it has its file's name. DOCX leaves it out: see [`Block::image`]
    pub fn image(path: &str, alt: Option<&str>) -> Self {
        let image = InlineRef::new_inline_image(encoded(path), alt_text(alt), vec![]);
        Inline(vec![InlineNode::InlineRef(image)])
    }

    /// A line break
    pub fn line_break() -> Self {
        Inline(vec![InlineNode::InlineBreak(LineBreak::new(vec![]))])
    }

    /// Says what line of its source this is on
    pub fn at_line(mut self, line: usize) -> Self {
        for node in &mut self.0 {
            node.set_line(line);
        }
        self
    }

    fn span(variant: InlineSpanVariant, inlines: impl IntoIterator<Item = Inline>) -> Self {
        let mut span = InlineSpan::new(variant, InlineSpanForm::Constrained, vec![]);
        span.inlines = joined(inlines);
        span.open = false;
        Inline(vec![InlineNode::InlineSpan(span)])
    }

    fn reference(
        variant: InlineRefVariant,
        target: String,
        inlines: impl IntoIterator<Item = Inline>,
    ) -> Self {
        let mut reference = InlineRef::new(variant, target, vec![]);
        reference.inlines = joined(inlines);
        Inline(vec![InlineNode::InlineRef(reference)])
    }
}

/// Text as the graph has it. As when the parser reads `&amp;copy;`, an ampersand that could start
/// a character reference is a reference itself, and the rest is text. (`&amp;` in the text would
/// only do for the backends that decode it, which not all do in code blocks.)
fn text_nodes(text: &str) -> Vec<InlineNode> {
    let literal = |name, value: &str| {
        InlineNode::InlineLiteral(InlineLiteral::new(name, value.to_string(), vec![]))
    };
    let mut nodes = vec![];
    let mut rest = 0;
    for found in REFERENCE.find_iter(text) {
        if found.start() > rest {
            nodes.push(literal(InlineLiteralName::Text, &text[rest..found.start()]));
        }
        nodes.push(literal(InlineLiteralName::Charref, "&amp;"));
        rest = found.start() + 1;
    }
    if rest < text.len() {
        nodes.push(literal(InlineLiteralName::Text, &text[rest..]));
    }
    nodes
}

/// A value for a place that has only a string, where every backend decodes character references
fn encoded(value: &str) -> String {
    REFERENCE
        .replace_all(value, |found: &regex::Captures| {
            format!("&amp;{}", &found[0][1..])
        })
        .into_owned()
}

/// An image's alt text, as its attributes have it
fn alt_text(alt: Option<&str>) -> Option<ElementMetadata> {
    let mut metadata = ElementMetadata::default();
    let alt = ("positional_1".to_string(), encoded(alt?));
    metadata.attributes.extend([alt]);
    Some(metadata)
}

/// The graph's inlines, with text that is in pieces put together, as it is when the parser makes it
fn joined(inlines: impl IntoIterator<Item = Inline>) -> Vec<InlineNode> {
    let mut nodes = vec![];
    let mut text = String::new();
    for node in inlines.into_iter().flat_map(|inline| inline.0) {
        match node {
            InlineNode::InlineLiteral(literal) if literal.name == InlineLiteralName::Text => {
                text.push_str(&literal.value());
            }
            other => {
                // (the pieces can make a reference together)
                nodes.extend(text_nodes(&std::mem::take(&mut text)));
                nodes.push(other);
            }
        }
    }
    nodes.extend(text_nodes(&text));
    nodes
}

/// A block: a section, a paragraph, a list, a table
///
/// (This isn't the [graph's own](super::blocks::Block), which is in it.)
#[derive(Clone, Debug)]
pub struct Block(Node);

impl Block {
    /// A heading and what is under it. The level is 1 for a document's main sections (or a book's
    /// chapters), up to 5; a book's parts have level 0.
    ///
    /// Sections don't have to be inside each other: what comes after a section goes in it, unless
    /// it is a section with the same level or a higher one (a lower number), as in AsciiDoc.
    pub fn section(
        level: usize,
        title: impl IntoIterator<Item = Inline>,
        blocks: impl IntoIterator<Item = Block>,
    ) -> Self {
        let mut section = Section::new_with_title(level, joined(title));
        for block in blocks {
            nest(&mut section.blocks, block.0);
        }
        Block(Node::Section(section))
    }

    /// A paragraph
    pub fn paragraph(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Block(Node::LeafBlock(LeafBlock::new(
            LeafBlockName::Paragraph,
            LeafBlockForm::Paragraph,
            None,
            vec![],
            joined(inlines),
        )))
    }

    /// A heading that isn't a section's, for places that can't have a section, such as a list item.
    /// Its level is from 1 to 5, as a section's is
    pub fn heading(level: usize, title: impl IntoIterator<Item = Inline>) -> Self {
        let heading = Heading::new_with_title(level, joined(title));
        Block(Node::Heading(heading)).with_metadata(|metadata| {
            // (what makes it one in AsciiDoc)
            let style = ("positional_1".to_string(), "discrete".to_string());
            metadata.attributes.extend([style]);
        })
    }

    /// A list with bullets
    pub fn list(items: impl IntoIterator<Item = ListItem>) -> Self {
        Self::list_of(ListVariant::Unordered, items)
    }

    /// A list with numbers, from this one on. As in AsciiDoc, one that is in another has letters
    /// instead (a, b, c), and one in that has Roman numerals
    pub fn numbered_list(start: i32, items: impl IntoIterator<Item = ListItem>) -> Self {
        let list = Self::list_of(ListVariant::Ordered, items);
        if start == 1 {
            return list;
        }
        list.with_metadata(|metadata| {
            let start = ("start".to_string(), start.to_string());
            metadata.attributes.extend([start]);
        })
    }

    /// A block of code, and the language it is in. A newline at its end is left off
    pub fn code(language: Option<&str>, code: &str) -> Self {
        let code = code.strip_suffix('\n').unwrap_or(code);
        let block = Self::delimited(LeafBlockName::Listing, "----", [Inline::text(code)]);
        match language {
            Some(language) => block.with_attribute("language", language),
            None => block,
        }
    }

    /// A poem, or other text that keeps its lines and the spaces they start with. A blank line is
    /// between stanzas
    pub fn verse(inlines: impl IntoIterator<Item = Inline>) -> Self {
        Self::delimited(LeafBlockName::Verse, "____", inlines)
    }

    fn delimited(
        name: LeafBlockName,
        delimiter: &str,
        inlines: impl IntoIterator<Item = Inline>,
    ) -> Self {
        Block(Node::LeafBlock(LeafBlock::new(
            name,
            LeafBlockForm::Delimited,
            Some(delimiter.to_string()),
            vec![],
            joined(inlines),
        )))
    }

    /// A quotation, of blocks that aren't sections
    pub fn quote(blocks: impl IntoIterator<Item = Block>) -> Self {
        Self::parent(
            ParentBlockName::Quote,
            "____",
            blocks.into_iter().map(|block| block.0).collect(),
        )
    }

    fn parent(name: ParentBlockName, delimiter: &str, blocks: Vec<Node>) -> Self {
        let delimiter = delimiter.to_string();
        Block(Node::ParentBlock(ParentBlock::new(
            name,
            None,
            delimiter,
            blocks,
            vec![],
        )))
    }

    /// A rule across the page, which is a scene break in DOCX
    pub fn thematic_break() -> Self {
        Block(Node::Break(Break::new(BreakVariant::Thematic, vec![])))
    }

    /// A page break
    pub fn page_break() -> Self {
        Block(Node::Break(Break::new(BreakVariant::Page, vec![])))
    }

    /// An image. The path is from the document's [base directory](DocumentBuilder::base_directory),
    /// or it is a URL (which DOCX can't have). HTML has it as it is, so a `#`, `?` or `%` in a file's
    /// name should be written as in a URL (`%23`, `%3F`, `%25`), which DOCX can read too. Without alt
    /// text, it has its file's name
    pub fn image(path: &str, alt: Option<&str>) -> Self {
        let image = BlockMacro::new_image_block(encoded(path), alt_text(alt), vec![]);
        Block(Node::BlockMacro(image))
    }

    /// A table: where the text in each of its columns is, a header row, if it has one, and the
    /// other rows. Each row has to have a cell for each column
    pub fn table(
        columns: impl IntoIterator<Item = HorizontalAlignment>,
        header: Option<TableRow>,
        rows: impl IntoIterator<Item = TableRow>,
    ) -> Result<Self, BuildError> {
        let columns: Vec<HorizontalAlignment> = columns.into_iter().collect();
        if !(1..=MAX_COLUMNS).contains(&columns.len()) {
            return Err(BuildError::TableColumns(columns.len()));
        }
        let has_header = header.is_some();
        let mut cells = vec![];
        for TableRow { cells: row, line } in header.into_iter().chain(rows) {
            if row.len() != columns.len() {
                return Err(BuildError::TableRow {
                    line,
                    cells: row.len(),
                    columns: columns.len(),
                });
            }
            for (inlines, alignment) in row.into_iter().zip(&columns) {
                let location = line.map(|line| Location::new(line, 1, vec![]));
                let location = location.into_iter().collect();
                cells.push(Node::TableCell(TableCell::new(
                    inlines, *alignment, location,
                )));
            }
        }
        let table = Self::parent(ParentBlockName::Table, "|===", cells)
            .with_attribute("cols", &columns.len().to_string());
        Ok(if has_header {
            table.with_metadata(|metadata| metadata.options.push("header".to_string()))
        } else {
            table
        })
    }

    fn list_of(variant: ListVariant, items: impl IntoIterator<Item = ListItem>) -> Self {
        // (its marker depends on what it is in, see `mark_lists`)
        let mut list = List::new(variant, String::new(), vec![]);
        for item in items {
            list.add_item(Node::ListItem(item.0));
        }
        Block(Node::List(list))
    }

    /// Gives the block a title, which is an image's caption. Sections, headings, paragraphs and
    /// breaks can't have one: it is left out, with a warning
    pub fn with_title(mut self, title: impl IntoIterator<Item = Inline>) -> Self {
        let title = joined(title);
        match &mut self.0 {
            Node::List(block) => block.title = title,
            Node::ParentBlock(block) => block.title = title,
            Node::BlockMacro(block) => block.caption = title,
            Node::LeafBlock(block) if block.name != LeafBlockName::Paragraph => block.title = title,
            block => {
                let line = block.line().unwrap_or_default();
                warn!("Line {line}: This block can't have a title; leaving it out");
            }
        }
        self
    }

    /// Says who a quotation or a poem is by, and what it is from
    pub fn with_attribution(self, author: Option<&str>, source: Option<&str>) -> Self {
        [("attribution", author), ("citation", source)]
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?)))
            .fold(self, |block, (name, value)| {
                block.with_attribute(name, value)
            })
    }

    /// Gives the block an ID, for cross references. A section without one gets one made from its
    /// title. (A break can't have one, or a role)
    pub fn with_id(self, id: &str) -> Self {
        self.with_metadata(|metadata| {
            metadata.attributes.insert("id".into(), id.to_string());
        })
    }

    /// Gives the block a role, which is a class in HTML. It can have several
    pub fn with_role(self, role: &str) -> Self {
        self.with_metadata(|metadata| metadata.roles.push(role.to_string()))
    }

    /// Says what line of its source the block starts on
    pub fn at_line(mut self, line: usize) -> Self {
        self.0.set_line(line);
        self
    }

    fn with_metadata(mut self, change: impl FnOnce(&mut ElementMetadata)) -> Self {
        let mut metadata = self.0.metadata().cloned().unwrap_or_default();
        change(&mut metadata);
        // (only a break can't have it)
        let _ = self.0.add_metadata(metadata);
        self
    }

    fn with_attribute(self, name: &str, value: &str) -> Self {
        self.with_metadata(|metadata| {
            let attribute = (name.to_string(), encoded(value));
            metadata.attributes.extend([attribute]);
        })
    }
}

/// An item of a list
#[derive(Clone, Debug)]
pub struct ListItem(ItemNode);

impl ListItem {
    /// An item with this text, and then these blocks: more paragraphs, or a list in this one. They
    /// can't be sections
    pub fn new(
        inlines: impl IntoIterator<Item = Inline>,
        blocks: impl IntoIterator<Item = Block>,
    ) -> Self {
        let mut item = ItemNode::new(String::new(), vec![]);
        item.principal = joined(inlines);
        item.blocks = blocks.into_iter().map(|block| block.0).collect();
        ListItem(item)
    }

    /// Gives the item a checkbox
    pub fn with_checkbox(mut self, is_checked: bool) -> Self {
        self.0.set_checkbox(is_checked, ElementMetadata::default());
        self
    }

    /// Says what line of its source the item starts on
    pub fn at_line(mut self, line: usize) -> Self {
        self.0.location = vec![Location::new(line, 1, vec![])];
        self
    }
}

/// A row of a table
#[derive(Clone, Debug)]
pub struct TableRow {
    cells: Vec<Vec<InlineNode>>,
    line: Option<usize>,
}

impl TableRow {
    /// A row of cells, each with this text
    pub fn new<Cell: IntoIterator<Item = Inline>>(cells: impl IntoIterator<Item = Cell>) -> Self {
        TableRow {
            cells: cells.into_iter().map(joined).collect(),
            line: None,
        }
    }

    /// Says what line of its source the row is on
    pub fn at_line(mut self, line: usize) -> Self {
        self.line = Some(line);
        self
    }
}

/// Puts a block after these, in the section it belongs to
fn nest(blocks: &mut Vec<Node>, block: Node) {
    if let Some(Node::Section(last)) = blocks.last_mut()
        && !matches!(&block, Node::Section(section) if section.level <= last.level)
    {
        nest(&mut last.blocks, block);
    } else {
        blocks.push(block);
    }
}

/// Puts a document together from [`Block`]s. [`finish`](Self::finish) is the only way to get a graph
/// from them
#[derive(Clone, Debug, Default)]
pub struct DocumentBuilder {
    title: Vec<InlineNode>,
    authors: Vec<Author>,
    attributes: Attributes,
    base_directory: Option<PathBuf>,
    blocks: Vec<Node>,
}

impl DocumentBuilder {
    /// An empty document
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the document's title
    pub fn title(&mut self, title: impl IntoIterator<Item = Inline>) -> &mut Self {
        self.title = joined(title);
        self
    }

    /// Adds an author, and their email address. As in AsciiDoc, a name of up to three words is a
    /// first name, a middle one and a last one, and an underscore in it is a space (`Ursula K.
    /// Le_Guin`)
    pub fn author(&mut self, name: &str, email: Option<&str>) -> &mut Self {
        let mut author = Author::from_name(&encoded(name));
        author.address = email.map(encoded).unwrap_or_default();
        self.authors.push(author);
        self
    }

    /// Sets a document attribute, as `:name: value` does in an AsciiDoc document's header: `doctype`
    /// (`article` or `book`), `lang`, `toc`, `sectnums`, etc. Some need no value (`""`)
    pub fn attribute(&mut self, name: &str, value: &str) -> &mut Self {
        self.attributes.set(&name.to_lowercase(), &encoded(value));
        self
    }

    /// Turns off an attribute that is on unless it is unset, as `:name!:` does: `sectids`, say
    pub fn unset_attribute(&mut self, name: &str) -> &mut Self {
        self.attributes.unset(&name.to_lowercase());
        self
    }

    /// Sets the directory that the images' paths are from. Without one, no files are read, and
    /// DOCX leaves the images out; an empty path is the current directory
    pub fn base_directory(&mut self, directory: impl Into<PathBuf>) -> &mut Self {
        self.base_directory = Some(directory.into());
        self
    }

    /// Adds a block to the end of the document. After a section, it goes in that section, as it does
    /// in [`Block::section`]
    pub fn push(&mut self, block: Block) -> &mut Self {
        nest(&mut self.blocks, block.0);
        self
    }

    /// Makes the graph
    pub fn finish(mut self) -> Result<Asg, BuildError> {
        let doctype = self.attributes.get("doctype").unwrap_or_default();
        let doctype = Doctype::from_attribute(doctype)
            .ok_or_else(|| BuildError::Doctype(doctype.to_string()))?;
        check_headings(&self.blocks, Place::Document, doctype)?;
        mark_lists(&mut self.blocks, 0, 0);

        let mut asg = Asg::new();
        asg.doctype = doctype;
        asg.base_directory = self.base_directory;
        for (name, value) in self.attributes.values() {
            asg.note_header_attribute(name, Some(value));
        }
        let mut header = Header::new();
        header.title = self.title;
        header.authors = Some(self.authors).filter(|authors| !authors.is_empty());
        header.fill_in_from(&self.attributes, false);
        if !header.is_empty() {
            asg.add_header(header, &self.attributes);
        }
        for block in self.blocks {
            asg.push_block(block)?;
        }
        let numbering = Numbering::from_attributes(&self.attributes);
        let (mut line, mut count) = (0, 0);
        for block in &mut asg.blocks {
            block.place_headings(&numbering, &mut line, &mut count);
        }
        // (the parser has references to work out here)
        asg.finish(&self.attributes, |_, _| Ok::<(), BuildError>(()))?;
        Ok(asg)
    }
}

/// What some blocks are in
#[derive(Clone, Copy)]
enum Place {
    Document,
    /// A section, with its level
    Section(usize),
    /// Another block, which can't have sections
    Block,
}

/// Checks that sections and headings have levels that go together, and are where they can be
fn check_headings(blocks: &[Node], place: Place, doctype: Doctype) -> Result<(), BuildError> {
    for block in blocks {
        let line = block.line().ok();
        let inside = match block {
            Node::Section(section) => {
                let level = section.level;
                if level > MAX_LEVEL {
                    return Err(BuildError::HeadingLevel { line, level });
                }
                if level == 0 && doctype != Doctype::Book {
                    return Err(BuildError::PartOutsideBook { line });
                }
                match place {
                    Place::Section(parent) if level <= parent => {
                        return Err(BuildError::SubsectionLevel {
                            line,
                            level,
                            parent,
                        });
                    }
                    Place::Block => return Err(BuildError::SectionInBlock { line }),
                    _ => {}
                }
                Place::Section(level)
            }
            Node::Heading(heading) if !(1..=MAX_LEVEL).contains(&heading.level) => {
                return Err(BuildError::HeadingLevel {
                    line,
                    level: heading.level,
                });
            }
            _ => Place::Block,
        };
        check_headings(block.child_blocks(), inside, doctype)?;
    }
    Ok(())
}

/// Gives lists the markers they would have in AsciiDoc, which numbered lists get their kind of
/// number from: one more `*` or `.` for each list of the same kind that they are in
fn mark_lists(blocks: &mut [Node], bullets: usize, numbers: usize) {
    for block in blocks {
        let (bullets, numbers) = match block {
            Node::List(list) if list.variant == ListVariant::Ordered => {
                list.set_marker(".".repeat(numbers + 1));
                (bullets, numbers + 1)
            }
            Node::List(list) => {
                list.set_marker("*".repeat(bullets + 1));
                (bullets + 1, numbers)
            }
            Node::ListItem(_) => (bullets, numbers),
            _ => (0, 0),
        };
        if let Some(blocks) = block.child_blocks_mut() {
            mark_lists(blocks, bullets, numbers);
        }
    }
}
