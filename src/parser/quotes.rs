//! Verses, verbatim text and quotes written without delimiters: a paragraph under `[verse]`,
//! `[source]`, `[listing]`, `[literal]` or `[pass]`, one that is indented (which is literal text),
//! and a quoted paragraph (`"text"`, then `-- Author, Title`). A paragraph under `[quote]` needs no more than
//! to be wrapped in a quote when it is complete.

use crate::errors::ParserError;
use crate::graph::{
    asg::Asg,
    blocks::{Block, LeafBlock, LeafBlockForm, LeafBlockName, ParentBlock, ParentBlockName},
    inlines::{Inline, InlineLiteralName},
    metadata::ElementMetadata,
    substitutions::decode_references,
};
use crate::scanner::{Token, TokenKind, TokenType, includes_asciidoc};

use super::Parser;
use super::blocks::text_mode;

impl Parser {
    /// Called with each token, before it is parsed: opens a verse (or verbatim) paragraph at the
    /// first line of text under `[verse]` (or `[source]`, `[pass]`, ...), and closes it at a blank
    /// line, or at a line that starts another block, which in a listing or a literal paragraph
    /// is only a `+`. In between, its lines are text, as in the delimited block. An indented
    /// paragraph is literal text without a style.
    pub(super) fn open_or_close_text_paragraph(
        &mut self,
        token: &Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let token_type = token.token_type();
        if self.in_text_paragraph {
            let in_list = self
                .lists
                .get(self.block_stack.len().saturating_sub(1))
                .is_some();
            let is_indented = matches!(
                self.block_stack.last(),
                Some(Block::LeafBlock(leaf)) if leaf.is_indented()
            );
            let is_verbatim = !is_indented
                && matches!(
                    self.open_parse_after_as_text_type,
                    Some(TokenType::SourceBlock | TokenType::LiteralBlock)
                );
            let ends = match token_type {
                TokenType::NewLineChar => self.last_token_type == TokenType::NewLineChar,
                // (the end of an included file isn't the end of the document)
                TokenType::Eof => self.active_includes.is_empty(),
                _ if is_verbatim => token_type == TokenType::BlockContinuation,
                TokenType::BlockContinuation if is_indented => true,
                TokenType::UnorderedListItem
                | TokenType::OrderedListItem
                | TokenType::BlockContinuation => in_list,
                _ if token.is_admonition_label_line() => is_indented,
                TokenType::BlockAnchor | TokenType::ElementAttributes => true,
                token_type => token_type.kind() == TokenKind::Delimiter,
            };
            if ends {
                self.close_text_paragraph(asg)?;
            }
        } else if let Some(name) = self.starts_text_paragraph(token) {
            self.open_text_paragraph(name, LeafBlockForm::Paragraph, token)?;
        } else if self.starts_literal_paragraph(token) {
            // in a list, it belongs to the current item, without a `+`
            if let Some(scope) = self.lists.active(self.block_stack.len()) {
                scope.attach_next = true;
                scope.after_blank = false;
            }
            self.open_text_paragraph(LeafBlockName::Literal, LeafBlockForm::Indented, token)?;
        }
        Ok(())
    }

    /// Whether this is the first line of a paragraph, and indented. (It isn't literal text if it is
    /// a list item's text, or a term's, or if a style says what it is)
    fn starts_literal_paragraph(&self, token: &Token) -> bool {
        const STYLES: [&str; 8] = [
            "quote",
            "sidebar",
            "example",
            "abstract",
            "partintro",
            "normal",
            "comment",
            "stem",
        ];
        token.is_indented
            && self.open_parse_after_as_text_type.is_none()
            && self.pending_admonition.is_none()
            && !self.block_title_open
            && !self.section_title_open
            && !self.in_open_table()
            && self.inline_stack.is_empty()
            && self
                .lists
                .get(self.block_stack.len())
                .is_none_or(|scope| scope.after_blank || scope.attach_next)
            && !self
                .metadata
                .as_ref()
                .and_then(ElementMetadata::style)
                .is_some_and(|style| STYLES.contains(&style))
    }

    pub(super) fn starts_text_paragraph(&self, token: &Token) -> Option<LeafBlockName> {
        let name = match self.metadata.as_ref()?.style()? {
            "verse" => LeafBlockName::Verse,
            "pass" => LeafBlockName::Pass,
            "source" | "listing" => LeafBlockName::Listing,
            "literal" => LeafBlockName::Literal,
            _ => return None,
        };
        let is_verbatim = matches!(name, LeafBlockName::Listing | LeafBlockName::Literal);
        let starts = self.open_parse_after_as_text_type.is_none()
            && !self.block_title_open
            && (token.token_type().starts_styled_paragraph()
                // (a poem can start with a `+` line, unless a list could take it)
                || name == LeafBlockName::Verse
                    && token.token_type() == TokenType::BlockContinuation
                    && self.lists.get(self.block_stack.len()).is_none()
                || is_verbatim
                    && token.token_type() == TokenType::Include
                    && !includes_asciidoc(&token.lexeme))
            && !(is_verbatim
                && (token.token_type().kind() == TokenKind::Heading
                    || token.is_admonition_label_line()
                    || self.in_open_table()));
        starts.then_some(name)
    }

