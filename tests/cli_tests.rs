//! Tests that run the `asciidocr` binary itself, to check the pieces the library tests do not
//! reach: reading from files and stdin, where the output goes, the command-line options, and exit
//! codes.

use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
    process::{Command, Output, Stdio},
};

use rstest::rstest;
use tempfile::{TempDir, tempdir};

/// Runs `asciidocr` with the given arguments, feeding it `input` on stdin
fn run_asciidocr(args: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_asciidocr"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("Unable to start asciidocr");
    // a run that fails early can exit before reading its input
    match child
        .stdin
        .take()
        .expect("No stdin")
        .write_all(input.as_bytes())
    {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => panic!("Unable to write to stdin: {e}"),
        _ => {}
    }
    child.wait_with_output().expect("asciidocr did not finish")
}

/// Runs `asciidocr` with the given arguments in `dir`, with nothing on stdin
fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asciidocr"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .expect("Unable to run asciidocr")
}

/// A temporary directory holding one file
fn dir_with(name: &str, contents: &str) -> TempDir {
    let dir = tempdir().expect("Unable to make a temporary directory");
    fs::write(dir.path().join(name), contents).expect("Unable to write the input file");
    dir
}

/// The names of the files in a directory, in order
fn file_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("Unable to read the directory")
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Asserts that a run failed in the ordinary way (not with a panic), saying why on stderr
fn assert_fails_with(output: &Output, message: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains(message),
        "Missing {message:?} in:\n{stderr}"
    );
}

const DOCUMENT: &str = "= A Title\n\nA paragraph with *strong* text.\n";

#[rstest]
#[case::asciidoctor_full(
    &["-b", "asciidoctor", "-o", "-", "-"],
    &["<title>A Title</title>", "<div class=\"paragraph\">", "<strong>strong</strong>", "<div id=\"footer\">"],
    &[]
)]
#[case::asciidoctor_embedded(
    &["-b", "asciidoctor", "-e", "-o", "-", "-"],
    &["<div class=\"paragraph\">", "<strong>strong</strong>"],
    &["<html", "<div id=\"footer\">", "<title>"]
)]
#[case::htmlbook_full(
    &["-b", "htmlbook", "-o", "-", "-"],
    &["<title>A Title</title>", "<p>A paragraph with <strong>strong</strong> text.</p>"],
    &[]
)]
#[case::htmlbook_embedded(
    &["-b", "htmlbook", "-e", "-o", "-", "-"],
    &["<p>A paragraph with <strong>strong</strong> text.</p>"],
    &["<html", "<title>"]
)]
fn test_html_backends(
    #[case] args: &[&str],
    #[case] expected_in_output: &[&str],
    #[case] not_expected_in_output: &[&str],
) {
    let output = run_asciidocr(args, DOCUMENT);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).expect("Output is not UTF-8");
    for expected in expected_in_output {
        assert!(
            stdout.contains(expected),
            "Missing {expected:?} in:\n{stdout}"
        );
    }
    for unexpected in not_expected_in_output {
        assert!(
            !stdout.contains(unexpected),
            "Found {unexpected:?} in:\n{stdout}"
        );
    }
}

#[test]
fn test_unknown_backend_fails() {
    let output = run_asciidocr(&["-b", "nonsense", "-o", "-", "-"], DOCUMENT);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // the exit code for bad arguments
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("invalid value 'nonsense'"), "{stderr}");
}

/// `-d` shows debug output whether or not `-v` is also given, since debug is the more detailed
/// of the two
#[rstest]
#[case::debug(&["-d", "-o", "-", "-"], true)]
#[case::verbose_and_debug(&["-v", "-d", "-o", "-", "-"], true)]
#[case::verbose(&["-v", "-o", "-", "-"], false)]
fn test_debug_flag_shows_debug_output(#[case] args: &[&str], #[case] shows_debug: bool) {
    let output = run_asciidocr(args, DOCUMENT);
    assert!(output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(stderr.contains("DEBUG"), shows_debug, "{stderr}");
}

/// Log messages go to stderr, so they never end up in a document written to stdout
#[test]
fn test_logging_stays_out_of_stdout() {
    let output = run_asciidocr(&["-d", "-o", "-", "-"], "image::missing.png[]\n");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stdout.contains("DEBUG") && !stdout.contains("WARN"),
        "{stdout}"
    );
    assert!(stderr.contains("WARN"), "{stderr}");
}

