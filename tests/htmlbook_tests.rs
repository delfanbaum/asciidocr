use asciidocr::{backends::htmlbook::render_htmlbook_embedded, parser::Parser, scanner::Scanner};
use common::{
    assert_rendered_htmlbook_embedded_matches_expected, assert_rendered_htmlbook_matches_expected,
    html::{assert_html_eq, select},
    render_htmlbook_embedded_from_str, render_htmlbook_from_str,
};
use rstest::rstest;

pub mod common;

#[test]
fn basic_format() {
    let fn_pattern = String::from("htmlbook/basic-format");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn many_lists() {
    let fn_pattern = String::from("htmlbook/many-lists");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn description_list() {
    let fn_pattern = String::from("htmlbook/description-list");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn roles_added_as_classes() {
    let fn_pattern = String::from("htmlbook/roles");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn quotes_with_attribution_and_citation() {
    let fn_pattern = String::from("htmlbook/quotes-attribution-citation");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn quotes_no_delimiter() {
    let fn_pattern = String::from("htmlbook/quotes-no-delimiter");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn line_continuation_creates_br_tags() {
    let fn_pattern = String::from("htmlbook/line-continuation");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn thematic_and_page_breaks() {
    let fn_pattern = String::from("htmlbook/breaks");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn footnotes() {
    let fn_pattern = String::from("htmlbook/footnote");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn literal_blocks() {
    let fn_pattern = String::from("htmlbook/literal");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn literals_straight_quotes() {
    let fn_pattern = String::from("htmlbook/literals-straight-squo");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn passthroughs() {
    let fn_pattern = String::from("htmlbook/passthroughs");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn super_and_subscripts() {
    let fn_pattern = String::from("htmlbook/super-subscript");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn admonitions() {
    let fn_pattern = String::from("htmlbook/admonitions");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn delimited_verse() {
    let fn_pattern = String::from("htmlbook/verse");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn inline_images() {
    let fn_pattern = String::from("htmlbook/inline-image");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn block_images() {
    let fn_pattern = String::from("htmlbook/image-block-alt-text");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn block_figures() {
    let fn_pattern = String::from("htmlbook/image-block-figure");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
/// Note that eventually we'll want to change the ref text
fn cross_references() {
    let fn_pattern = String::from("htmlbook/cross-ref");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn block_anchors() {
    let fn_pattern = String::from("htmlbook/block-anchor");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn asides() {
    let fn_pattern = String::from("htmlbook/asides");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn table_simple() {
    let fn_pattern = String::from("htmlbook/table-simple");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn table_with_header() {
    let fn_pattern = String::from("htmlbook/table-header-implicit");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn callout_lists() {
    let fn_pattern = String::from("htmlbook/code-callouts");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
// it's just easier to reason about this in HTML than in JSON, so testing this here
fn section_nesting() {
    let fn_pattern = String::from("htmlbook/sections-nesting-and-close");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
// it's just easier to reason about this in HTML than in JSON, so testing this here
fn description_list_ordering() {
    let fn_pattern = String::from("htmlbook/description-list-ordering");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
// it's just easier to reason about this in HTML than in JSON, so testing this here
fn links() {
    let fn_pattern = String::from("htmlbook/links");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn embedded_has_no_document_wrapper() {
    let fn_pattern = String::from("htmlbook/embedded");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_embedded_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn document_header_sets_title() {
    let fn_pattern = String::from("htmlbook/document-header");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn block_titles() {
    let fn_pattern = String::from("htmlbook/block-titles");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn comments_are_not_rendered() {
    let fn_pattern = String::from("htmlbook/comments");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn leaf_block_titles_wrap_in_example() {
    let fn_pattern = String::from("htmlbook/leaf-block-titles");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn table_title_becomes_caption() {
    let fn_pattern = String::from("htmlbook/table-title");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn paragraph_title_is_dropped_but_content_kept() {
    let fn_pattern = String::from("htmlbook/paragraph-title-dropped");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn list_title_is_not_rendered_and_does_not_linger() {
    let fn_pattern = String::from("htmlbook/list-title-not-rendered");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

#[test]
fn inline_admonition_takes_title() {
    let fn_pattern = String::from("htmlbook/admonition-inline-title");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_matches_expected(&adoc_fn, &html_fn)
}

/// Special characters in text and attribute values are escaped, while character references (from
/// replacements or written by the author) and passthrough blocks are left as they are
#[test]
fn special_characters_are_escaped() {
    let fn_pattern = String::from("htmlbook/escaping");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_embedded_matches_expected(&adoc_fn, &html_fn)
}

/// An unclosed span turns back into text, but that must not merge passthrough content with the
/// text around it: the text is still escaped and the passthrough is still output as written
#[rstest]
#[case::text_after_passthrough(
    "pass:[<b>x</b>] <script> and _unclosed text\n",
    "<p><b>x</b> &lt;script&gt; and _unclosed text</p>"
)]
#[case::passthrough_after_text(
    "b pass:[<b>x</b>] <i> and _unclosed\n",
    "<p>b <b>x</b> &lt;i&gt; and _unclosed</p>"
)]
fn test_unclosed_span_keeps_passthrough_separate(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A list's first item keeps its own text even when the line before the list (a section
/// heading's blank line, a role or an anchor) starts a new block, so a continuation can follow it
#[rstest]
#[case::in_section(
    "== A\n\n* item text\n+\nmore\n",
    "<ul><li><p>itemtext</p><p>more</p></li></ul>"
)]
#[case::after_role(
    "[.role]\n* item text\n+\nmore\n",
    "<li><p>itemtext</p><p>more</p></li></ul>"
)]
#[case::after_anchor(
    "[[id]]\n. item text\n+\nmore\n",
    "<olid=\"id\"><li><p>itemtext</p><p>more</p></li></ol>"
)]
fn test_continuation_on_first_list_item(#[case] adoc: &str, #[case] expected: &str) {
    let html: String = render_htmlbook_embedded_from_str(adoc)
        .split_whitespace()
        .collect();
    assert!(html.contains(expected), "{html}");
}

/// The other tests ignore whitespace, but it is significant inside `<pre>`: the newlines next to
/// the delimiters are dropped, while indentation and blank lines are kept
#[rstest]
#[case::listing(
    "----\n  indented\n\nlast\n----\n",
    "<pre data-type=\"programlisting\">  indented\n\nlast</pre>"
)]
#[case::literal("....\n  indented\n\nlast\n....\n", "<pre>  indented\n\nlast</pre>")]
#[case::verse(
    "[verse]\n____\n  indented\nlast\n____\n",
    "<pre data-type=\"verse\">  indented\nlast</pre>"
)]
#[case::verse_stanzas(
    "[verse]\n____\nOne\n\nTwo\n\n\nThree\n____\n",
    "<pre data-type=\"verse\">One\n\nTwo\n\n\nThree</pre>"
)]
fn test_preformatted_whitespace_is_exact(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// Block ids and roles appear on the elements for all kinds of blocks
#[test]
fn block_ids_and_roles() {
    let fn_pattern = String::from("htmlbook/block-ids-and-roles");
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let html_fn = format!("{}.html", fn_pattern);
    assert_rendered_htmlbook_embedded_matches_expected(&adoc_fn, &html_fn)
}

/// Sections without an explicit id get one, as in the Asciidoctor-style backend, and an xref to
/// it shows the section's title
#[test]
fn generated_section_ids_and_xrefs() {
    let html = render_htmlbook_embedded_from_str("== My Section\n\nSee <<_my_section>>.\n");
    assert_html_eq(
        &select(&html, "section"),
        "<section data-type=\"sect1\" id=\"_my_section\"><h1>My Section</h1>\
         <p>See <a data-type=\"xref\" href=\"#_my_section\">My Section</a>.</p></section>",
    );
}

/// A table with only a header has no body
#[test]
fn test_header_only_table() {
    let html = common::render_htmlbook_embedded_from_str("|===\n|a |b\n\n|===\n");
    assert!(!html.contains("<tbody>"), "{html}");
}

/// An admonition in a quote block stays inside the quote
#[test]
fn test_admonition_in_a_quote_block() {
    let html = render_htmlbook_embedded_from_str("[quote]\n____\nNOTE: A note.\n____\n");
    assert_html_eq(
        &select(&html, "blockquote"),
        "<blockquote><div data-type=\"note\"><p>A note.</p></div></blockquote>",
    );
}

/// An unknown style above an open block is one of its classes
#[test]
fn open_block_style_is_a_class() {
    let html = common::render_htmlbook_embedded_from_str("[aside,role=small]\n--\ntext\n--\n");
    assert_html_eq(&html, "<div class=\"aside small\"><p>text</p></div>");
}

/// A table without cells is an empty table
#[rstest]
#[case::closed("|===\n|===\n")]
#[case::unclosed("|===\n")]
fn test_empty_table(#[case] adoc: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "table"), "<table></table>");
}

/// The page's `<title>` is plain text
#[test]
fn test_markup_in_the_page_title() {
    let html = render_htmlbook_from_str("= My *Title* footnote:[A note.]\n\nbody\n");
    assert!(html.contains("<title>My Title</title>"), "{html}");
}

/// HTMLBook marks examples with their `data-type`; open blocks, which look alike, have none
#[rstest]
#[case::untitled("====\nx\n====\n", "<div data-type=\"example\"><p>x</p></div>")]
#[case::titled(
    ".T\n[[e]]\n====\nx\n====\n",
    "<div id=\"e\" data-type=\"example\"><h5>T</h5><p>x</p></div>"
)]
#[case::open("--\nx\n--\n", "<div><p>x</p></div>")]
fn test_example_data_type(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

/// HTMLBook marks cross references apart from other links
#[test]
fn test_cross_reference_data_type() {
    let html = render_htmlbook_embedded_from_str("[[p]]\ntext\n\n<<p,here>> http://a.com[a]\n");
    assert_html_eq(
        &select(&html, "p:last-of-type"),
        "<p><a data-type=\"xref\" href=\"#p\">here</a> <a href=\"http://a.com\">a</a></p>",
    );
}

/// A blockquote can't hold a heading
#[test]
fn test_quote_title_is_not_a_heading() {
    let html = render_htmlbook_embedded_from_str(".A *title*\n____\nx\n____\n");
    assert_html_eq(
        &html,
        "<blockquote><div class=\"title\">A <strong>title</strong></div><p>x</p></blockquote>",
    );
}

/// A `<figure>` needs a `<figcaption>`, empty if the image has no title
#[rstest]
#[case::untitled(
    "image::a.png[Alt]\n",
    "<figure><img src=\"a.png\" alt=\"Alt\"/><figcaption></figcaption></figure>"
)]
#[case::titled(
    ".T\nimage::a.png[Alt]\n",
    "<figure><img src=\"a.png\" alt=\"Alt\"/><figcaption>T</figcaption></figure>"
)]
#[case::named_alt(
    "image::a.png[alt=Named]\n",
    "<figure><img src=\"a.png\" alt=\"Named\"/><figcaption></figcaption></figure>"
)]
#[case::roles(
    "[.big.red#i]\nimage::a.png[]\n",
    "<figure class=\"big red\" id=\"i\"><img src=\"a.png\" alt=\"a\"/><figcaption></figcaption></figure>"
)]
fn test_block_images(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

#[rstest]
#[case::positional("image:a.png[My alt]\n", "<img src=\"a.png\" alt=\"My alt\"/>")]
#[case::named("image:a.png[alt=Named]\n", "<img src=\"a.png\" alt=\"Named\"/>")]
#[case::with_size("image:a.png[Alt,20]\n", "<img src=\"a.png\" alt=\"Alt\"/>")]
#[case::escaped(
    "image:a.png[A \"b\" <c>]\n",
    "<img src=\"a.png\" alt=\"A &quot;b&quot; &lt;c&gt;\"/>"
)]
#[case::none("image:a.png[]\n", "<img src=\"a.png\" alt=\"a\"/>")]
fn test_inline_image_alt(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "img"), expected);
}

/// A verse with an attribution or a citation is wrapped in a blockquote that holds both
#[rstest]
#[case::both(
    "[verse,A <B>,C]\n____\nline\n____\n",
    "<blockquote><pre data-type=\"verse\">line</pre>\
     <p data-type=\"attribution\">A &lt;B&gt;, C</p></blockquote>"
)]
#[case::paragraph(
    "[verse,A]\nline\n",
    "<blockquote><pre data-type=\"verse\">line</pre>\
     <p data-type=\"attribution\">A</p></blockquote>"
)]
#[case::citation_only(
    "[verse,,C]\n____\nline\n____\n",
    "<blockquote><pre data-type=\"verse\">line</pre>\
     <p data-type=\"attribution\">C</p></blockquote>"
)]
#[case::titled(
    ".T\n[verse,A]\n____\nline\n____\n",
    "<div data-type=\"example\"><h5>T</h5><blockquote><pre data-type=\"verse\">line</pre>\
     <p data-type=\"attribution\">A</p></blockquote></div>"
)]
#[case::quote_with_citation_only(
    "[quote,,C]\n____\nx\n____\n",
    "<blockquote><p>x</p><p data-type=\"attribution\">C</p></blockquote>"
)]
fn test_attributions(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

#[rstest]
#[case::table(
    "[.a.b]\n|===\n|x\n|===\n",
    "<table class=\"a b\"><tr><td>x</td></tr></table>"
)]
#[case::dlist("[.a]\nT:: d\n", "<dl class=\"a\"><dt>T</dt><dd><p>d</p></dd></dl>")]
fn test_roles_on_tables_and_description_lists(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

#[test]
fn test_table_cell_paragraphs() {
    let html = render_htmlbook_embedded_from_str("[cols=\"2\"]\n|===\n|one\n\ntwo |three\n|===\n");
    assert_html_eq(
        &select(&html, "td"),
        "<td><p>one</p><p>two</p></td><td>three</td>",
    );
}

#[rstest]
#[case::title_only("= T\n\nbody\n", "<header><h1>T</h1></header>")]
#[case::authors(
    "= T\nAda Lovelace; Bo Peep\n",
    "<header><h1>T</h1><p data-type=\"author\">Ada Lovelace</p><p data-type=\"author\">Bo Peep</p></header>"
)]
#[case::subtitle(
    "= A: B: _C_ D\n",
    "<header><h1>A: B</h1><p data-type=\"subtitle\"><em>C</em> D</p></header>"
)]
#[case::formatted(
    "= A _Fancy_ Title\n",
    "<header><h1>A <em>Fancy</em> Title</h1></header>"
)]
#[case::colon_without_space("= a:b\n", "<header><h1>a:b</h1></header>")]
#[case::footnote(
    "= T footnote:[n]\n",
    "<header><h1>T <span data-type=\"footnote\">n</span></h1></header>"
)]
fn test_article_header(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_from_str(adoc);
    assert_html_eq(&select(&html, "header"), expected);
}

