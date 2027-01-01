# asciidocr-markdown

Converts Markdown into the document graph of
[`asciidocr`](https://crates.io/crates/asciidocr), so that its backends (DOCX,
HTML and others) can write it.

It converts headings, paragraphs, formatting, links, images, lists and task lists,
block quotes, code blocks, tables, rules and footnotes. HTML is left out, with a
warning. The [documentation](https://docs.rs/asciidocr-markdown) says what becomes
of each.

**This is experimental**, with no guarantees about its API before 1.0.
