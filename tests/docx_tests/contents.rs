//! Tables of contents

use crate::common::docx::*;
use rstest::rstest;

const ARTICLE: &str = "\
= T
:toc:

Before.

== One & _two_ footnote:[A note.]

=== Deep https://example.com[link]

==== Too deep

[discrete]
== Discrete

[appendix]
== Extra
";

/// The style and text of each paragraph in the content control, which is Word's for a table of
/// contents
fn contents(adoc: &str) -> Vec<(String, String)> {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let Some(control) = doc.descendants().find(|n| n.tag_name().name() == "sdt") else {
        return vec![];
    };
    assert_eq!(
        val(control, "docPartGallery").as_deref(),
        Some("Table of Contents")
    );
    control
        .descendants()
        .filter(|n| n.tag_name().name() == "p")
        .map(|p| {
            let text = p
                .descendants()
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text())
                .collect();
            (val(p, "pStyle").unwrap_or_default(), text)
        })
        .collect()
}

fn owned(expected: &[(&str, &str)]) -> Vec<(String, String)> {
    expected
        .iter()
        .map(|(style, text)| (style.to_string(), text.to_string()))
        .collect()
}

/// The field's instructions, if there is one
fn field(adoc: &str) -> Option<String> {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    doc.descendants()
        .find(|n| n.tag_name().name() == "instrText")
        .and_then(|n| n.text())
        .map(str::to_string)
}

#[test]
fn test_contents_entries() {
    assert_eq!(
        contents(ARTICLE),
        owned(&[
            ("TOCHeading", "Table of Contents"),
            ("TOC1", "One & two "),
            ("TOC2", "Deep link"),
            ("TOC1", "Appendix A: Extra"),
            ("No Spacing", ""),
        ])
    );
}