#[test]
fn test_book_title_page() {
    let html = render_htmlbook_from_str("= T: S\nAda\n:doctype: book\n\n== C\n");
    assert_html_eq(
        &select(&html, "body > section:first-child"),
        "<section data-type=\"titlepage\"><h1>T</h1><p data-type=\"subtitle\">S</p><p data-type=\"author\">Ada</p></section>",
    );
}

#[test]
fn test_authors_in_the_head() {
    let html = render_htmlbook_from_str("= T\nAda \"A\" Lovelace; Bo Peep\n");
    assert!(
        html.contains("<meta name=\"author\" content=\"Ada &quot;A&quot; Lovelace, Bo Peep\"/>"),
        "{html}"
    );
}

#[test]
fn test_no_header_without_a_title() {
    let html = render_htmlbook_from_str("body\n");
    assert_html_eq(&select(&html, "header, section"), "");
}

/// Each section's `data-type` and heading, indented by how deeply it's nested
fn section_outline(adoc: &str) -> String {
    let html = render_htmlbook_embedded_from_str(adoc);
    let tags = regex::Regex::new(
        r#"(?s)<(?:section|div) data-type="([\w-]+)"[^>]*>\s*<(h\d)>(.*?)</h\d>|</(?:section|div)>"#,
    )
    .unwrap();
    let mut depth = 0usize;
    let mut outline = String::new();
    for found in tags.captures_iter(&html) {
        match found.get(1) {
            Some(data_type) => {
                outline += &format!(
                    "{}{} {} {}\n",
                    "  ".repeat(depth),
                    data_type.as_str(),
                    &found[2],
                    &found[3]
                );
                depth += 1;
            }
            None => depth = depth.saturating_sub(1),
        }
    }
    outline
}

