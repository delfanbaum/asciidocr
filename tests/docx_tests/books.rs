//! Books: parts, chapters and special sections

use crate::common::docx::*;
use crate::common::rendered_docx_parts_with;
use asciidocr::backends::docx::DocxOptions;
use rstest::rstest;

/// Each paragraph that has text, as `style: text`, with `/ ` before one that starts a page
/// (itself, or after an empty paragraph that does) and `(centered)` after one that is centered
/// by itself
fn layout_of(document: &str) -> Vec<String> {
    let doc = roxmltree::Document::parse(document).unwrap();
    let mut new_page = false;
    doc.descendants()
        .filter(|n| n.tag_name().name() == "p")
        .filter_map(|p| {
            let has = |tag: &str| p.descendants().any(|n| n.tag_name().name() == tag);
            new_page |= has("pageBreakBefore");
            let text: String = p
                .descendants()
                .filter(|n| n.tag_name().name() == "t")
                .filter_map(|n| n.text())
                .collect();
            if text.is_empty() {
                return None;
            }
            let page = if std::mem::take(&mut new_page) {
                "/ "
            } else {
                ""
            };
            let centered = if val(p, "jc").as_deref() == Some("center") {
                " (centered)"
            } else {
                ""
            };
            let style = val(p, "pStyle").unwrap_or_default();
            Some(format!("{page}{style}: {text}{centered}"))
        })
        .collect()
}

fn layout(adoc: &str) -> Vec<String> {
    layout_of(&rendered_docx_part(adoc, "word/document.xml"))
}

/// In a book, chapters and special sections start pages, parts have their own, and with parts
/// the headings below them move down a level
#[rstest]
#[case::chapters(
    "= B\n:doctype: book\n\n== One\n\na\n\n=== Sub\n\n== Two\n",
    &["Title: B", "Heading 1: One", "Normal: a", "Heading 2: Sub", "/ Heading 1: Two"]
)]
#[case::after_a_preamble(
    "= B\n:doctype: book\n\nbefore\n\n== One\n",
    &["Title: B", "Normal: before", "/ Heading 1: One"]
)]
#[case::without_a_title(
    ":doctype: book\n\n== One\n\n== Two\n",
    &["Heading 1: One", "/ Heading 1: Two"]
)]
#[case::parts(
    "= B\n:doctype: book\n\n= P\n\nintro\n\n== C\n\n=== S\n\n= Q\n\n== D\n",
    &[
        "Title: B", "Heading 1: P (centered)", "Normal: intro", "/ Heading 2: C",
        "Heading 3: S", "/ Heading 1: Q (centered)", "/ Heading 2: D",
    ]
)]
#[case::special_sections(
    "= B\n:doctype: book\n\n[dedication]\n== For\n\n[preface]\n== Before\n\n=== More\n\n== C\n\n[appendix]\n== Extra\n\n=== Inside\n\n[appendix]\n== Again\n\n[glossary]\n== Terms\n\n[discrete]\n== Aside\n",
    &[
        "Title: B", "Heading 1: For", "/ Heading 1: Before", "Heading 2: More",
        "/ Heading 1: C", "/ Heading 1: Appendix A: Extra", "Heading 2: Inside",
        "/ Heading 1: Appendix B: Again", "/ Heading 1: Terms", "Heading 1: Aside",
    ]
)]
#[case::special_sections_among_parts(
    "= B\n:doctype: book\n\n[preface]\n= Before\n\n= P\n\n== C\n\n[appendix]\n= Extra\n",
    &[
        "Title: B", "Heading 2: Before", "/ Heading 1: P (centered)", "/ Heading 2: C",
        "/ Heading 2: Appendix A: Extra",
    ]
)]
#[case::after_a_page_break(
    "= B\n:doctype: book\n\na\n\n<<<\n\n== One\n\nb\n",
    &["Title: B", "Normal: a", "/ Heading 1: One", "Normal: b"]
)]
#[case::article(
    "= T\n\na\n\n== One\n\n[appendix]\n== Extra\n",
    &["Title: T", "Normal: a", "Heading 1: One", "Heading 1: Appendix A: Extra"]
)]
#[case::level_zero_section_in_an_article(
    "= T\n\na\n\n= Stray\n",
    &["Title: T", "Normal: a", "Heading 1: Stray"]
)]
#[case::appendix_caption(
    "= T\n:appendix-caption: A&#8217;s\n\n[appendix]\n== Extra\n",
    &["Title: T", "Heading 1: A’s A: Extra"]
)]
fn book_layout(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(layout(adoc), expected);
}

/// The text after a title page is on a new page already
#[test]
fn no_blank_page_after_the_title_page() {
    let mut options = DocxOptions::default();
    options.title_page = true;
    let [document] = rendered_docx_parts_with(
        "= B\n:doctype: book\n\n== One\n\n== Two\n",
        &options,
        ["word/document.xml"],
    );
    let paragraphs = layout_of(&document);
    assert_eq!(
        paragraphs[paragraphs.len() - 2..],
        ["Heading 1: One", "/ Heading 1: Two"]
    );
}

/// A part's title is about a third of the way down its page. The paragraph that starts the
/// page is an empty one ahead of it, as space above a page's first paragraph may be dropped
#[test]
fn part_titles_are_lowered() {
    let document = rendered_docx_part(
        "= B\n:doctype: book\n\ntext\n\n= P\n\n== C\n",
        "word/document.xml",
    );
    let doc = roxmltree::Document::parse(&document).unwrap();
    let paragraphs: Vec<_> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "p")
        .collect();
    let lowered: Vec<usize> = (0..paragraphs.len())
        .filter(|at| inner_attr(paragraphs[*at], "spacing", "before").as_deref() == Some("3840"))
        .collect();
    let [part] = lowered[..] else {
        panic!("{document}");
    };
    let above = paragraphs[part - 1];
    assert!(above.descendants().all(|n| n.tag_name().name() != "t"));
    assert!(
        above
            .descendants()
            .any(|n| n.tag_name().name() == "pageBreakBefore")
    );
}
