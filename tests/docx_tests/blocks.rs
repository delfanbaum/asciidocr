//! Other blocks: poems, quotes, code, admonitions, sidebars and breaks

use crate::common::docx::*;
use crate::common::{
    assert_rendered_docx_runs_match_expected, rendered_docx_part, rendered_docx_runs,
};
use rstest::rstest;

#[rstest]
#[case::emphasis_spacing("docx/emphasis-spacing")]
#[case::nested_spans("docx/nested-spans")]
#[case::sub_sup_with_bold("docx/sub-sup-with-bold")]
#[case::multiline_spans("docx/multiline-spans")]
fn test_inline_runs(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let json_fn = format!("{}.json", fn_pattern);
    assert_rendered_docx_runs_match_expected(&adoc_fn, &json_fn)
}

/// Code and literal text keep their lines and the spaces that start them
#[rstest]
#[case::listing("----\nfn a() {\n    b();\n\n}\n----\n", "fn a() {\n    b();\n\n}")]
#[case::literal("....\none   two\n  three\n....\n", "one   two\n  three")]
#[case::attached_listing("* a\n+\n----\nb\n  c\n----\n", "b\n  c")]
fn verbatim_blocks_keep_their_lines(#[case] adoc: &str, #[case] expected: &str) {
    let paragraphs = docx_paragraphs(adoc);
    assert_eq!(paragraphs.last().unwrap().text, expected);
}

/// Every line of a poem is a paragraph, so that each can wrap with a hanging indent; a
/// stanza's lines stay together
#[rstest]
#[case::delimited(
    "[verse]\n____\nRoses,\n  indented\n\nsecond\n____\n",
    &[("Roses,", true), ("  indented", false), ("", false), ("second", false), ("", false)]
)]
#[case::paragraph("[verse]\none\n  two\n", &[("one", true), ("  two", false), ("", false)])]
#[case::formatted("[verse]\n____\n_one_\ntwo\n____\n", &[("one", true), ("two", false), ("", false)])]
#[case::hard_break("[verse]\n____\none +\ntwo\n____\n", &[("one ", true), ("two", false), ("", false)])]
#[case::heading("[verse, Ann]\n____\none\n____\n", &[("(Ann)", true), ("one", false), ("", false)])]
fn verse_lines_are_paragraphs(#[case] adoc: &str, #[case] expected: &[(&str, bool)]) {
    let lines = lines_and_keeps(adoc);
    let lines: Vec<(&str, bool)> = lines.iter().map(|(t, k)| (t.as_str(), *k)).collect();
    assert_eq!(lines, expected);
}

/// A poem has no left margin, and its wrapped lines hang half an inch in
#[test]
fn verse_has_a_hanging_indent() {
    let styles = rendered_docx_part("[verse]\none\n", "word/styles.xml");
    let doc = roxmltree::Document::parse(&styles).unwrap();
    let style = doc
        .descendants()
        .find(|n| {
            n.is_element()
                && n.tag_name().name() == "style"
                && n.attributes().any(|a| a.value() == "Verse")
        })
        .expect("no Verse style");
    let indent = style
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "ind")
        .expect("no indent");
    let value = |name: &str| {
        indent
            .attributes()
            .find(|a| a.name() == name)
            .map(|a| a.value())
    };
    assert_eq!(value("left"), Some("720"), "{styles}");
    assert_eq!(value("hanging"), Some("720"), "{styles}");
    assert!(!style.descendants().any(|n| n.tag_name().name() == "i"));
}

/// The style of a poem, a listing or a break doesn't carry on to the next paragraph
#[rstest]
#[case::listing("----\na\n----\n\nafter\n")]
#[case::verse("[verse]\n____\na\n____\n\nafter\n")]
#[case::thematic_break("'''\n\nafter\n")]
fn block_styles_end_with_their_block(#[case] adoc: &str) {
    let paragraphs = docx_paragraphs(adoc);
    let after = paragraphs.last().unwrap();
    assert_eq!(after.text, "after");
    assert_eq!(after.style.as_deref(), Some("Normal"));
}

