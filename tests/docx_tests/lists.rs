//! Lists, description lists and the blocks attached to their items

use crate::common::docx::*;
use crate::common::rendered_docx_part;
use rstest::rstest;

/// A nested list's items are numbered at its depth, and the outer list goes on after it
#[test]
fn nested_lists_are_numbered_at_their_depth() {
    let paragraphs = docx_paragraphs("* a\n** b\n*** c\n* d\n");
    let (a_id, a_level) = numbering_of(&paragraphs, "a");
    let (b_id, b_level) = numbering_of(&paragraphs, "b");
    let (_, c_level) = numbering_of(&paragraphs, "c");
    assert_eq!(
        (a_level.as_str(), b_level.as_str(), c_level.as_str()),
        ("0", "1", "2")
    );
    assert_ne!(a_id, b_id);
    assert_eq!(numbering_of(&paragraphs, "d"), (a_id, a_level));
    assert_eq!(
        number_format("* a\n** b\n", &b_id, "1").as_deref(),
        Some("bullet")
    );
}

/// Every list has its own numbering, so ordered lists start at 1 (docx-rs defines a
/// numbering of its own with id 1, so ours must not use it)
#[test]
fn every_list_has_its_own_numbering() {
    let adoc = ". one\n. two\n\n//-\n\n. again\n\n//-\n\n* x\n\n//-\n\n* y\n";
    let paragraphs = docx_paragraphs(adoc);
    let ids: Vec<String> = ["one", "two", "again", "x", "y"]
        .iter()
        .map(|text| numbering_of(&paragraphs, text).0)
        .collect();
    assert_eq!(ids[0], ids[1]);
    assert_ne!(ids[1], ids[2]);
    assert!(!ids.contains(&"1".to_string()), "{ids:?}");
    assert_eq!(
        number_format(adoc, &ids[2], "0").as_deref(),
        Some("decimal")
    );
    assert_eq!(number_format(adoc, &ids[3], "0").as_deref(), Some("bullet"));
    assert_eq!(number_format(adoc, &ids[4], "0").as_deref(), Some("bullet"));
}

/// Like Asciidoctor, ordered lists are numbered by marker (`..` is lower alpha), not depth
#[rstest]
#[case::dot(". a\n", "a", "0", "decimal")]
#[case::double_dot_nested(". a\n.. b\n", "b", "1", "lowerLetter")]
#[case::triple_dot("... a\n", "a", "0", "lowerRoman")]
#[case::numbered_nested("* a\n1. b\n", "b", "1", "decimal")]
#[case::lower_alpha("a. a\n", "a", "0", "lowerLetter")]
#[case::upper_alpha("A. a\n", "a", "0", "upperLetter")]
#[case::lower_roman("i) a\n", "a", "0", "lowerRoman")]
#[case::upper_roman("I) a\n", "a", "0", "upperRoman")]
fn ordered_numbering_follows_the_marker(
    #[case] adoc: &str,
    #[case] text: &str,
    #[case] level: &str,
    #[case] format: &str,
) {
    let (id, item_level) = numbering_of(&docx_paragraphs(adoc), text);
    assert_eq!(item_level, level);
    assert_eq!(number_format(adoc, &id, level).as_deref(), Some(format));
}

/// A list's style, start and direction are its attributes' (Word can't count down, so each item of a
/// reversed list has a numbering of its own)
#[rstest]
#[case::style("[upperroman]\n. a\n", "a", "upperRoman", "1")]
#[case::start("[start=4]\n. a\n", "a", "decimal", "4")]
#[case::start_continues("[start=4]\n. a\n. b\n", "b", "decimal", "4")]
#[case::start_below_zero("[start=-4]\n. a\n", "a", "decimal", "0")]
#[case::reversed_first("[%reversed]\n. a\n. b\n", "a", "decimal", "2")]
#[case::reversed_last("[%reversed]\n. a\n. b\n", "b", "decimal", "1")]
#[case::reversed_nested("[%reversed]\n. a\n.. c\n. b\n", "b", "decimal", "1")]
fn ordered_numbering_follows_the_attributes(
    #[case] adoc: &str,
    #[case] text: &str,
    #[case] format: &str,
    #[case] start: &str,
) {
    let (id, level) = numbering_of(&docx_paragraphs(adoc), text);
    assert_eq!(level, "0");
    assert_eq!(number_format(adoc, &id, "0").as_deref(), Some(format));
    assert_eq!(number_start(adoc, &id, "0").as_deref(), Some(start));
}

