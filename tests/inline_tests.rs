pub mod common;
use std::fs;

use common::html::{assert_html_eq, select};
use common::{
    assert_parsed_doc_matches_expected_asg, assert_parsed_doc_matches_expected_asg_from_str,
    parsed_asg, parsed_text, render_asciidoctor_embedded_from_str,
};
use rstest::rstest;

#[rstest]
#[case::emphasis("_", "emphasis")]
#[case::strong("*", "strong")]
#[case::code("`", "code")]
#[case::mark("#", "mark")]
fn test_spans_single_word(#[case] markup_char: &str, #[case] variant: &str) {
    let adoc_str = fs::read_to_string("tests/data/inlines/span-single-word.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("0", markup_char);
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-single-word.json")
        .expect("Unable to read asg json test template")
        .replace("VARIANT", variant);
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::emphasis("_", "emphasis")]
#[case::strong("*", "strong")]
#[case::code("`", "code")]
#[case::mark("#", "mark")]
fn test_spans_with_chars_between(#[case] markup_char: &str, #[case] variant: &str) {
    let adoc_str = fs::read_to_string("tests/data/inlines/span-chars-between.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("0", markup_char);
    let mut asg_json_str = fs::read_to_string("tests/data/inlines/span-chars-between.json")
        .expect("Unable to read asg json test template")
        .replace("VARIANT", variant);
    // an apostrophe in code stays as written (see the `literals-straight-squo` fixture)
    if variant == "code" {
        asg_json_str = asg_json_str.replace("&#8217;", "'");
    }
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[test]
fn test_spans_inside_spans() {
    let adoc_str = fs::read_to_string("tests/data/inlines/span-inside-spans.adoc")
        .expect("Unable to read asciidoc test template");
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-inside-spans.json")
        .expect("Unable to read asg json test template");
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[test]
fn test_spans_inside_spans_mixed() {
    let adoc_str = fs::read_to_string("tests/data/inlines/span-inside-spans-mixed.adoc")
        .expect("Unable to read asciidoc test template");
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-inside-spans-mixed.json")
        .expect("Unable to read asg json test template");
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::emphasis("_")]
#[case::strong("*")]
#[case::code("`")]
#[case::mark("#")]
fn test_spans_dangling_at_front(#[case] markup_char: &str) {
    let adoc_str = String::from("0cat").replace("0", markup_char);
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-dangling.json")
        .expect("Unable to read asg json test template")
        .replace("TEXT", &adoc_str);
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::emphasis("_")]
#[case::strong("*")]
#[case::code("`")]
#[case::mark("#")]
fn test_spans_dangling_at_end(#[case] markup_char: &str) {
    let adoc_str = String::from("cat0").replace("0", markup_char);
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-dangling.json")
        .expect("Unable to read asg json test template")
        .replace("TEXT", &adoc_str);
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::emphasis("_", "emphasis")]
#[case::strong("*", "strong")]
#[case::code("`", "code")]
#[case::mark("#", "mark")]
fn test_spans_many_words(#[case] markup_char: &str, #[case] variant: &str) {
    let adoc_str = fs::read_to_string("tests/data/inlines/span-many-words.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("0", markup_char);
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-many-words.json")
        .expect("Unable to read asg json test template")
        .replace("VARIANT", variant);
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

#[rstest]
#[case::emphasis("_", "emphasis")]
#[case::strong("*", "strong")]
#[case::code("`", "code")]
#[case::mark("#", "mark")]
fn test_spans_across_newlines(#[case] markup_char: &str, #[case] variant: &str) {
    let adoc_str = fs::read_to_string("tests/data/inlines/span-across-newline.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("0", markup_char);
    let asg_json_str = fs::read_to_string("tests/data/inlines/span-across-newline.json")
        .expect("Unable to read asg json test template")
        .replace("VARIANT", variant);
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

/// A span that closes at the end of a line must not swallow a span that opens at the start of
/// the next line
#[rstest]
#[case::emphasis("_", "emphasis")]
#[case::strong("*", "strong")]
#[case::code("`", "code")]
#[case::mark("#", "mark")]
fn test_spans_adjacent_across_newline(#[case] markup_char: &str, #[case] variant: &str) {
    let adoc_str = fs::read_to_string("tests/data/inlines/spans-adjacent-across-newline.adoc")
        .expect("Unable to read asciidoc test template")
        .replace("0", markup_char);
    let asg_json_str = fs::read_to_string("tests/data/inlines/spans-adjacent-across-newline.json")
        .expect("Unable to read asg json test template")
        .replace("VARIANT", variant);
    assert_parsed_doc_matches_expected_asg_from_str(&adoc_str, &asg_json_str)
}

/// Like Asciidoctor, a newline that precedes a span nested in an open span is text in the
/// enclosing span, not the start of the nested span
#[rstest]
#[case::after_closed_span("inlines/nested-span-after-newline-closed-span")]
#[case::after_text("inlines/nested-span-after-newline-text")]
fn test_nested_span_after_newline(#[case] fn_pattern: &str) {
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_spans_in_doc_title() {
    let fn_pattern = "inlines/document-header";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_links() {
    let fn_pattern = "inlines/links";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_footnotes() {
    let fn_pattern = "inlines/footnote";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Attribute refs are replaced as a part of a pre-processing step
fn test_attribute_ref_replacment() {
    let fn_pattern = "inlines/attribute-ref";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
/// Attribute refs are replaced as a part of a pre-processing step
fn test_xref() {
    let fn_pattern = "inlines/cross-ref";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// Single words appear as such
#[test]
fn test_single_word() {
    let fn_pattern = "inlines/single-word";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// Inline classes can be applied
#[test]
fn test_inline_class() {
    let fn_pattern = "inlines/inline-class";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// Single words appear as such
#[test]
fn test_super_and_sub() {
    let fn_pattern = "inlines/super-subscript";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// charref entities are processed by themselves
#[test]
fn test_charref() {
    let fn_pattern = "inlines/charrefs";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// Inline images
#[test]
fn test_image_no_attributes() {
    let fn_pattern = "inlines/image";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_typographer_quotes() {
    let fn_pattern = "inlines/quote_replacements";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

#[test]
fn test_inline_markup_edge_cases() {
    let fn_pattern = "inlines/inline_markup_edge_cases";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
}

/// Markup that is never closed (or never finished) is just text; it must not stop the parser
#[rstest]
#[case::lone_markers("*_\n", "*_")]
#[case::unclosed_span_before_span("A *_x_ and unclosed\n", "A *x and unclosed")]
#[case::unclosed_span_inside_span("A *b _c\n", "A *b _c")]
#[case::unclosed_xref("see <<oops\n", "see <<oops")]
#[case::unclosed_xref_at_end_of_file("see <<oops", "see <<oops")]
#[case::xref_with_one_bracket("see <<x>\n", "see <<x>")]
#[case::unclosed_anchor("[[abc\npara\n", "[[abc\npara")]
fn test_unfinished_markup_is_text(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// With the `icons` attribute, the comment markup ahead of a callout (`// <1>`) is dropped, as in
/// Asciidoctor, and the code and the callout's note are kept
#[test]
fn test_code_callouts_with_icons_attribute() {
    let text = parsed_text(":icons: true\n\n[source,c]\n----\nint x; // <1>\n----\n<1> A note\n");
    assert!(text.contains("int x;"), "{text}");
    assert!(text.contains("A note"), "{text}");
    assert!(!text.contains("//"), "{text}");
}

/// An include directive that never closes is just text; in particular, it must not make the scanner
/// run forever (the parse happens on its own thread so that a hang fails the test, not the run)
#[rstest]
#[case::tag_at_end_of_file("include::x.xml[tag=a", "include::x.xml[tag=a")]
#[case::lines_at_end_of_file("include::x.xml[lines=1", "include::x.xml[lines=1")]
#[case::no_attribute_value("include::included.xml[tag=", "include::included.xml[tag=")]
#[case::unclosed_on_its_line(
    "include::x.xml[tag=a\nnext line\n",
    "include::x.xml[tag=a\nnext line"
)]
fn test_unclosed_include_is_text(#[case] adoc: &str, #[case] expected: &str) {
    let (sender, receiver) = std::sync::mpsc::channel();
    let source = adoc.to_string();
    std::thread::spawn(move || {
        let _ = sender.send(parsed_text(&source));
    });
    let text = receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("Parsing did not finish: the scanner is stuck");
    assert_eq!(text, expected);
}

/// A footnote ends at its own `]`, and a footnote that has ended takes nothing after it
#[rstest]
#[case::stray_bracket(
    "A footnote:[plain] here and a stray ] there.\n",
    "</sup> here and a stray ] there.</p>"
)]
#[case::span_after(
    "A footnote:[x] and *b* end.\n",
    "</sup> and <strong>b</strong> end.</p>"
)]
fn test_footnote_ends_at_its_bracket(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// The `link:` macro, with a URL or a relative target
#[rstest]
#[case::url(
    "See link:http://x.com[the site] now.\n",
    "<p>See <a href=\"http://x.com\">the site</a> now.</p>"
)]
#[case::relative(
    "See link:other.html[other] now.\n",
    "<p>See <a href=\"other.html\">other</a> now.</p>"
)]
#[case::in_footnote("footnote:[see link:x.html[y]] after\n", "</sup> after</p>")]
#[case::bare_url_then_bracket(
    "see http://y.com[ x\n",
    "<p>see <a href=\"http://y.com\" class=\"bare\">http://y.com</a>[ x</p>"
)]
#[case::formatted_text_with_url(
    "link:x.html[*x http://q.com y*]\n",
    "<a href=\"x.html\"><strong>x <a href=\"http://q.com\" class=\"bare\">http://q.com</a> y</strong></a>"
)]
fn test_link_macro(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// Markup that is never closed is text, at the end of a paragraph as at the end of the document
#[rstest]
#[case::emphasis_before_block("a _unclosed text\n\nb\n", "a _unclosed text")]
#[case::strong_before_block("a *unclosed text\n\nb\n", "a *unclosed text")]
#[case::plus_plus("C++ uses a::b\n", "C++ uses a::b")]
#[case::single_plus("1 + 1 and a+b\n", "1 + 1 and a+b")]
fn test_unclosed_markup_is_text(#[case] adoc: &str, #[case] expected: &str) {
    assert!(
        parsed_text(adoc).starts_with(expected),
        "{}",
        parsed_text(adoc)
    );
}

/// Like Asciidoctor, an apostrophe between letters is a typographic one, in a span or not
#[rstest]
#[case::plain("don't stop\n", "don&#8217;t stop")]
#[case::emphasis("_don't stop_\n", "<em>don&#8217;t stop</em>")]
#[case::strong("*it's here*\n", "<strong>it&#8217;s here</strong>")]
#[case::twice("rock'n'roll\n", "rock&#8217;n&#8217;roll")]
#[case::quotes_untouched("say 'hi' now\n", "say 'hi' now")]
fn test_apostrophes(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// Windows line endings are line endings
#[test]
fn test_crlf_line_endings() {
    assert_eq!(
        parsed_text("line one\r\nline two\r\n"),
        "line one\nline two"
    );
}

/// As in Asciidoctor, a constrained mark after a space, or before a letter or digit, doesn't
/// close a span, and a span left open inside one that closes is text
#[rstest]
#[case::strong("*a b *c", "*a b *c")]
#[case::emphasis("_a b _c", "_a b _c")]
#[case::monospace("`a b `c", "`a b `c")]
#[case::mark("#a b #c", "#a b #c")]
#[case::closed_later("*a *b* c", "<strong>a *b</strong> c")]
#[case::open_inside_strong("mix *a _b* c", "mix <strong>a _b</strong> c")]
#[case::open_inside_emphasis("mix _a *b_ c", "mix <em>a *b</em> c")]
#[case::open_inside_unconstrained("**a _b** c", "<strong>a _b</strong> c")]
#[case::two_spans("*a* and _b_", "<strong>a</strong> and <em>b</em>")]
#[case::before_non_ascii_letter("*a *é* b", "<strong>a *é</strong> b")]
fn test_spans_that_do_not_close(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    common::html::assert_html_eq(
        &common::html::select(&html, "p"),
        &format!("<p>{expected}</p>"),
    );
}

/// A run of marks that never close is text, however long (it overflowed the stack), and quickly
#[test]
fn test_many_unclosed_marks() {
    let adoc = format!("a{}\n", " *x".repeat(20_000));
    let asg = common::parsed_asg_with_timeout(&adoc);
    let inlines = &asg["blocks"][0]["inlines"];
    assert_eq!(inlines.as_array().map(Vec::len), Some(1), "one literal");
}

/// A mark closes the span of its kind however deeply the spans in it are nested, and a mark
/// that can't close one is text when a span of its kind is already open
#[rstest]
#[case::three_deep(
    "*a _b `c` d_ e* f",
    "<strong>a <em>b <code>c</code> d</em> e</strong> f"
)]
#[case::three_deep_unconstrained(
    "**a _b `c` d_ e** f",
    "<strong>a <em>b <code>c</code> d</em> e</strong> f"
)]
#[case::same_kind_again("_a *b _c* d_", "<em>a <strong>b _c</strong> d</em>")]
#[case::file_globs("Files *.txt, *.md and *.rs", "Files *.txt, *.md and *.rs")]
fn test_nested_spans(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    common::html::assert_html_eq(
        &common::html::select(&html, "p"),
        &format!("<p>{expected}</p>"),
    );
}

/// `...` is an ellipsis wherever it is in the text, followed by a zero-width space, as in
/// Asciidoctor
#[rstest]
#[case::inside_a_word("a...b", "a&#8230;&#8203;b")]
#[case::between_words("a ... b", "a &#8230;&#8203; b")]
#[case::after_a_word("Wait... what", "Wait&#8230;&#8203; what")]
#[case::ending_a_line("a...\nb", "a&#8230;&#8203;\nb")]
#[case::starting_a_line("...and", "&#8230;&#8203;and")]
#[case::four_dots("a.... b", "a&#8230;&#8203;. b")]
#[case::after_formatting("*x* c... d", "x c&#8230;&#8203; d")]
#[case::in_formatting("_a..._", "a&#8230;&#8203;")]
#[case::before_a_quote("a...\"", "a&#8230;&#8203;\"")]
#[case::two_dots("a.. b", "a.. b")]
#[case::escaped("a\\... b", "a... b")]
#[case::in_a_listing("----\na...b\n----\n", "a...b")]
fn test_ellipsis(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// A reference's text can run over lines, but not out of what it is in
#[rstest]
#[case::text("a <<x,b\nc>> d", "a b\nc d")]
#[case::text_on_the_next_line("a <<x,\nb>> d", "a b d")]
#[case::another_paragraph("a <<x,b\n\nc>> d", "a <<x,bc>> d")]
#[case::list_item("* a <<x,b\n* c>> d", "a <<x,bc>> d")]
#[case::listing("----\na <<x,b\nc>> d\n----", "a <<x,b\nc>> d")]
fn test_references_over_lines(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// A heading is only one line
#[rstest]
#[case::shorthand("== A <<x,b\nc>> d", "A &lt;&lt;x,b</h2>")]
#[case::xref_macro("== A xref:x[b\nc] d", "A xref:x[b</h2>")]
fn test_unclosed_reference_in_a_heading(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

#[test]
fn test_columns_of_a_reference_over_lines() {
    let json = common::parsed_asg("a <<x,\nb *c*>> d");
    let inlines = &json["blocks"][0]["inlines"];
    let columns = |location: &serde_json::Value| {
        let at = |i: usize| [location[i]["line"].as_u64(), location[i]["col"].as_u64()];
        [at(0), at(1)].map(|place| place.map(Option::unwrap_or_default))
    };
    assert_eq!(columns(&inlines[1]["location"]), [[1, 3], [2, 7]]);
    assert_eq!(
        columns(&inlines[1]["inlines"][1]["location"]),
        [[2, 3], [2, 5]]
    );
    assert_eq!(columns(&inlines[2]["location"]), [[2, 8], [2, 9]]);
}

/// Unlike in Asciidoctor, a title is found whatever is replaced or formatted in it, and over lines
#[rstest]
#[case::apostrophe("It's a title", "<<It's a title>>", "_its_a_title")]
#[case::symbols("A -- B...", "<<A -- B...>>", "_a_b")]
#[case::without_the_formatting("A *bold* title", "<<A bold title>>", "_a_bold_title")]
#[case::code("`code` here", "<<`code` here>>", "_code_here")]
#[case::over_lines("Section title", "<<Section\ntitle>>", "_section_title")]
#[case::text_over_lines("Section title", "<<Section\ntitle,the\ntext>>", "_section_title")]
#[case::hash("C# and F#", "<<C# and F#>>", "_c_and_f")]
#[case::macro_with_a_period("Version 1.0 notes", "xref:Version 1.0 notes[]", "_version_1_0_notes")]
#[case::another_case("Section title", "<<section title>>", "section title")]
#[case::one_word_in_lowercase("title", "<<title>>", "title")]
fn test_reference_by_title(#[case] title: &str, #[case] reference: &str, #[case] id: &str) {
    let html = render_asciidoctor_embedded_from_str(&format!("{reference}\n\n== {title}\n"));
    assert!(html.contains(&format!(r##"<a href="#{id}">"##)), "{html}");
}

/// A reference shows the title of what it is to
#[rstest]
#[case::listing("----\na\n----")]
#[case::literal("....\na\n....")]
#[case::verse("[verse]\n____\na\n____")]
#[case::example("====\na\n====")]
fn test_reference_to_a_titled_block(#[case] block: &str) {
    let html = render_asciidoctor_embedded_from_str(&format!("[[x]]\n.A title\n{block}\n\n<<x>>"));
    assert!(html.contains(r##"<a href="#x">A title</a>"##), "{html}");
}

/// Unlike in Asciidoctor, one backslash is enough for doubled marks, and a link or a URL in angle
/// brackets is text to its end
#[rstest]
#[case::bold("\\**x** y", "**x** y")]
#[case::code("\\``x`` y", "``x`` y")]
#[case::after_doubled("**a** \\**b** c", "a **b** c")]
#[case::in_doubled("**a\\**b** c", "a\\b** c")]
#[case::passthrough("\\+++x+++ y", "+++x+++ y")]
#[case::link("\\https://example.org[T] y", "https://example.org[T] y")]
#[case::angle_brackets("\\<https://example.org> y", "<https://example.org> y")]
fn test_backslash_escapes(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// A spaced `--` is an em dash at the start or end of a line too
#[rstest]
#[case::ending_a_line("a --\nb", "a &#8212;\nb")]
#[case::starting_a_line("a\n-- b", "a\n&#8212; b")]
#[case::ending_a_paragraph("a --\n\nb", "a &#8212;b")]
#[case::ending_the_document("a --", "a &#8212;")]
#[case::before_formatting("a --\n*b*", "a &#8212;\nb")]
#[case::ending_an_item("* a --\n* b --\n", "a &#8212;b &#8212;")]
// (a section's blocks come before its title in the JSON)
#[case::ending_a_heading("== a --\n\nb", "ba &#8212;")]
#[case::three_dashes("a ---\nb", "a ---\nb")]
#[case::in_a_listing("----\na --\n----\n", "a --")]
fn test_em_dash_at_line_edges(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// A line of just `--` is still an open block's delimiter
#[test]
fn test_open_block_delimiter_is_not_an_em_dash() {
    assert_eq!(
        common::block_tree("a\n\n--\nb\n--\n"),
        "paragraph open(paragraph)"
    );
}

/// In code, apostrophes, arrows and `(C)`, `(R)` and `(TM)` stay as written
#[rstest]
#[case::arrow("`x => y`\n", "x => y")]
#[case::other_arrows("`a -> b <- c <= d`\n", "a -> b <- c <= d")]
#[case::arrows_outside_code("a -> b <- c <= d\n", "a &#8594; b &#8592; c &#8656; d")]
#[case::start("`(C) x`\n", "(C) x")]
#[case::middle("`f(C) g(R) h(TM)`\n", "f(C) g(R) h(TM)")]
#[case::unconstrained("a``f(C)``b\n", "af(C)b")]
#[case::plus("+f(C)+\n", "f(C)")]
#[case::nested("*bold `f(C) it's`*\n", "bold f(C) it's")]
#[case::second_line("`a\nf(C)`\n", "a\nf(C)")]
#[case::after_code("`a` (C)\n", "a &#169;")]
#[case::in_bold("*(C)*\n", "&#169;")]
fn test_symbols_stay_as_written_in_code(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::parsed_text(adoc), expected);
}

/// Cross references with non-ASCII IDs or text
#[rstest]
#[case::text("<<a,é>>\n", "href=\"#a\">é</a>")]
#[case::id("== Café\n\n<<_café>>\n", "href=\"#_café\">Café</a>")]
#[case::both("<<é,ü>>\n", "href=\"#é\">ü</a>")]
fn test_non_ascii_cross_references(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A bare URL doesn't take the `>` or quotation mark that closes what's around it. (Angle brackets
/// right around one aren't text)
#[rstest]
#[case::angle_brackets(
    "A <https://x.com> link.\n",
    "A <a href=\"https://x.com\" class=\"bare\">https://x.com</a> link."
)]
#[case::angle_brackets_and_period("<https://x.com>.\n", ">https://x.com</a>.")]
#[case::angle_brackets_and_parentheses(
    "(<https://x.com>)\n",
    "(<a href=\"https://x.com\" class=\"bare\">https://x.com</a>)"
)]
#[case::in_an_angle("a <b https://x.com> c\n", "https://x.com</a>&gt; c")]
#[case::quotes(
    "\"https://x.com/q\"\n",
    "\"<a href=\"https://x.com/q\" class=\"bare\">https://x.com/q</a>\""
)]
#[case::quotes_and_comma("\"https://x.com/q\", b\n", "https://x.com/q</a>\", b")]
fn test_bare_url_in_brackets_or_quotes(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A mark after a letter and before a hyphen can only close a span, even when an earlier span of
/// its kind has closed
#[rstest]
#[case::after_closed_mark(
    "Use #this# with C#-based and F#-based code.\n",
    "Use this with C#-based and F#-based code."
)]
#[case::after_closed_emphasis("An _x_ y_-z and w_-q end.\n", "An x y_-z and w_-q end.")]
#[case::inside_another_span("*a C#-based F#-based b*\n", "a C#-based F#-based b")]
#[case::plus("+a+ 5+-3 and 6+-2\n", "a 5+-3 and 6+-2")]
#[case::still_closes("_semi_-formal\n", "semi-formal")]
fn test_mark_before_hyphen_only_closes(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// What looks like an anchor, but is text or part of something else
#[rstest]
#[case::escaped("a \\[[x]] b", "a [[x]] b")]
#[case::escaped_macro("a \\anchor:x[] b", "a anchor:x[] b")]
#[case::escaped_in_a_listing("----\n\\[[x]]\n----", "\\[[x]]")]
#[case::in_a_listing("----\na [[x]]\n----", "a [[x]]")]
#[case::index("a[[0]]", "a[[0]]")]
#[case::test_command("if [[ -f x ]]", "if [[ -f x ]]")]
#[case::unclosed("a [[x] b", "a [[x] b")]
#[case::unclosed_macro("a anchor:x[ b", "a anchor:x[ b")]
#[case::passthrough("a pass:[[[x]] b", "a [[x] b")]
#[case::word("panchor: an anchor", "panchor: an anchor")]
fn test_not_an_inline_anchor(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// The IDs in a document's text aren't counted as words, and its JSON says where they are
#[test]
fn test_inline_anchor_in_the_graph() {
    let graph: asciidocr::graph::asg::Asg = "a [[the-id,Its text]]b".parse().unwrap();
    assert_eq!(graph.word_count(), 2);
    let json = serde_json::to_value(&graph).unwrap();
    let anchor = &json["blocks"][0]["inlines"][1];
    assert_eq!(anchor["name"], "ref");
    assert_eq!(anchor["variant"], "anchor");
    assert_eq!(anchor["target"], "the-id");
    assert_eq!(anchor["metadata"]["attributes"]["reftext"], "Its text");
    assert_eq!(anchor["location"][0]["col"], 3);
}

/// Links whose text looks like it has attributes or ends in `^`, where they aren't a link's
#[rstest]
#[case::in_a_listing("----\nlink:a[b^]\n----", "link:a[b^]")]
#[case::in_a_passthrough("pass:[link:a[b^]]", "link:a[b^]")]
#[case::over_a_block("link:a[b\n----\nc^]\n----", "link:a[b")]
#[case::arrow("link:a[b => c]", "b &#8658; c")]
#[case::looks_like_a_block("link:a[----^]", "----")]
#[case::looks_like_a_comment("link:a[// b^]", "// b")]
#[case::looks_like_an_include("link:a[include::b.adoc[\\]^]", "include::b.adoc[]")]
fn test_not_link_attributes(#[case] adoc: &str, #[case] expected: &str) {
    let text = parsed_text(adoc);
    assert!(text.starts_with(expected), "{text:?}");
}

/// The locations of a link that has attributes, and of its text, over more than one line
#[test]
fn test_link_with_attributes_locations() {
    let graph: asciidocr::graph::asg::Asg = "a link:b[c *d*\ne,role=r] *f*".parse().unwrap();
    let json = serde_json::to_value(&graph).unwrap();
    let inlines = &json["blocks"][0]["inlines"];
    let place = |inline: &serde_json::Value| {
        let at = |end: usize| {
            let place = &inline["location"][end];
            (
                place["line"].as_u64().unwrap(),
                place["col"].as_u64().unwrap(),
            )
        };
        (at(0), at(1))
    };
    let link = &inlines[1];
    assert_eq!(link["metadata"]["roles"][0], "r");
    assert_eq!(place(link), ((1, 3), (2, 9)));
    assert_eq!(place(&link["inlines"][0]), ((1, 10), (1, 11)));
    assert_eq!(place(&link["inlines"][1]), ((1, 12), (1, 14)));
    assert_eq!(place(&inlines[3]), ((2, 11), (2, 13)));
}

/// What `+++` marks isn't a passthrough: it has to close in the same paragraph, and cells end at
/// their separators
#[rstest]
#[case::over_paragraphs("a +++b\n\nc+++ d", "paragraph \"a +++b\" paragraph \"c+++ d\"")]
#[case::over_a_block("+++a\n----\nb+++\n----", "paragraph \"+++a\" listing \"b+++\"")]
#[case::over_cells(
    "|===\n|+++a|b+++\n|===",
    "table(tableCell \"+++a\", tableCell \"b+++\")"
)]
fn test_not_a_passthrough(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::block_outline(adoc), expected);
}

/// A passthrough is one raw literal, which knows where it ends
#[test]
fn test_passthrough_in_the_graph() {
    let graph: asciidocr::graph::asg::Asg = "a +++<b>\n*c*</b>+++ d".parse().unwrap();
    let json = serde_json::to_value(&graph).unwrap();
    let raw = &json["blocks"][0]["inlines"][1];
    assert_eq!(raw["name"], "raw");
    assert_eq!(raw["value"], "<b>\n*c*</b>");
    assert_eq!(raw["location"][0]["col"], 3);
    assert_eq!(raw["location"][1]["line"], 2);
    assert_eq!(raw["location"][1]["col"], 10);
    assert_eq!(json["blocks"][0]["inlines"][2]["location"][0]["col"], 11);
}

/// An attribute whose value refers to itself, or to one that isn't set, ends up as text or a link
/// rather than being filled in for ever
#[rstest]
#[case::itself(
    ":u: https://a.com/{u}\n\n{u}[T] b\n",
    "https://a.com/https://a.com/{u}</a>[T] b"
)]
#[case::after_a_bracket(":u: https://a.com<{u}\n\n{u}[T] b\n", "https://a.com</a>&lt;{u}[T] b")]
#[case::in_brackets(
    ":u: https://a.com[{u}[T]]\n\n{u}[{u}[T]] b\n",
    ">{u}[T]</a>[<a href=\"https://a.com\">{u}[T]</a>[T]] b"
)]
#[case::in_turn(
    ":u: link:{v}\n:v: {u}[T]\n:u: {v}\n\n{u}/{v}[{u}] b\n",
    "<a href=\"link:{v}[T]\">T</a>] b"
)]
fn test_attributes_that_refer_to_themselves(#[case] adoc: &str, #[case] expected: &str) {
    // (first on a thread of its own, in case it doesn't end)
    common::block_outline_with_timeout(adoc);
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// Text that only looks like a link that starts in an attribute
#[rstest]
#[case::brackets(":x: a\n\n{x}[b] {x}/c[d]\n", "a[b] a/c[d]")]
#[case::unset("{x}[b]\n", "{x}[b]")]
#[case::escaped(":x: a\n\n\\{x}[b] \\{x}\n", "{x}[b] {x}")]
#[case::never_closed(":x: a\n\n{x}[b\n", "a[b")]
#[case::in_passthrough(":x: https://a.com\n\npass:[{x}[b] c\n", "{x}[b c")]
fn test_not_a_link_in_an_attribute(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::parsed_text(adoc), expected);
}

/// A URL in an attribute isn't a link of its own in another link's text
#[test]
fn test_no_link_in_a_link_from_an_attribute() {
    let html = common::render_htmlbook_embedded_from_str(
        ":u: https://a.com\n\nhttps://b.com[{u}] https://b.com[see {u}/c now,role=r]\n",
    );
    assert_eq!(html.matches("<a ").count(), 2, "{html}");
    assert!(html.contains(">see https://a.com/c now</a>"), "{html}");
}

/// Cross references in a book of several files: ones to an included file are to the same document,
/// whether the path is from the main file or from the one it's in
#[test]
fn test_xrefs_between_included_files() {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    std::fs::create_dir(dir.path().join("ch")).expect("Unable to make a directory");
    let write = |name: &str, text: &str| {
        std::fs::write(dir.path().join(name), text).expect("Unable to write a file")
    };
    write(
        "ch/one.adoc",
        "[[one]]\n== One\n\n<<two.adoc#two>> xref:ch/two.adoc#two[T] xref:../main.adoc[]\n",
    );
    write(
        "ch/two.adoc",
        "[[two]]\n== Two\n\nxref:three.adoc#x[T] xref:one.adoc[T]\n",
    );
    let graph = asciidocr::parser::Parser::new(dir.path().join("main.adoc"))
        .parse(asciidocr::scanner::Scanner::new(
            "= Main\n\ninclude::ch/one.adoc[]\n\ninclude::ch/two.adoc[]\n",
        ))
        .expect("Failed to parse document");
    let html = asciidocr::backends::htmlbook::render_htmlbook_embedded(&graph)
        .expect("Failed to render document");
    let links = common::html::select(&html, "p a");
    common::html::assert_html_eq(
        &links,
        r##"<a data-type="xref" href="#two">Two</a>
        <a data-type="xref" href="#two">T</a>
        <a data-type="xref" href="#">Main</a>
        <a href="three.html#x">T</a>
        <a data-type="xref" href="#">T</a>"##,
    );
}

/// What is not a cross reference, and an ID that looks like a file's name
#[rstest]
#[case::no_target("xref:[T]\n", "xref:[T]")]
#[case::never_closed("xref:a[T\n", "xref:a[T")]
#[case::over_paragraphs("xref:a[T\n\nU]\n", "xref:a[TU]")]
#[case::over_cells("|===\n|xref:a[T|U]\n|===\n", "xref:a[TU]")]
#[case::in_link("https://a.com[see xref:a[T],role=r]\n", "see xref:a[T]")]
#[case::empty("<<,T>>\n", "<<,T>>")]
fn test_not_an_xref(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::parsed_text(adoc), expected);
}

#[test]
fn test_xref_to_an_id_with_a_dot() {
    let html = common::render_htmlbook_embedded_from_str(
        "[[v1.0]]\n== Version\n\nxref:v1.0[] xref:notes.pdf[]\n",
    );
    assert!(html.contains(r##"href="#v1.0">Version</a>"##), "{html}");
    assert!(html.contains(r#"href="notes.pdf">notes.pdf</a>"#), "{html}");
}

/// Plus signs that aren't around plain text, or that stay in code
#[rstest]
#[case::spaces("a + b + c\n", "a + b + c")]
#[case::in_words("1+1+1 a+b+\n", "1+1+1 a+b+")]
#[case::never_closed("+a b\n", "+a b")]
#[case::over_paragraphs("+a\n\nb+\n", "+ab+")]
#[case::over_cells("|===\n|+a|b+\n|===\n", "+ab+")]
#[case::two_codes("`+a` `a+`\n", "+a a+")]
#[case::further_into_code("`a +*+ b`\n", "a +*+ b")]
#[case::in_italics("_+*a*+_\n", "*a*")]
#[case::closes_passthrough("pass:[+a]+ b\n", "+a+ b")]
fn test_plus_signs(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::parsed_text(adoc), expected);
}

/// `--` with a space on one side only stays as written, and so does an option; it is an em dash
/// after a word, or the punctuation or marks that end one
#[rstest]
#[case::starting_a_word("--Name\n", "--Name")]
#[case::after_a_word("a-- b\n", "a-- b")]
#[case::before_a_word("a --b\n", "a --b")]
#[case::option_in_code("`--verbose`\n", "--verbose")]
#[case::option_in_brackets("(--verbose)\n", "(--verbose)")]
#[case::option_in_quotes("\"--verbose\"\n", "\"--verbose\"")]
#[case::three_in_a_word("a---b\n", "a---b")]
#[case::between_words("a--b 1--2\n", "a&#8212;b 1&#8212;2")]
#[case::after_a_quote("\"So\"--and\n", "\"So\"&#8212;and")]
#[case::after_formatting("*So*--and\n", "So&#8212;and")]
#[case::after_punctuation("So!--and\n", "So!&#8212;and")]
fn test_dashes(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(common::parsed_text(adoc), expected);
}

/// Quotes around positional attributes aren't part of them, whichever kind they are
#[rstest]
#[case::single("[quote,'Doe, Jane','A \"B\"']\n")]
#[case::double("[quote,\"Doe, Jane\",'A \"B\"']\n")]
fn test_quoted_positional_attributes(#[case] line: &str) {
    let html = common::render_htmlbook_embedded_from_str(&format!("{line}____\nb\n____\n"));
    assert!(html.contains("Doe, Jane"), "{html}");
    assert!(html.contains("A \"B\""), "{html}");
    assert!(!html.contains("'"), "{html}");
}

/// Lines like continued attribute entries, which in a listing are only text
#[test]
fn test_no_continued_attributes_in_a_listing() {
    assert_eq!(
        common::block_outline("----\n:a: b \\\n----\n\nc\n"),
        "listing \":a: b \\\" paragraph \"c\""
    );
}

/// A footnote that never closes is text, and doesn't keep the formatting around it open
#[test]
fn test_unclosed_footnote_is_text() {
    let html = render_asciidoctor_embedded_from_str("*a footnote:[x* b\n\nc]\n");
    assert!(html.contains("<strong>a footnote:[x</strong> b"), "{html}");
}

/// An arrow in code stays as written when the code is in a link's text, too
#[test]
fn test_arrow_in_code_in_link_text() {
    let html = render_asciidoctor_embedded_from_str("https://e.org[`a -> b` c]\n");
    assert!(html.contains("<code>a -&gt; b</code> c</a>"), "{html}");
}

/// A passthrough ends at its first `]`, also when that looks like the end of a mark's style
#[test]
fn test_style_in_a_passthrough() {
    let html = render_asciidoctor_embedded_from_str("pass:[a [#i]*x* b] c\n");
    assert!(
        html.contains("<p>a [#i<strong>x</strong> b] c</p>"),
        "{html}"
    );
}

/// Without a text, a link to an email address shows the address, not what the message is to have
#[test]
fn test_mail_link_without_text() {
    let html = render_asciidoctor_embedded_from_str("mailto:a@example.com?cc=b[] x\n");
    let link = "<a href=\"mailto:a@example.com?cc=b\">a@example.com</a> x";
    assert!(html.contains(link), "{html}");
}

/// A passthrough ends at its first `]`, whatever that would be the end of elsewhere
#[rstest]
#[case::image("pass:[image:a.png[b] c] d\n", "<p>image:a.png[b c] d</p>")]
#[case::link(
    "pass:[https://example.com[b] c] d\n",
    "<p>https://example.com[b c] d</p>"
)]
#[case::cross_reference("pass:[<<a,b]c>> d\n", "<p><<a,bc&gt;&gt; d</p>")]
fn test_brackets_in_a_passthrough(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// The first and last columns of each inline on a document's last line, and of those in it
fn columns(adoc: &str) -> Vec<(i64, i64)> {
    fn collect(inlines: &serde_json::Value, columns: &mut Vec<(i64, i64)>) {
        for inline in inlines.as_array().into_iter().flatten() {
            let column = |at: usize| inline["location"][at]["col"].as_i64().unwrap();
            columns.push((column(0), column(1)));
            collect(&inline["inlines"], columns);
        }
    }
    let asg = common::parsed_asg(adoc);
    let mut found = vec![];
    collect(&asg["blocks"][0]["inlines"], &mut found);
    found
}

/// An attribute's value has replacements and macros in it, but formatting only from a passthrough
#[rstest]
#[case::replacements(
    "(C) a -- b... it's",
    "x {v} y",
    "x &#169; a &#8212; b&#8230;&#8203; it&#8217;s y"
)]
#[case::no_formatting("*a* (R)", "{v}", "*a* &#174;")]
#[case::in_code("(C) it's", "`{v}`", "<code>(C) it's</code>")]
#[case::escaped_symbol("\\(C) \\*x*", "{v}", "(C) \\*x*")]
#[case::anchor("[[y]]z", "a {v}", "a <a id=\"y\"></a>z")]
#[case::html("pass:[<b>x</b> *y* & (C)]", "a {v} b", "a <b>x</b> *y* & &#169; b")]
#[case::formatting(
    "pass:q[<i>*x*</i> _y_]",
    "*a {v} b*",
    "<strong>a <i><strong>x</strong></i> <em>y</em> b</strong>"
)]
#[case::unclosed_formatting("pass:q[*x]", "a {v} b*", "a *x b*")]
#[case::escaped("pass:c,q[<i> *x*]", "{v}", "&lt;i&gt; <strong>x</strong>")]
#[case::not_all_of_it("a pass:[<b>]", "{v}", "a pass:[&lt;b&gt;]")]
#[case::link_text(
    "pass:q[*x* https://b.com]",
    "https://a.com[{v}]",
    "<a href=\"https://a.com\"><strong>x</strong> https://b.com</a>"
)]
#[case::link_target(
    "pass:[https://a.com/__b__]",
    "{v}[x] link:{v}/c[y]",
    "<a href=\"https://a.com/__b__\">x</a> <a href=\"https://a.com/__b__/c\">y</a>"
)]
fn test_markup_in_attribute_values(
    #[case] value: &str,
    #[case] text: &str,
    #[case] expected: &str,
) {
    let html = render_asciidoctor_embedded_from_str(&format!(":v: {value}\n\n{text}\n"));
    let paragraph = common::html::select(&html, "p");
    common::html::assert_html_eq(&paragraph, &format!("<p>{expected}</p>"));
}

