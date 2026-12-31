pub mod common;

use asciidocr::{parser::Parser, scanner::Scanner};
use std::fs;

use common::{
    assert_parsed_doc_matches_expected_asg, assert_parsed_doc_matches_expected_asg_from_str,
    block_outline, block_outline_from_file, block_tree, top_level_block_names,
};
use rstest::rstest;

#[rstest]
#[case::para_single_line("blocks/para-single-line")]
#[case::para_hardbreaks("blocks/para-hardbreaks")]
#[case::para_two_lines_space_between("blocks/para-two-paras-line-between")]
#[case::para_internal_line_break("blocks/para-internal-line-break")]
fn test_paragraphs(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[rstest]
#[case::header_title_only("blocks/document-header")]
#[case::header_attrs("blocks/document-attr")]
fn test_document(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[rstest]
#[case::single_unordered("blocks/unordered-list")]
#[case::many_unordered("blocks/unordered-list-many-items")]
#[case::complex_unordered("blocks/unordered-list-complex")]
#[case::complex_unordered_open_block("blocks/unordered-list-complex-open-block")]
#[case::single_ordered("blocks/ordered-list")]
#[case::many_unordered("blocks/ordered-list-many-items")]
#[case::description_simple("blocks/description-list-simple")]
#[case::description_complex("blocks/description-list-complex")]
#[case::unordered_title("blocks/unordered-list-title")]
#[case::ordered_title("blocks/ordered-list-title")]
#[case::description_title("blocks/description-list-title")]
fn test_lists(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

// Note that "Heading1"s are treated as document or 0-levels
#[rstest]
#[case::heading2("== ", 1)]
#[case::heading3("=== ", 2)]
#[case::heading4("==== ", 3)]
#[case::heading5("===== ", 4)]
fn test_simple_heading_sections(#[case] heading_markup: &str, #[case] section_level: usize) {
    let offset = heading_markup.len(); // counts up to the beginning of the text
    let text_start = offset + 1;
    let text_end = offset + "Section Title".len();

    let adoc_str = fs::read_to_string("tests/data/blocks/headings-sections.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("MARKUP", heading_markup);
    let asg_json_str = fs::read_to_string("tests/data/blocks/headings-sections.json")
        .expect("Unable to read asg json test template")
        .replace("91", &text_start.to_string()) // title text start
        .replace("92", &text_end.to_string()) // title text end
        .replace("93", &section_level.to_string()); // "level"
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::nested_two_in_one("blocks/nested-headings")]
#[case::nested_two_in_one_multiple("blocks/nested-headings-multiple")]
fn test_nested_sections(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[rstest]
#[case::delimited_sidebar("****", "sidebar")]
#[case::delimited_example("====", "example")]
#[case::delimited_quote("____", "quote")]
#[case::delimited_open("--", "open")]
fn test_delimited_blocks_no_meta(#[case] delimiter: &str, #[case] name: &str) {
    let adoc_str = fs::read_to_string("tests/data/blocks/delimited-block.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("****", delimiter);
    let mut asg_json_str = fs::read_to_string("tests/data/blocks/delimited-block.json")
        .expect("Unable to read asg json test template")
        .replace("sidebar", name)
        .replace("****", delimiter);

    // fix location numbering
    if name == "open" {
        asg_json_str = asg_json_str.replace("5, \"col\": 4", "5, \"col\": 2");
    }

    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::delimited_sidebar("****", "sidebar")]
//#[case::delimited_example("====", "example")]
//#[case::delimited_quote("____", "quote")]
//#[case::delimited_open("--", "open")]
fn test_delimited_blocks_no_meta_spaces(#[case] delimiter: &str, #[case] name: &str) {
    let adoc_str = fs::read_to_string("tests/data/blocks/delimited-block-spaced.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("****", delimiter);
    let mut asg_json_str = fs::read_to_string("tests/data/blocks/delimited-block-spaced.json")
        .expect("Unable to read asg json test template")
        .replace("sidebar", name)
        .replace("****", delimiter);

    // fix location numbering
    if name == "open" {
        asg_json_str = asg_json_str.replace("5, \"col\": 4", "5, \"col\": 2");
    }

    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[test]
fn test_delimited_comment_at_eof() {
    let fn_pattern = "blocks/comment-eof";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[rstest]
#[case::note("NOTE")]
#[case::note("TIP")]
#[case::note("IMPORTANT")]
#[case::note("CAUTION")]
#[case::note("WARNING")]
fn test_admontions_non_delimited(#[case] admonition: &str) {
    let text_start = admonition.len() + 3;
    let text_end = text_start + 9; // "Notice me!"
    let adoc_str = fs::read_to_string("tests/data/blocks/admonition-inline.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("NOTE", admonition);
    let asg_json_str = fs::read_to_string("tests/data/blocks/admonition-inline.json")
        .expect("Unable to read asg json test template")
        .replace("TEXT_START", &text_start.to_string())
        .replace("TEXT_END", &text_end.to_string())
        .replace("DELIMITER", &format!("{}: ", admonition))
        .replace("ADMONITION", &admonition.to_lowercase());

    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

/// An inline-style admonition ends with its paragraph, wherever that is
#[rstest]
#[case::at_eof("blocks/admonition-inline-eof")]
#[case::before_section("blocks/admonition-inline-then-section")]
fn test_admontions_non_delimited_end(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Block roles (classes) can be applied
fn test_block_meta() {
    let fn_pattern = "blocks/metadata-role-para";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_block_meta_source() {
    let fn_pattern = "blocks/metadata-source-lang";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_block_meta_appropriately_affects_leaf_blocks() {
    let fn_pattern = "blocks/quotes-no-delimiter";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[rstest]
#[case::delimited("blocks/literal")]
#[case::paragraph("blocks/literal-paragraph")]
fn test_literal(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[rstest]
#[case::lines("blocks/verse")]
#[case::stanzas("blocks/verse-stanzas")]
fn test_verse(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Block roles (classes) can be applied
fn test_block_title_or_label() {
    let fn_pattern = "blocks/block-label";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_block_anchor() {
    let fn_pattern = "blocks/block-anchor";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_block_image() {
    let fn_pattern = "blocks/image-block";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_block_image_alt_text() {
    let fn_pattern = "blocks/image-block-alt-text";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_block_figure() {
    let fn_pattern = "blocks/image-block-figure";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_include() {
    let fn_pattern = "blocks/include";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_include_lines() {
    let fn_pattern = "blocks/include-lines";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_include_tags() {
    let fn_pattern = "blocks/include-tags";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_include_tags_xml() {
    let fn_pattern = "blocks/include-tags-xml";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_include_respects_internal_breaks() {
    let fn_pattern = "blocks/include-respects-internal-breaks";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_table_simple() {
    let fn_pattern = "blocks/table-simple";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_table_star_cols_option_header() {
    let fn_pattern = "blocks/table-cols-star-header-opt";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_table_implicit_header() {
    let fn_pattern = "blocks/table-header-implicit";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_table_implicit_cols() {
    let fn_pattern = "blocks/table-cols-implicit";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_table_with_caption_id() {
    let fn_pattern = "blocks/table-with-caption-id";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_code_callouts() {
    let fn_pattern = "blocks/code-callouts";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_dangling_markup_in_heading() {
    let fn_pattern = "blocks/heading-with-dangling-hash";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// A section starts at the top level (here), whatever block comes before it
#[rstest]
#[case::sidebar("****\nSidebar.\n****\n\n== Sec\n\nText.\n", &["sidebar", "section"])]
#[case::example("====\nExample.\n====\n\n== Sec\n\nText.\n", &["example", "section"])]
#[case::quote("[quote]\n____\nQuoted.\n____\n\n== Sec\n\nText.\n", &["quote", "section"])]
#[case::open("--\nOpen.\n--\n\n== Sec\n\nText.\n", &["open", "section"])]
#[case::table("|===\n|a\n|===\n\n== Sec\n\nText.\n", &["table", "section"])]
#[case::admonition_block("[NOTE]\n====\nNote.\n====\n\n== Sec\n\nText.\n", &["admonition", "section"])]
#[case::list("* item\n\n== Sec\n\nText.\n", &["list", "section"])]
fn test_section_after_block_is_not_nested(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(top_level_block_names(adoc), expected);
}

/// Sections of a lower level still belong to the section above them
#[test]
fn test_subsections_stay_nested() {
    assert_eq!(
        top_level_block_names("== One\n\n=== Sub\n\nText.\n\n== Two\n\nText.\n"),
        ["section", "section"]
    );
}

/// The same holds inside a section: a subsection is a child of the section, not of the block
/// that precedes it
#[rstest]
#[case::sidebar(
    "== A\n\n****\nx\n****\n\n=== B\n\ntext\n\n== C\n\nmore\n",
    "section(sidebar(paragraph),section(paragraph)) section(paragraph)"
)]
#[case::inline_admonition(
    "== A\n\nNOTE: n\n\n=== B\n\ntext\n",
    "section(admonition(paragraph),section(paragraph))"
)]
#[case::table(
    "== A\n\n|===\n|a\n|===\n\n=== B\n\ntext\n",
    "section(table(tableCell),section(paragraph))"
)]
fn test_subsection_after_block_is_not_nested(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_tree(adoc), expected);
}

/// Like Asciidoctor, plain table cells don't parse list markup (only AsciiDoc `a|` cells would),
/// so a cell that starts with a list marker is text; `|* a` used to fail the whole conversion.
/// So are description list markers and admonition labels (`|x:: y`, `|NOTE: x`)
#[rstest]
#[case::list_markers(
    "|===\n|* a | 1. b\n|===\n",
    "table(tableCell \"* a \", tableCell \" 1. b\")"
)]
#[case::description_list_markers(
    "|===\n|c;; d |x:: y\n|===\n",
    "table(tableCell \"c;; d \", tableCell \"x:: y\")"
)]
#[case::admonition_label(
    "|===\n|NOTE: x |b\n|===\n",
    "table(tableCell \"NOTE: x \", tableCell \"b\")"
)]
fn test_list_markers_in_table_cells_are_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A heading's title is its own line, and like Asciidoctor, a heading can't interrupt a
/// paragraph
#[rstest]
#[case::text_after_heading("== Head\nText\n", "section \"Head\"(paragraph \"Text\")")]
#[case::heading_after_text("Text\n== B\n", "paragraph \"Text\n== B\"")]
#[case::heading_after_blank_line("Text\n\n== B\n", "paragraph \"Text\" section \"B\"")]
fn test_heading_lines(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Like Asciidoctor, a delimiter interrupts a paragraph, and the text after a closing delimiter
/// is a new paragraph (`Text` then `----` is a setext title in Asciidoctor, which we don't support,
/// so these use other delimiters)
#[rstest]
#[case::literal_after_text("Text\n....\nx\n....\n", "paragraph \"Text\" literal \"x\"")]
#[case::sidebar_after_text("Text\n****\nx\n****\n", "paragraph \"Text\" sidebar(paragraph \"x\")")]
#[case::text_after_listing(
    "Para\n\n----\nx\n----\nmore\n",
    "paragraph \"Para\" listing \"x\" paragraph \"more\""
)]
#[case::text_after_literal("....\nx\n....\nmore\n", "literal \"x\" paragraph \"more\"")]
#[case::text_after_sidebar("****\nx\n****\nmore\n", "sidebar(paragraph \"x\") paragraph \"more\"")]
#[case::in_section(
    "== S\n\n....\nx\n....\nmore\n",
    "section \"S\"(literal \"x\", paragraph \"more\")"
)]
fn test_delimiters_end_paragraphs(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A delimited block inside another one, and the text after each
#[rstest]
#[case::sidebar_in_example(
    "====\nouter\n****\ninner\n****\nafter inner\n====\nafter\n",
    "example(paragraph \"outer\", sidebar(paragraph \"inner\"), paragraph \"after inner\") paragraph \"after\""
)]
#[case::open_in_example(
    "====\nouter\n--\ninner\n--\n====\nafter\n",
    "example(paragraph \"outer\", open(paragraph \"inner\")) paragraph \"after\""
)]
#[case::only_a_sidebar(
    "====\n****\ninner\n****\n====\nafter\n",
    "example(sidebar(paragraph \"inner\")) paragraph \"after\""
)]
fn test_nested_delimited_blocks(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A delimited block in an included file that opens on the same line number as the block the
/// include is in is a block of its own (the lines of the two files are counted separately)
#[test]
fn test_delimited_block_in_include() {
    assert_eq!(
        block_outline_from_file("blocks/include-delimited.adoc"),
        "paragraph \"x\" example(paragraph \"first\", paragraph \"a\", sidebar(paragraph \"sidebar in the include\"), paragraph \"last\") paragraph \"after\""
    );
}

/// Generated section ids are for the backends and for xrefs, not part of the graph: the ASG
/// (TCK) output has no `id` for a section without an explicit one. An xref to it gets the title.
#[test]
fn test_generated_section_ids_stay_out_of_the_graph() {
    let asg = common::parsed_asg("== My Section\n\nSee <<_my_section>>.\n");
    let section = &asg["blocks"][0];
    assert!(section.get("id").is_none(), "{section}");
    assert!(
        !section.to_string().contains("_my_section\\\""),
        "{section}"
    );
    let xref = &section["blocks"][0]["inlines"][1];
    assert_eq!(xref["target"], "_my_section");
    assert_eq!(xref["inlines"][0]["value"], "My Section", "{xref}");
}

/// An xref with its own text (`<<id,text>>`) keeps it, and its target is the id alone
#[test]
fn test_xref_custom_text() {
    let asg = common::parsed_asg("== A\n\nSee <<_a,the A section>>.\n");
    let xref = &asg["blocks"][0]["blocks"][0]["inlines"][1];
    assert_eq!(xref["target"], "_a", "{xref}");
    assert_eq!(xref["inlines"][0]["value"], "the A section", "{xref}");
}

/// Found by the fuzz run (tests/fuzz_tests.rs): markup on the last line of a file, with no newline
/// after it, made the scanner run past the end of the input (a panic) or loop forever
#[rstest]
#[case::example_delimiter("====", "example")]
#[case::example_delimiter_after_text("x\n\n====", "paragraph \"x\" example")]
#[case::block_anchor("text\n\n[[para-id]]", "paragraph \"text\"")]
#[case::attribute_entry("text\n\n:cat: George", "paragraph \"text\"")]
#[case::header_attribute_entry("= Title\n:foo: bar", "")]
#[case::equals_signs_without_space("====x", "paragraph \"====x\"")]
#[case::inline_image_name("image:", "paragraph \"image:\"")]
#[case::block_image_without_brackets("image::pixel", "paragraph \"image::pixel\"")]
#[case::block_image_unclosed("image::ab.png[Alt", "paragraph \"image::ab.png[Alt\"")]
#[case::inline_image_without_brackets("An image:c&d.png", "paragraph \"An image:c&d.png\"")]
// without its brackets on its own line, an image macro doesn't reach a later line's `]`
#[case::image_then_bracket_later("image::x.png\nlater ]\n", "paragraph \"image::x.png\nlater ]\"")]
#[case::inline_style_unclosed("a [.role", "paragraph \"a [.role\"")]
fn test_markup_at_end_of_file(#[case] adoc: &str, #[case] expected: &str) {
    let asg = common::parsed_asg_with_timeout(adoc);
    let outline = match asg["blocks"].as_array() {
        Some(_) => block_outline(adoc),
        None => String::new(),
    };
    assert_eq!(outline, expected);
}

/// Found by the fuzz run: a table whose first row isn't all on one line stopped the whole process
/// ("Error creating table"). As in Asciidoctor, the cells on the first line are the columns
#[rstest]
#[case::one_cell_per_line("|===\n|a\n|b\n|===\n", "table(tableCell \"a\", tableCell \"b\")")]
#[case::first_line_one_cell(
    "|===\n|Name\n\n|a\n|1\n|===\n",
    "table(tableCell \"Name\", tableCell \"a\", tableCell \"1\")"
)]
fn test_tables_with_one_cell_on_the_first_line(#[case] adoc: &str, #[case] expected: &str) {
    let asg = common::parsed_asg_with_timeout(adoc);
    assert_eq!(asg["blocks"][0]["metadata"]["attributes"]["cols"], "1");
    assert_eq!(block_outline(adoc), expected);
}

/// An include that can't be read (a directory, here) is skipped with a warning; it used to stop
/// the whole process
#[test]
fn test_unreadable_include_is_skipped() {
    assert_eq!(
        block_outline_from_file("blocks/include-unreadable.adoc"),
        "paragraph \"before\" paragraph \"after\""
    );
}

/// Found by the full fuzz run: inputs that made the parser panic, and what Asciidoctor makes of
/// them
#[rstest]
#[case::lone_colon(":", "paragraph \":\"")]
#[case::attribute_reference_at_end(":cat: George\n\n{", "paragraph \"{\"")]
#[case::ampersand_at_end("bar &", "paragraph \"bar &\"")]
#[case::include_without_brackets("include::x.adoc]\n", "paragraph \"include::x.adoc]\"")]
#[case::stray_quote_in_attributes("[role=\"foo\"\"]\npara\n", "paragraph \"para\"")]
#[case::pipe_in_list_item("* |s cool\n", "list(* \"|s cool\")")]
#[case::pipe_outside_table("|not a table\n", "paragraph \"|not a table\"")]
fn test_inputs_found_by_fuzzing(#[case] adoc: &str, #[case] expected: &str) {
    common::parsed_asg_with_timeout(adoc);
    assert_eq!(block_outline(adoc), expected);
}

/// Like Asciidoctor, a `+` line outside a list is text: it starts a paragraph of its own, which
/// takes the lines after it (it used to stop the conversion, or be dropped)
#[rstest]
#[case::after_paragraph("Para\n+\nafter\n", "paragraph \"Para\" paragraph \"+\nafter\"")]
#[case::after_blank_line("Para\n\n+\nafter\n", "paragraph \"Para\" paragraph \"+\nafter\"")]
#[case::alone(
    "Para\n\n+\n\nafter\n",
    "paragraph \"Para\" paragraph \"+\" paragraph \"after\""
)]
#[case::first_line("+\nafter\n", "paragraph \"+\nafter\"")]
#[case::twice("+\n+\nx\n", "paragraph \"+\" paragraph \"+\nx\"")]
#[case::after_heading("== Head\n+\nafter\n", "section \"Head\"(paragraph \"+\nafter\")")]
#[case::after_listing("----\nx\n----\n+\nafter\n", "listing \"x\" paragraph \"+\nafter\"")]
#[case::in_example(
    "====\na\n+\nb\n====\n",
    "example(paragraph \"a\", paragraph \"+\nb\")"
)]
#[case::in_block_in_list(
    "* x\n+\n====\na\n+\nb\n====\n",
    "list(* \"x\"(example(paragraph \"a\", paragraph \"+\nb\")))"
)]
#[case::after_header("= T\n\n+\nafter\n", "paragraph \"+\nafter\"")]
#[case::second_in_list("* a\n+\n+\nb\n", "list(* \"a\"(paragraph \"+\nb\"))")]
#[case::in_listing("----\na\n+\nb\n----\n", "listing \"a\n+\nb\"")]
#[case::author_line("= T\n+\n\ny\n", "paragraph \"y\"")]
#[case::revision_line("= T\nJane Doe\n+\n\ny\n", "paragraph \"y\"")]
#[case::in_verse("[verse]\n____\na\n+\nb\n____\n", "verse \"a\n+\nb\"")]
#[case::title_between_in_list("* a\n+\n.T\n+\nb\n", "list(* \"a\"(paragraph \"b\"))")]
#[case::anchor_between_in_list("* a\n+\n[[x]]\n+\nb\n", "list(* \"a\"(paragraph \"b\"))")]
#[case::comment_between_in_list("* a\n+\n// c\n+\nb\n", "list(* \"a\"(paragraph \"b\"))")]
#[case::attribute_between_in_list("* a\n+\n:foo: bar\n+\nb\n", "list(* \"a\"(paragraph \"b\"))")]
fn test_plus_line_outside_list_is_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A `+` in an included file is treated like one in the document
#[test]
fn test_plus_line_in_include() {
    assert_eq!(
        block_outline_from_file("blocks/include-plus.adoc"),
        "section \"H\"(paragraph \"Para\", paragraph \"+\nafter\", list(* \"a\"(paragraph \"+\nb\")))"
    );
}

/// A `+` line in a table doesn't stop the conversion either (which cell its text lands in is
/// another matter; see the roadmap)
#[test]
fn test_plus_line_in_table() {
    let adoc = "|===\n|a\n+\n|b\n|===\n";
    assert_eq!(top_level_block_names(adoc), ["table"]);
    assert!(common::parsed_text(adoc).contains('+'));
}

/// A `= Title` after content is a level 0 section, as in Asciidoctor (it used to stop the
/// conversion)
#[rstest]
#[case::after_paragraph(
    "x\n\n= One\n\na\n",
    "paragraph \"x\" section \"One\"(paragraph \"a\")"
)]
#[case::after_list(
    "* a\n\n= One\n\nmore\n",
    "list(* \"a\") section \"One\"(paragraph \"more\")"
)]
#[case::holds_sections(
    "x\n\n= One\n\n== Two\n\nb\n\n= Three\n\nc\n",
    "paragraph \"x\" section \"One\"(section \"Two\"(paragraph \"b\")) section \"Three\"(paragraph \"c\")"
)]
#[case::after_section(
    "== A\n\n=== B\n\n= One\n\na\n",
    "section \"A\"(section \"B\") section \"One\"(paragraph \"a\")"
)]
#[case::second_title("= T\n\n= One\n\na\n", "section \"One\"(paragraph \"a\")")]
fn test_level_zero_sections(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Comments, attribute entries and blank lines can come before the document title
#[rstest]
#[case::comment("// c\n= Title\n\ntext\n")]
#[case::comment_block("////\nc\n////\n= Title\n\ntext\n")]
#[case::attribute(":a: b\n= Title\n\ntext\n")]
#[case::blank_lines("\n\n= Title\n\ntext\n")]
fn test_title_below_the_first_line(#[case] adoc: &str) {
    let asg = common::parsed_asg(adoc);
    assert_eq!(asg["header"]["title"][0]["value"], "Title", "{asg}");
    assert_eq!(block_outline(adoc), "paragraph \"text\"");
}

/// A title can use the attributes set above it
#[test]
fn test_attribute_reference_in_title() {
    let adoc = ":product: Widget\n= {product} Guide\nJane Doe\n\ntext\n";
    let asg = common::parsed_asg(adoc);
    let title = asg["header"]["title"].to_string();
    assert!(title.contains("Widget") && title.contains("Guide"), "{asg}");
    assert_eq!(asg["header"]["authors"][0]["fullname"], "Jane Doe", "{asg}");
    assert_eq!(block_outline(adoc), "paragraph \"text\"");
}

/// Attributes above a title that isn't on the first line don't move to the first paragraph
#[test]
fn test_attributes_above_the_title_are_ignored() {
    let asg = common::parsed_asg("[[top]]\n= Title\n\ntext\n");
    assert_eq!(asg["header"]["title"][0]["value"], "Title", "{asg}");
    assert!(asg["blocks"][0].get("metadata").is_none(), "{asg}");
}

/// Like Asciidoctor, `::` (or `;;`) with no term before it is text (the text after it used to be
/// lost)
#[rstest]
#[case::after_list_item("* a\n:: b\n", "list(* \"a\n:: b\")")]
#[case::after_description("A:: a\n:: b\n", "dlist(\"A\":: \"a\n:: b\")")]
#[case::after_list_and_blank_line("* a\n\n:: b\n", "list(* \"a\") paragraph \":: b\"")]
#[case::after_paragraph("text\n:: b\n", "paragraph \"text\n:: b\"")]
#[case::alone(":: b\n", "paragraph \":: b\"")]
#[case::semicolons("* a\n;; b\n", "list(* \"a\n;; b\")")]
#[case::colon_term("::::: b\n", "dlist(\":\":: \"b\")")]
fn test_description_marker_without_a_term_is_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Attribute lists that used to make the parser panic: a lone quote as a value, and non-ASCII
/// text
#[rstest]
#[case::lone_role_quote("[role=\"]\ntext\n", "paragraph \"text\"")]
#[case::lone_quote("[foo=\"]\ntext\n", "paragraph \"text\"")]
#[case::unclosed_quote("[role=\"é]\ntext\n", "paragraph \"text\"")]
#[case::non_ascii("[aé]\ntext\n", "paragraph \"text\"")]
#[case::non_ascii_cols("[cols=\"é\"]\n|===\n|a\n|===\n", "table(tableCell \"a\")")]
#[case::in_macro("a image:x.png[role=\"] b\n", "paragraph \"a  b\"")]
fn test_attribute_lists_that_used_to_panic(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// An unclosed quote is part of the value, as in Asciidoctor, rather than costing it its last
/// character
#[test]
fn test_unclosed_quote_in_attribute_value() {
    let asg = common::parsed_asg("[role=\"foo]\ntext\n");
    assert_eq!(asg["blocks"][0]["metadata"]["roles"][0], "\"foo", "{asg}");
}

/// Like Asciidoctor, a `leveloffset` never stops the conversion: a signed value is relative, a
/// value that isn't a number resets the offset, and a level out of range is brought into it
#[rstest]
#[case::below_zero_title(
    "x\n\n:leveloffset: -1\n\n= One\n\na\n",
    "paragraph \"x\" section \"One\"(paragraph \"a\")",
    0
)]
#[case::to_zero(
    "x\n\n:leveloffset: -1\n\n== One\n",
    "paragraph \"x\" section \"One\"",
    0
)]
#[case::too_high("x\n\n:leveloffset: 9\n\n== A\n", "paragraph \"x\" section \"A\"", 5)]
#[case::huge("x\n\n:leveloffset: 200\n\n== A\n", "paragraph \"x\" section \"A\"", 5)]
#[case::not_a_number(
    "x\n\n:leveloffset: 2\n:leveloffset: y\n\n== A\n",
    "paragraph \"x\" section \"A\"",
    1
)]
#[case::empty(
    "x\n\n:leveloffset: 2\n:leveloffset:\n\n== A\n",
    "paragraph \"x\" section \"A\"",
    1
)]
#[case::unset(
    "x\n\n:leveloffset: 2\n:leveloffset!:\n\n== A\n",
    "paragraph \"x\" section \"A\"",
    1
)]
#[case::relative(
    "x\n\n:leveloffset: +1\n:leveloffset: +1\n\n== A\n",
    "paragraph \"x\" section \"A\"",
    3
)]
fn test_level_offsets(#[case] adoc: &str, #[case] expected: &str, #[case] level: u64) {
    assert_eq!(block_outline(adoc), expected);
    assert_eq!(common::parsed_asg(adoc)["blocks"][1]["level"], level);
}

