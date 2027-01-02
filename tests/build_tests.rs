//! Graphs made with the builder rather than the parser, which have to give what the same document
//! in AsciiDoc does, in every backend
#![cfg(all(feature = "docx", feature = "term"))]
pub mod common;

use std::io::Read;
use std::path::PathBuf;

use asciidocr::backends::asciidoctor::render_asciidoctor_html_embedded;
use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
use asciidocr::backends::htmlbook::{render_htmlbook, render_htmlbook_embedded};
use asciidocr::backends::term::{TermOptions, render_term};
use asciidocr::errors::BuildError;
use asciidocr::graph::asg::Asg;
use asciidocr::graph::build::{
    Block, DocumentBuilder, HorizontalAlignment, Inline, ListItem, TableRow,
};
use asciidocr::parser::Parser;
use asciidocr::scanner::Scanner;
use pretty_assertions::assert_eq;
use rstest::rstest;
use serde_json::{Value, json};

fn parsed(adoc: &str) -> Asg {
    Parser::new_no_target_resolution(PathBuf::new())
        .parse(Scanner::new(adoc))
        .expect("Failed to parse document")
}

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

/// The text of every part of the DOCX file, by name
fn docx_parts(graph: &Asg, options: &DocxOptions) -> Vec<(String, String)> {
    let bytes = render_docx_to_bytes(graph, options).expect("Failed to render docx");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let names: Vec<String> = archive
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names
        .into_iter()
        // (when it was made)
        .filter(|name| !name.starts_with("docProps"))
        .map(|name| {
            let mut xml = String::new();
            let mut part = archive.by_name(&name).unwrap();
            part.read_to_string(&mut xml).unwrap();
            drop(part);
            (name, xml)
        })
        .collect()
}

fn docx_text(graph: &Asg) -> String {
    let parts = docx_parts(graph, &DocxOptions::default());
    let (_, xml) = parts
        .iter()
        .find(|(name, _)| name == "word/document.xml")
        .unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    doc.descendants()
        .filter(|node| node.tag_name().name() == "t")
        .filter_map(|node| node.text())
        .collect()
}

fn assert_same_as_parsed(built: &Asg, adoc: &str) {
    let parsed = parsed(adoc);
    assert_eq!(
        without_locations(json!(built)),
        without_locations(json!(parsed))
    );
    assert_eq!(
        render_htmlbook(built).unwrap(),
        render_htmlbook(&parsed).unwrap()
    );
    assert_eq!(
        render_asciidoctor_html_embedded(built).unwrap(),
        render_asciidoctor_html_embedded(&parsed).unwrap()
    );
    let options = TermOptions::default();
    assert_eq!(
        render_term(built, &options).unwrap(),
        render_term(&parsed, &options).unwrap()
    );
    let mut options = DocxOptions::default();
    for title_page in [false, true] {
        options.title_page = title_page;
        assert_eq!(docx_parts(built, &options), docx_parts(&parsed, &options));
    }
    assert_eq!(built.word_count(), parsed.word_count());
}

fn text(text: &str) -> [Inline; 1] {
    [Inline::text(text)]
}

fn section(level: usize, title: &str) -> Block {
    Block::section(level, text(title), [])
}

/// A document of these blocks
fn document(blocks: impl IntoIterator<Item = Block>) -> DocumentBuilder {
    let mut document = DocumentBuilder::new();
    for block in blocks {
        document.push(block);
    }
    document
}

#[test]
fn test_formatting() {
    let built = document([Block::paragraph([
        Inline::strong(text("a")),
        Inline::text(" "),
        Inline::emphasis([
            Inline::text("b "),
            Inline::code(text("c")),
            Inline::text(" b"),
        ]),
        Inline::text(" "),
        Inline::highlight(text("d")),
        Inline::text(" "),
        Inline::superscript(text("e")),
        Inline::text(" "),
        Inline::subscript(text("f")),
        Inline::text(" "),
        Inline::styled("line-through", text("g")),
        Inline::text(" h"),
    ])]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "*a* _b `c` b_ #d# ^e^ ~f~ [.line-through]#g# h\n",
    );
}

#[test]
fn test_line_break() {
    let built = document([Block::paragraph([
        // (the parser keeps the whitespace around it, which doesn't show)
        Inline::text("one "),
        Inline::line_break(),
        Inline::text("\ntwo"),
    ])]);
    assert_same_as_parsed(&built.finish().unwrap(), "one +\ntwo\n");
}

