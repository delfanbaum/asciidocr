//! Links, cross references and footnotes

use crate::common::docx::*;
use crate::common::{rendered_docx_part, rendered_docx_parts};
use rstest::rstest;

/// A link without text of its own shows its address
#[rstest]
#[case::bare("See http://x.com/a now.\n", "See http://x.com/a now.")]
#[case::empty_macro("See link:a.html[] now.\n", "See a.html now.")]
#[case::with_text("See http://x.com[it] now.\n", "See it now.")]
fn links_are_written(#[case] adoc: &str, #[case] expected: &str) {
    assert_eq!(docx_paragraphs(adoc)[0].text, expected);
}

#[rstest]
#[case::bare("See http://x.com/a now.\n", &[("http://x.com/a", "http://x.com/a")])]
#[case::with_text("See http://x.com[*the* site].\n", &[("http://x.com", "the site")])]
#[case::macro_link("See link:a.html[].\n", &[("a.html", "a.html")])]
#[case::query("See http://x.com/?a=1&b=2[q].\n", &[("http://x.com/?a=1&b=2", "q")])]
#[case::reference("See http://x.com/?a=1&amp;b=2[q].\n", &[("http://x.com/?a=1&b=2", "q")])]
#[case::bare_reference("http://x.com/?a=1&amp;b=2\n", &[("http://x.com/?a=1&b=2", "http://x.com/?a=1&b=2")])]
#[case::in_a_table("|===\n|http://x.com[t]\n|===\n", &[("http://x.com", "t")])]
#[case::in_a_sidebar("****\nhttp://x.com[s]\n****\n", &[("http://x.com", "s")])]
#[case::in_a_title("= http://x.com[T]\n\na\n", &[("http://x.com", "T")])]
#[case::in_a_poem("[verse]\nsee http://x.com[p]\n", &[("http://x.com", "p")])]
fn links_are_clickable(#[case] adoc: &str, #[case] expected: &[(&str, &str)]) {
    let found = links(adoc);
    let found: Vec<(&str, &str)> = found
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn links_look_like_links() {
    let adoc = "http://x.com[a]\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let link = doc
        .descendants()
        .find(|n| n.tag_name().name() == "hyperlink")
        .unwrap();
    assert_eq!(
        inner_attr(link, "rStyle", "val").as_deref(),
        Some("Hyperlink")
    );
    let style = style_properties(adoc, "Hyperlink");
    assert!(style.contains(&"u val=single".to_string()), "{style:?}");
}

/// A cross reference jumps to what it refers to: the link's anchor is a bookmark there
#[rstest]
#[case::section("See <<_there>>.\n\n== There\n\nx\n", "There", "There")]
#[case::explicit_id("See <<spot,the spot>>.\n\n[[spot]]\nHere.\n", "the spot", "Here.")]
#[case::sidebar("See <<box,it>>.\n\n[[box]]\n****\ninside\n****\n", "it", "inside")]
#[case::table("See <<t,it>>.\n\n[[t]]\n|===\n|cell\n|===\n", "it", "cell")]
#[case::backwards("[[p]]\nFirst.\n\nSee <<p,above>>.\n", "above", "First.")]
#[case::attached("* a\n+\n[[c]]\nmore\n\nSee <<c,it>>.\n", "it", "more")]
#[case::list_item("[[l]]\n* item\n\nSee <<l,it>>.\n", "it", "item")]
fn cross_references_jump(#[case] adoc: &str, #[case] text: &str, #[case] target: &str) {
    let found = links(adoc);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].1, text);
    let marks = bookmarks(adoc);
    assert_eq!(marks, [(found[0].0.clone(), target.to_string())]);
    // (Word's rules for bookmark names)
    let name = &found[0].0[1..];
    assert!(
        name.len() <= 40 && name.starts_with(char::is_alphabetic),
        "{name}"
    );
}

/// A reference to something that isn't there shows its ID, and goes nowhere
#[test]
fn missing_cross_references_are_text() {
    let adoc = "See <<nowhere>>.\n";
    assert_eq!(paragraph_texts(adoc), ["See [nowhere]."]);
    assert_eq!(links(adoc), []);
}

/// A title's footnote isn't repeated where a cross reference shows the title
#[test]
fn cross_references_leave_out_footnotes() {
    let adoc = "See <<_t>>.\n\n== T footnote:[n]\n\nx\n";
    assert_eq!(footnotes(adoc), ["^ n"]);
    assert_eq!(links(adoc)[0].1.trim(), "T");
}

