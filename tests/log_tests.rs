pub mod common;
use std::sync::{Mutex, MutexGuard, OnceLock};

use asciidocr::{parser::Parser, scanner::Scanner};
use common::{assert_parsed_doc_matches_expected_asg, assert_rendered_htmlbook_matches_expected};
use logtest::Logger;
use rstest::rstest;

/// `Logger::start` can only be called once per process, so the tests share one logger, and the
/// lock keeps them from running at the same time. Anything logged by earlier tests is discarded.
static LOGGER: OnceLock<Mutex<Logger>> = OnceLock::new();

fn logger() -> MutexGuard<'static, Logger> {
    let mut logger = LOGGER
        .get_or_init(|| Mutex::new(Logger::start()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    while logger.pop().is_some() {}
    logger
}

#[test]
fn test_missing_references_warns() {
    let mut logger = logger();
    let fn_pattern = "documents/references-missing";
    let adoc_fn = format!("{}.adoc", fn_pattern);
    let asg_json_fn = format!("{}.json", fn_pattern);
    assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn);
    let log_str = logger.by_ref().last().unwrap().args().to_owned();
    assert!(log_str.contains("Unable to find xref:"));
}

#[test]
fn test_include_turned_off_warns() {
    let mut logger = logger();
    let mut parser = Parser::default();
    parser.read_includes = false;
    parser
        .parse(Scanner::new("\ninclude::part.adoc[]\n"))
        .expect("Failed to parse");
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .map(|record| record.args().to_owned())
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w == "Line 2: Includes are turned off; skipping part.adoc"),
        "{warnings:?}"
    );
}

#[cfg(feature = "docx")]
#[test]
fn test_docx_skipped_image_warns() {
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
    let mut logger = logger();
    let graph = Parser::new_no_target_resolution(std::path::PathBuf::new())
        .parse(Scanner::new("\nimage::picture.png[]\n"))
        .expect("Failed to parse");
    let mut options = DocxOptions::default();
    options.skip_images = true;
    render_docx_to_bytes(&graph, &options).expect("Failed to render");
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .map(|record| record.args().to_owned())
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w == "Line 2: Images are not being read; leaving out picture.png"),
        "{warnings:?}"
    );
}

/// A missing image doesn't stop the document: it is reported, and keeps its caption
#[cfg(feature = "docx")]
#[test]
fn test_docx_missing_image_warns() {
    use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
    let mut logger = logger();
    let graph = Parser::new(std::path::PathBuf::from("doc.adoc"))
        .parse(Scanner::new("\n.A chart\nimage::no-such-picture.png[]\n"))
        .expect("Failed to parse");
    render_docx_to_bytes(&graph, &DocxOptions::default()).expect("Failed to render");
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .map(|record| record.args().to_owned())
        .collect();
    assert!(
        warnings.iter().any(|w| {
            w.starts_with("Line 3: Unable to read image \"no-such-picture.png\": ")
                && w.ends_with("; leaving it out")
        }),
        "{warnings:?}"
    );
}

/// An xref to a generated section id finds it
#[test]
fn test_xref_to_generated_id_does_not_warn() {
    let mut logger = logger();
    common::parsed_asg("== My Section\n\nSee <<_my_section>>.\n");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        !warnings.iter().any(|w| w.contains("Unable to find xref")),
        "{warnings:?}"
    );
}

/// A `= Title` after content is kept, and reported; so are attributes above the document title,
/// which are ignored, and what isn't an attribute in a link that has some
#[rstest]
#[case::level_zero_section(
    "text\n\n= One\n",
    "Line 3: Level 0 headings are only allowed at the top of a document"
)]
#[case::attributes_above_title(
    "[[top]]\n= Title\n",
    "Line 2: Attributes above the document title are not supported"
)]
#[case::link_text_with_an_equals_sign(
    "a\nhttps://x.com[E=mc2]\n",
    "Line 2: Ignoring \"E=mc2\" in a link's attributes (if it is part of the text, put the text in quotes)"
)]
#[case::link_text_with_a_comma(
    "https://x.com[a, b,role=r]\n",
    "Line 1: Ignoring \"b\" in a link's attributes"
)]
fn test_title_problems_warn(#[case] adoc: &str, #[case] expected: &str) {
    let mut logger = logger();
    common::parsed_asg(adoc);
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings.iter().any(|w| w.contains(expected)),
        "{warnings:?}"
    );
}

