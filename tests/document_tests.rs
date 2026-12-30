use std::{fs, path::PathBuf};

use asciidocr::{
    backends::htmlbook::render_htmlbook_embedded,
    graph::{
        asg::{Asg, Doctype},
        blocks::Block,
        inlines::Inline,
    },
    parser::Parser,
    scanner::Scanner,
};
use common::{
    assert_parsed_doc_matches_expected_asg, assert_parsed_doc_matches_expected_asg_from_str,
};
use rstest::rstest;

pub mod common;

#[test]
/// Test that we pull reference text from the target into reference as an inline
fn test_reference_test_insertion() {
    let fn_pattern = "documents/references-titles";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Test that we pull reference text from the target into reference as an inline but when it's an
/// include
fn test_reference_test_in_include() {
    let fn_pattern = "documents/references-include-fig";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Test that we pull reference text from the target into reference as an inline but when it's an
/// include
fn test_nested_includes() {
    let fn_pattern = "documents/nested-includes";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Test that we pull reference text from the target into reference as an inline but when it's an
/// include
fn test_title_only() {
    let fn_pattern = "documents/title-only";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Test dangling spans in title
fn test_title_dangling_span() {
    let fn_pattern = "documents/title-dangling-span";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
///Smoke test for "have we covered enough" -- will be added to as we go along and do not panic
fn test_targeted_coverage() {
    let adoc_fn = "tests/data/documents/minimum.adoc";
    let _ = Parser::new(PathBuf::from(adoc_fn)).parse(Scanner::new(
        &fs::read_to_string(adoc_fn).expect("Unable to find adoc"),
    ));
}

/// The AsciiDoc TCK's header test (tests/block/header/attribute-entries-below-title), with its
/// expected ASG as it is
#[test]
fn test_tck_attribute_entries_below_title() {
    assert_parsed_doc_matches_expected_asg_from_str(
        "= Document Title\n:icons: font\n:toc:\n",
        r#"{
  "name": "document",
  "type": "block",
  "attributes": { "icons": "font", "toc": "" },
  "header": {
    "title": [
      {
        "name": "text",
        "type": "string",
        "value": "Document Title",
        "location": [{ "line": 1, "col": 3 }, { "line": 1, "col": 16 }]
      }
    ],
    "location": [{ "line": 1, "col": 1 }, { "line": 3, "col": 5 }]
  },
  "location": [{ "line": 1, "col": 1 }, { "line": 3, "col": 5 }]
}"#,
    );
}

/// The author and revision lines under the title: authors go in the header (as the ASG schema
/// has them); the revision has no place in the ASG; and the attributes they imply (`author`,
/// `revnumber`, ...) work in references, but aren't listed with the document's own attributes
#[test]
fn test_author_and_revision_lines() {
    let asg = common::parsed_asg(
        "= Document Title\nJane Q. Doe <jane@example.com>; John Smith\nv1.2, 2026-01-15: A remark\n:description: About things\n\nBy {author}, version {revnumber} of {revdate}.\n",
    );
    let header = &asg["header"];
    assert_eq!(header["title"][0]["value"], "Document Title", "{header}");
    assert_eq!(
        header["authors"],
        serde_json::json!([
            {
                "fullname": "Jane Q. Doe",
                "initials": "JQD",
                "firstname": "Jane",
                "middlename": "Q.",
                "lastname": "Doe",
                "address": "jane@example.com"
            },
            {
                "fullname": "John Smith",
                "initials": "JS",
                "firstname": "John",
                "lastname": "Smith"
            }
        ])
    );
    assert_eq!(
        asg["attributes"],
        serde_json::json!({ "description": "About things" })
    );
    assert_eq!(
        body_text(
            "= T\nJane Q. Doe <jane@example.com>\nv1.2, 2026-01-15\n\nBy {author}, version {revnumber} of {revdate}.\n"
        ),
        "By Jane Q. Doe, version 1.2 of 2026-01-15."
    );
}

/// The forms of an author line and a revision line, as Asciidoctor reads them
#[rstest]
#[case::one_name("= T\nCher\n", "Cher", "C")]
#[case::underscored_name("= T\nMary_Ann Smith\n", "Mary Ann Smith", "MS")]
#[case::more_than_three_names("= T\nA B C D\n", "A B C D", "A")]
fn test_author_names(#[case] adoc: &str, #[case] fullname: &str, #[case] initials: &str) {
    let asg = common::parsed_asg(adoc);
    let author = &asg["header"]["authors"][0];
    assert_eq!(author["fullname"], fullname, "{author}");
    assert_eq!(author["initials"], initials, "{author}");
}

#[rstest]
#[case::number_only("= T\nJane Doe\nv1.0\n\n{revnumber}|{revdate}\n", "1.0|{revdate}")]
#[case::date_only(
    "= T\nJane Doe\n2026-01-15\n\n{revnumber}|{revdate}\n",
    "{revnumber}|2026-01-15"
)]
#[case::number_and_date(
    "= T\nJane Doe\nv1.0, 2026-01-15\n\n{revnumber}|{revdate}\n",
    "1.0|2026-01-15"
)]
#[case::remark("= T\nJane Doe\nv1.0, 2026-01-15: Fixed\n\n{revremark}\n", "Fixed")]
fn test_revision_line(#[case] adoc: &str, #[case] text: &str) {
    assert_eq!(body_text(adoc), text);
}

