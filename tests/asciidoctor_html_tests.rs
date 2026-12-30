pub mod common;

use common::html::{assert_html_eq, select};
use common::{
    assert_rendered_asciidoctor_embedded_matches_expected,
    assert_rendered_asciidoctor_html_matches_expected, render_asciidoctor_embedded_from_str,
    render_asciidoctor_from_str,
};
use rstest::rstest;

/// Full documents: the document shell (header, content, footer) around Asciidoctor-styled blocks
#[rstest]
#[case::paragraph("asciidoctor-html/paragraph")]
#[case::unordered_list("asciidoctor-html/blocks-unordered-list")]
#[case::ordered_list("asciidoctor-html/blocks-ordered-list")]
#[case::code("asciidoctor-html/blocks-code")]
#[case::open("asciidoctor-html/blocks-open")]
#[case::header_details("asciidoctor-html/header-details")]
#[case::book("asciidoctor-html/book")]
#[case::toc_left("asciidoctor-html/toc-left")]
#[case::toc_book("asciidoctor-html/toc-book")]
#[case::notitle("asciidoctor-html/notitle")]
fn test_full_documents(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_asciidoctor_html_matches_expected(&adoc_fn, &html_fn)
}

/// Embedded output (document contents only); the expected html is what `asciidoctor -s` produces
#[rstest]
#[case::inlines("asciidoctor-html/embedded/inlines")]
#[case::leaf_blocks("asciidoctor-html/embedded/leaf-blocks")]
#[case::breaks("asciidoctor-html/embedded/breaks")]
#[case::parent_blocks("asciidoctor-html/embedded/parent-blocks")]
#[case::quote_paragraphs("asciidoctor-html/embedded/quote-paragraphs")]
#[case::quote_admonitions("asciidoctor-html/embedded/quote-admonitions")]
#[case::description_list("asciidoctor-html/embedded/description-list")]
#[case::nested_lists("asciidoctor-html/embedded/nested-lists")]
#[case::lettered_lists("asciidoctor-html/embedded/lettered-lists")]
#[case::description_list_terms("asciidoctor-html/embedded/description-list-terms")]
#[case::nested_description_lists("asciidoctor-html/embedded/nested-description-lists")]
#[case::nested_delimited_blocks("asciidoctor-html/embedded/nested-delimited-blocks")]
#[case::link_macros("asciidoctor-html/embedded/link-macros")]
#[case::table("asciidoctor-html/embedded/table")]
#[case::xrefs("asciidoctor-html/embedded/xrefs")]
#[case::images("asciidoctor-html/embedded/images")]
#[case::titles("asciidoctor-html/embedded/titles")]
#[case::ids_and_roles("asciidoctor-html/embedded/ids-and-roles")]
#[case::footnotes("asciidoctor-html/embedded/footnotes")]
#[case::verse_attribution("asciidoctor-html/embedded/verse-attribution")]
#[case::quote_credits("asciidoctor-html/embedded/quote-credits")]
#[case::verbatim_paragraphs("asciidoctor-html/embedded/verbatim-paragraphs")]
#[case::verbatim_styles("asciidoctor-html/embedded/verbatim-styles")]
#[case::source_language("asciidoctor-html/embedded/source-language")]
#[case::styled_open_blocks("asciidoctor-html/embedded/styled-open-blocks")]
#[case::styled_paragraphs("asciidoctor-html/embedded/styled-paragraphs")]
#[case::literal_paragraphs("asciidoctor-html/embedded/literal-paragraphs")]
#[case::list_numbering("asciidoctor-html/embedded/list-numbering")]
#[case::checklists("asciidoctor-html/embedded/checklists")]
#[case::callouts("asciidoctor-html/embedded/callouts")]
#[case::table_footers("asciidoctor-html/embedded/table-footers")]
#[case::table_widths("asciidoctor-html/embedded/table-widths")]
#[case::table_spans("asciidoctor-html/embedded/table-spans")]
#[case::table_cell_styles("asciidoctor-html/embedded/table-cell-styles")]
#[case::table_cell_blocks("asciidoctor-html/embedded/table-cell-blocks")]
#[case::hardbreaks("asciidoctor-html/embedded/hardbreaks")]
#[case::preamble("asciidoctor-html/embedded/preamble")]
#[case::no_preamble("asciidoctor-html/embedded/no-preamble")]
#[case::escaping("asciidoctor-html/embedded/escaping")]
#[case::section_ids("asciidoctor-html/embedded/section-ids")]
#[case::section_id_xrefs("asciidoctor-html/embedded/section-id-xrefs")]
#[case::section_id_attributes("asciidoctor-html/embedded/section-id-attributes")]
#[case::section_ids_off("asciidoctor-html/embedded/section-ids-off")]
#[case::xref_text("asciidoctor-html/embedded/xref-text")]
#[case::level_zero_sections("asciidoctor-html/embedded/level-zero-sections")]
#[case::table_long_delimiters("asciidoctor-html/embedded/table-long-delimiters")]
#[case::unclosed_table("asciidoctor-html/embedded/unclosed-table")]
#[case::unclosed_blocks("asciidoctor-html/embedded/unclosed-blocks")]
#[case::admonition_attributes("asciidoctor-html/embedded/admonition-attributes")]
#[case::reference_text("asciidoctor-html/embedded/reference-text")]
#[case::toc("asciidoctor-html/embedded/toc")]
#[case::toc_preamble("asciidoctor-html/embedded/toc-preamble")]
#[case::toc_macro("asciidoctor-html/embedded/toc-macro")]
#[case::passthrough_substitutions("asciidoctor-html/embedded/passthrough-substitutions")]
#[case::references_by_title("asciidoctor-html/embedded/references-by-title")]
#[case::backslash_escapes("asciidoctor-html/embedded/backslash-escapes")]
#[case::reference_text_markup("asciidoctor-html/embedded/reference-text-markup")]
#[case::verse_inlines("asciidoctor-html/embedded/verse-inlines")]
#[case::cell_separators_in_macros("asciidoctor-html/embedded/cell-separators-in-macros")]
#[case::table_implicit_headers("asciidoctor-html/embedded/table-implicit-headers")]
#[case::text_before_line_breaks("asciidoctor-html/embedded/text-before-line-breaks")]
#[case::formatting_in_link_text("asciidoctor-html/embedded/formatting-in-link-text")]
#[case::inlines_in_formatting("asciidoctor-html/embedded/inlines-in-formatting")]
#[case::continued_attributes("asciidoctor-html/embedded/continued-attributes")]
#[case::angle_bracket_urls("asciidoctor-html/embedded/angle-bracket-urls")]
#[case::plus_signs("asciidoctor-html/embedded/plus-signs")]
#[case::xref_macro("asciidoctor-html/embedded/xref-macro")]
#[case::imagesdir("asciidoctor-html/embedded/imagesdir")]
#[case::links_in_attributes("asciidoctor-html/embedded/links-in-attributes")]
#[case::attributes_in_targets("asciidoctor-html/embedded/attributes-in-targets")]
#[case::attributes_in_attributes("asciidoctor-html/embedded/attributes-in-attributes")]
#[case::email("asciidoctor-html/embedded/email")]
#[case::pass_paragraph("asciidoctor-html/embedded/pass-paragraph")]
#[case::inline_passthroughs("asciidoctor-html/embedded/inline-passthroughs")]
#[case::built_in_attributes("asciidoctor-html/embedded/built-in-attributes")]
#[case::arrows("asciidoctor-html/embedded/arrows")]
#[case::image_links("asciidoctor-html/embedded/image-links")]
#[case::link_attributes("asciidoctor-html/embedded/link-attributes")]
#[case::inline_anchors("asciidoctor-html/embedded/inline-anchors")]
#[case::inline_ids("asciidoctor-html/embedded/inline-ids")]
#[case::xrefs_inside_markup("asciidoctor-html/embedded/xrefs-inside-markup")]
#[case::reset_attributes("asciidoctor-html/embedded/reset-attributes")]
#[case::section_numbers_book("asciidoctor-html/embedded/section-numbers-book")]
#[case::section_numbers("asciidoctor-html/embedded/section-numbers")]
#[case::conditionals("asciidoctor-html/embedded/conditionals")]
#[case::ifeval("asciidoctor-html/embedded/ifeval")]
#[case::unset_attributes("asciidoctor-html/embedded/unset-attributes")]
#[case::curly_quotes("asciidoctor-html/embedded/curly-quotes")]
#[case::escaped_bracket("asciidoctor-html/embedded/escaped-bracket")]
#[case::accented_letters("asciidoctor-html/embedded/accented-letters")]
#[case::long_delimiters("asciidoctor-html/embedded/long-delimiters")]
#[case::break_attributes("asciidoctor-html/embedded/break-attributes")]
#[case::hyphenated_marks("asciidoctor-html/embedded/hyphenated-marks")]
#[case::attribute_shorthand("asciidoctor-html/embedded/attribute-shorthand")]
#[case::book_structure("asciidoctor-html/embedded/book-structure")]
#[case::book_part_intros("asciidoctor-html/embedded/book-part-intros")]
#[case::book_untitled("asciidoctor-html/embedded/book-untitled")]
#[case::book_without_sections("asciidoctor-html/embedded/book-without-sections")]
#[case::bibliography("asciidoctor-html/embedded/bibliography")]
#[case::appendix_caption("asciidoctor-html/embedded/appendix-caption")]
#[case::no_appendix_caption("asciidoctor-html/embedded/no-appendix-caption")]
#[case::headings_in_blocks("asciidoctor-html/embedded/headings-in-blocks")]
#[case::admonition_after_text("asciidoctor-html/embedded/admonition-after-text")]
#[case::block_styles("asciidoctor-html/embedded/block-styles")]
#[case::replacements_in_lines("asciidoctor-html/embedded/replacements-in-lines")]
#[case::image_named_alt("asciidoctor-html/embedded/image-named-alt")]
#[case::table_cell_paragraphs("asciidoctor-html/embedded/table-cell-paragraphs")]
fn test_embedded(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_asciidoctor_embedded_matches_expected(&adoc_fn, &html_fn)
}

