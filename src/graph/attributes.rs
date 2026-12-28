//! The document's attributes (`:name: value`), and whether each is set, unset (`:name!:`), or was
//! never mentioned, which some have a default for.

use std::collections::{HashMap, HashSet};

/// The document's attributes, by name (in lowercase, as Asciidoctor keeps them)
#[derive(Debug, Clone, Default)]
pub(crate) struct Attributes {
    values: HashMap<String, String>,
    /// those that were set to nothing on purpose
    unset: HashSet<String>,
}

impl Attributes {
    pub(crate) fn set(&mut self, name: &str, value: &str) {
        self.unset.remove(name);
        self.values.insert(name.to_string(), value.to_string());
    }

    pub(crate) fn unset(&mut self, name: &str) {
        self.values.remove(name);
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
}