/// Unlike in Asciidoctor, macros and styles in a passthrough have their own brackets, and escaped
/// tags don't get in the way of formatting
#[rstest]
#[case::style("pass:q[x [.r]#y# z]", "x <span class=\"r\">y</span> z")]
#[case::link(
    "pass:q,m[https://a.com[*b*] c]",
    "<a href=\"https://a.com\"><strong>b</strong></a> c"
)]
#[case::escaped_tags("pass:c,q[<u>*x*</u>]", "&lt;u&gt;<strong>x</strong>&lt;/u&gt;")]
#[case::escaped_reference("pass:c[&copy;]", "&amp;copy;")]
#[case::in_a_link(
    "https://a.com[pass:m[https://b.com]]",
    "<a href=\"https://a.com\">https://b.com</a>"
)]
fn test_passthroughs_with_substitutions(#[case] text: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(text);
    let paragraph = common::html::select(&html, "p");
    common::html::assert_html_eq(&paragraph, &format!("<p>{expected}</p>"));
}

/// Attributes in email addresses, IDs, and on either side of a dash
#[rstest]
#[case::email(
    "{n}@example.com",
    "<a href=\"mailto:bob@example.com\">bob@example.com</a>"
)]
#[case::domain(
    "x.{n}@{d}.",
    "<a href=\"mailto:x.bob@example.com\">x.bob@example.com</a>."
)]
#[case::not_an_email(
    "a {n}@x {u}@{n} b",
    "a bob@x <a href=\"https://a.com\" class=\"bare\">https://a.com</a>@bob b"
)]
#[case::unset_in_an_email("{nope}@{d}", "{nope}@example.com")]
#[case::email_in_a_link(
    "https://b.com[{n}@{d}]",
    "<a href=\"https://b.com\">bob@example.com</a>"
)]
#[case::anchor("a [[x-{n}]]b", "a <a id=\"x-bob\"></a>b")]
#[case::anchor_macro("a anchor:{n}[]b", "a <a id=\"bob\"></a>b")]
#[case::unset_in_an_anchor("a [[{nope}]]b", "a [[{nope}]]b")]
#[case::spaces_in_an_anchor("a [[{s}]]b", "a [[c d]]b")]
#[case::dashes("{n}--{n} a--{n} {n}--a", "bob&#8212;bob a&#8212;bob bob&#8212;a")]
#[case::option("a --{n} }--a", "a --bob }--a")]
fn test_attributes_in_inline_markup(#[case] text: &str, #[case] expected: &str) {
    let entries = ":n: bob\n:d: example.com\n:u: https://a.com\n:s: c d";
    let html = render_asciidoctor_embedded_from_str(&format!("{entries}\n\n{text}\n"));
    let paragraph = common::html::select(&html, "p");
    common::html::assert_html_eq(&paragraph, &format!("<p>{expected}</p>"));
}