/// The other tests ignore whitespace, but it is significant inside `<pre>`: the newlines next to
/// the delimiters are dropped, while indentation and blank lines are kept (as Asciidoctor does)
#[rstest]
#[case::listing("----\n  indented\n\nlast\n----\n", "<pre>  indented\n\nlast</pre>")]
#[case::literal("....\n  indented\n\nlast\n....\n", "<pre>  indented\n\nlast</pre>")]
#[case::verse(
    "[verse]\n____\n  indented\nlast\n____\n",
    "<pre class=\"content\">  indented\nlast</pre>"
)]
#[case::verse_stanzas(
    "[verse]\n____\nOne\n\nTwo\n\n\nThree\n____\n",
    "<pre class=\"content\">One\n\nTwo\n\n\nThree</pre>"
)]
fn test_preformatted_whitespace_is_exact(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A document with a little of everything renders without template errors, in both modes
#[test]
fn test_minimum_document_renders() {
    let adoc = std::fs::read_to_string("tests/data/documents/minimum.adoc").unwrap();
    let html = render_asciidoctor_embedded_from_str(&adoc);
    assert!(!html.trim().is_empty());
}

/// Asciidoctor itself outputs quote attributions as written; we escape them, since they can hold
/// any characters (so this is not part of the fixture compared against Asciidoctor)
#[test]
fn test_attribution_is_escaped() {
    let html = render_asciidoctor_embedded_from_str(
        "[quote, Smith & Sons, A <Book>]\n____\nA quote.\n____\n\n[verse, Jo & Co]\n____\nA poem.\n____\n",
    );
    assert!(html.contains("&#8212; Smith &amp; Sons<br>"), "{html}");
    assert!(html.contains("<cite>A &lt;Book&gt;</cite>"), "{html}");
    assert!(html.contains("&#8212; Jo &amp; Co"), "{html}");
}

/// Passthroughs are output as written, and the text around them is still escaped
#[test]
fn test_inline_passthrough_is_not_escaped() {
    let html = render_asciidoctor_embedded_from_str("a < b pass:[<b>raw</b>] & c\n");
    assert!(
        html.contains("<p>a &lt; b <b>raw</b> &amp; c</p>"),
        "{html}"
    );
}

/// Text after a bare URL follows the link rather than becoming its text, and keeps its own
/// escaping (or lack of it, for passthroughs); a link macro still takes the text in its brackets
#[rstest]
#[case::text_after(
    "See http://example.com then.\n",
    "<p>See <a href=\"http://example.com\" class=\"bare\">http://example.com</a> then.</p>"
)]
#[case::next_line(
    "A http://example.com/bar/\nnext line.\n",
    "<p>A <a href=\"http://example.com/bar/\" class=\"bare\">http://example.com/bar/</a>\nnext line.</p>"
)]
#[case::passthrough_after(
    "Raw http://example.com pass:[<b>y</b>]\n",
    "<a href=\"http://example.com\" class=\"bare\">http://example.com</a> <b>y</b></p>"
)]
#[case::link_macro(
    "Macro http://example.com[*text*] after.\n",
    "<p>Macro <a href=\"http://example.com\"><strong>text</strong></a> after.</p>"
)]
fn test_text_after_bare_url(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// The page's `<title>` is plain text, and a footnote in the title is only registered once
#[test]
fn test_footnote_in_the_document_title() {
    let html =
        render_asciidoctor_from_str("= My *Title* footnote:[A note.]\n\nbody.footnote:[Two.]\n");
    assert!(html.contains("<title>My Title</title>"), "{html}");
    assert!(html.contains(r##"href="#_footnotedef_1""##), "{html}");
    assert_eq!(html.matches("A note.").count(), 1, "{html}");
    assert!(!html.contains("_footnotedef_3"), "{html}");
}

/// Source blocks are marked as code, with their language if they say it
#[rstest]
#[case::no_language(
    "[source]\n----\nx\n----\n",
    "<pre class=\"highlight\"><code>x</code></pre>"
)]
#[case::linenums(
    "[source%linenums]\n----\nx\n----\n",
    "<pre class=\"highlight\"><code>x</code></pre>"
)]
#[case::language_without_the_style(
    "[,sh]\n----\nx\n----\n",
    "<pre class=\"highlight\"><code class=\"language-sh\" data-lang=\"sh\">x</code></pre>"
)]
#[case::plain_listing("----\nx\n----\n", "<pre>x</pre>")]
#[case::literal("[,sh]\n....\nx\n....\n", "<pre>x</pre>")]
fn test_source_blocks(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// Footnotes stay with their headings: they aren't repeated (or counted twice) in the contents
#[test]
fn test_toc_leaves_out_footnotes() {
    let html = render_asciidoctor_embedded_from_str("= T\n:toc:\n\n== One footnote:[A note.]\n");
    assert_eq!(html.matches("View footnote.").count(), 1);
    assert!(
        html.contains("<li><a href=\"#_one\">One</a></li>"),
        "{html}"
    );
}

/// Nothing asks for a table of contents, or there is nothing to put in one
#[rstest]
#[case::macro_without_attribute("= T\n\ntoc::[]\n\n== One\n")]
#[case::macro_with_automatic_toc_off("= T\n:toc: macro\n:toc!:\n\ntoc::[]\n\n== One\n")]
#[case::attribute_in_the_body("= T\n\nText.\n\n:toc:\n\ntoc::[]\n\n== One\n")]
#[case::no_sections("= T\n:toc:\n\nText.\n")]
fn test_no_toc(#[case] adoc: &str) {
    let html = render_asciidoctor_from_str(adoc);
    assert!(!html.contains("toctitle"), "{html}");
}

/// A file that is included twice has its sections numbered twice
#[test]
fn test_section_numbers_in_repeated_includes() {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    std::fs::write(dir.path().join("a.adoc"), "== A\n\n=== B\n").expect("Unable to write a file");
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(
            ":sectnums:\n\ninclude::a.adoc[]\n\ninclude::a.adoc[]\n",
        ))
        .expect("Failed to parse document");
    let html = asciidocr::backends::asciidoctor::render_asciidoctor_html_embedded(&graph)
        .expect("Unable to render");
    for heading in [">1. A<", ">1.1. B<", ">2. A<", ">2.1. B<"] {
        assert!(html.contains(heading), "{heading}: {html}");
    }
}