/// Newlines are only kept apart from the text around them in description lists; a paragraph after
/// one is like any other
#[test]
fn test_paragraph_after_description_list() {
    let asg = common::parsed_asg("A:: a\n\nPara one\nline two\n");
    let inlines = &asg["blocks"][1]["inlines"];
    assert_eq!(inlines.as_array().map(Vec::len), Some(1), "{inlines}");
    assert_eq!(inlines[0]["value"], "Para one\nline two");
}

/// As in Asciidoctor, text on the lines after a cell is that cell's, every `|` in a table starts
/// a cell, and `\|` is a pipe
#[rstest]
#[case::next_line(
    "|===\n|a\nmore\n|b\n|===\n",
    "table(tableCell \"a\nmore\", tableCell \"b\")"
)]
#[case::after_a_row(
    "|===\n|a |b\nmore\n|c |d\n|===\n",
    "table(tableCell \"a \", tableCell \"b\nmore\", tableCell \"c \", tableCell \"d\")"
)]
#[case::after_blank_line(
    "|===\n|a\n\nmore\n|b\n|===\n",
    "table(tableCell \"a\n\nmore\", tableCell \"b\")"
)]
#[case::mid_line(
    "|===\n|a\nmore|b\n|===\n",
    "table(tableCell \"a\nmore\", tableCell \"b\")"
)]
#[case::list_marker(
    "|===\n|a\n* b\n|c\n|===\n",
    "table(tableCell \"a\n* b\", tableCell \"c\")"
)]
#[case::heading(
    "|===\n|a\n== b\n|c\n|===\n",
    "table(tableCell \"a\n== b\", tableCell \"c\")"
)]
#[case::no_spaces(
    "|===\n|Name|Value\n|a |b\n|===\n",
    "table(tableCell \"Name\", tableCell \"Value\", tableCell \"a \", tableCell \"b\")"
)]
#[case::empty_cell(
    "|===\n|a||c\n|===\n",
    "table(tableCell \"a\", tableCell, tableCell \"c\")"
)]
#[case::escaped_pipe(
    "|===\n|a\\|x |b\n|===\n",
    "table(tableCell \"a|x \", tableCell \"b\")"
)]
#[case::pipe_after_table("|===\n|a\n|===\n\nx|y\n", "table(tableCell \"a\") paragraph \"x|y\"")]
fn test_table_cells(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// As in Asciidoctor, the first row is a header when it is directly under the delimiter and a
/// blank line follows it
#[rstest]
#[case::blank_after_row("|===\n|a |b\n\n|c |d\n|===\n", true)]
#[case::one_row_then_blank("|===\n|a |b\n\n|===\n", true)]
#[case::one_row("|===\n|a |b\n|===\n", false)]
#[case::one_column("|===\n|a\n\n|b\n|===\n", true)]
#[case::one_column_no_blank_line("|===\n|a\n|b\n\n|c\n|===\n", false)]
#[case::one_column_second_paragraph("|===\n|a\n\nmore\n|b\n|===\n", false)]
#[case::one_cell_of_two("[cols=2]\n|===\n|a\n\n|b\n|c |d\n|===\n", true)]
#[case::no_blank_line("|===\n|a |b\n|c |d\n|===\n", false)]
#[case::blank_before("|===\n\n|a |b\n\n|c |d\n|===\n", false)]
#[case::row_continues("|===\n|a |b\nmore\n\n|c |d\n|===\n", false)]
fn test_implicit_table_header(#[case] adoc: &str, #[case] header: bool) {
    let asg = common::parsed_asg(adoc);
    let options = &asg["blocks"][0]["metadata"]["options"];
    let has_header = options
        .as_array()
        .is_some_and(|options| options.iter().any(|option| option == "header"));
    assert_eq!(has_header, header, "{asg}");
}

/// An ID or role on an admonition is the admonition's, not its content's
#[rstest]
#[case::inline_form("[[i]]\nNOTE: text\n")]
#[case::paragraph_form("[[i]]\n[NOTE]\ntext\n")]
#[case::block_form("[[i]]\n[NOTE]\n====\ntext\n====\n")]
#[case::anchor_below("[NOTE]\n[[i]]\n====\ntext\n====\n")]
#[case::attribute_list("[id=i]\nNOTE: text\n")]
fn test_admonition_ids(#[case] adoc: &str) {
    let asg = common::parsed_asg(adoc);
    let admonition = &asg["blocks"][0];
    assert_eq!(admonition["name"], "admonition", "{asg}");
    assert_eq!(admonition["metadata"]["attributes"]["id"], "i", "{asg}");
    let content = &admonition["blocks"][0];
    assert!(content.get("metadata").is_none(), "{asg}");
}

/// A `+` on the last line, with no newline after it, is still a continuation or a line break
#[rstest]
#[case::after_item("* a\n+", "list(* \"a\")")]
#[case::after_paragraph("x\n+", "paragraph \"x\" paragraph \"+\"")]
#[case::line_break("a +", "paragraph \"a \"")]
fn test_plus_on_the_last_line(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A table delimiter inside a verbatim or comment block doesn't leave the text after it being
/// read as if it were in a table
#[rstest]
#[case::listing("----\n|===\n----\n\nx | *b*\n")]
#[case::literal("....\n|===\n....\n\nx | *b*\n")]
#[case::comment("////\n|===\n////\n\nx | *b*\n")]
#[case::pass("++++\n|===\n++++\n\nx | *b*\n")]
fn test_table_delimiter_in_verbatim_block(#[case] adoc: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains("x | <strong>b</strong>"), "{html}");
}

/// Rows included into a table are split like the table's own
#[test]
fn test_table_rows_in_include() {
    assert_eq!(
        block_outline_from_file("blocks/include-table.adoc"),
        "table(tableCell \"a \", tableCell \"b\", tableCell \"c \", tableCell \"d\", tableCell \"e \", tableCell \"f\")"
    );
}

/// Cell specifiers (spans, alignment and styles) aren't text
#[rstest]
#[case::span("|===\n|a\n2+|b\n|===\n", "table(tableCell \"a\", tableCell \"b\")")]
#[case::row_span("|===\n|a .2+|b\n|===\n", "table(tableCell \"a \", tableCell \"b\")")]
#[case::after_text(
    "|===\n|a\nb 2+|c\n|===\n",
    "table(tableCell \"a\nb \", tableCell \"c\")"
)]
#[case::repeated(
    "|===\n3*|a\n|===\n",
    "table(tableCell \"a\", tableCell \"a\", tableCell \"a\")"
)]
#[case::alignment(
    "|===\n|a ^|b >.^|c\n|===\n",
    "table(tableCell \"a \", tableCell \"b \", tableCell \"c\")"
)]
#[case::style(
    "|===\n|a h|b\na|c\n|===\n",
    "table(tableCell \"a \", tableCell \"b\", tableCell(paragraph \"c\"))"
)]
#[case::words(
    "|===\n|plan a\n|vitamin|b\n|===\n",
    "table(tableCell \"plan a\", tableCell \"vitamin\", tableCell \"b\")"
)]
fn test_cell_specifiers(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// The first row goes on while its cells do, and `noheader` turns its header off
#[rstest]
#[case::first_row_runs_on("|===\n|a\nmore |b\n|c |d\n|===\n", "2", false)]
#[case::noheader("[%noheader]\n|===\n|a |b\n\n|c |d\n|===\n", "2", false)]
#[case::noheader_option("[options=\"noheader\"]\n|===\n|a |b\n\n|c |d\n|===\n", "2", false)]
fn test_first_table_row(#[case] adoc: &str, #[case] cols: &str, #[case] header: bool) {
    let asg = common::parsed_asg(adoc);
    let metadata = &asg["blocks"][0]["metadata"];
    assert_eq!(metadata["attributes"]["cols"], cols, "{asg}");
    let has_header = metadata["options"]
        .as_array()
        .is_some_and(|options| options.iter().any(|option| option == "header"));
    assert_eq!(has_header, header, "{asg}");
}

/// Like Asciidoctor, block markup inside a table cell is the cell's text. Delimiters used to
/// stop the conversion, or take the rest of the document into a block
#[rstest]
#[case::example("====")]
#[case::listing("----")]
#[case::listing_pair("----\nx\n----")]
#[case::literal("....")]
#[case::passthrough("++++")]
#[case::comment("////")]
#[case::open("--")]
#[case::sidebar("****")]
#[case::quote("____")]
#[case::breaks("'''\n<<<")]
#[case::attribute_list("[.role]\n[source]")]
#[case::attribute_entry(":foo: bar")]
#[case::block_image("image::x.png[]")]
#[case::block_title_and_lists(".T\n<1> c\n- d\n1. e")]
#[case::heading("====== f")]
fn test_block_markup_in_table_cell_is_text(#[case] markup: &str) {
    let adoc = format!("|===\n|a\n{markup}\n|b\n|===\n\nafter *c*\n");
    assert_eq!(
        block_outline(&adoc),
        format!("table(tableCell \"a\n{markup}\", tableCell \"b\") paragraph \"after c\"")
    );
}

/// The same for a cell's first line, and for lines that come from an include
#[test]
fn test_delimiters_that_start_table_cells_are_text() {
    assert_eq!(
        block_outline("|===\n|a ====\n|----\n|===\n\nafter\n"),
        "table(tableCell \"a ====\", tableCell \"----\") paragraph \"after\""
    );
    assert_eq!(
        block_outline_from_file("blocks/include-table-text.adoc"),
        "table(tableCell \"a\ninc cell\n====\", tableCell \"b\") paragraph \"after\""
    );
}

/// Six `=` signs make the deepest section (they stopped the conversion), and seven are text
#[rstest]
#[case::first("====== A\n\ntext\n", "section \"A\"(paragraph \"text\")")]
#[case::nested("== A\n\n====== B\n", "section \"A\"(section \"B\")")]
#[case::after_text("x\n====== A\n", "paragraph \"x\n====== A\"")]
#[case::seven("======= A\n", "paragraph \"======= A\"")]
#[case::in_listing("----\n====== A\n----\n", "listing \"====== A\"")]
fn test_deepest_headings(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

#[test]
fn test_six_equals_signs_are_level_five() {
    let asg = common::parsed_asg("x\n\n====== A\n");
    assert_eq!(asg["blocks"][1]["level"], 5, "{asg}");
}

/// Attributes above a paragraph are the paragraph's, even when it has formatting (they went to
/// its first span, and were lost)
#[rstest]
#[case::id("[[i]]\nA *b*.\n")]
#[case::first_word("[[i]]\n*A* b.\n")]
#[case::later_line("[[i]]\na\n_b_\n")]
#[case::attribute_list("[id=i]\nA `b`.\n")]
#[case::after_a_block("====\nx\n====\n\n[[i]]\nA *b*.\n")]
#[case::inline_style("[[i]]\nA [.r]#b#.\n")]
fn test_attributes_above_a_formatted_paragraph(#[case] adoc: &str) {
    let asg = common::parsed_asg(adoc);
    let paragraph = asg["blocks"]
        .as_array()
        .and_then(|blocks| blocks.last())
        .expect("No paragraph");
    assert_eq!(paragraph["metadata"]["attributes"]["id"], "i", "{asg}");
    assert!(
        !paragraph["inlines"].to_string().contains("\"id\""),
        "{asg}"
    );
}

/// An inline style stays with its span, and the block's roles with the block
#[test]
fn test_inline_style_and_block_role() {
    let html = common::render_asciidoctor_embedded_from_str("[role=outer]\nA [.inner]#b#.\n");
    assert!(html.contains("<div class=\"paragraph outer\">"), "{html}");
    assert!(html.contains("<span class=\"inner\">b</span>"), "{html}");
}

/// A paragraph holding a macro ends at a blank line like any other: its section stays open (the
/// section used to end with it, and the blocks after went to the top of the document)
#[rstest]
#[case::url_macro("http://a.com[x]")]
#[case::link_macro("link:a.html[x]")]
#[case::xref_with_text("<<a,x>>")]
#[case::footnote("a footnote:[x]")]
#[case::inline_image("image:a.png[x]")]
#[case::admonition("NOTE: http://a.com[x]")]
fn test_section_continues_after_a_macro(#[case] paragraph: &str) {
    let outline = block_outline(&format!("== A\n\n{paragraph}\n\ny\n\n== B\n\nz\n"));
    assert!(
        outline.starts_with("section \"A\"(")
            && outline.contains("paragraph \"y\") section \"B\"(paragraph \"z\")"),
        "{outline}"
    );
}

/// Nor does a macro before a section end that section at its first blank line
#[test]
fn test_section_after_a_macro_stays_open() {
    assert_eq!(
        block_outline("link:a.html[x]\n\n== A\n\ny\n\nz\n"),
        "paragraph \"x\" section \"A\"(paragraph \"y\", paragraph \"z\")"
    );
}

/// A paragraph under `[verse]` is a verse, whose lines are kept as they are
#[rstest]
#[case::lines("[verse]\na\n  b\n\nc\n", "verse \"a\n  b\" paragraph \"c\"")]
#[case::not_a_list("[verse]\n* a\n== b\n", "verse \"* a\n== b\"")]
#[case::before_a_delimiter(
    "====\n[verse]\nv\n====\n\nz\n",
    "example(verse \"v\") paragraph \"z\""
)]
#[case::before_attributes("[verse]\nv\n[.r]\nz\n", "verse \"v\" paragraph \"z\"")]
#[case::in_a_list("* i\n+\n[verse]\nv\n* j\n", "list(* \"i\"(verse \"v\"), * \"j\")")]
#[case::end_of_document("[verse]\nv", "verse \"v\"")]
fn test_verse_paragraph(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Verses, delimited or not, have inline markup
#[rstest]
#[case::paragraph("[verse]\n", "")]
#[case::delimited("[verse]\n____\n", "\n____")]
fn test_markup_in_a_verse(#[case] open: &str, #[case] close: &str) {
    let adoc =
        format!("{open}link:x.html[X] and H~2~O +\nfootnote:[n] <<i,t>> image:i.png[A]{close}\n");
    let html = common::render_asciidoctor_embedded_from_str(&adoc);
    for expected in [
        "<a href=\"x.html\">X</a>",
        "H<sub>2</sub>O<br>",
        "class=\"footnote\"",
        "<a href=\"#i\">t</a>",
        "<img src=\"i.png\" alt=\"A\">",
    ] {
        assert!(html.contains(expected), "Missing {expected:?} in {html}");
    }
}

/// A quoted paragraph with its attribution line is a quote
#[rstest]
#[case::attribution("\"a\nb\"\n-- Ada\n", "a\nb", "Ada", None)]
#[case::citation("\"a\"\n-- Ada, A Book, p. 3\n", "a", "Ada", Some("A Book, p. 3"))]
#[case::apostrophe("\"a\"\n-- Ada O'Neil\n", "a", "Ada O\u{2019}Neil", None)]
#[case::quotes_inside("\"a \"b\" c\"\n-- Ada\n", "a \"b\" c", "Ada", None)]
#[case::formatting("\"*a*\"\n-- Ada\n", "a", "Ada", None)]
fn test_quoted_paragraph(
    #[case] adoc: &str,
    #[case] text: &str,
    #[case] attribution: &str,
    #[case] citation: Option<&str>,
) {
    let asg = common::parsed_asg(adoc);
    let quote = &asg["blocks"][0];
    assert_eq!(quote["name"], "quote", "{asg}");
    assert_eq!(quote["metadata"]["attributes"]["attribution"], attribution);
    assert_eq!(
        quote["metadata"]["attributes"]["citation"].as_str(),
        citation
    );
    assert_eq!(common::parsed_text(adoc), text);
}

#[rstest]
#[case::blank_line("\"a\"\n\n-- Ada\n")]
#[case::no_space("\"a\"\n--Ada\n")]
#[case::text_before("x\n\"a\"\n-- Ada\n")]
#[case::text_after("\"a\"\n-- Ada\nmore\n")]
#[case::no_closing_mark("\"a\n-- Ada\n")]
#[case::styled("[verse]\n\"a\"\n-- Ada\n")]
fn test_not_a_quoted_paragraph(#[case] adoc: &str) {
    assert!(!block_outline(adoc).starts_with("quote"));
}

/// A delimited block that is never closed runs to the end of the document, holding what follows
/// its delimiter in order
#[rstest]
#[case::continuation(
    "====\nfirst\n+\nsecond\n",
    "example(paragraph \"first\", paragraph \"+\nsecond\")"
)]
#[case::table("|===\n|a\n|b\n", "table(tableCell \"a\", tableCell \"b\")")]
#[case::nested(
    "====\none\n\n****\ntwo\n",
    "example(paragraph \"one\", sidebar(paragraph \"two\"))"
)]
#[case::listing_inside(
    "====\none\n\n----\ntwo\n",
    "example(paragraph \"one\", listing \"two\")"
)]
#[case::admonition(
    "[NOTE]\n====\none\n\ntwo\n",
    "admonition(example(paragraph \"one\", paragraph \"two\"))"
)]
#[case::attached_to_item(
    "* a\n+\n====\none\n\ntwo\n",
    "list(* \"a\"(example(paragraph \"one\", paragraph \"two\")))"
)]
fn test_unclosed_delimited_blocks(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A table's closing delimiter is as long as its opening one; a shorter or longer one is a cell
#[rstest]
#[case::longer("|=====\n|a\n|=====\n", "table(tableCell \"a\")")]
#[case::shorter_inside(
    "|====\n|a\n|===\n|====\n",
    "table(tableCell \"a\", tableCell \"===\")"
)]
#[case::longer_inside(
    "|===\n|a\n|====\n|===\n",
    "table(tableCell \"a\", tableCell \"====\")"
)]
#[case::too_short("|==\n", "paragraph \"|==\"")]
fn test_table_delimiter_lengths(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// The ID and roles in an admonition's own attribute list are the admonition's
#[rstest]
#[case::paragraph("[NOTE,id=x,role=r]\ntext\n")]
#[case::block("[NOTE,id=x,role=r]\n====\ntext\n====\n")]
#[case::spaces("[NOTE, id=x, role=r]\ntext\n")]
#[case::over_anchor("[[y]]\n[NOTE,id=x,role=r]\ntext\n")]
#[case::over_roles("[role=q]\n[NOTE,id=x,role=r]\ntext\n")]
#[case::anchor_below("[NOTE,role=r]\n[[x]]\n====\ntext\n====\n")]
#[case::under_anchor("[NOTE,id=y,role=r]\n[[x]]\ntext\n")]
#[case::under_anchor_block("[NOTE,id=y,role=r]\n[[x]]\n====\ntext\n====\n")]
#[case::under_attributes("[NOTE,id=y,role=q]\n[id=x,role=r]\ntext\n")]
fn test_admonition_attributes(#[case] adoc: &str) {
    let asg = common::parsed_asg(adoc);
    let admonition = &asg["blocks"][0];
    assert_eq!(admonition["name"], "admonition", "{asg}");
    assert_eq!(admonition["metadata"]["attributes"]["id"], "x", "{asg}");
    assert_eq!(
        admonition["metadata"]["roles"],
        serde_json::json!(["r"]),
        "{asg}"
    );
}

/// An attribute line below an admonition's label line adds to it, and a reference text above it
/// stays
#[test]
fn test_admonition_keeps_reference_text() {
    let asg = common::parsed_asg("[[z,Zed]]\n[NOTE,id=w]\ntext\n");
    let attributes = &asg["blocks"][0]["metadata"]["attributes"];
    assert_eq!(attributes["id"], "w", "{asg}");
    assert_eq!(attributes["reftext"], "Zed", "{asg}");
}

/// Reference text has formatting and replacements; macros in it are text
#[rstest]
#[case::xref("see <<x>>")]
#[case::link("link:http://e.com[e]")]
#[case::url("http://e.com")]
#[case::image("image:a.png[]")]
#[case::footnote("footnote:[n]")]
#[case::line_break("a +")]
#[case::passthrough("+x+")]
#[case::comment("// c")]
fn test_reference_text_has_no_macros(#[case] reftext: &str) {
    let asg = common::parsed_asg(&format!("[[x,{reftext}]]\npara\n\n<<x>>\n"));
    let inlines = asg["blocks"][1]["inlines"][0]["inlines"]
        .as_array()
        .expect("No reference text");
    assert!(inlines.iter().all(|i| i["name"] == "text"), "{asg}");
    let text: String = inlines.iter().filter_map(|i| i["value"].as_str()).collect();
    assert_eq!(text, reftext);
}

#[test]
fn test_reference_text_of_a_section_without_an_id() {
    let asg = common::parsed_asg("[reftext=Two]\n== Section Two\n\n<<_section_two>>\n");
    let xref = &asg["blocks"][0]["blocks"][0]["inlines"][0];
    assert_eq!(xref["inlines"][0]["value"], "Two", "{asg}");
}

/// Whitespace after a block delimiter doesn't count
#[rstest]
#[case::table(
    "|=== \n|a\n|===\t\n\nafter\n",
    "table(tableCell \"a\") paragraph \"after\""
)]
#[case::example(
    "==== \na\n====  \n\nafter\n",
    "example(paragraph \"a\") paragraph \"after\""
)]
#[case::open("-- \na\n-- \n\nafter\n", "open(paragraph \"a\") paragraph \"after\"")]
#[case::listing("---- \na\n---- \n\nafter\n", "listing \"a\" paragraph \"after\"")]
fn test_whitespace_after_delimiters(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A listing left open inside another unclosed block ends where its text does
#[test]
fn test_unclosed_listing_location() {
    let asg = common::parsed_asg("====\none\n\n----\ntwo\n");
    let listing = &asg["blocks"][0]["blocks"][1];
    assert_eq!(listing["location"][1]["line"], 6, "{asg}");
}

/// An anchor's text after the comma is the reference text of its block; an empty one makes the
/// line text
#[rstest]
#[case::text("[[x,The Text]]\npara\n", Some(("x", "The Text")))]
#[case::spaces("[[x,  a, b]]\npara\n", Some(("x", "a, b")))]
#[case::no_text("[[x]]\npara\n", None)]
fn test_anchor_reference_text(#[case] adoc: &str, #[case] expected: Option<(&str, &str)>) {
    let asg = common::parsed_asg(adoc);
    let attributes = &asg["blocks"][0]["metadata"]["attributes"];
    match expected {
        Some((id, reftext)) => {
            assert_eq!(attributes["id"], id, "{asg}");
            assert_eq!(attributes["reftext"], reftext, "{asg}");
        }
        None => assert!(attributes["reftext"].is_null(), "{asg}"),
    }
}

#[rstest]
#[case::empty("[[x,]]\n")]
#[case::space_in_id("[[x y,Text]]\n")]
#[case::no_id("[[,Text]]\n")]
fn test_not_an_anchor(#[case] adoc: &str) {
    assert!(common::parsed_text(adoc).starts_with("[["));
}

/// A comment block that is never closed comments out the rest of the document
#[rstest]
#[case::top_level("a\n\n////\nhidden\n\n== Hidden\n", "paragraph \"a\"")]
#[case::no_newline("a\n\n////\nhidden", "paragraph \"a\"")]
#[case::empty("a\n\n////\n", "paragraph \"a\"")]
#[case::in_example("====\na\n\n////\nhidden\n", "example(paragraph \"a\")")]
#[case::in_list("* a\n+\n////\nhidden\n", "list(* \"a\")")]
#[case::after_text("a\n////\nhidden\n", "paragraph \"a\"")]
#[case::under_admonition("a\n\n[NOTE]\n////\nhidden\n", "paragraph \"a\"")]
fn test_unclosed_comment_block(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
    assert!(!common::parsed_text(adoc).contains("hidden"));
}

/// Like Asciidoctor, a heading inside a delimited block is text
#[rstest]
#[case::example("====\n== A\n====\n", "example(paragraph \"== A\")")]
#[case::title("====\n= A\n====\n", "example(paragraph \"= A\")")]
#[case::attached(
    "****\n* a\n+\n== B\n****\n",
    "sidebar(list(* \"a\"(paragraph \"== B\")))"
)]
#[case::after_it("====\na\n====\n\n== B\n", "example(paragraph \"a\") section \"B\"")]
fn test_heading_in_delimited_block(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// An admonition's label ends the paragraph before it only as an attribute line (`[NOTE]`); a
/// `NOTE:` that doesn't start a block is text
#[rstest]
#[case::label_line("a\n[NOTE]\nb\n", "paragraph \"a\" admonition(paragraph \"b\")")]
#[case::second_label(
    "NOTE: a\n[TIP]\nb\n",
    "admonition(paragraph \"a\") admonition(paragraph \"b\")"
)]
#[case::next_line("a\nNOTE: b\n", "paragraph \"a\nNOTE: b\"")]
#[case::mid_line("a NOTE: b\n", "paragraph \"a NOTE: b\"")]
#[case::in_heading("== A NOTE: b\n", "section \"A NOTE: b\"")]
#[case::attached("* a\n+\nNOTE: b\n", "list(* \"a\"(admonition(paragraph \"b\")))")]
#[case::after_blank("a\n\nNOTE: b\n", "paragraph \"a\" admonition(paragraph \"b\")")]
fn test_admonition_after_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Named attributes can be quoted with single quotes
#[rstest]
#[case::role("[role='a b']\ntext\n", serde_json::json!(["a", "b"]))]
#[case::with_others("[role='a',width='5,6']\ntext\n", serde_json::json!(["a"]))]
fn test_single_quoted_attributes(#[case] adoc: &str, #[case] roles: serde_json::Value) {
    let asg = common::parsed_asg(adoc);
    assert_eq!(asg["blocks"][0]["metadata"]["roles"], roles, "{asg}");
}