/// Without `-o`, the output goes next to the input, with the backend's extension
#[rstest]
#[case::default_backend(&["doc.adoc"], "doc.html")]
#[case::asciidoctor(&["-b", "asciidoctor", "doc.adoc"], "doc.html")]
#[cfg_attr(feature = "json", case::json(&["-b", "json", "doc.adoc"], "doc.json"))]
#[cfg_attr(feature = "docx", case::docx(&["-b", "docx", "doc.adoc"], "doc.docx"))]
fn test_default_output_file(#[case] args: &[&str], #[case] written: &str) {
    let dir = dir_with("doc.adoc", DOCUMENT);
    let output = run_in(dir.path(), args);
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    let mut expected = vec!["doc.adoc", written];
    expected.sort();
    assert_eq!(file_names(dir.path()), expected);
    assert!(fs::metadata(dir.path().join(written)).unwrap().len() > 0);
}

#[test]
fn test_named_output_file() {
    let dir = dir_with("doc.adoc", DOCUMENT);
    let output = run_in(dir.path(), &["-o", "other.htm", "doc.adoc"]);
    assert!(output.status.success());
    assert_eq!(file_names(dir.path()), ["doc.adoc", "other.htm"]);
    let written = fs::read_to_string(dir.path().join("other.htm")).unwrap();
    assert!(written.contains("<strong>strong</strong>"), "{written}");
}

#[cfg(feature = "json")]
#[test]
fn test_json_to_stdout() {
    let output = run_asciidocr(&["-b", "json", "-o", "-", "-"], DOCUMENT);
    assert!(output.status.success());
    let graph: serde_json::Value = serde_json::from_slice(&output.stdout).expect("Not JSON");
    assert_eq!(graph["name"], "document");
}

/// Runs the `json` backend on one of the AsciiDoc TCK's requests
#[cfg(feature = "json")]
fn run_tck_request(kind: &str, contents: &str) -> Output {
    let request = serde_json::json!({
        "tck": { "version": "0.1.0" },
        "test": "name",
        "context": kind,
        "type": kind,
        "path": "name-input.adoc",
        "contents": contents,
        "options": { "attributes": { "x": "1", "y": true, "z": false } },
    });
    run_asciidocr(&["-b", "json", "-o", "-", "-"], &request.to_string())
}