#[test]
fn test_links_and_cross_references() {
    let built = document([
        Block::section(
            1,
            text("Lights"),
            [Block::paragraph([
                Inline::link("https://x.com/?a=1&b=2", text("a link")),
                Inline::text(", "),
                Inline::link("https://x.com", []),
                Inline::text(", "),
                Inline::cross_reference("_bells", []),
                Inline::text(", "),
                Inline::cross_reference("given", text("text")),
                Inline::text("."),
            ])],
        ),
        section(1, "Bells"),
        section(1, "Horns").with_id("given"),
    ]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "== Lights\n\nhttps://x.com/?a=1&b=2[a link], https://x.com, <<_bells>>, <<given,text>>.\n\n\
         == Bells\n\n[[given]]\n== Horns\n",
    );
}

#[test]
fn test_footnotes() {
    let built = document([
        Block::section(
            1,
            [
                Inline::text("Lights"),
                Inline::footnote(text("In a title.")),
            ],
            [Block::paragraph([
                Inline::text("Every light"),
                Inline::footnote([
                    Inline::text("A "),
                    Inline::emphasis(text("small")),
                    Inline::text(" note, with "),
                    Inline::link("https://x.com", text("a link")),
                    Inline::text("."),
                ]),
                Inline::text(" shines."),
            ])],
        ),
        Block::paragraph([Inline::text("Another"), Inline::footnote(text("Two."))]),
    ]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "== Lightsfootnote:[In a title.]\n\n\
         Every lightfootnote:[A _small_ note, with https://x.com[a link].] shines.\n\n\
         Anotherfootnote:[Two.]\n",
    );
}

#[test]
fn test_lists() {
    let item = |words| ListItem::new(text(words), []);
    let built = document([
        Block::list([
            ListItem::new(
                [Inline::text("a "), Inline::emphasis(text("b"))],
                [
                    Block::paragraph(text("more")),
                    Block::list([
                        ListItem::new(text("c"), [Block::numbered_list(1, [item("d")])]),
                        ListItem::new(text("e"), [Block::list([item("f")])]),
                    ]),
                ],
            ),
            item("g").with_checkbox(true),
            item("h").with_checkbox(false),
        ]),
        Block::paragraph(text("between")),
        Block::numbered_list(
            3,
            [ListItem::new(
                text("i"),
                [Block::numbered_list(
                    1,
                    [ListItem::new(
                        text("j"),
                        [Block::numbered_list(1, [item("k")])],
                    )],
                )],
            )],
        ),
    ]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "* a _b_\n+\nmore\n** c\n. d\n** e\n*** f\n* [x] g\n* [ ] h\n\nbetween\n\n\
         [start=3]\n. i\n.. j\n... k\n",
    );
}