/// Non-ASCII text in a table's cells, wherever it is
#[rstest]
#[case::word("|===\n|Café |Paris\n|===\n", "Café Paris")]
#[case::dash("|===\n| a — b\n|===\n", "a — b")]
#[case::quotes("|===\n|“quoted”\n|===\n", "“quoted”")]
#[case::last_line_unclosed("|===\n|é", "é")]
#[case::before_specifier("|===\n|é 2+|ü\n|===\n", "é ü")]
fn test_non_ascii_table_cells(#[case] adoc: &str, #[case] expected: &str) {
    let text = common::parsed_text(adoc);
    let words: Vec<&str> = expected.split(' ').collect();
    assert!(words.iter().all(|word| text.contains(word)), "{text:?}");
    assert_eq!(block_tree(adoc).split('(').next(), Some("table"));
}

/// Only spaces, tabs and line endings are trimmed from a styled cell, so a non-breaking or wide
/// space at its edge stays, and none of its text goes with it
#[rstest]
#[case::emphasis_no_break("|===\ne|abc\u{a0}\n|===\n", "<em>abc\u{a0}</em>")]
#[case::emphasis_ideographic("|===\ne|abc\u{3000}\n|===\n", "<em>abc\u{3000}</em>")]
#[case::monospace_no_break("|===\nm|abc\u{a0}\n|===\n", "<code>abc\u{a0}</code>")]
#[case::monospace_ideographic("|===\nm|abc\u{3000}\n|===\n", "<code>abc\u{3000}</code>")]
#[case::strong_no_break("|===\ns|abc\u{a0} \n|===\n", "<strong>abc\u{a0}</strong>")]
#[case::strong_ideographic("|===\ns|abc\u{3000}\t\n|===\n", "<strong>abc\u{3000}</strong>")]
#[case::short_text("[cols=\"1m\"]\n|===\n|x \u{2003}\n|===\n", "<code>x \u{2003}</code>")]
#[case::at_the_start("|===\ne| \u{a0}abc\n|===\n", "<em>\u{a0}abc</em>")]
fn test_styled_cells_keep_wide_spaces(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// An attribute's value is everything after its name, colons included
#[rstest]
#[case::path(":a: x:y//z:/a\n\n{a}\n", "x:y//z:/a")]
#[case::time(":a: 10:30\n\n{a}\n", "10:30")]
#[case::sentence(":a: Part 1: Intro\n\n{a}\n", "Part 1: Intro")]
#[case::same_as_name(":a: a\n\n{a}\n", "a")]
#[case::ending_in_colon(":a: b:\n\n{a}\n", "b:")]
#[case::empty(":a:\n\nx{a}y\n", "xy")]
fn test_attribute_values_with_colons(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::parsed_text(adoc), expected);
}