/// The `json` backend answers the TCK's requests: with the graph, or with only the inlines
#[cfg(feature = "json")]
#[test]
fn test_tck_requests() {
    let answer = |kind: &str, contents: &str| -> serde_json::Value {
        let output = run_tck_request(kind, contents);
        assert!(output.status.success());
        serde_json::from_slice(&output.stdout).expect("Not JSON")
    };
    let graph = answer("block", ":z: 3\n\n{x}\n\nifdef::y[a]\n\nifdef::z[b]\n");
    let blocks = graph["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 2, "{graph:#}");
    assert_eq!(blocks[0]["inlines"][0]["value"], "1");
    assert_eq!(blocks[1]["inlines"][0]["value"], "a");

    let inlines = answer("inline", "*a* b");
    assert_eq!(inlines[0]["variant"], "strong");
    assert_eq!(inlines[1]["value"], " b");
    assert_eq!(answer("inline", ""), serde_json::json!([]));
}

/// What the preprocessor makes of a document isn't something we can say
#[cfg(feature = "json")]
#[test]
fn test_tck_preprocessor_requests_fail() {
    assert_fails_with(
        &run_tck_request("preprocessor", "a"),
        "TCK's \"preprocessor\" tests aren't supported",
    );
}

/// A document that is JSON, but not a request, is a document
#[cfg(feature = "json")]
#[test]
fn test_json_that_is_not_a_tck_request() {
    let output = run_asciidocr(&["-b", "json", "-o", "-", "-"], r#"{"contents": "a"}"#);
    let graph: serde_json::Value = serde_json::from_slice(&output.stdout).expect("Not JSON");
    assert_eq!(graph["blocks"][0]["name"], "paragraph");
}

#[cfg(feature = "docx")]
#[rstest]
#[case::to_stdout(&["-b", "docx", "-o", "-", "doc.adoc"], "can't send docx backend to stdout")]
#[case::unresolved_targets(
    &["-b", "docx", "-x", "doc.adoc"],
    "does not support parsing without target resolution"
)]
fn test_docx_refusals(#[case] args: &[&str], #[case] message: &str) {
    let dir = dir_with("doc.adoc", DOCUMENT);
    assert_fails_with(&run_in(dir.path(), args), message);
    assert_eq!(file_names(dir.path()), ["doc.adoc"]);
}

#[test]
fn test_missing_input_file_fails() {
    let dir = tempdir().unwrap();
    assert_fails_with(
        &run_in(dir.path(), &["missing.adoc"]),
        "Unable to read file",
    );
    assert!(file_names(dir.path()).is_empty());
}

#[rstest]
#[case::adoc("doc.adoc")]
#[case::asciidoc("doc.asciidoc")]
#[case::text("doc.txt")]
#[case::upper_case("DOC.ADOC")]
fn test_input_extensions(#[case] input: &str) {
    let dir = dir_with(input, DOCUMENT);
    let output = run_in(dir.path(), &["-o", "-", input]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A file that isn't named as AsciiDoc is refused, whatever else is asked for
#[rstest]
#[case::html("page.html", &["page.html"])]
#[case::markdown("notes.md", &["-o", "out.html", "notes.md"])]
#[case::no_extension("README", &["README"])]
#[case::counting("page.html", &["-c", "page.html"])]
fn test_other_input_extensions_fail(#[case] input: &str, #[case] args: &[&str]) {
    let dir = dir_with(input, DOCUMENT);
    assert_fails_with(&run_in(dir.path(), args), ".adoc, .asciidoc or .txt");
    assert_eq!(file_names(dir.path()), [input]);
    assert_eq!(
        fs::read_to_string(dir.path().join(input)).unwrap(),
        DOCUMENT
    );
}

/// The input is never replaced by the output, however the output is named
#[rstest]
#[case::same_name("doc.adoc", &["-o", "doc.adoc", "doc.adoc"])]
#[case::another_path_to_it("doc.adoc", &["-o", "./doc.adoc", "doc.adoc"])]
fn test_output_does_not_overwrite_input(#[case] input: &str, #[case] args: &[&str]) {
    let dir = dir_with(input, DOCUMENT);
    assert_fails_with(&run_in(dir.path(), args), "would overwrite the input file");
    assert_eq!(
        fs::read_to_string(dir.path().join(input)).unwrap(),
        DOCUMENT
    );
}

/// A hard link is another name for the input, so writing to it would replace the input too
#[cfg(unix)]
#[rstest]
#[case::input("doc.adoc", "would overwrite the input file")]
#[case::included("part.adoc", "would overwrite an included file")]
fn test_output_does_not_overwrite_through_a_hard_link(
    #[case] target: &str,
    #[case] expected: &str,
) {
    let dir = dir_with("doc.adoc", "include::part.adoc[]\n");
    fs::write(dir.path().join("part.adoc"), "Part.\n").unwrap();
    let before = fs::read_to_string(dir.path().join(target)).unwrap();
    fs::hard_link(dir.path().join(target), dir.path().join("link.html")).unwrap();
    assert_fails_with(
        &run_in(dir.path(), &["-o", "link.html", "doc.adoc"]),
        expected,
    );
    assert_eq!(fs::read_to_string(dir.path().join(target)).unwrap(), before);
}

/// Nor is a file the document includes, directly or through another include
#[rstest]
#[case::included("part.adoc", &["-o", "part.adoc", "doc.adoc"])]
#[case::nested("code.txt", &["-o", "code.txt", "doc.adoc"])]
#[case::another_path_to_it("part.adoc", &["-o", "./part.adoc", "doc.adoc"])]
#[case::stdin("part.adoc", &["-o", "part.adoc", "-"])]
#[cfg_attr(
    feature = "docx",
    case::docx("part.adoc", &["-b", "docx", "-o", "part.adoc", "doc.adoc"])
)]
fn test_output_does_not_overwrite_included_file(#[case] target: &str, #[case] args: &[&str]) {
    let document = "include::part.adoc[]\n";
    let part = "Part.\n\ninclude::code.txt[]\n";
    let dir = dir_with("doc.adoc", document);
    fs::write(dir.path().join("part.adoc"), part).unwrap();
    fs::write(dir.path().join("code.txt"), "Code.\n").unwrap();
    let output = if args.last() == Some(&"-") {
        let part_path = dir.path().join("part.adoc");
        let include = format!("include::{}[]\n", part_path.display());
        let part_arg = part_path.to_string_lossy().into_owned();
        run_asciidocr(&["-o", &part_arg, "-"], &include)
    } else {
        run_in(dir.path(), args)
    };
    assert_fails_with(&output, "would overwrite an included file");
    let expected = if target == "part.adoc" {
        part
    } else {
        "Code.\n"
    };
    assert_eq!(
        fs::read_to_string(dir.path().join(target)).unwrap(),
        expected
    );
}

/// `-x` skips a missing include, with a warning; without it, the conversion fails
#[rstest]
#[case::html(&["-x", "-o", "-", "doc.adoc"], "<p>Hello there.</p>")]
#[case::count(&["-x", "-c", "doc.adoc"], "2 words")]
fn test_missing_include_with_x(#[case] args: &[&str], #[case] expected: &str) {
    let dir = dir_with("doc.adoc", "include::missing.adoc[]\n\nHello there.\n");
    let output = run_in(dir.path(), args);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    assert!(stdout.contains(expected), "{stdout}");
    // (the log goes to stdout, or stderr when the document does)
    let logged = format!("{stdout}{}", String::from_utf8_lossy(&output.stderr));
    assert!(logged.contains("Unable to resolve target"), "{logged}");

    let without: Vec<&str> = args.iter().copied().filter(|arg| *arg != "-x").collect();
    assert_fails_with(&run_in(dir.path(), &without), "Unable to resolve target");
}

#[rstest]
#[case::html(&["-o", "no-such-dir/out.html", "doc.adoc"])]
#[cfg_attr(
    feature = "docx",
    case::docx(&["-b", "docx", "-o", "no-such-dir/out.docx", "doc.adoc"])
)]
fn test_unwritable_output_fails(#[case] args: &[&str]) {
    let dir = dir_with("doc.adoc", DOCUMENT);
    let output = run_in(dir.path(), args);
    assert_fails_with(&output, "Error converting document");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"));
    // (the reason, once)
    assert_eq!(stderr.matches("os error").count(), 1, "{stderr}");
}