/// Word has nine numbering levels, so lists nested deeper than that stay at the last one
#[test]
fn deeply_nested_lists_stay_at_the_last_level() {
    let markers = [
        "*", "**", "***", "****", "*****", "-", ".", "..", "...", "....", ".....",
    ];
    let adoc: String = markers
        .iter()
        .enumerate()
        .map(|(depth, marker)| format!("{marker} item{depth}\n"))
        .collect();
    let paragraphs = docx_paragraphs(&adoc);
    assert_eq!(numbering_of(&paragraphs, "item8").1, "8");
    assert_eq!(numbering_of(&paragraphs, "item10").1, "8");
}

/// A nested description list is indented one level further than its parent's description
#[test]
fn nested_description_lists_are_indented() {
    let adoc = "A:: a\nB;; b\n";
    assert_eq!(left_indent(adoc, "B").as_deref(), Some("720"));
    assert_eq!(left_indent(adoc, "b").as_deref(), Some("1440"));
}

/// Blocks attached to an item are indented paragraphs, and the next item is still an item
#[test]
fn items_after_attached_blocks_stay_in_the_list() {
    let paragraphs = docx_paragraphs("* a\n+\nmore\n+\n--\nopen\n--\n* b\n");
    let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["a", "more", "open", "b"]);
    assert_eq!(paragraphs[1].numbering, None);
    assert_eq!(
        paragraphs[1].style.as_deref(),
        Some("ListParagraphContinue")
    );
    assert_eq!(paragraphs[3].style.as_deref(), Some("ListParagraph"));
    assert_eq!(paragraphs[3].numbering, paragraphs[0].numbering);
}

#[rstest]
#[case::unordered("* a\n")]
#[case::ordered(". a\n")]
#[case::attached_paragraph("* a\n+\nmore\n")]
fn lists_are_double_spaced(#[case] adoc: &str) {
    let style = docx_paragraphs(adoc).pop().unwrap().style.unwrap();
    // (a style without spacing of its own takes that of Normal, which is double)
    let spacing = style_line_spacing(adoc, &style)
        .or_else(|| (style.starts_with("Numbered")).then(|| "480".to_string()));
    assert_eq!(spacing.as_deref(), Some("480"), "{style}");
}

/// Code and poems attached to an item stay single-spaced
#[rstest]
#[case::listing("* a\n+\n----\nb\n----\n")]
#[case::verse("* a\n+\n[verse]\nb\n")]
fn attached_verbatim_blocks_are_single_spaced(#[case] adoc: &str) {
    let paragraphs = spacing_by_paragraph(adoc);
    assert_eq!(
        paragraphs.last().unwrap(),
        &("b".to_string(), "240".to_string())
    );
}

/// Everything in an admonition is single-spaced, its lists too
#[rstest]
#[case::unordered("[NOTE]\n====\n* a\n* b\n====\n")]
#[case::ordered("[NOTE]\n====\n. a\n** b\n====\n")]
#[case::attached("[NOTE]\n====\n* a\n+\nb\n====\n")]
#[case::description("[NOTE]\n====\nterm:: a\n====\n")]
#[case::titled_list("[NOTE]\n====\ntext\n\n.Title\n* a\n====\n")]
fn lists_in_admonitions_are_single_spaced(#[case] adoc: &str) {
    let paragraphs = spacing_by_paragraph(adoc);
    assert!(paragraphs.len() > 1, "{paragraphs:?}");
    assert!(
        paragraphs.iter().all(|(_, line)| line == "240"),
        "{paragraphs:?}"
    );
}