    fn open_text_paragraph(
        &mut self,
        name: LeafBlockName,
        form: LeafBlockForm,
        token: &Token,
    ) -> Result<(), ParserError> {
        self.drop_admonition_label();
        let text_mode = text_mode(&name);
        if name == LeafBlockName::Listing {
            self.apply_listing_attributes();
        }
        let mut paragraph = LeafBlock::new(name, form, None, token.locations(), vec![]);
        if let Some(title) = self.block_title.take() {
            paragraph.title = title;
        }
        // (a list item the paragraph is attached to takes no more text)
        self.add_inlines_to_block_stack()?;
        self.dangling_newline = None;
        self.push_block_to_stack(Block::LeafBlock(paragraph))?;
        self.open_parse_after_as_text_type = Some(text_mode);
        self.in_text_paragraph = true;
        self.force_new_block = false;
        Ok(())
    }

    fn close_text_paragraph(&mut self, asg: &mut Asg) -> Result<(), ParserError> {
        self.force_new_block = false;
        self.add_inlines_to_block_stack()?;
        self.in_text_paragraph = false;
        self.open_parse_after_as_text_type = None;
        self.dangling_newline = None;
        match self.block_stack.pop() {
            Some(mut paragraph) => {
                // (a verse's last newline isn't in its text)
                if let Block::LeafBlock(leaf) = &mut paragraph
                    && leaf.name != LeafBlockName::Verse
                    && let Some(Inline::InlineLiteral(last)) = leaf.inlines_mut().last_mut()
                {
                    // (text from a file ends with a newline of its own)
                    while last.value().ends_with('\n') {
                        last.remove_from_end(1);
                    }
                }
                if let Block::LeafBlock(leaf) = &mut paragraph
                    && leaf.is_indented()
                {
                    leaf.remove_indentation();
                }
                self.complete_block(paragraph, asg)
            }
            None => Err(ParserError::BlockStack(self.line)),
        }
    }
}

/// An empty quote (or sidebar, etc.) written without delimiters, to hold a paragraph
pub(super) fn undelimited_parent(
    name: ParentBlockName,
    metadata: Option<ElementMetadata>,
) -> ParentBlock {
    let mut parent = ParentBlock::new(name, None, "".to_string(), vec![], vec![]);
    parent.metadata = metadata;
    parent
}

/// Takes the quotation marks and the attribution line off a quoted paragraph, as Asciidoctor
/// reads one: the first line starts with `"`, the line before the last ends with `"`, and the
/// last is `-- ` and who said it, optionally followed by a comma and where. Returns the
/// attribution and citation; any other paragraph is left as it is.
pub(super) fn take_quoted_paragraph_attribution(
    inlines: &mut Vec<Inline>,
) -> Option<(String, Option<String>)> {
    // the em dash that starts the last line
    let dash = inlines.iter().rposition(|inline| {
        matches!(inline, Inline::InlineLiteral(literal)
            if matches!(literal.name, InlineLiteralName::Charref) && literal.value() == "&#8212;")
    })?;
    let attribution = text_of(&inlines[dash + 1..]);
    let attribution = attribution.strip_prefix(' ')?.trim();
    if attribution.is_empty() || attribution.contains('\n') {
        return None;
    }
    let quoted = text_of(&inlines[..dash]);
    let quoted = quoted.strip_suffix('\n')?;
    if quoted.len() < 2 || !quoted.starts_with('"') || !quoted.ends_with('"') {
        return None;
    }
    // both marks must be plain text, not part of any formatting
    if !matches!(inlines.first(), Some(Inline::InlineLiteral(_)))
        || !matches!(
            inlines.get(dash.checked_sub(1)?),
            Some(Inline::InlineLiteral(_))
        )
    {
        return None;
    }
    let (attribution, citation) = match attribution.split_once(", ") {
        Some((attribution, citation)) => (attribution, Some(citation.trim())),
        None => (attribution, None),
    };
    let result = (
        decode_references(attribution),
        citation.map(decode_references),
    );

    inlines.truncate(dash);
    // the closing mark and the newline after it (which may be in separate literals)
    let mut remaining = 2;
    while remaining > 0 {
        let Some(Inline::InlineLiteral(last)) = inlines.last_mut() else {
            break;
        };
        remaining -= last.remove_from_end(remaining);
        if last.value().is_empty() {
            inlines.pop();
        }
    }
    if let Some(Inline::InlineLiteral(first)) = inlines.first_mut() {
        first.remove_first_character();
        if first.value().is_empty() {
            inlines.remove(0);
        }
    }
    Some(result)
}

fn text_of(inlines: &[Inline]) -> String {
    inlines
        .iter()
        .map(Inline::extract_values_to_string)
        .collect()
}
