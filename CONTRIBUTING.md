# Contributing

`asciidocr` has been mostly written by its maintainer, with Claude, but
contributions are welcome and we've had some before. We're open to anything: bug
fixes, language features, backends, docs, whatever makes sense for you and/or
your agents to contribute.

## Before you start

Please **open an [issue](https://github.com/delfanbaum/asciidocr/issues)
first**, so there's some context before there's code. `ROADMAP.adoc` says what's
planned and `LIMITATIONS.adoc` what's known to be missing. These may not be, are
almost certainly not, exhaustive.

For a bug, include the smallest AsciiDoc that shows it, the command you ran,
what you got and what you expected.

## AI

AI-written contributions are welcome, **as long as you say so** in the pull
request. This project started out written by hand as a learning project/a thing
its maintainer wanted to exist, but who has the time, really, and the world has
changed. We won't let notions of "purity" won't get in the way of building
a functional tool. You're still responsible for what you send in though: read
it, run it, let's value one another's time.

## Build, test and lint

CI runs the tests, so run these before you open a pull request:

```console
cargo test --all-features
cargo clippy --all-features --all-targets
cargo fmt --all
```

Always pass `--all-features`: some code and tests only compile with their
features on. Keep clippy and `cargo fmt --check` clean. `bacon` users have
a `bacon.toml`.

CI also validates HTMLBook output against the schema in
[HTMLBook](https://github.com/oreillymedia/HTMLBook). To run that here, with
`xmllint` and a clone of it:

```console
HTMLBOOK_SCHEMA=path/to/HTMLBook/schema cargo test --test htmlbook_schema_tests -- --ignored
```

It also counts how many of the AsciiDoc language's
[compatibility tests](https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-tck)
pass. That is a score, on the run's summary page, and doesn't fail anything. To
see it here, with Node.js and a clone of the toolkit:

```console
scripts/tck-score.sh path/to/asciidoc-tck
```

The Markdown converter, in `markdown/`, is a crate of its own, which those
commands leave out:

```console
cargo test -p asciidocr-markdown --all-features
cargo clippy -p asciidocr-markdown --all-features --all-targets
```

For the Python bindings, in a virtual environment with `maturin` and `pytest`:

```console
cd python && maturin develop && pytest
cargo clippy -p asciidocr-python
```

## Code

* Rust 2024, with the standard naming.
* ASG types have descriptive compound names (`LeafBlock`, `LeafBlockName`, `LeafBlockForm`), and a
  node's kind, form and variant are enums, not strings. Constructors are `new(...)` plus named
  alternatives (`new_default`, `new_text_from_token`).
* Library code returns a `Result` rather than panicking. Errors are variants in `src/errors.rs`,
  with messages that start `"Line {0}: ..."` when there's a line number. `anyhow` is for the
  command-line tool only.
* Use `warn!` for recoverable problems in a document. Tests assert on these messages, so don't
  reword them casually.
* Feature-gated code has its `#[cfg(feature = "...")]` on the module, the enum variant and the
  error variant alike.
* Every module has a `//!` header and public items have `///` docs. Comments explain *why*. Note
  known gaps in `LIMITATIONS.adoc`.
* New functionality goes in the Python bindings too, as part of the same work, when it makes sense in
  Python.

## Tests

* A bug fix starts with a failing test that reproduces it.
* Unit tests go at the bottom of their file. Integration tests are in `tests/*_tests.rs`, named by
  area, with fixtures in `tests/data/<area>/` (an `.adoc` file and its expected output, under the
  same kebab-case name). Use `rstest` for parameterized cases, and the helpers in `tests/common/`.
* Never edit an expected output just to make a test pass. Fix the code, or explain why the
  expectation was wrong.
* Asciidoctor is the reference for its HTML backend: generate those fixtures with
  `scripts/asciidoctor-fixtures.sh`, never by hand.

[`AGENTS.md`](AGENTS.md) describes the architecture and lists the test helpers. It's written for
coding agents, but it's useful to anyone.

## Commits and pull requests

* Commit messages are short, imperative and sentence-case, with no prefix: "Put json backend behind
  feature flag".
* Format-only, lint-only and version-bump changes get commits of their own. Smaller commits are
  easier to review than one large one.
* Branch (also fork), and open a pull request into `main`.
* Don't bump the version please and thanks; the maintainer does that at release.

For the maintainer (and their agents): bump the version on the branch *before* opening its pull
request. It is in two places in the root `Cargo.toml`, which have to be the same:

* `version` in `[workspace.package]`, which all the crates here share
* the `version` of `asciidocr` in `[workspace.dependencies]`, which `asciidocr-markdown` depends on