/// Comments in the document header aren't the author or the revision
#[rstest]
#[case::above_author("= T\n// secret\nJohn Doe\nv1.0\n\n{author} {revnumber}\n")]
#[case::above_revision("= T\nJohn Doe\n// secret\nv1.0\n\n{author} {revnumber}\n")]
#[case::block_above_author(
    "= T\n////\nsecret\n\nsecret\n////\nJohn Doe\nv1.0\n\n{author} {revnumber}\n"
)]
#[case::block_above_revision("= T\nJohn Doe\n////\nsecret\n////\nv1.0\n\n{author} {revnumber}\n")]
#[case::before_attributes("= T\nJohn Doe\nv1.0\n// secret\n:x: y\n\n{author} {revnumber}\n")]
fn test_comments_in_header(#[case] adoc: &str) {
    let asg = common::parsed_asg(adoc);
    assert!(!asg.to_string().contains("secret"), "{asg}");
    assert_eq!(asg["header"]["authors"][0]["fullname"], "John Doe", "{asg}");
    assert_eq!(block_outline(adoc), "paragraph \"John Doe 1.0\"");
}

/// Like Asciidoctor, a paragraph or open block in the `comment` style is left out; other blocks
/// ignore the style
#[rstest]
#[case::paragraph("[comment]\nsecret\nsecret\n\nafter\n", "paragraph \"after\"")]
#[case::open_block("[comment]\n--\nsecret\n\nsecret\n--\nafter\n", "paragraph \"after\"")]
#[case::attached("* a\n+\n[comment]\nsecret\n", "list(* \"a\")")]
#[case::in_block(
    "====\n[comment]\n--\nsecret\n--\nb\n====\n",
    "example(paragraph \"b\")"
)]
#[case::listing("[comment]\n----\nb\n----\n", "listing \"b\"")]
#[case::role("[comment.draft]\nsecret\n\nafter\n", "paragraph \"after\"")]
#[case::id("[comment#x]\n--\nsecret\n--\nafter\n", "paragraph \"after\"")]
#[case::option("[comment%draft]\nsecret\n\nafter\n", "paragraph \"after\"")]
#[case::other_style("[comments.x]\nb\n", "paragraph \"b\"")]
fn test_comment_style(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// The columns of a table, from its `cols` attribute; one we can't read is the first row's cells
#[rstest]
#[case::count("3", "3")]
#[case::widths("1,2,3", "3")]
#[case::semicolons("1;1", "2")]
#[case::multiplier("2*", "2")]
#[case::multiplier_with_style("2*a", "2")]
#[case::large_multiplier("10*", "10")]
#[case::mixed("2*,1", "3")]
#[case::style("1a", "1")]
#[case::trailing_comma("1,", "2")]
#[case::specifiers("<1,^.>2h,30%,~", "4")]
#[case::unreadable("x", "2")]
#[case::zero("0", "2")]
#[case::too_many("999999999*", "2")]
fn test_table_cols(#[case] cols: &str, #[case] expected: &str) {
    let adoc = format!("[cols=\"{cols}\"]\n|===\n|a |b\n|===\n");
    let asg = common::parsed_asg(&adoc);
    assert_eq!(
        asg["blocks"][0]["metadata"]["attributes"]["cols"], expected,
        "{asg}"
    );
    common::render_asciidoctor_embedded_from_str(&adoc);
    common::render_htmlbook_embedded_from_str(&adoc);
}

/// An include that leads back to a file already being included is skipped
#[rstest]
#[case::itself(&[("a.adoc", "a\n\ninclude::a.adoc[]\n")], "paragraph \"a\"")]
#[case::each_other(
    &[("a.adoc", "a\n\ninclude::b.adoc[]\n"), ("b.adoc", "b\n\ninclude::a.adoc[]\n")],
    "paragraph \"a\" paragraph \"b\""
)]
#[case::twice(
    &[("a.adoc", "a\n\ninclude::a.adoc[]\n\ninclude::a.adoc[]\n")],
    "paragraph \"a\""
)]
// the same file twice, one after the other, is not a loop
#[case::repeated(
    &[("a.adoc", "include::b.adoc[]\n\ninclude::b.adoc[]\n"), ("b.adoc", "b\n")],
    "paragraph \"b\" paragraph \"b\""
)]
fn test_recursive_include(#[case] files: &[(&str, &str)], #[case] expected: &str) {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    for (name, contents) in files {
        fs::write(dir.path().join(name), contents).expect("Unable to write a file");
    }
    let main = dir.path().join(files[0].0);
    let graph = asciidocr::parser::Parser::new(main)
        .parse(asciidocr::scanner::Scanner::new(files[0].1))
        .expect("Failed to parse document");
    let paragraphs: Vec<String> = graph
        .blocks
        .iter()
        .map(|block| {
            let asg = serde_json::to_value(block).unwrap();
            let name = asg["name"].as_str().unwrap().to_string();
            let value = asg["inlines"][0]["value"].as_str().unwrap().to_string();
            format!("{name} \"{value}\"")
        })
        .collect();
    assert_eq!(paragraphs.join(" "), expected);
}

