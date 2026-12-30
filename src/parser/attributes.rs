//! References to attributes (`{name}`): the values they stand for, wherever they are

use log::warn;
use once_cell::sync::Lazy;
use regex::{Captures, Regex};

use crate::graph::substitutions::built_in_attribute;

use crate::scanner::{Token, TokenType};

use super::Parser;

impl Parser {
    /// The value of an attribute: the document's own, or one that every document has. Like
    /// Asciidoctor, this doesn't mind the case the name is written in
    pub(super) fn attribute_value(&self, name: &str) -> Option<String> {
        let lowercase = name.to_lowercase();
        self.document_attributes
            .get(&lowercase)
            .or_else(|| built_in_attribute(&lowercase))
            .map(str::to_string)
    }

    /// This text (a link's target, say, or an attribute list) with the values of the attributes
    /// it refers to. References to attributes that aren't set stay, with a warning, and escaped
    /// ones (`\{name}`) lose their backslash
    pub(super) fn fill_in_attributes(&self, text: &str) -> String {
        self.fill_in(text, |name| {
            warn!("Line {}: Missing document attribute: {name}", self.line);
        })
    }

    /// Like [`fill_in_attributes`](Self::fill_in_attributes), but without a warning: in a
    /// comparison, an attribute that isn't set is nothing unusual
    pub(super) fn fill_in_attributes_that_are_set(&self, text: &str) -> String {
        self.fill_in(text, |_| {})
    }

    /// Fills in the attributes that are set, and reports the names of those that aren't
    fn fill_in(&self, text: &str, report_missing: impl Fn(&str)) -> String {
        static REFERENCE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\\?\{(\w[\w-]*)\}").unwrap());
        if !text.contains('{') {
            return text.to_string();
        }
        REFERENCE
            .replace_all(text, |found: &Captures| {
                if let Some(reference) = found[0].strip_prefix('\\') {
                    return reference.to_string();
                }
                self.attribute_value(&found[1]).unwrap_or_else(|| {
                    report_missing(&found[1]);
                    found[0].to_string()
                })
            })
            .into_owned()
    }

    /// Fills in the attributes in a macro's target and in attribute lists. A link's text (or a
    /// cross reference's) stays as it is, because it is parsed later, and so is the token for a
    /// link with attributes (see `parse_link_with_attributes`)
    pub(super) fn fill_in_token(&self, mut token: Token) -> Token {
        let end = match token.token_type() {
            TokenType::BlockImageMacro
            | TokenType::TocMacro
            | TokenType::InlineImageMacro
            | TokenType::Include
            | TokenType::LinkMacro
            | TokenType::Hyperlink
            | TokenType::BlockAnchor
            | TokenType::ElementAttributes
            | TokenType::InlineStyle => token.lexeme.len(),
            _ if token.is_admonition_label_line() => token.lexeme.len(),
            TokenType::CrossReference => {
                let is_macro = token.lexeme.starts_with("xref:");
                let end = token.lexeme.find(if is_macro { '[' } else { ',' });
                end.unwrap_or(token.lexeme.len())
            }
            // (the reference text is filled in when it is parsed)
            TokenType::InlineAnchor => token.anchor_id_end(),
            _ => return token,
        };
        if token.lexeme[..end].contains('{') {
            let (target, text) = token.lexeme.split_at(end);
            token.lexeme = self.fill_in_attributes(target) + text;
            if token.literal.is_some() {
                token.literal = Some(token.lexeme.clone());
            }
        }
        token
    }
}
