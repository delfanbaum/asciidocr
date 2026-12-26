//! Styled runs of text, the lines made of them, and writing those out

use std::rc::Rc;

use anstyle::Style;
use unicode_width::UnicodeWidthStr;

/// Text in one style
#[derive(Debug, Clone, Default)]
pub(super) struct Run {
    /// Free of control characters, other than newlines still to be wrapped
    pub(super) text: String,
    pub(super) style: Style,
    /// The address the text links to
    pub(super) link: Option<Rc<str>>,
    /// The source line the text starts on; 0 if it isn't from the source
    pub(super) line: usize,
    /// A line break the author asked for
    pub(super) hard_break: bool,
}

impl Run {
    /// Every piece of text is made here, so that nothing from the document can reach the terminal
    /// as an escape sequence
    pub(super) fn new(text: impl AsRef<str>, style: Style) -> Self {
        Run {
            text: sanitize(text.as_ref()),
            style,
            ..Run::default()
        }
    }

    pub(super) fn at(mut self, line: usize) -> Self {
        self.line = line;
        self
    }

    /// A piece of this run: this text, styled and linked as the run is. (Unlike
    /// `..run.clone()`, this doesn't copy the run's text, which made wrapping quadratic.)
    pub(super) fn with_text(&self, text: String) -> Self {
        Run {
            text,
            style: self.style,
            link: self.link.clone(),
            line: self.line,
            hard_break: self.hard_break,
        }
    }

    pub(super) fn hard_break() -> Self {
        Run {
            hard_break: true,
            ..Run::default()
        }
    }

    pub(super) fn width(&self) -> usize {
        self.text.width()
    }
}

/// Drops control characters (newlines are kept, and tabs become spaces)
pub(super) fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>()
        .replace('\t', "    ")
}

/// A line of output
#[derive(Debug, Clone, Default)]
pub(super) struct Line {
    pub(super) runs: Vec<Run>,
    /// The source line the output line starts on
    pub(super) source: Option<usize>,
}

impl Line {
    pub(super) fn new(runs: Vec<Run>) -> Self {
        let source = runs.iter().map(|run| run.line).find(|line| *line > 0);
        Line { runs, source }
    }

    pub(super) fn blank() -> Self {
        Line::default()
    }

    pub(super) fn width(&self) -> usize {
        self.runs.iter().map(Run::width).sum()
    }

    /// Puts these runs before the line's own
    pub(super) fn prefix(&mut self, prefix: &[Run]) {
        self.runs.splice(0..0, prefix.iter().cloned());
    }
}

/// Writes lines out, with a gutter of line numbers this many digits wide if asked for
pub(super) fn emit(lines: &[Line], color: bool, gutter: Option<usize>) -> String {
    let mut out = String::new();
    for line in lines {
        let mut text = String::new();
        // neighbors in the same style and link are written as one
        let mut runs: Vec<(String, Style, Option<Rc<str>>)> = vec![];
        for run in &line.runs {
            match runs.last_mut() {
                Some((last, style, link)) if *style == run.style && *link == run.link => {
                    last.push_str(&run.text)
                }
                _ => runs.push((run.text.clone(), run.style, run.link.clone())),
            }
        }
        for (run, style, link) in runs {
            if let Some(link) = &link {
                text.push_str(&format!("\x1b]8;;{link}\x1b\\"));
            }
            if color && !style.is_plain() {
                text.push_str(&format!("{style}{run}{style:#}"));
            } else {
                text.push_str(&run);
            }
            if link.is_some() {
                text.push_str("\x1b]8;;\x1b\\");
            }
        }
        if let Some(digits) = gutter {
            let number = line.source.map(|line| line.to_string()).unwrap_or_default();
            let number = format!("{number:>digits$} ");
            if color && line.source.is_some() {
                let dim = super::style::DIM;
                out.push_str(&format!("{dim}{number}{dim:#}"));
            } else {
                out.push_str(&number);
            }
        }
        out.push_str(&text);
        while out.ends_with(' ') {
            out.pop();
        }
        out.push('\n');
    }
    out
}