/// The text of a document's first block (after its header)
fn body_text(adoc: &str) -> String {
    let asg = common::parsed_asg(adoc);
    asg["blocks"][0]["inlines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|inline| inline["value"].as_str())
        .collect()
}

/// `:author:` and `:email:` attribute entries in the header stand in for an author line
#[test]
fn test_author_attribute_entries() {
    let adoc =
        "= T\n:author: Jane Q. Doe\n:email: jane@example.com\n\nBy {author} ({authorinitials}).\n";
    let asg = common::parsed_asg(adoc);
    assert_eq!(asg["header"]["authors"][0]["fullname"], "Jane Q. Doe");
    assert_eq!(asg["header"]["authors"][0]["address"], "jane@example.com");
    assert_eq!(body_text(adoc), "By Jane Q. Doe (JQD).");
}

/// Words are counted as LibreOffice counts them (the numbers in the first group are what it
/// reports for the same text)
#[rstest]
#[case::plain("one two three", 3)]
#[case::em_dash("one—two three", 3)]
#[case::spaced_em_dash("one — two", 2)]
#[case::en_dash("1914–1918 war", 3)]
#[case::hyphen("well-known e-mail", 2)]
#[case::lone_punctuation("a & b ! ?", 5)]
#[case::url("see http://example.com/a-b?c=d now", 3)]
#[case::quote_after_dash("“wait—” she said", 4)]
#[case::no_break_space("a\u{a0}b", 2)]
#[case::zero_width_space("a\u{200b}b", 1)]
#[case::chinese("中文字符 test", 5)]
#[case::chinese_punctuation("中文，中文。", 6)]
#[case::kana("コーヒー", 4)]
#[case::hangul("한국어 단어", 5)]
#[case::among_latin("abc中def", 3)]
// the same rules, for what AsciiDoc makes of the source
#[case::blocks("one\n\ntwo\n\nthree\n\n* four\n* five\n", 5)]
#[case::title_and_sections("= Title Here\n\n== A Section\n\nbody\n", 5)]
#[case::dash_replacement("one -- two", 2)]
#[case::apostrophe("it's don't", 2)]
#[case::formatting("a *bold*, _word_ and **in**side", 5)]
#[case::character_reference("a&#8212;b &amp; c&nbsp;d", 5)]
#[case::line_break("one +\ntwo", 2)]
#[case::link_text("see link:a.html[the page] now", 4)]
#[case::bare_link("see http://example.com now", 3)]
#[case::footnote("word.footnote:[A note.] more", 4)]
#[case::inline_image("a image:i.png[alt text] b", 2)]
#[case::description_list("term one:: the description", 4)]
#[case::table("|===\n|one two |three\n|===\n", 3)]
#[case::block_titles(".A title\n====\ninside\n====\n", 3)]
#[case::listing("----\nlet x = 1;\n----\n", 4)]
#[case::passthrough("++++\n<p class=\"a b\">raw words</p>\n++++\n", 2)]
#[case::comments("// not this\none\n\n////\nnor this\n////\n", 1)]
#[case::dash_replacement_unspaced("one--two", 2)]
#[case::dash_replacement_at_end("wait--\n\nthen", 2)]
#[case::inline_passthrough("a pass:[<b class=\"x y\">bold</b>] word", 3)]
#[case::xref_to_a_title("== Two Words\n\nsee <<_two_words>>", 5)]
#[case::several_terms("one::\ntwo:: three\n", 3)]
#[case::image_caption(".A caption\nimage::i.png[alt text]\n", 2)]
#[case::list_title(".A title\n* item\n", 3)]
#[case::footnote_before_a_period("One text.footnote:[A note].\n", 4)]
#[case::footnote_in_a_word("oneXfootnote:[a]more *two*footnote:[b]_x_\n", 4)]
fn test_word_count(#[case] adoc: &str, #[case] expected: usize) {
    let graph = Parser::default()
        .parse(Scanner::new(adoc))
        .expect("Unable to parse");
    assert_eq!(graph.word_count(), expected);
}

/// Markup in the document title stays in the title, and the author line under it is still read
#[rstest]
#[case::footnote("T footnote:[A note.]")]
#[case::footnote_then_text("T footnote:[A note.] and more")]
#[case::footnote_first("footnote:[A note.] T")]
#[case::link_macro("T link:a.html[a link]")]
#[case::url("T http://example.com[a link]")]
#[case::bare_url("T at http://example.com")]
#[case::cross_reference("T <<somewhere,there>>")]
#[case::image("T image:a.png[alt]")]
#[case::passthrough("T pass:[<b>p</b>]")]
#[case::code("T `code`")]
#[case::unconstrained_code("T``co``de")]
#[case::superscript("T^up^")]
#[case::subscript("T~down~")]
#[case::curly_quotes("\"`T`\" and '`U`'")]
fn test_markup_in_the_title(#[case] title: &str) {
    let adoc = format!("= {title}\nJane Smith\n\nbody\n");
    let graph = Parser::new_no_target_resolution(PathBuf::from("a.adoc"))
        .parse(Scanner::new(&adoc))
        .expect("Unable to parse");
    let header = graph.header.as_ref().expect("No header");
    let authors = header.authors.as_ref().expect("No authors");
    assert_eq!(authors[0].fullname, "Jane Smith");
    assert_eq!(common::top_level_block_names(&adoc), ["paragraph"]);
    assert_eq!(graph.blocks[0].inlines().len(), 1);
}

/// After the title, markup on a line of its own still ends the header, as the first of the body
#[test]
fn test_markup_after_the_header_lines_is_body_text() {
    let adoc = "= T\nJane Smith\nv1\nlink:a.html[a link]\n";
    let graph = Parser::new_no_target_resolution(PathBuf::from("a.adoc"))
        .parse(Scanner::new(adoc))
        .expect("Unable to parse");
    assert_eq!(graph.header.as_ref().expect("No header").title.len(), 1);
    assert_eq!(common::top_level_block_names(adoc), ["paragraph"]);
}

/// The document type comes from a `:doctype:` entry in the header, with or without a title; as
/// in Asciidoctor, one further down changes nothing
#[rstest]
#[case::by_default("= T\n\nx\n", Doctype::Article)]
#[case::no_header("x\n", Doctype::Article)]
#[case::under_the_title("= T\n:doctype: book\n\nx\n", Doctype::Book)]
#[case::above_the_title(":doctype: book\n= T\n\nx\n", Doctype::Book)]
#[case::after_the_author("= T\nAn Author\n:doctype: book\n\nx\n", Doctype::Book)]
#[case::without_a_title(":doctype: book\n\n== A\n", Doctype::Book)]
#[case::after_a_comment("// c\n\n:doctype: book\n\nx\n", Doctype::Book)]
#[case::header_ends_the_document("= T\n:doctype: book\n", Doctype::Book)]
#[case::article("= T\n:doctype: article\n\nx\n", Doctype::Article)]
#[case::unset("= T\n:doctype: book\n:doctype!:\n\nx\n", Doctype::Article)]
#[case::after_the_header("= T\n\n:doctype: book\n\nx\n", Doctype::Article)]
#[case::after_text("= T\n\ntext\n\n:doctype: book\n", Doctype::Article)]
#[case::in_the_first_paragraph("text\n:doctype: book\n", Doctype::Article)]
#[case::after_a_section("== A\n\n:doctype: book\n", Doctype::Article)]
#[case::unsupported("= T\n:doctype: manpage\n\nx\n", Doctype::Article)]
fn document_type(#[case] adoc: &str, #[case] expected: Doctype) {
    let graph: Asg = adoc.parse().expect("Failed to parse document");
    assert_eq!(graph.doctype, expected);
}

/// A parser used again forgets the last document's type
#[test]
fn document_type_is_each_documents_own() {
    let mut parser = Parser::default();
    for (adoc, expected) in [
        (":doctype: book\n\nx\n", Doctype::Book),
        ("x\n", Doctype::Article),
    ] {
        let graph = parser.parse(Scanner::new(adoc)).expect("Failed to parse");
        assert_eq!(graph.doctype, expected);
    }
}

/// Each section's kind, level, generated ID and label, in document order, with its subsections
/// in parentheses
fn sections(adoc: &str) -> String {
    fn outline(blocks: &[Block]) -> String {
        blocks
            .iter()
            .filter_map(|block| {
                let Block::Section(section) = block else {
                    return None;
                };
                let mut text = format!(
                    "{:?}{} {}",
                    section.kind,
                    section.level,
                    block.section_id().unwrap_or_default()
                );
                if let Some(caption) = section.caption() {
                    text.push_str(&format!(" {caption:?}"));
                }
                let inner = outline(&section.blocks);
                if !inner.is_empty() {
                    text.push_str(&format!(" ({inner})"));
                }
                Some(text)
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
    let graph: Asg = adoc.parse().expect("Failed to parse document");
    outline(&graph.blocks)
}

/// Sections are classified as Asciidoctor classifies them
#[rstest]
#[case::article("== A\n\n=== B\n", "Section1 _a (Section2 _b)")]
#[case::parts_and_chapters(
    "= Book\n:doctype: book\n\n= P\n\n== C\n\n=== S\n\n= Q\n\n== D\n",
    "Part0 _p (Chapter1 _c (Section2 _s)), Part0 _q (Chapter1 _d)"
)]
#[case::chapters_alone(":doctype: book\n\n== C\n\n== D\n", "Chapter1 _c, Chapter1 _d")]
#[case::special_sections(
    ":doctype: book\n\n[preface]\n== A\n\n[dedication]\n== B\n\n[glossary]\n== C\n\n[bibliography]\n== D\n\n[index]\n== E\n\n[colophon]\n== F\n\n[acknowledgments]\n== G\n",
    "Preface1 _a, Dedication1 _b, Glossary1 _c, Bibliography1 _d, Index1 _e, Colophon1 _f, Acknowledgments1 _g"
)]
#[case::other_styles(
    ":doctype: book\n\n[abstract]\n== A\n\n[mystery]\n== B\n\n[discrete]\n== C\n",
    "Chapter1 _a, Chapter1 _b"
)]
#[case::style_with_shorthand_or_more(
    ":doctype: book\n\n[preface%opt]\n== A\n\n[preface,foo=bar]\n== B\n",
    "Preface1 _a, Preface1 _b"
)]
#[case::level_zero_special_sections(
    "= Book\n:doctype: book\n\n[preface]\n= A\n\np\n\n=== Sub\n\n== B\n\n= P\n\n== C\n\n[appendix]\n= D\n\n== E\n",
    "Preface1 _a (Section2 _sub), Chapter1 _b, Part0 _p (Chapter1 _c), Appendix1 _d \"Appendix A: \", Chapter1 _e"
)]
#[case::level_zero_abstract("= Book\n:doctype: book\n\n[abstract]\n= A\n", "Chapter1 _a")]
#[case::appendixes(
    "= Book\n:doctype: book\n\n= P\n\n[appendix]\n== A\n\n=== S\n\n[appendix]\n== B\n",
    "Part0 _p (Appendix1 _a \"Appendix A: \" (Section2 _s), Appendix1 _b \"Appendix B: \")"
)]
#[case::appendix_in_an_article(
    "[appendix]\n== A\n\n[appendix]\n=== B\n",
    "Appendix1 _a \"Appendix A: \" (Appendix2 _b \"Appendix B: \")"
)]
#[case::appendix_caption(
    "= T\n:appendix-caption: Annex\n\n[appendix]\n== A\n",
    "Appendix1 _a \"Annex A: \""
)]
#[case::no_appendix_caption(
    "= T\n:appendix-caption!:\n\n[appendix]\n== A\n",
    "Appendix1 _a \"A. \""
)]
#[case::empty_appendix_caption(
    "= T\n:appendix-caption:\n\n[appendix]\n== A\n",
    "Appendix1 _a \"A. \""
)]
#[case::level_offset(
    ":doctype: book\n:leveloffset: -1\n\n== P\n\n=== C\n",
    "Part0 _p (Chapter1 _c)"
)]
fn section_kinds(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(sections(adoc), expected);
}

