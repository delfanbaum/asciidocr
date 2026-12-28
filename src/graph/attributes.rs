//! The document's attributes (`:name: value`), and whether each is set, unset (`:name!:`), or was
//! never mentioned, which some have a default for.

use std::collections::{HashMap, HashSet};

/// The document's attributes, by name (in lowercase, as Asciidoctor keeps them)
#[derive(Debug, Clone, Default)]
pub(crate) struct Attributes {
    values: HashMap<String, String>,
    /// those that were set to nothing on purpose
    unset: HashSet<String>,
    /// those whose value was in a passthrough
    passthroughs: HashMap<String, Passthrough>,
}

/// How the text is output that was in the passthrough an attribute's value was given in
/// (`:name: pass:q[*text*]`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Passthrough {
    /// whether `<`, `>` and `&` are characters, not HTML
    pub(crate) is_escaped: bool,
    pub(crate) has_formatting: bool,
    /// whether the value has other attributes' values in it
    pub(crate) has_attributes: bool,
}

impl Passthrough {
    /// The passthrough that this value is, if all of it is one, and the text in it. As in
    /// Asciidoctor, the substitutions it doesn't ask for that come after attributes' values
    /// (replacements and macros) are made anyway, where the text refers to it
    pub(crate) fn of(value: &str) -> Option<(Self, &str)> {
        let (names, text) = value
            .strip_prefix("pass:")?
            .strip_suffix(']')?
            .split_once('[')?;
        let is_name = |c: char| c.is_ascii_lowercase() || c == '-';
        if !names.is_empty()
            && !names
                .split(',')
                .all(|name| name.starts_with(|c: char| c != '-') && name.chars().all(is_name))
        {
            return None;
        }
        let asks_for = |wanted: &[&str]| names.split(',').any(|name| wanted.contains(&name));
        let passthrough = Passthrough {
            is_escaped: asks_for(&[
                "c",
                "specialcharacters",
                "specialchars",
                "n",
                "normal",
                "v",
                "verbatim",
            ]),
            has_formatting: asks_for(&["q", "quotes", "n", "normal"]),
            has_attributes: asks_for(&["a", "attributes", "n", "normal"]),
        };
        Some((passthrough, text))
    }
}

impl Attributes {
    pub(crate) fn set(&mut self, name: &str, value: &str) {
        self.unset.remove(name);
        self.passthroughs.remove(name);
        self.values.insert(name.to_string(), value.to_string());
    }

    /// Sets an attribute to the text that was in a passthrough
    pub(crate) fn set_passthrough(&mut self, name: &str, value: &str, passthrough: Passthrough) {
        self.set(name, value);
        self.passthroughs.insert(name.to_string(), passthrough);
    }

    /// The passthrough that the attribute's value was in, if it was in one
    pub(crate) fn passthrough(&self, name: &str) -> Option<Passthrough> {
        self.passthroughs.get(name).copied()
    }

    pub(crate) fn unset(&mut self, name: &str) {
        self.values.remove(name);
        self.passthroughs.remove(name);
        self.unset.insert(name.to_string());
    }

    pub(crate) fn get(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub(crate) fn is_set(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// Whether the attribute was unset, not just never set
    pub(crate) fn is_unset(&self, name: &str) -> bool {
        self.unset.contains(name)
    }

    /// The attributes that are set
    pub(crate) fn values(&self) -> &HashMap<String, String> {
        &self.values
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[test]
    fn set_and_unset() {
        let mut attributes = Attributes::default();
        assert!(!attributes.is_set("a") && !attributes.is_unset("a"));
        attributes.set("a", "1");
        assert_eq!(attributes.get("a"), Some("1"));
        attributes.unset("a");
        assert!(!attributes.is_set("a") && attributes.is_unset("a"));
        assert!(attributes.values().is_empty());
        attributes.set("a", "");
        assert!(attributes.is_set("a") && !attributes.is_unset("a"));
    }

    /// Whether it is escaped, has formatting, and has attributes' values
    #[rstest]
    #[case::plain("pass:[<b>]", Some(((false, false, false), "<b>")))]
    #[case::short_names("pass:a,q[*x*]", Some(((false, true, true), "*x*")))]
    #[case::long_name("pass:specialchars[<]", Some(((true, false, false), "<")))]
    #[case::normal("pass:n[x]", Some(((true, true, true), "x")))]
    #[case::brackets("pass:[a[0]]", Some(((false, false, false), "a[0]")))]
    #[case::text_after("pass:[a] b", None)]
    #[case::text_before("a pass:[b]", None)]
    #[case::not_names("pass:A[b]", None)]
    fn passthroughs(#[case] value: &str, #[case] expected: Option<((bool, bool, bool), &str)>) {
        let found = Passthrough::of(value).map(|(passthrough, text)| {
            let Passthrough {
                is_escaped,
                has_formatting,
                has_attributes,
            } = passthrough;
            ((is_escaped, has_formatting, has_attributes), text)
        });
        assert_eq!(found, expected);
    }
}
