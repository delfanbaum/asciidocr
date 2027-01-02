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
//!   gives headings, for most titles. See [`use_github_ids`] for those that differ.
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
//! - **HTML** is left out, with a warning, except for `<br>`, which is a line break, and comments,
//!   which are just left out.
//! - **Front matter** isn't read. Take it off first.

use asciidocr::errors::BuildError;
use asciidocr::graph::asg::Asg;
use asciidocr::graph::build::{Block, DocumentBuilder, Inline};
use pulldown_cmark::Event;

pub use pulldown_cmark;

mod convert;

/// How to convert a document
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Options {
    /// Whether a `#` heading that the document starts with is its title, and not a section. Then
    /// `##` headings are the main sections, and any other `#` is taken for one too, with a warning.
    /// Otherwise `#` headings are the main sections (a book's chapters). On by default
    pub first_heading_is_title: bool,
    /// How many levels to move every heading down, for a file that goes under a heading of the
    /// caller's: with 1, `#` is a section in a chapter. It comes after what
    /// [`first_heading_is_title`](Self::first_heading_is_title) does. Headings that would be deeper
    /// than the deepest level, 5, have that one, with a warning
    pub shift_headings: usize,
    /// Whether straight quotes become curly ones, `--` and `---` dashes, and `...` an ellipsis. Off
    /// by default
    pub smart_punctuation: bool,
    /// The directory that the file is in, from the document's
    /// [base directory](DocumentBuilder::base_directory), as images' paths are from the file. Empty
    /// by default, when it is the same one
    pub image_directory: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            first_heading_is_title: true,
            shift_headings: 0,
            smart_punctuation: false,
            image_directory: String::new(),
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

/// A code block, for a caller to make something else of (see [`convert_with`])
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct CodeBlock<'a> {
    /// What is after the fence (```` ```rust,no_run ````); nothing for an indented block
    pub info: &'a str,
    /// The code, as written
    pub code: &'a str,
    /// The line the block starts on, which is its fence's
    pub line: usize,
}

impl<'a> CodeBlock<'a> {
    /// The language it says it is in: the first word after the fence, without what can come after a
    /// comma
    pub fn language(&self) -> Option<&'a str> {
        self.info
            .split(|c: char| c.is_whitespace() || c == ',')
            .next()
            .filter(|language| !language.is_empty())
    }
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
    convert_with(markdown, options, |_| None)
}

/// Converts Markdown, with the caller's own blocks instead of some of its code blocks. `code_block`
/// is called with each, and returns `None` for those that are only code. (One in a footnote is
/// text.)
///
/// A poem, say, which [`inlines`] makes text of, a line at a time:
///
/// ```
/// use asciidocr::graph::build::{Block, Inline};
/// use asciidocr_markdown::{Options, convert_with, inlines};
///
/// let options = Options::default();
/// let markdown = "```verse\nO *tide*,\n  come in\n```\n";
/// let converted = convert_with(markdown, &options, |block| {
///     (block.language() == Some("verse")).then(|| {
///         let mut poem = vec![];
///         for (number, line) in block.code.lines().enumerate() {
///             if number > 0 {
///                 poem.push(Inline::text("\n"));
///             }
///             let words = line.trim_start();
///             poem.push(Inline::text(&line[..line.len() - words.len()]));
///             poem.extend(inlines(words, block.line + 1 + number, &options));
///         }
///         vec![Block::verse(poem).at_line(block.line)]
///     })
/// });
/// assert_eq!(converted.blocks.len(), 1);
/// ```
pub fn convert_with(
    markdown: &str,
    options: &Options,
    code_block: impl FnMut(&CodeBlock) -> Option<Vec<Block>>,
) -> Converted {
    convert_events(events(markdown, 1, options), options, code_block)
}

/// Reads Markdown as [`pulldown_cmark`]'s events, each with the line it is on, for
/// [`convert_events`] and [`inlines_of_events`]. `first_line` is the line that the text starts on,
/// for the warnings: 1, unless it is a part of a file
pub fn events<'a>(
    markdown: &'a str,
    first_line: usize,
    options: &Options,
) -> Vec<(Event<'a>, usize)> {
    convert::read(markdown, first_line, options)
}

/// Converts events, as [`convert_with`] does Markdown: those that [`events`] gives, with changes, or
/// the caller's own. What they have that [`events`] never gives (math, definition lists) is left
/// out, with a warning
pub fn convert_events<'a>(
    events: impl IntoIterator<Item = (Event<'a>, usize)>,
    options: &Options,
    mut code_block: impl FnMut(&CodeBlock) -> Option<Vec<Block>>,
) -> Converted {
    convert::Converter::new(events.into_iter().collect(), options, &mut code_block).convert()
}

/// Converts Markdown to text with formatting, for a block of the caller's own. If there are several
/// paragraphs, there is a space between them. Nothing else is a block: a line of a poem that starts
/// with `1914. ` or `- ` keeps it. Footnotes have to be in the same text as their marks.
/// `first_line` is as for [`events`]
pub fn inlines(markdown: &str, first_line: usize, options: &Options) -> Vec<Inline> {
    inlines_of_events(convert::read_text(markdown, first_line, options), options)
}

/// Converts events to text with formatting, as [`inlines`] does Markdown. [`events`] reads a document,
/// though, so what starts a list, say, isn't in the text
pub fn inlines_of_events<'a>(
    events: impl IntoIterator<Item = (Event<'a>, usize)>,
    options: &Options,
) -> Vec<Inline> {
    convert::Converter::new(events.into_iter().collect(), options, &mut |_| None).convert_inlines()
}

/// Has a document's sections get IDs like those that GitHub gives headings, which links in Markdown
/// are written for ([`to_graph`] does this). They are still made as AsciiDoc's are, so some differ,
/// and a link that is written for GitHub's doesn't find them:
///
/// - Punctuation between spaces: `Bells & Horns` is `bells-horns` here and `bells--horns` there
/// - Periods in a word: `Node.js` is `node-js` here and `nodejs` there
/// - Titles that are there more than once: the second `Notes` is `notes-2` here and `notes-1` there.
///   With three or more, `#notes-2` is a link to the second here and the third there, and there is
///   no warning
/// - The document's title (see [`Options::first_heading_is_title`]), which has no ID here
pub fn use_github_ids(document: &mut DocumentBuilder) {
    document
        .attribute("idprefix", "")
        .attribute("idseparator", "-");
}
