//! Backslashes in front of markup, which make it text (`\*not bold*`, `\{name}`)
//!
//! Like in Asciidoctor, a backslash is only taken out if what follows it would be markup
//! otherwise: in `C:\dir` or `\*` alone, it is text. Unlike in Asciidoctor, one is enough for
//! doubled marks (`\**text**`), though two work as well.

use super::conditionals::is_escaped_directive;
use once_cell::sync::Lazy;
use regex::Regex;

use super::link_text::closing_bracket;
use super::{email_address_length, is_in_word};

/// What a backslash takes the meaning from. The lengths are in bytes
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Escape {
    /// how many backslashes there are
    pub(super) backslashes: usize,
    /// the length of what is text after them
    pub(super) length: usize,
    /// where the closing mark is, after the backslashes, and its length, as it is text too
    pub(super) close: Option<(usize, usize)>,
}

impl Escape {
    fn of(length: usize) -> Option<Self> {
        Some(Escape {
            backslashes: 1,
            length,
            close: None,
        })
    }

    fn of_marks(length: usize, close: usize) -> Option<Self> {
        Some(Escape {
            backslashes: 1,
            length,
            close: Some((close, length)),
        })
    }
}

/// The escape that starts with the backslash that `paragraph` (the rest of one) starts with, if it
/// is one, given what is before it
pub(super) fn escape(before: &str, paragraph: &str) -> Option<Escape> {
    let text = paragraph.strip_prefix('\\')?;
    // two backslashes before doubled marks
    if let Some(marks) = text.strip_prefix('\\') {
        return doubled_marks(marks).map(|escape| Escape {
            backslashes: 2,
            ..escape
        });
    }
    match text.chars().next()? {
        '*' | '_' | '`' | '#' | '+' | '^' | '~' => {
            if let Some(escape) = doubled_marks(text) {
                return (!is_in_doubled_marks(before, &text[..escape.length])).then_some(escape);
            }
            let end = single_mark_end(text)?;
            let mark = text.chars().next()?;
            (!is_in_marked_text(before, mark)).then(|| Escape::of_marks(1, end))?
        }
        '[' => style_length(text).and_then(Escape::of),
        '"' => Escape::of_marks(2, curly_quote_end(text)?),
        '\'' => match curly_quote_end(text) {
            Some(end) => Escape::of_marks(2, end),
            None => is_apostrophe(before, text).then(|| Escape::of(1))?,
        },
        '-' if text.starts_with("--") => is_dash(before, text).then(|| Escape::of(2))?,
        '.' | '(' | '-' | '=' | '<' => symbol_length(text).and_then(Escape::of),
        '&' => character_reference_length(text).and_then(Escape::of),
        'i' if text.starts_with("include::") => {
            is_include(before, text).then(|| Escape::of("include::".len()))?
        }
        _ => macro_start(text).or_else(|| {
            url_length(text)
                .or_else(|| email_address_length(text))
                .and_then(Escape::of)
        }),
    }
}

/// Whether an `include::` line starts here
pub(super) fn is_include(before: &str, text: &str) -> bool {
    let line = text.lines().next().unwrap_or_default().trim_end();
    (before.is_empty() || before.ends_with('\n'))
        && line.starts_with("include::")
        && line.contains('[')
        && line.ends_with(']')
}

/// Whether this line is an include or a conditional directive with a backslash before it, which
/// makes it text
pub(crate) fn is_escaped_line(line: &str) -> bool {
    is_escaped_directive(line)
        || line
            .strip_prefix('\\')
            .is_some_and(|line| is_include("", line))
}

/// Marks that also work inside words: `**`, or the three of a passthrough
fn doubled_marks(text: &str) -> Option<Escape> {
    ["+++", "**", "__", "``", "##", "++"]
        .into_iter()
        .find_map(|marks| {
            let inside = text.strip_prefix(marks)?;
            let length = inside.find(marks).filter(|length| *length > 0)?;
            Escape::of_marks(marks.len(), marks.len() + length)
        })
}

/// Where the mark is that closes the one this starts with: after text with no spaces just inside
/// the marks, and, unless it is one that marks text inside words, not before a letter or digit
fn single_mark_end(text: &str) -> Option<usize> {
    let mark = text.chars().next()?;
    let inside = &text[1..];
    if inside.starts_with(|c: char| c.is_whitespace() || c == mark) {
        return None;
    }
    inside
        .match_indices(mark)
        .find(|(at, _)| {
            !inside[..*at].ends_with(char::is_whitespace)
                && can_close_before(mark, inside[at + 1..].chars().next())
        })
        .map(|(at, _)| at + 1)
}