/// Problems the conversion carries on from are reported
#[rstest]
#[case::invalid_level_offset(
    "x\n\n:leveloffset: y\n",
    "Line 3: Invalid leveloffset \"y\"; using 0"
)]
#[case::level_out_of_range(
    "x\n\n:leveloffset: 9\n\n== A\n",
    "Line 5: Heading level 10 is out of range; using 5"
)]
#[case::level_below_zero(
    "x\n\n:leveloffset: -1\n\n== A\n",
    "Line 5: Level 0 headings are only allowed at the top of a document"
)]
#[case::toc(
    "x\n\ntoc::[]\n",
    "Line 3: The toc:: block macro does nothing without \":toc: macro\" in the document header"
)]
#[case::audio("audio::a.mp3[]\n", "Line 1: The audio:: block macro is not supported")]
#[case::video(
    "video::https://example.com/v[width=1]\n",
    "Line 1: The video:: block macro is not supported"
)]
#[case::stem(
    "[stem]\n++++\nx\n++++\n",
    "Line 1: Equations ([stem]) are not supported"
)]
fn test_recoverable_problems_warn(#[case] adoc: &str, #[case] expected: &str) {
    let mut logger = logger();
    common::parsed_asg(adoc);
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings.iter().any(|w| w.contains(expected)),
        "{warnings:?}"
    );
}

/// A book's parts are level 0 sections, so they aren't reported
#[test]
fn test_book_part_does_not_warn() {
    let mut logger = logger();
    common::parsed_asg("= Book\n:doctype: book\n\n= Part\n\ntext\n");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        !warnings.iter().any(|w| w.contains("Level 0")),
        "{warnings:?}"
    );
}

#[test]
fn test_title_on_paragraph_warns() {
    let mut logger = logger();
    assert_rendered_htmlbook_matches_expected(
        "htmlbook/paragraph-title-dropped.adoc",
        "htmlbook/paragraph-title-dropped.html",
    );
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Line 3") && w.contains("Titles on paragraphs are not supported")),
        "expected a paragraph title warning, got: {warnings:?}"
    );
}

#[test]
fn test_title_on_list_warns() {
    let mut logger = logger();
    assert_rendered_htmlbook_matches_expected(
        "htmlbook/list-title-not-rendered.adoc",
        "htmlbook/list-title-not-rendered.html",
    );
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings.iter().any(|w| w.contains("Line 2")
            && w.contains("Titles on lists are not rendered by the HTMLBook backend yet")),
        "expected a list title warning, got: {warnings:?}"
    );
}

#[test]
fn test_missing_block_image_target_warns_and_renders() {
    let mut logger = logger();
    let adoc = ".Figure Title\nimage::does-not-exist.png[Alt]\n\nAfter.\n";
    // unlike the shared helpers, this parser resolves targets
    let asg = Parser::new(std::env::current_dir().unwrap())
        .parse(Scanner::new(adoc))
        .expect("a missing image target should not abort parsing");
    let json = serde_json::to_string(&asg).unwrap();
    assert!(
        json.contains("does-not-exist.png"),
        "image block missing: {json}"
    );
    assert!(
        json.contains("After."),
        "following paragraph missing: {json}"
    );
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Line 2") && w.contains("Unable to resolve target")),
        "expected a missing target warning, got: {warnings:?}"
    );
}

#[test]
fn test_missing_inline_image_target_warns_and_renders() {
    let mut logger = logger();
    let adoc = "Some text image:does-not-exist.png[Alt] more text.\n";
    // unlike the shared helpers, this parser resolves targets
    let asg = Parser::new(std::env::current_dir().unwrap())
        .parse(Scanner::new(adoc))
        .expect("a missing image target should not abort parsing");
    let json = serde_json::to_string(&asg).unwrap();
    assert!(
        json.contains("does-not-exist.png"),
        "inline image missing: {json}"
    );
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Line 1") && w.contains("Unable to resolve target")),
        "expected a missing target warning, got: {warnings:?}"
    );
}

