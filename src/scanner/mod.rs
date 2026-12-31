//! The Scanner scans the asciidoc string into Tokens, which is then consumed by the Parser.

pub(crate) mod conditionals;
mod escapes;
pub(crate) mod link_text;
mod tokens;

use core::str;
use log::debug;
use once_cell::sync::Lazy;
use regex::Regex;
use std::borrow::Cow;
pub use tokens::Token;
pub(crate) use tokens::{TokenKind, TokenType};

use conditionals::{Conditional, is_escaped_directive};
use escapes::Escape;
pub(crate) use escapes::is_escaped_line;

use crate::errors::ScannerError;
use crate::graph::passthrough::Passthrough;
use crate::graph::references::can_be_target;

/// Windows line endings are line endings: `\r\n` becomes `\n` (the text is only copied when it
/// has any)
fn normalize_line_endings(source: &str) -> Cow<'_, str> {
    if source.contains("\r\n") {
        Cow::Owned(source.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(source)
    }
}

#[derive(Debug)]
/// Scans an asciidoc `&str` into [`Token`]s to be consumed by the Parser.
pub struct Scanner<'a> {
    /// the text to scan, with Windows line endings (`\r\n`) made `\n`
    pub(crate) source: Cow<'a, str>,
    start: usize,
    startcol: usize,
    current: usize,
    line: usize,
    scanning: bool,          // flag to let us know when we're done with a file
    expecting_tag_end: bool, // flag to avoid returning `<--` in lines like `<--end:foo[]-->`
    file_stack: Vec<String>,
    /// a line that has had its description list marker, or can't have one
    line_without_markers: Option<usize>,
    /// how far the backticks of a line have been counted, and whether there was an odd one
    backticks: (usize, bool),
    /// where the next `]` and the end of the paragraph are, as last looked for
    next_bracket: usize,
    paragraph_end: usize,
    /// the code spans and macros on a line, by the line's number
    spans_on_line: (usize, Vec<std::ops::Range<usize>>),
    /// the length of the open table's delimiter (`|===`, or longer): between a table's
    /// delimiters, every `|` starts a cell
    table_delimiter: Option<usize>,
    /// the delimited verbatim or comment block being scanned, if any, and the length of its
    /// delimiter: its `|===` lines are only text. The length is 0 for a paragraph with a verbatim
    /// style, which a blank line ends
    verbatim: Option<(TokenType, usize)>,
    /// the kind of verbatim block that the style above the next block (`[source]`) makes it
    verbatim_style: Option<TokenType>,
    /// where the closing marks are of the curly quotes (``"`text`"`` and ``'`text`'``) that are open
    double_quote_end: Option<usize>,
    single_quote_end: Option<usize>,
    /// where the marks are that would close the markup that a backslash made text, and how long they
    /// are
    escaped_marks: Vec<(usize, usize)>,
    /// whether conditional directives are only text
    ignores_conditionals: bool,
    /// What was last found out about callouts: from where to where a line was looked at, and
    /// whether the callouts there are callouts (see `starts_code_callout`)
    callout_run: Option<(usize, usize, bool)>,
}

impl Iterator for Scanner<'_> {
    type Item = Result<Token, ScannerError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.skip_blank_line();
        if !self.is_at_end() {
            self.start = self.current;
            let is_indented = self.starts_indented_text();
            let token = self.scan_token();
            return Some(token.map(|token| Token {
                is_indented,
                ..token
            }));
        }
        if self.scanning {
            self.scanning = false;
            return Some(Ok(Token::final_token(self.line, self.file_stack.clone())));
        }
        None
    }
}

/// The length of the email address that this starts with, if it does
pub(crate) fn email_address_length(text: &str) -> Option<usize> {
    // (a `_` after it may close formatting)
    static DOMAIN: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"^[\p{Alphabetic}\d][\w.\-]*\.[a-zA-Z]{2,5}(?:\b|_)").unwrap());
    if !text.starts_with(char::is_alphanumeric) {
        return None;
    }
    let name =
        text.find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | '%' | '+')))?;
    let after = text[name..].strip_prefix('@')?;
    let domain = DOMAIN.find(after)?.as_str().trim_end_matches('_');
    let in_word = after[domain.len()..]
        .trim_start_matches('_')
        .starts_with(char::is_alphanumeric);
    (!in_word).then_some(name + 1 + domain.len())
}

/// The length of what could be an email address with attributes' values in it (`{name}@example.com`),
/// if this starts with one. Only the parser knows what is in the attributes
fn address_with_attributes_length(text: &str) -> Option<usize> {
    // the length of this part of an address, and whether it has a reference in it
    let part = |text: &str, others: &[char]| {
        let mut length = 0;
        let mut has_reference = false;
        while let Some(c) = text[length..].chars().next() {
            if c.is_alphanumeric() || (length > 0 && others.contains(&c)) {
                length += c.len_utf8();
            } else if let Some(reference) = attribute_reference_length(&text[length..]) {
                length += reference;
                has_reference = true;
            } else {
                break;
            }
        }
        (length, has_reference)
    };
    let (name, in_name) = part(text, &['_', '.', '-', '%', '+']);
    let after = text[name..].strip_prefix('@').filter(|_| name > 0)?;
    let (domain, in_domain) = part(after, &['_', '.', '-']);
    let domain = after[..domain].trim_end_matches(['_', '.', '-']);
    ((in_name || in_domain) && !domain.is_empty()).then_some(name + 1 + domain.len())
}

/// The length of the attribute reference (`{name}`) that this starts with, if it does
fn attribute_reference_length(text: &str) -> Option<usize> {
    let inside = text
        .strip_prefix('{')
        .filter(|rest| rest.starts_with(is_in_word))?;
    let name = inside.find(|c| !(is_in_word(c) || c == '-'))?;
    inside[name..].starts_with('}').then_some(name + 2)
}

/// Code spans, and the brackets of macros, which a `::` inside of doesn't end a term
static RE_SPAN_OR_MACRO: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"``.+?``|`[^`\s'\x22](?:[^`]*[^`\s])?`|[^\s\[\]]\[(?:\\.|[^\[\]])*\]").unwrap()
});
/// How a line starts whose colons and semicolons are never a description list's marker: a heading,
/// list item, block title or admonition
static RE_NOT_A_TERM: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"^(=+[ \t]|\.[^ \t.]|(NOTE|TIP|IMPORTANT|CAUTION|WARNING):[ \t]|[ \t]*(\*+|-|\.+|\d+\.|[a-zA-Z]\.|[ivxIVX]+\)|<(\d+|\.)>)[ \t])",
    )
    .unwrap()
});
/// A table cell specifier and the `|` after it: a span or repeat (`2+`, `.3+`, `2*`),
/// alignment (`^`, `.>`) and a style (`h`, `a`, ...), at least one of them
static RE_CELL_SPECIFIER: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"^(?:(?:\d+(?:\.\d+)?|\.\d+)[+*](?:[<^>])?(?:\.[<^>])?[adehlms]?|[<^>](?:\.[<^>])?[adehlms]?|\.[<^>][adehlms]?|[adehlms])\|",
    )
    .unwrap()
});

/// How many columns the text takes up: they count characters, not bytes
pub(crate) fn width(text: &str) -> usize {
    text.chars().count()
}

/// Whether a character is part of a word: a letter (or an accent that combines with one), a digit
/// or `_`
fn is_in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || matches!(c, '\u{300}'..='\u{36f}')
}

/// The kind of verbatim block that a style makes a paragraph or an open block (as its delimiter,
/// if it had one of its own)
fn verbatim_style(style: &str) -> Option<TokenType> {
    match style {
        "source" | "listing" => Some(TokenType::SourceBlock),
        "literal" => Some(TokenType::LiteralBlock),
        "pass" => Some(TokenType::PassthroughBlock),
        _ => None,
    }
}

/// Whether this is an include directive for an AsciiDoc file, which is parsed: its text isn't a
/// listing's, say, whatever the style above the directive
pub(crate) fn includes_asciidoc(line: &str) -> bool {
    line.strip_prefix("include::")
        .and_then(|rest| rest.split('[').next())
        .is_some_and(is_asciidoc_file)
}

/// Whether an included file with this name is parsed as AsciiDoc (as `.txt` files are, too)
pub(crate) fn is_asciidoc_file(name: &str) -> bool {
    matches!(name.rsplit('.').next(), Some("adoc" | "asciidoc" | "txt"))
}

/// What can come between a block's marker (`*`, `==`, `NOTE:`) and its text
const GAP: [char; 2] = [' ', '\t'];

/// Whether this line is a heading (`== Title`)
fn is_heading_line(line: &str) -> bool {
    let title = line.trim_start_matches('=');
    title.len() < line.len() && title.starts_with(GAP)
}

/// Whether this line is a block's delimiter: four or more of one character, or a table's
fn is_delimiter_line(line: &str) -> bool {
    let Some(mark) = line
        .chars()
        .next()
        .filter(|mark| "+*-_/=.|".contains(*mark))
    else {
        return false;
    };
    if mark == '|' {
        return line.len() >= 4 && line[1..].chars().all(|c| c == '=');
    }
    line.len() >= 4 && line.chars().all(|c| c == mark)
}

impl<'a> Scanner<'a> {
    /// A scanner over a document's source. Pass it to
    /// [`Parser::parse`](crate::parser::Parser::parse)
    pub fn new(source: &'a str) -> Self {
        Scanner {
            source: normalize_line_endings(source),
            start: 0,    // beginning of the current lexeme being scanned
            startcol: 1, // because asciidoc spec wants start/end locations
            current: 0,  // the character we're looking at *now*
            line: 1,
            scanning: true,
            expecting_tag_end: false,
            table_delimiter: None,
            verbatim: None,
            verbatim_style: None,
            double_quote_end: None,
            single_quote_end: None,
            escaped_marks: vec![],
            ignores_conditionals: false,
            callout_run: None,
            file_stack: vec![],
            line_without_markers: None,
            backticks: (0, false),
            next_bracket: 0,
            paragraph_end: 0,
            spans_on_line: (0, Vec::new()),
        }
    }

    pub(crate) fn new_with_stack(source: &'a str, file_stack: Vec<String>) -> Self {
        Scanner {
            source: normalize_line_endings(source),
            start: 0,    // beginning of the current lexeme being scanned
            startcol: 1, // because asciidoc spec wants start/end locations
            current: 0,  // the character we're looking at *now*
            line: 1,
            scanning: true,
            expecting_tag_end: false,
            table_delimiter: None,
            verbatim: None,
            verbatim_style: None,
            double_quote_end: None,
            single_quote_end: None,
            escaped_marks: vec![],
            ignores_conditionals: false,
            callout_run: None,
            file_stack,
            line_without_markers: None,
            backticks: (0, false),
            next_bracket: 0,
            paragraph_end: 0,
            spans_on_line: (0, Vec::new()),
        }
    }

    /// A scanner over text from inside a line (a table cell's, say)
    pub(crate) fn new_fragment(source: &'a str) -> Self {
        let mut scanner = Self::new(source);
        scanner.ignore_conditionals();
        scanner
    }

    /// Takes conditional directives for text
    pub(crate) fn ignore_conditionals(&mut self) {
        self.ignores_conditionals = true;
    }

    /// Numbers the lines from this one, for text from further down a file
    pub(crate) fn start_at_line(&mut self, line: usize) {
        self.line = line;
    }

    /// Starts scanning as inside a verbatim block with this kind of delimiter, of this length
    pub(crate) fn set_verbatim(&mut self, delimiter: Option<(TokenType, usize)>) {
        self.verbatim = delimiter;
    }

    /// Starts scanning as inside a table with a delimiter of this length, or outside one (an
    /// included file's lines may be a table's rows)
    pub(crate) fn set_table_delimiter(&mut self, length: Option<usize>) {
        self.table_delimiter = length;
    }

    fn in_table(&self) -> bool {
        self.table_delimiter.is_some()
    }

    fn track_verbatim_block(&mut self, delimiter: TokenType, length: usize) {
        // in a table, delimiters are text
        if self.in_table() {
            return;
        }
        let has_verbatim_style = self.verbatim.is_none() && self.verbatim_style.take().is_some();
        if self.verbatim == Some((delimiter, length)) {
            self.verbatim = None;
        } else if delimiter == TokenType::OpenBlock {
            if has_verbatim_style {
                self.verbatim = Some((delimiter, length));
            }
        } else if self.verbatim.is_none()
            && matches!(
                delimiter,
                TokenType::SourceBlock
                    | TokenType::LiteralBlock
                    | TokenType::PassthroughBlock
                    | TokenType::CommentBlock
            )
        {
            self.verbatim = Some((delimiter, length));
        }
    }

    /// Whether an indented line of text starts here: not a list item, nor a description list's term
    fn starts_indented_text(&self) -> bool {
        static TERM: Lazy<Regex> = Lazy::new(|| Regex::new(r"\S[ \t]*(:{2,4}|;;)(\s|$)").unwrap());
        self.starts_new_line()
            && matches!(self.source.as_bytes()[self.start], b' ' | b'\t')
            && self.verbatim.is_none()
            && !self.in_table()
            && !self.ignores_conditionals
            && self.list_item_marker_at_line_start().is_none()
            && !TERM.is_match(self.peek_line_from(self.start))
    }

    /// Skips what is on a line of nothing but spaces and tabs, which is as good as empty (except in
    /// a verbatim block, or in text from inside a line)
    fn skip_blank_line(&mut self) {
        let at_line_start = self.current == 0 || self.source.as_bytes()[self.current - 1] == b'\n';
        let in_verbatim_block = self.verbatim.is_some_and(|(_, length)| length > 0);
        if !at_line_start || in_verbatim_block || self.ignores_conditionals {
            return;
        }
        let line = self.peek_line_from(self.current);
        if line.bytes().all(|b| matches!(b, b' ' | b'\t')) {
            let width = line.len();
            self.current += width;
            self.startcol += width;
        }
    }

    /// At the start of a line, sees whether a paragraph with a verbatim style starts or ends there.
    /// As in Asciidoctor, only a blank line or a `+` ends one: its delimiters are text
    fn track_verbatim_paragraph(&mut self) {
        if !self.starts_new_line() || self.in_table() {
            return;
        }
        if let Some((_, 0)) = self.verbatim {
            let line = self.peek_line_from(self.start);
            if line.trim().is_empty() || line.trim_end() == "+" {
                self.verbatim = None;
            }
        } else if self.verbatim.is_none()
            && let Some(style) = self.verbatim_style
        {
            let line = self.peek_line_from(self.start).trim_end();
            // what can come between a block and its style
            let is_above_block = line.is_empty()
                || line.starts_with('[') && line.ends_with(']')
                || line.starts_with("//") && !line.starts_with("///")
                || line.starts_with(':')
                || line.starts_with('.')
                    && !line.starts_with("..")
                    && !line.starts_with(". ")
                    && !line.starts_with(".\t");
            // (see `track_verbatim_block` for what the style does to these)
            let is_delimiter = line == "--" || is_delimiter_line(line);
            if is_above_block || is_delimiter {
                return;
            }
            let is_text = line != "+" && !is_heading_line(line) && !includes_asciidoc(line);
            self.verbatim_style = None;
            if is_text {
                self.verbatim = Some((style, 0));
            }
        }
    }

    /// The rest of the line from here, without its newline
    fn peek_line_from(&self, from: usize) -> &str {
        self.source[from..].split('\n').next().unwrap_or_default()
    }

    /// The length of the cell specifier here, with its `|` (`2+|`, `^|`, `h|`: a span, alignment or
    /// a style), in a table
    fn cell_specifier_length(&self, at: usize) -> Option<usize> {
        let after_space = at > 0 && matches!(self.source.as_bytes()[at - 1], b' ' | b'\t' | b'\n');
        if !self.in_table() || self.verbatim.is_some() || !after_space {
            return None;
        }
        RE_CELL_SPECIFIER
            .find(&self.source[at..])
            .map(|specifier| specifier.len())
    }

