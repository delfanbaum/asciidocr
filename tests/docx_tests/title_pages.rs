//! The title page, the running header and headings

use crate::common::docx::*;
use crate::common::{rendered_docx_part, rendered_docx_parts_with};
use asciidocr::backends::docx::DocxOptions;
use rstest::rstest;

/// The page number is right-aligned with paragraph justification. A text frame (`framePr`)
/// also works in Word, but LibreOffice ignores its alignment and puts the number on the left.
#[test]
fn header_page_number_is_right_justified() {
    let header = rendered_docx_part("Some text.", "word/header1.xml");
    let doc = roxmltree::Document::parse(&header).unwrap();
    let para = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "p")
        .expect("header has no paragraph");
    assert!(
        para.descendants().any(|n| n.is_element()
            && n.tag_name().name() == "instrText"
            && n.text() == Some("PAGE")),
        "{header}"
    );
    let jc = para
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "jc")
        .and_then(|n| n.attributes().find(|a| a.name() == "val"))
        .map(|a| a.value());
    assert_eq!(jc, Some("right"), "{header}");
    assert!(!header.contains("framePr"), "{header}");
    assert!(!header.contains("<w:tab"), "{header}");
}

/// Headings have outline levels, which the navigator and tables of contents go by
#[rstest]
#[case::first("== A\n", "Heading 1", "0")]
#[case::third("== A\n\n=== B\n\n==== C\n", "Heading 3", "2")]
fn headings_have_outline_levels(#[case] adoc: &str, #[case] style: &str, #[case] level: &str) {
    let properties = style_properties(adoc, style);
    let outline = format!("outlineLvl val={level}");
    assert!(properties.contains(&outline), "{properties:?}");
    let name = format!("name val={}", style.to_lowercase());
    assert!(properties.contains(&name), "{properties:?}");
}

#[rstest]
#[case::full(
    "= My Story\nJane Q. Smith <jane@example.com>\n:address: 12 Elm Street\n:address2: Springfield\n:phone: 555 0100\n\nOne two three.\n",
    &["Jane Q. Smith\t5 words", "12 Elm Street", "Springfield", "555 0100", "jane@example.com", "My Story", "by Jane Q. Smith"]
)]
#[case::two_authors(
    "= T\nAnn Lee; Bo Day\n\nword\n",
    &["Ann Lee\t2 words", "T", "by Ann Lee and Bo Day"]
)]
#[case::three_authors(
    "= T\nAnn Lee; Bo Day; Cy Fox\n\nword\n",
    &["Ann Lee\t2 words", "T", "by Ann Lee, Bo Day and Cy Fox"]
)]
#[case::no_author("= T\n\nword\n", &["\t2 words", "T"])]
fn title_pages(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(title_page(adoc, false).0, expected);
}

#[rstest]
#[case::exact(3186, false, "3,187 words")]
#[case::rounded(3186, true, "about 3,200 words")]
#[case::rounded_down(1_234_548, true, "about 1,234,500 words")]
#[case::too_short_to_round(20, true, "21 words")]
#[case::one(0, false, "1 word")]
fn title_page_word_counts(#[case] body: usize, #[case] round: bool, #[case] expected: &str) {
    let adoc = format!("= T\n\n{}\n", "w ".repeat(body));
    assert_eq!(title_page(&adoc, round).0[0], format!("\t{expected}"));
}

/// The title page is a section of its own, without the running header; the text follows,
/// numbered from 1, and doesn't repeat the title
#[test]
fn title_page_is_its_own_section() {
    let (_, document) = title_page("= T\nJane Smith\n\nbody\n", false);
    let doc = roxmltree::Document::parse(&document).unwrap();
    let sections: Vec<_> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "sectPr")
        .collect();
    assert_eq!(sections.len(), 2, "{document}");
    let has = |n: roxmltree::Node, tag: &str| n.descendants().any(|c| c.tag_name().name() == tag);
    assert!(!has(sections[0], "headerReference"));
    assert!(has(sections[0], "pgMar"));
    assert!(has(sections[1], "headerReference"));
    assert_eq!(
        inner_attr(sections[1], "pgNumType", "start").as_deref(),
        Some("1")
    );
    assert_eq!(document.matches(">T<").count(), 1);
}

/// Footnotes and links in the title work on the title page
#[test]
fn title_page_titles_keep_their_footnotes_and_links() {
    let mut options = DocxOptions::default();
    options.title_page = true;
    let [footnotes, rels] = rendered_docx_parts_with(
        "= http://x.com[T] footnote:[n]\n\nbody\n",
        &options,
        ["word/footnotes.xml", "word/_rels/document.xml.rels"],
    );
    assert!(footnotes.contains(">n<"), "{footnotes}");
    assert!(rels.contains("http://x.com"), "{rels}");
}

/// The author's last name goes ahead of the page number, or the full name if there's no
/// last name apart from it
#[rstest]
#[case::first_and_last("= T\nJane Smith\n\ntext\n", "Smith #")]
#[case::middle_name("= T\nJane Q. Smith <j@example.com>\n\ntext\n", "Smith #")]
#[case::one_name("= T\nHomer\n\ntext\n", "Homer #")]
#[case::many_names("= T\nAna de la Cruz Diaz\n\ntext\n", "Ana de la Cruz Diaz #")]
#[case::first_author("= T\nJane Smith; Sam Lee\n\ntext\n", "Smith #")]
#[case::no_author("= T\n\ntext\n", "#")]
#[case::no_header("text\n", "#")]
fn running_header_names_the_author(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(running_header(adoc), expected);
}

#[test]
fn headings_stay_with_the_next_paragraph() {
    let lines = lines_and_keeps("== One\n\ntext\n");
    assert_eq!(
        lines,
        [("One".to_string(), true), ("text".to_string(), false)]
    );
}

#[test]
fn title_pages_write_references_as_characters() {
    let adoc = "= T\nJane Writer\n:address: 1 O&#8217;Hare Way\n\nword\n";
    assert_eq!(title_page(adoc, false).0[1], "1 O’Hare Way");
}
