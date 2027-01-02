# asciidocr-markdown

Converts Markdown into the document graph of
[`asciidocr`](https://crates.io/crates/asciidocr), so that its backends (DOCX,
HTML and others) can write it.

```rust
use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
use asciidocr_markdown::{Options, to_graph};

let graph = to_graph("# Tide Tables\n\n*Every* light.\n", &Options::default())?;
std::fs::write("tides.docx", render_docx_to_bytes(&graph, &DocxOptions::default())?)?;
```

It converts headings, paragraphs, formatting, links, images, lists and task lists,
block quotes, code blocks, tables, rules and footnotes. HTML is left out, with a
warning, except for `<br>`. The [documentation](https://docs.rs/asciidocr-markdown) says what becomes
of each.

**This is experimental**, with no guarantees about its API before 1.0.

To make a book of several files, with images, see
[`examples/book.rs`](https://github.com/delfanbaum/asciidocr/blob/main/markdown/examples/book.rs).
