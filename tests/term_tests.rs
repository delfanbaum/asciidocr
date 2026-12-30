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
use unicode_width::UnicodeWidthStr;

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
#[case::in_an_image_link("image::a.png[b,link=c\x1b[31m]")]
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

#[rstest]
#[case::block("image::a.png[alt=Foo]", "[image: Foo] (a.png)\n")]
#[case::inline("see image:a.png[alt=Foo]", "see Foo\n")]
fn test_named_alt_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(plain(adoc), expected);
}

/// Wrapping once took time that grew with the square of a text's length
#[test]
fn test_long_text_is_quick() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let listing = format!("----\n{}----\n", "a line of code\n".repeat(300_000));
        let _ = sender.send(plain(&listing).lines().count());
    });
    let lines = receiver
        // (long, since it takes a few seconds, or more while the computer is busy)
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("Rendering took too long");
    assert_eq!(lines, 300_002);
}

#[rstest]
#[case::long_language("****\n[source,abcdefghijklmnopqrstuvwxyz]\n----\nx\n----\n****\n")]
#[case::emoji_in_code("****\n----\n❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️\n----\n****\n")]
#[case::emoji_in_text("****\n❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️❤️\n****\n")]
fn test_nothing_runs_past_the_width(#[case] adoc: &str) {
    let rendered = render(adoc, |options| {
        options.color = false;
        options.width = 20;
    });
    assert!(
        rendered.lines().all(|line| line.width() <= 20),
        "{rendered}"
    );
}

#[test]
fn test_line_number_gutter_fits_an_included_file() {
    let dir = tempfile::tempdir().unwrap();
    let part = format!("{}deep\n", "\n".repeat(1500));
    std::fs::write(dir.path().join("part.adoc"), part).unwrap();
    let main = dir.path().join("main.adoc");
    let graph = Parser::new(main)
        .parse(Scanner::new("top\n\ninclude::part.adoc[]\n"))
        .unwrap();
    let mut options = TermOptions::default();
    options.color = false;
    options.line_numbers = true;
    let rendered = render_term(&graph, &options).unwrap();
    assert_eq!(rendered, "   1 top\n\n1501 deep\n");
}

#[test]
fn test_nested_list_after_an_attached_block() {
    assert_eq!(plain("* a\n+\npara\n\n** b\n"), "• a\n\n  para\n\n  ◦ b\n");
}

/// A source block is numbered whether or not it says its language
#[rstest]
#[case::no_language("[source]\n----\nx\n----\n", true)]
#[case::language_without_the_style("[,sh]\n----\nx\n----\n", true)]
#[case::plain_listing("----\nx\n----\n", false)]
fn test_source_blocks_are_numbered(#[case] adoc: &str, #[case] numbered: bool) {
    let text = plain(adoc);
    assert_eq!(text.contains("1 │ x"), numbered, "{text}");
}

const CONTENTS: &str = "\
= T
:toc:

Before.

== One _more_ footnote:[A note.]

=== A heading that is much too long for its line

==== Too deep

[appendix]
== Extra
";

/// The headings, indented by level, with wrapped lines hanging under them
#[test]
fn test_contents() {
    let rendered = render(CONTENTS, |options| {
        options.color = false;
        options.width = 30;
    });
    let (_, rest) = rendered.split_once("─\n\n").unwrap();
    let (contents, _) = rest.split_once("\n\nBefore.").unwrap();
    assert_eq!(
        contents,
        "Table of Contents\nOne more\n  A heading that is much too\n    long for its line\nAppendix A: Extra"
    );
    // a footnote in a heading isn't counted twice
    assert!(!rendered.contains("[2]"), "{rendered}");
}

#[test]
fn test_contents_can_be_left_out() {
    let hidden = |adoc: &str| {
        render(adoc, |options| {
            options.color = false;
            options.toc = false;
        })
    };
    assert_eq!(hidden(CONTENTS), plain(&CONTENTS.replace(":toc:\n", "")));
    let with_macro = "= T\n:toc: macro\n\ntoc::[]\n\n== One\n";
    assert!(!hidden(with_macro).contains("Contents"));
}

#[test]
fn test_contents_macro() {
    let rendered = plain("= T\n:toc: macro\n\n== One\n\n.Here\ntoc::[levels=1]\n\n=== Two\n");
    assert!(
        rendered.contains("== One\n\nHere\nOne\n\n=== Two"),
        "{rendered}"
    );
}

#[test]
fn test_contents_after_the_preamble() {
    let rendered = plain("= T\n:toc: preamble\n\nBefore.\n\n== One\n");
    assert!(
        rendered.contains("Before.\n\nTable of Contents\nOne\n\n== One"),
        "{rendered}"
    );
}

/// Headings have the numbers `:sectnums:` asks for; the list of headings doesn't
#[test]
fn test_section_numbers() {
    let rendered = plain("= T\n:sectnums:\n:toc:\n\n== One\n\n=== Sub\n\n[appendix]\n== More\n");
    assert!(
        rendered.contains("Table of Contents\nOne\n  Sub\nAppendix A: More\n"),
        "{rendered}"
    );
    assert!(rendered.contains("== 1. One\n\n=== 1.1. Sub"), "{rendered}");
}

/// Marked text with an ID isn't highlighted: the mark is only there for the ID
#[test]
fn test_inline_ids() {
    assert_eq!(plain("a [#x]#b# c\n").trim(), "a b c");
}

