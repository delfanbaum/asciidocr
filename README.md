# asciidocr

A Rust command-line tool and library for converting AsciiDoc files, for people
who write articles, stories and books. There are [Python bindings](#usage-python),
too.

```console
$ cargo install asciidocr
$ asciidocr story.adoc                     # HTML, in story.html
$ asciidocr -b docx --title-page story.adoc  # a manuscript, in story.docx
```

It's still in progress, but it's functional: most common AsciiDoc works, and
what doesn't is listed in [`LIMITATIONS.adoc`](LIMITATIONS.adoc).

## Backends

Choose one with `-b`:

| Backend | What you get | Cargo feature |
| --- | --- | --- |
| `htmlbook` (the default) | [HTMLBook](https://oreillymedia.github.io/HTMLBook/), checked against its schema | always included |
| `asciidoctor` | The markup and classes Asciidoctor produces, for use with its stylesheets (which aren't included) | always included |
| `docx` | A manuscript, like what you might send to a publisher or literary journal | `docx` (on by default) |
| `term` | Styled text to read in the terminal | `term` |
| `json` | The parsed document (its Abstract Syntax Graph), for checking against the AsciiDoc [compatibility toolkit](https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-tck) | `json` |

Documents can be articles (the default) or books: with `:doctype: book`, the HTML
and `docx` backends handle parts, chapters, and special sections such as
prefaces and appendices. `:toc:` and `toc::[]` make a table of contents, which in
a `docx` file is one that Word can update. `:sectnums:` numbers the sections,
except in HTMLBook, which leaves that to its stylesheets.

[`DOCX.adoc`](DOCX.adoc) says what each piece of AsciiDoc becomes in a `docx`
file, and [`examples/`](examples) has documents to try.

## Installation

From `crates.io`, with the default features or with every backend:

```console
$ cargo install asciidocr
$ cargo install asciidocr --features json,term
```

To leave out `docx` and its dependencies:

```console
$ cargo install asciidocr --no-default-features --features cli
```

To install from source, clone the repo, `cd` into it and run
`cargo install --path .`.

## Usage (Command-Line)

```console
$ asciidocr book.adoc                  # writes book.html
$ asciidocr book.adoc -o out.html      # names the output file
$ asciidocr -e -b asciidoctor a.adoc -o -  # only the <body> contents, to stdout
$ cat a.adoc | asciidocr - -o -        # reads from stdin
$ asciidocr -c story.adoc              # counts the words instead
$ asciidocr -a draft book.adoc         # sets an attribute, as for ifdef::draft[]
```

`-a name=value` takes the place of a `:name:` in the document. `-a name!` unsets
it, and `-a name=value@` is only for documents that don't set it themselves.

A missing include stops the conversion, unless you pass `-x`. `asciidocr --help`
lists all of the options.

### Reading in the Terminal

With the `term` feature, `asciidocr -b term file.adoc` shows a document as
styled text, wrapped to 80 columns or to a narrower terminal, in your pager:
`ASCIIDOCR_PAGER`, or `PAGER`, or `less`. In a pipe it prints plain text.

* `--no-pager` prints instead of paging
* `--width=N` sets the width
* `--color=auto|always|never`; `auto` respects `NO_COLOR`
* `--links=auto|clickable|inline`: clickable links, or the address after the
  text, which is what `auto` does unless it knows the terminal makes links
* `--with-line-numbers` shows the source line each line starts on
* `--no-code-numbers` leaves the line numbers off source blocks
* `--no-toc` leaves out the table of contents that `:toc:` asks for
* `--warnings=off` hides the document's warnings, which are otherwise shown
  above it in the pager, or on standard error

## Usage (Library)

Add the crate without the command-line tool's dependencies:

```console
$ cargo add asciidocr --no-default-features
```

Then scan, parse and render:

```rust
use asciidocr::backends::htmlbook::render_htmlbook_embedded;
use asciidocr::parser::Parser;
use asciidocr::scanner::Scanner;

let adoc = "== A Section\n\nWith *a paragraph*.\n";
let graph = Parser::default().parse(Scanner::new(adoc))?;
let html = render_htmlbook_embedded(&graph)?;
```

Use `Parser::new` with a file's path to find its includes from its directory.
The `docx` feature adds the DOCX backend, which writes a file (`render_docx`) or
returns its bytes (`render_docx_to_bytes`). The `term` feature adds
`backends::term::render_term`, which returns the terminal output as a `String`,
laid out as its `TermOptions` say. There's no JSON render function: the
graph implements `serde::Serialize`, so serialize it with `serde_json` (the
`json` feature is for the command-line tool's `json` backend). See
[docs.rs](https://docs.rs/asciidocr) for the rest; the library API isn't stable
yet.

A program that doesn't start from AsciiDoc can build the graph itself, with
`graph::build`, and use the same backends. For Markdown,
[`asciidocr-markdown`](https://github.com/delfanbaum/asciidocr/tree/main/markdown)
does that. Both are experimental.

## Usage (Python)

```console
$ pip install asciidocr
```

```python
import asciidocr

html = asciidocr.to_html("== A Section\n\nWith *a paragraph*.\n")
asciidocr.parse_file("story.adoc").to_docx("story.docx", title_page=True)
```

Text parsed from a string reads no files unless you pass `base_dir`. See
[`python/README.md`](python/README.md) for the rest.

## Limitations

Some things `asciidocr` does _not_ do (yet):

* CSV tables, and nested ones (`!===`)
* The `subs` attribute on blocks

`docx` files leave out inline images, and have only been checked in LibreOffice:
if one looks wrong in Word, please open an issue.

[`LIMITATIONS.adoc`](LIMITATIONS.adoc) has the full list, and
[`ROADMAP.adoc`](ROADMAP.adoc) what's planned. What's new is on the
[releases page](https://github.com/delfanbaum/asciidocr/releases).

## Wasm Build for a-Shell (Asciidoc on iOS)

This may just be a personal problem, but as an iOS user, I would like to be
able to convert asciidoc files. Specifically, I would like to be able to convert
my asciidoc files into `docx` files to send to for folks when I'm on the go.

[Wasm to the rescue](https://bianshen00009.gitbook.io/a-guide-to-a-shell/lets-do-more-for-it/webassembly-for-a-shell)!

Although I'm still testing this, `asciidocr` seems to work just fine in
[a-Shell](https://holzschu.github.io/a-Shell_iOS/), specifically a-Shell mini,
with `all-features` enabled (`docx` rendering seems fine!).

To have this yourself, clone the repo, and do the following:

```bash
# add the target
rustup target add wasm32-wasip1

# build asciidocr as a .wasm bin with all features in release mode
cargo build --all-features --target wasm32-wasip1 -r
```

Then, one way or another, get it over to your iOS device (I used iCloud Drive,
you can also Airdrop, email it to yourself as the bin is very small, etc.), then
put it somewhere easy to find. I added it to a `~/Documents/wasm-bin` directory.

You can run it from there, or for convenience, add something like the following
to your `~/Documents/.profile` (remembering that the "root" of a-Shell is
`~/Documents`, because iOS):

```
alias asciidocr='wasm ~/Documents/wasm-bin/asciidocr.wasm'
```

Then you can run `asciidocr` like you would on an actual computer. Marvelous!
(One caveat: WASI can't tell when two links point to the same file, so be careful
that `-o` doesn't name a link to your input.)

## Project Goals

A non-exhaustive list:

* Coverage of the majority, if not all, of the AsciiDoc features that writers use
* Clean, simple HTML output as a default (✓)
* HTML output that is compatible with Asciidoctor's stylesheets (✓)
* `docx` output in a manuscript format (✓)
* Python bindings (✓)
* Passing the language
  [compatibility toolkit](https://gitlab.eclipse.org/eclipse/asciidoc-lang/asciidoc-tck)'s
  tests. As of December 2026, `asciidocr` passes all 43 of its block and inline
  tests, though these don't cover much of the language yet. Its 86 preprocessor
  tests need output that we don't have

## Contributing

Contributions are welcome: see [CONTRIBUTING.md](CONTRIBUTING.md). If you find
a bug, or there's something you want but don't have, please open an
[issue](https://github.com/delfanbaum/asciidocr/issues).

## Similar Projects

Great minds think alike, and as such, other people are working on AsciiDoc tools
in Rust, too. Here are a few I know about:

* [`acdc`](https://github.com/nlopes/acdc): converts to HTML, PDF, Markdown, man
  pages and the terminal (its terminal output inspired ours)
* [`adocers`](https://github.com/AlexanderThaller/adocers): HTML, and PDF by way
  of Typst
* [`adoctra`](https://github.com/avskor/adoctra): HTML, DOCX and JSON, and a
  desktop editor
* [`asciidoc-parser`](https://github.com/asciidoc-rs/asciidoc-parser): a parser
  library, with an HTML renderer in
  [`asciidoc-html5`](https://github.com/asciidoc-rs/asciidoc-html5)
* [`asciidork`](https://github.com/jaredh159/asciidork): HTML, and it runs in the
  browser