#[rstest]
#[case::article(
    "== A\n\n=== B\n\n==== C\n",
    "sect1 h1 A\n  sect2 h2 B\n    sect3 h3 C\n"
)]
#[case::skipped_level("== A\n\n==== C\n", "sect1 h1 A\n  sect2 h2 C\n")]
#[case::article_special("[appendix]\n== A\n\n=== B\n", "appendix h1 A\n  sect1 h1 B\n")]
#[case::book(
    "= T\n:doctype: book\n\n[preface]\n== P\n\n= One\n\n== C\n\n=== S\n\n[appendix]\n== A\n",
    "preface h1 P\npart h1 One\n  chapter h1 C\n    sect1 h1 S\n  appendix h1 A\n"
)]
#[case::book_special_part(
    "= T\n:doctype: book\n\n= One\n\n== C\n\n[colophon]\n= Z\n",
    "part h1 One\n  chapter h1 C\ncolophon h1 Z\n"
)]
#[case::style_below_a_component(
    "= T\n:doctype: book\n\n== C\n\n[bibliography]\n=== B\n",
    "chapter h1 C\n  sect1 h1 B\n"
)]
fn test_section_types(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(section_outline(adoc), expected);
}

#[rstest]
#[case::article("= T\n\nx\n", "data-type=\"article\"")]
#[case::book("= T\n:doctype: book\n\n== C\n", "data-type=\"book\"")]
fn test_body_data_type(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_from_str(adoc);
    assert!(html.contains(&format!("<body {expected}>")), "{html}");
}