    /// A conditional directive, with the lines it holds, or an escaped one, which is text. (In a
    /// comment block, neither is anything.)
    fn conditional(&mut self) -> Option<Result<Token, ScannerError>> {
        if self.ignores_conditionals
            || !self.starts_new_line()
            || !matches!(self.source.as_bytes()[self.start], b'i' | b'e' | b'\\')
            || matches!(self.verbatim, Some((TokenType::CommentBlock, _)))
        {
            return None;
        }
        let rest = &self.source[self.start..];
        if let Some(conditional) = Conditional::at_start(rest) {
            let length = conditional.length;
            let newlines = rest[..length].matches('\n').count();
            self.current += length;
            return Some(self.add_token(TokenType::Conditional, false, newlines));
        }
        let line = rest.split('\n').next()?;
        if !is_escaped_directive(line) {
            return None;
        }
        let length = line.len();
        // without the backslash
        self.start += 1;
        self.startcol += 1;
        self.current += length;
        let token = self.add_token(TokenType::Text, true, 0);
        if !self.in_table() {
            return Some(token);
        }
        // (a table's cell can be scanned again, from its lexemes, and then the backslash counts)
        Some(token.map(|mut token| {
            token.lexeme.insert(0, '\\');
            token
        }))
    }

    fn scan_token(&mut self) -> Result<Token, ScannerError> {
        if let Some(conditional) = self.conditional() {
            return conditional;
        }
        self.track_verbatim_paragraph();
        if let Some(length) = self.cell_specifier_length(self.start) {
            // (the token starts with the specifier)
            self.current += length;
            return self.add_table_cell();
        }
        let c = self.source.as_bytes()[self.current] as char;
        self.current += 1; // this instead of the "advance" function in "Crafting Interpreters"

        // list item markers come first: at the start of a line, `.. ` is a list item and not an
        // ellipsis, and `** ` is a list item and not a strong span
        if matches!(c, ' ' | '\t' | '*' | '-' | '.' | '0'..='9' | 'a'..='z' | 'A'..='Z')
            && let Some((token_type, marker_len)) = self.list_item_marker_at_line_start()
        {
            return self.add_list_item(token_type, marker_len);
        }

        if let Some(mark) = self.add_escaped_mark() {
            return mark;
        }
        if let Some(length) = self.email_length(self.start) {
            self.current = self.start + length;
            return self.add_token(TokenType::Email, true, 0);
        }
        if let Some(length) = self.xref_macro_length(self.start) {
            self.current = self.start + length;
            return self.add_token_over_lines(TokenType::CrossReference);
        }

        match c {
            '\n' => self.add_token(TokenType::NewLineChar, false, 1),
            '\'' => {
                if self.starts_end_tag_line() {
                    self.add_tag()
                } else if self.starts_repeated_char_line(c, 3) {
                    self.current += 2;
                    self.add_token(TokenType::ThematicBreak, false, 0)
                } else if let Some(end) = self.curly_quote_end(c, self.single_quote_end) {
                    self.single_quote_end = Some(end);
                    self.current += 1;
                    self.add_token(TokenType::OpenSingleQuote, true, 0)
                } else if ["s ", "s\n"].contains(&self.peeks_ahead(2))
                // edge at end case
                    || (self.peeks_ahead(2) == "\0" && self.peek() == 's')
                    // like Asciidoctor, an apostrophe between a letter (or digit) and a letter
                    // (`don't`, `rock'n'roll`)
                    || (self.peek_back().is_alphanumeric() && self.peek().is_alphabetic())
                {
                    self.add_token(TokenType::CharRef, false, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            '<' => {
                if self.starts_end_tag_line() {
                    self.add_tag()
                } else if self.starts_repeated_char_line(c, 3) {
                    self.current += 2;
                    self.add_token(TokenType::PageBreak, false, 0)
                } else if self.peek() == '-'
                    || (self.peek() == '=' && !self.starts_right_arrow(self.current))
                {
                    self.current += 1;
                    self.add_token(TokenType::CharRef, false, 0)
                } else if self.peek() == '<' {
                    self.add_cross_reference()
                } else if let Some(length) = self.bracketed_url_length() {
                    self.current = self.start + length;
                    // (the parser takes the brackets off, if it isn't in verbatim text)
                    self.add_token(TokenType::Hyperlink, true, 0)
                } else if self.starts_code_callout() {
                    self.add_token(TokenType::CodeCallout, true, 0)
                } else if self.starts_new_line() && self.starts_code_callout_list_item() {
                    self.current += 1; // consume the space char
                    self.add_token(TokenType::CodeCalloutListItem, true, 0)
                // else if ...
                } else {
                    self.add_text_until_next_markup()
                }
            }
            // potential block delimiter chars get treated similarly
            '+' | '*' | '-' | '_' | '/' | '=' | '.' => {
                if self.starts_end_tag_line() {
                    self.add_tag()
                } else if let Some(length) = self.block_delimiter_length(c) {
                    self.current += length - 1; // the remaining repeated chars
                    let delimiter = TokenType::block_from_char(c)?;
                    self.track_verbatim_block(delimiter, length);
                    self.add_delimiter(delimiter)
                } else {
                    match c {
                        '=' => {
                            if self.peek() == '>' {
                                self.current += 1;
                                self.add_token(TokenType::CharRef, false, 0)
                            }
                            // possible heading
                            else if self.starts_new_line() {
                                self.add_heading()
                            } else {
                                self.add_text_until_next_markup()
                            }
                        }
                        '-' => {
                            if self.peek() == '>' {
                                // is it a '->'?
                                self.current += 1;
                                self.add_token(TokenType::CharRef, false, 0)
                            } else if self.starts_open_block_line() {
                                self.current += 1;
                                self.track_verbatim_block(TokenType::OpenBlock, 2);
                                // since we consume the newline as a part of the block, add a line
                                self.add_delimiter(TokenType::OpenBlock)
                            } else if self.starts_text_symbol_replace_emdash() {
                                self.current += 1;
                                self.add_token(TokenType::CharRef, false, 0)
                            } else {
                                self.add_text_until_next_markup()
                            }
                        }
                        '*' => self.handle_inline_formatting(
                            c,
                            TokenType::Strong,
                            TokenType::UnconstrainedStrong,
                        ),
                        '/' => {
                            if self.starts_end_tag_line() {
                                self.add_tag()
                            } else if self.starts_new_line() && self.peek() == '/' {
                                if ["/ tag::", "/ end::"].contains(&self.peeks_ahead(7)) {
                                    self.current += 2;
                                    self.add_token(TokenType::Comment, true, 0)
                                } else {
                                    while self.peek() != '\n' && !self.is_at_end() {
                                        self.current += 1;
                                    }
                                    self.add_token(TokenType::Comment, true, 0)
                                }
                            } else {
                                self.add_text_until_next_markup()
                            }
                        }
                        '+' => {
                            let ends_line = self.peek() == '\n' || self.is_at_end();
                            if self.starts_new_line() && ends_line {
                                self.add_token(TokenType::BlockContinuation, false, 0)
                            } else if self.peek_back() == ' ' && ends_line {
                                self.add_token(TokenType::LineContinuation, false, 0)
                            } else if let Some(length) = self
                                .inline_passthrough_length()
                                .or_else(|| self.plain_text_length())
                            {
                                self.current = self.start + length;
                                self.add_token_over_lines(TokenType::InlinePassthrough)
                            } else {
                                self.add_text_until_next_markup()
                            }
                        }
                        '_' => self.handle_inline_formatting(
                            c,
                            TokenType::Emphasis,
                            TokenType::UnconstrainedEmphasis,
                        ),
                        // ellipsis or block title (ordered list items are found above)
                        '.' => {
                            if self.peeks_ahead(2) == ".." {
                                self.current += 2;
                                self.add_token(TokenType::CharRef, false, 0)
                            } else if self.starts_new_line() {
                                self.add_token(TokenType::BlockLabel, false, 0)
                            } else {
                                self.add_text_until_next_markup()
                            }
                        }

                        _ => self.add_text_until_next_markup(),
                    }
                }
            }

            '[' => {
                // block anchor, role, quote, verse, source, etc. TK add for generic options
                if self.starts_new_line() && self.peek() == '[' {
                    self.add_block_anchor()
                } else if let Some(length) = self.inline_anchor_length(self.start) {
                    self.add_inline_anchor(length)
                } else if self.starts_attribution_line() {
                    let line = &self.source[self.start + 1..self.current];
                    let label = line.split([']', ',', '#', '.', '%']).next();
                    let token_type = match label.unwrap_or_default().trim() {
                        "NOTE" => TokenType::NotePara,
                        "TIP" => TokenType::TipPara,
                        "IMPORTANT" => TokenType::ImportantPara,
                        "CAUTION" => TokenType::CautionPara,
                        "WARNING" => TokenType::WarningPara,
                        _ => TokenType::ElementAttributes,
                    };
                    let style = label.unwrap_or_default().trim().to_string();
                    if self.verbatim.is_none() && !style.is_empty() {
                        self.verbatim_style = verbatim_style(&style);
                    }
                    self.add_token(token_type, true, 0)
                } else if self.starts_inline_style() {
                    self.add_inline_style()
                } else {
                    self.add_text_until_next_markup()
                }
            }

            '`' => {
                if self.single_quote_end == Some(self.start) {
                    self.current += 1;
                    self.add_token(TokenType::CloseSingleQuote, true, 0)
                } else if self.double_quote_end == Some(self.start) {
                    self.current += 1;
                    self.add_token(TokenType::CloseDoubleQuote, true, 0)
                } else if [self.double_quote_end, self.single_quote_end]
                    .contains(&Some(self.start + 1))
                {
                    // the next backtick is the quote's, so this one isn't half of a pair
                    self.add_token(TokenType::Monospace, false, 0)
                } else if self.starts_lone_apostrophe() {
                    self.current += 1;
                    let mut token = self.add_token(TokenType::CharRef, true, 0)?;
                    token.literal = Some("&#8217;".to_string());
                    Ok(token)
                } else {
                    self.handle_inline_formatting(
                        c,
                        TokenType::Monospace,
                        TokenType::UnconstrainedMonospace,
                    )
                }
            }
            '^' => self.add_token(TokenType::Superscript, false, 0),
            '~' => self.add_token(TokenType::Subscript, false, 0),
            '#' => {
                if self.starts_end_tag_line() {
                    self.add_tag()
                } else {
                    self.handle_inline_formatting(c, TokenType::Mark, TokenType::UnconstrainedMark)
                }
            }
            ':' => {
                if self.starts_new_line() && self.starts_attr() {
                    self.add_attribute_entry()
                } else if let Some(token) = self.description_list_marker(b':', 4) {
                    token
                } else {
                    self.add_text_until_next_markup()
                }
            }
            ';' => {
                if let Some(token) = self.description_list_marker(b';', 2) {
                    token
                } else {
                    self.add_text_until_next_markup()
                }
            }
            '(' => {
                if self.starts_text_symbol_replace_parens() {
                    self.handle_text_symbol_replacement_parens()
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'f' => {
                // guard against indexing out of range
                // (one that never closes is text)
                if self.peeks_ahead(9) == "ootnote:[" && self.bracket_closes() {
                    self.current += 9;
                    self.add_token(TokenType::FootnoteMacro, false, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'p' => {
                // (with or without substitutions named, it needs its `]`)
                if !(self.peeks_ahead(4) == "ass:" && self.bracket_closes()) {
                    self.add_text_until_next_markup()
                } else if self.peeks_ahead(5) == "ass:[" {
                    self.current += 5;
                    self.add_token(TokenType::PassthroughInlineMacro, false, 0)
                } else if let Some(length) = self.pass_macro_length() {
                    self.current = self.start + length;
                    self.add_token_over_lines(TokenType::InlinePassthrough)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'a' if self.inline_anchor_length(self.start).is_some() => {
                let length = self.inline_anchor_length(self.start).unwrap_or_default();
                self.add_inline_anchor(length)
            }
            'l' | 'm' if self.starts_link_macro(self.start) => {
                // `link:` (or `mailto:`) and the target, through the `[`
                self.current = self.source[self.current..]
                    .find('[')
                    .map_or(self.source.len(), |idx| self.current + idx + 1);
                self.add_link_macro()
            }
            'h' => {
                if self.peeks_ahead(3) == "ttp" {
                    self.add_link()
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'i' => {
                if self.starts_new_line() && self.peeks_ahead(8) == "nclude::" {
                    self.add_include()
                } else if self.starts_new_line() && self.peeks_ahead(6) == "mage::" {
                    self.add_block_image()
                // double colons after just parse as regular text per asciidoctor implementation
                } else if self.peeks_ahead(5) == "mage:"
                    && self.peeks_ahead(6) != "mage::"
                    && self.peeks_ahead(6) != "mage: "
                {
                    self.add_inline_image()
                } else {
                    self.add_text_until_next_markup()
                }
            }
            't' => {
                if self.starts_new_line() && self.peeks_ahead(5) == "oc::[" {
                    self.add_toc()
                } else if self.peeks_ahead(4) == "ag::" {
                    self.add_tag()
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'e' => {
                if self.peeks_ahead(4) == "nd::" {
                    self.add_tag()
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'N' => {
                if self.starts_new_line() && self.starts_label("OTE:") {
                    self.current += 5;
                    self.add_token(TokenType::NotePara, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'T' => {
                if self.starts_new_line() && self.starts_label("IP:") {
                    self.current += 4;
                    self.add_token(TokenType::TipPara, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'I' => {
                if self.starts_new_line() && self.starts_label("MPORTANT:") {
                    self.current += 10;
                    self.add_token(TokenType::ImportantPara, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'C' => {
                if self.starts_new_line() && self.starts_label("AUTION:") {
                    self.current += 8;
                    self.add_token(TokenType::CautionPara, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            'W' => {
                if self.starts_new_line() && self.starts_label("ARNING:") {
                    self.current += 8;
                    self.add_token(TokenType::WarningPara, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            // an escaped bracket, which doesn't close a macro; its backslash goes if it's in one
            '\\' if self.inline_anchor_length(self.current).is_some() => {
                // an escaped anchor is text, without the backslash (which code keeps)
                let length = self.inline_anchor_length(self.current).unwrap_or_default();
                self.current += length;
                let mut token = self.add_token(TokenType::Text, true, 0)?;
                if self.verbatim.is_none() {
                    token.literal = Some(token.lexeme[1..].to_string());
                }
                Ok(token)
            }
            '\\' if self.starts_escaped_reference(self.start) => {
                // so is an escaped attribute reference
                self.current += 1;
                let mut token = self.add_token(TokenType::Text, true, 0)?;
                if self.verbatim.is_none() {
                    token.literal = Some("{".to_string());
                }
                Ok(token)
            }
            '\\' => {
                if let Some(escape) = self.escape_at(self.start) {
                    self.add_escaped_text(escape)
                } else if self.peek() == ']' {
                    self.current += 1;
                    self.add_token(TokenType::Text, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            // Assume that these are macro closes; the parser can always reject it
            ']' => self.add_token(TokenType::InlineMacroClose, true, 0),
            // & chars followed by some number of characters ending with ";" should be considered
            // CharRef tokens... why we need to collect these I'm not entirely sure, but it's in
            // the spec
            '&' => {
                if self.starts_charref() {
                    while self.peek().is_alphanumeric() && !self.is_at_end() {
                        self.current += 1
                    }
                    self.current += 1; // add the ";" at the end
                    self.add_token(TokenType::CharRef, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            '{' => {
                if self.starts_attribute_reference() {
                    while (is_in_word(self.peek()) || self.peek() == '-') && !self.is_at_end() {
                        self.current += 1
                    }
                    self.current += 1; // add the "}" at the end
                    if let Some(length) = self.attribute_link_length() {
                        self.current += length;
                        return self.add_token_over_lines(TokenType::AttributeLink);
                    }
                    self.add_token(TokenType::AttributeReference, false, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            '|' => {
                if self.starts_new_line() && self.peeks_ahead(3) == "===" {
                    self.current += 3; // don't consume the newline
                    // like Asciidoctor, the delimiter may be longer
                    while self.peek() == '=' {
                        self.current += 1;
                    }
                    // check to make sure nothing else is on the line
                    if !self.is_blank_to_line_end(self.current) {
                        self.current = self.start + 1;
                        return self.add_table_cell_or_text();
                    }
                    let length = self.current - self.start;
                    // a delimiter of another length than the open table's is a cell
                    if self.table_delimiter.is_some_and(|open| open != length) {
                        self.add_token(TokenType::TableCell, true, 0)
                    } else {
                        if self.verbatim.is_none() {
                            self.table_delimiter = match self.table_delimiter {
                                Some(_) => None,
                                None => Some(length),
                            };
                        }
                        self.add_delimiter(TokenType::Table)
                    }
                } else {
                    self.add_table_cell_or_text()
                }
            }
            '\"' => {
                if let Some(end) = self.curly_quote_end(c, self.double_quote_end) {
                    self.double_quote_end = Some(end);
                    self.current += 1;
                    self.add_token(TokenType::OpenDoubleQuote, true, 0)
                } else {
                    self.add_text_until_next_markup()
                }
            }
            ' ' | '%' => {
                if self.starts_end_tag_line() {
                    self.add_tag()
                } else {
                    self.add_text_until_next_markup()
                }
            }
            _ => self.add_text_until_next_markup(),
        }
    }

    fn add_token(
        &mut self,
        token_type: TokenType,
        include_literal: bool,
        advance_line_after: usize,
    ) -> Result<Token, ScannerError> {
        let text = &self.source[self.start..self.current];
        let mut literal = None;
        if include_literal {
            literal = Some(text.to_string())
        }
        let token_start = self.startcol;
        let text_width = width(text);
        let mut token: Token;

        // save an allocation for the line bumping
        if advance_line_after != 0 {
            let token_line = self.line;
            self.line += advance_line_after;
            self.startcol = 1;
            token = Token {
                token_type,
                lexeme: text.to_string(),
                literal,
                line: token_line,
                startcol: token_start,
                endcol: token_start + text_width - 1, // to account for the start char
                file_stack: self.file_stack.clone(),
                can_close: true,
                close_only: false,
                is_indented: false,
            }
        } else {
            self.startcol = token_start + text_width;
            token = Token {
                token_type,
                lexeme: text.to_string(),
                literal,
                line: self.line,
                startcol: token_start,
                endcol: token_start + text_width - 1, // to account for the start char
                file_stack: self.file_stack.clone(),
                can_close: true,
                close_only: false,
                is_indented: false,
            }
        }
        token.validate();
        debug!("Token {:?} from {}..{}", token, self.start, self.current);
        Ok(token)
    }

    /// Whether an admonition's label (without its first letter, which was read) is next, and a
    /// space or a tab after it
    fn starts_label(&self, rest: &str) -> bool {
        self.source[self.current..]
            .strip_prefix(rest)
            .is_some_and(|text| text.starts_with(GAP))
    }

    fn add_heading(&mut self) -> Result<Token, ScannerError> {
        while self.peek() == '=' {
            self.current += 1
        }
        // a heading's equals signs are followed by a space or a tab; anything else is text
        if !GAP.contains(&self.peek()) {
            self.current = self.start + 1;
            return self.add_text_until_next_markup();
        }
        self.current += 1; // add the space to the lexeme, but remove from count
        match self.source.as_bytes()[self.start..self.current - 1].len() {
            1 => self.add_token(TokenType::Heading1, false, 0),
            2 => self.add_token(TokenType::Heading2, false, 0),
            3 => self.add_token(TokenType::Heading3, false, 0),
            4 => self.add_token(TokenType::Heading4, false, 0),
            5 => self.add_token(TokenType::Heading5, false, 0),
            6 => self.add_token(TokenType::Heading6, false, 0),
            // a longer run is text
            _ => {
                self.current = self.start + 1;
                self.add_text_until_next_markup()
            }
        }
    }

    /// Adds the list item token, whose lexeme is the marker with any indentation before it and
    /// the space after it (the parser trims these), and an unordered item's checkbox (`[x] `), if
    /// it has one
    fn add_list_item(
        &mut self,
        list_item_token: TokenType,
        marker_len: usize,
    ) -> Result<Token, ScannerError> {
        self.current = self.start + marker_len;
        if list_item_token == TokenType::UnorderedListItem {
            self.current += self.checkbox_length();
        }
        self.add_token(list_item_token, false, 0)
    }

    /// The length of the checkbox here, after a list marker, with the spaces around it. As in
    /// Asciidoctor, it's `[x]`, `[*]` or `[ ]`, then a space and the item's text
    fn checkbox_length(&self) -> usize {
        let rest = &self.source[self.current..];
        let line = rest.split('\n').next().unwrap_or_default();
        let checkbox = line.trim_start_matches([' ', '\t']);
        let is_checkbox = ["[x] ", "[*] ", "[ ] "].iter().any(|start| {
            checkbox
                .strip_prefix(start)
                .is_some_and(|text| !text.trim().is_empty())
        });
        if is_checkbox {
            line.len() - checkbox.len() + "[x] ".len()
        } else {
            0
        }
    }

    /// Checks for a list item marker at the start of a line: one to five `*`, a `-`, one to five
    /// `.`, or a number followed by a `.`, then a space or a tab. The marker may be indented. Returns the
    /// token type and the length of the marker, including the indentation and the space.
    fn list_item_marker_at_line_start(&self) -> Option<(TokenType, usize)> {
        if !self.starts_new_line() {
            return None;
        }
        let line = &self.source.as_bytes()[self.start..];
        let indent = line
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
        let rest = &line[indent..];
        let first = *rest.first()?;
        let (token_type, marker_len) = match first {
            b'*' | b'.' => {
                let repeated = rest.iter().take_while(|b| **b == first).count();
                if repeated > 5 {
                    return None;
                }
                let token_type = if first == b'*' {
                    TokenType::UnorderedListItem
                } else {
                    TokenType::OrderedListItem
                };
                (token_type, repeated)
            }
            b'-' => (TokenType::UnorderedListItem, 1),
            b'0'..=b'9' => {
                let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
                if rest.get(digits) != Some(&b'.') {
                    return None;
                }
                (TokenType::OrderedListItem, digits + 1)
            }
            // like Asciidoctor: one letter and a dot (`a.`, `B.`), or a roman numeral and a
            // parenthesis (`iv)`, `IX)`)
            b'a'..=b'z' | b'A'..=b'Z' => {
                if rest.get(1) == Some(&b'.') {
                    (TokenType::OrderedListItem, 2)
                } else {
                    let numeral = rest
                        .iter()
                        .take_while(|b| matches!(b, b'i' | b'v' | b'x' | b'I' | b'V' | b'X'))
                        .count();
                    if numeral == 0 || rest.get(numeral) != Some(&b')') {
                        return None;
                    }
                    (TokenType::OrderedListItem, numeral + 1)
                }
            }
            _ => return None,
        };
        if !matches!(rest.get(marker_len), Some(b' ' | b'\t')) {
            return None;
        }
        // like Asciidoctor (which strips trailing whitespace first), a marker with no text after
        // it on the line is not a list item
        let has_text = rest[marker_len..]
            .iter()
            .take_while(|b| **b != b'\n')
            .any(|b| !b.is_ascii_whitespace());
        has_text.then_some((token_type, indent + marker_len + 1))
    }

    /// Adds the block image, consuming the target as well as any attributes
    fn add_block_image(&mut self) -> Result<Token, ScannerError> {
        // a macro whose brackets don't close on its line is just text
        if !self.closes_on_this_line("]") {
            return self.add_text_until_next_markup();
        }
        while self.peek() != ']' {
            self.current += 1
        }
        self.current += 1; // consume the ']' char
        self.add_token(TokenType::BlockImageMacro, true, 0)
    }

    /// Adds a table of contents macro, which has its line to itself (trailing spaces aside)
    fn add_toc(&mut self) -> Result<Token, ScannerError> {
        let line = self.source[self.current..]
            .split('\n')
            .next()
            .unwrap_or_default();
        if !line.trim_end().ends_with(']') {
            return self.add_text_until_next_markup();
        }
        self.current += line.len();
        self.add_token(TokenType::TocMacro, true, 0)
    }

    /// Adds the block image, consuming the target as well as any attributes
    fn add_inline_image(&mut self) -> Result<Token, ScannerError> {
        // a macro whose brackets don't close on its line is just text
        let rest = self.source.as_bytes()[self.current..].iter();
        let closing = rest
            .take_while(|b| **b != b'\n')
            .zip(&self.source.as_bytes()[self.current - 1..])
            .position(|(b, before)| *b == b']' && *before != b'\\');
        let Some(closing) = closing else {
            return self.add_text_until_next_markup();
        };
        self.current += closing + 1; // through the ']' char
        self.add_token(TokenType::InlineImageMacro, true, 0)
    }

    /// Adds the include image, consuming the target as well as any attributes
    fn add_include(&mut self) -> Result<Token, ScannerError> {
        // a directive without its brackets (on its line) is just text
        if !self.closes_on_this_line("[") || !self.closes_on_this_line("]") {
            return self.add_text_until_next_markup();
        }
        while self.peek() != ']' {
            self.current += 1
        }
        self.current += 1; // consume the ']' char
        self.add_token(TokenType::Include, true, 0)
    }

    /// A `|` that isn't a table delimiter starts a cell, or is text
    fn add_table_cell_or_text(&mut self) -> Result<Token, ScannerError> {
        // outside a table, it's either a new line, or if on the same line, must have a space
        // before it
        if self.starts_new_line()
            || self.peek_back() == ' '
            || (self.in_table() && self.peek_back() != '\\')
        {
            self.add_table_cell()
        } else {
            self.add_text_until_next_markup()
        }
    }

    /// Whether the next character is a `|` that isn't escaped
    fn at_cell_separator(&self) -> bool {
        self.peek() == '|' && self.source.as_bytes()[self.current - 1] != b'\\'
    }

    /// Adds contents into a TableCell token, regardless of other formatting (simpler to re-scan
    /// later). The cell runs to the end of the line, or to the next `|` that isn't escaped
    fn add_table_cell(&mut self) -> Result<Token, ScannerError> {
        // (bytes, since `peek` can't see inside a character that takes several)
        while !self.is_at_end()
            && self.source.as_bytes()[self.current] != b'\n'
            && !self.at_cell_separator()
        {
            self.current += 1
        }
        // the next cell's specifier isn't part of this one
        if self.in_table()
            && self.at_cell_separator()
            && let Some(space) = self.source[self.start..self.current].rfind([' ', '\t'])
        {
            let word = self.start + space + 1;
            if word < self.current && RE_CELL_SPECIFIER.is_match(&self.source[word..=self.current])
            {
                self.current = word;
            }
        }
        self.add_token(TokenType::TableCell, true, 0)
    }

    /// Adds the link, consuming the target but not any attributes. Like Asciidoctor, a bare URL
    /// runs to whitespace, a square bracket or a `<`, less the punctuation at its end that
    /// belongs to the sentence (see `url_trailing_length`).
    fn add_link(&mut self) -> Result<Token, ScannerError> {
        let rest = &self.source[self.current..];
        let mut url_length = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '<'))
            .unwrap_or(rest.len());
        // in quotation marks, as in an HTML tag, it ends where they close before a `>`
        if let Some(quote @ ('"' | '\'')) = self.source[..self.start].chars().next_back()
            && let Some(end) = rest[..url_length].find(&format!("{quote}>"))
        {
            url_length = end;
        }
        self.current += url_length;
        // it's an attribute-styled link
        if self.peek() == '[' {
            self.current += 1; // consume the '[' char
            return self.add_link_macro();
        }
        self.current -= self.url_trailing_length();
        self.add_token(TokenType::Hyperlink, true, 0)
    }

    /// How much of the end of a bare URL belongs to the sentence (`,`, `.`, `?`, `!`, `)`, `>`,
    /// and here `:` and `;` too) or closes formatting around it (`*`, `_`, `` ` ``, `#`). A
    /// quotation mark there is the URL's if it pairs with one inside it (`?q="a"`)
    fn url_trailing_length(&self) -> usize {
        let url = &self.source[self.start..self.current];
        let before = &self.source[..self.start];
        // (`'`` opens a curly quote)
        let quoted = before.ends_with('\'') || before.ends_with("'`");
        let mut double_quotes = url.matches('"').count();
        let trailing = url
            .chars()
            .rev()
            .take_while(|c| match c {
                '"' => {
                    let unpaired = double_quotes % 2 == 1;
                    double_quotes -= 1;
                    unpaired
                }
                '\'' => quoted,
                _ => matches!(
                    c,
                    ',' | '.' | '?' | '!' | ')' | '>' | ':' | ';' | '*' | '_' | '`' | '#'
                ),
            })
            .count();
        // (they are ASCII, so their count is their length in bytes)
        trailing.min(url.len() - 1)
    }

    /// The length of the URL in angle brackets (`<https://example.com>`) that starts here, if one
    /// does. The brackets aren't part of the text
    fn bracketed_url_length(&self) -> Option<usize> {
        let inside = self.source[self.start..].strip_prefix('<')?;
        let is_url = inside.starts_with("https://") || inside.starts_with("http://");
        if self.verbatim.is_some() || !is_url || self.source[..self.start].ends_with('\\') {
            return None;
        }
        let end = inside.find(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '<' | '>'))?;
        let has_address = !inside[..end].ends_with("://");
        (inside[end..].starts_with('>') && has_address).then_some(end + 2)
    }

    /// Adds an attribute entry, with the lines its value goes on to after a ` \\`
    fn add_attribute_entry(&mut self) -> Result<Token, ScannerError> {
        loop {
            let rest = &self.source[self.current..];
            let line = rest.split('\n').next().unwrap_or_default();
            self.current += line.len();
            let next = rest[line.len()..].strip_prefix('\n');
            let next = next.and_then(|next| next.split('\n').next());
            // (in a listing it is text, whose lines are their own)
            if self.verbatim.is_some()
                || !line.ends_with(" \\")
                || next.is_none_or(|next| next.trim().is_empty())
            {
                break;
            }
            self.current += 1;
        }
        let mut token = self.add_token_over_lines(TokenType::Attribute)?;
        token.literal = None;
        Ok(token)
    }

    /// Adds a link with brackets, up to and including the `[`: its text and the `]` are the tokens
    /// that follow. One that has attributes as well is a single token, to its `]`
    fn add_link_macro(&mut self) -> Result<Token, ScannerError> {
        let Some(length) = self.link_attributes_length() else {
            return self.add_token(TokenType::LinkMacro, true, 0);
        };
        self.current += length + 1;
        self.add_token_over_lines(TokenType::LinkMacroWithAttributes)
    }

    /// Adds a token for a whole macro, which may run over more than one line
    fn add_token_over_lines(&mut self, token_type: TokenType) -> Result<Token, ScannerError> {
        let lexeme = &self.source[self.start..self.current];
        let newlines = lexeme.matches('\n').count();
        let last_line = lexeme.rsplit('\n').next().map_or(0, width);
        let token = self.add_token(token_type, true, newlines)?;
        if newlines > 0 {
            self.startcol = last_line + 1;
        }
        Ok(token)
    }

    /// The length of the inline passthrough (`+++<b>text</b>+++`) that starts at this token, if
    /// one does. It can run over lines, but not past the end of the paragraph
    fn inline_passthrough_length(&self) -> Option<usize> {
        let text = self.source[self.start..].strip_prefix("+++")?;
        if self.verbatim.is_some() || self.peek_back() == '\\' {
            return None;
        }
        let length = text.find("+++")?;
        self.fits_in_paragraph(&text[..length])
            .then_some(length + 6)
    }

    /// The length of the passthrough with substitutions (`pass:q[*text*]`) that starts at this
    /// token, if one does
    fn pass_macro_length(&self) -> Option<usize> {
        let rest = self.source[self.start..].strip_prefix("pass:")?;
        let names = &rest[..rest.find('[')?];
        if self.verbatim.is_some() || Passthrough::from_names(names).is_none() {
            return None;
        }
        let inside = &rest[names.len() + 1..];
        let paragraph = inside.split("\n\n").next().unwrap_or_default();
        let length = link_text::closing_bracket(paragraph)?;
        self.fits_in_paragraph(&inside[..length])
            .then_some("pass:[]".len() + names.len() + length)
    }

    /// The length of the text between plus signs (`+*text*+`, or `++*text*++`, which can be inside
    /// a word) that starts at this token, if there is any. It is output without formatting
    fn plain_text_length(&self) -> Option<usize> {
        let before = self.source[..self.start].chars().next_back();
        if self.verbatim.is_some() || before == Some('\\') {
            return None;
        }
        let rest = &self.source[self.start..];
        let paragraph = rest.split("\n\n").next().unwrap_or_default();
        if let Some(text) = paragraph.strip_prefix("++")
            && let Some(length) = text.find("++").filter(|length| *length > 0)
        {
            return self
                .fits_in_paragraph(&text[..length])
                .then_some(length + 4);
        }
        // like other marks, single ones aren't inside words, or beside spaces
        if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '+' | ';' | ':')) {
            return None;
        }
        let text = paragraph.strip_prefix('+')?;
        if text.starts_with(|c: char| c.is_whitespace() || c == '+') {
            return None;
        }
        // (in code, the marks are just inside the code's own)
        let in_code = before == Some('`');
        let (length, _) = text.match_indices('+').find(|(at, _)| {
            let after = text[at + 1..].chars().next();
            !text[..*at].ends_with(char::is_whitespace)
                && !after.is_some_and(char::is_alphanumeric)
                && (!in_code || after == Some('`'))
        })?;
        if in_code && text[..length].contains('`') {
            return None;
        }
        self.fits_in_paragraph(&text[..length])
            .then_some(length + 2)
    }

    /// Whether the text between two marks doesn't have the end of the paragraph (or the cell) in it
    fn fits_in_paragraph(&self, inside: &str) -> bool {
        let ends_paragraph = |line: &str| {
            let line = line.trim_end();
            let first = line.chars().next();
            line.is_empty()
                || line == "--"
                || line.starts_with("|===")
                || line.starts_with("include::")
                || (line.len() >= 4
                    && first.is_some_and(|c| "-=.*_+/".contains(c) && line.chars().all(|d| d == c)))
        };
        let mut lines = inside.split('\n').skip(1).peekable();
        while let Some(line) = lines.next() {
            // (the last piece isn't a whole line: the closing mark follows it)
            if lines.peek().is_some() && ends_paragraph(line) {
                return false;
            }
        }
        // (a cell ends at its separator, whatever is around it)
        !self.in_table() || !inside.contains('|')
    }

    /// The length of what is between a macro's brackets, whose `[` is just before `at`, if it can be
    /// the macro's text. It can run over lines, but not past the end of the paragraph or the cell
    fn bracketed_length(&self, at: usize) -> Option<usize> {
        if self.verbatim.is_some() {
            return None;
        }
        let rest = &self.source[at..];
        let paragraph = rest.split("\n\n").next().unwrap_or_default();
        let length = link_text::closing_bracket(paragraph)?;
        let inside = &paragraph[..length];
        self.is_text_of_macro(inside).then_some(length)
    }

    /// Whether this can be the text of a macro, given the lines and the cell it is in
    fn is_text_of_macro(&self, inside: &str) -> bool {
        // a line that could be markup for a block, or an include, isn't the macro's
        let is_text = |line: &str| {
            line.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '"' | '\'' | '('))
                && !line.contains("::")
        };
        // (a heading or a block's title is only one line)
        let line = self.source[..self.start].rsplit('\n').next();
        let line = line.unwrap_or_default();
        let is_one_line = is_heading_line(line)
            || line.starts_with('.')
                && !line.starts_with("..")
                && !line.starts_with(". ")
                && !line.starts_with(".\t");
        let mut lines = inside.split('\n').skip(1).peekable();
        !(is_one_line && lines.peek().is_some())
            && lines.all(is_text)
            // (a cell ends at its separator, whatever is around it)
            && (!self.in_table() || !inside.contains('|'))
    }

    /// The length of the cross reference macro (`xref:id[text]`) that starts here, if one does
    fn xref_macro_length(&self, at: usize) -> Option<usize> {
        let target = self.source.get(at..)?.strip_prefix("xref:")?;
        if self.source[..at].ends_with('\\')
            || !target.starts_with(|c| is_in_word(c) || "#/.:{".contains(c))
        {
            return None;
        }
        let bracket = target
            .find(['[', '\n'])
            .filter(|end| target[*end..].starts_with('['))?;
        if self.in_table() && target[..bracket].contains('|') {
            return None;
        }
        let inside = "xref:".len() + bracket + 1;
        Some(inside + self.bracketed_length(at + inside)? + 1)
    }

    /// The length of what is between a link's brackets, given that its `[` was just read, if there
    /// are attributes in it
    fn link_attributes_length(&self) -> Option<usize> {
        let length = self.bracketed_length(self.current)?;
        let inside = &self.source[self.current..self.current + length];
        let has_attributes = if self.source[self.start..].starts_with("mailto:") {
            link_text::has_mail_attributes(inside)
        } else {
            link_text::has_attributes(inside)
        };
        has_attributes.then_some(length)
    }

    /// Whether a style starts at the token's `[`, with marked text after it (`[.role]*text*`)
    fn starts_inline_style(&self) -> bool {
        let rest = &self.source[self.start..];
        // (checked first, as finding the paragraph's end at every `[` takes long)
        if !rest.starts_with("[.") && !rest.starts_with("[#") {
            return false;
        }
        let paragraph = rest.split("\n\n").next();
        self.verbatim.is_none()
            && paragraph.is_some_and(|text| escapes::style_length(text).is_some())
    }

    fn add_inline_style(&mut self) -> Result<Token, ScannerError> {
        // a style whose brackets don't close on its line is just text
        if !self.closes_on_this_line("]") {
            return self.add_text_until_next_markup();
        }
        while self.peek() != ']' {
            self.current += 1
        }
        self.current += 1; // consume the ']' char
        self.add_token(TokenType::InlineStyle, true, 0)
    }

    /// Whether the given closing markup shows up before the end of the current line
    fn closes_on_this_line(&self, closing: &str) -> bool {
        self.source[self.current..]
            .split('\n')
            .next()
            .is_some_and(|rest_of_line| rest_of_line.contains(closing))
    }

    // adds cross references, e.g., "<<some_id>>"
    fn add_cross_reference(&mut self) -> Result<Token, ScannerError> {
        // one that never closes is just text
        let Some(length) = self.cross_reference_length() else {
            return self.add_text_until_next_markup();
        };
        self.current = self.start + length;
        self.add_token_over_lines(TokenType::CrossReference)
    }

    /// The length of the cross reference (`<<id>>` or `<<id,text>>`) that starts here, if it
    /// closes. It can run over lines, but not past the end of the paragraph
    fn cross_reference_length(&self) -> Option<usize> {
        let inside = self.source[self.start..].strip_prefix("<<")?;
        let paragraph = inside.split("\n\n").next().unwrap_or_default();
        let inside = &paragraph[..paragraph.find(">>")?];
        let over_lines = inside.contains('\n');
        let target = inside.split(',').next().unwrap_or_default();
        let is_reference = !over_lines
            || (self.verbatim.is_none() && can_be_target(target) && self.is_text_of_macro(inside));
        is_reference.then_some(inside.len() + 4)
    }

    /// The length of the inline anchor that starts here, if one does: `[[id]]` or
    /// `[[id,reference text]]`, or the same as a macro, `anchor:id[reference text]`
    fn inline_anchor_length(&self, at: usize) -> Option<usize> {
        static ANCHOR: Lazy<Regex> = Lazy::new(|| {
            Regex::new(
                r"^(?:\[\[(?:[\p{Alphabetic}_:]|\{\w[\w\-]*\})(?:[\w\-:.]|\{\w[\w\-]*\})*(?:, *.+?)?\]\]|anchor:(?:[\p{Alphabetic}_:]|\{\w[\w\-]*\})(?:[\w\-:.]|\{\w[\w\-]*\})*\[(?:\]|.*?[^\\]\]))",
            )
            .unwrap()
        });
        let rest = self.source.get(at..)?;
        if !rest.starts_with("[[") && !rest.starts_with("anchor:") {
            return None;
        }
        let anchor = ANCHOR.find(rest)?.as_str();
        // (a cell ends at its separator, whatever is around it)
        (!self.in_table() || !anchor.contains('|')).then_some(anchor.len())
    }

    fn add_inline_anchor(&mut self, length: usize) -> Result<Token, ScannerError> {
        self.current = self.start + length;
        self.add_token(TokenType::InlineAnchor, true, 0)
    }

    /// Adds the anchor of the next block (`[[id]]` on a line of its own), or an inline one at the
    /// start of a line's text
    fn add_block_anchor(&mut self) -> Result<Token, ScannerError> {
        let line = self.source[self.start..]
            .split('\n')
            .next()
            .unwrap_or_default()
            .trim_end();
        let has_line_to_itself = line
            .strip_prefix("[[")
            .and_then(|rest| rest.strip_suffix("]]"))
            .is_some_and(|inside| !inside.contains("]]"));
        if has_line_to_itself && !self.in_table() {
            self.current = self.start + line.len();
            self.add_token(TokenType::BlockAnchor, true, 0)
        } else if let Some(length) = self.inline_anchor_length(self.start) {
            self.add_inline_anchor(length)
        } else {
            self.add_text_until_next_markup()
        }
    }

    /// A description list marker at the start of the token: a run of two to four colons, or of
    /// two semicolons, followed by a space, a newline or the end of the file. Like Asciidoctor, a
    /// longer run ends with the marker, and the colons (or semicolons) before it are the end of
    /// the term, so they are text.
    fn description_list_marker(
        &mut self,
        mark: u8,
        max_len: usize,
    ) -> Option<Result<Token, ScannerError>> {
        let bytes = self.source.as_bytes();
        let run = bytes[self.start..]
            .iter()
            .take_while(|b| **b == mark)
            .count();
        let after = bytes.get(self.start + run).copied();
        if run < 2 || !matches!(after, None | Some(b' ' | b'\t' | b'\n')) {
            return None;
        }
        if run > max_len {
            self.current = self.start + run - max_len;
            return Some(self.add_token(TokenType::Text, true, 0));
        }
        // only the first marker on a line is one, and some lines have none: a heading, say. (This
        // is noted, as looking again for every `::` of a long line takes long)
        if self.line_without_markers == Some(self.line) {
            return None;
        }
        // a marker needs a term before it on its line
        let before = &self.source[..self.start];
        let term = &before[before.rfind('\n').map_or(0, |newline| newline + 1)..];
        if term.trim().is_empty() {
            return None;
        }
        if RE_NOT_A_TERM.is_match(term) {
            self.line_without_markers = Some(self.line);
            return None;
        }
        // (a later marker on the line may be outside them)
        if self.is_in_span_or_macro(self.start) {
            return None;
        }
        self.line_without_markers = Some(self.line);
        // the space after the marker is part of it, but a newline is its own token, so that the
        // line is counted
        self.current = self.start + run + usize::from(matches!(after, Some(b' ' | b'\t')));
        Some(self.add_token(TokenType::DescriptionListMarker, false, 0))
    }

    /// Whether this is inside a code span or a macro's brackets on its line
    fn is_in_span_or_macro(&mut self, at: usize) -> bool {
        // (found once a line, as looking again for every `::` of a long one takes long)
        if self.spans_on_line.0 != self.line {
            let start = self.source[..at]
                .rfind('\n')
                .map_or(0, |newline| newline + 1);
            let line = self.source[start..].split('\n').next().unwrap_or_default();
            let spans = RE_SPAN_OR_MACRO
                .find_iter(line)
                .map(|span| start + span.start()..start + span.end())
                .collect();
            self.spans_on_line = (self.line, spans);
        }
        let spans = &self.spans_on_line.1;
        let before = spans.partition_point(|span| span.end <= at);
        spans.get(before).is_some_and(|span| span.contains(&at))
    }

    fn add_text_until_next_markup(&mut self) -> Result<Token, ScannerError> {
        // "inline" chars that could be markup; the newline condition prevents
        // capturing significant block markup chars
        // Chars: newline, bold, italic, code, super, subscript, footnote, pass, link, end inline macro, definition list marker, highlighted, inline admonition initial chars, inline images
        while ![
            '\n', '*', '_', '`', '^', '~', 'f', 'p', 'h', ']', '[', ':', '#', 'N', 'T', 'I', 'C',
            'W', '&', '{', '+', 'i', '<', '\'', '\"', '-', 't', 'e', ';',
        ]
        .contains(&self.peek())
            && !self.is_at_end()
            && !self.starts_link_macro(self.current)
            && !self.starts_ellipsis(self.current)
            && !self.starts_parens_symbol(self.current)
            && !self.starts_right_arrow(self.current)
            && self.email_length(self.current).is_none()
            && self.xref_macro_length(self.current).is_none()
            && !self.source.as_bytes()[self.current..].starts_with(b"\\]")
            && !self.starts_anchor_or_escape(self.current)
            && (!self.in_table() || !self.at_cell_separator())
            && self.cell_specifier_length(self.current).is_none()
        {
            self.current += 1;
        }
        self.add_token(TokenType::Text, true, 0)
    }

    /// Whether an anchor macro (`anchor:id[]`), or an escaped anchor or attribute reference, starts here
    /// (the brackets of `[[id]]` are seen to with the others)
    fn starts_anchor_or_escape(&self, at: usize) -> bool {
        match self.source.as_bytes()[at] {
            b'a' => self.inline_anchor_length(at).is_some(),
            b'\\' => {
                self.inline_anchor_length(at + 1).is_some()
                    || self.starts_escaped_reference(at)
                    || self.escape_at(at).is_some()
            }
            _ => false,
        }
    }

    /// The markup that the backslash here makes text, if it does (see [`escapes`])
    fn escape_at(&self, at: usize) -> Option<Escape> {
        let (before, rest) = self.source.split_at(at);
        if self.verbatim.is_some() {
            // the only escape in a listing, since includes work there
            return rest
                .strip_prefix('\\')
                .filter(|line| escapes::is_include(before, line))
                .and_then(|_| escapes::escape(before, rest));
        }
        let paragraph = rest.split("\n\n").next().unwrap_or_default();
        // (a cell ends at its separator, whatever is around it)
        let end = paragraph.find('|').filter(|_| self.in_table());
        escapes::escape(before, &paragraph[..end.unwrap_or(paragraph.len())])
    }

    /// Adds what a backslash makes text, without the backslash
    fn add_escaped_text(&mut self, escape: Escape) -> Result<Token, ScannerError> {
        let text = self.start + escape.backslashes;
        self.current = text + escape.length;
        if let Some((close, length)) = escape.close {
            self.escaped_marks.push((text + close, length));
        }
        let mut token = self.add_token(TokenType::Text, true, 0)?;
        let literal = &token.lexeme[escape.backslashes..];
        // (in text, `&copy;` would still be the character)
        token.literal = Some(match literal.strip_prefix('&') {
            Some(name) => format!("&amp;{name}"),
            None => literal.to_string(),
        });
        if self.verbatim.is_some() {
            // (which is output as it was scanned)
            token.lexeme = token.text();
        }
        Ok(token)
    }

    /// Adds the mark here as text, if a backslash made its opening mark text
    fn add_escaped_mark(&mut self) -> Option<Result<Token, ScannerError>> {
        self.escaped_marks.retain(|(at, _)| *at >= self.start);
        let (_, length) = *self
            .escaped_marks
            .iter()
            .find(|(at, _)| *at == self.start)?;
        self.current = self.start + length;
        Some(self.add_token(TokenType::Text, true, 0))
    }

    /// Whether an ellipsis starts here: three dots with no backslash before them
    fn starts_ellipsis(&self, at: usize) -> bool {
        let bytes = self.source.as_bytes();
        bytes.get(at..at + 3) == Some(b"...") && (at == 0 || bytes[at - 1] != b'\\')
    }

    /// Whether `=>` starts here, with no backslash before it. (The other arrows' first characters
    /// always end a run of text; `=` is too common for that.)
    fn starts_right_arrow(&self, at: usize) -> bool {
        let bytes = self.source.as_bytes();
        bytes[at..].starts_with(b"=>") && (at == 0 || bytes[at - 1] != b'\\')
    }

    /// Whether `(C)`, `(R)` or `(TM)` starts here, with no backslash before it
    fn starts_parens_symbol(&self, at: usize) -> bool {
        let bytes = self.source.as_bytes();
        ["(C)", "(R)", "(TM)"]
            .iter()
            .any(|symbol| bytes[at..].starts_with(symbol.as_bytes()))
            && (at == 0 || bytes[at - 1] != b'\\')
    }

    /// Whether a `link:` or `mailto:` macro starts here: its name, a target with no whitespace
    /// (which doesn't start with a colon), then `[`
    fn starts_link_macro(&self, at: usize) -> bool {
        let Some(rest) = self.source.get(at..) else {
            return false;
        };
        let (rest, needs_target) = match rest.strip_prefix("link:") {
            Some(rest) => (rest, false),
            None => match rest.strip_prefix("mailto:") {
                Some(rest) => (rest, true),
                None => return false,
            },
        };
        !rest.starts_with(':')
            && rest
                .find(|c: char| c.is_whitespace() || c == '[')
                .is_some_and(|idx| rest[idx..].starts_with('[') && !(needs_target && idx == 0))
    }

    /// The length of the email address that starts here, if one does. Like Asciidoctor's, it
    /// starts a word, isn't part of a URL or a path, and isn't right after a formatting mark
    fn email_length(&self, at: usize) -> Option<usize> {
        let text = self.source.get(at..)?;
        let before = self.source[..at].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || "\\:/*_`#^~+".contains(c)) {
            return None;
        }
        email_address_length(text).or_else(|| {
            let length = address_with_attributes_length(text)?;
            self.verbatim.is_none().then_some(length)
        })
    }

    fn add_tag(&mut self) -> Result<Token, ScannerError> {
        let tag_type: TokenType;
        if self.expecting_tag_end {
            while self.peek() != 'e' && !self.is_at_end() {
                self.current += 1;
            }
            self.start = self.current;
            self.startcol = self.start;
        }
        while ![']'].contains(&self.peek()) && !self.is_at_end() {
            self.current += 1;
        }
        self.current += 1; // consume the ']' char

        if (self.source[self.start..self.current]).contains("tag") {
            tag_type = TokenType::StartTag;
            self.expecting_tag_end = true;
        } else if (self.source[self.start..self.current]).contains("end") {
            tag_type = TokenType::EndTag;
            self.expecting_tag_end = false;
        } else {
            return Err(ScannerError::TagError(
                self.line,
                self.source[self.start..self.current].to_string(),
            ));
        }
        let result = self.add_token(tag_type, true, 1);
        // move to the end of the line
        while self.peek() != '\n' && !self.is_at_end() {
            self.current += 1
        }
        if self.peek() == '\n' {
            self.current += 1
        }
        result
    }

    fn starts_new_line(&self) -> bool {
        self.start == 0 || self.source.as_bytes()[self.start - 1] == b'\n'
    }

    /// Whether the line is `delimiter_len` of `c` and nothing else (the line may be the last one,
    /// with no newline after it)
    fn starts_repeated_char_line(&self, c: char, delimiter_len: usize) -> bool {
        let rest = String::from(c).repeat(delimiter_len - 1);
        let end = self.current + delimiter_len - 1;
        end <= self.source.len()
            && self.source.get(self.current..end) == Some(rest.as_str())
            && matches!(self.source.as_bytes().get(end), None | Some(b'\n'))
    }

    /// Whether only spaces and tabs are left on the line from here
    fn is_blank_to_line_end(&self, from: usize) -> bool {
        self.source.as_bytes()[from..]
            .iter()
            .take_while(|b| **b != b'\n')
            .all(|b| matches!(b, b' ' | b'\t'))
    }

    /// Like [`starts_repeated_char_line`](Self::starts_repeated_char_line), but for a block's
    /// delimiter, which (as in Asciidoctor) may have whitespace after it
    fn starts_delimiter_line(&self, c: char, delimiter_len: usize) -> bool {
        let rest = String::from(c).repeat(delimiter_len - 1);
        let end = self.current + delimiter_len - 1;
        self.source.get(self.current..end) == Some(rest.as_str()) && self.is_blank_to_line_end(end)
    }

    /// The length of the block delimiter that this line is, if it is one: four or more of `c`. A
    /// block closes at a delimiter as long as the one that opened it
    fn block_delimiter_length(&self, c: char) -> Option<usize> {
        if !self.starts_new_line() {
            return None;
        }
        let line = self.source[self.start..].split('\n').next()?;
        let length = line.len() - line.trim_start_matches(c).len();
        (length >= 4 && self.is_blank_to_line_end(self.start + length)).then_some(length)
    }

    /// Whether this line is an open block's delimiter: `--` and a newline, perhaps with
    /// whitespace between. (A `--` that ends the file is an em dash.)
    fn starts_open_block_line(&self) -> bool {
        self.starts_new_line()
            && self.starts_delimiter_line('-', 2)
            && self.source[self.start..].contains('\n')
    }

    /// Adds a block delimiter, passing over any whitespace after it
    fn add_delimiter(&mut self, delimiter: TokenType) -> Result<Token, ScannerError> {
        let token = self.add_token(delimiter, false, 0);
        while matches!(self.peek(), ' ' | '\t') {
            self.current += 1;
            self.startcol += 1;
        }
        token
    }

    /// Checks for document attribute lines, e.g., ":foo: bar" or ":foo:"
    fn starts_attr(&mut self) -> bool {
        // an attribute has a name: `::` isn't one
        if self.peek() == ':' {
            return false;
        }
        let current_placeholder = self.current;
        while ![' ', '\n', ':'].contains(&self.peek()) && !self.is_at_end() {
            self.current += 1
        }
        let check = self.source.as_bytes().get(self.current) == Some(&b':');
        self.current = current_placeholder;
        check
    }

    fn starts_end_tag_line(&mut self) -> bool {
        self.expecting_tag_end && self.peek_line().contains("end::")
    }

    /// Checks for document attribute references, e.g., {my-thing}
    /// According to the asciidoctor docs, they must be:
    /// * be at least one character long,
    /// * begin with a word character (A-Z, a-z, 0-9, or _), and
    /// * only contain word characters and hyphens.
    fn starts_attribute_reference(&mut self) -> bool {
        // (`{}`, say, in code)
        if !is_in_word(self.peek()) {
            return false;
        }
        let current_placeholder = self.current;
        while (is_in_word(self.peek()) || self.peek() == '-') && !self.is_at_end() {
            self.current += 1
        }
        let check = self.source.as_bytes().get(self.current) == Some(&b'}');
        self.current = current_placeholder;
        check
    }

    /// Whether an escaped attribute reference (`\{name}`) starts here
    fn starts_escaped_reference(&self, at: usize) -> bool {
        self.source[at..].strip_prefix("\\{").is_some_and(|rest| {
            let name = rest.trim_start_matches(|c| is_in_word(c) || c == '-');
            name.len() < rest.len() && name.starts_with('}')
        })
    }

    /// The length of what makes an attribute reference that was just read a link, if the
    /// attribute has a URL in it: the rest of the URL, and the text in brackets (`{url}/a[text]`).
    /// Only the parser knows what is in the attribute
    fn attribute_link_length(&self) -> Option<usize> {
        static REST: Lazy<Regex> = Lazy::new(|| {
            Regex::new(r"^(?:(?:[/?#{]|://)[\p{Alphabetic}\d/?#{}:.,;!%&=@~$_\-]*)?").unwrap()
        });
        if self.verbatim.is_some() {
            return None;
        }
        let rest = &self.source[self.current..];
        let path = REST.find(rest)?.as_str();
        if rest[path.len()..].starts_with('[')
            && let Some(length) = self.bracketed_length(self.current + path.len() + 1)
        {
            return Some(path.len() + length + 2);
        }
        // punctuation at the end isn't part of a URL (and could be a description list's `::`)
        let path = path.trim_end_matches([':', '.', ',', ';', '!', '?', '_']);
        // (attributes one after the other are only a link if a URL goes on after them)
        (path.contains('/')).then_some(path.len())
    }

    /// Checks for CharRefs, i.e., &plus; type things
    fn starts_charref(&mut self) -> bool {
        let current_placeholder = self.current;
        while self.peek().is_alphanumeric() && !self.is_at_end() {
            self.current += 1
        }
        let check = self.source.as_bytes().get(self.current) == Some(&b';');
        self.current = current_placeholder;
        check
    }

    /// Where the closing marks are of the curly quote that starts here, if one does. Like
    /// Asciidoctor, it isn't inside a word, there are no spaces just inside its marks, and it
    /// closes in the same paragraph. `open_until` is where a quote of the same kind closes, if
    /// there has been one
    fn curly_quote_end(&self, quote: char, open_until: Option<usize>) -> Option<usize> {
        let before = self.peek_back();
        if self.peek() != '`'
            || open_until.is_some_and(|end| end >= self.start)
            || is_in_word(before)
            || matches!(before, ';' | ':' | '}')
            || (quote == '\'' && before == '`')
        {
            return None;
        }
        let start = self.current + 1;
        let mut paragraph_end = start;
        for line in self.source[start..].split_inclusive('\n') {
            if line.trim().is_empty() {
                break;
            }
            paragraph_end += line.len();
        }
        let text = &self.source[start..paragraph_end];
        if text.starts_with(char::is_whitespace) {
            return None;
        }
        text.match_indices(&format!("`{quote}"))
            .find(|(at, marks)| {
                let last = text[..*at].chars().next_back();
                let after = text[at + marks.len()..].chars().next();
                last.is_some_and(|c| !c.is_whitespace()) && !after.is_some_and(is_in_word)
            })
            .map(|(at, _)| start + at)
    }

    /// Whether `` `' `` here is an apostrophe (`the dogs`'`): it isn't the end of code, as far as
    /// the backticks before it on the line tell
    fn starts_lone_apostrophe(&mut self) -> bool {
        if self.peek() != '\'' || self.peek_back() == '`' || self.verbatim.is_some() {
            return false;
        }
        // (they are counted from where the last count stopped, or a long line takes long)
        let (mut from, mut open) = self.backticks;
        if from > self.start || self.source[from..self.start].contains('\n') {
            from = self.source[..self.start]
                .rfind('\n')
                .map_or(0, |newline| newline + 1);
            open = false;
        }
        let bytes = self.source.as_bytes();
        for at in from..self.start {
            // (one beside a quotation mark is half of a curly quote)
            if bytes[at] == b'`'
                && !matches!(bytes.get(at + 1), Some(b'\'' | b'"'))
                && !matches!(at.checked_sub(1).map(|i| bytes[i]), Some(b'\'' | b'"'))
            {
                open = !open;
            }
        }
        self.backticks = (self.start, open);
        !open
    }

    /// Whether there is a `]` further on in the paragraph, as a macro that opens here needs
    fn bracket_closes(&mut self) -> bool {
        // (both are remembered, or a long paragraph of openings takes long)
        let rest = &self.source[self.start..];
        let next = |found: Option<usize>| found.map_or(self.source.len(), |at| self.start + at);
        if self.next_bracket <= self.start {
            let unescaped = rest
                .match_indices(']')
                .map(|(at, _)| at)
                .find(|at| !rest[..*at].ends_with('\\'));
            self.next_bracket = next(unescaped);
        }
        if self.paragraph_end <= self.start {
            self.paragraph_end = next(rest.find("\n\n"));
        }
        self.next_bracket < self.paragraph_end
    }

    /// Handles inline formatting, constrained or not
    fn handle_inline_formatting(
        &mut self,
        c: char,
        constrained: TokenType,
        unconstrained: TokenType,
    ) -> Result<Token, ScannerError> {
        let inline_markup_chars = ['*', '_', '`', '+', '^', '~', '#'];
        let mut end_of_inline_markers = vec![
            ' ', '\0', '.', ',', ';', ':', '\n', ')', '"', '!', '?', '\'', ']', '<',
        ];
        let mut beginning_of_inline_markers =
            vec![' ', '\n', '\0', ']', '(', '"', '\'', '[', '-', '>'];
        end_of_inline_markers.extend_from_slice(&inline_markup_chars);
        beginning_of_inline_markers.extend_from_slice(&inline_markup_chars);
        // guard clause against dangling markup
        if self.peek() == ' ' && self.peek_back() == ' ' {
            self.add_text_until_next_markup()
        } else if self.peek() == c {
            // the next character is the same
            // we've got an unconstrained (i.e., "**foo**bar") version
            self.current += 1;
            self.add_token(unconstrained, false, 0)
        } else {
            // we're at the end of a span, or at the beginning, or butted up against another
            // inline marker
            // (any character outside ASCII that isn't part of a word is punctuation or a space)
            let is_other_punctuation = |c: char| !c.is_ascii() && !is_in_word(c);
            let at_edge = end_of_inline_markers.contains(&self.peek())
                || is_other_punctuation(self.peek())
                || beginning_of_inline_markers.contains(&self.peek_back())
                || is_other_punctuation(self.peek_back());
            // or other punctuation follows what may close a span (`_semi_-formal`, `*a*[b]`)
            if !at_edge && !self.mark_can_close() {
                return self.add_text_until_next_markup();
            }
            // (`^` and `~` mark text inside words, so they can always close)
            let can_close = matches!(c, '^' | '~') || self.mark_can_close();
            let mut token = self.add_token(constrained, false, 0)?;
            token.can_close = can_close;
            // without a span to close, it's text (`C#-based and F#-based`)
            token.close_only = !at_edge || !self.mark_can_open(c);
            Ok(token)
        }
    }

    /// Like Asciidoctor, whether the constrained mark just read can close a span: there is no
    /// space before it, and no letter or digit (or `_`) after it
    fn mark_can_close(&self) -> bool {
        let before = self.source[..self.start].chars().next_back();
        let after = self.source[self.current..].chars().next();
        !before.is_some_and(char::is_whitespace) && !after.is_some_and(is_in_word)
    }

    /// Like Asciidoctor, whether the constrained mark just read can open a span: there is no
    /// letter or digit before it (unless it marks text inside words), and no space after it
    fn mark_can_open(&self, mark: char) -> bool {
        let inside_words = matches!(mark, '^' | '~');
        (inside_words || !is_in_word(self.peek_back()) || self.peek_back() == '_')
            && !self.peek().is_whitespace()
    }

    fn handle_text_symbol_replacement_parens(&mut self) -> Result<Token, ScannerError> {
        while self.peek() != ')' {
            self.current += 1
        }
        self.current += 1;
        self.add_token(TokenType::CharRef, true, 0)
    }

    /// Checks for lines such as `[quote]`, `[verse, Mary Oliver]`, `[source, python]`, etc.
    fn starts_attribution_line(&mut self) -> bool {
        // (checked first, as finding the line's end at every `[` takes long)
        if !self.starts_new_line() {
            return false;
        }
        let current_placeholder = self.current;
        while self.peek() != '\n' && !self.is_at_end() {
            self.current += 1;
        }
        // handle "only on new block save after comment" in the parser
        if self.source.as_bytes()[self.current - 1] as char == ']' {
            // i.e., the end of an attribute list line
            true
        } else {
            self.current = current_placeholder;
            false
        }
    }

    /// Whether a callout list's item starts here: `<1> ` or `<.> `
    fn starts_code_callout_list_item(&mut self) -> bool {
        let rest = &self.source[self.start..];
        let Some(length) = callout_length(rest) else {
            return false;
        };
        if rest.starts_with("<!") || !rest[length..].starts_with(GAP) {
            return false;
        }
        self.current = self.start + length;
        true
    }

    /// Whether this is a callout: `<1>`, `<.>` or `<!--1-->` at the end of a line, or with only
    /// other callouts after it
    fn starts_code_callout(&mut self) -> bool {
        let rest = &self.source[self.start..];
        let Some(length) = callout_length(rest) else {
            return false;
        };
        // the callouts after this one have the same answer, so it is only worked out once for them
        // all: a line with many would otherwise be read over again for each
        let are_callouts = match self.callout_run {
            Some((from, to, answer)) if (from..to).contains(&self.start) => answer,
            _ => {
                let mut after = &rest[length..];
                let (to, answer) = loop {
                    if after.is_empty() || after.starts_with('\n') {
                        break (self.source.len() - after.len(), true);
                    }
                    let next = after.strip_prefix(' ').unwrap_or(after);
                    let next = next.strip_prefix('\\').unwrap_or(next);
                    match callout_length(next) {
                        Some(length) => after = &next[length..],
                        None => break (self.source.len() - next.len(), false),
                    }
                };
                self.callout_run = Some((self.start, to, answer));
                answer
            }
        };
        if are_callouts {
            self.current = self.start + length;
        }
        are_callouts
    }

    fn starts_text_symbol_replace_parens(&mut self) -> bool {
        ["C)", "R)"].contains(&self.peeks_ahead(2)) || self.peeks_ahead(3) == "TM)"
    }

    /// Whether the two dashes that start here are a dash: with space on both sides, or on neither
    fn starts_text_symbol_replace_emdash(&self) -> bool {
        let Some(after) = self.source[self.current..].strip_prefix('-') else {
            return false;
        };
        let starts_reference = attribute_reference_length(after).is_some();
        let after = after.chars().next();
        let before = &self.source[..self.start];
        if before.is_empty() || before.ends_with(char::is_whitespace) {
            // (a line of `--` alone opens or closes a block)
            return after.is_none_or(|c| c == ' ' || (c == '\n' && before.ends_with([' ', '\t'])));
        }
        // like Asciidoctor, after a word; and, as prose has them, after the punctuation, quotation
        // marks or formatting that end one. After an opening mark it's an option (`--verbose`)
        let word = before.trim_end_matches(['"', '\'', '*', '_', '`', '#', '+']);
        // (an attribute's value is taken for a word)
        let ends_reference = word.ends_with('}')
            && word
                .rfind('{')
                .is_some_and(|at| attribute_reference_length(&word[at..]) == Some(word.len() - at));
        (after.is_some_and(char::is_alphanumeric) || starts_reference)
            && (ends_reference
                || word.ends_with(|c: char| {
                    is_in_word(c)
                        || matches!(c, '.' | ',' | '!' | '?' | ')' | ']' | '”' | '’' | '»')
                }))
    }

    fn is_at_end(&self) -> bool {
        self.current >= self.source.len()
    }

    fn peek(&self) -> char {
        if self.is_at_end() || !self.source.is_char_boundary(self.current) {
            return '\0';
        }
        self.source[self.current..].chars().next().unwrap_or('\0')
    }

    fn peek_back(&self) -> char {
        if !self.source.is_char_boundary(self.start) {
            return '\0';
        }
        self.source[..self.start]
            .chars()
            .next_back()
            .unwrap_or('\0')
    }

    fn peeks_ahead(&self, count: usize) -> &str {
        if self.is_at_end()
            || self.current + count > self.source.len()
            || !self.source.is_char_boundary(self.current)
            || !self.source.is_char_boundary(self.current + count)
        {
            return "\0";
        }
        &self.source[self.current..self.current + count]
    }

    fn peek_line(&self) -> &str {
        let mut count = 1;
        while !['\n', '\0'].contains(&self.peeks_ahead(count).chars().last().unwrap()) {
            count += 1
        }
        self.peeks_ahead(count - 1)
    }
}

/// The length of the callout that this text starts with, if it does
fn callout_length(text: &str) -> Option<usize> {
    let (open, close) = if text.starts_with("<!--") {
        ("<!--", "-->")
    } else {
        ("<", ">")
    };
    let inside = text.strip_prefix(open)?;
    let digits = inside.bytes().take_while(u8::is_ascii_digit).count();
    let number = if digits == 0 && inside.starts_with('.') {
        1
    } else {
        digits
    };
    let is_callout = number > 0 && inside[number..].starts_with(close);
    is_callout.then(|| open.len() + number + close.len())
}

#[cfg(test)]
mod tests {
    use std::char;

    use crate::scanner::TokenType;
    use rstest::rstest;

    use super::*;

    fn scan_and_assert_eq(markup: &str, expected_tokens: Vec<Token>) {
        let s = Scanner::new(markup);
        let mut scanned_tokens: Vec<Token> = s
            .into_iter()
            .filter_map(|result| result.as_ref().ok().cloned())
            .collect();
        let _ = scanned_tokens.pop();
        // whether marks can open and close spans has tests of its own
        for token in scanned_tokens.iter_mut() {
            token.can_close = true;
            token.close_only = false;
        }
        assert_eq!(scanned_tokens, expected_tokens);
    }

    #[rstest]
    #[case::opening("*a", true)]
    #[case::after_punctuation("(*a", true)]
    #[case::after_apostrophe("'*a", true)]
    #[case::after_letter("a*.", false)]
    #[case::after_non_ascii_letter("é*.", false)]
    #[case::after_non_ascii_punctuation("“*a", true)]
    #[case::before_space("(* a", false)]
    #[case::superscript("a^b", true)]
    fn marks_that_can_open(#[case] markup: &str, #[case] expected: bool) {
        let mark = Scanner::new(markup)
            .filter_map(Result::ok)
            .find(|token| {
                matches!(
                    token.token_type(),
                    TokenType::Strong | TokenType::Superscript
                )
            })
            .unwrap();
        assert_eq!(!mark.close_only, expected);
    }

    #[rstest]
    #[case::opening("*a", false)]
    #[case::closing("a*", true)]
    #[case::before_punctuation("a*.", true)]
    #[case::after_space("a *", false)]
    #[case::before_letter(" *a", false)]
    #[case::before_non_ascii_letter(" *é", false)]
    #[case::before_underscore("(*_", false)]
    #[case::superscript(" ^a", true)]
    fn marks_that_can_close(#[case] markup: &str, #[case] expected: bool) {
        let mark = Scanner::new(markup)
            .filter_map(Result::ok)
            .find(|token| matches!(token.lexeme.as_str(), "*" | "^"))
            .expect("No mark");
        assert_eq!(mark.can_close, expected);
    }

    fn newline_token_at(line: usize, col: usize) -> Token {
        Token::new_default(
            TokenType::NewLineChar,
            "\n".to_string(),
            None,
            line,
            col,
            col,
        )
    }

    #[test]
    fn newline() {
        let markup = "\n".to_string();
        let expected_tokens = vec![newline_token_at(1, 1)];
        scan_and_assert_eq(&markup, expected_tokens)
    }

    #[rstest]
    #[case("++++\n", TokenType::PassthroughBlock)]
    #[case("****\n", TokenType::SidebarBlock)]
    #[case("----\n", TokenType::SourceBlock)]
    #[case("____\n", TokenType::QuoteVerseBlock)]
    #[case("____\n", TokenType::QuoteVerseBlock)]
    #[case("====\n", TokenType::ExampleBlock)]
    #[case("....\n", TokenType::LiteralBlock)]
    fn fenced_block_delimiter_start(#[case] markup: &str, #[case] expected_token: TokenType) {
        let expected_tokens = vec![
            Token::new_default(
                expected_token,
                markup.to_string()[..4].to_string(),
                None,
                1,
                1,
                4,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 5, 5),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case("\n\n++++\n", TokenType::PassthroughBlock)]
    #[case("\n\n****\n", TokenType::SidebarBlock)]
    #[case("\n\n----\n", TokenType::SourceBlock)]
    #[case("\n\n____\n", TokenType::QuoteVerseBlock)]
    #[case("\n\n////\n", TokenType::CommentBlock)]
    #[case("\n\n====\n", TokenType::ExampleBlock)]
    #[case("\n\n....\n", TokenType::LiteralBlock)]
    fn fenced_block_delimiter_new_block(#[case] markup: &str, #[case] expected_token: TokenType) {
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 2, 1, 1),
            Token::new_default(
                expected_token,
                markup.to_string()[2..6].to_string(),
                None,
                3,
                1,
                4,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 3, 5, 5),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn open_block_beginning() {
        let markup = "--\n";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::OpenBlock,
                markup.to_string()[..2].to_string(),
                None,
                1,
                1,
                2,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 3, 3),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn open_block_new_block() {
        let markup = "\n\n--\n";
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 2, 1, 1),
            Token::new_default(TokenType::OpenBlock, "--".to_string(), None, 3, 1, 2),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 3, 3, 3),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case("* Foo\n".to_string(), TokenType::UnorderedListItem)]
    #[case(". Foo\n".to_string(), TokenType::OrderedListItem)]
    fn single_list_items(#[case] markup: String, #[case] expected_token: TokenType) {
        let mut delimiter = markup
            .clone()
            .split_whitespace()
            .next()
            .unwrap()
            .to_string();
        delimiter.push(' ');
        let expected_tokens = vec![
            Token::new_default(expected_token, delimiter, None, 1, 1, 2),
            Token::new_default(
                TokenType::Text,
                "Foo".to_string(),
                Some("Foo".to_string()),
                1,
                3,
                5,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 6, 6),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case::unordered("* Foo\n* Bar".to_string(), TokenType::UnorderedListItem)]
    #[case::ordered(". Foo\n. Bar".to_string(), TokenType::OrderedListItem)]
    fn multiple_list_items(#[case] markup: String, #[case] expected_token: TokenType) {
        let mut delimiter = markup
            .clone()
            .split_whitespace()
            .next()
            .unwrap()
            .to_string();
        delimiter.push(' ');
        let expected_tokens = vec![
            Token::new_default(expected_token, delimiter.clone(), None, 1, 1, 2),
            Token::new_default(
                TokenType::Text,
                "Foo".to_string(),
                Some("Foo".to_string()),
                1,
                3,
                5,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 6, 6),
            Token::new_default(expected_token, delimiter, None, 2, 1, 2),
            Token::new_default(
                TokenType::Text,
                "Bar".to_string(),
                Some("Bar".to_string()),
                2,
                3,
                5,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    /// The lexeme keeps any indentation and the space after the marker
    #[rstest]
    #[case::double_star("** Foo\n", "** ", TokenType::UnorderedListItem)]
    #[case::five_stars("***** Foo\n", "***** ", TokenType::UnorderedListItem)]
    #[case::dash("- Foo\n", "- ", TokenType::UnorderedListItem)]
    #[case::double_dot(".. Foo\n", ".. ", TokenType::OrderedListItem)]
    #[case::triple_dot("... Foo\n", "... ", TokenType::OrderedListItem)]
    #[case::numbered("12. Foo\n", "12. ", TokenType::OrderedListItem)]
    #[case::indented("  * Foo\n", "  * ", TokenType::UnorderedListItem)]
    #[case::tab_indented("\t. Foo\n", "\t. ", TokenType::OrderedListItem)]
    #[case::lower_alpha("a. Foo\n", "a. ", TokenType::OrderedListItem)]
    #[case::upper_alpha("B. Foo\n", "B. ", TokenType::OrderedListItem)]
    #[case::lower_roman("iv) Foo\n", "iv) ", TokenType::OrderedListItem)]
    #[case::upper_roman("IX) Foo\n", "IX) ", TokenType::OrderedListItem)]
    fn list_item_markers(
        #[case] markup: &str,
        #[case] marker: &str,
        #[case] expected_token: TokenType,
    ) {
        let text_start = marker.len() + 1;
        let expected_tokens = vec![
            Token::new_default(expected_token, marker.to_string(), None, 1, 1, marker.len()),
            Token::new_default(
                TokenType::Text,
                "Foo".to_string(),
                Some("Foo".to_string()),
                1,
                text_start,
                text_start + 2,
            ),
            Token::new_default(
                TokenType::NewLineChar,
                "\n".to_string(),
                None,
                1,
                text_start + 3,
                text_start + 3,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    /// Markup that looks like a list item marker, but isn't one
    #[rstest]
    #[case::six_stars("****** Foo\n")]
    #[case::six_dots("...... Foo\n")]
    #[case::no_space_after_star("*Foo*\n")]
    #[case::no_space_after_dash("-Foo\n")]
    #[case::double_dash("-- Foo\n")]
    #[case::number_without_dot("12 Foo\n")]
    #[case::number_without_space("1.5 Foo\n")]
    #[case::ellipsis("...Foo\n")]
    #[case::mid_line("Foo * Bar\n")]
    #[case::no_text_after_marker("* \n")]
    #[case::only_whitespace_after_marker(" *  \t\nFoo\n")]
    #[case::two_letters("ab. Foo\n")]
    #[case::letter_without_space("a.Foo\n")]
    #[case::letter_with_parenthesis("a) Foo\n")]
    #[case::number_with_parenthesis("1) Foo\n")]
    #[case::not_roman("q) Foo\n")]
    #[case::roman_with_dot("ii. Foo\n")]
    fn not_list_item_markers(#[case] markup: &str) {
        assert!(Scanner::new(markup).all(|token| !matches!(
            token.unwrap().token_type(),
            TokenType::UnorderedListItem | TokenType::OrderedListItem
        )));
    }

    #[test]
    fn block_introduction() {
        // skip the "i"
        let markup = ".Baz\n";
        let title = "Baz".to_string();
        let expected_tokens = vec![
            Token::new_default(TokenType::BlockLabel, ".".to_string(), None, 1, 1, 1),
            Token::new_default(TokenType::Text, title.clone(), Some(title), 1, 2, 4),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 5, 5),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case("\n\n= Foo\n".to_string(), TokenType::Heading1, 1)]
    #[case("\n\n== Foo\n".to_string(), TokenType::Heading2, 2)]
    #[case("\n\n=== Foo\n".to_string(), TokenType::Heading3, 3)]
    #[case("\n\n==== Foo\n".to_string(), TokenType::Heading4, 4)]
    #[case("\n\n===== Foo\n".to_string(), TokenType::Heading5, 5)]
    fn headings_after_block(
        #[case] markup: String,
        #[case] expected_token: TokenType,
        #[case] heading_level: usize,
    ) {
        let mut lexeme = "=".to_string().repeat(heading_level);
        lexeme.push(' ');
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 2, 1, 1),
            Token::new_default(expected_token, lexeme.clone(), None, 3, 1, lexeme.len()),
            Token::new_default(
                TokenType::Text,
                "Foo".to_string(),
                Some("Foo".to_string()),
                3,
                lexeme.len() + 1,
                lexeme.len() + 3,
            ),
            Token::new_default(
                TokenType::NewLineChar,
                "\n".to_string(),
                None,
                3,
                lexeme.len() + 4,
                lexeme.len() + 4,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case("\n\n'''\n".to_string(), TokenType::ThematicBreak)]
    #[case("\n\n<<<\n".to_string(), TokenType::PageBreak)]
    fn breaks(#[case] markup: String, #[case] expected_token: TokenType) {
        // these should always be after a block, and the 'start' case is tested elsewhere
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 2, 1, 1),
            Token::new_default(
                expected_token,
                markup.clone()[2..5].to_string(),
                None,
                3,
                1,
                3,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 3, 4, 4),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[test]
    fn comments() {
        let comment_line = "// Some text or other".to_string();
        let markup = "\n".to_string() + &comment_line + "\n";
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(
                TokenType::Comment,
                comment_line.clone(),
                Some(comment_line.clone()),
                2,
                1,
                comment_line.len(),
            ),
            Token::new_default(
                TokenType::NewLineChar,
                "\n".to_string(),
                None,
                2,
                comment_line.len() + 1,
                comment_line.len() + 1,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case::quote("[quote]\n", TokenType::ElementAttributes)]
    #[case::quote("[#class.role]\n", TokenType::ElementAttributes)]
    #[case("[quote, Georges Perec]\n", TokenType::ElementAttributes)]
    #[case("[verse]\n", TokenType::ElementAttributes)]
    #[case(
        "[verse, Audre Lorde, A Litany for Survival]\n",
        TokenType::ElementAttributes
    )]
    #[case("[source]\n", TokenType::ElementAttributes)]
    #[case::role("[role=\"foo\"]\n", TokenType::ElementAttributes)]
    #[case::role_dot("[.foo]\n", TokenType::ElementAttributes)]
    #[case("[NOTE]\n", TokenType::NotePara)]
    #[case("[TIP]\n", TokenType::TipPara)]
    #[case("[IMPORTANT]\n", TokenType::ImportantPara)]
    #[case("[CAUTION]\n", TokenType::CautionPara)]
    #[case("[WARNING]\n", TokenType::WarningPara)]
    fn attribute_lines(#[case] markup: &str, #[case] expected_token: TokenType) {
        let markup_len = markup[..markup.len() - 1].len();
        let expected_tokens = vec![
            Token::new_default(
                expected_token,
                markup[..markup.len() - 1].to_string(),
                Some(markup[..markup.len() - 1].to_string()),
                1,
                1,
                markup_len,
            ),
            Token::new_default(
                TokenType::NewLineChar,
                "\n".to_string(),
                None,
                1,
                markup.len(),
                markup.len(),
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn block_continuation() {
        let markup = "* Foo\n+\nBar".to_string();
        let expected_tokens = vec![
            Token::new_default(
                TokenType::UnorderedListItem,
                "* ".to_string(),
                None,
                1,
                1,
                2,
            ),
            Token::new_default(
                TokenType::Text,
                "Foo".to_string(),
                Some("Foo".to_string()),
                1,
                3,
                5,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 6, 6),
            Token::new_default(TokenType::BlockContinuation, "+".to_string(), None, 2, 1, 1),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 2, 2, 2),
            Token::new_default(
                TokenType::Text,
                "Bar".to_string(),
                Some("Bar".to_string()),
                3,
                1,
                3,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[test]
    fn line_continuation() {
        let markup = "Foo +\nBar".to_string();
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Foo ".to_string(),
                Some("Foo ".to_string()),
                1,
                1,
                4,
            ),
            Token::new_default(TokenType::LineContinuation, "+".to_string(), None, 1, 5, 5),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 6, 6),
            Token::new_default(
                TokenType::Text,
                "Bar".to_string(),
                Some("Bar".to_string()),
                2,
                1,
                3,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case('*', TokenType::Strong)]
    #[case('_', TokenType::Emphasis)]
    #[case('`', TokenType::Monospace)]
    #[case('^', TokenType::Superscript)]
    #[case('~', TokenType::Subscript)]
    #[case('#', TokenType::Mark)]
    fn inline_formatting(#[case] markup_char: char, #[case] expected_token: TokenType) {
        let markup = format!("Somx {}bar{} bar.", markup_char, markup_char);
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(expected_token, markup_char.to_string(), None, 1, 6, 6),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                7,
                9,
            ),
            Token::new_default(expected_token, markup_char.to_string(), None, 1, 10, 10),
            Token::new_default(
                TokenType::Text,
                " bar.".to_string(),
                Some(" bar.".to_string()),
                1,
                11,
                markup.len(),
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case::strong(String::from("**"), TokenType::UnconstrainedStrong)]
    #[case::emphasis(String::from("__"), TokenType::UnconstrainedEmphasis)]
    #[case::monospace(String::from("``"), TokenType::UnconstrainedMonospace)]
    #[case::mark(String::from("##"), TokenType::UnconstrainedMark)]
    fn inline_formatting_doubles(#[case] markup_str: String, #[case] expected_token: TokenType) {
        let markup = format!("Somx{}bar{}bar.", markup_str, markup_str);
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx".to_string(),
                Some("Somx".to_string()),
                1,
                1,
                4,
            ),
            Token::new_default(expected_token, markup_str.clone(), None, 1, 5, 6),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                7,
                9,
            ),
            Token::new_default(expected_token, markup_str, None, 1, 10, 11),
            Token::new_default(
                TokenType::Text,
                "bar.".to_string(),
                Some("bar.".to_string()),
                1,
                12,
                15,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case('*', TokenType::Strong)]
    #[case('`', TokenType::Monospace)]
    #[case('^', TokenType::Superscript)]
    #[case('~', TokenType::Subscript)]
    #[case('#', TokenType::Mark)]
    fn inline_formatting_by_other(#[case] markup_char: char, #[case] expected_token: TokenType) {
        let markup = format!("Somx {}_bar_{} bar.", markup_char, markup_char);
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(expected_token, markup_char.to_string(), None, 1, 6, 6),
            Token::new_default(TokenType::Emphasis, "_".to_string(), None, 1, 7, 7),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                8,
                10,
            ),
            Token::new_default(TokenType::Emphasis, "_".to_string(), None, 1, 11, 11),
            Token::new_default(expected_token, markup_char.to_string(), None, 1, 12, 12),
            Token::new_default(
                TokenType::Text,
                " bar.".to_string(),
                Some(" bar.".to_string()),
                1,
                13,
                markup.len(),
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case('*')]
    #[case('_')]
    #[case('`')]
    #[case('+')]
    #[case('#')]
    // note that ^ and ~ transformations are handled better by the parser
    fn inline_formatting_by_self_is_text(#[case] markup_char: char) {
        let markup = format!(" {} ", markup_char);
        let expected_tokens = vec![
            Token {
                is_indented: true,
                ..Token::new_default(
                    TokenType::Text,
                    " ".to_string(),
                    Some(" ".to_string()),
                    1,
                    1,
                    1,
                )
            },
            Token::new_default(
                TokenType::Text,
                format!("{} ", markup_char),
                Some(format!("{} ", markup_char)),
                1,
                2,
                3,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case("footnote:[", TokenType::FootnoteMacro)]
    #[case("pass:[", TokenType::PassthroughInlineMacro)]
    fn inline_macros(#[case] markup_check: &str, #[case] expected_token: TokenType) {
        let markup = format!("Somx {}bar]", markup_check);
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                expected_token,
                markup_check.to_string(),
                None,
                1,
                6,
                6 + markup_check.len() - 1,
            ),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                6 + markup_check.len(),
                6 + markup_check.len() + 2,
            ),
            Token::new_default(
                TokenType::InlineMacroClose,
                "]".to_string(),
                Some("]".to_string()),
                1,
                markup.len(),
                markup.len(),
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case("NOTE", TokenType::NotePara)]
    #[case("TIP", TokenType::TipPara)]
    #[case("IMPORTANT", TokenType::ImportantPara)]
    #[case("CAUTION", TokenType::CautionPara)]
    #[case("WARNING", TokenType::WarningPara)]
    fn inline_admonitions(#[case] markup_check: &str, #[case] expected_token: TokenType) {
        let markup = format!("{}: bar.", markup_check);
        let expected_tokens = vec![
            Token::new_default(
                expected_token,
                format!("{}: ", markup_check),
                Some(format!("{}: ", markup_check)),
                1,
                1,
                markup_check.len() + 2, // account for space
            ),
            Token::new_default(
                TokenType::Text,
                "bar.".to_string(),
                Some("bar.".to_string()),
                1,
                markup_check.len() + 3,
                markup_check.len() + 6,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[test]
    fn description_list_mark_space() {
        // make it "DS" instead of "Description" to avoid the "i" delimiting the text
        let markup = "Txrm:: DS";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Txrm".to_string(),
                Some("Txrm".to_string()),
                1,
                1,
                4,
            ),
            Token::new_default(
                TokenType::DescriptionListMarker,
                ":: ".to_string(),
                None,
                1,
                5,
                7,
            ),
            Token::new_default(
                TokenType::Text,
                "DS".to_string(),
                Some("DS".to_string()),
                1,
                8,
                9,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn description_list_mark_newline() {
        // make it "DS" instead of "Description" to avoid the "i" delimiting the text
        let markup = "Txrm::\nDS";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Txrm".to_string(),
                Some("Txrm".to_string()),
                1,
                1,
                4,
            ),
            // the newline is its own token, so that the lines after it are counted
            Token::new_default(
                TokenType::DescriptionListMarker,
                "::".to_string(),
                None,
                1,
                5,
                6,
            ),
            newline_token_at(1, 7),
            Token::new_default(
                TokenType::Text,
                "DS".to_string(),
                Some("DS".to_string()),
                2,
                1,
                2,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    /// The text before the marker, and the marker's lexeme. Like Asciidoctor, a run of more
    /// colons (or semicolons) than a marker has ends with the marker, and the rest is the term's
    #[rstest]
    #[case::double_colon("Txrm:: DS", "Txrm", ":: ")]
    #[case::triple_colon("Txrm::: DS", "Txrm", "::: ")]
    #[case::quadruple_colon("Txrm:::: DS", "Txrm", ":::: ")]
    #[case::double_semicolon("Txrm;; DS", "Txrm", ";; ")]
    #[case::five_colons("Txrm::::: DS", "Txrm:", ":::: ")]
    #[case::three_semicolons("Txrm;;; DS", "Txrm;", ";; ")]
    #[case::end_of_line("Txrm:::\nDS", "Txrm", ":::")]
    #[case::space_before("Txrm :: DS", "Txrm ", ":: ")]
    #[case::space_before_semicolons("Txrm ;; DS", "Txrm ", ";; ")]
    #[case::space_before_three_colons("Txrm ::: DS", "Txrm ", "::: ")]
    #[case::space_before_four_colons("Txrm :::: DS", "Txrm ", ":::: ")]
    #[case::tab_before("Txrm\t:: DS", "Txrm\t", ":: ")]
    fn description_list_markers(#[case] markup: &str, #[case] term: &str, #[case] marker: &str) {
        let tokens: Vec<Token> = Scanner::new(markup).filter_map(|t| t.ok()).collect();
        let marker_idx = tokens
            .iter()
            .position(|t| t.token_type() == TokenType::DescriptionListMarker)
            .unwrap_or_else(|| panic!("No marker in {tokens:?}"));
        let text: String = tokens[..marker_idx]
            .iter()
            .map(|t| t.lexeme.clone())
            .collect();
        assert_eq!(text, term);
        assert_eq!(tokens[marker_idx].lexeme, marker);
    }

    #[rstest]
    #[case::colons_in_text("a::b::c\n")]
    #[case::semicolons_in_text("a;;b\n")]
    #[case::nothing_but_spaces_before(" :: bar\n")]
    #[case::no_space_after("Txrm ::bar\n")]
    fn not_description_list_markers(#[case] markup: &str) {
        assert!(
            Scanner::new(markup)
                .filter_map(|t| t.ok())
                .all(|t| t.token_type() != TokenType::DescriptionListMarker)
        );
    }

    #[test]
    fn link_with_text() {
        let markup = "Somx http://example.com[bar]";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::LinkMacro,
                "http://example.com[".to_string(),
                Some("http://example.com[".to_string()),
                1,
                6,
                24,
            ),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                25,
                27,
            ),
            Token::new_default(
                TokenType::InlineMacroClose,
                "]".to_string(),
                Some("]".to_string()),
                1,
                28,
                28,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn link_no_text() {
        let markup = "Somx http://example.com[]";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::LinkMacro,
                "http://example.com[".to_string(),
                Some("http://example.com[".to_string()),
                1,
                6,
                24,
            ),
            Token::new_default(
                TokenType::InlineMacroClose,
                "]".to_string(),
                Some("]".to_string()),
                1,
                25,
                25,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case("http://example.com")]
    #[case("http://example.com/")]
    #[case("http://example.com/?next=foo")]
    #[case("http://example.com:80/")]
    #[case("http://example.com/foo.html#bar")]
    fn link_no_attribute_fencing(#[case] link: &str) {
        let markup = &format!("Somx {link}");
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::Hyperlink,
                link.to_string(),
                Some(link.to_string()),
                1,
                6,
                5 + link.len(),
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    /// A bare URL at the end of a line stops at the newline instead of running into the lines
    /// that follow it
    #[rstest]
    #[case::plain("http://example.com", "http://example.com")]
    #[case::trailing_slash("http://example.com/bar/", "http://example.com/bar/")]
    #[case::sentence_end("http://example.com.", "http://example.com")]
    #[case::allowed_punctuation("http://example.com/?a=b", "http://example.com/?a=b")]
    fn link_no_attribute_fencing_end_of_line(#[case] line: &str, #[case] link: &str) {
        let markup = format!("Somx {line}\nnext\n\n== Title\n");
        let tokens: Vec<Token> = Scanner::new(&markup).filter_map(Result::ok).collect();
        let hyperlink_idx = tokens
            .iter()
            .position(|t| t.token_type() == TokenType::Hyperlink)
            .expect("no hyperlink token");
        assert_eq!(tokens[hyperlink_idx].lexeme, link);
        assert!(
            tokens
                .iter()
                .any(|t| t.token_type() == TokenType::Heading2 && t.line == 4),
            "{tokens:?}"
        );
    }

    /// The same, with Windows (CRLF) line endings: the `\r` is not part of the link
    #[rstest]
    #[case::plain("http://example.com", "http://example.com")]
    #[case::sentence_end("http://example.com.", "http://example.com")]
    #[case::allowed_punctuation("http://example.com/?a=b", "http://example.com/?a=b")]
    fn link_no_attribute_fencing_end_of_crlf_line(#[case] line: &str, #[case] link: &str) {
        let markup = format!("Somx {line}\r\nnext\r\n");
        let tokens: Vec<Token> = Scanner::new(&markup).filter_map(Result::ok).collect();
        let hyperlink = tokens
            .iter()
            .find(|t| t.token_type() == TokenType::Hyperlink)
            .expect("no hyperlink token");
        assert_eq!(hyperlink.lexeme, link);
    }

    #[test]
    fn link_no_attribute_fencing_more_text() {
        let markup = "Somx http://example.com Somx";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::Hyperlink,
                "http://example.com".to_string(),
                Some("http://example.com".to_string()),
                1,
                6,
                23,
            ),
            Token::new_default(
                TokenType::Text,
                " Somx".to_string(),
                Some(" Somx".to_string()),
                1,
                24,
                28,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case(". ")]
    #[case(".")]
    #[case(", ")]
    #[case(",")]
    #[case(": ")]
    #[case("? ")]
    #[case(". ")]
    #[case(":")]
    #[case("?")]
    #[case(".")]
    fn link_no_attribute_fencing_sentence(#[case] end_: &str) {
        let markup = format!("Somx http://example.com{}", end_);
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::Hyperlink,
                "http://example.com".to_string(),
                Some("http://example.com".to_string()),
                1,
                6,
                23,
            ),
            Token::new_default(
                TokenType::Text,
                end_.to_string(),
                Some(end_.to_string()),
                1,
                24,
                23 + end_.len(),
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[test]
    fn block_image_with_alt() {
        let markup = "image::path/to/img.png[alt text]";
        let expected_tokens = vec![Token::new_default(
            TokenType::BlockImageMacro,
            "image::path/to/img.png[alt text]".to_string(),
            Some("image::path/to/img.png[alt text]".to_string()),
            1,
            1,
            32,
        )];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn inline_image() {
        let markup = "Somx image:path/to/img.png[]";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::InlineImageMacro,
                "image:path/to/img.png[]".to_string(),
                Some("image:path/to/img.png[]".to_string()),
                1,
                6,
                28,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn no_inline_image_if_double_colon() {
        let markup = "Somx image::bar.png[]";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::Text,
                "imag".to_string(),
                Some("imag".to_string()),
                1,
                6,
                9,
            ),
            Token::new_default(
                TokenType::Text,
                "e".to_string(),
                Some("e".to_string()),
                1,
                10,
                10,
            ),
            Token::new_default(
                TokenType::Text,
                ":".to_string(),
                Some(":".to_string()),
                1,
                11,
                11,
            ),
            Token::new_default(
                TokenType::Text,
                ":bar.".to_string(),
                Some(":bar.".to_string()),
                1,
                12,
                16,
            ),
            Token::new_default(
                TokenType::Text,
                "png".to_string(),
                Some("png".to_string()),
                1,
                17,
                19,
            ),
            Token::new_default(
                TokenType::Text,
                "[".to_string(),
                Some("[".to_string()),
                1,
                20,
                20,
            ),
            Token::new_default(
                TokenType::InlineMacroClose,
                "]".to_string(),
                Some("]".to_string()),
                1,
                21,
                21,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn inline_style_in_line() {
        let markup = "Somx [.style]#foo#";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Somx ".to_string(),
                Some("Somx ".to_string()),
                1,
                1,
                5,
            ),
            Token::new_default(
                TokenType::InlineStyle,
                "[.style]".to_string(),
                Some("[.style]".to_string()),
                1,
                6,
                13,
            ),
            Token::new_default(TokenType::Mark, "#".to_string(), None, 1, 14, 14),
            Token::new_default(
                TokenType::Text,
                "foo".to_string(),
                Some("foo".to_string()),
                1,
                15,
                17,
            ),
            Token::new_default(TokenType::Mark, "#".to_string(), None, 1, 18, 18),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn inline_style_new_line() {
        let markup = "\n[.style]#foox#";
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(
                TokenType::InlineStyle,
                "[.style]".to_string(),
                Some("[.style]".to_string()),
                2,
                1,
                8,
            ),
            Token::new_default(TokenType::Mark, "#".to_string(), None, 2, 9, 9),
            Token::new_default(
                TokenType::Text,
                "foox".to_string(),
                Some("foox".to_string()),
                2,
                10,
                13,
            ),
            Token::new_default(TokenType::Mark, "#".to_string(), None, 2, 14, 14),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }
    #[test]
    fn inline_style_new_block() {
        let markup = "\n\n[.style]#foo#";
        let expected_tokens = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 2, 1, 1),
            Token::new_default(
                TokenType::InlineStyle,
                "[.style]".to_string(),
                Some("[.style]".to_string()),
                3,
                1,
                8,
            ),
            Token::new_default(TokenType::Mark, "#".to_string(), None, 3, 9, 9),
            Token::new_default(
                TokenType::Text,
                "foo".to_string(),
                Some("foo".to_string()),
                3,
                10,
                12,
            ),
            Token::new_default(TokenType::Mark, "#".to_string(), None, 3, 13, 13),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn inline_charref() {
        let markup = "bar&mdash;bar";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                1,
                3,
            ),
            Token::new_default(
                TokenType::CharRef,
                "&mdash;".to_string(),
                Some("&mdash;".to_string()),
                1,
                4,
                10,
            ),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                11,
                13,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn inline_charref_spaces() {
        let markup = "bar &mdash; bar";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "bar ".to_string(),
                Some("bar ".to_string()),
                1,
                1,
                4,
            ),
            Token::new_default(
                TokenType::CharRef,
                "&mdash;".to_string(),
                Some("&mdash;".to_string()),
                1,
                5,
                11,
            ),
            Token::new_default(
                TokenType::Text,
                " bar".to_string(),
                Some(" bar".to_string()),
                1,
                12,
                15,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn document_attribute_name_value() {
        let markup = ":foo: bar\n";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Attribute,
                String::from(":foo: bar"),
                None,
                1,
                1,
                9,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 10, 10),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn inline_attr_reference() {
        let markup = "bar{foo}bar";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                1,
                3,
            ),
            Token::new_default(
                TokenType::AttributeReference,
                "{foo}".to_string(),
                None,
                1,
                4,
                8,
            ),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                9,
                11,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn cross_reference() {
        let markup = "<<foo_bar>>";
        let expected_tokens = vec![Token::new_default(
            TokenType::CrossReference,
            "<<foo_bar>>".to_string(),
            Some("<<foo_bar>>".to_string()),
            1,
            1,
            11,
        )];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn simple_include() {
        let markup = "include::partial.adoc[]";
        let expected_tokens = vec![Token::new_default(
            TokenType::Include,
            "include::partial.adoc[]".to_string(),
            Some("include::partial.adoc[]".to_string()),
            1,
            1,
            23,
        )];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case::newline("\n")]
    #[case::start_of_file("")]
    fn block_anchor(#[case] beginning: &str) {
        let mut addition: usize = 0;
        let mut expected_tokens: Vec<Token> = vec![];
        if beginning == "\n" {
            addition = 1;
            expected_tokens = vec![Token::new_default(
                TokenType::NewLineChar,
                "\n".to_string(),
                None,
                1,
                1,
                1,
            )];
        }
        let markup = format!("{beginning}[[foo]]\n");
        expected_tokens.extend(vec![
            Token::new_default(
                TokenType::BlockAnchor,
                "[[foo]]".to_string(),
                Some("[[foo]]".to_string()),
                1 + addition,
                1,
                7,
            ),
            Token::new_default(
                TokenType::NewLineChar,
                "\n".to_string(),
                None,
                1 + addition,
                8,
                8,
            ),
        ]);
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[test]
    fn simple_table() {
        let markup = "[cols=\"1,1\"]\n|===\n|cell one\n|cell two\n|===";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::ElementAttributes,
                "[cols=\"1,1\"]".to_string(),
                Some("[cols=\"1,1\"]".to_string()),
                1,
                1,
                12,
            ),
            newline_token_at(1, 13),
            Token::new_default(TokenType::Table, "|===".to_string(), None, 2, 1, 4),
            newline_token_at(2, 5),
            Token::new_default(
                TokenType::TableCell,
                "|cell one".to_string(),
                Some("|cell one".to_string()),
                3,
                1,
                9,
            ),
            newline_token_at(3, 10),
            Token::new_default(
                TokenType::TableCell,
                "|cell two".to_string(),
                Some("|cell two".to_string()),
                4,
                1,
                9,
            ),
            newline_token_at(4, 10),
            Token::new_default(TokenType::Table, "|===".to_string(), None, 5, 1, 4),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn simple_table_cols_same_line() {
        let markup = "[cols=\"1,1\"]\n|===\n|cell one |cell two\n|===";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::ElementAttributes,
                "[cols=\"1,1\"]".to_string(),
                Some("[cols=\"1,1\"]".to_string()),
                1,
                1,
                12,
            ),
            newline_token_at(1, 13),
            Token::new_default(TokenType::Table, "|===".to_string(), None, 2, 1, 4),
            newline_token_at(2, 5),
            Token::new_default(
                TokenType::TableCell,
                "|cell one ".to_string(),
                Some("|cell one ".to_string()),
                3,
                1,
                10,
            ),
            Token::new_default(
                TokenType::TableCell,
                "|cell two".to_string(),
                Some("|cell two".to_string()),
                3,
                11,
                19,
            ),
            newline_token_at(3, 20),
            Token::new_default(TokenType::Table, "|===".to_string(), None, 4, 1, 4),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    // this previously panicked at byte index 13 because it is not a char boundary; should now pass
    #[test]
    fn scan_odd_boundaried_text() {
        let markup = "rxgular shis…\n";
        let expected_tokens = vec![
            Token {
                token_type: TokenType::Text,
                lexeme: "rxgular s".into(),
                literal: Some("rxgular s".into()),
                line: 1,
                startcol: 1,
                endcol: 9,
                file_stack: vec![],
                can_close: true,
                close_only: false,
                is_indented: false,
            },
            Token {
                token_type: TokenType::Text,
                lexeme: "h".into(),
                literal: Some("h".into()),
                line: 1,
                startcol: 10,
                endcol: 10,
                file_stack: vec![],
                can_close: true,
                close_only: false,
                is_indented: false,
            },
            Token {
                token_type: TokenType::Text,
                lexeme: "is…".into(),
                literal: Some("is…".into()),
                line: 1,
                startcol: 11,
                endcol: 13,
                file_stack: vec![],
                can_close: true,
                close_only: false,
                is_indented: false,
            },
            Token {
                token_type: TokenType::NewLineChar,
                lexeme: "\n".into(),
                literal: None,
                line: 1,
                startcol: 14,
                endcol: 14,
                file_stack: vec![],
                can_close: true,
                close_only: false,
                is_indented: false,
            },
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn picks_up_code_callouts_behind_inline_comment() {
        let markup = "bar // <1>\n";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "bar // ".to_string(),
                Some("bar // ".to_string()),
                1,
                1,
                7,
            ),
            Token::new_default(
                TokenType::CodeCallout,
                "<1>".to_string(),
                Some("<1>".to_string()),
                1,
                8,
                10,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 11, 11),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn code_callout_list() {
        let markup = "<1> Bar";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::CodeCalloutListItem,
                "<1> ".to_string(),
                Some("<1> ".to_string()),
                1,
                1,
                4,
            ),
            Token::new_default(
                TokenType::Text,
                "Bar".to_string(),
                Some("Bar".to_string()),
                1,
                5,
                7,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn typographers_apostrophe() {
        let markup = "Sam's ";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Sam".to_string(),
                Some("Sam".to_string()),
                1,
                1,
                3,
            ),
            Token::new_default(
                TokenType::CharRef,
                "'".to_string(),
                Some("&#8217;".to_string()),
                1,
                4,
                4,
            ),
            Token::new_default(
                TokenType::Text,
                "s ".to_string(),
                Some("s ".to_string()),
                1,
                5,
                6,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn typographers_apostrophe_newline() {
        let markup = "Sam's\n";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Sam".to_string(),
                Some("Sam".to_string()),
                1,
                1,
                3,
            ),
            Token::new_default(
                TokenType::CharRef,
                "'".to_string(),
                Some("&#8217;".to_string()),
                1,
                4,
                4,
            ),
            Token::new_default(
                TokenType::Text,
                "s".to_string(),
                Some("s".to_string()),
                1,
                5,
                5,
            ),
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 6, 6),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[test]
    fn typographers_apostrophe_eof() {
        let markup = "Sam's";
        let expected_tokens = vec![
            Token::new_default(
                TokenType::Text,
                "Sam".to_string(),
                Some("Sam".to_string()),
                1,
                1,
                3,
            ),
            Token::new_default(
                TokenType::CharRef,
                "'".to_string(),
                Some("&#8217;".to_string()),
                1,
                4,
                4,
            ),
            Token::new_default(
                TokenType::Text,
                "s".to_string(),
                Some("s".to_string()),
                1,
                5,
                5,
            ),
        ];
        scan_and_assert_eq(markup, expected_tokens);
    }

    #[rstest]
    #[case::double_quotes("\"`", "`\"", TokenType::OpenDoubleQuote, TokenType::CloseDoubleQuote)]
    #[case::single_quotes("'`", "`'", TokenType::OpenSingleQuote, TokenType::CloseSingleQuote)]
    fn typographers_quotes(
        #[case] open_markup: &str,
        #[case] close_markup: &str,
        #[case] open_token: TokenType,
        #[case] close_token: TokenType,
    ) {
        let markup = format!("{}bar{}", open_markup, close_markup);
        let expected_tokens = vec![
            Token::new_default(
                open_token,
                open_markup.to_string(),
                Some(open_markup.to_string()),
                1,
                1,
                2,
            ),
            Token::new_default(
                TokenType::Text,
                "bar".to_string(),
                Some("bar".to_string()),
                1,
                3,
                5,
            ),
            Token::new_default(
                close_token,
                close_markup.to_string(),
                Some(close_markup.to_string()),
                1,
                6,
                7,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case("(C)", "&#169;")]
    #[case("(R)", "&#174;")]
    #[case("(TM)", "&#8482;")]
    #[case("...", "&#8230;&#8203;")]
    #[case("->", "&#8594;")]
    #[case("=>", "&#8658;")]
    #[case("<-", "&#8592;")]
    #[case("<=", "&#8656;")]
    // note that ^ and ~ transformations are handled better by the parser
    fn character_replacements_minus_emdash(#[case] markup: &str, #[case] replacement: &str) {
        let expected_tokens = vec![Token::new_default(
            TokenType::CharRef,
            markup.to_string(),
            Some(replacement.to_string()),
            1,
            1,
            markup.len(),
        )];
        scan_and_assert_eq(markup, expected_tokens);
    }
    #[test]
    // note that ^ and ~ transformations are handled better by the parser
    fn character_replacements_emdash_alone() {
        let markup = "--".to_string();
        let expected_tokens = vec![Token::new_default(
            TokenType::CharRef,
            "--".to_string(),
            Some("&#8212;".to_string()),
            1,
            1,
            markup.len(),
        )];
        scan_and_assert_eq(&markup, expected_tokens);
    }
    #[test]
    fn character_replacements_emdash_space() {
        let markup = "-- ".to_string();
        let expected_tokens = vec![
            Token::new_default(
                TokenType::CharRef,
                "--".to_string(),
                Some("&#8212;".to_string()),
                1,
                1,
                2,
            ),
            Token::new_default(
                TokenType::Text,
                " ".to_string(),
                Some(" ".to_string()),
                1,
                3,
                3,
            ),
        ];
        scan_and_assert_eq(&markup, expected_tokens);
    }

    #[rstest]
    #[case("a--1", true)]
    #[case("a--a", true)]
    #[case("a--(", false)]
    #[case("--a", false)]
    #[case("a --b", false)]
    fn character_replacements_emdash_alpha_numeric(#[case] markup: &str, #[case] is_dash: bool) {
        let has_dash = Scanner::new(markup)
            .filter_map(Result::ok)
            .any(|token| token.token_type() == TokenType::CharRef);
        assert_eq!(has_dash, is_dash);
    }

    #[test]
    fn character_replacements_emdash_inline() {
        let markup = "This --".to_string();
        let expected = Token::new_default(
            TokenType::CharRef,
            "--".to_string(),
            Some("&#8212;".to_string()),
            1,
            6,
            7,
        );
        let mut scanned: Vec<Token> = Scanner::new(&markup)
            .filter_map(|result| result.as_ref().ok().cloned())
            .collect();
        scanned.pop(); // get rid of EOF token
        assert_eq!(scanned.last().unwrap(), &expected)
    }

    #[rstest]
    #[case("tag", TokenType::StartTag)]
    #[case("end", TokenType::EndTag)]
    fn simple_tag(#[case] marker: &str, #[case] tag: TokenType) {
        let markup = format!("{}::foo[]", marker);
        let expected = Token::new_default(tag, markup.clone(), Some(markup.clone()), 1, 1, 10);
        let mut scanned: Vec<Token> = Scanner::new(&markup)
            .filter_map(|result| result.as_ref().ok().cloned())
            .collect();
        scanned.pop(); // get rid of EOF token
        assert_eq!(scanned.last().unwrap(), &expected)
    }

    #[rstest]
    #[case("<!-- ", " -->")] // xml style comments
    #[case("// ", "")] // c-style comments
    #[case("# ", "")] // python-style comments
    fn contextual_tag_start(#[case] context_start: &str, #[case] context_end: &str) {
        let tag = String::from("tag::foo[]");
        let markup = format!("{}{}{}", context_start, tag, context_end);
        let tag_col_start = context_start.len() + 1;
        let tag_col_end = tag_col_start + tag.len() - 1;
        let expected = Token::new_default(
            TokenType::StartTag,
            tag.clone(),
            Some(tag.clone()),
            1,
            tag_col_start,
            tag_col_end,
        );
        let scanned: Vec<Token> = Scanner::new(&markup)
            .filter_map(|result| result.as_ref().ok().cloned())
            .collect();
        assert!(scanned.contains(&expected))
    }

    #[rstest]
    #[case("<!-- ", " -->")] // xml style comments
    #[case("// ", "")] // c-style comments
    #[case("# ", "")] // python-style comments
    fn contextual_tag_end(#[case] context_start: &str, #[case] context_end: &str) {
        let tag = String::from("end::foo[]");
        let markup = format!("\n{}{}{}", context_start, tag, context_end);
        let tag_col_start = context_start.len() + 1;
        let tag_col_end = tag_col_start + tag.len() - 1;
        let expected = vec![
            Token::new_default(TokenType::NewLineChar, "\n".to_string(), None, 1, 1, 1),
            Token::new_default(
                TokenType::EndTag,
                tag.clone(),
                Some(tag.clone()),
                2,
                tag_col_start,
                tag_col_end,
            ),
        ];
        let mut scanner = Scanner::new(&markup);
        scanner.expecting_tag_end = true;
        let mut scanned: Vec<Token> = scanner
            .filter_map(|result| result.as_ref().ok().cloned())
            .collect();
        scanned.pop(); // remove EOF
        assert_eq!(scanned, expected)
    }
}
