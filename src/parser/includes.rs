//! Include directives: resolving their targets and parsing the files they include

use std::{
    fmt::Debug,
    fs,
    path::{Path, PathBuf},
    str::FromStr,
};

use log::{info, warn};
use once_cell::sync::Lazy;
use regex::Regex;

use crate::paths;
use crate::scanner::{Token, TokenType};
use crate::{
    errors::{ParserError, ScannerError},
    scanner::Scanner,
};
use crate::{graph::asg::Asg, graph::metadata::target_and_attrs_from_token};

use super::{Parser, UnresolvedInclude};

/// How deeply includes can nest (Asciidoctor's `max-include-depth`)
const MAX_INCLUDE_DEPTH: usize = 64;

static RE_LINE_RANGES: Lazy<Regex> = Lazy::new(|| Regex::new(r#"([^,;]*)"#).unwrap());

/// Which part of a file an include asks for, and how it is parsed
pub(super) struct IncludedText {
    /// The lines asked for, if some were
    lines: Vec<i32>,
    /// Whether everything after the last of them is, too
    to_end: bool,
    /// The tags asked for, if some were
    tags: Vec<String>,
    /// The tag that the current line is in, of those asked for
    current_tag: Option<String>,
    /// Whether it's parsed as Asciidoc, rather than being text
    is_asciidoc: bool,
}

impl IncludedText {
    /// A whole Asciidoc file
    pub(super) fn everything() -> Self {
        IncludedText {
            lines: vec![],
            to_end: false,
            tags: vec![],
            current_tag: None,
            is_asciidoc: true,
        }
    }

    /// Whether only some of the lines are included
    pub(super) fn is_selective(&self) -> bool {
        !self.lines.is_empty() || !self.tags.is_empty()
    }

    /// Whether this token, the file's next one, is included
    fn includes(&mut self, token: &Token) -> bool {
        if !self.lines.is_empty() {
            if !self.lines.contains(&(token.line as i32)) {
                return false;
            } else if self.to_end && &(token.line as i32) >= self.lines.last().unwrap() {
                self.lines.clear()
            }
        }
        if !self.tags.is_empty() {
            if token.token_type() == TokenType::StartTag
                && let Some(tag) = token.tag()
                && self.tags.contains(&tag)
            {
                self.current_tag = Some(tag);
                return false;
            }
            if token.token_type() == TokenType::EndTag
                && let Some(tag) = token.tag()
                && self.current_tag == Some(tag)
            {
                self.current_tag = None;
                return false;
            }
            return self.current_tag.is_some();
        }
        true
    }

    /// Goes past text that a conditional hides
    pub(super) fn pass_over(&mut self, mut scanner: Scanner) -> Result<(), ParserError> {
        // (the conditionals inside it are hidden too, but not the tags in them)
        scanner.ignore_conditionals();
        for result in scanner {
            self.includes(&result.map_err(ParserError::Scanner)?);
        }
        Ok(())
    }
}

impl Parser {
    /// Parses the tokens of an included file that the include asks for, or of what a conditional
    /// holds
    pub(super) fn parse_included_text(
        &mut self,
        tokens: impl Iterator<Item = Result<Token, ScannerError>>,
        included: &mut IncludedText,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        for result in tokens {
            let token = result.map_err(ParserError::Scanner)?;
            if self.active_includes.is_empty() {
                self.line = token.line;
            }
            let is_included = included.includes(&token);
            if token.token_type() == TokenType::Conditional {
                self.parse_conditional(&token, is_included, included, asg)?;
            } else if !is_included {
                continue;
            } else if included.is_asciidoc {
                self.token_into(token, asg)?;
            } else {
                // allow EOFs to pass through; otherwise just parse as text
                if matches!(token.token_type(), TokenType::Eof) {
                    self.last_token_type = TokenType::Eof;
                } else {
                    self.last_token_type = TokenType::Text;
                }
                self.parse_text(token)?;
            }
        }
        Ok(())
    }

    pub(super) fn parse_include(&mut self, token: Token, asg: &mut Asg) -> Result<(), ParserError> {
        // placeholders
        let mut included_text = IncludedText::everything();
        included_text.is_asciidoc = false;

        let (target, meta) = target_and_attrs_from_token(&token)?;
        info!("Parsing included file: {}", target);
        // an include's level offset is only for the file it includes
        let outer_level_offset = self.level_offset;
        let mut offsets_levels = false;
        // check for level offsets in the include
        if let Some(metadata) = meta {
            if let Some(value) = metadata.attributes.get("leveloffset") {
                self.parse_level_offset(value);
                offsets_levels = true;
            }
            if let Some(value) = metadata.attributes.get("lines") {
                included_text.lines = extract_page_ranges(value);
                if let Some(line) = included_text.lines.last()
                    && *line == -1
                {
                    included_text.to_end = true;
                    included_text.lines.pop();
                }
            }
            if let Some(value) = metadata.attributes.get("tag") {
                included_text.tags.push(value.clone());
            } // it can either be tag or tags, which is annoying!
            if let Some(value) = metadata.attributes.get("tags") {
                included_text
                    .tags
                    .extend(value.split(";").map(|tag| tag.to_string()));
            }
        }

        if !self.read_includes {
            warn!(
                "Line {}: Includes are turned off; skipping {target}",
                token.line
            );
            self.record_unresolved_include(token.line, target);
            self.level_offset = outer_level_offset;
            return Ok(());
        }

        // calculate target, given that it's relative; if there is something on the stack, use
        // that, else use self.origin
        let resolved_target = match self.resolve_target(token.line, &target) {
            Ok(resolved) => resolved,
            Err(e) if self.skip_unresolved_includes => {
                warn!("{e}; skipping the include");
                self.record_unresolved_include(token.line, target);
                self.level_offset = outer_level_offset;
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        // the directive's attributes, which choose the part of the file it includes
        let attributes = token.lexeme[token.lexeme.find('[').unwrap_or(0)..].to_string();
        let include = (resolved_target.clone(), attributes);
        // the whole document, included from inside itself
        let includes_document = include.1 == "[]"
            && paths::canonicalize(&self.origin_file).ok().as_ref() == Some(&include.0);
        let refusal = if includes_document || self.active_includes.contains(&include) {
            Some("includes itself")
        } else if self.active_includes.len() >= MAX_INCLUDE_DEPTH {
            Some("is nested too deeply")
        } else {
            None
        };
        if let Some(refusal) = refusal {
            warn!(
                "Line {}: {target} {refusal}; skipping the include",
                token.line
            );
            self.level_offset = outer_level_offset;
            return Ok(());
        }
        self.included_files.push(resolved_target.clone());
        self.file_stack.push(target.clone());

        let current_block_stack_len = self.block_stack.len();

        // Are we including another asciidoc file that should be scanned and parsed?
        if matches!(
            target.split('.').next_back().unwrap_or(""),
            "adoc" | "asciidoc" | "txt" // note that per the spec we parse txt as asciidoc
        ) {
            included_text.is_asciidoc = true;
        }

        // now parse the file (or skip it, if it can't be read)
        let Some(included) = open_file(resolved_target) else {
            self.file_stack.pop();
            self.record_unresolved_include(token.line, target);
            self.level_offset = outer_level_offset;
            return Ok(());
        };
        self.active_includes.push(include);
        let mut scanner = Scanner::new_with_stack(&included, self.file_stack.clone());
        scanner.set_table_delimiter(self.open_table_delimiter());
        self.parse_included_text(scanner, &mut included_text, asg)?;

        // clean up inlines
        self.add_inlines_to_block_stack()?;

        // get the blocks stack back to where it was; inside a delimited block, though, the blocks
        // from the include wait on the stack, in order, for its closing delimiter to collect them
        while self.block_stack.len() > current_block_stack_len
            && self.open_delimited_block_lines.is_empty()
        {
            self.add_last_block_to_graph(asg)?
        }
        // ...then pop the file off the stack
        self.file_stack.pop();
        self.active_includes.pop();
        if offsets_levels {
            self.level_offset = outer_level_offset;
        }
        Ok(())
    }

    /// Notes an include that was left out, found in the file now being parsed
    fn record_unresolved_include(&mut self, line: usize, target: String) {
        self.unresolved_includes.push(UnresolvedInclude {
            target,
            line,
            files: self.file_stack.clone(),
        });
    }

    pub(super) fn check_target(&self, token_line: usize, target: &str) -> Result<(), ParserError> {
        if self.resolve_targets {
            match self.resolve_target(token_line, target) {
                Ok(_) => Ok(()),
                Err(e) => Err(e),
            }
        } else {
            Ok(())
        }
    }

    fn resolve_target(&self, token_line: usize, target: &str) -> Result<PathBuf, ParserError> {
        if !self.file_stack.is_empty() {
            let mut resolved_target = self.origin_directory.clone();
            // may as well follow the rabbit hole
            for file in self.file_stack.iter() {
                if let Some(parent) = PathBuf::from_str(file).unwrap().parent() {
                    resolved_target.push(parent)
                }
            }
            match paths::canonicalize(&resolved_target.join(target)) {
                Ok(p) => Ok(p),
                Err(_) => Err(ParserError::TargetResolution(token_line, target.into())),
            }
        } else {
            match paths::canonicalize(&self.origin_directory.join(target)) {
                Ok(p) => Ok(p),
                Err(_) => Err(ParserError::TargetResolution(token_line, target.into())),
            }
        }
    }
}

/// The contents of an included file, or `None` (with a warning) if it can't be read
pub(super) fn open_file<P>(filename: P) -> Option<String>
where
    P: AsRef<Path> + Into<PathBuf> + Debug,
{
    match fs::read_to_string(&filename) {
        Ok(file_string) => Some(file_string),
        Err(e) => {
            warn!("Unable to read file {:?}: {e}", filename);
            None
        }
    }
}

/// Extracts included page ranges from the "lines=" attribute of an include directive
fn extract_page_ranges(ranges_str: &str) -> Vec<i32> {
    let mut ranges: Vec<i32> = vec![];

    let mut captured_ranges = RE_LINE_RANGES.captures_iter(ranges_str).peekable();
    while let Some(range) = captured_ranges.next() {
        let (range_str, [_]) = range.extract();
        let parts: Vec<&str> = range_str.split("..").collect();
        if !parts.is_empty() {
            let start = parts[0].parse::<i32>().unwrap_or(0);
            if parts.len() == 2 {
                // if there is an end value
                if let Ok(mut end) = parts[1].parse::<i32>() {
                    if end == -1 {
                        // if we're reading to the end, read to the end
                        ranges.push(start);
                        ranges.push(-1);
                    } else {
                        end += 1; // because we want an inclusive range 
                        ranges.extend(start..end)
                    }
                } else if captured_ranges.peek().is_none() {
                    ranges.push(start);
                    ranges.push(-1); // signals that we read to the end
                }
            } else {
                ranges.push(start);
            }
        }
    }
    ranges
}
