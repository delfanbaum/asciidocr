//! Helpers that render DOCX files and read what is in them

use std::fs;
use std::path::PathBuf;

use super::*;
use asciidocr::backends::docx::{DocxOptions, render_docx};
use asciidocr::parser::Parser;
use asciidocr::scanner::Scanner;
use tempfile::NamedTempFile;

/// Renders the given Asciidoc source to docx and returns the text of one XML part (for example
/// `word/settings.xml` or `word/document.xml`) from inside the resulting zip archive.
pub fn rendered_docx_part(adoc: &str, part: &str) -> String {
    let [xml] = rendered_docx_parts(adoc, [part]);
    xml
}

/// Like [`rendered_docx_part`], for parts that have to come from the same rendering, as a
/// document and its relationships do
pub fn rendered_docx_parts<const N: usize>(adoc: &str, parts: [&str; N]) -> [String; N] {
    rendered_docx_parts_with(adoc, &Default::default(), parts)
}

/// Like [`rendered_docx_parts`], with options for the DOCX file
pub fn rendered_docx_parts_with<const N: usize>(
    adoc: &str,
    options: &asciidocr::backends::docx::DocxOptions,
    parts: [&str; N],
) -> [String; N] {
    use std::io::Read;

    let parsed_asg = Parser::new_no_target_resolution(PathBuf::from("tests/data/docx/inline.adoc"))
        .parse(Scanner::new(adoc))
        .expect("Failed to parse document");
    let temp_docx = NamedTempFile::new().unwrap();
    asciidocr::backends::docx::render_docx_with(&parsed_asg, temp_docx.path(), options)
        .expect("Failed to render docx");
    let mut archive = zip::ZipArchive::new(fs::File::open(temp_docx.path()).unwrap())
        .expect("Rendered docx is not a valid zip archive");
    parts.map(|part| {
        let mut xml = String::new();
        archive
            .by_name(part)
            .unwrap_or_else(|_| panic!("{part} not found in docx"))
            .read_to_string(&mut xml)
            .unwrap();
        xml
    })
}

/// A flattened view of one docx run, so tests can compare formatting without caring about XML.
#[derive(Debug, Default, PartialEq, serde::Serialize)]
pub struct RunSummary {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mono: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vert_align: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub line_break: bool,
}

impl RunSummary {
    fn same_formatting(&self, other: &RunSummary) -> bool {
        !self.line_break
            && !other.line_break
            && (
                self.bold,
                self.italic,
                self.mono,
                self.highlight,
                &self.vert_align,
            ) == (
                other.bold,
                other.italic,
                other.mono,
                other.highlight,
                &other.vert_align,
            )
    }
}

/// Renders Asciidoc source to docx and summarizes the runs of every body paragraph.
pub fn rendered_docx_runs(adoc: &str) -> Vec<Vec<RunSummary>> {
    let xml = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&xml).expect("document.xml is not valid XML");
    let named = |n: &roxmltree::Node, name: &str| n.is_element() && n.tag_name().name() == name;
    doc.descendants()
        .filter(|n| named(n, "p"))
        .map(|p| {
            // (a link's runs are its paragraph's too)
            p.children()
                .flat_map(|child| {
                    if named(&child, "hyperlink") {
                        child.children().collect()
                    } else {
                        vec![child]
                    }
                })
                .filter(|r| named(r, "r"))
                .map(|r| {
                    let mut run = RunSummary::default();
                    for prop in r.descendants().filter(|n| n.is_element()) {
                        match prop.tag_name().name() {
                            "b" => run.bold = true,
                            "i" => run.italic = true,
                            "highlight" => run.highlight = true,
                            "rFonts" => {
                                run.mono = prop.attributes().any(|a| a.value() == "Courier New")
                            }
                            "vertAlign" => {
                                run.vert_align =
                                    prop.attributes().next().map(|a| a.value().to_string())
                            }
                            "br" => run.line_break = true,
                            "t" => run.text.push_str(prop.text().unwrap_or_default()),
                            _ => {}
                        }
                    }
                    run
                })
                // adjacent runs with the same formatting look the same, and how the writer splits
                // text into runs (a typographic apostrophe is its own, e.g.) isn't what's tested
                .fold(Vec::<RunSummary>::new(), |mut runs, run| {
                    match runs.last_mut() {
                        Some(last) if last.same_formatting(&run) => last.text.push_str(&run.text),
                        _ => runs.push(run),
                    }
                    runs
                })
        })
        .collect()
}

/// Asserts that the runs rendered from `adoc_fn` (inside tests/data) match the expected JSON.
pub fn assert_rendered_docx_runs_match_expected(adoc_fn: &str, json_fn: &str) {
    let test_dir = PathBuf::from("tests/data/");
    let adoc = fs::read_to_string(test_dir.join(adoc_fn)).expect("Unable to find adoc");
    let expected: Value = serde_json::from_str(
        &fs::read_to_string(test_dir.join(json_fn)).expect("Unable to find expected json"),
    )
    .expect("Expected json is invalid");
    let actual = serde_json::to_value(rendered_docx_runs(&adoc)).unwrap();
    assert_json_eq!(actual, expected);
}