/// Whether `mark` can close a span with `after` next: unless it marks text inside words, not if
/// that is a letter or digit
fn can_close_before(mark: char, after: Option<char>) -> bool {
    match mark {
        '^' | '~' => true,
        '`' => !after.is_some_and(|c| is_in_word(c) || matches!(c, '"' | '\'' | '`')),
        _ => !after.is_some_and(is_in_word),
    }
}

/// Whether text marked with `mark` is open at the end of `before`. If it is, a closing mark after
/// the backslash closes that, and the backslash is only text (`*foo\*bar*`)
fn is_in_marked_text(before: &str, mark: char) -> bool {
    let paragraph = &before[before.rfind("\n\n").map_or(0, |end| end + 2)..];
    let mut opened = None;
    for (at, _) in paragraph.match_indices(mark) {
        let last = paragraph[..at].chars().next_back();
        let next = paragraph[at + 1..].chars().next();
        if let Some(start) = opened {
            if at > start + 1
                && !last.is_some_and(char::is_whitespace)
                && can_close_before(mark, next)
            {
                opened = None;
            }
        } else if !next.is_some_and(|c| c.is_whitespace() || c == mark)
            && (matches!(mark, '^' | '~')
                || !last.is_some_and(|c| is_in_word(c) || matches!(c, '\\' | ';' | ':' | '}')))
        {
            opened = Some(at);
        }
    }
    opened.is_some()
}

/// The same for doubled marks (`**foo\**bar**`)
fn is_in_doubled_marks(before: &str, marks: &str) -> bool {
    let paragraph = &before[before.rfind("\n\n").map_or(0, |end| end + 2)..];
    let count = paragraph
        .match_indices(marks)
        .filter(|(at, _)| {
            // (a list item's marker isn't one)
            let line = &paragraph[..*at];
            let starts_line = line.is_empty() || line.ends_with('\n');
            !(starts_line && paragraph[at + marks.len()..].starts_with(' '))
        })
        .count();
    count % 2 == 1
}

/// Where the marks are that close the curly quote this starts (``"`text`"``), if it does
fn curly_quote_end(text: &str) -> Option<usize> {
    let quote = text.chars().next()?;
    let inside = text[1..].strip_prefix('`')?;
    if inside.starts_with(char::is_whitespace) {
        return None;
    }
    inside
        .match_indices(&format!("`{quote}"))
        .find(|(at, marks)| {
            let last = inside[..*at].chars().next_back();
            let after = inside[at + marks.len()..].chars().next();
            last.is_some_and(|c| !c.is_whitespace()) && !after.is_some_and(is_in_word)
        })
        .map(|(at, _)| at + 2)
}

/// The length of a style (`[.role]`, `[#id]`) in front of marked text
pub(super) fn style_length(text: &str) -> Option<usize> {
    let inside = text
        .strip_prefix('[')
        .filter(|inside| inside.starts_with(['.', '#']))?;
    let end = inside.find([']', '\n'])?;
    let marked = inside[end..].strip_prefix(']')?;
    let is_marked = marked.starts_with(['*', '_', '`', '#', '+', '^', '~'])
        && (doubled_marks(marked).is_some() || single_mark_end(marked).is_some());
    is_marked.then_some(end + 2)
}

/// Whether the `'` that this starts with would be an apostrophe
fn is_apostrophe(before: &str, text: &str) -> bool {
    before.ends_with(char::is_alphanumeric) && text[1..].starts_with(char::is_alphabetic)
}

/// Whether the `--` that this starts with would be a dash: between words, or before a space
fn is_dash(before: &str, text: &str) -> bool {
    match text[2..].chars().next() {
        None | Some(' ' | '\n') => true,
        Some(after) => after.is_alphanumeric() && before.ends_with(is_in_word),
    }
}

/// The length of what stands for a symbol, or of the `<<` of a cross reference or a URL's `<`
fn symbol_length(text: &str) -> Option<usize> {
    static REFERENCE: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"^<<[^\s<>,]+(?:,[^\n]*?)?>>").unwrap());
    static BRACKETED_URL: Lazy<Regex> =
        Lazy::new(|| Regex::new(r"^<https?://[^\s\[\]<>]+>").unwrap());
    if REFERENCE.is_match(text) {
        return Some(2);
    }
    if let Some(url) = BRACKETED_URL.find(text) {
        return Some(url.len());
    }
    ["...", "(C)", "(R)", "(TM)", "->", "=>", "<-", "<="]
        .into_iter()
        .find(|symbol| text.starts_with(symbol))
        .map(str::len)
}

/// The length of a character reference (`&amp;`)
fn character_reference_length(text: &str) -> Option<usize> {
    static REFERENCE: Lazy<Regex> = Lazy::new(|| {
        Regex::new(r"^&(?:[a-zA-Z][a-zA-Z]+\d{0,2}|#\d{2,6}|#[xX][\da-fA-F]{2,5});").unwrap()
    });
    REFERENCE.find(text).map(|found| found.len())
}

