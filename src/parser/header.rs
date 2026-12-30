//! The document header (title, author and revision lines) and attribute entries

use std::fmt::Debug;

use log::warn;

use crate::backends::Backends;
use crate::errors::ParserError;
use crate::graph::passthrough::Passthrough;
use crate::graph::{asg::Asg, asg::Doctype, header::Author, header::Revision, location::Location};
use crate::scanner::{Token, TokenType};

use super::Parser;

/// The lines of the document header, in order
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeaderLine {
    Title,
    /// the line under the title, if it isn't an attribute entry
    Author,
    /// the line under the author line
    Revision,
    /// attribute entries (and anything else) to the end of the header
    Rest,
}

/// The attribute's name, if it was given by an older one
fn current_name(name: &str) -> &str {
    match name {
        "numbered" => "sectnums",
        _ => name,
    }
}

/// The attribute that a `name!` or `!name` key unsets
fn unset_name(key: &str) -> Option<&str> {
    key.strip_suffix('!').or_else(|| key.strip_prefix('!'))
}

/// An attribute set (or unset) before the document is read
#[derive(Debug, Clone)]
pub(super) struct PresetAttribute {
    name: String,
    /// `None` if it's unset
    value: Option<String>,
    /// Whether the document can change it
    is_default: bool,
    /// Whether [`set_backend`](Parser::set_backend) set it, so that the next call forgets it
    is_from_backend: bool,
}

/// An attribute entry's value, with the lines it goes on to (after a ` \\`) joined by spaces
fn joined_lines(value: &str) -> String {
    let lines: Vec<&str> = value
        .split('\n')
        .map(|line| line.strip_suffix(" \\").unwrap_or(line).trim())
        // (`+ \\` is a line break, which a value can't have here)
        .map(|line| line.strip_suffix(" +").unwrap_or(line))
        .collect();
    lines.join(" ")
}

/// How long (in bytes) other attributes' values can make a value: as long as Asciidoctor allows for
/// documents that aren't trusted. Without a limit, a few lines that each repeat the last one's
/// value would fill the memory
const MAX_FILLED_IN_VALUE: usize = 4096;

/// Cuts off a value that the values of other attributes made too long
fn limit_growth(mut value: String, written: usize, line: usize) -> String {
    let limit = MAX_FILLED_IN_VALUE.max(written);
    if value.len() > limit {
        warn!("Line {line}: Attribute value is too long; keeping its first {limit} bytes");
        let end = (0..=limit).rev().find(|at| value.is_char_boundary(*at));
        value.truncate(end.unwrap_or(0));
    }
    value
}

impl Parser {
    /// Sets a document attribute for the documents parsed from here on, or unsets it if `value`
    /// is `None`. It takes the place of any `:name:` entries in the document, unless `is_default`,
    /// in which case the document can change it. As in Asciidoctor, the name's case doesn't
    /// matter.
    ///
    /// ```
    /// use asciidocr::{parser::Parser, scanner::Scanner};
    ///
    /// let mut parser = Parser::default();
    /// parser.set_attribute("draft", Some(""), false);
    /// let graph = parser.parse(Scanner::new("ifdef::draft[Not finished yet.]\n"))?;
    /// assert_eq!(graph.blocks[0].block_text().trim(), "Not finished yet.");
    /// # Ok::<(), asciidocr::errors::ParserError>(())
    /// ```
    pub fn set_attribute(&mut self, name: &str, value: Option<&str>, is_default: bool) {
        let name = current_name(&name.to_lowercase()).to_string();
        self.preset_attributes.retain(|preset| preset.name != name);
        self.preset_attributes.push(PresetAttribute {
            name,
            value: value.map(str::to_string),
            is_default,
            is_from_backend: false,
        });
    }

    /// Sets the attributes that say which format the document is for (`backend`, `basebackend`,
    /// `backend-html5` and the like), which documents ask about in conditionals. Parsing comes
    /// before rendering, so without this they aren't set. The document can't change them, but
    /// [`set_attribute`](Self::set_attribute) can, after this. Calling it again forgets the last
    /// backend's attributes, apart from any that `set_attribute` has set since.
    ///
    /// ```
    /// use asciidocr::{backends::Backends, parser::Parser, scanner::Scanner};
    ///
    /// let mut parser = Parser::default();
    /// parser.set_backend(&Backends::Htmlbook);
    /// let graph = parser.parse(Scanner::new("ifdef::backend-html5[For the web.]\n"))?;
    /// assert_eq!(graph.blocks[0].block_text().trim(), "For the web.");
    /// # Ok::<(), asciidocr::errors::ParserError>(())
    /// ```
    pub fn set_backend(&mut self, backend: &Backends) {
        self.preset_attributes
            .retain(|preset| !preset.is_from_backend);
        for (name, value) in backend.attributes() {
            self.set_attribute(name, Some(value), false);
            if let Some(preset) = self.preset_attributes.last_mut() {
                preset.is_from_backend = true;
            }
        }
    }