/// The break's paragraph uses a style the document defines, which centers it
#[test]
fn thematic_break_is_centered() {
    let adoc = "a\n\n'''\n\nb\n";
    let paragraphs = docx_paragraphs(adoc);
    let style_id = paragraphs[1].style.clone().unwrap();
    let styles = rendered_docx_part(adoc, "word/styles.xml");
    let doc = roxmltree::Document::parse(&styles).unwrap();
    let style = doc
        .descendants()
        .find(|n| {
            n.is_element()
                && n.tag_name().name() == "style"
                && n.attributes()
                    .any(|a| a.name() == "styleId" && a.value() == style_id)
        })
        .unwrap_or_else(|| panic!("no style {style_id}: {styles}"));
    assert_eq!(val(style, "jc").as_deref(), Some("center"));
    assert_eq!(val(style, "b"), None);
    assert!(!style.descendants().any(|n| n.tag_name().name() == "b"));
}

/// A poem's title and author go above it
#[rstest]
#[case::author_and_citation("[verse, Robert Frost, A Book]", "", "A Book (Robert Frost)")]
#[case::block_title("[verse, Robert Frost]", ".A Poem\n", "A Poem (Robert Frost)")]
#[case::both_titles(
    "[verse, Robert Frost, A Book]",
    ".A Poem\n",
    "A Poem (Robert Frost, A Book)"
)]
#[case::author_only("[verse, Robert Frost]", "", "(Robert Frost)")]
#[case::title_only("[verse]", ".A Poem\n", "A Poem")]
fn verse_headings_go_above(#[case] attributes: &str, #[case] title: &str, #[case] expected: &str) {
    let paragraphs = docx_paragraphs(&format!("{title}{attributes}\n____\nroses\n____\n"));
    let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, [expected, "roses"]);
}

/// Everything in an admonition is indented on both sides, and lists, titles and the rest
/// keep their own indents within that
#[rstest]
#[case::unordered("[NOTE]\n====\ntext\n\n.Title\n* a\n** b\n+\nc\n====\n", &[("Title", 720), ("a", 1440), ("b", 2160), ("c", 2160)])]
#[case::ordered("[NOTE]\n====\ntext\n\n. a\n====\n", &[("a", 1440)])]
#[case::description("[NOTE]\n====\ntext\n\nt:: a\n====\n", &[("t", 720), ("a", 1440)])]
#[case::code("[NOTE]\n====\ntext\n\n----\na\n----\n====\n", &[("a", 1440)])]
fn admonition_contents_are_indented_with_it(#[case] adoc: &str, #[case] expected: &[(&str, i32)]) {
    let paragraphs = indents_by_paragraph(adoc);
    // (the first paragraph is the label's)
    assert_eq!(
        (paragraphs[0].1, paragraphs[0].2),
        (720, 720),
        "{paragraphs:?}"
    );
    let rest: Vec<(&str, i32)> = paragraphs[1..]
        .iter()
        .map(|(text, left, _)| (text.as_str(), *left))
        .collect();
    assert_eq!(rest, expected);
    assert!(paragraphs.iter().all(|p| p.2 == 720), "{paragraphs:?}");
}