/// A list in an admonition has space after it, as the admonition's paragraphs do
#[rstest]
#[case::at_the_end("[NOTE]\n====\n* a\n* b\n====\n\nafter\n")]
#[case::before_text("[NOTE]\n====\n* a\n* b\n\n// split\n\nc\n====\n")]
fn lists_in_admonitions_have_space_after(#[case] adoc: &str) {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let after: Vec<Option<String>> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "p")
        .filter(|n| n.descendants().any(|c| c.tag_name().name() == "numPr"))
        .map(|p| inner_attr(p, "spacing", "after"))
        .collect();
    assert_eq!(after, [None, Some("240".to_string())]);
}

/// A sidebar is double-spaced like the text around it, and so are its lists; the spacing of
/// an admonition stops where it ends
#[rstest]
#[case::sidebar("****\ntext\n\n* a\n****\n")]
#[case::after_an_admonition("NOTE: x\n\ntext\n\n* a\n")]
fn lists_follow_the_spacing_around_them(#[case] adoc: &str) {
    let paragraphs = spacing_by_paragraph(adoc);
    let lines: Vec<&str> = paragraphs
        .iter()
        .filter(|(text, _)| !text.starts_with("NOTE"))
        .map(|(_, line)| line.as_str())
        .collect();
    assert_eq!(lines, ["480", "480"], "{paragraphs:?}");
}

/// Text after a list is back in the style of the block around the list
#[rstest]
#[case::admonition(
    "[NOTE]\n====\nx\n\n* a\n\n// split\n\nlast\n====\n",
    "Admonition Text"
)]
#[case::sidebar("****\n* a\n\n// split\n\nlast\n****\n", "Sidebar Text")]
#[case::example("====\n* a\n\n// split\n\nlast\n====\n", "Example Text")]
#[case::quote("____\n* a\n\n// split\n\nlast\n____\n", "Quote")]
#[case::description_list("****\nt:: a\n\n// split\n\nlast\n****\n", "Sidebar Text")]
fn text_after_a_list_keeps_the_surrounding_style(#[case] adoc: &str, #[case] expected: &str) {
    let last = docx_paragraphs(adoc)
        .into_iter()
        .find(|p| p.text == "last")
        .expect("no last paragraph");
    assert_eq!(last.style.as_deref(), Some(expected));
}