#[test]
fn test_book_front_matter() {
    let html = render_htmlbook_from_str(
        "= T\n:doctype: book\n\n[.front-cover]\nimage::a.png[A]\n\nEarly.\n\n[.inside-front-cover]\n--\nIn.\n--\n\n== C\n",
    );
    assert_html_eq(
        &select(&html, "body > :not(section[data-type=chapter])"),
        "<figure data-type=\"cover\" class=\"front-cover\"><img src=\"a.png\" alt=\"A\"></figure>\
         <div class=\"inside-front-cover\"><p>In.</p></div>\
         <section data-type=\"titlepage\"><h1>T</h1><p>Early.</p></section>",
    );
}

#[rstest]
#[case::default("= T\n\nx\n", "en")]
#[case::set("= T\n:lang: de\n\nx\n", "de")]
#[case::no_title(":lang: fr\n\nx\n", "fr")]
fn test_language(#[case] adoc: &str, #[case] lang: &str) {
    let html = render_htmlbook_from_str(adoc);
    assert!(
        html.contains(&format!(
            "<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"{lang}\">"
        )),
        "{html}"
    );
}

#[rstest]
#[case::from_file_name("image::img/my-pic.png[]\n", "alt=\"my pic\"")]
#[case::inline_from_file_name("a image:my_pic.png[] b\n", "alt=\"my pic\"")]
#[case::empty("image::a.png[alt=\"\"]\n", "alt=\"\"")]
#[case::inline_empty("a image:a.png[alt=\"\"] b\n", "alt=\"\"")]
#[case::given("image::a.png[A]\n", "alt=\"A\"")]
fn test_image_alt(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// XML knows only its own named character references
#[test]
fn test_named_character_references() {
    let html = render_htmlbook_embedded_from_str(
        "a &mdash;&nbsp;&hellip; &amp; &lt; &nosuchthing; &#8217;\n\n++++\n<p>&copy;</p>\n++++\n",
    );
    assert!(
        html.contains("a \u{2014}\u{a0}\u{2026} &amp; &lt; &amp;nosuchthing; &#8217;"),
        "{html}"
    );
    assert!(html.contains("<p>\u{a9}</p>"), "{html}");
}

#[test]
fn test_sidebar_title() {
    let html = render_htmlbook_embedded_from_str(".T\n****\nx\n****\n");
    assert_html_eq(&select(&html, "h1"), "<h1>T</h1>");
}

/// A `<th>` can't hold paragraphs
#[test]
fn test_header_cell_paragraphs() {
    let html = render_htmlbook_embedded_from_str("[%header]\n|===\n|a\n\nb\n|===\n");
    assert!(!select(&html, "th").contains("<p>"), "{html}");
}

#[test]
fn test_terms_without_a_description_at_the_end() {
    let html = render_htmlbook_embedded_from_str("a::\nb::\n");
    assert_html_eq(&html, "<dl><dt>a</dt><dt>b</dt><dd></dd></dl>");
}

#[test]
fn test_epigraph() {
    let html = render_htmlbook_embedded_from_str("[epigraph]\n____\nx\n____\n");
    assert_html_eq(
        &html,
        "<blockquote data-type=\"epigraph\"><p>x</p></blockquote>",
    );
}

/// Any quote block's second and third attributes say who it's by, whatever its style (#52)
#[rstest]
#[case::epigraph("epigraph, A, B", "data-type=\"epigraph\"", "A, B")]
#[case::author_only("epigraph, A", "data-type=\"epigraph\"", "A")]
#[case::source_only("epigraph,,B", "data-type=\"epigraph\"", "B")]
#[case::role(".epigraph, A, B", "class=\"epigraph\"", "A, B")]
#[case::no_style(", A, B", "", "A, B")]
#[case::named(
    "epigraph, attribution=A, citation=B",
    "data-type=\"epigraph\"",
    "A, B"
)]
fn test_quote_credits(#[case] attributes: &str, #[case] tag: &str, #[case] credits: &str) {
    let html = render_htmlbook_embedded_from_str(&format!("[{attributes}]\n____\nx\n____\n"));
    assert_html_eq(
        &html,
        &format!(
            "<blockquote {tag}><p>x</p><p data-type=\"attribution\">{credits}</p></blockquote>"
        ),
    );
}

