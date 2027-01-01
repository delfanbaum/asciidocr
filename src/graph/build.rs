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
//! The sections of a built document have **made-up columns**: the backends tell sections apart by
//! where they start, and sections from several files, say, can all start on line 1. So each one's
//! [`Location::col`](super::location::Location::col) is its number in the document. This shows in
//! the document's JSON.

use std::path::PathBuf;

use once_cell::sync::Lazy;
use regex::Regex;

use super::asg::{Asg, Doctype};
use super::attributes::Attributes;
use super::blocks::{Block as Node, LeafBlock, LeafBlockForm, LeafBlockName, Section};
use super::header::{Author, Header};
use super::inlines::{
    Inline as InlineNode, InlineLiteral, InlineLiteralName, InlineRef, InlineRefVariant,
    InlineSpan, InlineSpanForm, InlineSpanVariant, LineBreak,
};
use super::metadata::ElementMetadata;
use super::sections::Numbering;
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

/// A block: a section or a paragraph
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

    /// Gives the block an ID, for cross references. A section without one gets one made from its
    /// title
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
        // (sections and paragraphs can both have it)
        let _ = self.0.add_metadata(metadata);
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
    pub fn finish(self) -> Result<Asg, BuildError> {
        let doctype = self.attributes.get("doctype").unwrap_or_default();
        let doctype = Doctype::from_attribute(doctype)
            .ok_or_else(|| BuildError::Doctype(doctype.to_string()))?;
        check_sections(&self.blocks, None, doctype)?;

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
            block.place_sections(&numbering, &mut line, &mut count);
        }
        // (the parser has references to work out here)
        asg.finish(&self.attributes, |_, _| Ok::<(), BuildError>(()))?;
        Ok(asg)
    }
}

/// Checks that sections have levels that go together
fn check_sections(
    blocks: &[Node],
    parent: Option<usize>,
    doctype: Doctype,
) -> Result<(), BuildError> {
    for block in blocks {
        let Node::Section(section) = block else {
            continue;
        };
        let level = section.level;
        let line = Some(section.line()).filter(|line| *line > 0);
        if level > MAX_LEVEL {
            return Err(BuildError::SectionLevel { line, level });
        }
        if level == 0 && doctype != Doctype::Book {
            return Err(BuildError::PartOutsideBook { line });
        }
        if let Some(parent) = parent.filter(|parent| level <= *parent) {
            return Err(BuildError::SubsectionLevel {
                line,
                level,
                parent,
            });
        }
        check_sections(&section.blocks, Some(level), doctype)?;
    }
    Ok(())
}
