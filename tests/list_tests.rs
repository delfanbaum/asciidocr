//! List parsing: markers, item text, nesting, continuations, and where lists end. Expected
//! results follow Asciidoctor (2.0.17); see "Lists" in ROADMAP.adoc. Tests for behavior that
//! later steps of the lists rework will add are ignored until that step lands.
pub mod common;

use common::{
    block_outline, block_outline_with_timeout, parsed_asg, render_asciidoctor_embedded_from_str,
};
use rstest::rstest;

#[rstest]
#[case::star("* a\n* b\n", "list(* \"a\", * \"b\")")]
#[case::dot(". a\n. b\n", "list(. \"a\", . \"b\")")]
#[case::dash("- a\n- b\n", "list(- \"a\", - \"b\")")]
#[case::numbered("1. a\n2. b\n", "list(1. \"a\", 2. \"b\")")]
#[case::indented("  * a\n  * b\n", "list(* \"a\", * \"b\")")]
#[case::tab_indented("\t- a\n", "list(- \"a\")")]
#[case::double_star("** a\n** b\n", "list(** \"a\", ** \"b\")")]
#[case::double_dot(".. a\n.. b\n", "list(.. \"a\", .. \"b\")")]
#[case::triple_dot("... a\n", "list(... \"a\")")]
#[case::five_stars("***** a\n", "list(***** \"a\")")]
#[case::lower_alpha("a. x\nb. y\n", "list(a. \"x\", b. \"y\")")]
#[case::upper_alpha("A. x\nB. y\n", "list(A. \"x\", B. \"y\")")]
#[case::lower_roman("i) x\nii) y\niii) z\n", "list(i) \"x\", ii) \"y\", iii) \"z\")")]
#[case::upper_roman("I) x\nII) y\n", "list(I) \"x\", II) \"y\")")]
#[case::letter_after_dot(". x\na. y\n. z\n", "list(. \"x\"(list(a. \"y\")), . \"z\")")]
#[case::roman_after_letter("a. x\ni) y\nb. z\n", "list(a. \"x\"(list(i) \"y\")), b. \"z\")")]
// like Asciidoctor: a line that starts with an initial is a list item
#[case::initial("A. Lincoln was president.\n", "list(A. \"Lincoln was president.\")")]
// `i.` is a letter, and `ii.` is no marker at all
#[case::roman_with_dot("i. x\nii. y\n", "list(i. \"x\nii. y\")")]
fn test_list_markers(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Markup that looks like a marker, but isn't one
#[rstest]
#[case::ellipsis_at_line_start("...and then\n", "paragraph \"&#8230;&#8203;and then\"")]
#[case::strong_at_line_start("**bold** text\n", "paragraph \"bold text\"")]
#[case::number_without_space("1.5 cups\n", "paragraph \"1.5 cups\"")]
#[case::dash_without_space("-x\n", "paragraph \"-x\"")]
#[case::block_title(".Title\n* a\n", "list(* \"a\")")]
fn test_list_marker_lookalikes(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// An item's text belongs to that item, whatever follows it
#[rstest]
#[case::multiline("* a\nb\n", "list(* \"a\nb\")")]
#[case::continued_item_then_item(
    "* one\n+\nmore\n* two\n",
    "list(* \"one\"(paragraph \"more\"), * \"two\")"
)]
#[case::two_continuations(
    "* one\n+\nmore\n+\nevenmore\n* two\n",
    "list(* \"one\"(paragraph \"more\", paragraph \"evenmore\"), * \"two\")"
)]
#[case::continued_listing_then_item(
    "* one\n+\n----\ncode\n----\n* two\n",
    "list(* \"one\"(listing \"code\"), * \"two\")"
)]
#[case::text_after_attached_block(
    "* a\n+\n----\nx\n----\nmore text\n* b\n",
    "list(* \"a\"(listing \"x\", paragraph \"more text\"), * \"b\")"
)]
#[case::multiline_attached_paragraph(
    "* a\n+\nline one\nline two\n",
    "list(* \"a\"(paragraph \"line one\nline two\"))"
)]
#[case::continued_open_block(
    "* item\n+\n--\nfoo\n--\n",
    "list(* \"item\"(open(paragraph \"foo\")))"
)]
#[case::continued_open_block_then_item(
    "* item\n+\n--\nfoo\n--\n* two\n",
    "list(* \"item\"(open(paragraph \"foo\")), * \"two\")"
)]
fn test_list_item_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Inside a section, the paragraph attached to an item stays there when the next item starts
/// (it used to be added to the section's title)
#[rstest]
#[case::list(
    "== Head\n\n* a\n+\nmore\n* b\n",
    "section \"Head\"(list(* \"a\"(paragraph \"more\"), * \"b\"))"
)]
#[case::nested_list(
    "== Head\n\n* a\n+\nmore\n** b\n",
    "section \"Head\"(list(* \"a\"(paragraph \"more\", list(** \"b\"))))"
)]
#[case::dlist(
    "== Head\n\nA:: a\n+\nmore\nB:: b\n",
    "section \"Head\"(dlist(\"A\":: \"a\"(paragraph \"more\"), \"B\":: \"b\"))"
)]
fn test_attached_paragraph_in_section(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Like Asciidoctor, the indentation of an item's lazy lines is not part of its text, while a
/// paragraph's (attached or not) keeps it
#[rstest]
#[case::list_item(
    "* one\n  continued text\n* two\n",
    "list(* \"one\ncontinued text\", * \"two\")"
)]
#[case::dlist_item("A:: a\n  more\n", "dlist(\"A\":: \"a\nmore\")")]
#[case::attached_paragraph("* a\n+\npara\n  more\n", "list(* \"a\"(paragraph \"para\n  more\"))")]
#[case::paragraph("Para\n  indented\n", "paragraph \"Para\n  indented\"")]
fn test_list_item_lazy_line_indentation(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// What ends a list, and what comes before it
#[rstest]
#[case::block_without_continuation(
    "* one\n[source,rust]\n----\nfn x() {}\n----\n* two\n",
    "list(* \"one\") listing \"fn x() {}\" list(* \"two\")"
)]
#[case::heading_then_list("== Head\n* a\n* b\n", "section \"Head\"(list(* \"a\", * \"b\"))")]
#[case::paragraph_between(
    "* one\n\nA paragraph.\n\n* two\n",
    "list(* \"one\") paragraph \"A paragraph.\" list(* \"two\")"
)]
#[case::literal_without_continuation("* one\n....\nlit\n....\n", "list(* \"one\") literal \"lit\"")]
#[case::comment_separator(
    ". one\n. two\n\n//-\n\n. new list\n",
    "list(. \"one\", . \"two\") list(. \"new list\")"
)]
fn test_list_ends(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A list directly after a description list item belongs to that item
#[test]
fn test_list_after_dlist_item() {
    assert_eq!(
        block_outline("Term:: def\n* item\n* item2\nTerm2:: def2\n"),
        "dlist(\"Term\":: \"def\"(list(* \"item\", * \"item2\")), \"Term2\":: \"def2\")"
    );
}

/// Any kind of block can be attached to an item, and it stays in the item, even when the document
/// ends before the block does
#[rstest]
#[case::admonition_paragraph("* a\n+\nNOTE: hi\n", "list(* \"a\"(admonition(paragraph \"hi\")))")]
#[case::admonition_paragraph_then_item(
    "* a\n+\nNOTE: hi\n* b\n",
    "list(* \"a\"(admonition(paragraph \"hi\")), * \"b\")"
)]
#[case::admonition_paragraph_blank_line_item(
    "* a\n+\nNOTE: hi\n\n* b\n",
    "list(* \"a\"(admonition(paragraph \"hi\")), * \"b\")"
)]
#[case::admonition_block(
    "* a\n* b\n+\n[NOTE]\n====\ntext\n====\n",
    "list(* \"a\", * \"b\"(admonition(example(paragraph \"text\"))))"
)]
#[case::unterminated_listing("* a\n+\n----\n", "list(* \"a\"(listing))")]
#[case::unterminated_example_with_list(
    "* a\n+\n====\n* x\n",
    "list(* \"a\"(example(list(* \"x\"))))"
)]
#[case::admonition_block_then_paragraph(
    "* item\n+\n[NOTE]\n====\nin\n====\n\nplain\n",
    "list(* \"item\"(admonition(example(paragraph \"in\")))) paragraph \"plain\""
)]
#[case::admonition_block_then_item(
    "* item\n+\n[NOTE]\n====\nin\n====\n* two\n",
    "list(* \"item\"(admonition(example(paragraph \"in\"))), * \"two\")"
)]
#[case::unterminated_admonition_block(
    "* a\n+\n[NOTE]\n====\nx\n",
    "list(* \"a\"(admonition(example(paragraph \"x\"))))"
)]
#[case::image("* a\n+\nimage::x.png[]\n* b\n", "list(* \"a\"(image), * \"b\")")]
#[case::thematic_break("* a\n+\n'''\n* b\n", "list(* \"a\"(break), * \"b\")")]
#[case::page_break("* a\n+\n<<<\n* b\n", "list(* \"a\"(break), * \"b\")")]
fn test_attached_blocks(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// An attached paragraph takes the attributes above it, like any other paragraph
#[rstest]
#[case::role("* a\n+\n[role=special]\npara\n", "roles", "[\"special\"]")]
#[case::id("* a\n+\n[[para-id]]\npara\n", "attributes", "{\"id\":\"para-id\"}")]
fn test_attached_paragraph_metadata(#[case] adoc: &str, #[case] key: &str, #[case] expected: &str) {
    let asg = parsed_asg(adoc);
    let attached = &asg["blocks"][0]["items"][0]["blocks"][0];
    assert_eq!(
        attached["metadata"][key].to_string(),
        expected,
        "{attached}"
    );
}

/// A styled paragraph attached to an item keeps its style (`[verse]` paragraphs aren't
/// supported yet; see the roadmap)
#[rstest]
#[case::quote("* a\n+\n[quote]\nfoo\n", "list(* \"a\"(quote(paragraph \"foo\")))")]
fn test_attached_styled_paragraphs(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Like Asciidoctor (which makes it a role), `[NOTE]` above a list doesn't make an admonition
#[test]
fn test_admonition_label_above_list() {
    assert_eq!(
        block_outline("[NOTE]\n* a\n* b\n\nplain\n"),
        "list(* \"a\", * \"b\") paragraph \"plain\""
    );
}

/// Like Asciidoctor, a bare URL runs to whitespace (or a bracket), less the punctuation that ends
/// a sentence or closes formatting
#[rstest]
#[case::dash("see http://x.com/my-page now", "http://x.com/my-page")]
#[case::underscore("see http://x.com/a_b now", "http://x.com/a_b")]
#[case::percent("see http://x.com/a%20b now", "http://x.com/a%20b")]
#[case::semicolons("see http://x.com/a;;b now", "http://x.com/a;;b")]
#[case::tilde("see http://x.com/a~b!", "http://x.com/a~b")]
#[case::comma_after("see http://x.com/a;b, then", "http://x.com/a;b")]
#[case::parenthesis_after("(see http://x.com/a)", "http://x.com/a")]
#[case::strong("*see http://x.com/a* now", "http://x.com/a")]
#[case::non_ascii("see http://x.com/caf\u{e9} now", "http://x.com/caf\u{e9}")]
fn test_bare_urls(#[case] adoc: &str, #[case] url: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(&format!("href=\"{url}\"")), "{html}");
}

/// A URL in a term doesn't stop the term at the semicolons in it
#[test]
fn test_url_in_term() {
    let html = render_asciidoctor_embedded_from_str("see http://x.com/a;;b and foo;; bar\n");
    assert!(
        html.contains("<dt class=\"hdlist1\">see <a href=\"http://x.com/a;;b\""),
        "{html}"
    );
}

/// A marker can have space before it, as in Asciidoctor
#[rstest]
#[case::two("foo :: bar\n")]
#[case::three("foo ::: bar\n")]
#[case::four("foo :::: bar\n")]
#[case::semicolons("foo ;; bar\n")]
#[case::tab("foo\t:: bar\n")]
#[case::next_line("foo ::\nbar\n")]
#[case::indented("  foo :: bar\n")]
fn test_marker_after_space(#[case] adoc: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains("<dt class=\"hdlist1\">foo"), "{html}");
    assert!(html.contains("<p>bar</p>"), "{html}");
}

/// Only the first marker on a line is one
#[rstest]
#[case::unspaced("a:: b:: c\n", "b:: c")]
#[case::spaced("a :: b :: c\n", "b :: c")]
#[case::other_marker("a:: b ;; c\n", "b ;; c")]
fn test_second_marker_on_a_line_is_text(#[case] adoc: &str, #[case] definition: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert_eq!(html.matches("<dt").count(), 1, "{html}");
    assert!(html.contains(&format!("<p>{definition}</p>")), "{html}");
}

/// A heading, list item, block title or admonition line stays one with a marker in it
#[rstest]
#[case::heading("== A :: b\n", ">A :: b</h2>")]
#[case::unordered("* item :: d\n", "<p>item :: d</p>")]
#[case::hyphen("- item:: d\n", "<p>item:: d</p>")]
#[case::ordered(". item :: d\n", "<p>item :: d</p>")]
#[case::numbered("1. item :: d\n", "<p>item :: d</p>")]
#[case::title(".T :: u\n----\nx\n----\n", ">T :: u</div>")]
#[case::admonition("NOTE: a :: b\n", "a :: b")]
fn test_lines_that_a_marker_leaves_alone(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(!html.contains("<dt"), "{html}");
    assert!(html.contains(expected), "{html}");
}

/// An attribute or anchor line ends a paragraph, so a list after it is a list
#[rstest]
#[case::anchor("text\n[[id]]\n* a\n", "paragraph \"text\" list(* \"a\")")]
#[case::attributes("text\n[.role]\n* a\n", "paragraph \"text\" list(* \"a\")")]
#[case::paragraph("text\n[[id]]\nmore\n", "paragraph \"text\" paragraph \"more\"")]
fn test_attribute_lines_end_paragraphs(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Lists nest by marker identity: a marker that isn't open yet starts a deeper list, and one
/// that is open closes back to its level
#[rstest]
#[case::nested(
    "* parent\n** nested\n** nested two\n* parent two\n",
    "list(* \"parent\"(list(** \"nested\", ** \"nested two\")), * \"parent two\")"
)]
#[case::three_levels(
    "* parent\n** child\n*** grandchild\n** child two\n* parent two\n",
    "list(* \"parent\"(list(** \"child\"(list(*** \"grandchild\")), ** \"child two\")), * \"parent two\")"
)]
#[case::ordered_depths(
    ". one\n.. one-a\n... one-a-i\n. two\n",
    "list(. \"one\"(list(.. \"one-a\"(list(... \"one-a-i\")))), . \"two\")"
)]
#[case::mixed(
    ". one\n.. one-a\n* mixed\n. two\n",
    "list(. \"one\"(list(.. \"one-a\"(list(* \"mixed\")))), . \"two\")"
)]
#[case::mixed_siblings("* a\n. b\n* c\n", "list(* \"a\"(list(. \"b\")), * \"c\")")]
#[case::dash_under_star(
    "* a\n- b\n- c\n* d\n",
    "list(* \"a\"(list(- \"b\", - \"c\")), * \"d\")"
)]
#[case::numbered_under_dot(". a\n1. b\n2. c\n", "list(. \"a\"(list(1. \"b\", 2. \"c\")))")]
#[case::shorter_marker_nests(
    "** starts deep\n*** deeper\n* shallow\n",
    "list(** \"starts deep\"(list(*** \"deeper\"(list(* \"shallow\")))))"
)]
#[case::lazy_line_then_nested("* a\nlazy\n** b\n", "list(* \"a\nlazy\"(list(** \"b\")))")]
#[case::continuation_on_nested(
    "* a\n** b\n+\nattached to b\n* c\n",
    "list(* \"a\"(list(** \"b\"(paragraph \"attached to b\"))), * \"c\")"
)]
#[case::continuation_then_nested_list(
    "* parent\n+\n. one\n. two\n",
    "list(* \"parent\"(list(. \"one\", . \"two\")))"
)]
fn test_nested_lists(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// Blank lines between items don't end a list; the next line decides. A blank line before a
/// `+` attaches the block to the top-level item
#[rstest]
#[case::blank_between_items("* one\n* two\n\n* three\n", "list(* \"one\", * \"two\", * \"three\")")]
#[case::two_blank_lines("* one\n\n\n* two\n", "list(* \"one\", * \"two\")")]
#[case::blank_before_nested("* a\n\n** b\n\n* c\n", "list(* \"a\"(list(** \"b\")), * \"c\")")]
#[case::blank_then_other_marker("* a\n\n. b\n", "list(* \"a\"(list(. \"b\")))")]
#[case::continuation_blank_item(
    "* one\n+\npara\n\n* two\n",
    "list(* \"one\"(paragraph \"para\"), * \"two\")"
)]
#[case::ancestor_continuation(
    "* a\n** b\n\n+\nattached to a\n",
    "list(* \"a\"(list(** \"b\"), paragraph \"attached to a\"))"
)]
#[case::ancestor_continuation_three_levels(
    "* a\n** b\n*** c\n\n+\none blank\n",
    "list(* \"a\"(list(** \"b\"(list(*** \"c\"))), paragraph \"one blank\"))"
)]
#[case::ancestor_continuation_two_blank_lines(
    "* a\n** b\n*** c\n\n\n+\ntwo blanks\n",
    "list(* \"a\"(list(** \"b\"(list(*** \"c\"))), paragraph \"two blanks\"))"
)]
#[case::ancestor_continuation_top_level(
    "* a\n\n+\nsolo ancestor\n",
    "list(* \"a\"(paragraph \"solo ancestor\"))"
)]
fn test_blank_lines_between_items(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// A delimited block attached to an item has its own lists; the outer list resumes after it
#[test]
fn test_list_scopes() {
    assert_eq!(
        block_outline("* a\n+\n--\npara\n\n* inner\n--\n* b\n"),
        "list(* \"a\"(open(paragraph \"para\", list(* \"inner\"))), * \"b\")"
    );
}

/// A list after a description list item belongs to it, even after a blank line
#[test]
fn test_list_after_dlist_item_and_blank_line() {
    assert_eq!(
        block_outline_with_timeout("Term:: def\n\n* item\n"),
        "dlist(\"Term\":: \"def\"(list(* \"item\")))"
    );
}

/// Description lists follow the same rules as other lists: their items take the lines that
/// follow, `+` attaches a block, blank lines don't end them, and lists nest in their items
#[rstest]
#[case::lazy_line(
    "A:: a\nmore a\nB:: b\n",
    "dlist(\"A\":: \"a\nmore a\", \"B\":: \"b\")"
)]
#[case::continuation(
    "A:: a\n+\npara\nB:: b\n",
    "dlist(\"A\":: \"a\"(paragraph \"para\"), \"B\":: \"b\")"
)]
#[case::blank_between_items("A:: a\n\nB:: b\n", "dlist(\"A\":: \"a\", \"B\":: \"b\")")]
#[case::ancestor_continuation(
    "A:: a\n\n\nB:: b\n\n+\npara\n",
    "dlist(\"A\":: \"a\", \"B\":: \"b\"(paragraph \"para\"))"
)]
#[case::text_after_blank_line(
    "A:: a\n\nText\nmore text\n",
    "dlist(\"A\":: \"a\") paragraph \"Text\nmore text\""
)]
#[case::block_without_continuation(
    "A:: a\n....\nlit\n....\n",
    "dlist(\"A\":: \"a\") literal \"lit\""
)]
#[case::two_terms("A::\nB:: b\n", "dlist(\"A\" \"B\":: \"b\")")]
#[case::two_terms_blank_line("A::\n\nB:: b\n", "dlist(\"A\" \"B\":: \"b\")")]
#[case::three_terms("A::\nB::\nC:: c\n", "dlist(\"A\" \"B\" \"C\":: \"c\")")]
#[case::terms_after_described_item(
    "A:: a\nB::\nC:: c\n",
    "dlist(\"A\":: \"a\", \"B\" \"C\":: \"c\")"
)]
#[case::terms_in_list_item("* x\nA::\nB:: b\n", "list(* \"x\"(dlist(\"A\" \"B\":: \"b\")))")]
#[case::indented_term("  A:: a\n", "dlist(\"A\":: \"a\")")]
#[case::indented_term_after_paragraph(
    "Intro\n\n  A:: a\n",
    "paragraph \"Intro\" dlist(\"A\":: \"a\")"
)]
#[case::in_list_item("* x\nA:: a\n", "list(* \"x\"(dlist(\"A\":: \"a\")))")]
#[case::list_item_after_term(
    "A:: a\n* x\nB:: b\n** y\n",
    "dlist(\"A\":: \"a\"(list(* \"x\")), \"B\":: \"b\"(list(** \"y\")))"
)]
fn test_description_lists(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// Each description list marker (`::`, `:::`, `::::`, `;;`) is its own list, and they nest by
/// marker like other lists
#[rstest]
#[case::semicolons(
    "A:: a\nB;; b\nC;; c\nD:: d\n",
    "dlist(\"A\":: \"a\"(dlist(\"B\":: \"b\", \"C\":: \"c\")), \"D\":: \"d\")"
)]
#[case::colons(
    "A:: a\nB::: b\nC:::: c\nD:: d\n",
    "dlist(\"A\":: \"a\"(dlist(\"B\":: \"b\"(dlist(\"C\":: \"c\")))), \"D\":: \"d\")"
)]
#[case::semicolons_first("A;; a\nB:: b\n", "dlist(\"A\":: \"a\"(dlist(\"B\":: \"b\")))")]
#[case::triple_colon_alone("A::: a\n", "dlist(\"A\":: \"a\")")]
#[case::after_blank_line("A:: a\n\nB;; b\n", "dlist(\"A\":: \"a\"(dlist(\"B\":: \"b\")))")]
// a term with another marker nests, rather than being another term
#[case::term_then_other_marker("A::\nB;; b\n", "dlist(\"A\":: \"\"(dlist(\"B\":: \"b\")))")]
#[case::terms_same_marker("A;;\nB;; b\n", "dlist(\"A\" \"B\":: \"b\")")]
#[case::in_list_item("* x\nT;; d\n", "list(* \"x\"(dlist(\"T\":: \"d\")))")]
#[case::colons_in_text("a::b::c\n", "paragraph \"a::b::c\"")]
// like Asciidoctor, a description on the line after its term loses its indentation
#[case::description_on_next_line("Term::\n  desc\n", "dlist(\"Term\":: \"desc\")")]
#[case::description_after_blank_line("Term::\n\nfoo\n", "dlist(\"Term\":: \"foo\")")]
#[case::description_after_whitespace_line("Term::\n   \nfoo\n", "dlist(\"Term\":: \"foo\")")]
fn test_nested_description_lists(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// The marker as written is in the graph, on the list and on its items
#[test]
fn test_description_list_markers_in_the_graph() {
    let asg = parsed_asg("A:: a\nB;; b\n");
    let outer = &asg["blocks"][0];
    let inner = &outer["items"][0]["blocks"][0];
    assert_eq!(outer["marker"], "::");
    assert_eq!(outer["items"][0]["marker"], "::");
    assert_eq!(inner["marker"], ";;");
    assert_eq!(inner["items"][0]["marker"], ";;");
}

/// A term that ends its line (`Term::`) counts that line, so the blocks after it have the right
/// line numbers
#[test]
fn test_lines_after_term_line() {
    let asg = parsed_asg("Term::\ndesc\n\nPara\n");
    assert_eq!(
        asg["blocks"][1]["location"][0]["line"], 4,
        "{}",
        asg["blocks"][1]
    );
}

/// A list item can't interrupt a paragraph, and a heading can't interrupt an item's text
#[rstest]
#[case::paragraph_then_marker("Text\n* a\n", "paragraph \"Text\n* a\"")]
#[case::block_title_line("text\n.Title\n* a\n", "paragraph \"text\n.Title\n* a\"")]
#[case::item_then_heading("* a\n== B\n\ntext\n", "list(* \"a\n== B\") paragraph \"text\"")]
fn test_list_interrupting_paragraph(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// An indented paragraph after an item is the item's, but (unlike in Asciidoctor) the next item
/// needs no blank line before it
#[rstest]
#[case::next_item("* a\n\n  b\n* c\n", "list(* \"a\"(literal \"b\"), * \"c\")")]
#[case::nested_item("* a\n\n  b\n** c\n", "list(* \"a\"(literal \"b\", list(** \"c\")))")]
#[case::after_nested(
    "* a\n** b\n\n  c\n\n* d\n",
    "list(* \"a\"(list(** \"b\"(literal \"c\"))), * \"d\")"
)]
fn test_literal_paragraphs_in_lists(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// An attribute or anchor line directly after an item doesn't end the list if an item follows it:
/// that item's list is nested as it would be without the line
#[rstest]
#[case::nested(
    ". a\n[loweralpha]\n.. b\n. c\n",
    "list(. \"a\"(list(.. \"b\")), . \"c\")"
)]
#[case::other_marker("* a\n[start=3]\n. b\n", "list(* \"a\"(list(. \"b\")))")]
#[case::anchor("* a\n[[i]]\n** b\n", "list(* \"a\"(list(** \"b\")))")]
#[case::two_lines("* a\n[[i]]\n[.r]\n** b\n", "list(* \"a\"(list(** \"b\")))")]
#[case::blank_line_after("* a\n[.r]\n\n** b\n", "list(* \"a\"(list(** \"b\")))")]
#[case::comment_after("* a\n[.r]\n// c\n** b\n", "list(* \"a\"(list(** \"b\")))")]
#[case::after_attached(
    "* a\n+\nx\n[.r]\n** b\n",
    "list(* \"a\"(paragraph \"x\", list(** \"b\")))"
)]
#[case::same_list("* a\n[.r]\n* b\n", "list(* \"a\", * \"b\")")]
#[case::outer_list("* a\n** b\n[.r]\n* c\n", "list(* \"a\"(list(** \"b\")), * \"c\")")]
#[case::continuation(
    "* a\n** b\n[.r]\n+\nc\n",
    "list(* \"a\"(list(** \"b\"(paragraph \"c\"))))"
)]
#[case::blank_line_before("* a\n\n[.r]\n* b\n", "list(* \"a\") list(* \"b\")")]
#[case::text("* a\n[.r]\ntext\n", "list(* \"a\") paragraph \"text\"")]
#[case::literal("* a\n[.r]\n  text\n", "list(* \"a\") literal \"text\"")]
#[case::verse("* a\n[verse]\ntext\n", "list(* \"a\") verse \"text\"")]
#[case::delimited("* a\n[.r]\n----\nb\n----\n", "list(* \"a\") listing \"b\"")]
#[case::end("* a\n[.r]\n", "list(* \"a\")")]
fn test_attribute_lines_in_lists(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline_with_timeout(adoc), expected);
}

