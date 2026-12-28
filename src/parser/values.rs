//! What is in an attribute's value where the text refers to it (`{name}`), and in a passthrough
//! with substitutions (`pass:q[]`)
//!
//! As in Asciidoctor, the value takes replacements (`(C)`, `--`) and macros (links, images,
//! footnotes), but no formatting. A value that is all in a passthrough is output as written
//! (`:name: pass:[<b>text</b>]`), or, with `pass:q[]`, has formatting too.

use crate::{
    errors::ParserError,
    graph::{
        asg::Asg,
        inlines::{Inline, InlineLiteral},
        passthrough::Passthrough,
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

/// Whether this is text because of a backslash before markup that isn't any here, so the backslash
/// is text too
fn is_escaped_for_nothing(token: &Token, how: Passthrough) -> bool {
    let Some(text) = token.lexeme.strip_prefix('\\') else {
        return false;
    };
    let starts_with = |markup: &[&str]| markup.iter().any(|mark| text.starts_with(mark));
    if starts_with(&[
        "*", "_", "`", "#", "+", "^", "~", "\"", "'`", "\\", "[.", "[#",
    ]) {
        !how.has_formatting
    } else if text.starts_with('{') {
        !how.has_attributes
    } else if starts_with(&["(", ".", "-", "=", "<-", "<=", "'", "&"]) {
        !how.has_replacements
    } else {
        !how.has_macros
    }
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
        let how = passthrough.unwrap_or(Passthrough::plain_value());
        // (the values in a value were filled in when it was set)
        let how = Passthrough {
            has_attributes: false,
            ..how
        };
        let place = (reference.line, reference.startcol, reference.endcol);
        let outer_place = self.attribute_place;
        self.attribute_place = outer_place.or(Some(place));
        if how.has_formatting {
            self.parse_apart_from_text(value, how, reference, 0, asg)?;
        } else {
            let in_link = self.in_link_text();
            self.parse_substituted(value, how, in_link, reference, 0, asg)?;
        }
        self.attribute_place = outer_place;
        Ok(true)
    }

    /// Parses a passthrough with substitutions (`pass:q[*text*]`)
    pub(super) fn parse_pass_macro(
        &mut self,
        token: &Token,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let macro_text = token.lexeme.strip_prefix("pass:");
        let parts = macro_text
            .and_then(|rest| rest.strip_suffix(']'))
            .and_then(|rest| rest.split_once('['));
        let Some((names, text)) = parts else {
            return self.parse_text(token.clone());
        };
        let Some(how) = Passthrough::from_names(names) else {
            return self.parse_text(token.clone());
        };
        let text = text.replace("\\]", "]");
        if !how.has_attributes_first {
            let before = "pass:[".len() + names.len();
            return self.parse_apart_from_text(&text, how, token, before, asg);
        }
        let how = Passthrough {
            has_attributes: false,
            ..how
        };
        // where things are in text with values in it says nothing about the document
        let outer_place = self.attribute_place;
        let place = (token.line, token.startcol, token.endcol);
        self.attribute_place = outer_place.or(Some(place));
        let text = self.fill_in_attributes(&text);
        self.parse_apart_from_text(&text, how, token, 0, asg)?;
        self.attribute_place = outer_place;
        Ok(())
    }

    /// Parses text apart from the text around it, whose marks can't close the ones in this
    fn parse_apart_from_text(
        &mut self,
        text: &str,
        how: Passthrough,
        source: &Token,
        before: usize,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let mut parser = Parser::new_no_target_resolution(self.origin_directory.clone());
        parser.document_attributes = self.document_attributes.clone();
        parser.resolve_targets = self.resolve_targets;
        parser.file_stack = self.file_stack.clone();
        parser.line = self.line;
        parser.attribute_place = self.attribute_place;
        parser.parse_substituted(text, how, self.in_link_text(), source, before, asg)?;
        parser.close_all_inlines();
        for inline in parser.inline_stack {
            self.push_inline(inline);
        }
        Ok(())
    }

    /// Parses text that only some substitutions apply to. It is from this token, `before` bytes
    /// after its start
    fn parse_substituted(
        &mut self,
        text: &str,
        how: Passthrough,
        in_link: bool,
        source: &Token,
        before: usize,
        asg: &mut Asg,
    ) -> Result<(), ParserError> {
        let has_macros = how.has_macros;
        // a `]` only closes a macro of the text's own
        let mut open_macros = 0;
        for result in Scanner::new_fragment(text) {
            let mut token = result.map_err(ParserError::Scanner)?;
            let token_type = token.token_type();
            match token_type.kind() {
                TokenKind::Eof => continue,
                TokenKind::NewLine => {}
                TokenKind::LineBreak if how.has_line_breaks => {}
                TokenKind::Formatting | TokenKind::Script | TokenKind::CurlyQuote
                    if how.has_formatting => {}
                TokenKind::AttributeReference if how.has_attributes => {}
                TokenKind::CharRef if how.has_replacements => {}
                TokenKind::CharRef if token.lexeme.starts_with('&') => {
                    // (in text, `&copy;` would be the character)
                    if how.is_escaped {
                        let name = token.lexeme[1..].to_string();
                        token.make_text();
                        token.literal = Some(format!("&amp;{name}"));
                    }
                }
                TokenKind::MacroClose if open_macros > 0 => open_macros -= 1,
                TokenKind::InlineMacro if has_macros => match token_type {
                    TokenType::InlineAnchor => {}
                    TokenType::FootnoteMacro => open_macros += 1,
                    TokenType::InlinePassthrough => token.make_text(),
                    _ if in_link => token.make_text(),
                    TokenType::LinkMacro => open_macros += 1,
                    TokenType::AttributeLink if !how.has_attributes => token.make_text(),
                    _ => {}
                },
                TokenKind::Text if !is_escaped_for_nothing(&token, how) => {}
                _ => token.make_text(),
            }
            token.file_stack.clone_from(&source.file_stack);
            if token.line == 1 {
                let before = source.startcol - 1 + before;
                token.startcol += before;
                token.endcol += before;
            }
            token.line += source.line - 1;
            if !how.is_escaped
                && token.token_type() == TokenType::Text
                && token.text().contains(['<', '>', '&'])
            {
                if let Some((line, startcol, endcol)) = self.attribute_place {
                    (token.line, token.startcol, token.endcol) = (line, startcol, endcol);
                }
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