/// The footnotes part can't hold an address of its own, so a link there is text
#[test]
fn links_in_footnotes_are_text() {
    let adoc = "a.footnote:[See http://x.com[there].]\n";
    assert_eq!(footnotes(adoc), ["^ See there."]);
    assert!(!rendered_docx_part(adoc, "word/footnotes.xml").contains("hyperlink"));
}

/// Links in a poem that run over lines are links on each, each with its own relationship
#[test]
fn relationship_ids_are_not_shared() {
    let adoc = "[verse]\nhttp://x.com[one\ntwo] http://y.com[three]\n";
    let rels = rendered_docx_part(adoc, "word/_rels/document.xml.rels");
    let doc = roxmltree::Document::parse(&rels).unwrap();
    let ids: Vec<&str> = doc
        .descendants()
        .filter_map(|n| n.attribute("Id"))
        .collect();
    let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
    assert_eq!(ids.len(), unique.len(), "{ids:?}");
    assert_eq!(links(adoc).len(), 3);
}

/// A cross reference never jumps to a bookmark that isn't there
#[rstest]
#[case::admonition_paragraph("<<p,x>>\n\n[NOTE]\n====\n[[p]]\nfirst\n====\n")]
#[case::delimited_admonition("<<p,x>>\n\n[[p]]\n[NOTE]\n====\nfirst\n====\n")]
#[case::empty_open_block("<<p,x>>\n\n[[p]]\n--\n--\n")]
#[case::empty_table("<<p,x>>\n\n[[p]]\n|===\n|===\n")]
#[case::in_footnote("a.footnote:[<<p,x>>]\n\n[[p]]\n--\n--\n")]
fn cross_references_have_somewhere_to_go(#[case] adoc: &str) {
    let [document, footnotes] =
        rendered_docx_parts(adoc, ["word/document.xml", "word/footnotes.xml"]);
    let named = |xml: &str, tag: &str, attr: &str| -> Vec<String> {
        let doc = roxmltree::Document::parse(xml).unwrap();
        doc.descendants()
            .filter(|n| n.tag_name().name() == tag)
            .filter_map(|n| n.attributes().find(|a| a.name() == attr))
            .map(|a| a.value().to_string())
            .collect()
    };
    let bookmarks = named(&document, "bookmarkStart", "name");
    for xml in [&document, &footnotes] {
        for anchor in named(xml, "hyperlink", "anchor") {
            assert!(bookmarks.contains(&anchor), "{anchor} {document}");
        }
    }
    assert!(document.contains(">x<") || footnotes.contains(">x<"));
}

/// A reference to an admonition's first paragraph still jumps there
#[test]
fn cross_references_reach_admonition_paragraphs() {
    let adoc = "<<p,x>>\n\n[NOTE]\n====\n[[p]]\nfirst\n====\n";
    assert_eq!(links(adoc).len(), 1);
    assert_eq!(bookmarks(adoc)[0].1, "NOTE: first");
}

#[rstest]
#[case::paragraph("a.footnote:[One.] b.footnote:[Two _more_.]\n", &["^ One.", "^ Two more."])]
#[case::title("= T footnote:[In the title.]\n\na\n", &["^ In the title."])]
#[case::heading("== H footnote:[In a heading.]\n\na\n", &["^ In a heading."])]
#[case::table("|===\n|a footnote:[In a table.]\n|===\n", &["^ In a table."])]
#[case::sidebar("****\na footnote:[In a box.]\n****\n", &["^ In a box."])]
#[case::poem("[verse]\n____\na footnote:[In a poem,\nover lines.]\nb\n____\n", &["^ In a poem, over lines."])]
#[case::bold("*a footnote:[plain]*\n", &["^ plain"])]
fn footnotes_are_real(#[case] adoc: &str, #[case] expected: &[&str]) {
    assert_eq!(footnotes(adoc), expected);
    assert_eq!(footnote_references(adoc), expected.len());
    let body = rendered_docx_part(adoc, "word/document.xml");
    assert!(!body.contains("highlight"), "{body}");
}

/// The note's text isn't in the body
#[test]
fn footnote_text_leaves_the_body() {
    assert_eq!(paragraph_texts("a.footnote:[One.] b\n"), ["a. b"]);
}

#[test]
fn footnotes_are_styled() {
    let adoc = "a.footnote:[One.]\n";
    let text = style_properties(adoc, "FootnoteText");
    for property in ["sz val=20", "spacing line=240", "ind firstLine=0"] {
        assert!(text.contains(&property.to_string()), "{property}: {text:?}");
    }
    let number = style_properties(adoc, "FootnoteReference");
    assert!(
        number.contains(&"vertAlign val=superscript".to_string()),
        "{number:?}"
    );
}