#[test]
fn test_a_file_included_twice_has_unique_ids() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("c.adoc"), "== Chapter\n\nx\n").unwrap();
    let main = dir.path().join("main.adoc");
    std::fs::write(&main, "include::c.adoc[]\n\ninclude::c.adoc[]\n").unwrap();
    let graph = Parser::new(main)
        .parse(Scanner::new(
            &std::fs::read_to_string(dir.path().join("main.adoc")).unwrap(),
        ))
        .unwrap();
    let html = render_htmlbook_embedded(&graph).unwrap();
    assert!(html.contains("id=\"_chapter\""), "{html}");
    assert!(html.contains("id=\"_chapter_2\""), "{html}");
}

/// `:notitle:` leaves the title, and what goes with it, out of the body
#[rstest]
#[case::article("= T\nAnn\n:notitle:\n\ntext\n")]
#[case::book("= T\nAnn\n:notitle:\n:doctype: book\n\n== C\n")]
fn test_notitle(#[case] adoc: &str) {
    let html = render_htmlbook_from_str(adoc);
    assert_html_eq(&select(&html, "header, section[data-type=titlepage]"), "");
    assert!(html.contains("<title>T</title>"), "{html}");
}

/// In scripts, styles, CDATA and comments, `&name;` is not a character reference
#[rstest]
#[case::script("<script>a&&b;</script>")]
#[case::style("<style>.a::after { content: \"&copy;\" }</style>")]
#[case::cdata("<![CDATA[ &copy; ]]>")]
#[case::comment("<!-- &copy; -->")]
fn test_references_left_as_written(#[case] passthrough: &str) {
    let html = render_htmlbook_embedded_from_str(&format!("++++\n{passthrough}\n++++\n"));
    assert!(html.contains(passthrough), "{html}");
}