/// `-c` prints the word count and nothing else, and writes no file
#[rstest]
#[case::several("one two three\n", &["-c", "doc.adoc"], "3 words in doc.adoc\n")]
#[case::one("one\n", &["-c", "doc.adoc"], "1 word in doc.adoc\n")]
#[case::none("", &["-c", "doc.adoc"], "0 words in doc.adoc\n")]
#[case::with_output_options(
    "one two\n",
    &["-c", "-b", "asciidoctor", "-o", "-", "doc.adoc"],
    "2 words in doc.adoc\n"
)]
fn test_count_words(#[case] document: &str, #[case] args: &[&str], #[case] expected: &str) {
    let dir = dir_with("doc.adoc", document);
    let output = run_in(dir.path(), args);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    assert_eq!(file_names(dir.path()), ["doc.adoc"]);
}

#[cfg(feature = "docx")]
#[test]
fn test_docx_title_page() {
    let dir = dir_with("doc.adoc", "= Title\nJane Smith\n\nbody\n");
    let output = run_in(
        dir.path(),
        &[
            "-b",
            "docx",
            "--title-page",
            "--round-word-count",
            "doc.adoc",
        ],
    );
    assert!(output.status.success(), "{output:?}");
    assert!(dir.path().join("doc.docx").exists());
}

#[cfg(feature = "docx")]
#[rstest]
#[case::other_backend(&["--title-page", "doc.adoc"], "only for the docx backend")]
#[case::rounding_alone(&["-b", "docx", "--round-word-count", "doc.adoc"], "--title-page")]
fn test_title_page_option_refusals(#[case] args: &[&str], #[case] message: &str) {
    let dir = dir_with("doc.adoc", "= Title\n\nbody\n");
    let output = run_in(dir.path(), args);
    assert!(!output.status.success(), "{output:?}");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(errors.contains(message), "{errors}");
}

/// A DOCX conversion that can't read an image goes on without it, and says why, once
#[cfg(feature = "docx")]
#[test]
fn test_docx_missing_image_is_reported_once() {
    let dir = dir_with("doc.adoc", "image::nope.png[]\n");
    let output = run_in(dir.path(), &["-b", "docx", "doc.adoc"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("Unable to read image \"nope.png\""),
        "{stderr}"
    );
    assert_eq!(stderr.matches("os error").count(), 1, "{stderr}");
    assert!(file_names(dir.path()).iter().any(|n| n.ends_with(".docx")));
}

/// A warning quotes the document, which can't be allowed to send escape sequences of its own to
/// the terminal
#[rstest]
#[case::htmlbook(&[])]
#[cfg_attr(feature = "term", case::term(&["-b", "term"]))]
fn warnings_have_no_control_characters(#[case] options: &[&str]) {
    let args = [&["-"], options].concat();
    let output = run_asciidocr(&args, "See <<now\x1b]0;PWN\x07here>>.\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unable to find xref"), "{stderr:?}");
    assert!(
        !stderr.chars().any(|c| c.is_control() && c != '\n'),
        "{stderr:?}"
    );
}