    /// Starts a document with the attributes from [`set_attribute`](Self::set_attribute)
    pub(super) fn apply_preset_attributes(&mut self, asg: &mut Asg) {
        for preset in self.preset_attributes.clone() {
            self.enter_attribute(&preset.name, preset.value.as_deref(), asg);
        }
    }

    /// Whether the document can't change this attribute
    fn is_locked(&self, name: &str) -> bool {
        self.preset_attributes
            .iter()
            .any(|preset| !preset.is_default && preset.name.eq_ignore_ascii_case(name))
    }

    pub(super) fn parse_attribute(
        &mut self,
        token: Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let binding = token.text();
        // `:name: value`, where the value is everything after the name's closing colon
        let entry = binding.strip_prefix(':').unwrap_or(&binding);
        let (key, value) = entry.split_once(':').unwrap_or((entry, ""));
        if key.is_empty() {
            warn!("Empty attributes list at line: {}", token.line);
            return Ok(());
        }
        // (like Asciidoctor, whatever the case it is written in)
        let key = key.to_lowercase();
        // `:name!:` (or `:!name:`) unsets it
        let unset = unset_name(&key);
        let name = current_name(unset.unwrap_or(&key));
        if !self.is_locked(name) {
            // a value has the other attributes' values as they are now
            let value = joined_lines(value);
            let passthrough = Passthrough::of_value(&value);
            let written = passthrough.map_or(value.as_str(), |(_, text)| text);
            let filled_in = if passthrough.is_none_or(|(how, _)| how.has_attributes) {
                self.fill_in_attributes(written)
            } else {
                written.to_string()
            };
            let filled_in = limit_growth(filled_in, written.len(), token.line);
            self.enter_attribute(name, unset.is_none().then_some(&filled_in), asg);
            if let Some((how, _)) = passthrough
                && self.document_attributes.is_set(name)
            {
                self.document_attributes
                    .set_passthrough(name, &filled_in, how);
            }
        }
        Ok(())
    }

    /// Sets an attribute, or, with no value, unsets it
    fn enter_attribute(&mut self, name: &str, value: Option<&str>, asg: &mut Asg) {
        // as in Asciidoctor, only the header can say what kind of document this is, what language
        // it's in, and whether it has a table of contents
        if self.in_header(asg) {
            match name {
                "doctype" => asg.doctype = self.parse_doctype(value.unwrap_or_default()),
                "lang" => asg.language = value.map(str::to_string),
                _ => asg.toc.note(name, value),
            }
        }
        match (name, value) {
            ("leveloffset", value) => self.parse_level_offset(value.unwrap_or_default()),
            (_, Some(value)) => self.document_attributes.set(name, value),
            (_, None) => self.document_attributes.unset(name),
        }
    }

    /// Whether the document header is still being read: nothing but attribute entries and
    /// comments has come before, or the title has and its header hasn't ended
    fn in_header(&self, asg: &Asg) -> bool {
        self.document_header.is_some()
            || (asg.header.is_none()
                && asg.blocks.is_empty()
                && self.block_stack.is_empty()
                && self.inline_stack.is_empty()
                && self.lists.is_empty())
    }

    /// The kind of document a `:doctype:` entry asks for; an empty one is an article
    fn parse_doctype(&self, value: &str) -> Doctype {
        match value {
            "" | "article" => Doctype::Article,
            "book" => Doctype::Book,
            _ => {
                warn!(
                    "Line {}: The \"{value}\" document type isn't supported; treating the document as an article",
                    self.line
                );
                Doctype::Article
            }
        }
    }

