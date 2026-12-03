pub mod common;

#[cfg(feature = "docx")]
#[cfg(test)]
mod docx_tests {
    use std::fs;
    use std::path::PathBuf;

    use crate::common::{
        assert_rendered_docx_runs_match_expected, generate_temp_image, rendered_docx_part,
        rendered_docx_parts, rendered_docx_parts_with, rendered_docx_runs,
    };
    use asciidocr::backends::docx::render_docx;
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes, render_docx_with};
    use asciidocr::parser::Parser;
    use asciidocr::scanner::Scanner;
    use rstest::rstest;
    use tempfile::NamedTempFile;

    #[test]
    fn first_test_for_sanity() {
        let test_dir = PathBuf::from("tests/data/");
        let adoc_fn = "blocks/para-single-line.adoc";
        let parsed_asg = Parser::new(test_dir.join(adoc_fn))
            .parse(Scanner::new(
                &fs::read_to_string(test_dir.join(adoc_fn)).expect("Unable to find adoc"),
            ))
            .expect("Failed to parse document");
        let temp_docx = NamedTempFile::new().unwrap();
        render_docx(&parsed_asg, temp_docx.path()).expect("Failed to render docx");
    }

    #[test]
    fn test_no_todo_failures_for_expected_elements() {
        let test_dir = PathBuf::from("tests/data/");
        let adoc_fn = "documents/minimum.adoc";
        let temp_docx = NamedTempFile::new().unwrap();
        let temp_image = generate_temp_image();
        // mock out an image for the purposes of the test
        let mut adoc_str = fs::read_to_string(test_dir.join(adoc_fn)).expect("Unable to find adoc");
        adoc_str = adoc_str.replace(
            "example_image.png",
            &temp_image.path().display().to_string(),
        );

        let parsed_asg = Parser::new(test_dir.join(adoc_fn))
            .parse(Scanner::new(&adoc_str))
            .expect("Failed to parse document");
        render_docx(&parsed_asg, temp_docx.path()).expect("Failed to render docx");
    }

    /// docx-rs writes East Asian layout compatibility flags by default. Word and LibreOffice
    /// respond to them by adding extra space at every bold/italic run boundary, so we strip them.
    #[test]
    fn settings_have_no_east_asian_layout_flags() {
        let adoc = fs::read_to_string("tests/data/docx/emphasis-spacing.adoc").unwrap();
        let settings = rendered_docx_part(&adoc, "word/settings.xml");
        assert!(!settings.contains("useFELayout"), "{settings}");
        assert!(
            !settings.contains("balanceSingleByteDoubleByteWidth"),
            "{settings}"
        );
        // We still want the rest of the compat block
        assert!(settings.contains("compatibilityMode"), "{settings}");
    }

    /// The page number is right-aligned with paragraph justification. A text frame (`framePr`)
    /// also works in Word, but LibreOffice ignores its alignment and puts the number on the left.
    #[test]
    fn header_page_number_is_right_justified() {
        let header = rendered_docx_part("Some text.", "word/header1.xml");
        let doc = roxmltree::Document::parse(&header).unwrap();
        let para = doc
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "p")
            .expect("header has no paragraph");
        assert!(
            para.descendants().any(|n| n.is_element()
                && n.tag_name().name() == "instrText"
                && n.text() == Some("PAGE")),
            "{header}"
        );
        let jc = para
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "jc")
            .and_then(|n| n.attributes().find(|a| a.name() == "val"))
            .map(|a| a.value());
        assert_eq!(jc, Some("right"), "{header}");
        assert!(!header.contains("framePr"), "{header}");
        assert!(!header.contains("<w:tab"), "{header}");
    }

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

    #[test]
    fn styles_are_defined_only_once() {
        let adoc = fs::read_to_string("tests/data/docx/emphasis-spacing.adoc").unwrap();
        let styles = rendered_docx_part(&adoc, "word/styles.xml");
        let doc = roxmltree::Document::parse(&styles).unwrap();
        let mut ids: Vec<&str> = doc
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "style")
            .filter_map(|n| {
                n.attributes()
                    .find(|a| a.name() == "styleId")
                    .map(|a| a.value())
            })
            .collect();
        let total = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(total, ids.len(), "duplicate styleIds in styles.xml");
    }

    /// A paragraph of the document: its style, text, and list numbering (id and level)
    #[derive(Debug, PartialEq)]
    struct DocxParagraph {
        style: Option<String>,
        text: String,
        numbering: Option<(String, String)>,
    }

    fn val(node: roxmltree::Node, tag: &str) -> Option<String> {
        node.descendants()
            .find(|n| n.is_element() && n.tag_name().name() == tag)
            .and_then(|n| n.attributes().find(|a| a.name() == "val"))
            .map(|a| a.value().to_string())
    }

    fn docx_paragraphs(adoc: &str) -> Vec<DocxParagraph> {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
            .map(|p| DocxParagraph {
                style: val(p, "pStyle"),
                // a line break is a newline
                text: p
                    .descendants()
                    .filter(|n| n.is_element())
                    .filter_map(|n| match n.tag_name().name() {
                        "t" => n.text(),
                        "br" => Some("\n"),
                        _ => None,
                    })
                    .collect(),
                numbering: val(p, "numId").zip(val(p, "ilvl")),
            })
            .filter(|p| !p.text.is_empty())
            .collect()
    }

    /// The number format of a numbering's level, from numbering.xml
    fn number_format(adoc: &str, num_id: &str, level: &str) -> Option<String> {
        let numbering = rendered_docx_part(adoc, "word/numbering.xml");
        let doc = roxmltree::Document::parse(&numbering).unwrap();
        let attr = |n: roxmltree::Node, name: &str| {
            n.attributes()
                .find(|a| a.name() == name)
                .map(|a| a.value().to_string())
        };
        let num = doc.descendants().find(|n| {
            n.is_element()
                && n.tag_name().name() == "num"
                && attr(*n, "numId").as_deref() == Some(num_id)
        })?;
        let abstract_id = val(num, "abstractNumId")?;
        let abstract_num = doc.descendants().find(|n| {
            n.is_element()
                && n.tag_name().name() == "abstractNum"
                && attr(*n, "abstractNumId") == Some(abstract_id.clone())
        })?;
        let lvl = abstract_num.children().find(|n| {
            n.is_element()
                && n.tag_name().name() == "lvl"
                && attr(*n, "ilvl").as_deref() == Some(level)
        })?;
        val(lvl, "numFmt")
    }

    fn numbering_of(paragraphs: &[DocxParagraph], text: &str) -> (String, String) {
        paragraphs
            .iter()
            .find(|p| p.text == text)
            .and_then(|p| p.numbering.clone())
            .unwrap_or_else(|| panic!("\"{text}\" is not numbered: {paragraphs:?}"))
    }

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

    /// The left indent of each paragraph with this text, from document.xml
    fn left_indent(adoc: &str, text: &str) -> Option<String> {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let para = doc.descendants().find(|p| {
            p.is_element()
                && p.tag_name().name() == "p"
                && p.descendants()
                    .filter(|n| n.is_element() && n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect::<String>()
                    == text
        })?;
        para.descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "ind")
            .and_then(|n| n.attributes().find(|a| a.name() == "left"))
            .map(|a| a.value().to_string())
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

    /// Every row of a table is written, the last one too
    #[rstest]
    #[case::one_row("|===\n|x |y\n|===\n", &["x", "y"])]
    #[case::two_rows("|===\n|x |y\n|z |w\n|===\n", &["x", "y", "z", "w"])]
    #[case::short_last_row("[cols=\"2*\"]\n|===\n|x |y\n|z\n|===\n", &["x", "y", "z"])]
    fn table_rows_are_all_written(#[case] adoc: &str, #[case] expected: &[&str]) {
        let paragraphs = docx_paragraphs(adoc);
        let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.trim()).collect();
        assert_eq!(texts, expected);
    }

    /// A link without text of its own shows its address
    #[rstest]
    #[case::bare("See http://x.com/a now.\n", "See http://x.com/a now.")]
    #[case::empty_macro("See link:a.html[] now.\n", "See a.html now.")]
    #[case::with_text("See http://x.com[it] now.\n", "See it now.")]
    fn links_are_written(#[case] adoc: &str, #[case] expected: &str) {
        assert_eq!(docx_paragraphs(adoc)[0].text, expected);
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

    /// The text of every paragraph, empty ones too, and whether it stays with the next one
    fn lines_and_keeps(adoc: &str) -> Vec<(String, bool)> {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
            .map(|p| {
                let text = p
                    .descendants()
                    .filter(|n| n.is_element() && n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                let keep = p
                    .descendants()
                    .any(|n| n.is_element() && n.tag_name().name() == "keepNext");
                (text, keep)
            })
            .collect()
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
    fn verse_headings_go_above(
        #[case] attributes: &str,
        #[case] title: &str,
        #[case] expected: &str,
    ) {
        let paragraphs = docx_paragraphs(&format!("{title}{attributes}\n____\nroses\n____\n"));
        let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, [expected, "roses"]);
    }

    /// Table titles are written above their tables, and numbered
    #[test]
    fn table_titles_are_numbered() {
        let paragraphs = docx_paragraphs(".One\n|===\n|a\n|===\n\n.Two _more_\n|===\n|b\n|===\n");
        let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.trim()).collect();
        assert_eq!(texts, ["Table 1. One", "a", "Table 2. Two more", "b"]);
    }

    /// The value of an attribute of an element inside a node
    fn inner_attr(node: roxmltree::Node, tag: &str, name: &str) -> Option<String> {
        node.descendants()
            .find(|n| n.is_element() && n.tag_name().name() == tag)
            .and_then(|n| n.attributes().find(|a| a.name() == name))
            .map(|a| a.value().to_string())
    }

    /// The line spacing a style sets, in 240ths of a line
    fn style_line_spacing(adoc: &str, style_id: &str) -> Option<String> {
        let styles = rendered_docx_part(adoc, "word/styles.xml");
        let doc = roxmltree::Document::parse(&styles).unwrap();
        let style = doc
            .descendants()
            .find(|n| {
                n.is_element()
                    && n.tag_name().name() == "style"
                    && n.attributes().any(|a| a.value() == style_id)
            })
            .unwrap_or_else(|| panic!("no style {style_id}: {styles}"));
        inner_attr(style, "spacing", "line")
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

    /// A table is followed by an empty line, at least 12pt of space
    #[test]
    fn tables_have_space_below() {
        let adoc = "|===\n|a\n|===\n\nafter\n";
        let document = rendered_docx_part(adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let table = doc
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "tbl")
            .unwrap();
        let space = table.next_sibling_element().unwrap();
        assert!(!space.descendants().any(|n| n.tag_name().name() == "t"));
        assert_eq!(inner_attr(space, "spacing", "line").as_deref(), Some("240"));
    }

    /// Every line of a table, inside and out, is a 1pt black one
    #[test]
    fn table_borders_are_one_point() {
        let document = rendered_docx_part("|===\n|a |b\n|===\n", "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let borders = doc
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "tblBorders")
            .expect("no borders");
        let lines: Vec<(String, String, String)> = borders
            .children()
            .filter(|n| n.is_element())
            .map(|line| {
                let value = |name: &str| {
                    line.attributes()
                        .find(|a| a.name() == name)
                        .map(|a| a.value().to_string())
                        .unwrap_or_default()
                };
                (
                    line.tag_name().name().to_string(),
                    value("sz"),
                    value("color"),
                )
            })
            .collect();
        assert_eq!(lines.len(), 6, "{lines:?}");
        for (side, size, color) in &lines {
            assert_eq!((size.as_str(), color.as_str()), ("8", "000000"), "{side}");
        }
    }

    /// The paragraph styles of a table's cells, in order
    fn cell_styles(adoc: &str) -> Vec<String> {
        docx_paragraphs(adoc)
            .into_iter()
            .filter_map(|p| p.style)
            .filter(|style| style.starts_with("Table"))
            .collect()
    }

    #[rstest]
    #[case::implicit("|===\n|a |b\n\n|c |d\n|===\n", &["Table Header", "Table Header", "Table", "Table"])]
    #[case::asked_for("[%header]\n|===\n|a\n|b\n|===\n", &["Table Header", "Table"])]
    #[case::options("[options=\"header\",cols=\"1\"]\n|===\n|a\n|b\n|===\n", &["Table Header", "Table"])]
    #[case::none("|===\n|a |b\n|c |d\n|===\n", &["Table", "Table", "Table", "Table"])]
    #[case::refused("[%noheader]\n|===\n|a |b\n\n|c |d\n|===\n", &["Table", "Table", "Table", "Table"])]
    fn header_rows_have_their_own_style(#[case] adoc: &str, #[case] expected: &[&str]) {
        assert_eq!(cell_styles(adoc), expected);
    }

    #[test]
    fn table_headers_are_bold_and_single_spaced() {
        let adoc = "[%header]\n|===\n|a\n|===\n";
        let style = style_properties(adoc, "Table Header");
        assert!(
            style.iter().any(|p| p == "b" || p.starts_with("b ")),
            "{style:?}"
        );
        assert!(
            style.contains(&"basedOn val=Table".to_string()),
            "{style:?}"
        );
        assert_eq!(style_line_spacing(adoc, "Table").as_deref(), Some("240"));
    }

    /// A table's title stays on the page with the table
    #[test]
    fn table_titles_keep_with_their_tables() {
        let paragraphs = lines_and_keeps(".One\n|===\n|a\n|===\n");
        assert_eq!(paragraphs[0], ("Table 1. One".to_string(), true));
    }

    /// Table titles are flush left and italic, like the titles of lists and code
    #[test]
    fn table_titles_are_styled_like_block_titles() {
        let title = docx_paragraphs(".One\n|===\n|a\n|===\n").remove(0);
        assert_eq!(title.style.as_deref(), Some("Block Title"));
    }

    /// The line spacing of each paragraph with text: its own, or else its style's, or else
    /// Normal's double spacing
    fn spacing_by_paragraph(adoc: &str) -> Vec<(String, String)> {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let styles = rendered_docx_part(adoc, "word/styles.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let styles = roxmltree::Document::parse(&styles).unwrap();
        let style_line = |id: &str| {
            let mut id = id.to_string();
            loop {
                let style = styles.descendants().find(|n| {
                    n.tag_name().name() == "style" && n.attributes().any(|a| a.value() == id)
                })?;
                if let Some(line) = inner_attr(style, "spacing", "line") {
                    return Some(line);
                }
                id = inner_attr(style, "basedOn", "val")?;
            }
        };
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
            .filter_map(|p| {
                let text: String = p
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                let line = inner_attr(p, "spacing", "line")
                    .or_else(|| style_line(&inner_attr(p, "pStyle", "val")?))
                    .unwrap_or_else(|| "480".to_string());
                (!text.is_empty()).then_some((text, line))
            })
            .collect()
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

    /// The left and right indents of each paragraph with text: its own, or else its style's
    fn indents_by_paragraph(adoc: &str) -> Vec<(String, i32, i32)> {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let styles = rendered_docx_part(adoc, "word/styles.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let styles = roxmltree::Document::parse(&styles).unwrap();
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "p")
            .filter_map(|p| {
                let text: String = p
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                let style = inner_attr(p, "pStyle", "val").and_then(|id| {
                    styles.descendants().find(|n| {
                        n.tag_name().name() == "style" && n.attributes().any(|a| a.value() == id)
                    })
                });
                let side = |name: &str| {
                    inner_attr(p, "ind", name)
                        .or_else(|| inner_attr(style?, "ind", name))
                        .map_or(0, |value| value.parse().unwrap())
                };
                (!text.is_empty()).then(|| (text, side("left"), side("right")))
            })
            .collect()
    }

    /// Everything in an admonition is indented on both sides, and lists, titles and the rest
    /// keep their own indents within that
    #[rstest]
    #[case::unordered("[NOTE]\n====\ntext\n\n.Title\n* a\n** b\n+\nc\n====\n", &[("Title", 720), ("a", 1440), ("b", 2160), ("c", 2160)])]
    #[case::ordered("[NOTE]\n====\ntext\n\n. a\n====\n", &[("a", 1440)])]
    #[case::description("[NOTE]\n====\ntext\n\nt:: a\n====\n", &[("t", 720), ("a", 1440)])]
    #[case::code("[NOTE]\n====\ntext\n\n----\na\n----\n====\n", &[("a", 1440)])]
    fn admonition_contents_are_indented_with_it(
        #[case] adoc: &str,
        #[case] expected: &[(&str, i32)],
    ) {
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

    /// List items in an admonition still hang their bullets
    #[test]
    fn list_items_in_admonitions_hang() {
        let document = rendered_docx_part("[NOTE]\n====\n* a\n====\n", "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let item = doc
            .descendants()
            .find(|n| {
                n.tag_name().name() == "p"
                    && n.descendants().any(|c| c.tag_name().name() == "numPr")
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
    fn attached_blocks_are_indented_to_the_item(
        #[case] adoc: &str,
        #[case] expected: &[(&str, i32)],
    ) {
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
    fn attached_blocks_keep_their_styles(
        #[case] adoc: &str,
        #[case] text: &str,
        #[case] style: &str,
    ) {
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

    /// A captioned image has its caption below it, numbered
    #[test]
    fn figure_captions_are_numbered_below() {
        let image = generate_temp_image();
        let path = image.path().display();
        let adoc =
            format!(".One\nimage::{path}[]\n\nimage::{path}[]\n\n.Two _more_\nimage::{path}[]\n");
        let document = rendered_docx_part(&adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let found: Vec<(String, String)> = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "p")
            .map(|p| {
                let text: String = p
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                let image = p.descendants().any(|n| n.tag_name().name() == "drawing");
                let text = if image { "(image)".to_string() } else { text };
                (inner_attr(p, "pStyle", "val").unwrap_or_default(), text)
            })
            .collect();
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|(s, t)| (s.as_str(), t.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("Figure", "(image)"),
                ("Caption", "Figure 1. One"),
                ("Figure", "(image)"),
                ("Figure", "(image)"),
                ("Caption", "Figure 2. Two more"),
            ]
        );
        for (style, property) in [
            ("Caption", "spacing line=240"),
            ("Figure", "ind firstLine=0"),
        ] {
            let properties = style_properties(&adoc, style);
            assert!(
                properties.contains(&property.to_string()),
                "{style}: {properties:?}"
            );
        }
    }

    /// An image wider than the line is scaled to fit it, and so is one in an indented block
    #[rstest]
    #[case::body("", 9360)]
    #[case::attached("* a\n+\n", 9360 - 720)]
    fn wide_images_are_scaled_down(#[case] before: &str, #[case] twips: u64) {
        let file = tempfile::Builder::new().suffix(".png").tempfile().unwrap();
        image::RgbImage::new(2000, 500).save(file.path()).unwrap();
        let adoc = format!("{before}image::{}[]\n", file.path().display());
        let document = rendered_docx_part(&adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let extent = doc
            .descendants()
            .find(|n| n.tag_name().name() == "extent")
            .expect("no image");
        let size = |name: &str| -> u64 {
            extent
                .attributes()
                .find(|a| a.name() == name)
                .unwrap()
                .value()
                .parse()
                .unwrap()
        };
        // (635 EMU to a twip)
        assert_eq!((size("cx"), size("cy")), (twips * 635, twips * 635 / 4));
    }

    /// Each link in a part of the document: where it goes (an address, or `#` and a bookmark) and
    /// its text
    fn links(adoc: &str) -> Vec<(String, String)> {
        let [document, rels] =
            rendered_docx_parts(adoc, ["word/document.xml", "word/_rels/document.xml.rels"]);
        let doc = roxmltree::Document::parse(&document).unwrap();
        let rels = roxmltree::Document::parse(&rels).unwrap();
        doc.descendants()
            .filter(|n| n.tag_name().name() == "hyperlink")
            .map(|link| {
                let attribute = |name: &str| link.attributes().find(|a| a.name() == name);
                let to = match attribute("anchor") {
                    Some(anchor) => format!("#{}", anchor.value()),
                    None => {
                        let id = attribute("id").expect("a link to nowhere").value();
                        rels.descendants()
                            .find(|n| n.attribute("Id") == Some(id))
                            .and_then(|n| n.attribute("Target"))
                            .expect("no relationship")
                            .to_string()
                    }
                };
                let text = link
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                (to, text)
            })
            .collect()
    }

    #[rstest]
    #[case::bare("See http://x.com/a now.\n", &[("http://x.com/a", "http://x.com/a")])]
    #[case::with_text("See http://x.com[*the* site].\n", &[("http://x.com", "the site")])]
    #[case::macro_link("See link:a.html[].\n", &[("a.html", "a.html")])]
    #[case::query("See http://x.com/?a=1&b=2[q].\n", &[("http://x.com/?a=1&b=2", "q")])]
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

    /// The text of the paragraph each bookmark is in, by the bookmark's name
    fn bookmarks(adoc: &str) -> Vec<(String, String)> {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        doc.descendants()
            .filter(|n| n.tag_name().name() == "bookmarkStart")
            .map(|start| {
                let name = start
                    .attributes()
                    .find(|a| a.name() == "name")
                    .unwrap()
                    .value();
                let text = start
                    .parent()
                    .unwrap()
                    .descendants()
                    .filter(|n| n.tag_name().name() == "t")
                    .filter_map(|n| n.text())
                    .collect();
                (format!("#{name}"), text)
            })
            .collect()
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

    /// Renders to DOCX, returning why it couldn't be
    fn try_render(adoc: &str, base: &std::path::Path) -> Result<(), String> {
        let graph = Parser::new(base.join("doc.adoc"))
            .parse(Scanner::new(adoc))
            .expect("Failed to parse document");
        let temp_docx = NamedTempFile::new().unwrap();
        render_docx(&graph, temp_docx.path()).map_err(|e| e.to_string())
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

    /// A table in a box fits the box, even when it's indented with a list item
    #[test]
    fn tables_in_sidebars_fit_the_box() {
        let document =
            rendered_docx_part("****\n* i\n+\n|===\n|c\n|===\n****\n", "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        let inner = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "tblPr")
            .nth(1)
            .expect("no inner table");
        let number = |tag: &str| -> i32 { inner_attr(inner, tag, "w").unwrap().parse().unwrap() };
        assert_eq!(number("tblW") + number("tblInd"), 9360 - 288);
    }

    /// An image that can't be read as one is an error, not a crash
    #[rstest]
    #[case::svg("x.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>".as_slice())]
    #[case::cut_off_png("x.png", b"\x89PNG\r\n\x1a\n".as_slice())]
    #[case::cut_off_jpeg("x.jpg", b"\xff\xd8\xff".as_slice())]
    #[case::text("x.gif", b"hello".as_slice())]
    fn unreadable_images_are_errors(#[case] name: &str, #[case] contents: &[u8]) {
        let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
        fs::write(dir.path().join(name), contents).unwrap();
        let error = try_render(&format!("image::{name}[]\n"), dir.path()).unwrap_err();
        assert!(
            error.contains("unable to read image") && error.contains(name),
            "{error}"
        );
    }

    /// The bytes are the file that would be written
    #[test]
    fn bytes_are_the_file() {
        let graph = Parser::default()
            .parse(Scanner::new("= T\n\nhttp://x.com[a] b.footnote:[n]\n"))
            .expect("Failed to parse document");
        let mut options = DocxOptions::default();
        options.title_page = true;
        let file = NamedTempFile::new().unwrap();
        render_docx_with(&graph, file.path(), &options).expect("Failed to render docx");
        let bytes = render_docx_to_bytes(&graph, &options).expect("Failed to render docx");
        assert!(bytes == fs::read(file.path()).unwrap(), "the two differ");
    }

    /// What's converted earlier in a process doesn't change a file
    #[test]
    fn conversions_are_reproducible() {
        let image = generate_temp_image();
        let adoc = format!(
            "= T\n\nhttp://x.com[a] http://y.com[b].footnote:[n]\n\nimage::{}[]\n\n* i\n",
            image.path().display()
        );
        let parts = [
            "word/document.xml",
            "word/footnotes.xml",
            "word/_rels/document.xml.rels",
            "word/styles.xml",
            "word/numbering.xml",
        ];
        assert_eq!(
            rendered_docx_parts(&adoc, parts),
            rendered_docx_parts(&adoc, parts)
        );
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

    /// A page break before a box or a table comes before it, not inside or after it
    #[rstest]
    #[case::table("|===\n|c\n|===")]
    #[case::sidebar("****\ns\n****")]
    fn page_breaks_come_before_tables(#[case] block: &str) {
        let adoc = format!("a\n\n<<<\n\n{block}\n\nz\n");
        let document = rendered_docx_part(&adoc, "word/document.xml");
        assert_eq!(document.matches("pageBreakBefore").count(), 1, "{document}");
        assert!(
            document.find("pageBreakBefore").unwrap() < document.find("<w:tbl>").unwrap(),
            "{document}"
        );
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

    /// The order the OOXML schema (ECMA-376) gives the children of the elements whose children we
    /// write; Word can refuse a file that breaks it
    const SCHEMA_ORDER: &[(&str, &str)] = &[
        (
            "pPr",
            "pStyle keepNext keepLines pageBreakBefore numPr spacing ind jc outlineLvl rPr",
        ),
        ("numPr", "ilvl numId"),
        (
            "lvl",
            "start numFmt lvlRestart pStyle isLgl suff lvlText lvlJc pPr rPr",
        ),
        ("tcPr", "tcW gridSpan vMerge tcBorders shd vAlign"),
        ("tblBorders", "top left bottom right insideH insideV"),
        ("tblCellMar", "top left bottom right"),
        (
            "rPr",
            "rStyle rFonts b bCs i iCs color sz szCs highlight u vertAlign",
        ),
        ("style", "name basedOn next qFormat pPr rPr"),
        (
            "tblPr",
            "tblStyle tblW jc tblInd tblBorders tblLayout tblCellMar",
        ),
        (
            "sectPr",
            "headerReference footerReference pgSz pgMar cols docGrid",
        ),
    ];

    #[test]
    fn xml_is_in_schema_order() {
        let adoc = "= T\nA\n\n== H\n\n*_`a`_* #m# ^s^ http://x.com[l].footnote:[*n*]\n\n\
                    <<<\n\n.L\n. one\n+\n|===\n|c\n|===\n\n.S\n****\nb\n****\n\n\
                    NOTE: n\n\n[verse]\nv\n\n'''\n";
        let parts = rendered_docx_parts(
            adoc,
            [
                "word/document.xml",
                "word/styles.xml",
                "word/numbering.xml",
                "word/footnotes.xml",
                "word/header1.xml",
            ],
        );
        let mut problems = vec![];
        for xml in &parts {
            let doc = roxmltree::Document::parse(xml).expect("not XML");
            for element in doc.descendants().filter(|n| n.is_element()) {
                let name = element.tag_name().name();
                let Some((_, order)) = SCHEMA_ORDER.iter().find(|(n, _)| *n == name) else {
                    continue;
                };
                let children: Vec<&str> = element
                    .children()
                    .filter(|n| n.is_element())
                    .map(|n| n.tag_name().name())
                    .collect();
                let order: Vec<&str> = order.split_whitespace().collect();
                let places: Vec<usize> = children
                    .iter()
                    .map(|child| {
                        order
                            .iter()
                            .position(|o| o == child)
                            .unwrap_or_else(|| panic!("no place for {child} in {name}"))
                    })
                    .collect();
                if !places.is_sorted() {
                    problems.push(format!("{name}: {children:?}"));
                }
            }
        }
        problems.sort();
        problems.dedup();
        assert!(problems.is_empty(), "{problems:#?}");
    }

    /// Putting elements in order leaves the text alone
    #[test]
    fn reordering_keeps_text() {
        let adoc = "a < b > c & \"d\"  é 詩\n";
        assert_eq!(paragraph_texts(adoc), ["a < b > c & \"d\"  é 詩"]);
    }

    /// Fonts are set for more than the ASCII characters, so that accented letters and
    /// right-to-left or complex scripts don't fall back to another font
    #[rstest]
    #[case::body("a\n", "Normal", "Times New Roman")]
    #[case::code("----\na\n----\n", "Monospace", "Courier New")]
    #[case::poem("[verse]\na\n", "No Spacing", "Times New Roman")]
    fn fonts_cover_more_than_ascii(#[case] adoc: &str, #[case] style: &str, #[case] font: &str) {
        let properties = style_properties(adoc, style);
        for script in ["ascii", "hAnsi", "cs"] {
            let property = format!("rFonts {script}={font}");
            assert!(properties.contains(&property), "{property}: {properties:?}");
        }
    }

    #[test]
    fn inline_code_fonts_cover_more_than_ascii() {
        let document = rendered_docx_part("`é`\n", "word/document.xml");
        assert!(document.contains(r#"w:hAnsi="Courier New""#), "{document}");
    }

    /// Headings have outline levels, which the navigator and tables of contents go by
    #[rstest]
    #[case::first("== A\n", "Heading 1", "0")]
    #[case::third("== A\n\n=== B\n\n==== C\n", "Heading 3", "2")]
    fn headings_have_outline_levels(#[case] adoc: &str, #[case] style: &str, #[case] level: &str) {
        let properties = style_properties(adoc, style);
        let outline = format!("outlineLvl val={level}");
        assert!(properties.contains(&outline), "{properties:?}");
        let name = format!("name val={}", style.to_lowercase());
        assert!(properties.contains(&name), "{properties:?}");
    }

    /// The document with a title page, and the text of each paragraph up to the end of that
    /// page, `\t` for a tab
    fn title_page(adoc: &str, round: bool) -> (Vec<String>, String) {
        let mut options = DocxOptions::default();
        options.title_page = true;
        options.round_word_count = round;
        let [document] = rendered_docx_parts_with(adoc, &options, ["word/document.xml"]);
        let doc = roxmltree::Document::parse(&document).unwrap();
        let mut lines = vec![];
        for p in doc.descendants().filter(|n| n.tag_name().name() == "p") {
            let text: String = p
                .descendants()
                .filter(|n| n.is_element())
                .filter_map(|n| match n.tag_name().name() {
                    "t" => n.text(),
                    // (not the tab stops in the paragraph's properties)
                    "tab" if n.parent().is_some_and(|r| r.tag_name().name() == "r") => Some("\t"),
                    _ => None,
                })
                .collect();
            lines.push(text);
            // (a section ends with the paragraph that holds its properties)
            if p.descendants().any(|n| n.tag_name().name() == "sectPr") {
                break;
            }
        }
        lines.retain(|line| !line.is_empty());
        (lines, document)
    }

    #[rstest]
    #[case::full(
        "= My Story\nJane Q. Smith <jane@example.com>\n:address: 12 Elm Street\n:address2: Springfield\n:phone: 555 0100\n\nOne two three.\n",
        &["Jane Q. Smith\t5 words", "12 Elm Street", "Springfield", "555 0100", "jane@example.com", "My Story", "by Jane Q. Smith"]
    )]
    #[case::two_authors(
        "= T\nAnn Lee; Bo Day\n\nword\n",
        &["Ann Lee\t2 words", "T", "by Ann Lee and Bo Day"]
    )]
    #[case::three_authors(
        "= T\nAnn Lee; Bo Day; Cy Fox\n\nword\n",
        &["Ann Lee\t2 words", "T", "by Ann Lee, Bo Day and Cy Fox"]
    )]
    #[case::no_author("= T\n\nword\n", &["\t2 words", "T"])]
    fn title_pages(#[case] adoc: &str, #[case] expected: &[&str]) {
        assert_eq!(title_page(adoc, false).0, expected);
    }

    #[rstest]
    #[case::exact(3186, false, "3,187 words")]
    #[case::rounded(3186, true, "about 3,200 words")]
    #[case::rounded_down(1_234_548, true, "about 1,234,500 words")]
    #[case::too_short_to_round(20, true, "21 words")]
    #[case::one(0, false, "1 word")]
    fn title_page_word_counts(#[case] body: usize, #[case] round: bool, #[case] expected: &str) {
        let adoc = format!("= T\n\n{}\n", "w ".repeat(body));
        assert_eq!(title_page(&adoc, round).0[0], format!("\t{expected}"));
    }

    /// The title page is a section of its own, without the running header; the text follows,
    /// numbered from 1, and doesn't repeat the title
    #[test]
    fn title_page_is_its_own_section() {
        let (_, document) = title_page("= T\nJane Smith\n\nbody\n", false);
        let doc = roxmltree::Document::parse(&document).unwrap();
        let sections: Vec<_> = doc
            .descendants()
            .filter(|n| n.tag_name().name() == "sectPr")
            .collect();
        assert_eq!(sections.len(), 2, "{document}");
        let has =
            |n: roxmltree::Node, tag: &str| n.descendants().any(|c| c.tag_name().name() == tag);
        assert!(!has(sections[0], "headerReference"));
        assert!(has(sections[0], "pgMar"));
        assert!(has(sections[1], "headerReference"));
        assert_eq!(
            inner_attr(sections[1], "pgNumType", "start").as_deref(),
            Some("1")
        );
        assert_eq!(document.matches(">T<").count(), 1);
    }

    /// Footnotes and links in the title work on the title page
    #[test]
    fn title_page_titles_keep_their_footnotes_and_links() {
        let mut options = DocxOptions::default();
        options.title_page = true;
        let [footnotes, rels] = rendered_docx_parts_with(
            "= http://x.com[T] footnote:[n]\n\nbody\n",
            &options,
            ["word/footnotes.xml", "word/_rels/document.xml.rels"],
        );
        assert!(footnotes.contains(">n<"), "{footnotes}");
        assert!(rels.contains("http://x.com"), "{rels}");
    }

    /// The running header's text, with `#` where the page number goes
    fn running_header(adoc: &str) -> String {
        let header = rendered_docx_part(adoc, "word/header1.xml");
        let doc = roxmltree::Document::parse(&header).unwrap();
        let text: String = doc
            .descendants()
            .filter(|n| n.is_element())
            .filter_map(|n| match n.tag_name().name() {
                "t" => n.text(),
                "instrText" => Some("#"),
                _ => None,
            })
            .collect();
        // (the page field holds a "1" until a word processor fills it in)
        text.trim_end_matches('1').to_string()
    }

    /// The author's last name goes ahead of the page number, or the full name if there's no
    /// last name apart from it
    #[rstest]
    #[case::first_and_last("= T\nJane Smith\n\ntext\n", "Smith #")]
    #[case::middle_name("= T\nJane Q. Smith <j@example.com>\n\ntext\n", "Smith #")]
    #[case::one_name("= T\nHomer\n\ntext\n", "Homer #")]
    #[case::many_names("= T\nAna de la Cruz Diaz\n\ntext\n", "Ana de la Cruz Diaz #")]
    #[case::first_author("= T\nJane Smith; Sam Lee\n\ntext\n", "Smith #")]
    #[case::no_author("= T\n\ntext\n", "#")]
    #[case::no_header("text\n", "#")]
    fn running_header_names_the_author(#[case] adoc: &str, #[case] expected: &str) {
        assert_eq!(running_header(adoc), expected);
    }

    #[test]
    fn headings_stay_with_the_next_paragraph() {
        let lines = lines_and_keeps("== One\n\ntext\n");
        assert_eq!(
            lines,
            [("One".to_string(), true), ("text".to_string(), false)]
        );
    }

    /// A style's definition, as a list of `element attribute=value`
    fn style_properties(adoc: &str, style_id: &str) -> Vec<String> {
        let styles = rendered_docx_part(adoc, "word/styles.xml");
        let doc = roxmltree::Document::parse(&styles).unwrap();
        let style = doc
            .descendants()
            .find(|n| {
                n.is_element()
                    && n.tag_name().name() == "style"
                    && n.attributes().any(|a| a.value() == style_id)
            })
            .unwrap_or_else(|| panic!("no style {style_id}: {styles}"));
        style
            .descendants()
            .filter(|n| n.is_element())
            .flat_map(|n| {
                let tag = n.tag_name().name();
                let mut properties = vec![tag.to_string()];
                properties.extend(
                    n.attributes()
                        .map(|a| format!("{tag} {}={}", a.name(), a.value())),
                );
                properties
            })
            .collect()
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
    fn table_cells_are_single_spaced() {
        let style = style_properties("|===\n|a\n|===\n", "Table");
        assert!(style.contains(&"spacing line=240".to_string()), "{style:?}");
    }

    #[test]
    fn poems_have_space_below() {
        let lines = lines_and_keeps("[verse]\none\n\nafter\n");
        let texts: Vec<&str> = lines.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(texts, ["one", "", "after"]);
    }

    fn paragraph_texts(adoc: &str) -> Vec<String> {
        docx_paragraphs(adoc).into_iter().map(|p| p.text).collect()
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

    /// A description list's term is bold, with the description a tab in on the next line
    #[test]
    fn description_lists() {
        let paragraphs = docx_paragraphs("x:: a\n");
        assert_eq!(paragraphs[0].style.as_deref(), Some("Definition Term"));
        assert!(style_properties("x:: a\n", "Definition Term").contains(&"b".to_string()));
        assert!(style_properties("x:: a\n", "Definition").contains(&"ind left=720".to_string()));
    }

    /// The text of each footnote in footnotes.xml (not the separators), with `^` where the
    /// note's number goes
    fn footnotes(adoc: &str) -> Vec<String> {
        let xml = rendered_docx_part(adoc, "word/footnotes.xml");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "footnote")
            .filter(|n| !n.attributes().any(|a| a.name() == "type"))
            .map(|note| {
                note.descendants()
                    .filter(|n| n.is_element())
                    .filter_map(|n| match n.tag_name().name() {
                        "footnoteRef" => Some("^"),
                        "t" => n.text(),
                        _ => None,
                    })
                    .collect()
            })
            .collect()
    }

    /// The IDs that the body's footnote references point to
    fn footnote_references(adoc: &str) -> usize {
        let document = rendered_docx_part(adoc, "word/document.xml");
        let doc = roxmltree::Document::parse(&document).unwrap();
        doc.descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "footnoteReference")
            .count()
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

    /// A conversion that fails leaves an existing output file alone, and says what was missing
    #[test]
    fn failed_conversion_keeps_the_output_file() {
        let output = NamedTempFile::new().unwrap();
        fs::write(output.path(), "earlier").unwrap();
        let graph = Parser::new_no_target_resolution(PathBuf::from("a.adoc"))
            .parse(Scanner::new("image::missing.png[]\n"))
            .expect("Failed to parse document");
        let error = render_docx(&graph, output.path()).expect_err("The image is missing");
        assert!(error.to_string().contains("missing.png"), "{error}");
        assert_eq!(fs::read_to_string(output.path()).unwrap(), "earlier");
    }

    /// Like other targets, an image is found from the document's directory, wherever the
    /// conversion runs from
    #[test]
    fn images_are_found_from_the_document() {
        let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
        fs::create_dir(dir.path().join("images")).unwrap();
        fs::copy(
            generate_temp_image().path(),
            dir.path().join("images/a.png"),
        )
        .expect("Unable to copy the image");
        let graph = Parser::new(dir.path().join("doc.adoc"))
            .parse(Scanner::new("image::images/a.png[]\n"))
            .expect("Failed to parse document");
        let output = NamedTempFile::new().unwrap();
        render_docx(&graph, output.path()).expect("Failed to render docx");
    }
}