/// Includes can only nest so deeply
#[test]
fn test_deeply_nested_includes_stop() {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    for level in 1..=80 {
        let contents = format!("p{level}\n\ninclude::f{}.adoc[]\n", level + 1);
        fs::write(dir.path().join(format!("f{level}.adoc")), contents)
            .expect("Unable to write a file");
    }
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new("include::f1.adoc[]\n"))
        .expect("Failed to parse document");
    assert_eq!(graph.blocks.len(), 64);
}

/// A header can end in a comment block that is never closed
#[test]
fn test_unclosed_comment_in_header() {
    let asg = common::parsed_asg("= T\n////\nsecret\n");
    assert_eq!(asg["header"]["title"][0]["value"], "T", "{asg}");
    assert!(!asg.to_string().contains("secret"), "{asg}");
}

/// A table without cells converts, whatever its `cols`
#[rstest]
#[case::list("1,1")]
#[case::multiplier("3*")]
#[case::unreadable("x")]
fn test_empty_table_with_cols(#[case] cols: &str) {
    let adoc = format!("[cols=\"{cols}\"]\n|===\n|===\n");
    common::render_asciidoctor_embedded_from_str(&adoc);
    common::render_htmlbook_embedded_from_str(&adoc);
    #[cfg(feature = "docx")]
    common::rendered_docx_part(&adoc, "word/document.xml");
}