/// With includes turned off, nothing is read, even from a file that is there, and the include
/// is reported as left out
#[test]
fn test_includes_can_be_turned_off() {
    let directory = tempfile::tempdir().unwrap();
    let part = directory.path().join("part.adoc");
    fs::write(&part, "Secret.\n").unwrap();
    let adoc = format!(
        "Before.\n\ninclude::{}[leveloffset=+1]\n\n== After\n",
        part.display()
    );
    let mut parser = Parser::new(directory.path().join("main.adoc"));
    parser.read_includes = false;
    // the setting lasts from one document to the next
    for _ in 0..2 {
        let graph = parser.parse(Scanner::new(&adoc)).expect("Failed to parse");
        let text = format!("{:?}", graph.blocks);
        assert!(!text.contains("Secret"), "{text}");
        // the include's level offset doesn't outlive it
        let Some(Block::Section(section)) = graph.blocks.last() else {
            panic!("Expected a section: {text}");
        };
        assert_eq!(section.level, 1);
        assert!(parser.included_files().is_empty());
        let skipped = parser.unresolved_includes();
        assert_eq!(skipped.len(), 1);
        assert_eq!(skipped[0].line, 3);
    }
}

/// Like Asciidoctor, an include is only one at the start of a line: in a table cell, or in a cross
/// reference's text, it is text, and the file is not read
#[rstest]
#[case::cell_on_its_own_line("|===\n|include::part.adoc[]\n|===\n")]
#[case::cell_after_another("|===\n|x |include::part.adoc[]\n|===\n")]
#[case::xref_text("See <<a,include::part.adoc[]>>.\n\n[[a]]\nTarget.\n")]
fn test_include_not_at_line_start_is_text(#[case] adoc: &str) {
    let directory = tempfile::tempdir().unwrap();
    fs::write(directory.path().join("part.adoc"), "Secret.\n").unwrap();
    let mut parser = Parser::new(directory.path().join("main.adoc"));
    let graph = parser.parse(Scanner::new(adoc)).expect("Failed to parse");
    let text = format!("{:?}", graph.blocks);
    assert!(!text.contains("Secret"), "{text}");
    assert!(text.contains("include::part.adoc[]"), "{text}");
    assert!(parser.included_files().is_empty());
    assert!(parser.unresolved_includes().is_empty());
}