/// A reference to a markup character must not become markup
#[test]
fn test_references_to_markup_characters() {
    let html = render_htmlbook_embedded_from_str("&LT;b&GT; &AMP; &QUOT; &nvlt;\n");
    assert!(
        html.contains("&lt;b&gt; &amp; &quot; &lt;\u{20d2}"),
        "{html}"
    );
}

/// The document's language is the header's
#[test]
fn test_language_changed_in_the_body() {
    let html = render_htmlbook_from_str("= T\n\n:lang: fr\n\nx\n");
    assert!(html.contains("lang=\"en\""), "{html}");
}

#[test]
fn test_empty_positional_alt_is_kept() {
    let html = render_htmlbook_embedded_from_str("image::a.png[\"\",100]\n");
    assert!(html.contains("alt=\"\""), "{html}");
}

const TOC_BOOK: &str = "\
= T
:doctype: book
:toc:

Text.

= Part

== One & _two_ footnote:[A note.]

=== Deep

==== Too deep

[appendix]
= Extra https://example.com[link]
";

/// The contents come after a book's title page, and before all else
#[test]
fn test_toc() {
    let html = render_htmlbook_from_str(TOC_BOOK);
    assert_html_eq(
        &select(&html, "[data-type=titlepage] + nav"),
        r##"<nav data-type="toc"><h1>Table of Contents</h1><ol>
        <li><a href="#_part">Part</a><ol><li><a href="#_one_two">One &amp; <em>two</em></a><ol>
        <li><a href="#_deep">Deep</a></li></ol></li></ol></li>
        <li><a href="#_extra_link">Extra link</a></li></ol></nav>"##,
    );
}

#[rstest]
#[case::article(":toc:", "header + nav + p")]
#[case::preamble(":toc: preamble", "p + nav + section")]
#[case::book_preamble(
    ":doctype: book\n:toc: preamble",
    "[data-type=titlepage] + nav + section"
)]
#[case::macro_ahead_of_chapters(
    ":doctype: book\n:toc: macro\n\ntoc::[]",
    "[data-type=titlepage] + nav + section"
)]
fn test_toc_placement(#[case] header: &str, #[case] selector: &str) {
    let html = render_htmlbook_from_str(&format!("= T\n{header}\n\nText.\n\n== One\n"));
    assert!(!select(&html, selector).is_empty(), "{html}");
    assert_eq!(html.matches("<nav").count(), 1, "{html}");
}

#[test]
fn test_toc_macro() {
    let html = render_htmlbook_embedded_from_str(
        "= T\n:toc: macro\n\n.Here\n[#x.y]\ntoc::[levels=1]\n\n== One\n\n=== Two\n",
    );
    assert_html_eq(
        &select(&html, "nav"),
        r##"<nav data-type="toc" id="x" class="y"><h1>Here</h1><ol>
        <li><a href="#_one">One</a></li></ol></nav>"##,
    );
}

