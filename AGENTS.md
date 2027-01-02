# AGENTS.md

Guidance for AI coding agents working in `asciidocr`, a pure-Rust CLI and library that parses
Asciidoc into an Abstract Syntax Graph (ASG) and renders it through backends.

**Read [`CONTRIBUTING.md`](CONTRIBUTING.md) too.** How to build, test, lint and commit, and the
code and testing rules, are there for every contributor; this file has what else an agent needs.

## Architecture

The pipeline is `Scanner` → `Parser` → `Asg` → backend.

- `src/scanner/`: turns source text into `Token`s (`tokens.rs` holds `Token`/`TokenType`). A new
  `TokenType` goes in `TokenType::kind`, which the rules for what can go where are based on.
  The scanner is an iterator of `Result<Token, ScannerError>`. A whole conditional (`ifdef::` to
  its `endif::`) is one token, whose lines the parser scans if they're shown (`conditionals.rs`, in
  both).
- `src/parser/`: consumes tokens and builds the `Asg`. It uses stacks for blocks and inlines,
  and it resolves includes, attributes and targets. Lists (description lists too) stay off the
  block stack while they are open, in `src/parser/list_context.rs`; its module docs explain the
  scopes. Table cells that can be literal or AsciiDoc (`l|`, `a|`) keep their source until the
  table closes, and then have a parser of their own (`src/parser/cells.rs`).
- `src/graph/`: the ASG types (`asg`, `blocks`, `header`, `inlines`, `lists`, `location`,
  `metadata`, `substitutions`), and `build`, which makes a graph without the parser (experimental,
  public; what both do to a finished tree is `Asg::finish`). They roughly follow the official Asciidoc ASG schema and are all
  `serde`-serializable. That serialization is how the JSON/TCK output and the templates work.
- `src/backends/`: `htmlbook.rs` and `asciidoctor.rs` (the HTML backends, rendered with minijinja,
  with what they share in `html.rs`) and `docx/` (behind the `docx` feature: `writer/` turns blocks
  into `docx-rs` elements, and `postprocess/` changes the XML that `docx-rs` writes), and
  `term/` (behind the `term` feature, which isn't a default: styled text for the terminal,
  written in Rust rather than templates because layout depends on the width; "The `term`
  backend" in `ROADMAP.adoc` is its specification, as there is no other tool to check it
  against). The
  `Backends` enum in `backends/mod.rs` is also the CLI's `--backend` value enum.
- `src/errors.rs`: every error type, defined with `thiserror`.
- `src/bin/asciidocr/`: the CLI (`clap` derive in `cli.rs`), and for `term` its options
  (`term.rs`) and the handoff to the person's pager (`pager.rs`; we don't write one), and for
  `json` the answers to the AsciiDoc TCK's requests (`tck.rs`).
- `templates/`: HTML templates, embedded at compile time with `include_str!`. Changing a
  template requires a rebuild.