#[test]
fn test_table_cell_paragraphs_are_separate_words() {
    let graph = Parser::default()
        .parse(Scanner::new("|===\n|one\n\ntwo\n|===\n"))
        .unwrap();
    assert_eq!(graph.word_count(), 2);
}

/// A discrete heading is a block of its own: it ends no section, and holds nothing
#[rstest]
#[case::in_a_section("== A\n\n[discrete]\n== D\n\nafter\n", "section(heading,paragraph)")]
#[case::float("[float]\n== D\nafter\n", "heading paragraph")]
#[case::in_a_sidebar("****\n[discrete]\n== D\ntext\n****\n", "sidebar(heading,paragraph)")]
#[case::no_newline("a\n\n[discrete]\n== D", "paragraph heading")]
fn test_discrete_headings(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::block_tree(adoc), expected);
}

#[test]
fn test_section_heading_on_the_last_line() {
    assert_eq!(common::block_tree("== A\n\n== B"), "section section");
    assert!(common::parsed_text("== A").contains('A'));
}

#[test]
fn test_toc_macro() {
    assert_parsed_doc_matches_expected_asg("blocks/toc-macro.adoc", "blocks/toc-macro.json");
}

/// `toc::[]` is a macro only on a line of its own, and with no target
#[rstest]
#[case::with_a_target("toc::x[]", "paragraph \"toc::x[]\"")]
#[case::text_after_it("toc::[] x", "paragraph \"toc::[] x\"")]
#[case::unclosed("toc::[", "paragraph \"toc::[\"")]
#[case::in_a_paragraph("a\ntoc::[]\nb", "paragraph \"a\ntoc::[]\nb\"")]
#[case::spaces_after_it("toc::[]  ", "toc")]
fn test_toc_macro_lines(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A block that is one line long stays where it is inside a delimited block
#[rstest]
#[case::image_after_paragraph("====\na\n\nimage::x.png[]\n\nb\n====", "paragraph,image,paragraph")]
#[case::break_after_paragraph("====\na\n\n'''\n\nb\n====", "paragraph,break,paragraph")]
#[case::image_after_block(
    "====\n--\na\n--\n\nimage::x.png[]\n\nb\n====",
    "open(paragraph),image,paragraph"
)]
fn test_one_line_blocks_stay_in_delimited_blocks(#[case] adoc: &str, #[case] inside: &str) {
    assert_eq!(block_tree(adoc), format!("example({inside})"));
}

/// A block's closing delimiter closes it even if a block inside it was never closed
#[rstest]
#[case::another_kind("****\n====\na\n****\n\nb", "sidebar(example(paragraph)) paragraph")]
#[case::another_length(
    "=====\na\n\n====\nb\n=====\n\nc",
    "example(paragraph,example(paragraph)) paragraph"
)]
fn test_unclosed_blocks_end_with_their_parent(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_tree(adoc), expected);
}

/// Conditionals in included files, and around includes
#[rstest]
#[case::attribute_from_include(
    &[("main.adoc", "include::a.adoc[]\n\nifdef::x[]\nb\nendif::[]\n"), ("a.adoc", ":x:\n")],
    "b"
)]
#[case::hidden_include(
    &[("main.adoc", "a\n\nifdef::x[]\ninclude::missing.adoc[]\nendif::[]\n")],
    "a"
)]
#[case::shown_include(
    &[("main.adoc", "ifndef::x[]\ninclude::a.adoc[]\nendif::[]\n\nb\n"), ("a.adoc", "a\n")],
    "a|b"
)]
#[case::in_include(
    &[
        ("main.adoc", ":x:\n\ninclude::a.adoc[]\n"),
        ("a.adoc", "a\n\nifdef::x[]\nb\nendif::[]\nifndef::x[]\nc\nendif::[]\n"),
    ],
    "a|b"
)]
// (choosing the lines comes first, as in Asciidoctor)
#[case::directive_not_in_lines(
    &[
        ("main.adoc", "include::a.adoc[lines=2..2]\n"),
        ("a.adoc", "ifdef::x[]\nb\nendif::[]\nc\n"),
    ],
    "b"
)]
#[case::directive_in_lines(
    &[
        ("main.adoc", "include::a.adoc[lines=1..4]\n"),
        ("a.adoc", "ifdef::x[]\nb\nendif::[]\nc\nd\n"),
    ],
    "c"
)]
#[case::tag_in_conditional(
    &[
        ("main.adoc", "include::a.adoc[tag=t]\n"),
        ("a.adoc", "ifdef::x[]\na\n\n// tag::t[]\nb\n// end::t[]\nendif::[]\nc\n"),
    ],
    "b"
)]
fn test_conditionals_and_includes(#[case] files: &[(&str, &str)], #[case] expected: &str) {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    for (name, contents) in files {
        fs::write(dir.path().join(name), contents).expect("Unable to write a file");
    }
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(files[0].1))
        .expect("Failed to parse document");
    let texts: Vec<String> = graph
        .blocks
        .iter()
        .map(|block| block.block_text())
        .collect();
    assert_eq!(
        texts
            .iter()
            .map(|text| text.trim())
            .collect::<Vec<_>>()
            .join("|"),
        expected
    );
}

/// A verbatim block's text can be from a file, as can that of a paragraph with a verbatim style
#[rstest]
#[case::literal("....\ninclude::a.rs[]\n....\n", "literal(x *1* y)")]
#[case::passthrough("++++\ninclude::a.rs[]\n++++\n", "pass(x *1* y)")]
#[case::source_paragraph(
    "[source,rust]\ninclude::a.rs[]\n\nb\n",
    "listing(x *1* y)|paragraph(b)"
)]
#[case::literal_paragraph(
    "[literal]\ninclude::a.rs[]\nb\n\nc\n",
    "literal(x *1* y b)|paragraph(c)"
)]
#[case::source_open_block("[source]\n--\ninclude::a.rs[]\n--\n", "listing(x *1* y)")]
// (an AsciiDoc file can have the delimiters in it)
#[case::source_above_asciidoc(
    "[source]\ninclude::a.adoc[]\n\n\\*b*\n",
    "listing(z)|paragraph(*b*)"
)]
// (nor does a style go past a block that it means nothing to)
#[case::style_above_heading("[source]\n== H\n\n\\*b*\n", "section(H*b*)")]
#[case::comment("////\ninclude::missing.rs[]\n////\n\nb\n", "paragraph(b)")]
fn test_includes_in_verbatim_text(#[case] adoc: &str, #[case] expected: &str) {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    fs::write(dir.path().join("a.rs"), "x *1*\n\ny\n").expect("Unable to write a file");
    fs::write(dir.path().join("a.adoc"), "----\nz\n----\n").expect("Unable to write a file");
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(adoc))
        .expect("Failed to parse document");
    let blocks: Vec<String> = graph
        .blocks
        .iter()
        .map(|block| {
            let name = match block {
                asciidocr::graph::blocks::Block::LeafBlock(leaf) => format!("{:?}", leaf.name),
                block => block.to_string(),
            };
            let text = block.block_text();
            let words: Vec<&str> = text.split_whitespace().collect();
            format!("{}({})", name.to_lowercase(), words.join(" "))
        })
        .collect();
    assert_eq!(blocks.join("|"), expected);
}

/// A line with only spaces and tabs is a blank one
#[rstest]
#[case::paragraphs("a\n  \nb\n", &["paragraph", "paragraph"])]
#[case::tab("a\n\t\nb\n", &["paragraph", "paragraph"])]
#[case::list("* a\n  \n\nb\n", &["list", "paragraph"])]
#[case::source_paragraph("[source]\na\n  \nb\n", &["listing", "paragraph"])]
#[case::end_of_file("a\n  ", &["paragraph"])]
#[case::start_of_file("  \na\n", &["paragraph"])]
#[case::listing("----\na\n  \nb\n----\n", &["listing"])]
fn test_lines_of_spaces(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(top_level_block_names(adoc), expected);
}

/// Callouts and conditionals work in text that only its style makes a listing
#[rstest]
#[case::paragraph("[source]\na <1>\nifdef::x[]\nb\nendif::[]\nc\n\n<1> d\n")]
#[case::open_block("[source]\n--\na <1>\nifdef::x[]\nb\nendif::[]\nc\n--\n<1> d\n")]
#[case::literal_delimiter("[source]\n....\na <1>\nifdef::x[]\nb\nendif::[]\nc\n....\n<1> d\n")]
fn test_callouts_in_styled_listings(#[case] adoc: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains("class=\"conum\">(1)</"), "{html}");
    assert!(html.contains("\nc</code></pre>"), "{html}");
    assert!(html.contains("<p>d</p>"), "{html}");
}

/// The lines an include asks for, as in Asciidoctor (which can't finish the largest ranges)
#[rstest]
#[case::range("2..4", "b|c|d")]
#[case::to_end("4..", "d|e")]
#[case::to_end_as_minus_one("4..-1", "d|e")]
#[case::to_end_before_others("4..;1", "a|d|e")]
#[case::out_of_order("5,1..2", "a|b|e")]
#[case::overlapping("2;2..3", "b|c")]
#[case::past_the_end("4..200", "d|e")]
#[case::largest_i32("4..2147483647", "d|e")]
#[case::end_too_large_for_a_number("4..99999999999999999999", "d|e")]
#[case::start_too_large_for_a_number("99999999999999999999..", "")]
#[case::no_value("", "a|b|c|d|e")]
#[case::backwards("4..2", "a|b|c|d|e")]
#[case::no_such_line("-1", "")]
fn test_include_line_ranges(#[case] lines: &str, #[case] expected: &str) {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    fs::write(dir.path().join("a.rs"), "a\nb\nc\nd\ne\n").expect("Unable to write a file");
    let main = format!("----\ninclude::a.rs[lines=\"{lines}\"]\n----\n");
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(&main))
        .expect("Failed to parse document");
    let text = graph.blocks[0].block_text();
    assert_eq!(
        text.split_whitespace().collect::<Vec<_>>().join("|"),
        expected
    );
}

/// Text after a conditional, and in it, is where it is in the document
#[test]
fn test_conditionals_keep_line_numbers() {
    let asg = common::parsed_asg("ifdef::x[]\na\nendif::[]\nifndef::x[]\n\nb\n\nendif::[]\nc\n");
    assert_eq!(asg["blocks"][0]["location"][0]["line"], 6, "{asg}");
    assert_eq!(asg["blocks"][1]["location"][0]["line"], 9, "{asg}");
}

/// However many conditionals are open, the document parses
#[test]
fn test_deeply_nested_conditionals_stop() {
    let nested = format!("a\n\n{}b\n", "ifndef::x[]\n".repeat(2000));
    assert_eq!(
        common::block_outline_with_timeout(&nested),
        "paragraph \"a\""
    );
}

