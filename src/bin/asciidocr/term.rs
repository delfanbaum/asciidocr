//! Showing a document in the terminal: how the command line's options and the terminal itself
//! settle what the `term` backend does, and where its output goes

use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

use anyhow::{Context, Result};
use log::warn;

use asciidocr::{
    backends::term::{LinkStyle, TermOptions, render_term},
    graph::asg::Asg,
};

use crate::cli::{Cli, ColorChoice, LinkChoice, Warnings};
use crate::logger;
use crate::pager::{self, Pager};

/// Where the text is going, which is settled before parsing so that the parser's warnings can be
/// held for the pager
pub struct Destination {
    output: Option<PathBuf>,
    to_terminal: bool,
    pager: Option<Pager>,
}

impl Destination {
    pub fn new(args: &Cli, output: Option<PathBuf>) -> Self {
        let to_terminal = output.is_none() && io::stdout().is_terminal();
        let pager = if to_terminal && !args.no_pager {
            pager::from_env().unwrap_or_else(|e| {
                warn!("Unable to read the pager's command ({e}); not paging");
                None
            })
        } else {
            None
        };
        if pager.is_some() && args.warnings != Some(Warnings::Off) {
            logger::hold_warnings();
        }
        Destination {
            output,
            to_terminal,
            pager,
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
                let passed_through = self.pager.as_ref().is_none_or(Pager::is_less);
                if options.color && self.to_terminal && passed_through && makes_links() {
                    LinkStyle::Clickable
                } else {
                    LinkStyle::Inline
                }
            }
        };
        options.line_numbers = args.with_line_numbers;
        options.code_numbers = !args.no_code_numbers;
        options.toc = !args.no_toc;
        options
    }

    pub fn show(self, args: &Cli, graph: &Asg) -> Result<()> {
        let options = self.options(args);
        let document = render_term(graph, &options)?;
        if let Some(path) = &self.output {
            return fs::write(path, document)
                .with_context(|| format!("unable to write {}", path.display()));
        }
        let child = self.pager.as_ref().and_then(|pager| {
            pager::start(pager).map_err(|e| (pager, e)).map_or_else(
                |(pager, e)| {
                    let warnings = logger::take_warnings();
                    warnings.iter().for_each(|warning| warn!("{warning}"));
                    warn!("Unable to start the pager {:?}: {e}", pager.program);
                    None
                },
                Some,
            )
        });
        match child {
            Some(child) => {
                let warnings = warning_block(&logger::take_warnings(), options.color);
                pager::show(child, &format!("{warnings}{document}"))?;
            }
            None => {
                let mut stdout = io::stdout().lock();
                pager::ignore_broken_pipe(
                    stdout
                        .write_all(document.as_bytes())
                        .and_then(|()| stdout.flush()),
                )?;
            }
        }
        Ok(())
    }
}

/// The warnings, to put above the document in the pager
fn warning_block(warnings: &[String], color: bool) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let (start, end) = if color {
        ("\x1b[33m", "\x1b[0m")
    } else {
        ("", "")
    };
    let mut block = String::new();
    for warning in warnings {
        // a warning can quote the document, so it is cleaned as the document is
        let warning: String = warning.chars().filter(|c| !c.is_control()).collect();
        block.push_str(&format!("{start}Warning:{end} {warning}\n"));
    }
    block.push('\n');
    block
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