/// Blocks indented further than the page is wide are narrow rather than a crash
#[rstest]
#[case::table("|===\n|c\n|===")]
#[case::sidebar("****\ns\n****")]
fn very_deeply_indented_boxes(#[case] block: &str) {
    let list = "* i\n** i\n*** i\n**** i\n***** i\n. i\n.. i\n... i\n.... i\n";
    let adoc = format!("{list}+\n====\n{list}+\n____\n{block}\n____\n====\n");
    let document = rendered_docx_part(&adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let narrowest = doc
        .descendants()
        .filter(|n| matches!(n.tag_name().name(), "tcW" | "gridCol"))
        .filter_map(|n| n.attributes().find(|a| a.name() == "w"))
        .map(|a| a.value().parse::<i64>().unwrap())
        .min()
        .unwrap();
    assert!((1..=9360).contains(&narrowest), "{narrowest}");
}

/// A line break that ends a paragraph doesn't reach into what follows
#[test]
fn closing_line_breaks_stay_in_their_paragraph() {
    let code = "----\n\nx\n----\n";
    let with = rendered_docx_part(&format!("a +\n\n{code}"), "word/document.xml");
    let without = rendered_docx_part(&format!("a\n\n{code}"), "word/document.xml");
    let breaks = |xml: &str| xml.matches("<w:br ").count();
    assert_eq!(breaks(&with), breaks(&without) + 1, "{with}");
}

/// Block quotes are double-spaced and indented on the left only, in upright type
#[test]
fn block_quotes_are_indented_on_the_left() {
    let style = style_properties("____\nq\n____\n", "Quote");
    assert!(style.contains(&"ind left=720".to_string()), "{style:?}");
    assert!(
        style.contains(&"basedOn val=Normal".to_string()),
        "{style:?}"
    );
    assert!(style.contains(&"ind right=0".to_string()), "{style:?}");
    assert!(!style.contains(&"i".to_string()), "{style:?}");
}

#[rstest]
#[case::author("[quote, Ann]", "— Ann")]
#[case::author_and_citation("[quote, Ann, A Book]", "— Ann, A Book")]
#[case::citation("[quote, , A Book]", "— A Book")]
fn quote_attributions_follow_the_quote(#[case] attributes: &str, #[case] expected: &str) {
    let paragraphs = docx_paragraphs(&format!("{attributes}\n____\nq\n____\n"));
    let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(texts, ["q", expected]);
}

/// Code is 10 point, single-spaced and indented, with space after it
#[test]
fn code_style() {
    let style = style_properties("----\na\n----\n", "Monospace");
    for property in [
        "sz val=20",
        "spacing line=240",
        "spacing after=240",
        "ind left=720",
    ] {
        assert!(
            style.contains(&property.to_string()),
            "{property}: {style:?}"
        );
    }
}

#[test]
fn poems_have_space_below() {
    let lines = lines_and_keeps("[verse]\none\n\nafter\n");
    let texts: Vec<&str> = lines.iter().map(|(text, _)| text.as_str()).collect();
    assert_eq!(texts, ["one", "", "after"]);
}

/// An admonition starts with its label in bold capitals, on the line of its first text
#[rstest]
#[case::paragraph_form("NOTE: text\n", &["NOTE: text"])]
#[case::block_form("[WARNING]\n====\none\n\ntwo\n====\n", &["WARNING: one", "two"])]
#[case::titled(".Mind\n[TIP]\n====\none\n====\n", &["TIP: Mind", "one"])]
#[case::list_first("[NOTE]\n====\n* a\n====\n", &["NOTE:", "a"])]
fn admonitions_start_with_their_label(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(paragraph_texts(adoc), expected);
    let first_run = &rendered_docx_runs(adoc)[0][0];
    assert!(
        first_run.bold && first_run.text.starts_with(char::is_uppercase),
        "{first_run:?}"
    );
}

#[test]
fn admonitions_are_single_spaced_and_indented() {
    let style = style_properties("NOTE: a\n", "Admonition Text");
    for property in [
        "spacing line=240",
        "ind left=720",
        "ind right=720",
        "ind firstLine=0",
    ] {
        assert!(
            style.contains(&property.to_string()),
            "{property}: {style:?}"
        );
    }
}

/// A sidebar is a table of one cell with a 1pt border, holding its centered, bold title and
/// everything in it
#[test]
fn sidebars_are_boxed() {
    let adoc = ".Side\n****\none\n\n* a\n\n|===\n|x\n|===\n****\n\nafter\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let body = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "body")
        .unwrap();
    let boxed = body.first_element_child().unwrap();
    assert_eq!(boxed.tag_name().name(), "tbl", "{document}");
    let text: String = boxed
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "t")
        .filter_map(|n| n.text())
        .collect();
    assert_eq!(text, "Sideoneax");
    assert_eq!(inner_attr(boxed, "top", "sz").as_deref(), Some("8"));
    // the text doesn't sit against the top of the box
    let margins = boxed
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "tblCellMar")
        .expect("no cell margins");
    assert_eq!(inner_attr(margins, "top", "w").as_deref(), Some("120"));
    let title = boxed
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "p")
        .unwrap();
    assert_eq!(
        inner_attr(title, "pStyle", "val").as_deref(),
        Some("Sidebar Title")
    );
    let style = style_properties(adoc, "Sidebar Title");
    assert!(style.contains(&"jc val=center".to_string()), "{style:?}");
    assert!(style.contains(&"b".to_string()), "{style:?}");
    assert_eq!(
        docx_paragraphs(adoc).last().unwrap().style.as_deref(),
        Some("Normal")
    );
}

#[test]
fn empty_sidebars_can_be_written() {
    assert!(paragraph_texts("****\n****\n").is_empty());
}