/// Word fills in the field, which is marked as out of date, when it opens the file
#[test]
fn test_contents_field() {
    assert_eq!(field(ARTICLE).as_deref(), Some(r#"TOC \o "1-2" \h \z"#));
    let document = rendered_docx_part(ARTICLE, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let marks: Vec<(String, String)> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "fldChar")
        .map(|n| {
            let attr = |name: &str| {
                n.attributes()
                    .find(|a| a.name() == name)
                    .map_or_else(String::new, |a| a.value().to_string())
            };
            (attr("fldCharType"), attr("dirty"))
        })
        .collect();
    assert_eq!(
        marks,
        owned(&[("begin", "true"), ("separate", "false"), ("end", "false")])
    );
}

/// The entries go where their headings are
#[test]
fn test_contents_links() {
    let bookmarks = bookmarks(ARTICLE);
    let targets: Vec<String> = links(ARTICLE)
        .into_iter()
        .filter(|(target, _)| target.starts_with('#'))
        .map(|(target, _)| {
            let (_, heading) = bookmarks.iter().find(|(name, _)| *name == target).unwrap();
            heading.clone()
        })
        .collect();
    assert_eq!(targets, ["One & two ", "Deep link", "Appendix A: Extra"]);
}

/// In a book with parts, they have the top heading level, so there is one level more
#[rstest]
#[case::parts("= P\n\n== C\n\n=== S\n\n==== Too deep\n", 3, &["P", "C", "S"])]
#[case::no_parts("== C\n\n=== S\n\n==== Too deep\n", 2, &["C", "S"])]
fn test_contents_of_a_book(#[case] body: &str, #[case] deepest: usize, #[case] listed: &[&str]) {
    let adoc = format!("= T\n:doctype: book\n:toc:\n\n{body}");
    assert_eq!(field(&adoc), Some(format!(r#"TOC \o "1-{deepest}" \h \z"#)));
    let entries: Vec<String> = contents(&adoc)
        .into_iter()
        .filter(|(style, _)| style.starts_with("TOC") && style != "TOCHeading")
        .map(|(_, text)| text)
        .collect();
    assert_eq!(entries, listed);
}

#[test]
fn test_contents_macro() {
    let adoc = "= T\n:toc: macro\n\n== One\n\n.Look _here_\ntoc::[levels=1]\n\n=== Two\n";
    assert_eq!(field(adoc).as_deref(), Some(r#"TOC \o "1-1" \h \z"#));
    assert_eq!(
        contents(adoc),
        owned(&[
            ("TOCHeading", "Look here"),
            ("TOC1", "One"),
            ("No Spacing", ""),
        ])
    );
}

/// Where the contents go, by the text of the paragraphs around them
#[rstest]
#[case::header(":toc:", &["T", "Table of Contents", "One", "Before.", "One"])]
#[case::preamble(":toc: preamble", &["T", "Before.", "Table of Contents", "One", "One"])]
#[case::macro_not_there(":toc: macro", &["T", "Before.", "One"])]
fn test_contents_placement(#[case] attribute: &str, #[case] expected: &[&str]) {
    let adoc = format!("= T\n{attribute}\n\nBefore.\n\n== One\n");
    let lines: Vec<String> = lines_and_keeps(&adoc)
        .into_iter()
        .map(|(text, _)| text)
        .filter(|text| !text.is_empty())
        .collect();
    assert_eq!(lines, expected);
}

/// `toc::[]` with nothing to say what it is writes nothing
#[test]
fn test_contents_macro_without_attribute() {
    assert_eq!(field("= T\n\ntoc::[]\n\n== One\n"), None);
}

/// The contents stay in the box they are written in
#[test]
fn test_contents_in_a_sidebar() {
    let document = rendered_docx_part(
        "= T\n:toc: macro\n\n****\ntoc::[]\n****\n\n== One\n",
        "word/document.xml",
    );
    let doc = roxmltree::Document::parse(&document).unwrap();
    let control = doc
        .descendants()
        .find(|n| n.tag_name().name() == "sdt")
        .unwrap();
    assert!(control.ancestors().any(|n| n.tag_name().name() == "tc"));
}

/// The numbers that `:sectnums:` asks for are part of the headings, and so of the table of contents
#[test]
fn test_section_numbers() {
    let adoc = "= T\n:sectnums:\n:toc:\n\n== One\n\n=== Sub\n";
    assert_eq!(
        contents(adoc),
        owned(&[
            ("TOCHeading", "Table of Contents"),
            ("TOC1", "1. One"),
            ("TOC2", "1.1. Sub"),
            ("No Spacing", ""),
        ])
    );
    let texts: Vec<String> = rendered_docx_runs(adoc)
        .iter()
        .map(|runs| runs.iter().map(|run| run.text.as_str()).collect())
        .collect();
    // in the table of contents, and as the heading
    assert_eq!(texts.iter().filter(|text| *text == "1.1. Sub").count(), 2);
}

/// The texts of the paragraphs that start a page
fn page_starts(adoc: &str) -> Vec<String> {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    doc.descendants()
        .filter(|n| n.tag_name().name() == "p")
        .filter(|p| {
            p.descendants()
                .any(|n| n.tag_name().name() == "pageBreakBefore")
        })
        .map(|p| {
            p.descendants()
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text())
                .collect()
        })
        .collect()
}

/// In a book, what comes after the contents starts a page, whether it is a chapter or not
#[rstest]
#[case::text("Before.\n\n== One\n", &["Before.", "One"])]
#[case::chapter("== One\n\ntext\n", &["One"])]
fn test_book_text_starts_a_page_after_the_contents(#[case] body: &str, #[case] expected: &[&str]) {
    let starts = page_starts(&format!("= T\n:doctype: book\n:toc:\n\n{body}"));
    let after: Vec<&String> = starts
        .iter()
        .filter(|text| *text != "Table of Contents")
        .collect();
    assert_eq!(after, expected);
}

/// A `toc::[]` macro can have a title of its own, and an ID to link to
#[test]
fn test_contents_macro_title_and_id() {
    let adoc = "= T\n:toc: macro\n\n[#here]\ntoc::[title=\"Inside & out\"]\n\nSee <<here,it>>.\n\n== One\n";
    assert_eq!(
        contents(adoc)[0],
        ("TOCHeading".to_string(), "Inside & out".to_string())
    );
    let (target, _) = links(adoc)
        .into_iter()
        .find(|(_, text)| text == "it")
        .unwrap();
    assert!(
        bookmarks(adoc).contains(&(target, "Inside & out".to_string())),
        "{:?}",
        bookmarks(adoc)
    );
}

/// A link in a heading is only text in the contents, so it doesn't look like a link there
#[test]
fn test_contents_have_no_link_style() {
    let document = rendered_docx_part(ARTICLE, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let style_of_link = |inside: &str| {
        doc.descendants()
            .filter(|n| n.tag_name().name() == "r")
            .filter(|r| r.descendants().any(|n| n.text() == Some("link")))
            .find(|r| r.ancestors().any(|n| n.tag_name().name() == "sdt") == (inside == "contents"))
            .map(|r| val(r, "rStyle"))
            .expect("no such text")
    };
    assert_eq!(style_of_link("contents"), None);
    assert!(style_of_link("text").is_some());
}
