//! Tokens, what kinds of markup they are, and what can go where

use crate::errors::TokenError;
use crate::graph::location::Location;
use crate::graph::references::can_be_target;

use super::width;

#[derive(Debug, Clone, PartialEq, Eq)]
/// Produced by the Scanner; contains the text, location information about itself, and what
/// file it came from (helpful when sorting out `include::` directives... and because its required
/// by the official schema).
pub struct Token {
    pub(crate) token_type: TokenType,
    //id: Option<String>,
    pub(crate) lexeme: String,          // raw string of code
    pub(crate) literal: Option<String>, // our literals are only ever strings (or represented as such)
    pub(crate) line: usize,
    pub(crate) startcol: usize,
    pub(crate) endcol: usize,
    /// The file's stack hierarchy if it's an include, otherwise stays empty
    pub(crate) file_stack: Vec<String>,
    /// For a formatting mark, whether it can close a span (a constrained mark can't after a
    /// space, or before a letter or digit)
    pub(crate) can_close: bool,
    /// Whether a constrained mark can only close a span: it is text if none of its kind is open
    pub(crate) close_only: bool,
    /// Whether this starts a line of text that is indented, which makes it a literal paragraph if it
    /// is the first line of one
    pub(crate) is_indented: bool,
}

impl Default for Token {
    fn default() -> Self {
        // defaults to EOF
        Token {
            token_type: TokenType::Eof,
            lexeme: "\0".to_string(),
            literal: None,
            line: 0,
            startcol: 1,
            endcol: 1,
            file_stack: vec![],
            can_close: true,
            close_only: false,
            is_indented: false,
        }
    }
}

impl Token {
    /// Creates a new token
    #[cfg(test)]
    pub(crate) fn new(
        token_type: TokenType,
        lexeme: String,
        literal: Option<String>,
        line: usize,
        startcol: usize,
        endcol: usize,
        file_stack: Vec<String>,
    ) -> Self {
        Token {
            token_type,
            lexeme,
            literal,
            line,
            startcol,
            endcol,
            file_stack,
            can_close: true,
            close_only: false,
            is_indented: false,
        }
    }

    /// Testing helper; essentially `Token::new()` but defaulting to an empty file stack
    #[cfg(test)]
    pub(crate) fn new_default(
        token_type: TokenType,
        lexeme: String,
        literal: Option<String>,
        line: usize,
        startcol: usize,
        endcol: usize,
    ) -> Self {
        Token {
            token_type,
            lexeme,
            literal,
            line,
            startcol,
            endcol,
            file_stack: vec![],
            can_close: true,
            close_only: false,
            is_indented: false,
        }
    }

    pub(crate) fn final_token(line: usize, file_stack: Vec<String>) -> Self {
        Token {
            token_type: TokenType::Eof,
            lexeme: "".to_string(),
            literal: None,
            line,
            startcol: 0,
            endcol: 0,
            file_stack,
            can_close: true,
            close_only: false,
            is_indented: false,
        }
    }

    /// Makes the token text, as written
    pub(crate) fn make_text(&mut self) {
        self.token_type = TokenType::Text;
        self.literal = Some(self.lexeme.clone());
    }

    /// Whether the token is an admonition's label (`NOTE:`, or `[NOTE]`)
    pub(crate) fn is_admonition(&self) -> bool {
        self.token_type.kind() == TokenKind::Admonition
    }

    /// Whether the token is an admonition's attribute line (`[NOTE]`)
    pub(crate) fn is_admonition_label_line(&self) -> bool {
        self.is_admonition() && self.lexeme.starts_with('[')
    }

    /// Where this token would end a passthrough macro it is in, if it was scanned as one that has a
    /// `]` in it: like Asciidoctor, `pass:[]` ends at the first `]`, whatever is before it
    pub(crate) fn closes_passthrough_at(&self) -> Option<usize> {
        match self.token_type {
            // (a `]` in text was escaped)
            TokenType::Text | TokenType::InlineMacroClose => None,
            _ => self.lexeme.find(']'),
        }
    }

