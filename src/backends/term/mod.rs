//! The terminal backend: a document as styled text to read in a terminal
//!
//! The output reads like a rendered page: markup is replaced by colors and layout, lines are
//! wrapped to a width, and it can be piped into a pager or embedded in a terminal interface. It is
//! written in Rust rather than templates, as layout depends on the width. ("The `term` backend"
//! in `ROADMAP.adoc` says how each element looks.)
//!
//! Inlines become [`Run`]s of styled text, which are wrapped into [`Line`]s; escape codes are only
//! written at the end, a line at a time, so that any line can be shown on its own.

mod block;
mod contents;
mod inline;
mod line;
mod list;
mod style;
mod table;
mod verbatim;
mod wrap;

use crate::errors::ConversionError;
use crate::graph::asg::Asg;

/// The narrowest a page can be; a narrower width is taken as this one
const MIN_WIDTH: usize = 20;

/// How links are shown
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum LinkStyle {
    /// The address follows the text, as nothing says whether the terminal can make links
    #[default]
    Auto,
    /// The text is a link (OSC 8), with no address shown
    Clickable,
    /// The address follows the text
    Inline,
}

/// How to lay out and style a document. Start from the default and set what you want.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct TermOptions {
    /// The columns to wrap lines at, line numbers included
    pub width: usize,
    /// Style the text with escape codes. Without them, the output is plain text
    pub color: bool,
    /// How links are shown
    pub links: LinkStyle,
    /// Show, beside each line, the line of the source that it starts on
    pub line_numbers: bool,
    /// Number the lines of source blocks
    pub code_numbers: bool,
    /// List the headings where the document asks for a table of contents
    pub toc: bool,
}

impl Default for TermOptions {
    fn default() -> Self {
        TermOptions {
            width: 80,
            color: true,
            links: LinkStyle::Auto,
            line_numbers: false,
            code_numbers: true,
            toc: true,
        }
    }
}

/// Renders a document as text for a terminal, ending with a newline (unless there is nothing to
/// show). Control characters in the document's text are left out, so that a document can't send
/// escape sequences of its own to the terminal.
pub fn render_term(graph: &Asg, options: &TermOptions) -> Result<String, ConversionError> {
    let width = options.width.max(MIN_WIDTH);
    let layout = |gutter: Option<usize>| {
        // the gutter takes its columns from the page
        let width = gutter.map_or(width, |digits| width.saturating_sub(digits + 1));
        block::Renderer::new(options).document(graph, width)
    };
    let mut gutter = options.line_numbers.then(|| {
        let last = graph.location.last().map_or(1, |end| end.line);
        last.to_string().len().max(3)
    });
    let mut lines = layout(gutter);
    // an included file can have more lines than the document, which shows once it is laid out
    let longest = lines.iter().filter_map(|line| line.source).max();
    let needed = longest.map_or(0, |line| line.to_string().len());
    if gutter.is_some_and(|digits| digits < needed) {
        gutter = Some(needed);
        lines = layout(gutter);
    }
    Ok(line::emit(&lines, options.color, gutter))
}