/// List items in an admonition still hang their bullets
#[test]
fn list_items_in_admonitions_hang() {
    let document = rendered_docx_part("[NOTE]\n====\n* a\n====\n", "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let item = doc
        .descendants()
        .find(|n| {
            n.tag_name().name() == "p" && n.descendants().any(|c| c.tag_name().name() == "numPr")
        })
        .unwrap();
    assert_eq!(inner_attr(item, "ind", "hanging").as_deref(), Some("360"));
}

/// A block attached to a list item looks as it does elsewhere, indented to the item's text
#[rstest]
#[case::listing("* a\n+\n----\nc\n----\n", &[("c", 1440)])]
#[case::nested("* a\n** b\n+\n----\nc\n----\n", &[("b", 0), ("c", 2160)])]
#[case::admonition("* a\n+\nNOTE: n\n", &[("NOTE: n", 1440)])]
#[case::admonition_with_list("* a\n+\n[NOTE]\n====\nn\n\n- l\n====\n", &[("NOTE: n", 1440), ("l", 2160)])]
#[case::quote("* a\n+\n[quote, Someone]\n____\nq\n____\n", &[("q", 1440), ("— Someone", 1440)])]
#[case::example("* a\n+\n.T\n====\ne\n\n- l\n====\n", &[("T", 720), ("e", 1440), ("l", 1440)])]
#[case::open("* a\n+\n.T\n--\no\n--\n", &[("T", 720), ("o", 720)])]
#[case::poem("* a\n+\n.P\n[verse]\nv\n", &[("P", 1440), ("v", 1440)])]
#[case::in_a_definition("t:: d\n+\n----\nc\n----\n", &[("d", 0), ("c", 1440)])]
#[case::admonition_in_a_definition("t:: d\n+\nNOTE: n\n", &[("d", 0), ("NOTE: n", 1440)])]
fn attached_blocks_are_indented_to_the_item(#[case] adoc: &str, #[case] expected: &[(&str, i32)]) {
    // (list items take their indent from their numbering, and the term from its style)
    let paragraphs = indents_by_paragraph(adoc);
    let found: Vec<(&str, i32)> = paragraphs[1..]
        .iter()
        .map(|(text, left, _)| {
            let left = if text == "d" { 0 } else { *left };
            (text.as_str(), left)
        })
        .collect();
    assert_eq!(found, expected);
}

#[rstest]
#[case::admonition("* a\n+\n[NOTE]\n====\nn\n====\n", "NOTE: n", "Admonition Text")]
#[case::quote("* a\n+\n____\nn\n____\n", "n", "Quote")]
#[case::example("* a\n+\n====\nn\n====\n", "n", "Example Text")]
#[case::listing("* a\n+\n----\nn\n----\n", "n", "Monospace")]
#[case::poem("* a\n+\n[verse]\nn\n", "n", "Verse")]
#[case::definition("t:: d\n+\nn\n", "n", "ListParagraphContinue")]
fn attached_blocks_keep_their_styles(#[case] adoc: &str, #[case] text: &str, #[case] style: &str) {
    let paragraph = docx_paragraphs(adoc)
        .into_iter()
        .find(|p| p.text == text)
        .unwrap_or_else(|| panic!("no paragraph {text}: {:?}", paragraph_texts(adoc)));
    assert_eq!(paragraph.style.as_deref(), Some(style));
}

/// An attached poem is a paragraph a line, as any other poem is
#[test]
fn attached_poems_keep_their_lines() {
    let adoc = "* a\n+\n[verse]\n____\nb\n  c\n____\n";
    assert_eq!(paragraph_texts(adoc), ["a", "b", "  c"]);
}

/// A poem attached to an item still hangs its wrapped lines
#[test]
fn attached_poems_hang() {
    let document = rendered_docx_part("* a\n+\n[verse]\nv\n", "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let line = doc
        .descendants()
        .find(|n| n.tag_name().name() == "p" && n.descendants().any(|t| t.text() == Some("v")))
        .unwrap();
    assert_eq!(inner_attr(line, "ind", "hanging").as_deref(), Some("720"));
}

/// An attached table or sidebar starts at the item's text and ends at the right margin
#[rstest]
#[case::table("* a\n+\n|===\n|x |y\n|===\n")]
#[case::sidebar("* a\n+\n****\nx\n****\n")]
#[case::in_an_example("* a\n+\n====\n|===\n|x\n|===\n====\n")]
fn attached_tables_are_indented(#[case] adoc: &str) {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let table = doc
        .descendants()
        .find(|n| n.tag_name().name() == "tbl")
        .expect("no table");
    assert_eq!(inner_attr(table, "tblInd", "w").as_deref(), Some("720"));
    let width: i32 = table
        .descendants()
        .filter(|n| n.tag_name().name() == "gridCol")
        .map(|n| n.attributes().find(|a| a.name() == "w").unwrap().value())
        .map(|w| w.parse::<i32>().unwrap())
        .sum();
    assert_eq!(width, 9360 - 720);
}

/// A description list's term is bold, with the description a tab in on the next line
#[test]
fn description_lists() {
    let paragraphs = docx_paragraphs("x:: a\n");
    assert_eq!(paragraphs[0].style.as_deref(), Some("Definition Term"));
    assert!(style_properties("x:: a\n", "Definition Term").contains(&"b".to_string()));
    assert!(style_properties("x:: a\n", "Definition").contains(&"ind left=720".to_string()));
}

/// A checklist's items have checkboxes for bullets, and the others keep theirs
#[test]
fn checklist_items_have_checkboxes() {
    let adoc = "* [x] a\n* [ ] b\n** c\n* d\n";
    let paragraphs = docx_paragraphs(adoc);
    let bullet = |text: &str| {
        let (id, level) = numbering_of(&paragraphs, text);
        number_text(adoc, &id, &level).unwrap()
    };
    assert_eq!(["a", "b", "c", "d"].map(bullet), ["☑", "☐", "◦", "•"]);
}