/// Colors follow standard error, where the log goes, even when something else asks for them
#[test]
fn a_redirected_log_is_not_colored() {
    let dir = dir_with("doc.adoc", "See <<nowhere>>.\n");
    let warned = Command::new(env!("CARGO_BIN_EXE_asciidocr"))
        .args(["doc.adoc", "-o", "-"])
        .current_dir(dir.path())
        .env("CLICOLOR_FORCE", "1")
        .output()
        .expect("Unable to run asciidocr");
    assert!(warned.status.success());
    let stderr = String::from_utf8_lossy(&warned.stderr);
    assert!(stderr.contains("Unable to find xref"), "{stderr:?}");
    assert!(!stderr.contains('\x1b'), "{stderr:?}");
}

/// The `term` backend's options, and where its output goes
#[cfg(feature = "term")]
mod term {
    use super::*;

    #[test]
    fn writes_plain_text_to_stdout_from_a_file() {
        let dir = tempdir().unwrap();
        let input = dir.path().join("doc.adoc");
        fs::write(&input, "Some _text_.\n").unwrap();
        let output = run_asciidocr(&[input.to_str().unwrap(), "-b", "term"], "");
        assert!(output.status.success());
        // no styles (or pager) when stdout isn't a terminal
        assert_eq!(String::from_utf8_lossy(&output.stdout), "Some text.\n");
        assert!(!dir.path().join("doc.term").exists());
    }

    #[rstest]
    #[case::color(&["--color", "always"], "\x1b[3m\x1b[35ma\x1b[0m\n")]
    #[case::line_numbers(&["--with-line-numbers"], "  1 a\n")]
    fn term_options_change_the_output(#[case] options: &[&str], #[case] expected: &str) {
        let args = [&["-", "-b", "term"], options].concat();
        let output = run_asciidocr(&args, "_a_\n");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    }

    #[test]
    fn width() {
        let output = run_asciidocr(
            &["-", "-b", "term", "--width", "20"],
            "one two three four five\n",
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "one two three four\nfive\n"
        );
    }