- `markdown/`: `asciidocr-markdown`, the Markdown converter, a workspace member of its own that is
  published to crates.io. It uses only the public API. `convert.rs` goes from
  `pulldown-cmark`'s events to `graph::build`'s blocks, and reports what it leaves out (how deep
  things can nest is limited by minijinja's recursion limit: see `MAX_NESTED`); "Markdown
  converter" in `ROADMAP.adoc` is the plan. Its tests compare with the same document in AsciiDoc.
- `python/`: the Python bindings (PyO3, built with maturin), a workspace member of its own that
  is published to PyPI as `asciidocr`. Text parsed from a string must read no files unless the
  caller passes `base_dir`. A change to the public Python API also goes in
  `asciidocr/_asciidocr.pyi` and `python/README.md`.

## Test reference

- Unit tests use small local helpers (for example `scan_and_assert_eq`, `newline_token_at`).
- **Integration tests** live in `tests/*_tests.rs`, named by area: `block_tests`, `list_tests`,
  `inline_tests`, `document_tests`, `build_tests` (built graphs against the same document parsed), `htmlbook_tests`, `asciidoctor_html_tests`, `docx_tests`, `log_tests`,
  `offset_tests`, `html_compare_tests` (tests of the HTML comparison itself), `fuzz_tests` (every
  fixture cut off and mutated, checked for panics and hangs; the full run is
  `cargo test --all-features --test fuzz_tests -- --ignored`, which CI runs for PRs into `main`, and
  anything it finds becomes a test of its own in the area's test file), `htmlbook_schema_tests` (ignored by default;
  the books in `tests/data/htmlbook-schema/` against the HTMLBook schema, which a new HTMLBook
  feature should be added to), and `cli_tests` (which
  runs the `asciidocr` binary itself). `docx_tests` is a directory, with a module for each area
  and its helpers in `tests/common/docx.rs`. Each one starts
  with `pub mod common;` (except `cli_tests` and `htmlbook_schema_tests`) and uses the shared helpers in `tests/common/mod.rs`:
  - `assert_parsed_doc_matches_expected_asg(adoc_fn, json_fn)`
  - `assert_parsed_doc_matches_expected_asg_from_str(adoc, json)`
  - `html::assert_html_eq(actual, expected)` compares two pieces of HTML (documents or fragments)
    as a browser renders them: indentation between blocks is ignored, but a missing or extra space
    between words or next to an inline element, a stray newline in a link, and anything inside
    `<pre>` are not. A failure is a line diff of both sides' canonical forms (one node per line,
    text quoted). `html::select(html, css)` gives the HTML of the elements a CSS selector matches,
    for comparing part of a page. See `tests/common/html.rs`
  - `assert_rendered_htmlbook_matches_expected(adoc_fn, html_fn)` and its `_embedded_` sibling,
    built on `assert_html_eq`
  - `assert_rendered_asciidoctor_html_matches_expected(adoc_fn, html_fn)` (a full document; it
    ignores the "Last updated" time) and `assert_rendered_asciidoctor_embedded_matches_expected`,
    built on `assert_html_eq`
  - `parsed_text(adoc)`, `top_level_block_names(adoc)` and `block_tree(adoc)` for tests that
    only care about a document's text or how its blocks nest, without hand-writing JSON with
    locations
  - `block_outline(adoc)` (and `block_outline_with_timeout`, for inputs that could hang): like
    `block_tree`, but it descends into lists and shows each block's text, e.g.
    `list(* "one"(paragraph "more"), * "two")`. Use it for list tests
  - `rendered_docx_part(adoc, part)`, `rendered_docx_runs(adoc)` and
    `assert_rendered_docx_runs_match_expected(adoc_fn, json_fn)` for docx: the runs of each
    paragraph (text, bold, italic, ...) are compared against a `.json` fixture in `tests/data/docx/`

  Add a helper to `common` instead of repeating parse/render boilerplate.
- **Fixtures** live in `tests/data/<area>/`, as an `.adoc` file and its expected output under the
  same kebab-case base name:
  - `blocks/`, `inlines/`, `documents/`: `name.adoc` + `name.json` (expected ASG)
  - `htmlbook/`: `name.adoc` + `name.html`. These are hand-written; keep the existing ones, but
    don't add new whole-page ones: a new HTMLBook test renders a short input
    (`render_htmlbook_embedded_from_str`) and compares just the part it's about with
    `assert_html_eq(&select(&html, "..."), "<expected>...")`
  - `asciidoctor-html/`: `name.adoc` + `name.html` (a full document), and
    `asciidoctor-html/embedded/`: the same, but the `.html` is embedded output. Never write these
    by hand: generate them with `scripts/asciidoctor-fixtures.sh path/to/name.adoc` (Asciidoctor
    is the oracle)
- Use `rstest` for parameterized cases, and name each case after its fixture:

  ```rust
  #[rstest]
  #[case::para_single_line("blocks/para-single-line")]
  fn test_paragraphs(#[case] fn_pattern: &str) {
      let adoc_fn = format!("{}.adoc", fn_pattern);
      let asg_json_fn = format!("{}.json", fn_pattern);
      assert_parsed_doc_matches_expected_asg(&adoc_fn, &asg_json_fn)
  }
  ```

  Single-fixture tests use a plain `#[test]` with a descriptive `snake_case` name, as in
  `htmlbook_tests.rs`.
- Tests that need real files use `tempfile` (and `image` to generate test images). Parse with
  `Parser::new_no_target_resolution` unless the test is about target resolution.
- **Whitespace**: compare HTML with `assert_html_eq` (or the helpers built on it), never by
  deleting whitespace from both sides, which hides missing spaces and stray newlines. It compares
  whitespace as it renders; for whitespace that HTML itself doesn't render (the newline directly
  after `<pre>`, say), add an exact test (render to a string with
  `render_htmlbook_embedded_from_str`/`render_asciidoctor_embedded_from_str` and
  `assert!(html.contains(..))`).