/// Only the five labels make an admonition, not any line in brackets that starts like one
#[rstest]
#[case::paragraph("[Intro]\ntext\n", "paragraph \"text\"")]
#[case::several_words("[Citation needed]\ntext\n", "paragraph \"text\"")]
#[case::one_letter("[T]\ntext\n", "paragraph \"text\"")]
#[case::longer_word("[NOTES]\ntext\n", "paragraph \"text\"")]
#[case::listing("[Class]\n----\na\n----\n", "listing \"a\"")]
fn test_not_an_admonition_label(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

#[rstest]
#[case::attributes("[NOTE,role=x]\ntext\n")]
#[case::id("[TIP#x]\ntext\n")]
#[case::role("[IMPORTANT.x]\ntext\n")]
#[case::option("[CAUTION%x]\ntext\n")]
#[case::space("[WARNING ]\ntext\n")]
fn test_admonition_label_with_attributes(#[case] adoc: &str) {
    assert_eq!(top_level_block_names(adoc), ["admonition"]);
}

/// A break takes the place of the paragraph a label waits for; the next one isn't the admonition's
#[test]
fn test_admonition_label_above_a_break() {
    assert_eq!(
        top_level_block_names("[NOTE]\n'''\n\nb\n"),
        ["break", "paragraph"]
    );
}

/// What a conditional in a listing holds is the listing's text, as written
#[test]
fn test_conditional_in_a_listing() {
    let adoc = ":x:\n\n----\nifdef::x[]\n<https://example.com> b\nendif::[]\n----\n";
    assert_eq!(block_outline(adoc), "listing \"<https://example.com> b\"");
}

/// Where callouts are callouts, and how `<.>` is numbered in each block
#[rstest]
#[case::several("----\na <1> <2>\n----\n", &["(1)", "(2)"])]
#[case::literal("....\na <1>\n....\n", &["(1)"])]
#[case::indented("  a <1>\n", &["(1)"])]
#[case::source_paragraph("[source]\na <1>\n", &["(1)"])]
#[case::alone("----\n<1>\n----\n", &["(1)"])]
#[case::last_in_the_document("----\na <1>", &["(1)"])]
#[case::comment("----\n<!--12-->\n----\n", &["(12)"])]
#[case::numbered_for_us("----\na <.>\nb <.>\n----\n\n----\nc <.>\n----\n", &["(1)", "(2)", "(1)"])]
#[case::escaped("----\na \\<1>\n----\n", &[])]
#[case::not_at_the_end("----\na <1> b\n----\n", &[])]
#[case::not_a_number("----\na <b> <>\n----\n", &[])]
#[case::passthrough("++++\na <1>\n++++\n", &[])]
#[case::paragraph("a <1>\nb\n", &[])]
#[case::verse("[verse]\na <1>\n", &[])]
#[case::text_between("----\na <1> <2> x <3> \\<4>\nb <5> x\n----\n", &["(3)"])]
fn test_callouts(#[case] adoc: &str, #[case] expected: &[&str]) {
    let asg = common::parsed_asg(adoc);
    let callouts: Vec<&str> = asg["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|block| block["inlines"].as_array().unwrap())
        .filter(|inline| inline["metadata"]["roles"][0] == "conum")
        .map(|inline| inline["inlines"][0]["value"].as_str().unwrap())
        .collect();
    assert_eq!(callouts, expected);
}

/// A line with very many callouts takes time in proportion to their number, whether they are
/// callouts or have text after them
#[rstest]
#[case::callouts("")]
#[case::text_after_them("x")]
fn test_many_callouts_on_one_line(#[case] end: &str) {
    let adoc = format!("----\n{}{end}\n----\n", "<1> ".repeat(30_000));
    common::parsed_asg_with_timeout(&adoc);
}

/// The line after an include doesn't start with a newline when the included file ends with a block
#[rstest]
#[case::table("|===\n|a\n|===\n", "table(tableCell \"a\")")]
#[case::listing("----\na\n----\n", "listing \"a\"")]
#[case::thematic_break("'''\n", "break")]
fn test_line_after_an_include(#[case] included: &str, #[case] expected: &str) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("included.adoc"), included).unwrap();
    let main = directory.path().join("main.adoc");
    std::fs::write(&main, "== S\n\ninclude::included.adoc[]\npara\n").unwrap();
    assert_eq!(
        block_outline_from_file(main.to_str().unwrap()),
        format!("section \"S\"({expected}, paragraph \"para\")")
    );
}

/// The newlines after the opening delimiter and before the closing one aren't part of the text
/// (this is the example in the AsciiDoc TCK)
#[test]
fn test_delimited_text_has_no_outer_newlines() {
    let asg = common::parsed_asg("----\ndef main\n  puts 'hello'\nend\n----\n");
    let expected = serde_json::json!([{
        "name": "text",
        "type": "string",
        "value": "def main\n  puts 'hello'\nend",
        "location": [{ "line": 2, "col": 1 }, { "line": 4, "col": 3 }]
    }]);
    assert_eq!(asg["blocks"][0]["inlines"], expected);
}

/// The newline after an include in a listing isn't one more than the file's own
#[rstest]
#[case::text_after("a\nb\n", "c\n", "a\nb\nc")]
#[case::no_newline_at_the_end("a\nb", "c\n", "a\nb\nc")]
#[case::nothing_after("a\n", "", "a")]
#[case::blank_line_at_the_end("a\n\n", "c\n", "a\n\nc")]
#[case::blank_line_after("a\n", "\nc\n", "a\n\nc")]
#[case::empty_file("", "c\n", "c")]
#[case::another_include("a\n", "include::code.rb[]\n", "a\na")]
fn test_include_in_a_listing(#[case] code: &str, #[case] after: &str, #[case] expected: &str) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("code.rb"), code).unwrap();
    let main = directory.path().join("main.adoc");
    for (delimiter, name) in [("----", "listing"), ("....", "literal")] {
        let adoc = format!("{delimiter}\ninclude::code.rb[]\n{after}{delimiter}\n");
        std::fs::write(&main, adoc).unwrap();
        assert_eq!(
            block_outline_from_file(main.to_str().unwrap()),
            format!("{name} \"{expected}\"")
        );
    }
}

/// A verse can include a file, and a paragraph with a style goes on after one
#[rstest]
#[case::verse("[verse]\n____\na\ninclude::x.txt[]\nb\n____\n", "verse \"a\nx\nb\"")]
#[case::verse_paragraph(
    "[verse]\ninclude::x.txt[]\nb\n\nc\n",
    "verse \"x\nb\" paragraph \"c\""
)]
#[case::source_paragraph(
    "[source]\ninclude::x.txt[]\nb\n\nc\n",
    "listing \"x\nb\" paragraph \"c\""
)]
#[case::literal_paragraph(
    " a\ninclude::x.txt[]\nb\n\nc\n",
    "literal \" a\nx\nb\" paragraph \"c\""
)]
#[case::blank_line_after("[source]\ninclude::x.txt[]\n\nc\n", "listing \"x\" paragraph \"c\"")]
fn test_text_blocks_go_on_after_an_include(#[case] adoc: &str, #[case] expected: &str) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("x.txt"), "x\n").unwrap();
    let main = directory.path().join("main.adoc");
    std::fs::write(&main, adoc).unwrap();
    assert_eq!(block_outline_from_file(main.to_str().unwrap()), expected);
}

/// What follows an include goes on from what the file ends with, as if its lines were the
/// document's
#[rstest]
#[case::section("== I\n\na\n", "\nb\n", r#"section "I"(paragraph "a", paragraph "b")"#)]
#[case::section_and_block(
    "== I\n\na\n",
    "\n'''\n\nb\n",
    r#"section "I"(paragraph "a", break, paragraph "b")"#
)]
#[case::section_and_subsection(
    "== I\n\na\n",
    "\n=== J\n\nb\n",
    r#"section "I"(paragraph "a", section "J"(paragraph "b"))"#
)]
#[case::section_and_section(
    "== I\n\na\n",
    "\n== J\n\nb\n",
    r#"section "I"(paragraph "a") section "J"(paragraph "b")"#
)]
#[case::section_title("== I", "\nb\n", r#"section "I"(paragraph "b")"#)]
#[case::paragraph("a\n", "b\n", "paragraph \"a\nb\"")]
#[case::paragraph_with_no_newline("a", "b\n", "paragraph \"a\nb\"")]
#[case::paragraph_and_blank_line("a\n", "\nb\n", r#"paragraph "a" paragraph "b""#)]
#[case::file_ends_with_blank_line("a\n\n", "b\n", r#"paragraph "a" paragraph "b""#)]
#[case::list("* a\n", "* b\n", r#"list(* "a", * "b")"#)]
#[case::attributes("[quote]\n", "b\n", r#"quote(paragraph "b")"#)]
fn test_text_goes_on_after_an_include(
    #[case] included: &str,
    #[case] after: &str,
    #[case] expected: &str,
) {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("included.adoc"), included).unwrap();
    let main = directory.path().join("main.adoc");
    std::fs::write(&main, format!("include::included.adoc[]\n{after}")).unwrap();
    assert_eq!(block_outline_from_file(main.to_str().unwrap()), expected);
}