    #[rstest]
    #[case::shown(&[], true)]
    #[case::hidden(&["--warnings", "off"], false)]
    fn warnings_go_to_stderr(#[case] options: &[&str], #[case] shown: bool) {
        let args = [&["-", "-b", "term"], options].concat();
        let output = run_asciidocr(&args, "See <<nowhere>>.\n");
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout), "See [nowhere].\n");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(stderr.contains("Unable to find xref"), shown, "{stderr}");
    }

    #[test]
    fn term_options_are_only_for_term() {
        let output = run_asciidocr(&["-", "--width", "20"], "a\n");
        assert!(!output.status.success());
        assert!(
            String::from_utf8_lossy(&output.stderr)
                .contains("--width is only for the term backend")
        );
    }

    #[test]
    fn a_reader_that_stops_early_is_no_error() {
        let mut child = Command::new(env!("CARGO_BIN_EXE_asciidocr"))
            .args(["-", "-b", "term"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // closed before anything is written
        drop(child.stdout.take());
        let input = "A paragraph.\n\n".repeat(10_000);
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

/// `-a` sets attributes as Asciidoctor's does: they take the place of the document's own, unless
/// they end in `@`
#[rstest]
#[case::set(&["-a", "x"], "", "[] set")]
#[case::with_value(&["-a", "x=1 y=2"], "", "[1 y=2] set")]
#[case::over_document(&["-a", "x=1"], ":x: 2\n\n", "[1] set")]
#[case::over_document_unset(&["-a", "x=1"], ":x!:\n\n", "[1] set")]
#[case::default(&["-a", "x=1@"], "", "[1] set")]
#[case::default_over_document(&["-a", "x=1@"], ":x: 2\n\n", "[2] set")]
#[case::default_by_name(&["-a", "x@"], ":x: 2\n\n", "[2] set")]
#[case::unset(&["-a", "x!"], ":x: 2\n\n", "[{x}]")]
#[case::unset_default(&["-a", "x!@"], ":x: 2\n\n", "[2] set")]
#[case::last_one_wins(&["-a", "x=1", "--attribute", "x=2"], "", "[2] set")]
#[case::any_case(&["-a", "X=1"], ":x: 2\n\n", "[1] set")]
fn attributes_from_the_command_line(
    #[case] options: &[&str],
    #[case] header: &str,
    #[case] expected: &str,
) {
    let args = [options, &["-e", "-"]].concat();
    let output = run_asciidocr(&args, &format!("{header}x is [{{x}}]\nifdef::x[set]\n"));
    let html = String::from_utf8_lossy(&output.stdout).replace('\n', " ");
    assert!(html.contains(&format!("<p>x is {expected}")), "{html}");
}

/// Attributes that only count in the header count on the command line, too
#[test]
fn header_attributes_from_the_command_line() {
    let adoc = "= T\nJo Doe\n:toc!:\n:doctype: article\n\n== One\n\ntext\n";
    let args = ["-b", "asciidoctor", "-a", "toc", "-a", "doctype=book"];
    let output = run_asciidocr(&[&args[..], &["-a", "author=Sam", "-"]].concat(), adoc);
    let html = String::from_utf8_lossy(&output.stdout);
    assert!(html.contains(r#"<div id="toc""#), "{html}");
    assert!(html.contains(r#"<body class="book">"#), "{html}");
    assert!(html.contains("Sam") && !html.contains("Jo Doe"), "{html}");
}

#[rstest]
#[case::empty("")]
#[case::no_name("=1")]
#[case::space("a b=1")]
fn attributes_need_a_name(#[case] attribute: &str) {
    let output = run_asciidocr(&["-a", attribute, "-"], "text\n");
    assert!(!output.status.success());
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(error.contains("an attribute's name is letters"), "{error}");
}

/// Attributes from the command line win over the revision line
#[test]
fn revision_from_the_command_line() {
    let adoc = "= T\nJo Doe\nv1.2, May\n\n{revnumber} {revdate}\n";
    let output = run_asciidocr(&["-b", "asciidoctor", "-a", "revnumber=9", "-"], adoc);
    let html = String::from_utf8_lossy(&output.stdout);
    assert!(html.contains("<p>9 May</p>"), "{html}");
    assert!(
        html.contains("version 9,") && !html.contains("1.2"),
        "{html}"
    );
}

/// Attributes from the command line win over the parts of the author line
#[test]
fn author_parts_from_the_command_line() {
    let adoc = "= T\nJo Doe\n\n{firstname} {lastname}\n";
    let output = run_asciidocr(&["-b", "asciidoctor", "-a", "firstname=Sam", "-"], adoc);
    let html = String::from_utf8_lossy(&output.stdout);
    assert!(html.contains("<p>Sam Doe</p>"), "{html}");
}

/// `{backend}` and the attributes that go with it, for each format we write, whatever the document
/// says
#[rstest]
#[case::default_backend(&[], "in html5 html A B C")]
#[case::asciidoctor(&["-b", "asciidoctor"], "in html5 html A B")]
#[cfg_attr(feature = "term", case::term(&["-b", "term"], "in term term"))]
#[cfg_attr(feature = "json", case::json(&["-b", "json"], "in other {basebackend}"))]
#[case::set_by_hand(&["-a", "backend=mine"], "in mine html B C")]
fn test_backend_attributes(#[case] options: &[&str], #[case] expected: &str) {
    let document = ":backend: other\n\nin {backend} {basebackend}\n\
        ifeval::[\"{backend}\" == \"html5\"]\nA\nendif::[]\n\
        ifdef::backend-html5+basebackend-html[B]\nifdef::backend-htmlbook[C]\n";
    let args: Vec<_> = [options, &["-o", "-", "-"]].concat();
    let output = run_asciidocr(&args, document);
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    // (each line of the paragraph is a line of the output, or in JSON, one string)
    let text = text
        .replace("\\n", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let is_end = |rest: &str| rest.starts_with(['<', '"']) || rest.is_empty();
    let found = text
        .match_indices(expected)
        .any(|(at, _)| is_end(&text[at + expected.len()..]));
    assert!(found, "No {expected:?} in {text}");
}

/// DOCX is a zip file, so what is in it is seen by its word count
#[cfg(feature = "docx")]
#[test]
fn test_docx_backend_attributes() {
    let document =
        "ifeval::[\"{backend}\" == \"docx\"]\none two\nendif::[]\nifdef::basebackend-docx[three]\n";
    let output = run_asciidocr(&["-b", "docx", "-c", "-"], document);
    assert!(String::from_utf8_lossy(&output.stdout).starts_with("3 words"));
}