#[cfg(feature = "docx")]
#[test]
fn test_docx_image_in_text_warns() {
    let mut logger = logger();
    common::rendered_docx_runs("a\n\nb image:c.png[d] e\n");
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .filter(|record| record.level() == log::Level::Warn)
        .map(|record| record.args().to_owned())
        .collect();
    assert_eq!(
        warnings,
        ["Line 3: Images in text can't be in DOCX files yet; leaving out c.png"]
    );
}

/// The docx backend writes footnotes as footnotes, so there's nothing to warn about
#[cfg(feature = "docx")]
#[test]
fn test_docx_footnotes_do_not_warn() {
    let mut logger = logger();
    common::rendered_docx_runs("Some text.\n\nA footnote:[With *bold* and plain text.] here.\n");
    while let Some(record) = logger.pop() {
        assert!(
            record.level() > log::Level::Warn || !record.args().contains("Footnote"),
            "{}",
            record.args()
        );
    }
}

/// A delimited block with no closing delimiter is reported
#[rstest]
#[case::parent("====\ntext\n", "Line 1: Delimited block is never closed")]
#[case::table("a\n\n|===\n|b\n", "Line 3: Delimited block is never closed")]
#[case::leaf("----\ntext\n", "Line 1: Delimited block is never closed")]
#[case::comment("////\ntext\n", "Line 1: Delimited block is never closed")]
#[case::leaf_inside("====\n----\ntext\n", "Line 2: Delimited block is never closed")]
#[case::parent_inside(
    "****\n====\ntext\n****\n",
    "Line 2: Delimited block is never closed; it ends with the block around it"
)]
fn test_unclosed_blocks_warn(#[case] adoc: &str, #[case] expected: &str) {
    let mut logger = logger();
    common::parsed_asg(adoc);
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings.iter().any(|w| w.contains(expected)),
        "{warnings:?}"
    );
}

/// A table's `cols` that can't be read is reported
#[test]
fn test_unreadable_cols_warns() {
    let mut logger = logger();
    common::parsed_asg("[cols=\"x\"]\n|===\n|a |b\n|===\n");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Line 2: Invalid cols \"x\"")),
        "{warnings:?}"
    );
}

/// An include that leads back to a file being included is reported
#[test]
fn test_recursive_include_warns() {
    let mut logger = logger();
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    let adoc = "include::a.adoc[]\n";
    std::fs::write(dir.path().join("a.adoc"), adoc).expect("Unable to write a file");
    Parser::new(dir.path().join("a.adoc"))
        .parse(Scanner::new(adoc))
        .expect("Failed to parse document");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("Line 1: a.adoc includes itself; skipping the include")),
        "{warnings:?}"
    );
}

/// Only articles and books are supported; other document types are reported
#[rstest]
#[case::manpage(
    "= T\n:doctype: manpage\n\nx\n",
    "Line 2: The \"manpage\" document type"
)]
#[case::wrong_case(":doctype: Book\n\nx\n", "Line 1: The \"Book\" document type")]
fn test_unsupported_doctype_warns(#[case] adoc: &str, #[case] message: &str) {
    let mut logger = logger();
    common::parsed_asg(adoc);
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(warnings.iter().any(|w| w.contains(message)), "{warnings:?}");
}

/// A `:doctype:` after the header doesn't make a book, so its parts are still reported
#[test]
fn test_late_book_doctype_still_reports_parts() {
    let mut logger = logger();
    common::parsed_asg("= T\n\ntext\n\n:doctype: book\n\n= Part\n");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    assert!(
        warnings.iter().any(|w| w.contains("Level 0 headings")),
        "{warnings:?}"
    );
}

/// Like Asciidoctor, a part with no chapter (or other section) in it is reported
#[test]
fn test_empty_part_warns() {
    let mut logger = logger();
    common::parsed_asg("= Book\n:doctype: book\n\n= One\n\ntext\n\n= Two\n\n== C\n\n= Three\n");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        warnings.push(record.args().to_owned());
    }
    let parts: Vec<_> = warnings.iter().filter(|w| w.contains("A part")).collect();
    assert_eq!(
        parts,
        [
            "Line 4: A part must have at least one section",
            "Line 12: A part must have at least one section"
        ]
    );
}