/// A missing file is no error when includes are off
#[test]
fn test_missing_include_with_includes_off() {
    let mut parser = Parser::default();
    parser.read_includes = false;
    parser
        .parse(Scanner::new("include::no-such-file.adoc[]\n"))
        .expect("Failed to parse");
}

/// Appendix letters carry on past Z
#[test]
fn many_appendixes() {
    let adoc: String = (0..28)
        .map(|n| format!("[appendix]\n== A{n}\n\n"))
        .collect();
    let outline = sections(&adoc);
    assert!(outline.contains("_a25 \"Appendix Z: \""), "{outline}");
    assert!(outline.ends_with("_a27 \"Appendix AB: \""), "{outline}");
}

/// A parser's own attributes are for every document it parses, and the document's are not
#[test]
fn test_set_attributes_are_kept_between_documents() {
    let mut parser = asciidocr::parser::Parser::default();
    parser.set_attribute("x", Some("1"), true);
    let mut text = |adoc| {
        let graph = parser
            .parse(asciidocr::scanner::Scanner::new(adoc))
            .expect("Failed to parse document");
        graph.blocks[0].block_text().trim().to_string()
    };
    assert_eq!(text(":x: 2\n:y: 3\n\n{x} {y}\n"), "2 3");
    assert_eq!(text("{x} {y}\n"), "1 {y}");
}