- **Logging** (`tests/log_tests.rs`): `Logger::start` can only be called once per process, so the
  tests share one `logtest` logger behind a mutex (see the `logger()` helper); anything logged by
  earlier tests is discarded when a test takes the lock.
- **Hangs**: a test that could loop forever should parse on its own thread and use
  `recv_timeout`, so that a regression fails the test instead of hanging the run (see
  `test_unclosed_include_is_text`).

## Workflow

- Don't commit anything from `notes/` or `local-tests/` (both are gitignored, as are `*.docx`),
  or scratch files such as `scratch.html`.
- A change to several things is committed as you go, in steps that each build and pass, when
  you've been asked to commit.

## Current state (update as this changes)

- The migration from Tera to minijinja is finished: both HTML backends (HTMLBook and
  Asciidoctor-style) render with minijinja templates under `templates/<backend>/*.jinja`, each
  with its own block and inline templates.
- The Asciidoctor-style templates copy Asciidoctor's markup, and Asciidoctor itself (2.0.17) is the
  oracle: fixtures in `tests/data/asciidoctor-html/embedded/` are `asciidoctor -s -o - name.adoc`
  output (embedded mode, i.e., document contents only), and the full-document fixtures in
  `tests/data/asciidoctor-html/` cover the shell (header, content, footer). Numbering
  ("Figure 1."), section ids, footnotes and image alt text need per-render state or helpers, so
  they are template functions registered in `src/backends/asciidoctor.rs` (`next_number`,
  `register_footnote`/`footnotes`, `image_alt`) and, for both backends, `src/backends/html.rs`
  (`section_id`, `link_rel`, `warn`). `section_id(block)` returns the section's ID:
  its explicit one, or the one the parser generated (`src/graph/ids.rs`, which follows
  Asciidoctor's algorithm). Generated IDs are kept out of the JSON output (a `#[serde(skip)]`
  field), because the TCK's expected ASG has none. So are the document type and each section's
  kind and label (`src/graph/sections.rs`), which the Asciidoctor-style templates ask for with
  `doctype()`, `section_kind(block)` and `section_caption(block)`. Those tests compare whitespace
  as it renders (see `assert_html_eq`).
- minijinja environments (set up in `src/backends/html.rs`) have autoescape turned off, because the parser
  makes character references (`&#8217;`, `&amp;`) of replacements and of references the author
  wrote, and those must not be escaped again. Templates escape the rest themselves, with the
  `escape_text` filter (text: `&`, `<`, `>`) on `text` literals and the `escape_attr` filter
  (also `"`) on every attribute value. Passthrough content (`pass` blocks, `raw` literals) is
  output as written. Don't add `| safe`.
- Templates report recoverable problems in the document through the `warn(...)` template function,
  with a `"Line {n}: …"` message (e.g., the HTMLBook list-title warning); tests assert on these
  (`tests/log_tests.rs`), so don't reword them casually.
- **Titles** (decided 2026-11-25, checked against Asciidoctor 2.0.17):

  | Block | HTMLBook | Asciidoctor-style |
  | --- | --- | --- |
  | listing, literal, verse | wrapped in `<div data-type="example">` with an `<h5>` | `<div class="title">` |
  | example | `<h5>` | `<div class="title">`, numbered ("Example 1.") |
  | sidebar | `<h1>` | `<div class="title">` |
  | admonition (both forms) | `<h1>` | `<div class="title">` in the content cell |
  | table | `<caption>` | `<caption class="title">`, numbered ("Table 1.") |
  | image | `<figcaption>` | `<div class="title">`, numbered ("Figure 1.") |
  | quote | `<div class="title">` (a blockquote can't hold a heading) | `<div class="title">` |
  | list, description list | kept in the ASG, not rendered; a `warn!` is logged | rendered |
  | paragraph | not supported: dropped with a warning (the paragraph is kept) | same |

  The DOCX backend writes list, listing, literal, example
  and quote titles in italics above the block, a sidebar's inside its box, a table's above it
  (numbered), a verse's in its heading and an admonition's after its label.
- HTMLBook block macros live in one file (`templates/htmlbook/block.html.jinja`) so they can
  recurse through `render_block`. minijinja filters take positional args (`join(" ")`, not
  `join(sep=" ")`), and attribute access on a missing `metadata` errors, so guard it first.
