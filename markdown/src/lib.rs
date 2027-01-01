//! Converts Markdown into the document graph of [`asciidocr`], so that its backends (DOCX, HTML
//! and others) can write it.
//!
//! **This is in development, and experimental**: it can change in any release, and will until at
//! least 1.0. What can't be converted is left out, and reported with [`log::warn!`].
//!
//! ```
//! use asciidocr::backends::htmlbook::render_htmlbook_embedded;
//! use asciidocr_markdown::{Options, to_graph};
//!
//! let graph = to_graph("# Tide Tables\n\n## Lights\n\n*Every* light.\n", &Options::default())?;
//! let html = render_htmlbook_embedded(&graph)?;
//! assert!(html.contains("<em>Every</em> light."));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! To make one document of several files, or to give it an author and attributes, [`convert`] each
//! and add them to a [`DocumentBuilder`]:
//!
//! ```
//! use asciidocr::graph::build::{DocumentBuilder, Inline};
//! use asciidocr_markdown::{Options, convert, use_github_ids};
//!
//! let mut options = Options::default();
//! options.first_heading_is_title = false;
//!
//! let mut book = DocumentBuilder::new();
//! book.title([Inline::text("Tide Tables")]).author("Jane Doe", None);
//! use_github_ids(&mut book);
//! for chapter in ["# Lights\n\nSee [the bells](#bells).\n", "# Bells\n\nThey ring.\n"] {
//!     for block in convert(chapter, &options).blocks {
//!         book.push(block);
//!     }
//! }
//! let graph = book.finish()?;
//! assert_eq!(graph.blocks.len(), 2);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # What becomes of it
//!
//! - **Headings** are sections, which hold what comes after them. If the document starts with a `#`
//!   heading, that is its title, `##` is a main section, and so on; see
//!   [`Options::first_heading_is_title`].
//! - **Links** to a fragment (`#leading-lights`) are cross references. Their IDs are those GitHub
//!   gives headings, as long as the title only has letters, numbers, hyphens and spaces or
//!   punctuation next to a letter: `Bells & Horns` is `bells-horns` here and `bells--horns` there.
//! - **Lists** keep the number they start with, and their checkboxes. As in AsciiDoc, a numbered list
//!   in another has letters, and one in that has Roman numerals. A heading in a list or a block
//!   quote is only a heading, not a section.
//! - **Code blocks** keep their language, the first word after the fence.
//! - **Rules** are thematic breaks, which are scene breaks in DOCX.
//! - **Images** that are alone in a paragraph are blocks, and a title (`![alt](a.png "Title")`) is
//!   their caption. Any other is in the text, without its title, and DOCX leaves it out, with a
//!   warning. Their files are only read if the document has a
//!   [base directory](DocumentBuilder::base_directory), which [`to_graph`]'s doesn't: to have
//!   images in DOCX, use [`convert`] and a [`DocumentBuilder`].
//! - **Tables** keep their columns' alignment. If nothing is in the header row, there is none.
//! - **Footnotes** go where their marks are. They hold only text, so one with several paragraphs, or
//!   a list, is made one paragraph, with a warning, and a footnote in a footnote is left out. If two
//!   marks are for one footnote, it is there twice. Each call to [`convert`] has footnotes of its
//!   own, so several files can use the same labels.
//! - **Nesting** has a limit, as the backends do. A list or a quote that is in eight others is made a
//!   paragraph, with a warning, and formatting more than six deep is only its text.
//! - **HTML** is left out, with a warning, except for comments, which are just left out.
//! - **Front matter** isn't read. Take it off first.

use asciidocr::errors::BuildError;
use asciidocr::graph::asg::Asg;
use asciidocr::graph::build::{Block, DocumentBuilder, Inline};

mod convert;

/// How to convert a document
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// Whether a `#` heading that the document starts with is its title, and not a section. Then
    /// `##` headings are the main sections, and any other `#` is taken for one too, with a warning.
    /// Otherwise `#` headings are the main sections (a book's chapters). On by default
    pub first_heading_is_title: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            first_heading_is_title: true,
        }
    }
}

/// What some Markdown became
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct Converted {
    /// The title, if it has one (see [`Options::first_heading_is_title`])
    pub title: Option<Vec<Inline>>,
    /// Everything else, in order. A section doesn't hold what comes after it yet: a
    /// [`DocumentBuilder`] or a [`Block::section`] that they are added to sees to that
    pub blocks: Vec<Block>,
}

/// Converts Markdown to a whole document
pub fn to_graph(markdown: &str, options: &Options) -> Result<Asg, BuildError> {
    let converted = convert(markdown, options);
    let mut document = DocumentBuilder::new();
    use_github_ids(&mut document);
    if let Some(title) = converted.title {
        document.title(title);
    }
    for block in converted.blocks {
        document.push(block);
    }
    document.finish()
}

/// Converts Markdown to a title and blocks, to make a document with
pub fn convert(markdown: &str, options: &Options) -> Converted {
    let notes = convert::Converter::new(markdown, options).read_notes();
    convert::Converter::new(markdown, options).convert(notes)
}

/// Has a document's sections get IDs like those that GitHub gives headings, which links in Markdown
/// are written for ([`to_graph`] does this)
pub fn use_github_ids(document: &mut DocumentBuilder) {
    document
        .attribute("idprefix", "")
        .attribute("idseparator", "-");
}