/// The attributes above an item that joins a list that's already open aren't kept for the next
/// block
#[test]
fn test_attributes_above_an_item_of_an_open_list_are_dropped() {
    let asg = parsed_asg("* a\n[.r]\n* b\n\npara\n");
    assert!(asg["blocks"][0].get("metadata").is_none(), "{asg}");
    assert!(asg["blocks"][1].get("metadata").is_none(), "{asg}");
}

/// A checkbox isn't part of its item's text or marker; the item has attributes for it
#[test]
fn test_checkboxes() {
    let asg = parsed_asg("* [x] a\n* [ ] b\n* c\n");
    let items = &asg["blocks"][0]["items"];
    let attributes = |item: usize| &items[item]["metadata"]["attributes"];
    assert_eq!(attributes(0).to_string(), r#"{"checkbox":"","checked":""}"#);
    assert_eq!(attributes(1).to_string(), r#"{"checkbox":""}"#);
    assert!(items[2].get("metadata").is_none());
    assert_eq!(items[0]["marker"], "*");
    assert_eq!(items[0]["principal"][0]["value"], "a");
    assert_eq!(items[0]["principal"][0]["location"][0]["col"], 7);
}

/// Where a list marker is text, so is its checkbox
#[rstest]
#[case::paragraph("text\n* [x] a\n", "paragraph \"text\n* [x] a\"")]
#[case::listing("----\n* [x] a\n----\n", "listing \"* [x] a\"")]
fn test_checkboxes_in_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}