/// Section numbers, like appendixes' letters, are left to HTMLBook's stylesheets
#[test]
fn test_section_numbers_are_the_stylesheets() {
    let html = render_htmlbook_embedded_from_str(":sectnums:\n\n== One\n");
    assert_html_eq(&select(&html, "h1"), "<h1>One</h1>");
}

/// Inline text can have an ID
#[test]
fn test_inline_ids() {
    let html = render_htmlbook_embedded_from_str("[#a]*b* [.r#c]#d# <<a>>\n");
    assert_html_eq(
        &select(&html, "p"),
        r##"<p><strong id="a">b</strong> <span class="r" id="c">d</span> <a data-type="xref" href="#a">#a</a></p>"##,
    );
}

/// Anchors in text are kept, and one that ends a title is the section's ID
#[test]
fn test_inline_anchors() {
    let html = render_htmlbook_embedded_from_str("== A [[x]]\n\nb [[y,Text]]c <<x>> <<y>>\n");
    assert_html_eq(
        &select(&html, "section"),
        r##"<section data-type="sect1" id="x"><h1>A</h1><p>b <a id="y"></a>c
        <a data-type="xref" href="#x">A</a> <a data-type="xref" href="#y">Text</a></p></section>"##,
    );
}

/// A link's attributes are HTML attributes, not part of its text
#[test]
fn test_link_attributes() {
    let html = render_htmlbook_embedded_from_str(
        "https://a.com[*T*^] https://a.com[T,role=\"r s\",id=x,title=\"a \\\"b\\\"\",opts=nofollow]\n",
    );
    assert_html_eq(
        &select(&html, "a"),
        r#"<a href="https://a.com" target="_blank" rel="noopener"><strong>T</strong></a>
        <a class="r s" id="x" href="https://a.com" title="a &quot;b&quot;" rel="nofollow">T</a>"#,
    );
}

/// An image with a `link=` is in a link, which HTMLBook's schema only allows in a figure inside
/// something else
#[test]
fn test_image_links() {
    let html = render_htmlbook_embedded_from_str(
        "image::a.png[A,link=b.html,window=_blank]\n\nc image:a.png[A,link=b.html] d\n",
    );
    assert_html_eq(
        &select(&html, "figure"),
        r#"<figure><div><a href="b.html" target="_blank" rel="noopener"><img src="a.png" alt="A"/></a></div>
        <figcaption></figcaption></figure>"#,
    );
    assert_html_eq(
        &select(&html, "p"),
        r#"<p>c <a href="b.html"><img src="a.png" alt="A"/></a> d</p>"#,
    );
}

/// A `mailto:` macro can have a subject and a message, which are part of its address. (Asciidoctor
/// writes their spaces as `+`, which mail programs show.) An address in a link's text isn't a
/// link of its own
#[test]
fn test_email() {
    let html = render_htmlbook_embedded_from_str(
        "mailto:me@example.com[Me,\"Hi, S&T\",A message] mailto:me@example.com?cc=a@b.co[Me,Hi]\n\
         https://a.com[write to me@example.com now]\n",
    );
    assert_html_eq(
        &select(&html, "p"),
        r#"<p><a href="mailto:me@example.com?subject=Hi%2C%20S%26T&amp;body=A%20message">Me</a>
        <a href="mailto:me@example.com?cc=a@b.co&amp;subject=Hi">Me</a>
        <a href="https://a.com">write to me@example.com now</a></p>"#,
    );
}

