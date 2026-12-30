//! Conditional directives (`ifdef::name[]` ... `endif::[]`). They work on lines, before anything
//! else is parsed: what they hide can be half of a block. So the scanner makes one token of a whole
//! conditional, the lines it holds included, and the parser, which knows the attributes, scans
//! those lines if they're to be shown.

use std::borrow::Cow;

use once_cell::sync::Lazy;
use regex::Regex;

static RE_DIRECTIVE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^(ifdef|ifndef|ifeval|endif)::(\S*?)\[(.*)\][ \t]*$").unwrap());

/// Which directive a line is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DirectiveKind {
    Ifdef,
    Ifndef,
    Ifeval,
    Endif,
}

/// A conditional directive's line
#[derive(Debug, Clone, Copy)]
pub(crate) struct Directive<'a> {
    pub(crate) kind: DirectiveKind,
    /// The attribute names, with `,` between them for any of them, or `+` for all
    pub(crate) target: &'a str,
    /// What is in the brackets
    pub(crate) text: &'a str,
}

impl<'a> Directive<'a> {
    fn from_line(line: &'a str) -> Option<Self> {
        // (most lines aren't directives, and this is cheap to see)
        if !line.starts_with("if") && !line.starts_with("endif") {
            return None;
        }
        let parts = RE_DIRECTIVE.captures(line)?;
        let kind = match &parts[1] {
            "ifdef" => DirectiveKind::Ifdef,
            "ifndef" => DirectiveKind::Ifndef,
            "ifeval" => DirectiveKind::Ifeval,
            _ => DirectiveKind::Endif,
        };
        Some(Directive {
            kind,
            target: parts.get(2)?.as_str(),
            text: parts.get(3)?.as_str(),
        })
    }

    /// Whether the directive has what its kind needs
    pub(crate) fn is_valid(&self) -> bool {
        match self.kind {
            DirectiveKind::Ifdef | DirectiveKind::Ifndef => !self.target.is_empty(),
            // (one that makes no sense still holds the lines up to its `endif`)
            DirectiveKind::Ifeval => true,
            DirectiveKind::Endif => self.text.is_empty(),
        }
    }

    /// Whether the lines after this one are the conditional's, up to an `endif::[]` (rather than
    /// the text in its brackets)
    fn opens_block(&self) -> bool {
        self.is_valid()
            && match self.kind {
                DirectiveKind::Ifdef | DirectiveKind::Ifndef => self.text.is_empty(),
                DirectiveKind::Ifeval => true,
                DirectiveKind::Endif => false,
            }
    }

    /// Whether this is an `endif` for the conditional with this target
    fn closes(&self, target: &str) -> bool {
        self.kind == DirectiveKind::Endif
            && self.is_valid()
            && (self.target.is_empty() || self.target == target)
    }
}

/// A conditional: its directive, and what it shows or hides
#[derive(Debug)]
pub(crate) struct Conditional<'a> {
    pub(crate) directive: Directive<'a>,
    /// The directive as it was written
    pub(crate) line: &'a str,
    pub(crate) body: Cow<'a, str>,
    /// How many lines after the directive the body starts
    pub(crate) body_offset: usize,
    /// Whether it ends, rather than running to the end of the file
    pub(crate) is_closed: bool,
    /// How long all of it is, with the newline that ends it
    pub(super) length: usize,
}

impl<'a> Conditional<'a> {
    /// The conditional at the start of this text, if there is one. A directive that opens nothing
    /// (an `endif` on its own, say) has no body
    pub(crate) fn at_start(source: &'a str) -> Option<Self> {
        let mut lines = source.split_inclusive('\n');
        let first = lines.next()?;
        let line = first.trim_end_matches('\n');
        let directive = Directive::from_line(line)?;
        let mut conditional = Conditional {
            directive,
            line: line.trim_end(),
            body: Cow::Borrowed(""),
            body_offset: 0,
            is_closed: true,
            length: first.len(),
        };
        if !directive.opens_block() {
            if directive.is_valid() && directive.kind != DirectiveKind::Endif {
                let newline = &first[line.len()..];
                conditional.body = Cow::Owned(format!("{}{newline}", directive.text));
            }
            return Some(conditional);
        }
        conditional.body_offset = 1;
        let mut open = vec![directive.target];
        for line in lines {
            let body_end = conditional.length;
            conditional.length += line.len();
            let Some(inner) = Directive::from_line(line.trim_end_matches('\n')) else {
                continue;
            };
            if inner.opens_block() {
                open.push(inner.target);
            } else if open.last().is_some_and(|target| inner.closes(target)) {
                open.pop();
                if open.is_empty() {
                    conditional.body = Cow::Borrowed(&source[first.len()..body_end]);
                    return Some(conditional);
                }
            }
        }
        conditional.body = Cow::Borrowed(&source[first.len()..]);
        conditional.is_closed = false;
        Some(conditional)
    }
}

/// Whether this line is a directive with a backslash before it, which makes it text
pub(super) fn is_escaped_directive(line: &str) -> bool {
    line.strip_prefix('\\')
        .is_some_and(|line| Directive::from_line(line).is_some())
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::block("ifdef::a[]\nx\nendif::[]\ny", "x\n", true)]
    #[case::named_end("ifdef::a[]\nx\nendif::a[]\ny", "x\n", true)]
    #[case::other_end(
        "ifdef::a[]\nx\nendif::b[]\ny\nendif::[]\n",
        "x\nendif::b[]\ny\n",
        true
    )]
    #[case::nested(
        "ifdef::a[]\nifndef::b[]\nx\nendif::[]\nendif::[]\ny",
        "ifndef::b[]\nx\nendif::[]\n",
        true
    )]
    #[case::on_one_line("ifdef::a[x [y]]\ny", "x [y]\n", true)]
    #[case::nested_on_one_line("ifdef::a[]\nifdef::b[x]\nendif::[]\n", "ifdef::b[x]\n", true)]
    #[case::unclosed("ifdef::a[]\nx", "x", false)]
    #[case::empty("ifdef::a[]\nendif::[]", "", true)]
    #[case::no_name("ifdef::[]\nx", "", true)]
    #[case::end("endif::[]\nx", "", true)]
    fn bodies(#[case] source: &str, #[case] body: &str, #[case] is_closed: bool) {
        let conditional = Conditional::at_start(source).unwrap();
        assert_eq!(conditional.body, body);
        assert_eq!(conditional.is_closed, is_closed);
    }

    #[rstest]
    #[case::text_after("ifdef::a[] x")]
    #[case::space_before(" ifdef::a[]")]
    #[case::one_colon("ifdef:a[]")]
    #[case::space_in_name("ifdef::a b[]")]
    #[case::other("include::a[]")]
    fn other_lines(#[case] line: &str) {
        assert!(Conditional::at_start(line).is_none());
    }
}
