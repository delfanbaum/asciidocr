//! The file as a whole: its parts, styles and XML

use std::fs;
use std::path::PathBuf;

use crate::common::docx::*;
use crate::common::{generate_temp_image, rendered_docx_part, rendered_docx_parts};
use asciidocr::backends::docx::{DocxOptions, render_docx, render_docx_to_bytes, render_docx_with};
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