/// A title with an ID in it is shown again without the ID, which can only be in one place
/// (Asciidoctor repeats it), and as plain text if the mark was only there for the ID
#[test]
fn test_ids_in_titles_are_not_repeated() {
    let html = render_asciidoctor_embedded_from_str("== A [#x]#b# [.r#y]*c*\n\n<<_a_b_c>>\n");
    assert_eq!(html.matches(r#"id="x""#).count(), 1, "{html}");
    assert_eq!(html.matches(r#"id="y""#).count(), 1, "{html}");
    assert!(
        html.contains(r##"<a href="#_a_b_c">A b <strong class="r">c</strong></a>"##),
        "{html}"
    );
}

/// A role on text in a heading doesn't end the heading
#[test]
fn test_role_in_a_heading() {
    let html = render_asciidoctor_embedded_from_str("== A [.r]*b*\n\nc\n");
    assert!(
        html.contains(r#"<h2 id="_a_b">A <strong class="r">b</strong></h2>"#),
        "{html}"
    );
}

/// An anchor on a line of its own in a table cell is part of the cell's text, as in Asciidoctor,
/// rather than the next block's
#[test]
fn test_anchor_line_in_a_table_cell() {
    let html = render_asciidoctor_embedded_from_str("|===\n|a\n[[x]]\n|b\n|===\n");
    assert!(html.contains("a\n<a id=\"x\"></a></p></td>"), "{html}");
}

/// The attributes that say where the contents go, other than `:toc:` itself
#[rstest]
#[case::left(":toc-position: left", "article toc2 toc-left")]
#[case::right(":toc-position: right", "article toc2 toc-right")]
fn test_toc_position(#[case] attribute: &str, #[case] class: &str) {
    let html = render_asciidoctor_from_str(&format!("= T\n:toc:\n{attribute}\n\n== A\n"));
    assert!(
        html.contains(&format!("<body class=\"{class}\">")),
        "{html}"
    );
}

/// `:numbered:` is an older name for `:sectnums:`, also to turn it off
#[rstest]
#[case::after(":numbered!:")]
#[case::before(":!numbered:")]
fn test_numbered_can_be_turned_off(#[case] entry: &str) {
    let adoc = format!("= T\n:sectnums:\n\n== A\n\n{entry}\n\n== B\n");
    let html = render_asciidoctor_embedded_from_str(&adoc);
    assert!(
        html.contains(">1. A</h2>") && html.contains(">B</h2>"),
        "{html}"
    );
}

/// A page opened in a new window by name can only be kept from the one it came from on request
#[rstest]
#[case::named("window=w", "target=\"w\"")]
#[case::named_with_option("window=w,opts=noopener", "target=\"w\" rel=\"noopener\"")]
#[case::blank("window=_blank", "target=\"_blank\" rel=\"noopener\"")]
fn test_link_windows(#[case] attributes: &str, #[case] expected: &str) {
    let html =
        render_asciidoctor_embedded_from_str(&format!("https://example.com[a,{attributes}]\n"));
    let link = format!("<a href=\"https://example.com\" {expected}>a</a>");
    assert!(html.contains(&link), "{html}");
}

/// An email address is a link in a document's title, too, where it doesn't end the title
#[test]
fn test_email_in_the_title() {
    let html = render_asciidoctor_from_str("= T me@example.com x\n\nb\n");
    assert_html_eq(
        &select(&html, "h1"),
        "<h1>T <a href=\"mailto:me@example.com\">me@example.com</a> x</h1>",
    );
}

/// `:revnumber:` and the like win over the revision line, or stand in for one
#[rstest]
#[case::no_line(":revnumber: 3", "<span id=\"revnumber\">version 3</span>")]
#[case::over_the_line(
    "A B\nv1, May\n:revnumber: 3",
    "<span id=\"revnumber\">version 3,</span>\n<span id=\"revdate\">May</span>"
)]
#[case::unset("A B\nv1, May\n:revdate!:", "<span id=\"revnumber\">version 1</span>")]
fn test_revision_attributes(#[case] header: &str, #[case] expected: &str) {
    let html = render_asciidoctor_from_str(&format!("= T\n{header}\n\nx\n"));
    assert_html_eq(&select(&html, "#revnumber, #revdate, #revremark"), expected);
}

/// Attribute references work in every kind of attribute list
#[rstest]
#[case::admonition(
    "[NOTE#{x},role={x}]\ntext\n",
    "<div id=\"y\" class=\"admonitionblock note y\">"
)]
#[case::contents("toc::[title={x}]\n\n== A\n", "class=\"title\">y</div>")]
fn test_attributes_in_attribute_lists(#[case] body: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(&format!("= T\n:toc: macro\n:x: y\n\n{body}"));
    assert!(html.contains(expected), "{html}");
}

#[rstest]
#[case::default("= T\n\nx\n", "<html lang=\"en\">")]
#[case::set("= T\n:lang: de\n\nx\n", "<html lang=\"de\">")]
#[case::escaped(":lang: d\"e\n\nx\n", "<html lang=\"d&quot;e\">")]
#[case::none("= T\n:nolang:\n\nx\n", "<html>")]
fn test_language(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// The parts of a passthrough's text (an included file, say) keep the newlines between them
#[test]
fn test_include_in_a_passthrough() {
    let directory = tempfile::tempdir().unwrap();
    std::fs::write(directory.path().join("x.html"), "x\n").unwrap();
    let adoc = "++++\n<pre>\ninclude::x.html[]\n</pre>\n++++\n";
    let graph = asciidocr::parser::Parser::new(directory.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(adoc))
        .unwrap();
    let html = asciidocr::backends::asciidoctor::render_asciidoctor_html_embedded(&graph).unwrap();
    assert!(html.contains("<pre>\nx\n</pre>"), "{html}");
}