/// Word expects the two notes that draw the lines above footnotes
#[test]
fn footnotes_have_separators() {
    let xml = rendered_docx_part("a.footnote:[One.]\n", "word/footnotes.xml");
    assert!(xml.contains(r#"w:type="separator""#), "{xml}");
    assert!(xml.contains(r#"w:type="continuationSeparator""#), "{xml}");
}

/// Cross references jump to inline text with an ID, which is bookmarked where it is, also when a
/// title with the ID in it is shown again
#[test]
fn test_inline_ids_are_bookmarks() {
    let xml = rendered_docx_part(
        "= T\n:toc:\n\n== A [#x]*b*\n\nc https://example.com[[#y]_d_] <<x,e>> <<y,f>> <<_a_b>>\n",
        "word/document.xml",
    );
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let values = |name: &str, attribute: &str| -> Vec<String> {
        doc.descendants()
            .filter(|n| n.tag_name().name() == name)
            .filter_map(|n| n.attributes().find(|a| a.name() == attribute))
            .map(|a| a.value().to_string())
            .collect()
    };
    let bookmarks = values("bookmarkStart", "name");
    assert_eq!(bookmarks.len(), 3, "the section, x and y: {bookmarks:?}");
    let anchors = values("hyperlink", "anchor");
    assert_eq!(anchors.len(), 4, "the contents, x, y and the section");
    assert!(anchors.iter().all(|anchor| bookmarks.contains(anchor)));
}

/// An anchor in text is a bookmark there, whatever it is in, and shows nothing
#[rstest]
#[case::text("a [[x]]b <<x,c>>\n", "a b c")]
#[case::footnote("a footnote:[[[x]]b] <<x,c>>\n", "a  c")]
#[case::verse("[verse]\na [[x]]b <<x,c>>\n", "a b c")]
fn anchors_are_bookmarks(#[case] adoc: &str, #[case] expected: &str) {
    let runs = rendered_docx_runs(adoc);
    let text: String = runs[0].iter().map(|run| run.text.as_str()).collect();
    assert_eq!(text, expected);
    let all = rendered_docx_parts(adoc, ["word/document.xml", "word/footnotes.xml"]).concat();
    assert_eq!(all.matches("<w:bookmarkStart").count(), 1);
    assert!(all.contains(r#"w:anchor="ref0""#), "nothing links to it");
}

/// A link's attributes aren't part of its text, and its ID is a bookmark
#[test]
fn link_attributes_are_not_text() {
    let adoc = "https://x.com[A^] https://x.com[B,role=r,id=b] <<b,c>>\n";
    let runs = rendered_docx_runs(adoc);
    let text: String = runs[0].iter().map(|run| run.text.as_str()).collect();
    assert_eq!(text, "A B c");
    let xml = rendered_docx_part(adoc, "word/document.xml");
    assert_eq!(xml.matches("<w:bookmarkStart").count(), 1);
}

/// An email address is a link to write to it
#[test]
fn email_addresses_are_links() {
    let [document, links] = rendered_docx_parts(
        "a me@example.com\n",
        ["word/document.xml", "word/_rels/document.xml.rels"],
    );
    assert_eq!(document.matches("<w:hyperlink ").count(), 1);
    assert!(
        links.contains(r#"Target="mailto:me@example.com""#),
        "{links}"
    );
}

/// A cross reference to another document is a link to its Word file; one to an ID isn't affected
#[test]
fn cross_references_to_other_documents_are_links() {
    let [document, links] = rendered_docx_parts(
        "[[a]]\n== Title\n\nxref:a[] xref:dir/other.adoc#x[Text] <<other.adoc#x>>\n",
        ["word/document.xml", "word/_rels/document.xml.rels"],
    );
    assert_eq!(document.matches("<w:hyperlink ").count(), 3);
    assert!(links.contains(r#"Target="dir/other.docx""#), "{links}");
    assert!(document.contains(">other.docx<"), "{document}");
}

/// Text between plus signs is ordinary text, as written
#[test]
fn plain_text_has_no_formatting() {
    let runs = rendered_docx_runs("+*a* &amp;+ and `+*b*+`\n");
    let text: String = runs[0].iter().map(|run| run.text.as_str()).collect();
    assert_eq!(text, "*a* &amp; and *b*");
    assert!(runs[0].iter().all(|run| !run.bold));
}
