//! Cross references to other documents (`xref:other.adoc#id[text]`, `<<other.adoc#id>>`)
//!
//! The target of one has a `#` in it, after the document's path. The target of any other cross
//! reference is only an ID, which can't have one. A document that this one includes is part of it,
//! so references to it are to this document.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use crate::paths::tidy;

/// The target of a cross reference, as in the graph, given what the author wrote
pub(crate) fn xref_target(written: &str, is_macro: bool) -> String {
    if let Some(id) = written.strip_prefix('#') {
        return id.to_string();
    }
    // `xref:other.adoc[]` is a document, while `<<other.adoc>>` is an ID (as in Asciidoctor)
    if is_macro && !written.contains('#') && Path::new(written).extension().is_some() {
        return format!("{written}#");
    }
    written.to_string()
}

/// Whether what is before the comma in `<<...>>` can be a target: an ID, or a title, which can have
/// spaces in it but not at its start
pub(crate) fn can_be_target(written: &str) -> bool {
    !written.contains(char::is_whitespace)
        || written.starts_with(|c: char| c.is_alphanumeric() || "_#/.:{*`".contains(c))
}

/// The title that a target could be. (One with a period in it can look like a file's name, which
/// [`xref_target`] adds a `#` to)
pub(crate) fn title_target(target: &str) -> &str {
    target
        .strip_suffix('#')
        .filter(|title| Path::new(title).extension().is_some())
        .unwrap_or(target)
}

/// Whether a target that isn't an ID could be a title (like Asciidoctor, `<<one>>` isn't)
pub(crate) fn could_be_title(target: &str) -> bool {
    target.contains(|c: char| c == ' ' || c.is_uppercase())
}

/// The path and the ID (which may be empty) in a target that is in another document
pub(crate) fn other_document(target: &str) -> Option<(&str, &str)> {
    target.split_once('#').filter(|(path, _)| !path.is_empty())
}

/// Where a document is once it is converted to a file with this extension. Files that aren't
/// AsciiDoc stay as they are
pub(crate) fn converted_path(path: &str, extension: &str) -> String {
    let source = without_extension(path);
    if source.len() < path.len() || Path::new(path).extension().is_none() {
        format!("{source}.{extension}")
    } else {
        path.to_string()
    }
}

/// The path without an AsciiDoc file's extension
fn without_extension(path: &str) -> &str {
    [".adoc", ".asciidoc", ".asc", ".ad", ".txt"]
        .iter()
        .find_map(|extension| path.strip_suffix(extension))
        .unwrap_or(path)
}

/// The documents that are part of this one: itself, and the ones it includes
#[derive(Debug, Default)]
pub(crate) struct Documents {
    /// Their paths from the main document's directory, without extensions
    paths: HashSet<PathBuf>,
}

impl Documents {
    pub(crate) fn add(&mut self, path: &Path) {
        if let Some(path) = path.to_str() {
            self.paths.insert(tidy(Path::new(without_extension(path))));
        }
    }

    /// Whether a path, written in a file in this directory, is one of them. Asciidoctor only takes
    /// paths from the main document's directory; ones from the file's own work too, as they do
    /// when it is converted by itself
    pub(crate) fn contains(&self, path: &str, directory: &Path) -> bool {
        let path = Path::new(without_extension(path));
        self.paths.contains(&tidy(path)) || self.paths.contains(&tidy(&directory.join(path)))
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::id("a", false, "a")]
    #[case::hash("#a", true, "a")]
    #[case::document("b.adoc#a", false, "b.adoc#a")]
    #[case::macro_document("b.adoc", true, "b.adoc#")]
    #[case::macro_id("a", true, "a")]
    #[case::id_with_a_dot("b.adoc", false, "b.adoc")]
    fn test_xref_target(#[case] written: &str, #[case] is_macro: bool, #[case] expected: &str) {
        assert_eq!(xref_target(written, is_macro), expected);
    }

    #[rstest]
    #[case::title("Using C#", "Using C#")]
    #[case::title_with_a_period("Version 1.0 notes#", "Version 1.0 notes")]
    fn test_title_target(#[case] target: &str, #[case] expected: &str) {
        assert_eq!(title_target(target), expected);
    }

    #[rstest]
    #[case::title("Section title", true)]
    #[case::formatted_title("*Section* title", true)]
    #[case::starts_with_a_space(" b ", false)]
    #[case::arrow("-b c", false)]
    fn test_can_be_target(#[case] written: &str, #[case] expected: bool) {
        assert_eq!(can_be_target(written), expected);
    }

    #[rstest]
    #[case::asciidoc("a.adoc", "a.html")]
    #[case::directory("../b.c/a.asciidoc", "../b.c/a.html")]
    #[case::no_extension("b.c/a", "b.c/a.html")]
    #[case::another_kind("a.pdf", "a.pdf")]
    fn test_converted_path(#[case] path: &str, #[case] expected: &str) {
        assert_eq!(converted_path(path, "html"), expected);
    }

    #[rstest]
    #[case::itself("main.adoc", "", true)]
    #[case::no_extension("ch/two", "", true)]
    #[case::from_the_main_directory("ch/two.adoc", "ch", true)]
    #[case::from_its_own_directory("two.adoc", "ch", true)]
    #[case::up("../main.adoc", "ch", true)]
    #[case::not_included("three.adoc", "ch", false)]
    #[case::elsewhere("two.adoc", "", false)]
    fn test_documents(#[case] path: &str, #[case] directory: &str, #[case] expected: bool) {
        let mut documents = Documents::default();
        documents.add(Path::new("main.adoc"));
        documents.add(Path::new("./ch/two.adoc"));
        assert_eq!(documents.contains(path, Path::new(directory)), expected);
    }
}