    /// The `]` at the end of a macro that was scanned whole
    pub(crate) fn closing_bracket(&self) -> Token {
        let newlines = self.lexeme.matches('\n').count();
        let mut bracket = self.clone();
        bracket.token_type = TokenType::InlineMacroClose;
        bracket.lexeme = "]".to_string();
        bracket.literal = Some("]".to_string());
        if newlines > 0 {
            bracket.line += newlines;
            bracket.endcol = self.lexeme.rsplit('\n').next().map_or(1, width);
        }
        bracket.startcol = bracket.endcol;
        bracket
    }

    /// Where the ID ends in an inline anchor (`[[id,text]]` or `anchor:id[text]`)
    pub(crate) fn anchor_id_end(&self) -> usize {
        let inside = self.lexeme.trim_start_matches('[');
        let marks = self.lexeme.len() - inside.len();
        marks + inside.find([',', '[', ']']).unwrap_or(inside.len())
    }

    /// Splits a token in two, as text, before this byte of its lexeme
    pub(crate) fn split_text_at(&self, at: usize) -> (Token, Token) {
        let part = |from: usize, to: usize| {
            let mut part = self.clone();
            part.token_type = TokenType::Text;
            part.lexeme = self.lexeme[from..to].to_string();
            part.literal = Some(part.lexeme.clone());
            part.startcol = self.startcol + width(&self.lexeme[..from]);
            part.endcol = self.startcol + width(&self.lexeme[..to]).saturating_sub(1);
            part
        };
        (part(0, at), part(at, self.lexeme.len()))
    }

    /// Splits a token that starts a line with `...` (perhaps after indentation) into the
    /// indentation, if any, the ellipsis and the rest
    pub(crate) fn split_leading_ellipsis(&self) -> Option<(Option<Token>, Token, Token)> {
        let indent = self.lexeme.len() - self.lexeme.trim_start().len();
        if !self.lexeme[indent..].starts_with("...") {
            return None;
        }
        let part = |token_type, from: usize, to: usize| {
            let mut part = self.clone();
            part.token_type = token_type;
            part.lexeme = self.lexeme[from..to].to_string();
            part.literal = Some(part.lexeme.clone());
            part.startcol = self.startcol + width(&self.lexeme[..from]);
            part.endcol = (self.startcol + width(&self.lexeme[..to])).saturating_sub(1);
            part
        };
        let mut ellipsis = part(TokenType::CharRef, indent, indent + 3);
        ellipsis.validate();
        Some((
            (indent > 0).then(|| part(TokenType::Text, 0, indent)),
            ellipsis,
            part(TokenType::Text, indent + 3, self.lexeme.len()),
        ))
    }

    /// Convenience function to return the [`TokenType`] for matching
    pub(crate) fn token_type(&self) -> TokenType {
        self.token_type
    }

    /// Returns the Token's text content
    /// NOTE: for typographers' quotes, this inserts the characters instead of the entities; this
    /// may change in future releases.
    pub(crate) fn text(&self) -> String {
        match self.token_type() {
            TokenType::OpenDoubleQuote => "“".into(),
            TokenType::CloseDoubleQuote => "”".into(),
            TokenType::OpenSingleQuote => "‘".into(),
            TokenType::CloseSingleQuote => "’".into(),
            _ => {
                if let Some(text) = &self.literal {
                    text.clone()
                } else {
                    self.lexeme.clone()
                }
            }
        }
    }

    pub(crate) fn first_location(&self) -> Location {
        Location::new(self.line, self.startcol, self.file_stack.clone())
    }
    pub(crate) fn last_location(&self) -> Location {
        Location::new(self.line, self.endcol, self.file_stack.clone())
    }

    pub(crate) fn locations(&self) -> Vec<Location> {
        vec![self.first_location(), self.last_location()]
    }

    pub(crate) fn update_token_loc_offsets_by(&mut self, lines: usize, cols: usize) {
        self.line += lines - 1;
        self.startcol += cols;
        self.endcol += cols;
    }

    /// If the token is a TokenType::StartTag or TokenType::EndTag, return the tag value,
    /// otherwise return None
    pub(crate) fn tag(&self) -> Option<String> {
        if matches!(self.token_type(), TokenType::StartTag | TokenType::EndTag) {
            return Some((self.lexeme[5..self.lexeme.len() - 2]).to_string());
        }
        None
    }

