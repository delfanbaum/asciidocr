//! The expressions of `ifeval::[]`: one comparison, by the rules of the AsciiDoc language's
//! [SDR-9](https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-lang/-/blob/main/spec/sdrs/sdr-009-ifeval-expression-semantics.adoc).
//! Asciidoctor compares what authors usually write in the same way, but it converts values as Ruby
//! does, so that two different words without quotes, say, are equal (they are both 0)

use std::cmp::Ordering;

use once_cell::sync::Lazy;
use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operator {
    Equal,
    NotEqual,
    LessOrEqual,
    GreaterOrEqual,
    Less,
    Greater,
}

impl Operator {
    /// The operator at the start of this text, and the text after it
    fn at_start(text: &str) -> Option<(Self, &str)> {
        // (the longer ones first)
        [
            ("==", Operator::Equal),
            ("!=", Operator::NotEqual),
            ("<=", Operator::LessOrEqual),
            (">=", Operator::GreaterOrEqual),
            ("<", Operator::Less),
            (">", Operator::Greater),
        ]
        .into_iter()
        .find_map(|(mark, operator)| Some((operator, text.strip_prefix(mark)?)))
    }
}

/// One side of a comparison, as written
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Operand<'a> {
    /// always a string
    Quoted(&'a str),
    /// a number, if its value looks like one
    Unquoted(&'a str),
}

impl<'a> Operand<'a> {
    /// The operand at the start of this text, and the text after it
    fn at_start(text: &'a str) -> Option<(Self, &'a str)> {
        let text = trim(text);
        for quote in ['"', '\''] {
            if let Some(inside) = text.strip_prefix(quote) {
                let (value, rest) = inside.split_once(quote)?;
                return Some((Operand::Quoted(value), trim(rest)));
            }
        }
        let end = text
            .char_indices()
            .map(|(at, _)| at)
            .find(|at| Operator::at_start(&text[*at..]).is_some())
            .unwrap_or(text.len());
        let (value, rest) = text.split_at(end);
        let value = trim(value);
        // (these are reserved, in case expressions get logical operators)
        let is_valid = !value.is_empty() && !value.contains(['&', '|', '(', ')']);
        is_valid.then_some((Operand::Unquoted(value), rest))
    }

    fn value(self, fill_in: impl Fn(&str) -> String) -> Value {
        match self {
            Operand::Quoted(text) => Value {
                text: fill_in(text),
                number: None,
            },
            Operand::Unquoted(text) => {
                let text = trim(&fill_in(text)).to_string();
                Value {
                    number: Number::new(&text),
                    text,
                }
            }
        }
    }
}

/// An operand with the values of its attributes
struct Value {
    text: String,
    number: Option<Number>,
}

/// A decimal number, which is compared exactly, however long it is
#[derive(Debug, PartialEq, Eq)]
struct Number {
    is_negative: bool,
    /// the digits before the point, without zeros at the start
    whole: String,
    /// the digits after it, without zeros at the end
    fraction: String,
}

impl Number {
    fn new(text: &str) -> Option<Self> {
        static NUMBER: Lazy<Regex> =
            Lazy::new(|| Regex::new(r"^(-?)0*([0-9]*)(?:\.([0-9]+))?$").unwrap());
        // (`-`, `.5` and an empty value aren't numbers)
        if !text
            .trim_start_matches('-')
            .starts_with(|c: char| c.is_ascii_digit())
        {
            return None;
        }
        let parts = NUMBER.captures(text)?;
        let whole = parts[2].to_string();
        let fraction = parts.get(3).map_or("", |digits| digits.as_str());
        let fraction = fraction.trim_end_matches('0').to_string();
        Some(Number {
            is_negative: !parts[1].is_empty() && !(whole.is_empty() && fraction.is_empty()),
            whole,
            fraction,
        })
    }

    /// What puts numbers with the same sign in order (a longer whole part is a larger one)
    fn size(&self) -> (usize, &str, &str) {
        (self.whole.len(), &self.whole, &self.fraction)
    }

    fn compare(&self, other: &Self) -> Ordering {
        match (self.is_negative, other.is_negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => self.size().cmp(&other.size()),
            (true, true) => other.size().cmp(&self.size()),
        }
    }
}

/// A comparison, whose attribute references are not filled in yet
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Expression<'a> {
    left: Operand<'a>,
    operator: Operator,
    right: Operand<'a>,
}

impl<'a> Expression<'a> {
    /// Reads what is in the directive's brackets, unless it is malformed
    pub(super) fn new(text: &'a str) -> Option<Self> {
        let (left, rest) = Operand::at_start(text)?;
        let (operator, rest) = Operator::at_start(rest)?;
        let (right, rest) = Operand::at_start(rest)?;
        rest.is_empty().then_some(Expression {
            left,
            operator,
            right,
        })
    }