/// AsciiDoc cells (`a|`) hold blocks. Whether a cell is one can depend on its column, and cells in
/// a header are never
#[rstest]
#[case::list(
    "|===\na|* x\n* y\n|z\n|===\n",
    r#"table(tableCell(list(* "x", * "y")), tableCell "z")"#
)]
#[case::column("[cols=1a]\n|===\n|* x\n|===\n", r#"table(tableCell(list(* "x")))"#)]
#[case::header("[%header,cols=1a]\n|===\n|* x\n|===\n", r#"table(tableCell "* x")"#)]
#[case::delimiter_of_the_block_around_it(
    "====\n|===\na|====\nx\n====\n|===\n====\n",
    r#"example(table(tableCell(example(paragraph "x"))))"#
)]
#[case::unclosed(
    "|===\na|====\nx\n|y\n|===\n\nz\n",
    r#"table(tableCell(example(paragraph "x")), tableCell "y") paragraph "z""#
)]
fn test_asciidoc_cells(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// What an AsciiDoc cell sets is only for that cell
#[test]
fn test_attributes_in_cells() {
    let adoc = ":x: out\n\n|===\na|:x: in\n\n{x}\n|===\n\n{x}\n";
    let expected = r#"table(tableCell(paragraph "in")) paragraph "out""#;
    assert_eq!(block_outline(adoc), expected);
}

/// What the caller has locked stays locked in an AsciiDoc cell, and a default (`@`) is one that
/// the document, or the cell, may change
#[rstest]
#[case::locked(false, "|===\na|:x: doc\n\n{x}\n|===\n\n{x}\n", "cli", "cli")]
#[case::locked_unset(false, "|===\na|:x!:\n\n{x}\n|===\n\n{x}\n", "cli", "cli")]
#[case::default_changed_by_cell(true, "|===\na|:x: doc\n\n{x}\n|===\n\n{x}\n", "doc", "cli")]
#[case::default_changed_before_table(true, ":x: doc\n\n|===\na|{x}\n|===\n\n{x}\n", "doc", "doc")]
fn test_preset_attributes_in_cells(
    #[case] is_default: bool,
    #[case] adoc: &str,
    #[case] in_cell: &str,
    #[case] after: &str,
) {
    let mut parser = Parser::default();
    parser.set_attribute("x", Some("cli"), is_default);
    let asg = parser.parse(Scanner::new(adoc)).unwrap();
    let asg = serde_json::to_value(asg).unwrap();
    let cell = &asg["blocks"][0]["blocks"][0]["blocks"][0];
    assert_eq!(cell["inlines"][0]["value"], in_cell, "{asg}");
    assert_eq!(asg["blocks"][1]["inlines"][0]["value"], after, "{asg}");
}

/// A stray `endif::[]` is left out of a literal cell, and one that ends a conditional on an
/// AsciiDoc cell's first line does that
#[rstest]
#[case::literal("|===\nl|x\nendif::[]\ny\n|===\n", "<pre>x\ny</pre>")]
#[case::literal_last_line("|===\nl|x\nendif::[]\n|===\n", "<pre>x</pre>")]
#[case::literal_column("[cols=\"1l\"]\n|===\n|x\nendif::[]\ny\n|===\n", "<pre>x\ny</pre>")]
#[case::literal_first_line(
    "|===\nl|ifdef::x[]\ny\nendif::[]\nz\n|===\n",
    "<pre>ifdef::x[]\ny\nz</pre>"
)]
#[case::asciidoc_first_line_unset("|===\na|ifdef::x[]\ny\nendif::[]\nz\n|===\n", "<p>z</p>")]
#[case::asciidoc_first_line_set(
    ":x:\n\n|===\na| ifdef::x[]\ny\nendif::x[]\nz\n|===\n",
    "<p>y\nz</p>"
)]
#[case::asciidoc_column_nested(
    "[cols=\"1a\"]\n|===\n|ifdef::x[]\nifdef::y[]\nv\nendif::[]\nendif::[]\nz\n|===\n",
    "<p>z</p>"
)]
fn test_endif_in_cells(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// The blocks in a cell are where they are in the document
#[test]
fn test_locations_in_cells() {
    let asg = common::parsed_asg("|===\n|a a|b\n\nc\n|===\n");
    let blocks = &asg["blocks"][0]["blocks"][1]["blocks"];
    let locations: Vec<_> = blocks
        .as_array()
        .unwrap()
        .iter()
        .map(|block| &block["location"][0])
        .map(|start| {
            (
                start["line"].as_u64().unwrap(),
                start["col"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(locations, [(2, 6), (4, 1)]);
}

/// A cell's text is where it is in a table that keeps its cells' text until it is complete, too,
/// even when it runs on to a second line
#[rstest]
#[case::plain("1,1")]
#[case::asciidoc_column("1,1a")]
#[case::literal_column("1,1l")]
fn test_location_of_a_cell_on_two_lines(#[case] cols: &str) {
    let asg = common::parsed_asg(&format!("[cols=\"{cols}\"]\n|===\n|one\ntwo |b\n|===\n"));
    let text = &asg["blocks"][0]["blocks"][0]["inlines"][0];
    assert_eq!(text["value"], "one\ntwo ", "{asg}");
    assert_eq!(
        text["location"],
        serde_json::json!([{"line": 3, "col": 2}, {"line": 4, "col": 4}]),
        "{asg}"
    );
}

/// An AsciiDoc cell ends where its last block does
#[rstest]
#[case::paragraphs("|===\na|one\n\ntwo\n|===\n", 4, 3)]
#[case::delimited_block("|===\na|one\n\n====\ntwo\n====\n|===\n", 6, 4)]
#[case::list("|===\na|one\n\n* two\n* three\n|===\n", 5, 7)]
fn test_location_of_the_end_of_an_asciidoc_cell(
    #[case] adoc: &str,
    #[case] line: u64,
    #[case] col: u64,
) {
    let asg = common::parsed_asg(adoc);
    let location = &asg["blocks"][0]["blocks"][0]["location"];
    assert_eq!(
        location[1],
        serde_json::json!({"line": line, "col": col}),
        "{asg}"
    );
}

/// A tab can come after a block's marker, as a space can
#[rstest]
#[case::unordered("*\ta\n**\tb\n", r#"list(* "a"(list(** "b")))"#)]
#[case::dash("-\ta\n", r#"list(- "a")"#)]
#[case::ordered(".\ta\n.\tb\n", r#"list(. "a", . "b")"#)]
#[case::numbered("1.\ta\n", r#"list(1. "a")"#)]
#[case::nothing_after("*\t \na\n", "paragraph \"*\t \na\"")]
fn test_tabs_after_list_markers(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

#[rstest]
#[case::heading("==\tHead\n\na\n", "== Head\n\na\n")]
#[case::title("=\tTitle\n\na\n", "= Title\n\na\n")]
#[case::checkbox("*\t[x] a\n", "* [x] a\n")]
#[case::description("a::\tb\n", "a:: b\n")]
#[case::callout("----\na <1>\n----\n<1>\tb\n", "----\na <1>\n----\n<1> b\n")]
#[case::note("NOTE:\ta\n", "NOTE: a\n")]
#[case::tip("TIP:\ta\n", "TIP: a\n")]
#[case::important("IMPORTANT:\ta\n", "IMPORTANT: a\n")]
#[case::caution("CAUTION:\ta\n", "CAUTION: a\n")]
#[case::warning("WARNING:\ta\n", "WARNING: a\n")]
fn test_a_tab_is_like_a_space_after_a_marker(#[case] tab: &str, #[case] space: &str) {
    let render = common::render_asciidoctor_embedded_from_str;
    assert_eq!(render(tab), render(space));
}

/// `ifeval` shows what it holds if its comparison is true, given the attributes set so far
#[rstest]
#[case::text(r#""{x}" == "one""#, true)]
#[case::other_text(r#""{x}" == "two""#, false)]
#[case::unquoted("{x} != two", true)]
#[case::number("{n} < 10", true)]
#[case::attribute_names_have_no_case("{X} == one", true)]
#[case::set_later("{later} == yes", false)]
#[case::empty(r#"{nothing} == """#, true)]
// a reference to an attribute that isn't set is text
#[case::unset(r#""{unset}" == """#, false)]
#[case::unset_is_itself("{unset} == {unset}", true)]
#[case::unset_flag("{unset} != false", true)]
#[case::special_characters(r#""{special}" == "a & <b>""#, true)]
#[case::malformed("{x}", false)]
#[case::empty_expression("", false)]
fn test_ifeval(#[case] expression: &str, #[case] is_shown: bool) {
    let adoc = format!(
        ":x: one\n:n: 9\n:nothing:\n:special: a & <b>\n\na\n\nifeval::[{expression}]\nb\nendif::[]\n\n:later: yes\n"
    );
    let expected = if is_shown {
        r#"paragraph "a" paragraph "b""#
    } else {
        r#"paragraph "a""#
    };
    assert_eq!(block_outline(&adoc), expected);
}

/// `ifeval` nests with the other conditionals, and works in listings
#[rstest]
#[case::hidden_in_shown(
    ":x: 1\n\nifdef::x[]\na\n\nifeval::[{x} == 2]\nb\nendif::[]\nendif::[]\n",
    r#"paragraph "a""#
)]
#[case::malformed_still_ends(
    "ifeval::[]\nifdef::x[]\na\nendif::[]\nendif::[]\nb\n",
    r#"paragraph "b""#
)]
#[case::target_is_ignored("ifeval::x[1 == 1]\na\nendif::[]\nb\n", "paragraph \"a\nb\"")]
#[case::listing(
    "----\na\nifeval::[1 == 2]\nb\nendif::[]\nc\n----\n",
    "listing \"a\nc\""
)]
fn test_ifeval_with_other_blocks(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// As in Asciidoctor, an admonition's style (`[NOTE]`) waits for the next block, over blank lines
#[rstest]
#[case::blank_line("[NOTE]\n\ntext\n", "admonition(paragraph \"text\")")]
#[case::then_another(
    "[NOTE]\n\ntext\n\nmore\n",
    "admonition(paragraph \"text\") paragraph \"more\""
)]
#[case::nothing_after("x\n\n[NOTE]\n\n", "paragraph \"x\"")]
#[case::example_after_blank("[NOTE]\n\n====\nx\n====\n", "admonition(example(paragraph \"x\"))")]
fn test_admonition_style_waits_for_its_block(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// Only a paragraph, an example or an open block can be made an admonition
#[rstest]
#[case::listing("[TIP]\n----\nx\n----\n")]
#[case::literal("[TIP]\n....\nx\n....\n")]
#[case::table("[TIP]\n|===\n|a\n|===\n")]
#[case::sidebar("[TIP]\n****\nx\n****\n")]
#[case::quote("[TIP]\n____\nx\n____\n")]
#[case::verse("[TIP]\n[verse]\nx\n")]
#[case::heading("[TIP]\n== H\n\ntext\n")]
#[case::image("[TIP]\nimage::a.png[]\n\ntext\n")]
#[case::unordered_list("[TIP]\n* a\n")]
#[case::list_after_blank_line("[TIP]\n\n* a\n")]
#[case::description_list("[TIP]\nt:: d\n")]
#[case::end_of_block("====\n[TIP]\n====\n\ntext\n")]
fn test_admonition_style_is_ignored(#[case] adoc: &str) {
    let tree = block_outline(adoc);
    assert!(!tree.contains("admonition"), "{tree}");
}

/// The style's other attributes stay with the block, and on a list it becomes a role
#[rstest]
#[case::id_on_listing("[TIP,id=x]\n----\nx\n----\n", "id=\"x\"")]
#[case::role_of_list("[TIP]\n* a\n", "<div class=\"ulist TIP\">")]
#[case::role_after_blank_line("[NOTE]\n\n. a\n", "arabic NOTE\">")]
#[case::title_after_the_style("[NOTE]\n.T\ntext\n", "<div class=\"title\">T</div>")]
#[case::title_and_blank_line("[NOTE]\n.T\n\ntext\n", "<div class=\"title\">T</div>")]
fn test_what_an_ignored_or_waiting_style_keeps(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A label directly under a list item is the item's, as if after a `+`
#[rstest]
#[case::unordered(
    "* a\n[TIP]\ntext\n* b\n",
    "list(* \"a\"(admonition(paragraph \"text\")), * \"b\")"
)]
#[case::nested(
    "* a\n** b\n[TIP]\nc\n",
    "list(* \"a\"(list(** \"b\"(admonition(paragraph \"c\")))))"
)]
fn test_admonition_directly_under_a_list_item(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(block_outline(adoc), expected);
}

/// A delimited block under the label isn't the item's (without a `+`), nor is anything under a
/// label in a description list
#[rstest]
#[case::listing("* a\n[TIP]\n----\nx\n----\n", "list(* \"a\") ")]
#[case::description_list("t:: d\n[TIP]\nx\n", "dlist(\"t\":: \"d\") admonition")]
fn test_what_a_label_under_an_item_leaves_outside_the_list(
    #[case] adoc: &str,
    #[case] start: &str,
) {
    let outline = block_outline(adoc);
    assert!(outline.starts_with(start), "{outline}");
}

/// A poem keeps comment lines and an opening `+` as text, and takes `pass:[]`, as in Asciidoctor
#[rstest]
#[case::pass_paragraph("[verse]\na pass:[<b>x</b>] b\n", "a <b>x</b> b")]
#[case::pass_delimited("[verse]\n____\na pass:[<b>x</b>] b\n____\n", "a <b>x</b> b")]
#[case::pass_then_more(
    "[verse]\n____\npass:[<i>x</i>]\nnext *y*\n\nlast // z\n____\n",
    "<i>x</i>\nnext <strong>y</strong>\n\nlast // z"
)]
#[case::pass_in_a_footnote(
    "[verse]\n____\nfootnote:[n pass:[<u>u</u>]] *z*\n____\n",
    "</a>]</sup> <strong>z</strong>"
)]
#[case::comment_lines(
    "[verse]\n____\n// a\none\n// c\ntwo\n// last\n____\n",
    "// a\none\n// c\ntwo\n// last"
)]
#[case::comment_in_paragraph("[verse]\none\n// c\ntwo\n", "one\n// c\ntwo")]
#[case::comment_above_paragraph("[verse]\n// c\ntwo\n", ">two<")]
#[case::opening_plus("[verse]\n+\ntwo\n", "+\ntwo")]
fn test_verse_text(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A `pass:[` that never closes is text, and doesn't swallow what follows
#[rstest]
#[case::paragraph("a pass:[x\n\nnext *b*\n")]
#[case::quote("____\na pass:[x\n____\n\nnext *b*\n")]
#[case::verse("[verse]\n____\na pass:[x\n____\n\nnext *b*\n")]
fn test_unclosed_passthrough_macro_is_text(#[case] adoc: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains("a pass:[x"), "{html}");
    assert!(html.contains("<p>next <strong>b</strong></p>"), "{html}");
}

/// Each of many brackets that never close must not look through the rest of the paragraph
#[rstest]
#[case::passthrough("pass:[ ")]
#[case::footnote("footnote:[ ")]
#[case::bracket("a[ ")]
fn test_many_unclosed_brackets(#[case] opening: &str) {
    let adoc = format!("{}\n", opening.repeat(20_000));
    assert!(common::block_outline_with_timeout(&adoc).starts_with("paragraph"));
}

/// A `::` inside a code span or a macro's brackets doesn't end a term
#[rstest]
#[case::code("The `x :: Int` signature\n", "paragraph")]
#[case::footnote("text footnote:[a :: b] more\n", "paragraph")]
#[case::link("See http://x.com[a :: b] ok\n", "paragraph")]
#[case::marker_after_code("`a :: b`:: desc\n", "dlist")]
#[case::marker_after_macro("http://x.com[a :: b]:: desc\n", "dlist")]
fn test_description_list_marker_inside_markup(#[case] adoc: &str, #[case] expected: &str) {
    let outline = common::block_outline_with_timeout(adoc);
    assert!(outline.starts_with(expected), "{outline}");
}

/// An escaped `]` doesn't close a `pass:[`
#[test]
fn test_passthrough_macro_with_only_an_escaped_bracket() {
    let html = common::render_asciidoctor_embedded_from_str("use pass:[x\\] here\n\n*b*\n");
    assert!(html.contains("<p><strong>b</strong></p>"), "{html}");
}

/// A label above a table of contents is ignored
#[test]
fn test_admonition_label_above_toc_macro() {
    let outline = common::block_outline_with_timeout("[NOTE]\ntoc::[]\n\npara\n");
    assert!(!outline.contains("admonition"), "{outline}");
}
