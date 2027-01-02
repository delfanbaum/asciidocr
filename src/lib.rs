//! Fast and (eventually) compliant Asciidoc parsing!
//!
//! (For information about Asciidoc, see <https://asciidoc.org/>)
//!
//! This crate provides a CLI tool (`asciidocr`) for working with/building asciidoc files, a way to
//! interface with the official Technology Compatibility Kit adapter (see
//! <https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-tck>) via the `json` backend, and
//! library access to the parser, scanner, backends, and Abstract Syntax Graph elements.
//!
//! # Using the library
//!
//! A [`Scanner`](scanner::Scanner) turns a document into tokens, a [`Parser`](parser::Parser)
//! builds its graph ([`Asg`](graph::asg::Asg)) from them, and a [backend](backends) renders the
//! graph:
//!
//! ```
//! use asciidocr::backends::htmlbook::render_htmlbook_embedded;
//! use asciidocr::parser::Parser;
//! use asciidocr::scanner::Scanner;
//!
//! let adoc = "== A Section\n\nWith *a paragraph*.\n";
//! let graph = Parser::default().parse(Scanner::new(adoc))?;
//!
//! let html = render_htmlbook_embedded(&graph)?;
//! assert!(html.contains("<strong>a paragraph</strong>"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Use [`Parser::new`](parser::Parser::new) with a file's path to find its includes from its
//! directory. The command-line tool's dependencies come with the default `cli` feature, and the DOCX backend's with the default `docx` feature, so a
//! library user can leave them out with `default-features = false`.
//!
//! Programs that don't start from AsciiDoc can make a graph themselves, and use the same backends:
//! see [`graph::build`], which is experimental. For Markdown, the `asciidocr-markdown` crate does.
//!
//! NOTE: This crate is still in progress and nothing, including library elements, should be
//! considered stable. If something disappears that you're interested in, please open an [`issue`].
//!
//! While eventually the goal is to support the vast majority of the language features, many are
//! not yet implemented. Notable misses include:
//!
//! - Some Asciidoctor document attributes (e.g., `:toc:`, `:icons:`, etc.)
//! - Indented source blocks
//!
//! It's also important to note that though we have targeted (and are passing) all of the block and
//! inline compatibility tests included in the TCK, there have been areas where we've deviated from the
//! published schema, esp. in cases where it's not obvious what's to be done.
//!
//! Current backends (parse targets) includes:
//!
//! - [`HTMLBook`]: fairly good support; can be used as a relatively "unadorned" HTML generator
//! - Asciidoctor-style HTML: the same classes and structure Asciidoctor produces, so Asciidoctor's
//!   stylesheets apply (the stylesheets themselves are not included)
//! - Terminal text (the `term` feature, not on by default): styled and wrapped, to read in a
//!   terminal or embed in a terminal interface
//! - Docx (the `docx` feature, on by default): a manuscript-styled document, still maturing; it writes prose,
//!   headings, lists, tables, block images, footnotes and links (see `LIMITATIONS.adoc` for what
//!   it leaves out)
//!
//! [`issue`]: https://github.com/delfanbaum/asciidocr/issues
//! [`HTMLBook`]: https://oreillymedia.github.io/HTMLBook/

#![warn(missing_docs)]

pub mod backends;
pub mod errors;
pub mod graph;
pub mod parser;
// public for the command-line tool, which is a crate of its own
#[doc(hidden)]
pub mod paths;
pub mod scanner;