    /// Performs some sanity-check validations; currently checking for characters that aren't
    /// allowed in, for example, IDs, as well as performs the character substitutions for
    /// Charref entities, following asciidoctor
    pub(crate) fn validate(&mut self) {
        match self.token_type() {
            TokenType::BlockAnchor => {
                // no spaces or newlines in the ID; the reference text after a comma
                // (`[[id,the text]]`) can have spaces, but can't be empty
                let (id, reftext) = match self.lexeme.split_once(',') {
                    Some((id, reftext)) => (id, Some(reftext.trim_end_matches(']').trim())),
                    None => (self.lexeme.as_str(), None),
                };
                // (nor can the ID before a comma be empty)
                let unusable = reftext == Some("") || (reftext.is_some() && id == "[[");
                if id.contains(' ') || unusable || self.lexeme.contains('\n') {
                    self.token_type = TokenType::Text
                }
            }
            // (the scanner has checked a macro)
            TokenType::CrossReference if !self.lexeme.starts_with("xref:") => {
                let inside = self.lexeme.strip_prefix("<<");
                let inside = inside.and_then(|inside| inside.strip_suffix(">>"));
                let target = inside.and_then(|inside| inside.split(',').next());
                if !target.is_some_and(|target| !target.is_empty() && can_be_target(target)) {
                    self.token_type = TokenType::Text
                }
            }
            TokenType::CharRef => {
                match self.lexeme.as_str() {
                    "(C)" => self.literal = Some("&#169;".into()),
                    "(R)" => self.literal = Some("&#174;".into()),
                    "(TM)" => self.literal = Some("&#8482;".into()),
                    // (with a zero-width space, where a line may break, as in Asciidoctor)
                    "..." => self.literal = Some("&#8230;&#8203;".into()),
                    "->" => self.literal = Some("&#8594;".into()),
                    "=>" => self.literal = Some("&#8658;".into()),
                    "<-" => self.literal = Some("&#8592;".into()),
                    "<=" => self.literal = Some("&#8656;".into()),
                    "--" => self.literal = Some("&#8212;".into()),
                    "'" => self.literal = Some("&#8217;".into()),
                    _ => {} // do nothing
                }
            }
            _ => {}
        }
    }
}

// would later add pub enum Section{Preface, Introduction, etc}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Types of Tokens that text can be; roughly equivalent to the language features of Asciidoc
pub enum TokenType {
    // BLOCKS
    NewLineChar, // these are effectively semantic, so we should track them. Two in a row indicate
    // a blank line, which often signals the end of a block
    LineContinuation, // a "+" char at the end of a line; more or less creates a line break.

    // breaks
    ThematicBreak,
    PageBreak,

    Comment,

    /// `ifdef::name[]` or another conditional directive, and all the lines it holds
    Conditional,

    // four char delimiters at new block
    PassthroughBlock, // i.e., "++++"
    SidebarBlock,     // i.e., "****"
    SourceBlock,      // i.e., "----"
    QuoteVerseBlock,  // i.e., "____"
    CommentBlock,     // i.e., "////"
    LiteralBlock,     // i.e., "...."
    ExampleBlock,     // i.e., "====" (Also used for admonitions!)

    // two-char delimiters as new block
    OpenBlock, // i.e., --

    // two-char delimiters as new line
    OrderedListItem,
    UnorderedListItem,

    // definition lists
    DescriptionListMarker, // just match "::" and the parser can figure it out

    // Code callout markers and list items
    CodeCallout,
    CodeCalloutListItem,

    // block info markers
    BlockLabel, // ".Some text", specifically the r"^." here

    // headings
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,

    NotePara,      // NOTE:
    TipPara,       // TIP:
    ImportantPara, // IMPORTANT:
    CautionPara,   // CAUTION:
    WarningPara,   // WARNING:

    BlockContinuation, // a "+" all by itself on a line can signal continuation

    // Tables -- note that we'll do two passes here for simplicity in parsing: just collect the
    // cells and we will handle rows/inlines later
    Table,     // |===
    TableCell, // | to the next | or \n

    // INLINES
    // formatting tokens (inline markup)
    Strong,   // TK Handle bounded characters, e.g., **Some**thing -> <b>Some</b>thing
    Emphasis, // same applies above
    Monospace,
    Mark, // #text# or [.class]#text#

    Superscript, // ^super^
    Subscript,   // ~sub~