    /// Whether the comparison is true, given what fills in the attribute references in an operand.
    /// (That happens now, so that a value with a quote or an operator in it is only a value)
    pub(super) fn is_true(&self, fill_in: impl Fn(&str) -> String) -> bool {
        let left = self.left.value(&fill_in);
        let right = self.right.value(&fill_in);
        let order = match (&left.number, &right.number) {
            (Some(left), Some(right)) => Some(left.compare(right)),
            (None, None) => Some(left.text.cmp(&right.text)),
            // a number and a string can be equal, but neither comes first
            _ if left.text == right.text => Some(Ordering::Equal),
            _ => None,
        };
        let has_order = left.number.is_some() == right.number.is_some();
        match self.operator {
            Operator::Equal => order == Some(Ordering::Equal),
            Operator::NotEqual => order != Some(Ordering::Equal),
            _ if !has_order => false,
            Operator::Less => order.is_some_and(Ordering::is_lt),
            Operator::LessOrEqual => order.is_some_and(Ordering::is_le),
            Operator::Greater => order.is_some_and(Ordering::is_gt),
            Operator::GreaterOrEqual => order.is_some_and(Ordering::is_ge),
        }
    }
}

fn trim(text: &str) -> &str {
    text.trim_matches([' ', '\t'])
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::words("high == high", true)]
    #[case::other_words("high == low", false)]
    #[case::not_equal("high != low", true)]
    #[case::case_matters("high == High", false)]
    #[case::no_spaces("high==high", true)]
    #[case::tabs("\thigh\t==\thigh\t", true)]
    #[case::spaces_inside("a b == \"a b\"", true)]
    #[case::one_quoted("high == \"high\"", true)]
    #[case::other_quotes("\"high\" == 'high'", true)]
    #[case::spaces_in_quotes("\" a\" == \"a\"", false)]
    #[case::operator_in_quotes("\"a<b\" == \"a<b\"", true)]
    #[case::reserved_in_quotes("\"a&b\" == \"a|b\"", false)]
    #[case::integers("10 > 9", true)]
    #[case::same_number("2.0 == 02", true)]
    #[case::fraction("2.5 < 2.25", false)]
    #[case::negative("-10 < -9", true)]
    #[case::negative_and_positive("-1 < 0", true)]
    #[case::negative_zero("-0 == 0.0", true)]
    #[case::long_numbers("100000000000000000001 > 100000000000000000000", true)]
    #[case::less_or_equal("3 <= 3", true)]
    #[case::greater_or_equal("3 >= 4", false)]
    #[case::quoted_numbers_are_text("\"10\" > \"9\"", false)]
    #[case::number_and_its_text("\"3\" == 3", true)]
    #[case::number_and_other_text("\"3\" == 3.0", false)]
    #[case::number_and_text_have_no_order("\"3\" <= 3", false)]
    #[case::version("2.0.1 > 2", false)]
    #[case::exponent("1e3 == 1000", false)]
    #[case::no_digit_before_the_point(".5 == 0.5", false)]
    #[case::no_digit_after_the_point("1. == 1", false)]
    #[case::prefix_first("\"ab\" < \"abc\"", true)]
    #[case::code_points("\"Z\" < \"a\"", true)]
    #[case::two_empty("\"\" == ''", true)]
    fn comparisons(#[case] text: &str, #[case] expected: bool) {
        let expression = Expression::new(text).expect("Malformed");
        assert_eq!(expression.is_true(str::to_string), expected);
    }

    #[rstest]
    #[case::empty("")]
    #[case::only_spaces(" \t")]
    #[case::no_operator("a")]
    #[case::one_equals_sign("a = b")]
    #[case::unknown_operator("a <> b")]
    #[case::two_operators("1 < 2 < 3")]
    #[case::nothing_on_the_left("== b")]
    #[case::nothing_on_the_right("a ==")]
    #[case::unclosed_quote("\"a == b")]
    #[case::text_after_a_quote("\"a\" b == c")]
    #[case::and("\"a\" == \"b\" && \"c\" == \"d\"")]
    #[case::or("a == b || c")]
    #[case::parentheses("(a == b)")]
    fn malformed(#[case] text: &str) {
        assert_eq!(Expression::new(text), None);
    }

    #[rstest]
    #[case::quote_in_a_value("\"{x}\" == 'a\" == b'", true)]
    #[case::unquoted("{x} == 'a\" == b'", true)]
    fn values_are_only_values(#[case] text: &str, #[case] expected: bool) {
        let expression = Expression::new(text).expect("Malformed");
        let fill_in = |text: &str| text.replace("{x}", "a\" == b");
        assert_eq!(expression.is_true(fill_in), expected);
    }
}
