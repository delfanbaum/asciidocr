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

/// Markup nested too deeply for the backends is only its text
#[test]
fn test_deep_nesting() {
    use asciidocr::backends::htmlbook::render_htmlbook_embedded;
    let markdown = format!("{}x{}", "*a **b ".repeat(5_000), "** *".repeat(5_000));
    let graph = to_graph(&markdown, &Options::default()).unwrap();
    assert!(render_htmlbook_embedded(&graph).unwrap().contains('x'));
}

#[test]
fn test_docx() {
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
    let graph = to_graph("# T\n\n## A\n\n*b* `c`\n", &Options::default()).unwrap();
    let docx = render_docx_to_bytes(&graph, &DocxOptions::default()).unwrap();
    assert!(docx.starts_with(b"PK"));
}