    /// Sets the heading level offset: a signed value is relative to the current one, and, as in
    /// Asciidoctor, an empty one resets it. So does one that isn't a number, with a warning
    pub(super) fn parse_level_offset(&mut self, value: &str) {
        let offset = if value.is_empty() {
            0
        } else if let Ok(offset) = value.parse::<i32>() {
            if value.starts_with(['+', '-']) {
                self.level_offset.saturating_add(offset)
            } else {
                offset
            }
        } else {
            warn!(
                "Line {}: Invalid leveloffset \"{value}\"; using 0",
                self.line
            );
            0
        };
        self.level_offset = offset;
    }

    /// Handle document header
    pub(super) fn check_and_move_header(&mut self, asg: &mut Asg) -> Result<(), ParserError> {
        self.end_header_line()?;
        self.add_inlines_to_block_stack()?;
        let mut implied_attributes = vec![];
        let author_is_locked = self.is_locked("author");
        if let Some(header) = &mut self.document_header
            && !header.is_empty()
        {
            // without an author line, `:author:` (and `:email:`) entries name the author (one set
            // before the document was read does even if there is one)
            if (header.authors.is_none() || author_is_locked)
                && let Some(author) = self.document_attributes.get("author")
            {
                let line = match self.document_attributes.get("email") {
                    Some(email) => format!("{author} <{email}>"),
                    None => author.to_string(),
                };
                header.authors = Some(Author::from_line(&line));
            }
            // attributes (`:revnumber:`) win over what the revision line says
            let mut revision = header.revision.clone().unwrap_or_default();
            for (name, value) in [
                ("revnumber", &mut revision.number),
                ("revdate", &mut revision.date),
                ("revremark", &mut revision.remark),
            ] {
                if let Some(set) = self.document_attributes.get(name) {
                    *value = set.to_string();
                } else if self.document_attributes.is_unset(name) {
                    value.clear();
                }
            }
            header.revision = Some(revision).filter(|revision| *revision != Revision::default());
            header.consolidate();
            asg.add_header(header.clone(), &self.document_attributes);
            implied_attributes = header.implied_attributes();
        }
        // the attributes the author and revision lines imply (`author`, `revnumber`, ...) work in
        // references, but they aren't the document's own, so the graph doesn't list them (as the
        // AsciiDoc TCK expects)
        for (name, value) in implied_attributes {
            if !self.is_locked(&name) {
                self.document_attributes.set(&name, &value);
            }
        }

        self.document_header = None;
        Ok(())
    }

    /// Whether a token is a comment, or part of a comment block, which the header skips
    pub(super) fn is_comment(&self, token: &Token) -> bool {
        matches!(
            token.token_type(),
            TokenType::Comment | TokenType::CommentBlock
        ) || self.open_parse_after_as_text_type == Some(TokenType::CommentBlock)
    }

    /// The author line and the revision line under the document title are read as they are
    /// written (not as markup), up to the end of their line. Returns whether the token was one of
    /// theirs. Attribute entries extend the header too.
    pub(super) fn read_header_line(&mut self, token: &Token) -> bool {
        if self.is_comment(token) {
            return false;
        }
        let Some(header) = &mut self.document_header else {
            return false;
        };
        match token.token_type() {
            TokenType::NewLineChar | TokenType::Eof => false,
            // an attribute entry: no author or revision line can follow
            TokenType::Attribute => {
                header.location = Location::reconcile(header.location.clone(), token.locations());
                self.header_line = HeaderLine::Rest;
                false
            }
            _ if matches!(self.header_line, HeaderLine::Author | HeaderLine::Revision) => {
                header.location = Location::reconcile(header.location.clone(), token.locations());
                self.header_line_text.push_str(&token.lexeme);
                true
            }
            _ => false,
        }
    }

    /// At the end of a header line: the title is complete, or the author or revision line is
    /// read
    pub(super) fn end_header_line(&mut self) -> Result<(), ParserError> {
        match self.header_line {
            HeaderLine::Title => {
                // (the title's inlines go to the header)
                self.add_inlines_to_block_stack()?;
                self.header_line = HeaderLine::Author;
            }
            HeaderLine::Author | HeaderLine::Revision => {
                let text = std::mem::take(&mut self.header_line_text);
                if let Some(header) = &mut self.document_header
                    && !text.trim().is_empty()
                {
                    if self.header_line == HeaderLine::Author {
                        header.authors = Some(Author::from_line(&text));
                        self.header_line = HeaderLine::Revision;
                    } else {
                        header.revision = Some(Revision::from_line(&text));
                        self.header_line = HeaderLine::Rest;
                    }
                }
            }
            HeaderLine::Rest => {}
        }
        Ok(())
    }
}
