//! Markdown against the same document in AsciiDoc, which have to have the same graph
use std::path::PathBuf;

use asciidocr::graph::asg::Asg;
use asciidocr::graph::build::{Block, DocumentBuilder, Inline};
use asciidocr::parser::Parser;
use asciidocr::scanner::Scanner;
use asciidocr_markdown::{
    Options, convert, convert_events, convert_with, events, inlines, inlines_of_events, to_graph,
    use_github_ids,
};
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
#[case::br("a <br>b <BR/>c <br />d", "a +\nb +\nc +\nd")]
#[case::br_and_new_line("a <br>\nb", "a +\nb")]
#[case::br_at_the_end("a<br>", "a")]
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

/// Browsers copy an address with its letters encoded
#[test]
fn test_encoded_links_to_headings() {
    assert_converts_to(
        "[a](#caf%C3%A9)\n\n## Caf\u{e9}\n",
        "<<caf\u{e9},a>>\n\n== Caf\u{e9}\n",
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
#[case::br_in_alt("![a<br>b](c.png)\n", "image::c.png[a b]\n")]
#[case::not_in_urls("![a](b%23c%20d.png)\n", "image::b%23c d.png[a]\n")]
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
#[case::br("|a|\n|-|\n|b <br>c|\n", "|===\n|a\n\n|b +\nc\n|===\n")]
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

#[test]
fn test_shifted_headings() {
    let mut options = Options::default();
    options.shift_headings = 1;
    let graph = to_graph("# T\n\n## A\n\n###### B\n", &options).unwrap();
    assert_same(&graph, "= T\n\n=== A\n\n====== B\n");

    options.first_heading_is_title = false;
    let mut document = DocumentBuilder::new();
    document.push(Block::section(1, [Inline::text("Chapter")], []));
    for block in convert("# A\n\na\n\n## B\n\n* # C\n", &options).blocks {
        document.push(block);
    }
    assert_same(
        &document.finish().unwrap(),
        "== Chapter\n\n=== A\n\na\n\n==== B\n\n* {empty}\n+\n[discrete]\n=== C\n",
    );
}

#[test]
fn test_smart_punctuation() {
    let markdown = "\"a\" -- it's...\n\n    \"b\" --\n";
    assert_converts_to(markdown, "+\"a\" -- it's...+\n\n----\n\"b\" --\n----\n");
    let mut options = Options::default();
    options.smart_punctuation = true;
    assert_same(
        &to_graph(markdown, &options).unwrap(),
        "\u{201c}a\u{201d} \u{2013} it\u{2019}s\u{2026}\n\n----\n\"b\" --\n----\n",
    );
}

#[test]
fn test_image_directory() {
    let mut options = Options::default();
    options.image_directory = "one".to_string();
    assert_same(
        &to_graph("![a](b.png)\n\nc ![d](../e.png)\n", &options).unwrap(),
        "image::one/b.png[a]\n\nc image:one/../e.png[d]\n",
    );
}

/// What would start a block in a document is text in a line of a poem
#[rstest]
#[case::number("1914. The *war*", "1914. The _war_")]
#[case::bracket("2) a", "2) a")]
#[case::dash("- he said", "- he said")]
#[case::star("* a *b*", "* a _b_")]
#[case::plus("+ a", "+ a")]
#[case::heading("# 9", "# 9")]
#[case::quote("> a", "> a")]
#[case::stars("***", "+***+")]
#[case::spaced_rule("- - -", "- - -")]
#[case::underscores("___", "+___+")]
#[case::fence("~~~", "+~~~+")]
#[case::underlined("a\n---", "a\n---")]
#[case::table("a|b\n-|-", "a|b\n-|-")]
#[case::indented("    a *b*", "a _b_")]
#[case::later_line("a\n- b\n\n# c", "a\n- b # c")]
#[case::html("<div> a", " a")]
#[case::comment("<!-- a --> b", " b")]
#[case::emphasis("_a_ **b**", "_a_ *b*")]
#[case::code("`a\n- b`", "`a - b`")]
#[case::footnote("- a[^1]\n\n[^1]: b", "- afootnote:[b]")]
fn test_inlines_have_no_blocks(#[case] markdown: &str, #[case] adoc: &str) {
    let mut document = DocumentBuilder::new();
    let mut text = vec![Inline::text("x ")];
    text.extend(inlines(markdown, 1, &Options::default()));
    document.push(Block::paragraph(text));
    assert_same(&document.finish().unwrap(), &format!("x {adoc}\n"));
}

/// A line that is only a dash is still one
#[test]
fn test_dash_in_inlines() {
    let mut options = Options::default();
    options.smart_punctuation = true;
    let mut document = DocumentBuilder::new();
    document.push(Block::paragraph(inlines("---", 1, &options)));
    assert_same(&document.finish().unwrap(), "\u{2014}\n");
}

/// A poem, and a code block that is taken out, in a list too; the rest stay as they are
#[test]
fn test_code_block_hook() {
    let markdown = "```verse Me\na *b*\n  c\n```\n\n* d\n\n  ```none\n  e\n  ```\n\n```\nf\n```\n";
    let options = Options::default();
    let mut seen = vec![];
    let converted = convert_with(markdown, &options, |block| {
        seen.push((block.info.to_string(), block.code.to_string(), block.line));
        match block.language()? {
            "verse" => {
                let (first, second) = block.code.trim_end().split_once('\n').unwrap();
                let mut poem = inlines(first, block.line + 1, &options);
                poem.push(Inline::text("\n  "));
                poem.extend(inlines(second, block.line + 2, &options));
                Some(vec![Block::verse(poem), Block::thematic_break()])
            }
            "none" => Some(vec![]),
            _ => None,
        }
    });
    let of = |info: &str, code: &str, line| (info.to_string(), code.to_string(), line);
    assert_eq!(
        seen,
        [
            of("verse Me", "a *b*\n  c\n", 1),
            of("none", "e\n", 8),
            of("", "f\n", 12)
        ]
    );
    let mut document = DocumentBuilder::new();
    for block in converted.blocks {
        document.push(block);
    }
    assert_same(
        &document.finish().unwrap(),
        "[verse]\n____\na _b_\n  c\n____\n\n'''\n\n* d\n\n----\nf\n----\n",
    );
}

/// A caller can change the events
#[test]
fn test_events() {
    use asciidocr_markdown::pulldown_cmark::Event;
    let options = Options::default();
    let shouted = |markdown| {
        events(markdown, 1, &options)
            .into_iter()
            .map(|(event, line)| match event {
                Event::Text(text) => (Event::Text(text.to_uppercase().into()), line),
                event => (event, line),
            })
    };
    let mut document = DocumentBuilder::new();
    for block in convert_events(shouted("a[^1]\n\n[^1]: *b*\n"), &options, |_| None).blocks {
        document.push(block);
    }
    document.push(Block::paragraph(inlines_of_events(
        shouted("c[^1]\n\nd\n\n[^1]: e\n"),
        &options,
    )));
    assert_same(
        &document.finish().unwrap(),
        "Afootnote:[_B_]\n\nCfootnote:[E] D\n",
    );
}

/// A book of several files: each has its own images, footnotes and poems, under a heading from
/// somewhere else
#[test]
fn test_book() {
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};

    let directory = tempfile::tempdir().unwrap();
    let mut book = DocumentBuilder::new();
    book.title([Inline::text("Book")]).author("Jane Doe", None);
    book.attribute("doctype", "book");
    book.base_directory(directory.path());
    use_github_ids(&mut book);
    for (name, width) in [("one", 20), ("two", 30)] {
        std::fs::create_dir(directory.path().join(name)).unwrap();
        let picture = directory.path().join(name).join("a b.png");
        image::RgbImage::new(width, 10).save(picture).unwrap();

        let mut options = Options::default();
        options.first_heading_is_title = false;
        options.shift_headings = 1;
        options.image_directory = name.to_string();
        let markdown = format!(
            "# Notes\n\n{name}[^1]\n\n![p](a%20b.png)\n\n[^1]: note {name}\n\n```verse\n{name}\n```\n"
        );
        let blocks = convert_with(&markdown, &options, |block| {
            Some(vec![Block::verse(inlines(
                block.code,
                block.line + 1,
                &options,
            ))])
        });
        book.push(Block::section(1, [Inline::text(name)], blocks.blocks));
    }
    let graph = book.finish().unwrap();
    let chapter = |name: &str| {
        format!(
            "== {name}\n\n=== Notes\n\n{name}footnote:[note {name}]\n\n\
             image::{name}/a b.png[p]\n\n[verse]\n____\n{name}\n____\n\n"
        )
    };
    let header = "= Book\nJane Doe\n:doctype: book\n\n";
    assert_same(
        &graph,
        &format!("{header}{}{}", chapter("one"), chapter("two")),
    );

    let docx = render_docx_to_bytes(&graph, &DocxOptions::default()).unwrap();
    let archive = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let pictures = archive
        .file_names()
        .filter(|name| name.as_ref().unwrap().ends_with(".png"))
        .count();
    assert_eq!(pictures, 2);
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