/// List, code, example and quote titles go above their blocks, in italics
#[rstest]
#[case::list(".T\n* a\n", &["T", "a"])]
#[case::ordered_list(".T\n. a\n", &["T", "a"])]
#[case::description_list(".T\nx:: a\n", &["T", "x", "a"])]
#[case::listing(".T\n----\na\n----\n", &["T", "a"])]
#[case::literal(".T\n....\na\n....\n", &["T", "a"])]
#[case::example(".T\n====\na\n====\n", &["T", "a"])]
#[case::quote(".T\n____\na\n____\n", &["T", "a"])]
#[case::attached_listing("* i\n+\n.T\n----\na\n----\n", &["i", "T", "a"])]
fn block_titles_are_italic_above(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(paragraph_texts(adoc), expected);
    let title = docx_paragraphs(adoc)
        .into_iter()
        .find(|p| p.text == "T")
        .unwrap();
    assert_eq!(title.style.as_deref(), Some("Block Title"));
    assert!(style_properties(adoc, "Block Title").contains(&"i".to_string()));
}

#[test]
fn examples_are_indented_on_the_left() {
    let style = style_properties("====\na\n====\n", "Example Text");
    assert!(style.contains(&"ind left=720".to_string()), "{style:?}");
    assert!(style.contains(&"ind firstLine=0".to_string()), "{style:?}");
}

/// Replacements and character references are written as the characters they stand for,
/// wherever they are in the text
#[rstest]
#[case::dash("a dash--like so\n", "a dash—like so")]
#[case::ellipsis("wait... what\n", "wait…\u{200b} what")]
#[case::apostrophe_in_bold("*it's* here\n", "it’s here")]
#[case::typed("&#8212; and &#x2014; and a&amp;b\n", "— and — and a&b")]
#[case::escaped_once("&amp;#8212;\n", "&#8212;")]
#[case::inline_code("`a--b`\n", "a—b")]
#[case::heading("== A--B\n", "A—B")]
#[case::quote_attribution("[quote, A&#8217;s Son]\nq\n", "q\n— A’s Son")]
#[case::poem_author("[verse, A&#8217;s Son]\nv\n", "(A’s Son)\nv")]
fn references_are_written_as_characters(#[case] adoc: &str, #[case] expected: &str) {
    let texts: Vec<String> = paragraph_texts(adoc)
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect();
    assert_eq!(texts.join("\n"), expected);
}

/// Code shows what was written
#[test]
fn code_keeps_references_as_written() {
    assert_eq!(
        paragraph_texts("----\na--b &#8212;\n----\n")[0],
        "a--b &#8212;"
    );
}

/// The formatting of the run that has this text
fn run_properties(adoc: &str, text: &str) -> Vec<String> {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let run = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "r")
        .find(|r| r.descendants().any(|n| n.text() == Some(text)))
        .unwrap_or_else(|| panic!("no run \"{text}\": {document}"));
    run.descendants()
        .find(|n| n.tag_name().name() == "rPr")
        .into_iter()
        .flat_map(|properties| properties.children())
        .map(|n| n.tag_name().name().to_string())
        .collect()
}

/// A role on text says how it looks, and text that has one isn't highlighted
#[rstest]
#[case::underline("[.underline]#x#", &["u"])]
#[case::line_through("[.line-through]#x#", &["strike"])]
#[case::small_caps("[.small-caps]#x#", &["smallCaps"])]
#[case::big("[.big]#x#", &["sz", "szCs"])]
#[case::small("[.small]##x##", &["sz", "szCs"])]
#[case::highlight("[.yellow-background]#x#", &["highlight"])]
#[case::on_strong("[.underline]*x*", &["b", "bCs", "u"])]
#[case::two("[.underline.small-caps]#x#", &["smallCaps", "u"])]
#[case::inside("[.underline]#_x_#", &["i", "iCs", "u"])]
#[case::unknown("[.nothing]#x#", &[])]
#[case::id_only("[#here]#x#", &[])]
#[case::none("#x#", &["highlight"])]
fn roles_format_text(#[case] adoc: &str, #[case] expected: &[&str]) {
    let mut properties = run_properties(adoc, "x");
    properties.sort();
    let mut expected = expected.to_vec();
    expected.sort();
    assert_eq!(properties, expected);
}
