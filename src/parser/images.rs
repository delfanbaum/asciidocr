//! Where images are: their targets, from the directory that `:imagesdir:` names

use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;

use crate::{errors::ParserError, paths};

use super::Parser;

impl Parser {
    /// An image's target, from the images directory (as it is here: the document can change it),
    /// if there is one. Like Asciidoctor, a missing image is a problem to report, not a reason to
    /// stop: it is still rendered with this target
    pub(super) fn image_target(&self, line: usize, target: String) -> String {
        let directory = self.attribute_value("imagesdir").unwrap_or_default();
        let target = if directory.is_empty() {
            target
        } else {
            in_images_directory(&directory, &target)
        };
        if is_url(&target) || !self.resolve_targets {
            return target;
        }
        let found = if directory.is_empty() {
            self.check_target(line, &target)
        } else {
            // the images directory is the document's, also for an included file's images
            paths::canonicalize(&self.origin_directory.join(&target))
                .map(|_| ())
                .map_err(|_| ParserError::TargetResolution(line, target.clone()))
        };
        if let Err(e) = found {
            warn!("{e}");
        }
        target
    }
}

/// Whether this is a URL (`https://...`, `data:...`), and not a path. (One letter and a colon is a
/// drive)
fn is_url(target: &str) -> bool {
    static SCHEME: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"^\p{Alphabetic}[\p{Alphabetic}\d.+\-]+:").unwrap());
    SCHEME.is_match(target)
}

/// An image's path (or URL) from the images directory. URLs and absolute paths stay as they are.
/// As in Asciidoctor, `..` takes out the directory before it
fn in_images_directory(directory: &str, target: &str) -> String {
    let is_absolute = target.starts_with('/') || std::path::Path::new(target).is_absolute();
    if is_absolute || is_url(target) {
        return target.to_string();
    }
    // what `..` can't go above
    let root_length = match directory.find("://") {
        Some(scheme) if is_url(directory) => scheme + 3,
        _ if directory.starts_with("./") || directory == "." => 1,
        _ if directory.starts_with('/') => 1,
        _ => 0,
    };
    let (root, directory) = directory.split_at(root_length);
    let mut parts: Vec<&str> = vec![];
    for part in directory.split('/').chain(target.split('/')) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            // there is nothing above the root
            ".." if root_length > 0 && root != "." => {}
            _ => parts.push(part),
        }
    }
    let separator = if root == "." { "/" } else { "" };
    format!("{root}{separator}{}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    /// (What Asciidoctor makes of these)
    #[rstest]
    #[case::directory("img", "a.png", "img/a.png")]
    #[case::trailing_slash("img/", "a.png", "img/a.png")]
    #[case::subdirectory("img", "sub/a.png", "img/sub/a.png")]
    #[case::current("./img", "./b/../a.png", "./img/a.png")]
    #[case::only_current(".", "a.png", "./a.png")]
    #[case::up("img", "../a.png", "a.png")]
    #[case::above("../img", "../../a.png", "../../a.png")]
    #[case::absolute_directory("/img", "a.png", "/img/a.png")]
    #[case::above_the_root("/img", "../../a.png", "/a.png")]
    #[case::absolute_target("img", "/a.png", "/a.png")]
    #[case::url_directory("https://e.org/img/", "../b/a.png", "https://e.org/b/a.png")]
    #[case::absolute_target_of_url("https://e.org/img", "/a.png", "/a.png")]
    #[case::url_target("img", "https://e.org/a.png", "https://e.org/a.png")]
    #[case::data("img", "data:image/png;base64,AA/A", "data:image/png;base64,AA/A")]
    #[case::drive(r"C:\img", "a.png", r"C:\img/a.png")]
    #[case::spaces("my images", "a b.png", "my images/a b.png")]
    fn test_in_images_directory(
        #[case] directory: &str,
        #[case] target: &str,
        #[case] expected: &str,
    ) {
        assert_eq!(in_images_directory(directory, target), expected);
    }
}
