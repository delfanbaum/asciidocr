//! Markdown against the same document in AsciiDoc, which have to have the same graph
use std::path::PathBuf;

use asciidocr::graph::asg::Asg;
use asciidocr::graph::build::{DocumentBuilder, Inline};
use asciidocr::parser::Parser;
use asciidocr::scanner::Scanner;
use asciidocr_markdown::{Options, convert, to_graph, use_github_ids};
use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::{Value, json};

fn without_locations(value: Value) -> Value {
    match value {
        Value::Object(map) => map
            .into_iter()
            .filter(|(key, _)| key != "location")
            .map(|(key, value)| (key, without_locations(value)))
            .collect(),
        Value::Array(items) => items.into_iter().map(without_locations).collect(),
        other => other,
    }
}

/// Compares the two graphs, less their attributes: the AsciiDoc is given those that the Markdown has
fn assert_same(graph: &Asg, adoc: &str) {
    let mut parser = Parser::new_no_target_resolution(PathBuf::new());
    parser.set_attribute("idprefix", Some(""), false);
    parser.set_attribute("idseparator", Some("-"), false);
    let parsed = parser.parse(Scanner::new(adoc)).expect("Unable to parse");
    let contents = |graph: &Asg| {
        let mut graph = without_locations(json!(graph));
        graph.as_object_mut().unwrap().remove("attributes");
        graph
    };
    assert_eq!(contents(graph), contents(&parsed));
}

fn assert_converts_to(markdown: &str, adoc: &str) {
    assert_same(&to_graph(markdown, &Options::default()).unwrap(), adoc);
}