    // formatting tokens (inline markup)
    UnconstrainedStrong, // TK Handle bounded characters, e.g., **Some**thing -> <b>Some</b>thing
    UnconstrainedEmphasis, // same applies above
    UnconstrainedMonospace,
    UnconstrainedMark, // #text# or [.class]#text#

    // inline macros
    BlockImageMacro,
    TocMacro, // toc::[]
    InlineImageMacro,
    LinkMacro,
    AttributeLink, // what is a link if the attribute has a URL in it: {url}/a[text]
    LinkMacroWithAttributes, // all of it: https://example.com[text,role=x]
    FootnoteMacro, // requires a second pass? OR: do some kind of `self.last_token` check on the
    PassthroughInlineMacro,
    /// all of it: `+++<b>text</b>+++`, `+*text*+`, whose text is only plain, or `pass:q[*text*]`
    InlinePassthrough,
    InlineMacroClose,

    // garden-variety text
    Hyperlink, // http://whatever.txt
    Email,     // cats@dogs.foo
    Text,

    // character reference, such as "&mdash;"
    CharRef,

    // character replacement combos, e.g., "`foo`" for “foo”, etc.
    OpenDoubleQuote,
    CloseDoubleQuote,
    OpenSingleQuote,
    CloseSingleQuote,

    // End of File Token
    Eof,

    InlineStyle, // i.e., [.some_class], usually [.x]#applied here#

    // file and tag references
    Include,
    StartTag, // tag::[]
    EndTag,
    // math blocks TK

    // Attributes, anchors and references
    BlockAnchor,
    InlineAnchor,      // [[id]] in text, or anchor:id[]
    ElementAttributes, // any of: [quote], [quote], [role="foo"], [#foo], etc.
    CrossReference,
    Attribute,
    AttributeReference,
}

impl TokenType {
    pub(crate) fn block_from_char(c: char) -> Result<TokenType, TokenError> {
        match c {
            '+' => Ok(Self::PassthroughBlock),
            '*' => Ok(Self::SidebarBlock),
            '-' => Ok(Self::SourceBlock),
            '_' => Ok(Self::QuoteVerseBlock),
            '/' => Ok(Self::CommentBlock),
            '=' => Ok(Self::ExampleBlock),
            '.' => Ok(Self::LiteralBlock),
            _ => Err(TokenError::CharacterMatch),
        }
    }

    /// What kind of markup this is. The rules below, for what can go where, go by it, so a new type
    /// of token only has to be put here (and the compiler asks for it)
    pub(crate) fn kind(self) -> TokenKind {
        match self {
            Self::NewLineChar => TokenKind::NewLine,
            Self::Text => TokenKind::Text,
            Self::Comment => TokenKind::Comment,
            Self::Eof => TokenKind::Eof,

            Self::PassthroughBlock
            | Self::SidebarBlock
            | Self::SourceBlock
            | Self::QuoteVerseBlock
            | Self::CommentBlock
            | Self::LiteralBlock
            | Self::ExampleBlock
            | Self::OpenBlock
            | Self::Table => TokenKind::Delimiter,
            Self::ElementAttributes | Self::BlockAnchor => TokenKind::BlockAttributes,
            Self::BlockLabel => TokenKind::BlockTitle,
            Self::Heading1
            | Self::Heading2
            | Self::Heading3
            | Self::Heading4
            | Self::Heading5
            | Self::Heading6 => TokenKind::Heading,
            Self::NotePara
            | Self::TipPara
            | Self::ImportantPara
            | Self::CautionPara
            | Self::WarningPara => TokenKind::Admonition,
            Self::BlockImageMacro | Self::TocMacro => TokenKind::BlockMacro,
            Self::ThematicBreak | Self::PageBreak => TokenKind::Break,
            Self::OrderedListItem
            | Self::UnorderedListItem
            | Self::DescriptionListMarker
            | Self::CodeCalloutListItem => TokenKind::ListMarker,
            Self::BlockContinuation => TokenKind::Continuation,
            Self::TableCell => TokenKind::TableCell,
            Self::CodeCallout => TokenKind::CodeCallout,
            Self::Attribute => TokenKind::AttributeEntry,
            Self::Conditional | Self::Include | Self::StartTag | Self::EndTag => {
                TokenKind::Directive
            }

            Self::Strong
            | Self::Emphasis
            | Self::Monospace
            | Self::Mark
            | Self::UnconstrainedStrong
            | Self::UnconstrainedEmphasis
            | Self::UnconstrainedMonospace
            | Self::UnconstrainedMark
            | Self::InlineStyle => TokenKind::Formatting,
            Self::Superscript | Self::Subscript => TokenKind::Script,
            Self::CharRef => TokenKind::CharRef,
            Self::OpenDoubleQuote
            | Self::CloseDoubleQuote
            | Self::OpenSingleQuote
            | Self::CloseSingleQuote => TokenKind::CurlyQuote,
            Self::LineContinuation => TokenKind::LineBreak,
            Self::AttributeReference => TokenKind::AttributeReference,
            Self::InlineImageMacro
            | Self::LinkMacro
            | Self::AttributeLink
            | Self::LinkMacroWithAttributes
            | Self::FootnoteMacro
            | Self::InlinePassthrough
            | Self::Hyperlink
            | Self::Email
            | Self::InlineAnchor
            | Self::CrossReference => TokenKind::InlineMacro,
            Self::PassthroughInlineMacro => TokenKind::OpenPassthrough,
            Self::InlineMacroClose => TokenKind::MacroClose,
        }
    }

