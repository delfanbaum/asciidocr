//! References to attributes (`{name}`): the values they stand for, wherever they are

use log::warn;
use once_cell::sync::Lazy;
use regex::{Captures, Regex};

use crate::graph::substitutions::built_in_attribute;

use super::Parser;

impl Parser {
    /// The value of an attribute: the document's own, or one that every document has. Like
    /// Asciidoctor, this doesn't mind the case the name is written in
    pub(super) fn attribute_value(&self, name: &str) -> Option<String> {
        let lowercase = name.to_lowercase();
        self.document_attributes
            .get(&lowercase)
            .cloned()
            .or_else(|| built_in_attribute(&lowercase).map(str::to_string))
    }

    /// This text (a link's target, say, or an attribute list) with the values of the attributes
    /// it refers to. References to attributes that aren't set stay, with a warning, and so do
    /// escaped ones (`\{name}`)
    pub(super) fn fill_in_attributes(&self, text: &str) -> String {
        static REFERENCE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\\?\{(\w[\w-]*)\}").unwrap());
        if !text.contains('{') {
            return text.to_string();
        }
        REFERENCE
            .replace_all(text, |found: &Captures| {
                if found[0].starts_with('\\') {
                    return found[0].to_string();
                }
                self.attribute_value(&found[1]).unwrap_or_else(|| {
                    warn!("Missing document attribute: {}", &found[1]);
                    found[0].to_string()
                })
            })
            .into_owned()
    }
}