#[rstest]
#[case::emphasis("*a* _b_", "_a_ _b_")]
#[case::strong("**a** __b__", "*a* *b*")]
#[case::nested("**a *b* c**", "*a _b_ c*")]
#[case::code("`a`", "`a`")]
#[case::strikethrough("~~a~~ b", "[.line-through]#a# b")]
#[case::two_lines("a\nb", "a\nb")]
#[case::hard_break("a \\\nb", "a +\nb")]
#[case::link("[a *b*](https://x.com/?c=1&d=2).", "https://x.com/?c=1&d=2[a _b_].")]
#[case::link_reference("[a][b]\n\n[b]: https://x.com", "https://x.com[a]")]
#[case::autolink("<https://x.com>", "https://x.com")]
#[case::email("<a@x.com>", "a@x.com")]
#[case::comments("a<!-- b -->\n\n<!-- c\n\nd -->\n\ne", "a\n\ne")]
#[case::escapes("\\*a\\* &copy; 2026", "+*a*+ \u{a9} 2026")]
fn test_inlines(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

#[rstest]
#[case::title(
    "# T *i*\n\na\n\n## A\n\nb\n\n### B\n\nc\n\n## C\n",
    "= T _i_\n\na\n\n== A\n\nb\n\n=== B\n\nc\n\n== C\n"
)]
#[case::title_after_a_comment("<!-- a -->\n\n# T\n", "= T\n")]
#[case::no_title("## A\n\na\n", "== A\n\na\n")]
#[case::underlined("T\n=\n\nA\n-\n", "= T\n\n== A\n")]
#[case::not_the_first_block("a\n\n# A\n\n## B\n", "a\n\n== A\n\n== B\n")]
#[case::two("# T\n\n# A\n", "= T\n\n== A\n")]
fn test_headings(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

#[test]
fn test_headings_without_a_title() {
    let mut options = Options::default();
    options.first_heading_is_title = false;
    let graph = to_graph("# A\n\n## B\n\n##### C\n\n###### D\n", &options).unwrap();
    assert_same(&graph, "== A\n\n=== B\n\n====== C\n\n====== D\n");
}

#[test]
fn test_links_to_headings() {
    assert_converts_to(
        "See [it](#leading-lights) and [](#whats-new).\n\n## Leading lights\n\n## What's new?\n",
        "See <<leading-lights,it>> and <<whats-new>>.\n\n== Leading lights\n\n== What\\'s new?\n",
    );
}

#[rstest]
#[case::after("a[^1].\n\n[^1]: b *c*\n", "afootnote:[b _c_].\n")]
#[case::before("[^x]: b\n\na[^x]\n", "afootnote:[b]\n")]
#[case::in_order_of_marks("a[^2] b[^1]\n\n[^1]: c\n[^2]: d\n", "afootnote:[d] bfootnote:[c]\n")]
#[case::case_of_label("a[^B]\n\n[^b]: c\n", "afootnote:[c]\n")]
#[case::twice("a[^1] b[^1]\n\n[^1]: c\n", "afootnote:[c] bfootnote:[c]\n")]
#[case::undefined("a[^1]\n", "a[^1]\n")]
#[case::in_headings(
    "# T[^1]\n\n## A[^2]\n\n[^1]: b\n[^2]: c\n",
    "= Tfootnote:[b]\n\n== Afootnote:[c]\n"
)]
#[case::paragraphs("a[^1]\n\n[^1]: b\n\n    c\n", "afootnote:[b c]\n")]
#[case::list(
    "a[^1]\n\n[^1]: b\n\n    * c\n      * d\n    * e\n",
    "afootnote:[b c d e]\n"
)]
#[case::in_a_footnote("a[^1]\n\n[^1]: b[^2]c\n[^2]: d\n", "afootnote:[bc]\n")]
#[case::between_paragraphs("a[^1]\n\n[^1]: b\n\nc\n", "afootnote:[b]\n\nc\n")]
#[case::in_something_left_out("a[^1]\n\n> [^1]: b\n", "afootnote:[b]\n")]
fn test_footnotes(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

#[rstest]
#[case::bullets("* a *b*\n  c\n* d\n", "* a _b_\nc\n* d\n")]
#[case::numbers("1. a\n2. b\n", ". a\n. b\n")]
#[case::start("3. a\n4. b\n", "[start=3]\n. a\n. b\n")]
#[case::nested("* a\n  * b\n    * c\n* d\n", "* a\n** b\n*** c\n* d\n")]
#[case::nested_numbers("1. a\n   1. b\n      1. c\n2. d\n", ". a\n.. b\n... c\n. d\n")]
#[case::mixed("* a\n  1. b\n     * c\n", "* a\n. b\n** c\n")]
#[case::paragraphs("* a\n\n  b\n\n* c\n", "* a\n+\nb\n\n* c\n")]
#[case::list_then_paragraph("* a\n  * b\n\n  c\n", "* a\n** b\n\n+\nc\n")]
#[case::tasks("- [x] a\n- [ ] *b*\n- c\n", "* [x] a\n* [ ] _b_\n* c\n")]
#[case::tasks_apart("- [x] a\n\n- [ ] b\n\n  c\n", "* [x] a\n* [ ] b\n+\nc\n")]
#[case::heading("* a\n\n  ## b\n", "* a\n+\n[discrete]\n== b\n")]
#[case::heading_first("* # a\n  b\n", "* {empty}\n+\n[discrete]\n== a\n+\nb\n")]
#[case::comment("* a\n  <!-- b -->\n* c\n\n  <!-- d -->\n", "* a\n\n* c\n")]
#[case::footnote("* a[^1]\n\n  [^1]: b\n", "* afootnote:[b]\n")]
#[case::in_a_section("## A\n\n* b\n\nc\n", "== A\n\n* b\n\nc\n")]
fn test_lists(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

#[rstest]
#[case::quote("> a\n> b\n>\n> * c\n", "____\na\nb\n\n* c\n____\n")]
#[case::quote_in_list("* a\n\n  > b\n", "* a\n+\n____\nb\n____\n")]
#[case::heading_in_quote("> ## a\n", "____\n[discrete]\n== a\n____\n")]
#[case::empty_quote("a\n\n>\n", "a\n")]
#[case::code(
    "```rust,no_run\nx\n\n  *y*\n```\n",
    "[source,rust]\n----\nx\n\n  *y*\n----\n"
)]
#[case::code_without_language("```\nx\n```\n", "----\nx\n----\n")]
#[case::indented_code("    x\n      y\n", "----\nx\n  y\n----\n")]
#[case::code_in_list("* a\n\n  ```\n  x\n  ```\n", "* a\n+\n----\nx\n----\n")]
#[case::rule("a\n\n***\n\nb\n", "a\n\n'''\n\nb\n")]
fn test_quotes_code_and_rules(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

/// (The graph has the delimiters as written, which have to differ in AsciiDoc)
#[test]
fn test_quote_in_a_quote() {
    use asciidocr::backends::htmlbook::render_htmlbook_embedded;
    let graph = to_graph("> a\n>\n> > b\n", &Options::default()).unwrap();
    let parsed = Parser::new_no_target_resolution(PathBuf::new())
        .parse(Scanner::new("____\na\n\n_____\nb\n_____\n____\n"))
        .unwrap();
    assert_eq!(
        render_htmlbook_embedded(&graph).unwrap(),
        render_htmlbook_embedded(&parsed).unwrap()
    );
}

#[rstest]
#[case::alone("![a *b*](c/d%20e.png)\n", "image::c/d e.png[a b]\n")]
#[case::title("![a](b.png \"C\")\n", ".C\nimage::b.png[a]\n")]
#[case::no_alt("![](b.png)\n", "image::b.png[]\n")]
#[case::in_text("a ![b](c.png) d\n", "a image:c.png[b] d\n")]
#[case::first_in_text("![b](c.png) d\n", "image:c.png[b] d\n")]
#[case::two("![a](b.png)\n![c](d.png)\n", "image:b.png[a]\nimage:d.png[c]\n")]
#[case::in_a_list("* ![a](b.png)\n* c\n", "* {empty}\n+\nimage::b.png[a]\n* c\n")]
#[case::in_a_loose_list("* ![a](b.png)\n\n  c\n", "* {empty}\n+\nimage::b.png[a]\n+\nc\n")]
fn test_images(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

#[rstest]
#[case::aligned(
    "|a|b|c|\n|---|:-:|--:|\n|d *e*||f|\n|g \\| h|i|\n",
    "[cols=\"<,^,>\"]\n|===\n|a|b|c\n\n|d _e_\n|\n|f\n\n|g \\| h\n|i\n|\n|===\n"
)]
#[case::no_header("| | |\n|-|-|\n|a|b|\n", "|===\n|a|b\n|===\n")]
#[case::only_a_header("|a|b|\n|-|-|\n", "|===\n|a|b\n\n|===\n")]
#[case::empty("a\n\n| |\n|-|\n", "a\n")]
fn test_tables(#[case] markdown: &str, #[case] adoc: &str) {
    assert_converts_to(markdown, adoc);
}

