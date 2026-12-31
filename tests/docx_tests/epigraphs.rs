//! Epigraphs, on their own and on a page of them

use crate::common::docx::*;
use crate::common::rendered_docx_part;
use rstest::rstest;

/// Each paragraph that has text, as `style: text`
fn styled(adoc: &str) -> Vec<String> {
    docx_paragraphs(adoc)
        .into_iter()
        .map(|p| format!("{}: {}", p.style.unwrap_or_default(), p.text))
        .collect()
}

/// The text of the runs in italics in the paragraph that has this style
fn italics_of(adoc: &str, style: &str) -> Vec<String> {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    doc.descendants()
        .filter(|n| n.tag_name().name() == "p" && val(*n, "pStyle").as_deref() == Some(style))
        .flat_map(|p| p.descendants().filter(|n| n.tag_name().name() == "r"))
        .filter(|r| r.descendants().any(|n| n.tag_name().name() == "i"))
        .filter_map(|r| r.descendants().find(|n| n.tag_name().name() == "t")?.text())
        .map(str::to_string)
        .collect()
}

#[rstest]
#[case::style("[epigraph, Ann, A Book]")]
#[case::role("[quote.epigraph, Ann, A Book]")]
fn quote_epigraphs_have_styles_of_their_own(#[case] attributes: &str) {
    let adoc = format!("{attributes}\n____\nq\n\nr\n____\n\nafter\n");
    assert_eq!(
        styled(&adoc),
        [
            "Epigraph: q",
            "Epigraph: r",
            "Epigraph Attribution: — Ann, A Book",
            "Normal: after",
        ]
    );
    // the source's title, and not the author's name
    assert_eq!(italics_of(&adoc, "Epigraph Attribution"), ["A Book"]);
}

#[test]
fn epigraph_styles_are_indented_on_both_sides() {
    let adoc = "[epigraph, Ann]\n____\nq\n____\n";
    let text = style_properties(adoc, "Epigraph");
    for property in ["i", "ind left=1440", "ind right=1440", "spacing line=240"] {
        assert!(text.contains(&property.to_string()), "{property}: {text:?}");
    }
    let attribution = style_properties(adoc, "Epigraph Attribution");
    for property in ["jc val=right", "ind right=1440", "spacing after=480"] {
        assert!(
            attribution.contains(&property.to_string()),
            "{property}: {attribution:?}"
        );
    }
    assert!(!attribution.contains(&"i".to_string()), "{attribution:?}");
}

/// Without an attribution line, the text has the space below it instead
#[test]
fn an_epigraph_without_credits_is_still_set_off() {
    let adoc = "[epigraph]\n____\nq\n\nr\n____\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    assert_eq!(styled(adoc), ["Epigraph: q", "Epigraph: r"]);
    assert_eq!(document.matches("w:after=\"480\"").count(), 1, "{document}");
}

#[test]
fn a_verse_with_the_epigraph_role_keeps_its_lines() {
    let adoc = "[verse.epigraph, Ann, A Book]\n____\none\ntwo\n____\n";
    assert_eq!(
        styled(adoc),
        [
            "Epigraph Verse: one",
            "Epigraph Verse: two",
            "Epigraph Attribution: — Ann, A Book",
        ]
    );
}

/// In a book, an `[epigraph]` section is a page of epigraphs: its title isn't printed or listed
#[test]
fn a_books_epigraph_section_has_no_heading() {
    let adoc = "= B\n:doctype: book\n:toc:\n\n[epigraph]\n== Hidden\n\n[quote, Ann]\n____\nq\n____\n\n\
                [verse]\n____\nv\n____\n\n== One\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    assert!(!document.contains("Hidden"), "{document}");
    let paragraphs = styled(adoc);
    for expected in [
        "Epigraph: q",
        "Epigraph Attribution: — Ann",
        "Epigraph Verse: v",
        "Heading 1: One",
    ] {
        assert!(paragraphs.contains(&expected.to_string()), "{paragraphs:?}");
    }
}

/// The page starts and ends with a page break
#[test]
fn a_books_epigraph_section_has_a_page_to_itself() {
    let adoc =
        "= B\n:doctype: book\n\nbefore\n\n[epigraph]\n== Hidden\n\n____\nq\n____\n\n== One\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let starting: Vec<String> = doc
        .descendants()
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
        .collect();
    assert_eq!(starting, ["q", "One"]);
}

#[test]
fn an_articles_epigraph_section_keeps_its_heading() {
    let adoc = "= A\n\n[epigraph]\n== Shown\n\ntext\n";
    assert!(styled(adoc).contains(&"Heading 1: Shown".to_string()));
}

/// A poem's lines have no space between them, but its attribution is as far below as a quote's
#[test]
fn a_poems_attribution_is_as_far_below_as_a_quotes() {
    let document = rendered_docx_part(
        "[verse.epigraph, Ann]\n____\none\ntwo\n____\n",
        "word/document.xml",
    );
    assert_eq!(document.matches("w:after=\"120\"").count(), 1, "{document}");
}

/// An epigraph with nothing in it leaves the paragraph before it as it was
#[test]
fn empty_epigraph_leaves_the_paragraph_before_alone() {
    let adoc = "previous\n\n[epigraph, Ann]\n____\n____\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let first = &document[..document.find("previous").unwrap()];
    assert!(
        !first.contains("keepNext") && !first.contains("w:spacing"),
        "{document}"
    );
}