/// Another attribute's value is only filled in in a passthrough that asks for it
#[test]
fn test_attributes_in_passthrough_values() {
    let adoc = ":a: x\n:b: pass:[{a}]\n:c: pass:a[{a}]\n:d: ({b}) {c}\n\n{b} {c} {d}\n";
    assert_eq!(parsed_text(adoc), "{a} x ({a}) x");
}

/// Each place that refers to a footnote's attribute has a note
#[test]
fn test_footnotes_in_attribute_values() {
    let html = render_asciidoctor_embedded_from_str(
        ":v: footnote:[See https://a.com[*A*], (C).]\n\na{v} b{v}\n",
    );
    assert_eq!(
        html.matches("<sup class=\"footnote\">").count(),
        2,
        "{html}"
    );
    let note = "See <a href=\"https://a.com\">*A*</a>, &#169;.";
    assert_eq!(html.matches(note).count(), 2, "{html}");
}

/// What comes from an attribute's value is where the reference to the attribute is
#[rstest]
#[case::link("{u}[Text] after", &[(1, 9), (5, 8), (10, 15)])]
#[case::link_with_a_path("x {u}/c[T *b*] after", &[(1, 2), (3, 14), (9, 10), (11, 13), (12, 12), (15, 20)])]
#[case::link_with_attributes("x {u}/c[T *b*,role=x] y", &[(1, 2), (3, 21), (9, 10), (11, 13), (12, 12), (22, 23)])]
#[case::bare_url("{u} after", &[(1, 3), (4, 9)])]
#[case::link_in_the_value("x {v} after", &[(1, 5), (3, 5), (3, 5), (3, 11)])]
#[case::passthrough("x {p} after", &[(1, 2), (3, 5), (3, 5), (3, 5), (6, 11)])]
#[case::pass_macro("x pass:q[a *b*] c", &[(1, 11), (12, 14), (13, 13), (16, 17)])]
#[case::pass_macro_with_a_value("x pass:a,q[a *{v}*] c", &[(1, 19), (3, 19), (3, 19), (20, 21)])]
fn test_columns_of_links_from_attributes(#[case] line: &str, #[case] expected: &[(i64, i64)]) {
    let entries = ":u: https://a.b\n:v: see https://a.b[T] now\n:p: pass:q[<b>*x*]";
    let adoc = format!("{entries}\n\n{line}\n");
    assert_eq!(columns(&adoc), expected);
}