    /// Whether the newline after this isn't text: it ends a line that is only markup
    pub(crate) fn clears_newline_after(self) -> bool {
        match self {
            // a term that ends its line: the description starts on the next
            Self::DescriptionListMarker => true,
            Self::CommentBlock | Self::Table => false,
            _ => matches!(
                self.kind(),
                TokenKind::BlockAttributes
                    // (of a verbatim block, only the closing delimiter gets here: the newline
                    // after an opening one is part of the block's text)
                    | TokenKind::Delimiter
                    | TokenKind::Continuation
                    // an admonition's label line (`[NOTE]`)
                    | TokenKind::Admonition
            ),
        }
    }

    /// Tokens that start a block (or a block's attribute or title line) and so end a list item's
    /// text, and the list itself unless a `+` attached the block to the item. Inline tokens,
    /// list and description list markers, `+`, includes, attribute entries and comments don't.
    pub(crate) fn ends_list_item(self) -> bool {
        matches!(
            self.kind(),
            TokenKind::BlockAttributes
                | TokenKind::BlockTitle
                | TokenKind::Heading
                | TokenKind::Delimiter
                | TokenKind::Admonition
                | TokenKind::BlockMacro
                | TokenKind::Break
        )
    }

    /// Whether this, on a line of its own, ends the paragraph before it. (So does an admonition's
    /// label line, but not its label in text, which is the same type)
    pub(crate) fn ends_paragraph(self) -> bool {
        matches!(
            self.kind(),
            TokenKind::BlockAttributes | TokenKind::Delimiter
        )
    }

    /// Whether this starts the text of a paragraph whose style says how to read it (`[verse]`,
    /// `[pass]`)
    pub(crate) fn starts_styled_paragraph(self) -> bool {
        !matches!(
            self.kind(),
            TokenKind::NewLine
                | TokenKind::Eof
                | TokenKind::Comment
                | TokenKind::Delimiter
                | TokenKind::BlockAttributes
                | TokenKind::BlockTitle
                | TokenKind::Continuation
                | TokenKind::AttributeEntry
                | TokenKind::Directive
        )
    }

    /// Markup that, in a table, is more of a cell's text: block markup is only parsed in
    /// AsciiDoc (`a|`) cells, which we don't support. (Includes still work, and comment lines
    /// are still comments.)
    pub(crate) fn is_text_in_table(self) -> bool {
        // everything that would start a block, and the other markup that belongs to one
        self != Self::Table
            && (self.ends_list_item()
                || matches!(
                    self.kind(),
                    TokenKind::AttributeEntry | TokenKind::ListMarker
                ))
    }

    /// Whether this, markup elsewhere, is only text in a link's or a cross reference's text, where
    /// nothing starts a block, and there are no comments or includes, as no line starts there
    pub(crate) fn is_text_in_link_text(self) -> bool {
        self.is_text_in_table() || matches!(self, Self::Include | Self::Comment | Self::Table)
    }

