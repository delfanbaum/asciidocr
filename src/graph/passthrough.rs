//! Passthroughs that ask for some of the substitutions that text has otherwise (`pass:q[*text*]`),
//! and which those are

/// What applies to the text in a passthrough
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Passthrough {
    /// whether `<`, `>` and `&` are characters, not HTML
    pub(crate) is_escaped: bool,
    pub(crate) has_formatting: bool,
    pub(crate) has_attributes: bool,
    /// whether it asks for attributes' values before formatting, which then applies in them too
    pub(crate) has_attributes_first: bool,
    pub(crate) has_replacements: bool,
    pub(crate) has_macros: bool,
    pub(crate) has_line_breaks: bool,
}

impl Passthrough {
    /// The passthrough with these substitutions (`q`, or `quotes,attributes`), or `None` if they
    /// can't be the names of any. Ones that don't exist change nothing
    pub(crate) fn from_names(names: &str) -> Option<Self> {
        let is_name = |name: &str| {
            name.starts_with(|c: char| c.is_ascii_lowercase())
                && name.chars().all(|c| c.is_ascii_lowercase() || c == '-')
        };
        if !names.is_empty() && !names.split(',').all(is_name) {
            return None;
        }
        let place_of = |wanted: &[&str]| {
            names
                .split(',')
                .position(|name| wanted.contains(&name) || matches!(name, "n" | "normal"))
        };
        let formatting = place_of(&["q", "quotes"]);
        let attributes = place_of(&["a", "attributes"]);
        let escapes = ["c", "specialcharacters", "specialchars", "v", "verbatim"];
        Some(Passthrough {
            is_escaped: place_of(&escapes).is_some(),
            has_formatting: formatting.is_some(),
            has_attributes: attributes.is_some(),
            has_attributes_first: attributes
                .is_some_and(|place| formatting.is_none_or(|formatting| place < formatting)),
            has_replacements: place_of(&["r", "replacements"]).is_some(),
            has_macros: place_of(&["m", "macros"]).is_some(),
            has_line_breaks: place_of(&["p", "post_replacements"]).is_some(),
        })
    }

    /// The passthrough that an attribute's value is, if all of it is one, and the text in it. As in
    /// Asciidoctor, the text has replacements and macros anyway, where the document refers to it,
    /// since those come after attributes' values
    pub(crate) fn of_value(value: &str) -> Option<(Self, &str)> {
        let (names, text) = value
            .strip_prefix("pass:")?
            .strip_suffix(']')?
            .split_once('[')?;
        let passthrough = Passthrough {
            has_replacements: true,
            has_macros: true,
            ..Self::from_names(names)?
        };
        Some((passthrough, text))
    }

    /// What applies to an attribute's value that isn't in a passthrough
    pub(crate) fn plain_value() -> Self {
        Passthrough {
            is_escaped: true,
            has_formatting: false,
            has_attributes: false,
            has_attributes_first: false,
            has_replacements: true,
            has_macros: true,
            has_line_breaks: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    /// The first letter of each thing that applies
    fn applied(passthrough: Passthrough) -> String {
        [
            (passthrough.is_escaped, 'c'),
            (passthrough.has_formatting, 'q'),
            (passthrough.has_attributes, 'a'),
            (passthrough.has_replacements, 'r'),
            (passthrough.has_macros, 'm'),
            (passthrough.has_line_breaks, 'p'),
        ]
        .iter()
        .filter_map(|(applies, letter)| applies.then_some(*letter))
        .collect()
    }

    #[rstest]
    #[case::none("", Some(""))]
    #[case::short_names("q,a", Some("qa"))]
    #[case::long_names("specialchars,macros", Some("cm"))]
    #[case::normal("n", Some("cqarmp"))]
    #[case::unknown("x,q", Some("q"))]
    #[case::not_a_name("Q", None)]
    #[case::empty_name("q,", None)]
    fn substitutions(#[case] names: &str, #[case] expected: Option<&str>) {
        let found = Passthrough::from_names(names).map(applied);
        assert_eq!(found.as_deref(), expected);
    }

    #[rstest]
    #[case::before_formatting("a,q", true)]
    #[case::after_formatting("q,a", false)]
    #[case::alone("a", true)]
    #[case::normal("n", false)]
    fn order(#[case] names: &str, #[case] expected: bool) {
        let passthrough = Passthrough::from_names(names).unwrap();
        assert_eq!(passthrough.has_attributes_first, expected);
    }

    #[rstest]
    #[case::plain("pass:[<b>]", Some(("rm", "<b>")))]
    #[case::names("pass:a,q[*x*]", Some(("qarm", "*x*")))]
    #[case::brackets("pass:[a[0]]", Some(("rm", "a[0]")))]
    #[case::text_after("pass:[a] b", None)]
    #[case::text_before("a pass:[b]", None)]
    #[case::not_names("pass:A[b]", None)]
    fn attribute_values(#[case] value: &str, #[case] expected: Option<(&str, &str)>) {
        let found = Passthrough::of_value(value).map(|(how, text)| (applied(how), text));
        let found = found.as_ref().map(|(how, text)| (how.as_str(), *text));
        assert_eq!(found, expected);
    }
}