/// A style makes an open block or a paragraph another kind of block
#[rstest]
#[case::sidebar(
    ".T\n[sidebar]\n--\na\n--\n",
    "<aside data-type=\"sidebar\"><h1>T</h1><p>a</p></aside>"
)]
#[case::sidebar_paragraph("[sidebar]\na\n", "<aside data-type=\"sidebar\"><p>a</p></aside>")]
#[case::example("[example]\na\n", "<div data-type=\"example\"><p>a</p></div>")]
#[case::quote(
    "[quote,A]\n--\na\n--\n",
    "<blockquote><p>a</p><p data-type=\"attribution\">A</p></blockquote>"
)]
#[case::abstract_block("[abstract]\n--\na\n--\n", "<div class=\"abstract\"><p>a</p></div>")]
#[case::abstract_paragraph("[abstract]\na\n", "<div class=\"abstract\"><p>a</p></div>")]
#[case::admonition("[NOTE]\n--\na\n--\n", "<div data-type=\"note\"><p>a</p></div>")]
fn test_styled_blocks(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

/// An ordered list has its attributes' numbering; how `..` is numbered is up to the stylesheet
#[rstest]
#[case::plain(". a\n", "<ol><li><p>a</p></li></ol>")]
#[case::marker(".. a\n", "<ol><li><p>a</p></li></ol>")]
#[case::style("[loweralpha]\n. a\n", "<ol type=\"a\"><li><p>a</p></li></ol>")]
#[case::start("[start=4]\n. a\n", "<ol start=\"4\"><li><p>a</p></li></ol>")]
#[case::bad_start("[start=x]\n. a\n", "<ol><li><p>a</p></li></ol>")]
#[case::reversed(
    "[%reversed]\n. a\n",
    "<ol reversed=\"reversed\"><li><p>a</p></li></ol>"
)]
fn test_list_numbering(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

#[test]
fn test_checklist() {
    assert_html_eq(
        &render_htmlbook_embedded_from_str("[.r]\n* [x] a\n* [ ] b\n* c\n"),
        "<ul class=\"checklist r\"><li><p>&#10003; a</p></li><li><p>&#10063; b</p></li>\
         <li><p>c</p></li></ul>",
    );
}

/// A callout list keeps its class when it has roles of its own
#[test]
fn test_callout_list_with_a_role() {
    let html = render_htmlbook_embedded_from_str("----\na <1>\n----\n[.r]\n<1> x\n");
    assert_html_eq(
        &select(&html, "ol"),
        "<ol class=\"colist r\"><li><p>x</p></li></ol>",
    );
}

#[rstest]
#[case::footer(
    "[%footer]\n|===\n|a\n|b\n|===\n",
    "<table><tbody><tr><td>a</td></tr></tbody><tfoot><tr><td>b</td></tr></tfoot></table>"
)]
#[case::header_and_footer(
    "[%header%footer]\n|===\n|a\n|b\n|===\n",
    "<table><thead><tr><th>a</th></tr></thead><tfoot><tr><td>b</td></tr></tfoot></table>"
)]
fn test_table_footer(#[case] adoc: &str, #[case] expected: &str) {
    assert_html_eq(&render_htmlbook_embedded_from_str(adoc), expected);
}

/// Only a table whose `cols` has widths says how wide its columns are
#[rstest]
#[case::widths(
    "[cols=\"3,1\"]\n|===\n|a |b\n|===\n",
    "<colgroup><col style=\"width: 75%\"/><col style=\"width: 25%\"/></colgroup>"
)]
#[case::automatic(
    "[cols=\"~,25%\"]\n|===\n|a |b\n|===\n",
    "<colgroup><col/><col style=\"width: 25%\"/></colgroup>"
)]
#[case::even("[cols=\"2*\"]\n|===\n|a |b\n|===\n", "")]
#[case::autowidth("[%autowidth,cols=\"3,1\"]\n|===\n|a |b\n|===\n", "")]
fn test_table_column_widths(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "colgroup"), expected);
}

#[test]
fn test_table_spans() {
    assert_html_eq(
        &render_htmlbook_embedded_from_str("|===\n2+|a .2+|b\n2*|c\n|===\n"),
        "<table><tr><td colspan=\"2\">a </td><td rowspan=\"2\">b</td></tr>\
         <tr><td>c</td><td>c</td></tr></table>",
    );
}

#[rstest]
#[case::alignment(
    "|===\n^.>|a\n|===\n",
    "<td style=\"text-align: center; vertical-align: bottom\">a</td>"
)]
#[case::header("|===\nh|a\n|===\n", "<th>a</th>")]
#[case::strong("|===\ns|a\n|===\n", "<td><strong>a</strong></td>")]
#[case::column(
    "[cols=\">e\"]\n|===\n|a\n|===\n",
    "<td style=\"text-align: right\"><em>a</em></td>"
)]
fn test_table_cell_styles(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "td, th"), expected);
}

#[test]
fn test_table_cells_with_blocks() {
    let html = render_htmlbook_embedded_from_str("|===\na|* x\n\ny\nl|  z *z*\n  zz\n|===\n");
    assert_html_eq(
        &select(&html, "td"),
        "<td><ul><li><p>x</p></li></ul><p>y</p></td><td><pre>  z *z*\n  zz</pre></td>",
    );
}

/// Highlighted text is a `<mark>`; with a role or an ID, `#text#` is only the text they are on
#[rstest]
#[case::highlighted("a #b# c", "<p>a <mark>b</mark> c</p>")]
#[case::unconstrained("a##b##c", "<p>a<mark>b</mark>c</p>")]
#[case::role("[.x]#b#", "<p><span class=\"x\">b</span></p>")]
#[case::id("[#x]#b#", "<p><span id=\"x\">b</span></p>")]
fn test_highlighted_text(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_htmlbook_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "p"), expected);
}
