//! Tests of the terminal backend: its layout, as plain text, against the files in
//! `tests/data/term/`, and the escape codes exactly
#![cfg(feature = "term")]

pub mod common;

use asciidocr::{
    backends::term::{LinkStyle, TermOptions, render_term},
    parser::Parser,
    scanner::Scanner,
};
use pretty_assertions::assert_eq;
use rstest::rstest;

fn render(adoc: &str, change: impl FnOnce(&mut TermOptions)) -> String {
    let graph = Parser::new_no_target_resolution(Default::default())
        .parse(Scanner::new(adoc))
        .expect("Unable to parse");
    let mut options = TermOptions::default();
    change(&mut options);
    render_term(&graph, &options).expect("Unable to render")
}

fn plain(adoc: &str) -> String {
    render(adoc, |options| options.color = false)
}

#[rstest]
#[case::header("header")]
#[case::inlines("inlines")]
#[case::lists("lists")]
#[case::boxes("boxes")]
#[case::code("code")]
#[case::tables("tables")]
fn test_layout(#[case] name: &str) {
    let read =
        |extension| std::fs::read_to_string(format!("tests/data/term/{name}.{extension}")).unwrap();
    let rendered = render(&read("adoc"), |options| {
        options.color = false;
        options.width = 40;
    });
    assert_eq!(rendered, read("txt"));
}

#[rstest]
#[case::italic("_a_", "\x1b[3m\x1b[35ma\x1b[0m\n")]
#[case::bold("*a*", "\x1b[1m\x1b[34ma\x1b[0m\n")]
#[case::code("`a`", "\x1b[31ma\x1b[0m\n")]
#[case::highlight("#a#", "\x1b[7m\x1b[33ma\x1b[0m\n")]
#[case::italic_in_bold("*_a_*", "\x1b[1m\x1b[3m\x1b[35ma\x1b[0m\n")]
fn test_styles(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(render(adoc, |_| {}), expected);
}

#[test]
fn test_each_line_closes_its_styles() {
    let rendered = render("_one two_", |options| options.width = 20);
    let long = render("_one two three four five six_", |options| {
        options.width = 20
    });
    assert_eq!(rendered.matches("\x1b[0m").count(), 1);
    assert_eq!(long.lines().count(), 2);
    assert!(long.lines().all(|line| line.ends_with("\x1b[0m")));
}

#[test]
fn test_clickable_links() {
    let rendered = render("link:https://example.com[site]", |options| {
        options.color = false;
        options.links = LinkStyle::Clickable;
    });
    assert_eq!(
        rendered,
        "\x1b]8;;https://example.com\x1b\\site\x1b]8;;\x1b\\\n"
    );
}

#[rstest]
#[case::in_text("a\x1b[31mb\x07")]
#[case::as_a_reference("a&#27;[31mb&#7;")]
#[case::as_a_hex_reference("a&#x1b;[31mb&#x9b;")]
#[case::in_code("`a\x1b[31mb`")]
#[case::in_a_listing("----\na\x1b[31mb\n----")]
#[case::in_a_passthrough("++++\na\x1b[31mb\n++++")]
#[case::in_a_link("link:https://a.example/\x1b]0;x\x07[b]")]
#[case::in_a_title("= a\x1b[31mb\n\ntext")]
#[case::in_an_author("= T\nAda\x1b[31m Lovelace\n\ntext")]
#[case::in_an_image("image::a\x1b[31m.png[b\x1b[31m]")]
#[case::in_a_language("[source,ru\x1b[31mst]\n----\nx\n----")]
#[case::in_an_attribution("[quote, a\x1b[31m]\n____\nb\n____")]
fn test_no_control_characters_from_the_document(#[case] adoc: &str) {
    let rendered = plain(adoc);
    assert!(
        !rendered.chars().any(|c| c.is_control() && c != '\n'),
        "{rendered:?}"
    );
}

#[test]
fn test_no_break_space_is_not_broken_at() {
    let rendered = render("aaaaaaaaaa bbbbbbb&nbsp;cc", |options| {
        options.color = false;
        options.width = 20;
    });
    assert_eq!(rendered, "aaaaaaaaaa\nbbbbbbb\u{a0}cc\n");
}

#[test]
fn test_line_numbers() {
    let rendered = render(
        "one\ntwo three four five\nsix\n\n----\ncode\n----\n",
        |options| {
            options.color = false;
            options.line_numbers = true;
            options.width = 20;
        },
    );
    assert_eq!(
        rendered,
        "  1 one two three\n  2 four five six\n\n    ────────────────\n  6 code\n    ────────────────\n"
    );
}

#[test]
fn test_code_numbers_can_be_left_out() {
    let rendered = render("[source,sh]\n----\nls\n----\n", |options| {
        options.color = false;
        options.code_numbers = false;
        options.width = 20;
    });
    assert_eq!(rendered, "──── sh ────────────\nls\n────────────────────\n");
}

#[test]
fn test_empty_document() {
    assert_eq!(plain(""), "");
}

#[test]
fn test_table_cell_paragraphs() {
    assert_eq!(
        plain("|===\n|one\n\ntwo\n|===\n"),
        "┌─────┐\n│ one │\n│     │\n│ two │\n└─────┘\n"
    );
}