/// A mark can close a span right before a bracket or a brace, as before other punctuation
#[rstest]
#[case::highlight("#c#[x] #a#\n", "<mark>c</mark>[x] <mark>a</mark>")]
#[case::strong("*c*[x]\n", "<strong>c</strong>[x]")]
#[case::before_a_style(
    "[.s]#t#[.q]*r*\n",
    "<span class=\"s\">t</span><strong class=\"q\">r</strong>"
)]
#[case::reference("_c_{empty}.\n", "<em>c</em>.")]
#[case::not_an_opening_mark("a*[x] b*\n", "a*[x] b*")]
fn test_marks_before_brackets(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "p"), &format!("<p>{expected}</p>"));
}

/// A style before a mark that turns out to be text is text too
#[rstest]
#[case::cannot_close("#c [.r]#a#\n", "<mark>c [.r]#a</mark>")]
#[case::closing("#c [.r]#\n", "<mark>c [.r]</mark>")]
#[case::never_closed("a [.r]#b\n", "a [.r]#b")]
#[case::closed_around("*b [.r]#a* c\n", "<strong>b [.r]#a</strong> c")]
#[case::before_a_space("a [.r]# b\n", "a [.r]# b")]
fn test_style_before_text(#[case] adoc: &str, #[case] expected: &str) {
    let html = render_asciidoctor_embedded_from_str(adoc);
    assert_html_eq(&select(&html, "p"), &format!("<p>{expected}</p>"));
}