/// What one backend set is forgotten when another is set
#[cfg(all(feature = "docx", feature = "json"))]
#[test]
fn test_setting_another_backend() {
    use asciidocr::backends::Backends;

    let adoc = "{backend} {basebackend}\nifdef::backend-html5[html5]\n\
                ifdef::backend-htmlbook[htmlbook]\nifdef::basebackend-html[web]\n";
    let text = |parser: &mut Parser| {
        let graph = parser
            .parse(Scanner::new(adoc))
            .expect("Failed to parse document");
        graph.blocks[0].block_text().trim().to_string()
    };

    let mut parser = Parser::default();
    parser.set_backend(&Backends::Htmlbook);
    parser.set_backend(&Backends::Docx);
    assert_eq!(text(&mut parser), "docx docx");
    parser.set_backend(&Backends::Json);
    assert_eq!(text(&mut parser), "{backend} {basebackend}");

    // what the caller has set since isn't the backend's to forget
    let mut parser = Parser::default();
    parser.set_backend(&Backends::Htmlbook);
    parser.set_attribute("backend", Some("mine"), false);
    parser.set_attribute("backend-htmlbook", Some(""), false);
    parser.set_backend(&Backends::Json);
    assert_eq!(text(&mut parser), "mine {basebackend}\nhtmlbook");
}