/// An anchor shows nothing
#[test]
fn test_inline_anchors() {
    assert_eq!(plain("a [[x]]b anchor:y[]c <<x>>\n").trim(), "a b c [x]");
}

/// An image's link has its address with it, unless it can be clicked
#[rstest]
#[case::block(
    "image::a.png[Foo,link=b.html]",
    "[image: Foo] (a.png, links to b.html)",
    "\x1b]8;;b.html\x1b\\[image: Foo]\x1b]8;;\x1b\\ (a.png)"
)]
#[case::line_above(
    "[link=b.html]\nimage::a.png[Foo]",
    "[image: Foo] (a.png, links to b.html)",
    "\x1b]8;;b.html\x1b\\[image: Foo]\x1b]8;;\x1b\\ (a.png)"
)]
#[case::inline(
    "see image:a.png[Foo,link=b.html].",
    "see Foo (b.html).",
    "see \x1b]8;;b.html\x1b\\Foo\x1b]8;;\x1b\\."
)]
#[case::in_a_link(
    "link:c.html[see image:a.png[Foo,link=b.html]]",
    "see Foo (c.html)",
    "\x1b]8;;c.html\x1b\\see \x1b]8;;\x1b\\\x1b]8;;c.html\x1b\\Foo\x1b]8;;\x1b\\"
)]
fn test_image_links(#[case] adoc: &str, #[case] address: &str, #[case] clickable: &str) {
    assert_eq!(plain(adoc).trim_end(), address);
    let rendered = render(adoc, |options| {
        options.color = false;
        options.links = LinkStyle::Clickable;
    });
    assert_eq!(rendered.trim_end(), clickable);
}

/// A link's attributes aren't shown
#[test]
fn test_link_attributes() {
    assert_eq!(
        plain("https://a.com[T^] https://a.com[U,role=r]\n").trim(),
        "T (https://a.com) U (https://a.com)"
    );
}

/// An email address is shown once, although its link has `mailto:` in front
#[test]
fn test_email() {
    assert_eq!(
        plain("me@example.com mailto:me@example.com[Me]\n").trim(),
        "me@example.com Me (mailto:me@example.com)"
    );
}

/// Cross references are their text, or what they refer to
#[test]
fn test_xref_macros() {
    assert_eq!(
        plain("xref:a[*Text*] xref:other.adoc#x[] xref:a[]\n").trim(),
        "Text other.adoc [a]"
    );
}

/// Text between plus signs has no formatting, and a reference in it is as written
#[test]
fn test_plain_text() {
    assert_eq!(plain("+*a* &amp; {b}+\n").trim(), "*a* &amp; {b}");
}

#[test]
fn test_contents_title_attribute() {
    let rendered = plain("= T\n:toc: macro\n\ntoc::[title=\"What's here\"]\n\n== One\n");
    assert!(rendered.contains("What's here\nOne\n"), "{rendered}");
}

#[test]
fn test_images_directory() {
    let rendered = plain(":imagesdir: pics\n\nimage::a.png[]\n");
    assert_eq!(rendered, "[image: a] (pics/a.png)\n");
}

#[rstest]
#[case::start("[start=9]\n. a\n. b\n", "9.  a\n10. b\n")]
#[case::style("[upperroman,start=3]\n. a\n", "III. a\n")]
#[case::reversed("[%reversed]\n. a\n. b\n", "2. a\n1. b\n")]
#[case::reversed_start("[%reversed,start=1]\n. a\n. b\n", "1. a\n0. b\n")]
fn test_list_numbering(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(plain(adoc), expected);
}

#[test]
fn test_checklist() {
    let rendered = plain("* [x] a\n* [ ] b\n* c\n");
    assert_eq!(rendered, "☑ a\n☐ b\n• c\n");
}

#[test]
fn test_table_footer() {
    let expected = "\
┌───┐
│ a │
├───┤
│ b │
╞═══╡
│ c │
└───┘
";
    assert_eq!(plain("[%footer]\n|===\n|a\n|b\n|c\n|===\n"), expected);
}

#[test]
fn test_table_spans() {
    let adoc = "[%header]\n|===\n2+|a |b\n.2+|c |d |e\n2+|a wide cell over two\n|===\n";
    let expected = "\
┌───────┬──────────────────┐
│ a     │ b                │
╞═══╤═══╪══════════════════╡
│ c │ d │ e                │
│   ├───┴──────────────────┤
│   │ a wide cell over two │
└───┴──────────────────────┘
";
    assert_eq!(plain(adoc), expected);
}

#[test]
fn test_table_alignment() {
    let adoc = "[cols=\"^,>\"]\n|===\n|centered |right\n|ab |c\n|===\n";
    let expected = "\
┌──────────┬───────┐
│ centered │ right │
├──────────┼───────┤
│    ab    │     c │
└──────────┴───────┘
";
    assert_eq!(plain(adoc), expected);
}

/// Blocks are laid out twice to fit their cell, but are only counted once
#[test]
fn test_table_cells_with_blocks() {
    let adoc =
        "|===\na|* one\n* twofootnote:[note]\n|x\nl|  a\n b\n|===\n\nlast.footnote:[other]\n";
    let expected = "\
┌──────────┐
│ • one    │
│ • two[1] │
├──────────┤
│ x        │
├──────────┤
│   a      │
│  b       │
└──────────┘

last.[2]

────────────────
[1] note
[2] other
";
    assert_eq!(plain(adoc), expected);
}
