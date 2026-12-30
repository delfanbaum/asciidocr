# asciidocr for Python

Python bindings for [`asciidocr`](https://github.com/delfanbaum/asciidocr), an
AsciiDoc parser written in Rust. It converts AsciiDoc to HTML (HTMLBook, or the
markup Asciidoctor produces), to manuscript-styled DOCX and to styled text for
the terminal.

```console
$ pip install asciidocr
```

```python
import asciidocr

html = asciidocr.to_html("== A Section\n\nWith *a paragraph*.\n")

doc = asciidocr.parse_file("story.adoc")
doc.to_html(backend="asciidoctor", embedded=True)
doc.to_docx("story.docx", title_page=True)
doc.to_docx_bytes()
doc.to_term(width=72)  # styled text; color=False for plain text
doc.to_dict()  # the Abstract Syntax Graph
doc.word_count()
doc.doctype  # "article" or "book"
```

## Attributes

`attributes` sets document attributes, in place of the document's own. For text
that is only for drafts, between `ifdef::draft[]` and `endif::[]`:

```python
doc = asciidocr.parse(text, attributes={"draft": True, "edition": "2"})
```

`False` unsets an attribute. A name that ends in `@` (`{"edition@": "2"}`) gives
a default, which the document can change.

A document can ask which format it is for (`ifdef::backend-html5[]`, or
`{backend}`). `to_html` and `to_docx` say so by themselves, but `parse` and
`parse_file` can't know what comes next, so tell them:

```python
doc = asciidocr.parse(text, backend="docx")  # or htmlbook, asciidoctor, term
```

## Reading files

`parse_file` finds the document's includes and images from its directory (or
images from its `:imagesdir:`). Text parsed from a string reads **no files**:
each `include::` is skipped with a warning, and images are left out of DOCX
output. To let a string use files, say where they are:

```python
doc = asciidocr.parse(text, base_dir="book/")
```

This is a switch, not a sandbox. Once files are read, a document can name any
file the process can read, by an absolute path or with `../`. Don't pass
`base_dir`, or use `parse_file`, for text from someone you don't trust.

A missing include raises `ParseError` unless `skip_missing_includes=True`; either
way, `Document.unresolved_includes` lists the ones left out.

## Warnings and errors

Problems that don't stop a conversion are reported through `logging`, under the
`asciidocr` logger. Errors that do are `ParseError` (with a `line` attribute) and
`ConversionError`, both subclasses of `AsciidocrError`. A file that can't be read
or written raises `OSError`.