/// A paragraph of the document: its style, text, and list numbering (id and level)
#[derive(Debug, PartialEq)]
pub struct DocxParagraph {
    pub style: Option<String>,
    pub text: String,
    pub numbering: Option<(String, String)>,
}

pub fn val(node: roxmltree::Node, tag: &str) -> Option<String> {
    node.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == tag)
        .and_then(|n| n.attributes().find(|a| a.name() == "val"))
        .map(|a| a.value().to_string())
}

pub fn docx_paragraphs(adoc: &str) -> Vec<DocxParagraph> {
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
pub fn number_format(adoc: &str, num_id: &str, level: &str) -> Option<String> {
    numbering_value(adoc, num_id, level, "numFmt")
}

/// The bullet (or the pattern of the number) of a numbering's level, from numbering.xml
pub fn number_text(adoc: &str, num_id: &str, level: &str) -> Option<String> {
    numbering_value(adoc, num_id, level, "lvlText")
}

/// The number that a numbering's level starts at, from numbering.xml
pub fn number_start(adoc: &str, num_id: &str, level: &str) -> Option<String> {
    numbering_value(adoc, num_id, level, "start")
}

fn numbering_value(adoc: &str, num_id: &str, level: &str, name: &str) -> Option<String> {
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
        n.is_element() && n.tag_name().name() == "lvl" && attr(*n, "ilvl").as_deref() == Some(level)
    })?;
    val(lvl, name)
}

pub fn numbering_of(paragraphs: &[DocxParagraph], text: &str) -> (String, String) {
    paragraphs
        .iter()
        .find(|p| p.text == text)
        .and_then(|p| p.numbering.clone())
        .unwrap_or_else(|| panic!("\"{text}\" is not numbered: {paragraphs:?}"))
}

/// The left indent of each paragraph with this text, from document.xml
pub fn left_indent(adoc: &str, text: &str) -> Option<String> {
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

/// The text of every paragraph, empty ones too, and whether it stays with the next one
pub fn lines_and_keeps(adoc: &str) -> Vec<(String, bool)> {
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

/// The value of an attribute of an element inside a node
pub fn inner_attr(node: roxmltree::Node, tag: &str, name: &str) -> Option<String> {
    node.descendants()
        .find(|n| n.is_element() && n.tag_name().name() == tag)
        .and_then(|n| n.attributes().find(|a| a.name() == name))
        .map(|a| a.value().to_string())
}

/// The line spacing a style sets, in 240ths of a line
pub fn style_line_spacing(adoc: &str, style_id: &str) -> Option<String> {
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

/// The paragraph styles of a table's cells, in order
pub fn cell_styles(adoc: &str) -> Vec<String> {
    docx_paragraphs(adoc)
        .into_iter()
        .filter_map(|p| p.style)
        .filter(|style| style.starts_with("Table"))
        .collect()
}

/// The line spacing of each paragraph with text: its own, or else its style's, or else
/// Normal's double spacing
pub fn spacing_by_paragraph(adoc: &str) -> Vec<(String, String)> {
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

/// The left and right indents of each paragraph with text: its own, or else its style's
pub fn indents_by_paragraph(adoc: &str) -> Vec<(String, i32, i32)> {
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

/// Each link in a part of the document: where it goes (an address, or `#` and a bookmark) and
/// its text
pub fn links(adoc: &str) -> Vec<(String, String)> {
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

/// The text of the paragraph each bookmark is in, by the bookmark's name
pub fn bookmarks(adoc: &str) -> Vec<(String, String)> {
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

/// Renders to DOCX, returning why it couldn't be
pub fn try_render(adoc: &str, base: &std::path::Path) -> Result<(), String> {
    let graph = Parser::new(base.join("doc.adoc"))
        .parse(Scanner::new(adoc))
        .expect("Failed to parse document");
    let temp_docx = NamedTempFile::new().unwrap();
    render_docx(&graph, temp_docx.path()).map_err(|e| e.to_string())
}

/// The document with a title page, and the text of each paragraph up to the end of that
/// page, `\t` for a tab
pub fn title_page(adoc: &str, round: bool) -> (Vec<String>, String) {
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

/// The running header's text, with `#` where the page number goes
pub fn running_header(adoc: &str) -> String {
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

/// A style's definition, as a list of `element attribute=value`
pub fn style_properties(adoc: &str, style_id: &str) -> Vec<String> {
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

pub fn paragraph_texts(adoc: &str) -> Vec<String> {
    docx_paragraphs(adoc).into_iter().map(|p| p.text).collect()
}

/// The text of each footnote in footnotes.xml (not the separators), with `^` where the
/// note's number goes
pub fn footnotes(adoc: &str) -> Vec<String> {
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
pub fn footnote_references(adoc: &str) -> usize {
    let document = rendered_docx_part(adoc, "word/document.xml");
    let doc = roxmltree::Document::parse(&document).unwrap();
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "footnoteReference")
        .count()
}