/// Each file's footnotes are its own
#[test]
fn test_footnotes_of_several_files() {
    let mut document = DocumentBuilder::new();
    for file in ["a[^1]\n\n[^1]: b\n", "c[^1]\n\n[^1]: d\n"] {
        for block in convert(file, &Options::default()).blocks {
            document.push(block);
        }
    }
    assert_same(
        &document.finish().unwrap(),
        "afootnote:[b]\n\ncfootnote:[d]\n",
    );
}

/// IDs are settled over all the files of a book
#[test]
fn test_several_files() {
    let mut options = Options::default();
    options.first_heading_is_title = false;
    let mut book = DocumentBuilder::new();
    book.title([Inline::text("Book")]);
    book.attribute("doctype", "book");
    use_github_ids(&mut book);
    for file in [
        "# One\n\n## Notes\n\na\n",
        "# Two\n\n## Notes\n\n[b](#notes-2)\n",
    ] {
        for block in convert(file, &options).blocks {
            book.push(block);
        }
    }
    assert_same(
        &book.finish().unwrap(),
        "= Book\n:doctype: book\n\n== One\n\n=== Notes\n\na\n\n== Two\n\n=== Notes\n\n<<notes-2,b>>\n",
    );
}

/// Markup nested too deeply for the backends is only its text, however much there is of it at once
#[test]
fn test_deep_nesting() {
    use asciidocr::backends::asciidoctor::render_asciidoctor_html;
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
    use asciidocr::backends::htmlbook::render_htmlbook;

    let nested = |text: &str| {
        (0..20).fold(text.to_string(), |text, depth| match depth % 2 {
            0 => format!("*a {text} a*"),
            _ => format!("__b {text} b__"),
        })
    };
    let headings = "# a\n\n## b\n\n### c\n\n#### d\n\n##### e\n\n";
    for (markdown, innermost) in [
        (
            format!("{}x{}", "*a **b ".repeat(5_000), "** *".repeat(5_000)),
            "x",
        ),
        (nested("x"), "x"),
        (format!("{}x", "* ".repeat(2_000)), "x"),
        (format!("{}x", "1. ".repeat(2_000)), "x"),
        (format!("{}x", "> ".repeat(2_000)), "x"),
        (format!("{}x", "> 1. ".repeat(2_000)), "x"),
        (
            format!(
                "{headings}{0}|a|\n{0}|-|\n{0}|{1}|\n",
                "> ".repeat(8),
                nested("x")
            ),
            "x",
        ),
        (
            format!(
                "{headings}{}{}\n\n[^1]: {}\n",
                "* ".repeat(8),
                nested("x[^1]"),
                nested("y")
            ),
            "y",
        ),
    ] {
        let mut options = Options::default();
        options.first_heading_is_title = false;
        let graph = to_graph(&markdown, &options).unwrap();
        assert!(render_htmlbook(&graph).unwrap().contains(innermost));
        assert!(render_asciidoctor_html(&graph).unwrap().contains(innermost));
        render_docx_to_bytes(&graph, &DocxOptions::default()).unwrap();
    }
}

#[test]
fn test_docx() {
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
    let graph = to_graph("# T\n\n## A\n\n*b* `c`\n", &Options::default()).unwrap();
    let docx = render_docx_to_bytes(&graph, &DocxOptions::default()).unwrap();
    assert!(docx.starts_with(b"PK"));
}
