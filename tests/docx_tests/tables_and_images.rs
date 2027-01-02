//! Tables, images and their captions

use std::{
    fs,
    io::{Cursor, Read},
};

use crate::common::docx::*;
use crate::common::{generate_temp_image, rendered_docx_part};
use asciidocr::backends::docx::{DocxOptions, render_docx, render_docx_to_bytes};
use asciidocr::parser::Parser;
use asciidocr::scanner::Scanner;
use rstest::rstest;
use tempfile::NamedTempFile;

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

/// Table titles are written above their tables, and numbered
#[test]
fn table_titles_are_numbered() {
    let paragraphs = docx_paragraphs(".One\n|===\n|a\n|===\n\n.Two _more_\n|===\n|b\n|===\n");
    let texts: Vec<&str> = paragraphs.iter().map(|p| p.text.trim()).collect();
    assert_eq!(texts, ["Table 1. One", "a", "Table 2. Two more", "b"]);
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

#[rstest]
#[case::implicit("|===\n|a |b\n\n|c |d\n|===\n", &["Table Header", "Table Header", "Table", "Table"])]
#[case::asked_for("[%header]\n|===\n|a\n|b\n|===\n", &["Table Header", "Table"])]
#[case::options("[options=\"header\",cols=\"1\"]\n|===\n|a\n|b\n|===\n", &["Table Header", "Table"])]
#[case::footer("[%footer]\n|===\n|a\n|b\n|===\n", &["Table", "Table Header"])]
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

/// An image with a `link=` is in a link, and is still in the file
#[rstest]
#[case::body("")]
#[case::list("* a\n+\n")]
#[case::admonition("[NOTE]\n====\n")]
fn images_can_be_links(#[case] before: &str) {
    let image = generate_temp_image();
    let path = image.path().display();
    let end = if before.contains("====") {
        "====\n"
    } else {
        ""
    };
    let adoc = format!(
        "{before}.One\nimage::{path}[link=\"https://example.com?a=b&c=d\"]\n{end}\nimage::{path}[]\n"
    );
    assert_eq!(
        links(&adoc),
        [("https://example.com?a=b&c=d".to_string(), String::new())]
    );
    let [document, rels] =
        rendered_docx_parts(&adoc, ["word/document.xml", "word/_rels/document.xml.rels"]);
    let document = roxmltree::Document::parse(&document).unwrap();
    let rels = roxmltree::Document::parse(&rels).unwrap();
    let pictures: Vec<(&str, bool)> = document
        .descendants()
        .filter(|n| n.tag_name().name() == "blip")
        .map(|blip| {
            let id = blip.attributes().find(|a| a.name() == "embed");
            let is_link = blip.ancestors().any(|n| n.tag_name().name() == "hyperlink");
            (id.expect("no picture").value(), is_link)
        })
        .collect();
    assert_eq!(
        pictures
            .iter()
            .map(|(_, is_link)| *is_link)
            .collect::<Vec<_>>(),
        [true, false]
    );
    for (id, _) in pictures {
        let target = rels.descendants().find(|n| n.attribute("Id") == Some(id));
        let target = target.and_then(|n| n.attribute("Target"));
        assert!(target.is_some_and(|target| target.starts_with("media/")));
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

/// A table in a box fits the box, even when it's indented with a list item
#[test]
fn tables_in_sidebars_fit_the_box() {
    let document = rendered_docx_part("****\n* i\n+\n|===\n|c\n|===\n****\n", "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let inner = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "tblPr")
        .nth(1)
        .expect("no inner table");
    let number = |tag: &str| -> i32 { inner_attr(inner, tag, "w").unwrap().parse().unwrap() };
    assert_eq!(number("tblW") + number("tblInd"), 9360 - 288);
}

/// An image that can't be read as one is left out, not a crash or a failed document
#[rstest]
#[case::svg("x.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>".as_slice())]
#[case::cut_off_png("x.png", b"\x89PNG\r\n\x1a\n".as_slice())]
#[case::cut_off_jpeg("x.jpg", b"\xff\xd8\xff".as_slice())]
#[case::text("x.gif", b"hello".as_slice())]
fn unreadable_images_are_left_out(#[case] name: &str, #[case] contents: &[u8]) {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    fs::write(dir.path().join(name), contents).unwrap();
    try_render(&format!("image::{name}[]\n\nAfter.\n"), dir.path()).expect("no document");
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

#[test]
fn table_cells_are_single_spaced() {
    let style = style_properties("|===\n|a\n|===\n", "Table");
    assert!(style.contains(&"spacing line=240".to_string()), "{style:?}");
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

/// An image's path can be written as in a URL, or have a character reference in it. A file that
/// has the name as it is written comes first
#[rstest]
#[case::as_written("a%23b.png", "a%23b.png")]
#[case::url("a%23b%20c.png", "a#b c.png")]
#[case::reference("a&amp;b.png", "a&b.png")]
fn images_are_found_by_encoded_names(#[case] target: &str, #[case] name: &str) {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    fs::copy(generate_temp_image().path(), dir.path().join(name)).unwrap();
    let graph = Parser::new(dir.path().join("doc.adoc"))
        .parse(Scanner::new(&format!("image::{target}[]\n")))
        .expect("Failed to parse document");
    let file = render_docx_to_bytes(&graph, &DocxOptions::default()).unwrap();
    let archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    assert!(
        archive
            .file_names()
            .any(|name| name.unwrap().starts_with("word/media/")),
        "the image was left out"
    );
}

/// With images skipped, a file that is there isn't read; its caption stays
#[test]
fn images_can_be_skipped() {
    let image = generate_temp_image();
    let adoc = format!(
        ".A caption\nimage::{}[]\n\nAfter.\n",
        image.path().display()
    );
    let graph = Parser::new_no_target_resolution(Default::default())
        .parse(Scanner::new(&adoc))
        .expect("Failed to parse document");
    let mut options = DocxOptions::default();
    options.skip_images = true;
    let file = render_docx_to_bytes(&graph, &options).expect("Failed to render docx");
    let mut archive = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    assert!(
        !archive
            .file_names()
            .any(|name| name.unwrap().starts_with("word/media/")),
        "an image was embedded"
    );
    let mut document = String::new();
    archive
        .by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut document)
        .unwrap();
    assert!(!document.contains("<w:drawing"), "{document}");
    assert!(document.contains("A caption"), "{document}");
}

#[test]
fn test_table_cell_paragraphs() {
    let runs = rendered_docx_runs("|===\n|one\n\ntwo\n|===\n");
    let text: Vec<String> = runs
        .iter()
        .map(|runs| runs.iter().map(|run| run.text.as_str()).collect())
        .filter(|text: &String| !text.is_empty())
        .collect();
    assert_eq!(text, ["one", "two"]);
}

/// `:imagesdir:` is where images are found from, also those in a file from another directory
#[test]
fn images_are_found_in_the_images_directory() {
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    fs::create_dir(dir.path().join("images")).unwrap();
    fs::create_dir(dir.path().join("chapters")).unwrap();
    fs::copy(
        generate_temp_image().path(),
        dir.path().join("images/a.png"),
    )
    .expect("Unable to copy the image");
    fs::write(dir.path().join("chapters/one.adoc"), "image::a.png[]\n").unwrap();
    let graph = Parser::new(dir.path().join("doc.adoc"))
        .parse(Scanner::new(
            ":imagesdir: images\n\ninclude::chapters/one.adoc[]\n",
        ))
        .expect("Failed to parse document");
    let bytes = render_docx_to_bytes(&graph, &DocxOptions::default()).expect("Failed to render");
    let archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let pictures = archive.file_names().filter(|name| {
        name.as_ref()
            .is_ok_and(|name| name.starts_with("word/media/") && !name.ends_with('/'))
    });
    assert_eq!(pictures.count(), 1);
}

/// A table whose `cols` has widths is as wide as the text (9360 twentieths of a point), and its
/// columns share it
#[rstest]
#[case::shares("3,1", &["7020", "2340"])]
#[case::automatic("~,25%", &["7020", "2340"])]
fn columns_have_their_widths(#[case] cols: &str, #[case] expected: &[&str]) {
    let adoc = format!("[cols=\"{cols}\"]\n|===\n|a |b\n|===\n");
    let document = rendered_docx_part(&adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let widths = |tag: &str| -> Vec<String> {
        doc.descendants()
            .filter(|node| node.tag_name().name() == tag)
            .filter_map(|node| node.attributes().find(|a| a.name() == "w"))
            .map(|width| width.value().to_string())
            .collect()
    };
    assert_eq!(widths("gridCol"), expected);
    assert_eq!(widths("tcW"), expected);
}

/// A cell that spans columns takes them, and one that spans rows goes on in the rows below
#[test]
fn cells_span_columns_and_rows() {
    let adoc = "|===\n2+|a .2+|b\n|c |d\n|===\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let cells: Vec<_> = doc
        .descendants()
        .filter(|node| node.tag_name().name() == "tc")
        .map(|cell| {
            (
                inner_attr(cell, "gridSpan", "val"),
                inner_attr(cell, "vMerge", "val"),
            )
        })
        .collect();
    let value = |value: &str| Some(value.to_string());
    let expected = [
        (value("2"), None),
        (None, value("restart")),
        (None, None),
        (None, None),
        (None, value("continue")),
    ];
    assert_eq!(cells, expected);
}

#[test]
fn cells_have_their_alignment_and_style() {
    let adoc = "|===\n^.^|a >.>h|b |c\n|===\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let cells: Vec<_> = doc
        .descendants()
        .filter(|node| node.tag_name().name() == "tc")
        .map(|cell| {
            (
                inner_attr(cell, "jc", "val"),
                inner_attr(cell, "vAlign", "val"),
            )
        })
        .collect();
    let value = |value: &str| Some(value.to_string());
    let expected = [
        (value("center"), value("center")),
        (value("right"), value("bottom")),
        (None, None),
    ];
    assert_eq!(cells, expected);
    assert_eq!(cell_styles(adoc), ["Table", "Table Header", "Table"]);
}

/// An AsciiDoc cell has its blocks' paragraphs (and tables) in it, and a literal one its lines
#[test]
fn cells_hold_blocks_and_literal_text() {
    let adoc = "|===\na|* x\n\ny\n\n****\nboxed\n****\nl|  a\n b\n|===\n";
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    let has = |node: &roxmltree::Node, name: &str| {
        node.children()
            .filter(|child| child.tag_name().name() == name)
            .count()
    };
    let cells: Vec<_> = doc
        .descendants()
        .filter(|node| node.tag_name().name() == "tc")
        .collect();
    assert_eq!(cells.len(), 3);
    assert_eq!(has(&cells[0], "tbl"), 1);
    // the two paragraphs, and the one that has to come after a table
    assert_eq!(has(&cells[0], "p"), 3);
    let breaks = cells[2]
        .descendants()
        .filter(|node| node.tag_name().name() == "br");
    assert_eq!(breaks.count(), 1);
    let text: String = cells[2]
        .descendants()
        .filter(|node| node.is_text())
        .filter_map(|node| node.text())
        .collect();
    assert_eq!(text, "  a b");
}
