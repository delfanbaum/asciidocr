//! Where things are in the source

use serde::Serialize;

/// A "location" pertaining to a given document object, usually the start or end of something
#[derive(Serialize, Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Location {
    /// The line, counting from 1
    pub line: usize, // 1-indexed
    /// The column, counting from 1. (In a document that was [built](super::build) rather than
    /// parsed, a section's or heading's is made up: its number in the document.)
    pub col: usize, // 1-indexed
    /// The files that were included to get here, outermost first; empty for the document itself
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub file: Vec<String>,
}

impl Default for Location {
    fn default() -> Self {
        Location {
            line: 1,
            col: 1,
            file: vec![],
        }
    }
}

impl Ord for Location {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if self.file.len() == other.file.len() {
            if self.line == other.line {
                self.col.cmp(&other.col)
            } else {
                self.line.cmp(&other.line)
            }
        } else {
            self.file.len().cmp(&other.file.len())
        }
    }
}

impl PartialOrd for Location {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Location {
    pub(crate) fn new(line: usize, col: usize, file: Vec<String>) -> Self {
        Location { line, col, file }
    }

    /// The column, counting from 1
    pub fn col(&self) -> usize {
        self.col
    }

    /// From the start of something to the end of what is `other`, which is its last part, or is in
    /// it. Within a file, that is from the first of the locations to the last; lines in different
    /// files can't be compared, but what is in `other` comes later
    pub(crate) fn reconcile(mut start: Vec<Location>, mut other: Vec<Location>) -> Vec<Location> {
        let mut all = start.iter().chain(&other);
        let first = all.next();
        let in_one_file =
            all.all(|location| Some(&location.file) == first.map(|first| &first.file));
        if other.is_empty() {
            return start;
        }
        if start.is_empty() || in_one_file {
            start.extend(other);
            start.sort();
            if start.len() > 1 {
                // remove the middle
                start.drain(1..start.len() - 1);
            }
            return start;
        }
        start.truncate(1);
        start.extend(other.pop());
        start
    }

    /// Whether these are the start and end of a delimited block that has its closing delimiter
    pub(crate) fn are_of_closed_block(locations: &[Location]) -> bool {
        matches!(locations, [start, .., end] if start.file == end.file && start.line < end.line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_locations() {
        let start = vec![Location::new(1, 1, vec![]), Location::new(2, 4, vec![])];
        let other = vec![Location::new(1, 1, vec![]), Location::new(4, 5, vec![])];
        assert_eq!(
            vec![Location::new(1, 1, vec![]), Location::new(4, 5, vec![])],
            Location::reconcile(start, other)
        )
    }

    #[test]
    /// Ensure that any included files are ordered after non-included files even if their lines
    /// and cols are the same
    fn reconcile_locations_files() {
        let included = "foo.txt".to_string();
        let start = vec![Location::new(1, 1, vec![]), Location::new(2, 4, vec![])];
        let other = vec![
            Location::new(1, 1, vec![included.clone()]),
            Location::new(4, 5, vec![included.clone()]),
        ];
        assert_eq!(
            vec![
                Location::new(1, 1, vec![]),
                Location::new(4, 5, vec![included])
            ],
            Location::reconcile(start, other)
        )
    }

    /// What an included file starts can end in the file that includes it, on a line with any number
    #[test]
    fn reconcile_locations_after_an_include() {
        let file = vec!["foo.adoc".to_string()];
        let start = vec![
            Location::new(9, 1, file.clone()),
            Location::new(11, 32, file.clone()),
        ];
        let other = vec![Location::new(6, 1, vec![]), Location::new(6, 54, vec![])];
        assert_eq!(
            vec![Location::new(9, 1, file), Location::new(6, 54, vec![])],
            Location::reconcile(start, other)
        )
    }
}