/// An inline macro up to its text, and its `]`. (The text can have formatting)
fn macro_start(text: &str) -> Option<Escape> {
    static START: Lazy<Regex> = Lazy::new(|| {
        Regex::new(
            r"^(?:https?://[^\s\[\]<>]+|link:(?:[^\s:\[][^\s\[]*)?|mailto:[^\s:\[][^\s\[]*|xref:[\p{Alphabetic}\d_#/.:{][^\[\n]*|image:[^\s:\[][^\[\n]*|footnote:|pass:[a-z,-]*)\[",
        )
        .unwrap()
    });
    let length = START.find(text)?.len();
    let close = closing_bracket(&text[length..])?;
    Some(Escape {
        backslashes: 1,
        length,
        close: Some((length + close, 1)),
    })
}

/// The length of a bare URL
fn url_length(text: &str) -> Option<usize> {
    static URL: Lazy<Regex> = Lazy::new(|| Regex::new(r"^https?://[^\s\[\]<>]+").unwrap());
    let url = URL.find(text)?.as_str();
    let marks = [
        ',', '.', '?', '!', ')', '"', ':', ';', '*', '_', '`', '#', '/',
    ];
    // (what isn't part of a URL at its end can close the markup around it)
    let end = url.trim_end_matches(&marks[..marks.len() - 1]);
    (!end.trim_end_matches(marks).ends_with("http")).then_some(end.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    /// The text that is left without its backslashes, and without what the scanner reads later
    #[rstest]
    #[case::bold(r"\*x* y", Some("*"))]
    #[case::bold_in_a_word(r"\**x**y", Some("**"))]
    #[case::two_backslashes(r"\\**x**", Some("**"))]
    #[case::two_backslashes_before_one_mark(r"\\*x*", None)]
    #[case::closed_link(r"\link:x[y]", Some("link:x["))]
    #[case::unclosed(r"\*x", None)]
    #[case::closed_in_a_word(r"\*x*y", None)]
    #[case::space_inside(r"\* x*", None)]
    #[case::superscript(r"\^x^y", Some("^"))]
    #[case::style(r"\[.r]#x#", Some("[.r]"))]
    #[case::style_of_nothing(r"\[.r] x", None)]
    #[case::ellipsis(r"\...", Some("..."))]
    #[case::two_dots(r"\..", None)]
    #[case::quote("\\\"`x`\"", Some("\"`"))]
    #[case::url(r"\https://example.com/a_b_c.", Some("https://example.com/a_b_c"))]
    #[case::no_address(r"\https://", None)]
    #[case::link(r"\https://example.com[x]", Some("https://example.com["))]
    #[case::unclosed_link(r"\link:x[y", None)]
    #[case::reference(r"\<<a,b c>>", Some("<<"))]
    #[case::less_than(r"\<<", None)]
    #[case::email(r"\me@example.com", Some("me@example.com"))]
    #[case::character_reference(r"\&copy; x", Some("&copy;"))]
    #[case::ampersand(r"\& x", None)]
    #[case::include(r"\include::a[]", Some("include::"))]
    #[case::path(r"\dir\file", None)]
    #[case::end(r"\", None)]
    fn escapes(#[case] text: &str, #[case] expected: Option<&str>) {
        let found = escape("", text).map(|found| &text[found.backslashes..][..found.length]);
        assert_eq!(found, expected);
    }

    #[test]
    fn closing_marks() {
        assert_eq!(escape("", r"\*a *b* c").unwrap().close, Some((5, 1)));
        assert_eq!(escape("", r"\\**a** **b**").unwrap().close, Some((3, 2)));
        assert_eq!(escape("", r"\...").unwrap().close, None);
    }

    #[rstest]
    #[case::open("*foo", r"\*bar*", false)]
    #[case::closed("*a* ", r"\*b*", true)]
    #[case::another_kind("_a ", r"\*b* c_", true)]
    #[case::open_doubled("**a", r"\**b**", false)]
    #[case::closed_doubled("**a** ", r"\**b**", true)]
    #[case::list_item("** a ", r"\**b**", true)]
    #[case::another_paragraph("*a\n\n", r"\*b*", true)]
    #[case::never_opened("a* ", r"\*b*", true)]
    #[case::after_an_escape(r"\*a* ", r"\*b*", true)]
    #[case::between_letters("it", r"\'s", true)]
    #[case::after_a_space("a ", r"\'s", false)]
    #[case::dash_between_words("a", r"\--b", true)]
    #[case::option("a ", r"\--b", false)]
    #[case::spaced_dash("a ", r"\-- b", true)]
    fn escapes_that_go_by_what_is_before(
        #[case] before: &str,
        #[case] text: &str,
        #[case] expected: bool,
    ) {
        assert_eq!(escape(before, text).is_some(), expected);
    }
}