/// Conditional directives that don't do what they say are reported
#[rstest]
#[case::unclosed(
    "ifdef::a[]\nx\n",
    "Line 1: ifdef::a[] is never closed; it runs to the end of the file"
)]
#[case::stray(
    "a\n\nendif::[]\n",
    "Line 3: endif::[] doesn't end a conditional; ignoring it"
)]
#[case::mismatched(
    "ifndef::a[]\nx\nendif::b[]\nendif::a[]\n",
    "Line 3: endif::b[] doesn't end a conditional; ignoring it"
)]
#[case::no_name(
    "ifdef::[]\nx\n",
    "Line 1: ifdef::[] isn't a valid directive; ignoring it"
)]
#[case::malformed_ifeval(
    "a\n\nifeval::[1 = 2]\nx\nendif::[]\n",
    "Line 3: ifeval::[1 = 2] isn't a comparison; leaving out the text it holds"
)]
#[case::in_a_literal_cell(
    "|===\nl|x\nendif::[]\ny\n|===\n",
    "Line 3: endif::[] doesn't end a conditional; ignoring it"
)]
#[case::in_a_literal_column(
    "[cols=\"1l\"]\n|===\n|x\nendif::[]\ny\n|===\n",
    "Line 4: endif::[] doesn't end a conditional; ignoring it"
)]
#[case::after_a_conditional_on_a_literal_cell_first_line(
    "|===\nl|ifdef::x[]\ny\nendif::[]\n|===\n",
    "Line 4: endif::[] doesn't end a conditional; ignoring it"
)]
#[case::second_in_an_asciidoc_cell(
    "|===\na|ifdef::x[]\ny\nendif::[]\nz\nendif::[]\n|===\n",
    "Line 6: endif::[] doesn't end a conditional; ignoring it"
)]
fn test_conditionals_warn(#[case] adoc: &str, #[case] expected: &str) {
    let mut logger = logger();
    common::parsed_asg(adoc);
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        if record.level() == log::Level::Warn {
            warnings.push(record.args().to_owned());
        }
    }
    assert_eq!(warnings, [expected]);
}

/// Images are looked for in `:imagesdir:`, from the document's directory, and not if it's a URL
#[test]
fn test_missing_images_with_an_images_directory() {
    let mut logger = logger();
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    for folder in ["images", "chapters"] {
        std::fs::create_dir(dir.path().join(folder)).expect("Unable to make a directory");
    }
    std::fs::write(dir.path().join("images/a.png"), "").expect("Unable to write a file");
    std::fs::write(
        dir.path().join("chapters/one.adoc"),
        "image::a.png[]\n\nimage::missing.png[]\n",
    )
    .expect("Unable to write a file");
    let adoc = ":imagesdir: images\n\ninclude::chapters/one.adoc[]\n\n\
                :imagesdir: https://example.com\n\nimage::b.png[] \n";
    Parser::new(dir.path().join("main.adoc"))
        .parse(Scanner::new(adoc))
        .expect("Failed to parse document");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        if record.args().contains("Unable to resolve target") {
            warnings.push(record.args().to_owned());
        }
    }
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("images/missing.png"), "{warnings:?}");
}

/// An included file's images are looked for from the main document's directory, where the output
/// has them, and not from the included file's
#[test]
fn test_missing_images_in_an_included_file() {
    let mut logger = logger();
    let dir = tempfile::tempdir().expect("Unable to make a temporary directory");
    std::fs::create_dir(dir.path().join("chapters")).expect("Unable to make a directory");
    for image in ["book.png", "chapters/chapter.png"] {
        std::fs::write(dir.path().join(image), "").expect("Unable to write a file");
    }
    std::fs::write(
        dir.path().join("chapters/one.adoc"),
        "image::book.png[]\n\nimage::chapter.png[]\n\nAn image:book.png[] and image:chapter.png[]\n",
    )
    .expect("Unable to write a file");
    Parser::new(dir.path().join("main.adoc"))
        .parse(Scanner::new("include::chapters/one.adoc[]\n"))
        .expect("Failed to parse document");
    let mut warnings = vec![];
    while let Some(record) = logger.pop() {
        if record.args().contains("Unable to resolve target") {
            warnings.push(record.args().to_owned());
        }
    }
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(
        warnings.iter().all(|w| w.contains("\"chapter.png\"")),
        "{warnings:?}"
    );
}

