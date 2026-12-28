//! Telling which file a path names, on platforms that can't canonicalize one too
//!
//! WASI's standard library returns "unsupported" for [`fs::canonicalize`]. Includes are resolved
//! with it, and it is how the command-line tool knows not to write over its input, so there the
//! path is worked out from its text instead.

use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Component, Path, PathBuf},
};

/// [`fs::canonicalize`], or where that is unsupported, one spelling for the file at this path.
/// Either way it is an error if there is no such file.
///
/// The fallback knows nothing of links: two links to a file are two files to it, and a `..` after
/// a symbolic link to a directory is taken as written.
pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Err(e) if e.kind() == ErrorKind::Unsupported => {
            from_text(path, env::current_dir().ok().as_deref())
        }
        result => result,
    }
}

/// The path without its `.` and `..`, absolute (from `current`) if the file can be found that way
fn from_text(path: &Path, current: Option<&Path>) -> io::Result<PathBuf> {
    let relative = tidy(path);
    fs::metadata(&relative)?;
    // a WASI runtime may give access to a relative path and not to the absolute one
    Ok(current
        .map(|current| tidy(&current.join(&relative)))
        .filter(|absolute| fs::metadata(absolute).is_ok())
        .unwrap_or(relative))
}

/// Takes out `.` components, and applies `..` to the component before it
pub(crate) fn tidy(path: &Path) -> PathBuf {
    let mut tidied = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match tidied.components().next_back() {
                Some(Component::Normal(_)) => {
                    tidied.pop();
                }
                // the root is its own parent
                Some(Component::RootDir) => {}
                _ => tidied.push(component),
            },
            _ => tidied.push(component),
        }
    }
    if tidied.as_os_str().is_empty() {
        tidied.push(".");
    }
    tidied
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::current("./a.adoc", "a.adoc")]
    #[case::parent("a/../b.adoc", "b.adoc")]
    #[case::above_the_start("../a/./b.adoc", "../a/b.adoc")]
    #[case::twice_above("../../a", "../../a")]
    #[case::above_the_root("/../a", "/a")]
    #[case::nothing_left("a/..", ".")]
    fn test_tidy(#[case] path: &str, #[case] expected: &str) {
        assert_eq!(tidy(Path::new(path)), PathBuf::from(expected));
    }

    #[test]
    fn test_one_spelling_for_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.adoc");
        fs::write(&file, "").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        for spelling in ["./a.adoc", "sub/../a.adoc"] {
            let found = from_text(&dir.path().join(spelling), None).unwrap();
            assert_eq!(found, file);
        }
    }

    #[test]
    fn test_a_missing_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let error = from_text(&dir.path().join("none.adoc"), None).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn test_a_relative_path_is_made_absolute_only_if_it_is_there() {
        // tests run in the crate's directory
        let current = env::current_dir().unwrap();
        let found = from_text(Path::new("./Cargo.toml"), Some(&current)).unwrap();
        assert_eq!(found, current.join("Cargo.toml"));
        let elsewhere = current.join("no-such-directory");
        let found = from_text(Path::new("./Cargo.toml"), Some(&elsewhere)).unwrap();
        assert_eq!(found, PathBuf::from("Cargo.toml"));
    }
}
