//! What is in an attribute's value where the text refers to it (`{name}`)
//!
//! As in Asciidoctor, the value takes replacements (`(C)`, `--`) and macros (links, images,
//! footnotes), but no formatting. A value that is all in a passthrough is output as written
//! (`:name: pass:[<b>text</b>]`), or, with `pass:q[]`, has formatting too.

use crate::{
    errors::ParserError,
    graph::{
        asg::Asg,
        attributes::Passthrough,
        inlines::{Inline, InlineLiteral},
    },
    scanner::{Scanner, Token, TokenKind, TokenType},
};

use super::Parser;

/// Whether there could be a replacement or a macro in an attribute's value
fn has_markup(value: &str) -> bool {
    [
        "://",
        "@",
        "link:",
        "image:",
        "xref:",
        "<<",
        "[[",
        "anchor:",
        "footnote:[",
        "(C)",
        "(R)",
        "(TM)",
        "--",
        "...",
        "->",
        "=>",
        "<-",
        "<=",
        "'",
        "\\",
    ]
    .iter()
    .any(|markup| value.contains(markup))
}

/// Whether this is text because of a backslash before markup that isn't any in a value
fn is_escaped_formatting(token: &Token) -> bool {
    let formatting = [
        "*", "_", "`", "#", "+", "^", "~", "\"", "'`", "\\", "[.", "[#",
    ];
    token
        .lexeme
        .strip_prefix('\\')
        .is_some_and(|text| formatting.iter().any(|mark| text.starts_with(mark)))
}

impl Parser {
    /// Parses the value of the attribute that this token refers to, if there could be more than
    /// text in it. Returns whether there could
    pub(super) fn parse_value(
        &mut self,
        value: &str,
        passthrough: Option<Passthrough>,
        reference: &Token,
        asg: &mut Asg,
    ) -> Result<bool, ParserError> {
        if passthrough.is_none() && !has_markup(value) {
            return Ok(false);
        }
        let place = (reference.line, reference.startcol, reference.endcol);
        let outer_place = self.attribute_place;
        let place = outer_place.unwrap_or(place);
        self.attribute_place = Some(place);
        if passthrough.is_some_and(|passthrough| passthrough.has_formatting) {
            // apart from the text around it, whose marks can't close the value's
            let mut parser = Parser::new_no_target_resolution(self.origin_directory.clone());
            parser.document_attributes = self.document_attributes.clone();
            parser.resolve_targets = self.resolve_targets;
            parser.file_stack = self.file_stack.clone();
            parser.line = self.line;
            parser.attribute_place = Some(place);
            parser.parse_value_tokens(value, passthrough, self.in_link_text(), reference, asg)?;
            parser.close_all_inlines();
            for inline in parser.inline_stack {
                self.push_inline(inline);
            }
        } else {
            let in_link = self.in_link_text();
            self.parse_value_tokens(value, passthrough, in_link, reference, asg)?;
        }
        self.attribute_place = outer_place;
        Ok(true)
    }

    fn parse_value_tokens(
        &mut self,
        value: &str,
        passthrough: Option<Passthrough>,
        in_link: bool,
        reference: &Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let has_formatting = passthrough.is_some_and(|passthrough| passthrough.has_formatting);
        let is_raw = passthrough.is_some_and(|passthrough| !passthrough.is_escaped);
        // a `]` only closes a macro of the value's own
        let mut open_macros = 0;
        for result in Scanner::new_fragment(value) {
            let mut token = result.map_err(ParserError::Scanner)?;
            let token_type = token.token_type();
            match token_type {
                TokenType::Eof => continue,
                TokenType::CharRef | TokenType::InlineAnchor => {}
                TokenType::FootnoteMacro => open_macros += 1,
                TokenType::LinkMacro if !in_link => open_macros += 1,
                TokenType::InlineMacroClose if open_macros > 0 => open_macros -= 1,
                TokenType::LinkMacroWithAttributes
                | TokenType::Hyperlink
                | TokenType::Email
                | TokenType::InlineImageMacro
                | TokenType::CrossReference
                    if !in_link => {}
                _ if has_formatting
                    && matches!(
                        token_type.kind(),
                        TokenKind::Formatting | TokenKind::Script | TokenKind::CurlyQuote
                    ) => {}
                TokenType::Text if has_formatting || !is_escaped_formatting(&token) => {}
                _ => token.make_text(),
            }
            token.file_stack.clone_from(&reference.file_stack);
            if is_raw
                && token.token_type() == TokenType::Text
                && token.text().contains(['<', '>', '&'])
            {
                (token.line, token.startcol, token.endcol) =
                    self.attribute_place
                        .unwrap_or((token.line, token.startcol, token.endcol));
                self.push_inline(Inline::InlineLiteral(InlineLiteral::new_raw_from_token(
                    &token,
                )));
                continue;
            }
            self.token_into(token, asg)?;
        }
        Ok(())
    }
}
