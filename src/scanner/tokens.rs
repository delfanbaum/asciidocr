use crate::errors::TokenError;
use crate::graph::location::Location;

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
        }
    }

    /// Makes the token text, as written
    pub(crate) fn make_text(&mut self) {
        self.token_type = TokenType::Text;
        self.literal = Some(self.lexeme.clone());
    }

    /// Markup that, in a table, is more of a cell's text: block markup is only parsed in
    /// AsciiDoc (`a|`) cells, which we don't support. (Includes still work, and comment lines
    /// are still comments.)
    pub(crate) fn is_text_in_table(&self) -> bool {
        // everything that would start a block, and the other markup that belongs to one
        self.token_type.ends_list_item() && self.token_type != TokenType::Table
            || matches!(
                self.token_type,
                TokenType::Attribute
                    | TokenType::UnorderedListItem
                    | TokenType::OrderedListItem
                    | TokenType::CodeCalloutListItem
                    | TokenType::DescriptionListMarker
            )
    }

    /// Whether the token, markup elsewhere, is only text in reference text (`reftext=`)
    pub(crate) fn is_text_in_reference_text(&self) -> bool {
        matches!(
            self.token_type,
            TokenType::Include
                | TokenType::Comment
                | TokenType::CrossReference
                | TokenType::InlineAnchor
                | TokenType::InlinePassthrough
                | TokenType::LinkMacro
                | TokenType::AttributeLink
                | TokenType::LinkMacroWithAttributes
                | TokenType::Hyperlink
                | TokenType::Email
                | TokenType::FootnoteMacro
                | TokenType::InlineImageMacro
                | TokenType::PassthroughInlineMacro
                | TokenType::InlineMacroClose
                | TokenType::LineContinuation
                | TokenType::Literal
                | TokenType::UnconstrainedLiteral
        )
    }

    /// Whether the token is an admonition's label (`NOTE:`, or `[NOTE]`)
    pub(crate) fn is_admonition(&self) -> bool {
        matches!(
            self.token_type,
            TokenType::NotePara
                | TokenType::TipPara
                | TokenType::ImportantPara
                | TokenType::CautionPara
                | TokenType::WarningPara
        )
    }

    /// Whether the token is an admonition's attribute line (`[NOTE]`)
    pub(crate) fn is_admonition_label_line(&self) -> bool {
        self.is_admonition() && self.lexeme.starts_with('[')
    }

    /// Whether this token, scanned as one that has a `]` in it, would end a passthrough macro it is
    /// in: like Asciidoctor, `pass:[]` ends at the first `]`, whatever is before it
    pub(crate) fn closes_passthrough_at(&self) -> Option<usize> {
        let has_bracket = match self.token_type {
            TokenType::InlineAnchor
            | TokenType::AttributeLink
            | TokenType::LinkMacroWithAttributes
            | TokenType::InlinePassthrough => true,
            TokenType::CrossReference => self.lexeme.starts_with("xref:"),
            TokenType::InlineStyle => self.lexeme.starts_with("[#"),
            _ => false,
        };
        has_bracket.then(|| self.lexeme.find(']')).flatten()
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
            bracket.endcol = self.lexeme.rsplit('\n').next().map_or(1, str::len);
        }
        bracket.startcol = bracket.endcol;
        bracket
    }

    /// Splits a token in two, as text, before this byte of its lexeme
    pub(crate) fn split_text_at(&self, at: usize) -> (Token, Token) {
        let part = |from: usize, to: usize| {
            let mut part = self.clone();
            part.token_type = TokenType::Text;
            part.lexeme = self.lexeme[from..to].to_string();
            part.literal = Some(part.lexeme.clone());
            part.startcol = self.startcol + from;
            part.endcol = self.startcol + to.saturating_sub(1);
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
            part.startcol = self.startcol + from;
            part.endcol = (self.startcol + to).saturating_sub(1);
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

    /// Convince function to return the [`TokenType`] for matching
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

    pub(crate) fn is_inline(&self) -> bool {
        matches!(self.token_type(), |TokenType::Comment| TokenType::Text
            | TokenType::Emphasis
            | TokenType::Strong
            | TokenType::Monospace
            | TokenType::Mark
            | TokenType::NewLineChar
            | TokenType::UnconstrainedEmphasis
            | TokenType::UnconstrainedStrong
            | TokenType::UnconstrainedMonospace
            | TokenType::UnconstrainedMark
            | TokenType::CharRef
            | TokenType::InlineStyle
            | TokenType::Email
            | TokenType::InlineMacroClose)
    }

    /// Whether the token is markup in a verse, whose other tokens are text. (`pass:[]` isn't
    /// supported in one: it would end the verse's own text mode)
    pub(crate) fn is_markup_in_verse(&self) -> bool {
        self.is_inline()
            || matches!(
                self.token_type(),
                TokenType::Literal
                    | TokenType::UnconstrainedLiteral
                    | TokenType::Superscript
                    | TokenType::Subscript
                    | TokenType::LineContinuation
                    | TokenType::LinkMacro
                    | TokenType::LinkMacroWithAttributes
                    | TokenType::AttributeLink
                    | TokenType::Hyperlink
                    | TokenType::CrossReference
                    | TokenType::InlineAnchor
                    | TokenType::InlinePassthrough
                    | TokenType::FootnoteMacro
                    | TokenType::InlineImageMacro
                    | TokenType::AttributeReference
            )
    }

    /// Whether the token can be part of the document title, which takes any inline markup. (The
    /// lines below the title take less: markup there starts the body.)
    pub(crate) fn can_be_in_document_title(&self) -> bool {
        self.is_markup_in_verse()
            || matches!(
                self.token_type(),
                TokenType::PassthroughInlineMacro
                    | TokenType::OpenDoubleQuote
                    | TokenType::CloseDoubleQuote
                    | TokenType::OpenSingleQuote
                    | TokenType::CloseSingleQuote
            )
    }

    pub(crate) fn can_be_in_document_header(&self) -> bool {
        matches!(
            self.token_type(),
            TokenType::Heading1 | TokenType::Attribute | TokenType::AttributeReference
        ) || self.is_inline()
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
                // no spaces or newlines in the ID; the text after a comma (`<<id,the text>>`) can
                // have spaces
                let id = self.lexeme.split(',').next().unwrap_or_default();
                if id.contains(' ') || id == "<<" || self.lexeme.contains('\n') {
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
    Literal,
    Mark, // #text# or [.class]#text#

    Superscript, // ^super^
    Subscript,   // ~sub~

    // formatting tokens (inline markup)
    UnconstrainedStrong, // TK Handle bounded characters, e.g., **Some**thing -> <b>Some</b>thing
    UnconstrainedEmphasis, // same applies above
    UnconstrainedMonospace,
    UnconstrainedLiteral,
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
    InlinePassthrough, // all of it: +++<b>text</b>+++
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

    pub(crate) fn clears_newline_after(&self) -> bool {
        matches!(
            self,
            TokenType::ElementAttributes
                | TokenType::BlockAnchor
                // a term that ends its line: the description starts on the next
                | TokenType::DescriptionListMarker
                | TokenType::SidebarBlock
                | TokenType::OpenBlock
                | TokenType::QuoteVerseBlock
                | TokenType::ExampleBlock
                | TokenType::BlockContinuation
                // an admonition's label line (`[NOTE]`)
                | TokenType::NotePara
                | TokenType::TipPara
                | TokenType::ImportantPara
                | TokenType::CautionPara
                | TokenType::WarningPara
                // (only the closing delimiters of these get here: the newline after an opening
                // one is part of the block's text)
                | TokenType::SourceBlock
                | TokenType::LiteralBlock
                | TokenType::PassthroughBlock
        )
    }

    /// Tokens that start a block (or a block's attribute or title line) and so end a list item's
    /// text, and the list itself unless a `+` attached the block to the item. Inline tokens,
    /// list and description list markers, `+`, includes, attribute entries and comments don't.
    pub(crate) fn ends_list_item(&self) -> bool {
        matches!(
            self,
            TokenType::ElementAttributes
                | TokenType::BlockAnchor
                | TokenType::BlockLabel
                | TokenType::Heading1
                | TokenType::Heading2
                | TokenType::Heading3
                | TokenType::Heading4
                | TokenType::Heading5
                | TokenType::Heading6
                | TokenType::SidebarBlock
                | TokenType::OpenBlock
                | TokenType::ExampleBlock
                | TokenType::Table
                | TokenType::QuoteVerseBlock
                | TokenType::PassthroughBlock
                | TokenType::LiteralBlock
                | TokenType::SourceBlock
                | TokenType::CommentBlock
                | TokenType::BlockImageMacro
                | TokenType::TocMacro
                | TokenType::PageBreak
                | TokenType::ThematicBreak
                | TokenType::NotePara
                | TokenType::TipPara
                | TokenType::ImportantPara
                | TokenType::CautionPara
                | TokenType::WarningPara
        )
    }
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