    /// Whether this, markup elsewhere, is only text in reference text (`reftext=`), in which, like
    /// in Asciidoctor, only formatting and replacements apply
    pub(crate) fn is_text_in_reference_text(self) -> bool {
        self.is_text_in_table()
            || matches!(self, Self::Include | Self::Comment)
            || matches!(
                self.kind(),
                TokenKind::InlineMacro
                    | TokenKind::OpenPassthrough
                    | TokenKind::MacroClose
                    | TokenKind::LineBreak
            )
    }

    /// Whether this is markup in a verse, whose other tokens are text. (`pass:[]` isn't
    /// supported in one: it would end the verse's own text mode)
    pub(crate) fn is_markup_in_verse(self) -> bool {
        self.can_be_in_header_line()
            || matches!(
                self.kind(),
                TokenKind::Script
                    | TokenKind::LineBreak
                    | TokenKind::InlineMacro
                    | TokenKind::AttributeReference
            )
    }

    /// Whether this can be part of the document title, which takes any inline markup. (The
    /// lines below the title take less: markup there starts the body.)
    pub(crate) fn can_be_in_document_title(self) -> bool {
        self.is_markup_in_verse()
            || matches!(
                self.kind(),
                TokenKind::OpenPassthrough | TokenKind::CurlyQuote
            )
    }

    pub(crate) fn can_be_in_document_header(self) -> bool {
        matches!(
            self,
            Self::Heading1 | Self::Attribute | Self::AttributeReference
        ) || self.can_be_in_header_line()
    }

    /// Whether this can be in a line of text under the document title (the authors, with their
    /// email addresses, or the revision)
    fn can_be_in_header_line(self) -> bool {
        self == Self::Email
            || matches!(
                self.kind(),
                TokenKind::NewLine
                    | TokenKind::Text
                    | TokenKind::Comment
                    | TokenKind::Formatting
                    | TokenKind::CharRef
                    | TokenKind::MacroClose
            )
    }
}

/// The kinds of markup there are, for the rules about what can go where
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenKind {
    NewLine,
    Text,
    Comment,
    Eof,
    /// Of a block, or of a table
    Delimiter,
    /// `[...]` or `[[id]]` above a block
    BlockAttributes,
    BlockTitle,
    Heading,
    Admonition,
    BlockMacro,
    Break,
    ListMarker,
    /// The `+` that attaches a block to a list item
    Continuation,
    TableCell,
    CodeCallout,
    AttributeEntry,
    /// What says which lines to read: conditionals, includes and their tags
    Directive,
    /// A mark, or the style before one
    Formatting,
    /// Superscript or subscript
    Script,
    CharRef,
    CurlyQuote,
    LineBreak,
    AttributeReference,
    /// Links, images, footnotes and references, also without a macro's name
    InlineMacro,
    /// `pass:[`
    OpenPassthrough,
    /// `]`
    MacroClose,
}

#[cfg(test)]
mod tests {
    use super::{Token, TokenType};
    use rstest::rstest;

    #[rstest]
    #[case::cross_references(TokenType::CrossReference)]
    #[case::block_anchor(TokenType::BlockAnchor)]
    fn invalid_space_invalidates_to_text(#[case] token_type: TokenType) {
        let mut token = Token::new(token_type, " ".to_string(), None, 1, 1, 1, vec![]);
        token.validate();
        assert_eq!(token.token_type(), TokenType::Text)
    }

    #[rstest]
    #[case("foo")]
    #[case("longer_than_foo")]
    #[case("a")]
    fn start_tag_extraction(#[case] tag: &str) {
        let lexeme = format!("tag::{}[]", tag);
        let token = Token::new(
            TokenType::StartTag,
            lexeme.clone(),
            Some(lexeme),
            1,
            1,
            1,
            vec![],
        );
        assert_eq!(token.tag(), Some(tag.to_string()))
    }
    #[rstest]
    #[case("foo")]
    #[case("longer_than_foo")]
    #[case("a")]
    fn end_tag_extraction(#[case] tag: &str) {
        let lexeme = format!("end::{}[]", tag);
        let token = Token::new(
            TokenType::StartTag,
            lexeme.clone(),
            Some(lexeme),
            1,
            1,
            1,
            vec![],
        );
        assert_eq!(token.tag(), Some(tag.to_string()))
    }
}
