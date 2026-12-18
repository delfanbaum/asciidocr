//! Showing a document in the terminal: how the command line's options and the terminal itself
//! settle what the `term` backend does, and where its output goes

use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

use anyhow::{Context, Result};

use asciidocr::{
    backends::term::{LinkStyle, TermOptions, render_term},
    graph::asg::Asg,
};

use crate::cli::{Cli, ColorChoice, LinkChoice};

/// Where the text is going
pub struct Destination {
    output: Option<PathBuf>,
    to_terminal: bool,
}

impl Destination {
    pub fn new(output: Option<PathBuf>) -> Self {
        let to_terminal = output.is_none() && io::stdout().is_terminal();
        Destination {
            output,
            to_terminal,
        }
    }

    fn options(&self, args: &Cli) -> TermOptions {
        let mut options = TermOptions::default();
        options.color = match args.color.unwrap_or(ColorChoice::Auto) {
            ColorChoice::Always => true,
            ColorChoice::Never => false,
            ColorChoice::Auto => {
                self.to_terminal
                    && env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
                    && env::var_os("TERM").is_none_or(|term| term != "dumb")
            }
        };
        options.width = args.width.map_or_else(
            || {
                let terminal = self
                    .to_terminal
                    .then(terminal_size::terminal_size)
                    .flatten()
                    .map(|(width, _)| usize::from(width.0));
                terminal.map_or(options.width, |width| width.min(options.width))
            },
            usize::from,
        );
        options.links = match args.links.unwrap_or(LinkChoice::Auto) {
            LinkChoice::Clickable => LinkStyle::Clickable,
            LinkChoice::Inline => LinkStyle::Inline,
            LinkChoice::Auto => {
                if options.color && self.to_terminal && makes_links() {
                    LinkStyle::Clickable
                } else {
                    LinkStyle::Inline
                }
            }
        };
        options.line_numbers = args.with_line_numbers;
        options.code_numbers = !args.no_code_numbers;
        options
    }

    pub fn show(self, args: &Cli, graph: &Asg) -> Result<()> {
        let options = self.options(args);
        let document = render_term(graph, &options)?;
        if let Some(path) = &self.output {
            return fs::write(path, document)
                .with_context(|| format!("unable to write {}", path.display()));
        }
        let mut stdout = io::stdout().lock();
        stdout.write_all(document.as_bytes())?;
        stdout.flush()?;
        Ok(())
    }
}

/// Whether the terminal is one we know makes links of OSC 8 sequences. Terminals don't say, so
/// anything else gets the address written out
fn makes_links() -> bool {
    let variable = |name| env::var(name).unwrap_or_default();
    // a multiplexer may not pass them on
    if env::var_os("TMUX").is_some() || variable("TERM").starts_with("screen") {
        return false;
    }
    let program = variable("TERM_PROGRAM");
    let term = variable("TERM");
    matches!(
        program.as_str(),
        "iTerm.app" | "WezTerm" | "ghostty" | "vscode"
    ) || term.contains("kitty")
        || term.contains("ghostty")
        || env::var_os("WT_SESSION").is_some()
        || variable("VTE_VERSION")
            .parse::<u32>()
            .is_ok_and(|version| version >= 5000)
}