/// An include's file and options can be in attributes
#[test]
fn test_attributes_in_includes() {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    std::fs::create_dir(dir.path().join("parts")).expect("Unable to make a directory");
    std::fs::write(dir.path().join("parts/a.adoc"), "one\ntwo\nthree\n")
        .expect("Unable to write a file");
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(
            ":dir: parts\n:which: 2\n\ninclude::{dir}/a.adoc[lines={which}]\n",
        ))
        .expect("Failed to parse document");
    assert_eq!(graph.blocks[0].block_text().trim(), "two");
}

/// An attribute that is unset isn't one of the document's attributes, by any name
#[rstest]
#[case::set("", serde_json::json!({"foo": "1"}))]
#[case::unset(":foo!:\n", serde_json::json!({}))]
#[case::unset_the_other_way(":!foo:\n", serde_json::json!({}))]
#[case::set_again(":foo!:\n:foo: 2\n", serde_json::json!({"foo": "2"}))]
fn test_unset_attributes(#[case] entries: &str, #[case] expected: serde_json::Value) {
    let asg = common::parsed_asg(&format!("= T\n:foo: 1\n{entries}\nb\n"));
    assert_eq!(asg["attributes"], expected);
}

/// A program can change a paragraph's text between parsing and rendering (#53)
#[test]
fn test_change_a_paragraphs_inlines() {
    let mut graph = Parser::new_no_target_resolution(PathBuf::from("-"))
        .parse(Scanner::new("Some image:pic.png[] here.\n"))
        .expect("Failed to parse document");
    let Some(Block::LeafBlock(paragraph)) = graph.blocks.first_mut() else {
        panic!("Expected a paragraph");
    };
    for inline in paragraph.inlines_mut() {
        if let Inline::InlineRef(image) = inline {
            image.target = format!("images/{}", image.target);
        }
    }
    let html = render_htmlbook_embedded(&graph).expect("Failed to render");
    assert!(html.contains("src=\"images/pic.png\""), "{html}");
}
