//! What is between the brackets of a link: its text, and any attributes after it
//! (`https://example.com[the text,role=big]`)
//!
//! Like Asciidoctor, a `=` makes it a list of attributes, whose first is the text (in quotes, if
//! it has a comma or a `=` of its own), and a `^` at the end of the text opens the link in a new
//! window.

/// The characters of `text`, and where they are, outside any passthrough (`+++<b>+++`), macro or
/// styled text inside it (`image:a.png[alt]`), whose brackets are its own. An escaped bracket
/// (`\]`) is left out too
fn outside_macros(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut depth = 0usize;
    let mut before = '\0';
    let mut passthrough_end = 0;
    // whether the characters since the last space or bracket could be a macro's name and target
    let mut in_macro_name = false;
    text.char_indices().filter(move |(at, character)| {
        if *at < passthrough_end {
            return false;
        }
        if let Some(inside) = text[*at..].strip_prefix("+++")
            && let Some(length) = inside.find("+++")
        {
            passthrough_end = at + length + 6;
            return false;
        }
        let escaped = before == '\\' && *character == ']';
        before = *character;
        if escaped {
            return false;
        }
        match character {
            '[' => {
                let opens = depth > 0 || in_macro_name || text[at + 1..].starts_with(['.', '#']);
                in_macro_name = false;
                if opens {
                    depth += 1;
                    return false;
                }
            }
            ']' if depth > 0 => {
                depth -= 1;
                return false;
            }
            ':' => in_macro_name = true,
            c if c.is_whitespace() => in_macro_name = false,
            _ => {}
        }
        depth == 0
    })
}

/// Where the `]` that closes a link is, given what follows its `[`
pub(super) fn closing_bracket(text: &str) -> Option<usize> {
    outside_macros(text)
        .find(|(_, character)| *character == ']')
        .map(|(at, _)| at)
}

/// Whether what is between a link's brackets is more than its text
pub(super) fn has_attributes(inside: &str) -> bool {
    without_window_mark(inside).is_some() || has_named_attributes(inside)
}

/// Whether there are attributes (`role=big`) between a macro's brackets
pub(crate) fn has_named_attributes(inside: &str) -> bool {
    // (arrows aren't attributes)
    outside_macros(inside).any(|(at, character)| {
        character == '=' && !inside[at + 1..].starts_with('>') && !inside[..at].ends_with('<')
    })
}

/// Whether what is between the brackets of a `mailto:` macro is more than its text: a subject and
/// a message can follow it, without names. (Without text, the parser has to see to what it shows)
pub(super) fn has_mail_attributes(inside: &str) -> bool {
    inside.is_empty()
        || has_attributes(inside)
        || outside_macros(inside).any(|(_, character)| character == ',')
}

/// The text without the `^` at its end that opens the link in a new window, if it has one (and
/// not one that ends a superscript)
pub(crate) fn without_window_mark(text: &str) -> Option<&str> {
    text.strip_suffix('^').filter(|text| !text.contains('^'))
}

/// Splits what is between a link's brackets, given that it has attributes, after its first
/// entry: where the text starts, the text (without the quotes around it), and the other entries
pub(crate) fn split_text(inside: &str) -> (usize, String, &str) {
    let start = inside.len() - inside.trim_start().len();
    let trimmed = &inside[start..];
    for quote in ['"', '\''] {
        let Some(quoted) = trimmed.strip_prefix(quote) else {
            continue;
        };
        let end = quoted
            .char_indices()
            .find(|(at, c)| *c == quote && !quoted[..*at].ends_with('\\'));
        if let Some((end, _)) = end {
            let rest = quoted[end + 1..].trim_start();
            if rest.is_empty() || rest.starts_with(',') {
                let text = quoted[..end].replace(&format!("\\{quote}"), &quote.to_string());
                return (start + 1, text, rest.strip_prefix(',').unwrap_or(rest));
            }
        }
    }
    let comma = outside_macros(trimmed).find(|(_, character)| *character == ',');
    match comma {
        Some((at, _)) => (start, trimmed[..at].to_string(), &trimmed[at + 1..]),
        None => (start, trimmed.to_string(), ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::first("a] b]", Some(1))]
    #[case::escaped(r"a\] b]", Some(5))]
    #[case::macro_inside("image:a.png[b] c]", Some(16))]
    #[case::style_inside("[.r]#b#]", Some(7))]
    #[case::not_a_macro("a [b] c]", Some(4))]
    #[case::none("a", None)]
    fn finds_the_closing_bracket(#[case] text: &str, #[case] expected: Option<usize>) {
        assert_eq!(closing_bracket(text), expected);
    }

    #[rstest]
    #[case::text("a, b", false)]
    #[case::named("a,role=b", true)]
    #[case::window("a^", true)]
    #[case::superscript("a^b^", false)]
    #[case::arrows("a => b <= c", false)]
    #[case::macro_inside("image:a.png[alt=b]", false)]
    #[case::passthrough("+++<b class=c>+++", false)]
    fn tells_attributes_from_text(#[case] inside: &str, #[case] expected: bool) {
        assert_eq!(has_attributes(inside), expected);
    }

    #[rstest]
    #[case::plain("a b,role=c", (0, "a b", "role=c"))]
    #[case::quoted(r#""a, \"b\"",role=c"#, (1, r#"a, "b""#, "role=c"))]
    #[case::quote_inside(r#"a "b" c,role=c"#, (0, r#"a "b" c"#, "role=c"))]
    #[case::macro_inside("image:a.png[b,c],role=d", (0, "image:a.png[b,c]", "role=d"))]
    #[case::empty(",role=c", (0, "", "role=c"))]
    fn splits_the_text_off(#[case] inside: &str, #[case] expected: (usize, &str, &str)) {
        let (start, text, rest) = split_text(inside);
        assert_eq!((start, text.as_str(), rest), expected);
    }
}