#[test]
fn test_code_quotes_and_breaks() {
    let list = Block::list([ListItem::new(
        text("a"),
        [
            Block::quote([
                Block::paragraph(text("b")),
                Block::list([ListItem::new(text("c"), [])]),
            ]),
            Block::code(None, "d"),
        ],
    )]);
    let built = document([
        Block::code(Some("rust"), "x <y>\n\n  *z*\n").with_title(text("T")),
        Block::quote([Block::paragraph(text("q"))]).with_attribution(Some("Me"), Some("Book")),
        Block::verse([
            Inline::text("a "),
            Inline::emphasis(text("b")),
            Inline::text("\n  c\n\nd"),
        ])
        .with_attribution(Some("Me"), None),
        Block::thematic_break(),
        list,
        Block::page_break(),
        Block::paragraph(text("e")),
    ]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "\
.T
[source,rust]
----
x <y>

  *z*
----

[quote,Me,Book]
____
q
____

[verse,Me]
____
a _b_
  c

d
____

'''

* a
+
____
b

* c
____
+
----
d
----

<<<

e
",
    );
}

#[test]
fn test_images() {
    let built = document([
        Block::image("p/q r.png", Some("A \"b\""))
            .with_title([Inline::text("Cap "), Inline::emphasis(text("c"))]),
        Block::image("q.png", None),
        Block::paragraph([
            Inline::text("c "),
            Inline::image("i.png", Some("alt")),
            Inline::text(" d"),
        ]),
    ]);
    // (the DOCX files have no images: a parsed document has a directory, and these aren't there)
    let built = built.finish().unwrap();
    let adoc = ".Cap _c_\nimage::p/q r.png[A \"b\"]\n\nimage::q.png[]\n\nc image:i.png[alt] d\n";
    let parsed = parsed(adoc);
    assert_eq!(
        without_locations(json!(built)),
        without_locations(json!(parsed))
    );
    assert_eq!(
        render_htmlbook(&built).unwrap(),
        render_htmlbook(&parsed).unwrap()
    );
    assert_eq!(
        render_asciidoctor_html_embedded(&built).unwrap(),
        render_asciidoctor_html_embedded(&parsed).unwrap()
    );
}

#[test]
fn test_tables() {
    use HorizontalAlignment::{Center, Left, Right};
    let row = |cells: [&str; 3]| TableRow::new(cells.map(text));
    let built = document([
        Block::table(
            [Left, Center, Right],
            Some(row(["a", "b", "c"])),
            [
                TableRow::new([
                    vec![Inline::text("d "), Inline::emphasis(text("e"))],
                    vec![],
                    vec![Inline::text("f")],
                ]),
                row(["g", "h", "i"]),
            ],
        )
        .unwrap()
        .with_title(text("T")),
        Block::table([Left], None, [TableRow::new([text("x")])]).unwrap(),
    ]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "\
.T
[cols=\"<,^,>\"]
|===
|a|b|c

|d _e_
|
|f

|g
|h
|i
|===

|===
|x
|===
",
    );
}

#[test]
fn test_table_errors() {
    let table = |columns: usize, rows: Vec<TableRow>| {
        let columns = vec![HorizontalAlignment::Left; columns];
        Block::table(columns, None, rows).unwrap_err().to_string()
    };
    assert_eq!(table(0, vec![]), "A table can't have 0 columns");
    assert_eq!(
        table(2, vec![TableRow::new([text("a")]).at_line(3)]),
        "Line 3: A row has 1 cells, but its table has 2 columns"
    );
}

/// What looks like markup is text in every backend, in code and attributes too
#[test]
fn test_text_in_blocks_is_not_markup() {
    let row = TableRow::new([text("t&copy;")]);
    let built = document([
        Block::code(None, "c&copy; <b>"),
        Block::verse(text("v&copy;")),
        Block::quote([]).with_attribution(Some("q&copy;"), None),
        Block::table([HorizontalAlignment::Left], None, [row]).unwrap(),
    ])
    .finish()
    .unwrap();
    let image = document([Block::image("a.png", Some("i&copy;"))]);
    let image = render_htmlbook_embedded(&image.finish().unwrap()).unwrap();
    assert!(image.contains("alt=\"i&amp;copy;\""), "{image}");
    for html in [
        render_htmlbook_embedded(&built).unwrap(),
        render_asciidoctor_html_embedded(&built).unwrap(),
    ] {
        for shown in [
            "c&amp;copy; &lt;b&gt;",
            "v&amp;copy;",
            "q&amp;copy;",
            "t&amp;copy;",
        ] {
            assert!(html.contains(shown), "{shown}: {html}");
        }
    }
    let term = render_term(&built, &TermOptions::default()).unwrap();
    for (backend, output) in [("docx", docx_text(&built)), ("term", term)] {
        for shown in ["c&copy; <b>", "v&copy;", "q&copy;", "t&copy;"] {
            assert!(output.contains(shown), "{backend} {shown}: {output}");
        }
    }
}

/// The HTML backends find headings' IDs by where they are too
#[test]
fn test_headings_that_are_not_sections() {
    let built = document([
        section(1, "A"),
        Block::heading(2, text("B")),
        Block::list([ListItem::new(text("c"), [Block::heading(1, text("D"))])]),
        section(1, "E"),
    ]);
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "== A\n\n[discrete]\n=== B\n\n* c\n+\n[discrete]\n== D\n\n== E\n",
    );
}

#[test]
fn test_header() {
    let mut built = document([Block::paragraph(text("a")).with_role("lead")]);
    built
        .title([Inline::text("Tide "), Inline::emphasis(text("Tables"))])
        .author("Jane Q. Doe", Some("jane@x.com"))
        .author("John Smith", None)
        .attribute("lang", "fr")
        .attribute("revnumber", "1.2");
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "= Tide _Tables_\nJane Q. Doe <jane@x.com>; John Smith\n:lang: fr\n:revnumber: 1.2\n\n[.lead]\na\n",
    );
}

/// Attributes name the author too, as they do for the parser
#[test]
fn test_author_attributes() {
    let mut built = document([]);
    built
        .title(text("T"))
        .attribute("author", "Jane Doe")
        .attribute("email", "jane@x.com");
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "= T\n:author: Jane Doe\n:email: jane@x.com\n",
    );
}

/// Blocks go in the section they come after, wherever they are added
#[test]
fn test_blocks_after_a_section_are_in_it() {
    let adoc = "before\n\n== A\n\none\n\n=== B\n\ntwo\n\n==== C\n\nthree\n\n=== D\n\nfour\n\n== E\n\nfive\n";
    let paragraph = |words| Block::paragraph(text(words));
    let flat = [
        paragraph("before"),
        section(1, "A"),
        paragraph("one"),
        section(2, "B"),
        paragraph("two"),
        section(3, "C"),
        paragraph("three"),
        section(2, "D"),
        paragraph("four"),
        section(1, "E"),
        paragraph("five"),
    ];
    assert_same_as_parsed(&document(flat.clone()).finish().unwrap(), adoc);

    let [before, _, rest @ .., e, five] = flat;
    let nested = document([before, Block::section(1, text("A"), rest), e, five]);
    assert_same_as_parsed(&nested.finish().unwrap(), adoc);
}

/// Sections are told apart though they start on the same line, as in a book made of several
/// files, or have no line. (A chapter before the part, or the part would only be taken for what it
/// is by luck)
#[rstest]
#[case::same_line(Some(1))]
#[case::no_line(None)]
fn test_book_of_several_files(#[case] line: Option<usize>) {
    let heading = |level, title| match line {
        Some(line) => section(level, title).at_line(line),
        None => section(level, title),
    };
    let paragraph = || Block::paragraph(text("text")).at_line(3);
    let mut built = document([
        heading(1, "Start"),
        paragraph(),
        heading(0, "Part"),
        paragraph(),
        heading(1, "One"),
        paragraph(),
        heading(2, "Inner"),
        paragraph(),
        heading(1, "One"),
        paragraph(),
    ]);
    built
        .title(text("Book"))
        .attribute("doctype", "book")
        .attribute("sectnums", "")
        .attribute("toc", "");
    assert_same_as_parsed(
        &built.finish().unwrap(),
        "= Book\n:doctype: book\n:sectnums:\n:toc:\n\n== Start\n\ntext\n\n= Part\n\ntext\n\n\
         == One\n\ntext\n\n=== Inner\n\ntext\n\n== One\n\ntext\n",
    );
}

#[test]
fn test_unset_attribute() {
    let mut built = document([section(1, "A")]);
    built.unset_attribute("sectids");
    assert_same_as_parsed(&built.finish().unwrap(), ":sectids!:\n\n== A\n");
}

/// What looks like markup, or a character reference, is text, in every backend
#[rstest]
#[case::name(&["&copy;"])]
#[case::ampersand(&["&amp;copy;"])]
#[case::numbers(&["&#169; &#xA9;"])]
#[case::other_characters(&["a & b < c > \"d\""])]
#[case::unknown_name(&["&nbsp;&nope;"])]
#[case::asciidoc(&["*a* {b} <<c>> it's -- (C)"])]
#[case::in_pieces(&["&co", "py;", "&", "amp;"])]
fn test_text_is_not_markup(#[case] pieces: &[&str]) {
    let expected = pieces.concat();
    let inlines = || pieces.iter().map(|piece| Inline::text(piece));
    for (place, block) in [
        ("paragraph", Block::paragraph(inlines())),
        ("code", Block::paragraph([Inline::code(inlines())])),
        ("title", Block::section(1, inlines(), [])),
        ("link", Block::paragraph([Inline::link("x", inlines())])),
    ] {
        let graph = document([block]).finish().unwrap();
        for html in [
            render_htmlbook_embedded(&graph).unwrap(),
            render_asciidoctor_html_embedded(&graph).unwrap(),
        ] {
            // (as a browser reads it)
            let page = scraper::Html::parse_fragment(&html);
            let shown: String = page.root_element().text().collect();
            assert_eq!(shown.trim(), expected, "{place}, HTML: {html}");
        }
        assert_eq!(docx_text(&graph), expected, "{place}, DOCX");
        let term = render_term(&graph, &TermOptions::default()).unwrap();
        // (which shows no-break spaces as they are)
        assert!(term.contains(&expected), "{place}, term: {term}");
    }
}

/// In a footnote too, which backends write apart from the text it is in
#[test]
fn test_footnote_text_is_not_markup() {
    let note = Inline::footnote(text("a &copy; b"));
    let graph = document([Block::paragraph([Inline::text("x"), note])])
        .finish()
        .unwrap();
    for html in [
        render_htmlbook_embedded(&graph).unwrap(),
        render_asciidoctor_html_embedded(&graph).unwrap(),
    ] {
        assert!(html.contains("a &amp;copy; b"), "{html}");
    }
    let docx = docx_parts(&graph, &DocxOptions::default());
    let (_, notes) = docx
        .iter()
        .find(|(name, _)| name == "word/footnotes.xml")
        .unwrap();
    let notes = roxmltree::Document::parse(notes).unwrap();
    let shown: String = notes
        .descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect();
    assert!(shown.contains("a &copy; b"), "{shown}");
    let term = render_term(&graph, &TermOptions::default()).unwrap();
    assert!(term.contains("a &copy; b"), "{term}");
}

/// The same goes for addresses and names, which aren't made of inlines
#[test]
fn test_strings_are_not_markup() {
    let address = "https://x.com/?a=1&copy;=2";
    let mut built = document([Block::paragraph([Inline::link(address, [])])]);
    built.title(text("T")).author("R&reg;D", None);
    let graph = built.finish().unwrap();

    let html = render_htmlbook(&graph).unwrap();
    let page = scraper::Html::parse_document(&html);
    let found = |css: &str| {
        let selector = scraper::Selector::parse(css).unwrap();
        page.select(&selector).next().expect("not in the page")
    };
    assert_eq!(found("p a").attr("href"), Some(address));
    assert_eq!(found("p a").text().collect::<String>(), address);
    assert_eq!(
        found("p[data-type=author]").text().collect::<String>(),
        "R&reg;D"
    );

    let docx = docx_parts(&graph, &DocxOptions::default());
    assert!(docx_text(&graph).contains(address));
    let (_, links) = docx
        .iter()
        .find(|(name, _)| name == "word/_rels/document.xml.rels")
        .unwrap();
    let links = roxmltree::Document::parse(links).unwrap();
    assert!(
        links
            .descendants()
            .any(|node| node.attribute("Target") == Some(address))
    );
    let term = render_term(&graph, &TermOptions::default()).unwrap();
    assert!(term.contains(address) && term.contains("R&reg;D"), "{term}");
}

/// The sections' lines are those they were given, or else the last one's, and their columns
/// count them
#[test]
fn test_sections_have_made_up_columns() {
    let graph = document([
        section(1, "A").at_line(4),
        section(2, "B"),
        section(1, "C").at_line(1),
    ])
    .finish()
    .unwrap();
    let start = |block: &asciidocr::graph::blocks::Block| {
        let start = &block.locations()[0];
        (start.line, start.col)
    };
    assert_eq!(start(&graph.blocks[0]), (4, 1));
    assert_eq!(start(&graph.blocks[0].child_blocks()[0]), (4, 2));
    assert_eq!(start(&graph.blocks[1]), (1, 3));
}

#[rstest]
#[case::too_deep(vec![section(6, "A").at_line(3)], "Line 3: A heading can't have level 6")]
#[case::part_of_an_article(vec![section(0, "A")], "Only a book can have sections with level 0")]
#[case::not_deeper(
    vec![Block::section(2, text("A"), [section(1, "B").at_line(9)])],
    "Line 9: A section with level 1 can't be in one with level 2"
)]
#[case::heading_too_high(vec![Block::heading(0, text("A"))], "A heading can't have level 0")]
#[case::section_in_a_list(
    vec![Block::list([ListItem::new(text("a"), [section(1, "B").at_line(2)])])],
    "Line 2: A section can only be in another section, or in none"
)]
fn test_section_level_errors(#[case] blocks: Vec<Block>, #[case] expected: &str) {
    let error = document(blocks).finish().expect_err("bad levels");
    assert_eq!(error.to_string(), expected);
}

#[test]
fn test_unsupported_doctype() {
    let mut built = document([]);
    built.attribute("doctype", "manpage");
    assert_eq!(
        built.finish().err(),
        Some(BuildError::Doctype("manpage".into()))
    );
}

#[test]
fn test_empty_document() {
    assert_same_as_parsed(&document([]).finish().unwrap(), "");
}

/// A file's name can have what looks like a character reference in it
#[test]
fn test_image_named_like_a_reference() {
    let dir = tempfile::tempdir().unwrap();
    image::RgbImage::new(10, 10)
        .save(dir.path().join("a&b;.png"))
        .unwrap();
    let mut document = DocumentBuilder::new();
    document.base_directory(dir.path());
    document.push(Block::image("a&b;.png", None));
    let file = render_docx_to_bytes(&document.finish().unwrap(), &DocxOptions::default()).unwrap();
    let archive = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    assert!(
        archive
            .file_names()
            .any(|name| name.unwrap().starts_with("word/media/")),
        "the image was left out"
    );
}