/// Attributes that each repeat the last one's value can't fill the memory
#[test]
fn test_attribute_values_have_a_limit() {
    let mut logger = logger();
    let mut adoc = String::from(":a0: éééééééééé\n");
    for level in 1..=8 {
        let references = format!("{{a{}}}", level - 1).repeat(10);
        adoc.push_str(&format!(":a{level}: {references}\n"));
    }
    adoc.push_str("\n{a8}\n");
    let text = common::parsed_text(&adoc);
    assert!(
        text.starts_with("ééé") && text.len() <= 4096,
        "{}",
        text.len()
    );
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .map(|record| record.args().to_owned())
        .collect();
    assert!(
        warnings
            .iter()
            .any(|w| w == "Line 4: Attribute value is too long; keeping its first 4096 bytes"),
        "{warnings:?}"
    );
}

/// A value that is that long as it's written is kept
#[test]
fn test_long_attribute_values_are_kept() {
    let value = "a".repeat(5000);
    let text = common::parsed_text(&format!(":long: {value}\n\n{{long}}\n"));
    assert_eq!(text, value);
}

#[test]
fn test_conditionals_nested_too_deeply_warn() {
    let mut logger = logger();
    let depth = 200;
    let adoc = format!(
        ":x:\n\n{}deep\n{}",
        "ifdef::x[]\n".repeat(depth),
        "endif::[]\n".repeat(depth)
    );
    common::parsed_asg_with_timeout(&adoc);
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .map(|record| record.args().to_owned())
        .collect();
    let expected = "ifdef::x[] is nested too deeply; leaving out the text it holds";
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("Line ") && w.ends_with(expected)),
        "{warnings:?}"
    );
}

/// A reference to something that isn't there is reported with its line
#[rstest]
#[case::attribute("a\nb {nope}\n", "Line 2: Missing document attribute: nope")]
#[case::attribute_in_a_target(
    "a\n\nlink:{nope}/x[b]\n",
    "Line 3: Missing document attribute: nope"
)]
#[case::attribute_in_reference_text(
    "a\n\n[#x,reftext={nope} b]\nc\n\n<<x>>\n",
    "Line 3: Missing document attribute: nope"
)]
#[case::cross_reference("a\n\nb\nc *<<nope>>*\n", "Line 4: Unable to find xref: nope")]
#[case::title("a\n\n<<No title>>\n", "Line 3: Unable to find xref: No title")]
fn test_missing_references_have_a_line(#[case] adoc: &str, #[case] expected: &str) {
    let mut logger = logger();
    common::parsed_asg(adoc);
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .map(|record| record.args().to_owned())
        .collect();
    assert!(warnings.iter().any(|w| w == expected), "{warnings:?}");
}

/// Braces that can't hold an attribute's name are only braces
#[rstest]
#[case::empty("`println!(\"{}\")` {}\n")]
#[case::hyphens("{-} {--x}\n")]
fn test_braces_without_a_name_do_not_warn(#[case] adoc: &str) {
    let mut logger = logger();
    let html = common::render_asciidoctor_embedded_from_str(adoc);
    assert!(
        html.contains(adoc.trim().rsplit(' ').next().unwrap()),
        "{html}"
    );
    assert!(!std::iter::from_fn(|| logger.pop()).any(|record| record.args().contains("attribute")));
}

#[test]
fn test_list_start_that_is_not_a_number_warns() {
    let mut logger = logger();
    Parser::new_no_target_resolution(Default::default())
        .parse(Scanner::new("text\n\n[start=x]\n. a\n"))
        .unwrap();
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .filter(|record| record.level() == log::Level::Warn)
        .map(|record| record.args().to_owned())
        .collect();
    assert_eq!(
        warnings,
        ["Line 3: A list's start must be a number, not \"x\""]
    );
}

#[test]
fn test_table_cell_that_is_too_wide_warns() {
    let mut logger = logger();
    Parser::new_no_target_resolution(Default::default())
        .parse(Scanner::new("|===\n|a |b\n3+|c\n|===\n"))
        .unwrap();
    let warnings: Vec<String> = std::iter::from_fn(|| logger.pop())
        .filter(|record| record.level() == log::Level::Warn)
        .map(|record| record.args().to_owned())
        .collect();
    assert_eq!(
        warnings,
        ["Line 3: A table cell spans more columns than are left in its row"]
    );
}