/// Columns count characters, not bytes, whatever the text is part of
#[rstest]
#[case::text("*b*é\n", &[("*b*é", 1, 4)])]
#[case::before_a_span("é *b* c\n", &[("é ", 1, 2), ("b", 4, 4), (" c", 6, 7)])]
#[case::in_a_span("*é* b\n", &[("é", 2, 2), (" b", 4, 5)])]
#[case::link_text("é https://a.com[ü *b*] c\n", &[("é ", 1, 2), ("ü ", 17, 18), ("b", 20, 20), (" c", 23, 24)])]
#[case::link_attributes("é https://a.com[ü,role=é] c\n", &[("é ", 1, 2), ("ü", 17, 17), (" c", 26, 27)])]
#[case::cross_reference("é <<a,ü *b*>> c\n", &[("é ", 1, 2), ("ü ", 7, 8), ("b", 10, 10), (" c", 14, 15)])]
#[case::list_item("* é *b*\n", &[("é ", 3, 4), ("b", 6, 6)])]
#[case::attribute_link(":u: https://a.com\n\n{u}/é[ü *b*]\n", &[("ü ", 7, 8), ("b", 10, 10)])]
#[case::table_cell("|===\n|é *b* |ü\n|===\n", &[("é ", 2, 3), ("b", 5, 5), (" ", 7, 7), ("ü", 9, 9)])]
#[case::asciidoc_cell("|===\na|é *b*\n|===\n", &[("é ", 3, 4), ("b", 6, 6)])]
#[case::indented_term("\u{a0}\u{3000}é:: b\n", &[("b", 7, 7), ("é", 3, 3)])]
#[case::second_line("é\nü *b*\n", &[("é\nü ", 1, 2), ("b", 4, 4)])]
fn test_columns_count_characters(#[case] adoc: &str, #[case] expected: &[(&str, u64, u64)]) {
    fn texts(node: &serde_json::Value, found: &mut Vec<(String, u64, u64)>) {
        if let Some(value) = node["value"].as_str() {
            let col = |end: usize| node["location"][end]["col"].as_u64().unwrap();
            found.push((value.to_string(), col(0), col(1)));
        }
        match node {
            serde_json::Value::Object(fields) => fields.values().for_each(|v| texts(v, found)),
            serde_json::Value::Array(items) => items.iter().for_each(|v| texts(v, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    texts(&serde_json::to_value(parsed_asg(adoc)).unwrap(), &mut found);
    let found: Vec<_> = found.iter().map(|(v, a, b)| (v.as_str(), *a, *b)).collect();
    assert_eq!(found, expected);
}

/// A quotation mark at a bare URL's end is its own if it pairs with one inside, and an angle
/// bracket inside one doesn't end it
#[rstest]
#[case::quoted_value("http://x.com/?q=\"a\"", "http://x.com/?q=\"a\"")]
#[case::quoted_value_in_parentheses("(http://x.com/?q=\"a\")", "http://x.com/?q=\"a\"")]
#[case::in_double_quotes("see \"http://x.com\" now", "http://x.com")]
#[case::in_double_quotes_with_value("\"http://x.com/?q=\"a\"\"", "http://x.com/?q=\"a\"")]
#[case::in_single_quotes("'http://x.com'", "http://x.com")]
#[case::greater_than("see http://x.com/a>b", "http://x.com/a>b")]
#[case::greater_than_at_the_end("see http://x.com/a> b", "http://x.com/a")]
fn test_where_a_bare_url_ends(#[case] adoc: &str, #[case] url: &str) {
    let text = common::parsed_asg(adoc).to_string();
    let target = format!("\"target\":{}", serde_json::to_string(url).unwrap());
    assert!(text.contains(&target), "{text}");
}

/// Like Asciidoctor, `` `' `` is an apostrophe wherever it isn't a quote's or code's
#[rstest]
#[case::plural_possessive("the dogs`' bones", "the dogs&#8217; bones")]
#[case::after_a_period("x.`' y", "x.&#8217; y")]
#[case::alone("a `' b", "a &#8217; b")]
#[case::after_code("`a`, the dogs`'", "<code>a</code>, the dogs&#8217;")]
#[case::closing_code("`x.`' y", "<code>x.</code>' y")]
fn test_lone_curly_apostrophe(#[case] adoc: &str, #[case] expected: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(html.contains(expected), "{html}");
}

/// A comment line's newline is not part of the text around it
#[rstest]
#[case::above_a_paragraph("one\n\n// c\ntwo\n", "onetwo")]
#[case::at_the_start("// c\ntwo\n", "two")]
#[case::two_of_them("// c\n// d\ntwo\n", "two")]
#[case::inside_a_paragraph("one\n// c\ntwo\n", "one\ntwo")]
#[case::in_a_listing("----\na\n// c\nb\n----\n", "a\n// c\nb")]
#[case::under_a_heading("== H\n// c\ntwo\n", "twoH")]
#[case::in_a_list_item("* one\n// c\ntwo\n", "one\ntwo")]
#[case::in_a_table_cell("|===\n|one\n// c\ntwo\n|===\n", "one\ntwo")]
fn test_comment_lines_leave_no_newline(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(parsed_text(adoc), expected);
}

/// A URL after a quotation mark ends at the same mark when a tag closes there
#[rstest]
#[case::double("<a href=\"https://x.com/\">home</a>\n", "https://x.com/")]
#[case::single("<a href='https://x.com/'>home</a>\n", "https://x.com/")]
#[case::in_code("`<a href=\"https://x.com/\">home</a>`\n", "https://x.com/")]
#[case::curly_single("'`http://x.com`'\n", "http://x.com")]
#[case::curly_double("\"`http://x.com`\"\n", "http://x.com")]
#[case::paired_inside("\"http://x.com?q=\"a\"\"\n", "http://x.com?q=\"a\"")]
fn test_url_in_quotation_marks(#[case] adoc: &str, #[case] target: &str) {
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    let expected = format!("href=\"{}\"", target.replace('"', "&quot;"));
    assert!(html.contains(&expected), "{html}");
}
