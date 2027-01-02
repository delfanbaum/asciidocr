"""Tests of the `asciidocr` Python package.

They check the bindings (arguments, return values, exceptions, logging), not
the conversions themselves, which the Rust test suite covers. The rule they pin
down most carefully is that text parsed from a string reads no files unless
`base_dir` says where to find them.
"""

import io
import json
import logging
import struct
import zipfile
import zlib
from pathlib import Path

import pytest

import asciidocr

# the Rust tests' fixtures, which hold the expected graph of some documents
DATA = Path(__file__).parents[2] / "tests" / "data"


def png_chunk(kind: bytes, data: bytes) -> bytes:
    """One chunk of a PNG file: length, type, data and checksum."""
    length = struct.pack(">I", len(data))
    return length + kind + data + struct.pack(">I", zlib.crc32(kind + data))


# a white 1x1 grayscale PNG, small enough to write out here
PIXEL = (
    b"\x89PNG\r\n\x1a\n"
    + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 0, 0, 0, 0))
    + png_chunk(b"IDAT", zlib.compress(b"\x00\xff"))
    + png_chunk(b"IEND", b"")
)


def docx_part(file: bytes, name: str) -> str:
    """The text of one part of a DOCX file (a zip archive), such as
    `word/document.xml`."""
    with zipfile.ZipFile(io.BytesIO(file)) as archive:
        return archive.read(name).decode()


def media(file: bytes) -> list[str]:
    """The names of the images a DOCX file holds."""
    with zipfile.ZipFile(io.BytesIO(file)) as archive:
        return [
            name
            for name in archive.namelist()
            if name.startswith("word/media/") and not name.endswith("/")
        ]


def test_htmlbook_is_the_default():
    """Without a backend, HTMLBook is used, as on the command line, and
    `embedded` leaves out the page around the body."""
    html = asciidocr.to_html("== A\n\ntext\n", embedded=True)
    assert '<section data-type="sect1" id="_a">' in html
    assert "<!DOCTYPE" not in html
    assert asciidocr.to_html("text\n").startswith("<!DOCTYPE html>")


def test_asciidoctor_backend():
    """The Asciidoctor-style backend can be asked for by name."""
    html = asciidocr.to_html("text\n", backend="asciidoctor", embedded=True)
    assert '<div class="paragraph">' in html


def test_unknown_backend():
    """A backend that doesn't exist is a ValueError, not a silent fallback."""
    with pytest.raises(ValueError, match="unknown backend"):
        asciidocr.parse("x").to_html(backend="docbook")


def test_to_html_suggests_only_html_backends():
    """`to_html` doesn't tell of the backends that it doesn't take."""
    with pytest.raises(ValueError, match="unknown backend") as raised:
        asciidocr.to_html("a", backend="pdf")
    assert "asciidoctor" in str(raised.value)
    assert "docx" not in str(raised.value)


def test_to_dict_is_the_asg():
    """`to_dict` gives the same graph as the `json` backend, so it is checked
    against one of the Rust tests' expected files."""
    source = (DATA / "blocks" / "para-single-line.adoc").read_text()
    expected_file = DATA / "blocks" / "para-single-line.json"
    expected = json.loads(expected_file.read_text())
    assert asciidocr.parse(source).to_dict() == expected


def test_word_count_and_doctype():
    """A document can be asked its length and kind (`article` is the
    default)."""
    document = asciidocr.parse("= T\n:doctype: book\n\n== One\n\ntwo three\n")
    assert document.word_count() == 4
    assert document.doctype == "book"
    assert asciidocr.parse("x").doctype == "article"


def test_docx(tmp_path):
    """A DOCX file can be written to a path (given as a Path or a string) or
    returned as bytes, and holds the document's text."""
    document = asciidocr.parse("= A Story\nJane Doe\n\nIt was a dark night.\n")
    path = tmp_path / "story.docx"
    document.to_docx(path, title_page=True, round_word_count=True)
    assert "dark night" in docx_part(path.read_bytes(), "word/document.xml")
    assert document.to_docx_bytes().startswith(b"PK")
    asciidocr.to_docx("text\n", str(tmp_path / "text.docx"))


def test_round_word_count_needs_a_title_page():
    """Rounding the word count only means something on the title page, so
    asking for it without one is a mistake worth reporting."""
    with pytest.raises(ValueError, match="title_page"):
        asciidocr.parse("x").to_docx_bytes(round_word_count=True)


def test_unwritable_output(tmp_path):
    """A DOCX file that can't be written raises the usual OSError, which
    names the file."""
    with pytest.raises(FileNotFoundError) as raised:
        asciidocr.parse("x").to_docx(tmp_path / "missing" / "a.docx")
    assert raised.value.filename.name == "a.docx"


def test_a_string_reads_no_files(tmp_path, monkeypatch, caplog):
    """Text parsed from a string is skipped over where it names files: no
    include is read, and no image goes into a DOCX file, even if the file is
    in the current directory or is given by an absolute path. The caller is
    told through the document and the log."""
    (tmp_path / "part.adoc").write_text("Secret.\n")
    (tmp_path / "pixel.png").write_bytes(PIXEL)
    monkeypatch.chdir(tmp_path)
    for target in ("part.adoc", str(tmp_path / "part.adoc")):
        document = asciidocr.parse(
            f"include::{target}[]\n\nimage::pixel.png[]\n"
        )
        assert "Secret" not in document.to_html()
        assert document.included_files == []
        [skipped] = document.unresolved_includes
        assert (skipped.target, skipped.line, skipped.files) == (target, 1, [])
        assert media(document.to_docx_bytes()) == []
    assert "Includes are turned off" in caplog.text
    assert "Images are not being read" in caplog.text


def test_base_dir_reads_files(tmp_path):
    """With `base_dir`, includes and images are found from that directory,
    through `parse` and through the one-step helpers."""
    (tmp_path / "part.adoc").write_text("Included.\n")
    (tmp_path / "pixel.png").write_bytes(PIXEL)
    document = asciidocr.parse(
        "include::part.adoc[]\n\nimage::pixel.png[]\n", base_dir=tmp_path
    )
    assert "Included." in document.to_html()
    assert document.included_files == [(tmp_path / "part.adoc").resolve()]
    assert len(media(document.to_docx_bytes())) == 1
    assert "Included." in asciidocr.to_html(
        "include::part.adoc[]\n", base_dir=tmp_path
    )


def test_parse_file(tmp_path):
    """A file is read with its own directory as the base, and can be named
    with a Path or a string."""
    (tmp_path / "part.adoc").write_text("Included.\n")
    main = tmp_path / "main.adoc"
    main.write_text("include::part.adoc[]\n")
    assert "Included." in asciidocr.parse_file(main).to_html()
    assert "Included." in asciidocr.parse_file(str(main)).to_html()


def test_parse_file_that_cannot_be_read(tmp_path):
    """A missing file is a FileNotFoundError, and a file that isn't UTF-8 is a
    ValueError that says so."""
    with pytest.raises(FileNotFoundError):
        asciidocr.parse_file(tmp_path / "missing.adoc")
    latin = tmp_path / "latin.adoc"
    latin.write_bytes(b"caf\xe9\n")
    with pytest.raises(ValueError, match="not UTF-8"):
        asciidocr.parse_file(latin)


def test_missing_include(tmp_path):
    """An include that can't be found stops the parse with an error that gives
    its line, unless `skip_missing_includes` asks to go on without it."""
    source = "text\n\ninclude::missing.adoc[]\n"
    with pytest.raises(asciidocr.ParseError) as raised:
        asciidocr.parse(source, base_dir=tmp_path)
    assert raised.value.line == 3
    assert "missing.adoc" in str(raised.value)
    assert isinstance(raised.value, asciidocr.AsciidocrError)

    document = asciidocr.parse(
        source, base_dir=tmp_path, skip_missing_includes=True
    )
    assert [include.target for include in document.unresolved_includes] == [
        "missing.adoc"
    ]


def test_unreadable_image(tmp_path, caplog):
    """An image that can't be read is left out of a DOCX file, with a
    warning."""
    document = asciidocr.parse("image::missing.png[]\n", base_dir=tmp_path)
    with caplog.at_level(logging.WARNING, logger="asciidocr"):
        assert document.to_docx_bytes().startswith(b"PK")
    assert any(
        'Unable to read image "missing.png"' in record.message
        for record in caplog.records
    )


def test_warnings_go_to_logging(caplog):
    """Problems in a document that don't stop the conversion are warnings in
    the `logging` module, under the `asciidocr` logger, and follow its
    configuration."""
    with caplog.at_level(logging.WARNING, logger="asciidocr"):
        asciidocr.parse("<<nowhere>>\n")
    [record] = [r for r in caplog.records if "Unable to find xref" in r.message]
    assert record.name.startswith("asciidocr.")
    assert record.levelno == logging.WARNING

    # a change to the configuration takes effect
    caplog.clear()
    with caplog.at_level(logging.ERROR, logger="asciidocr"):
        asciidocr.parse("<<nowhere>>\n")
    assert caplog.records == []


def test_version():
    """The package has a version, which is the crate's."""
    assert asciidocr.__version__.count(".") == 2


def test_to_term_is_styled_by_default():
    """The output is what the command line shows in a terminal."""
    doc = asciidocr.parse("_a_\n")
    assert doc.to_term() == "\x1b[3m\x1b[35ma\x1b[0m\n"
    assert doc.to_term(color=False) == "a\n"


@pytest.mark.parametrize(
    "options, expected",
    [
        ({"width": 20}, "one two three four\nfive\n"),
        ({"line_numbers": True}, "  1 one two three four five\n"),
    ],
)
def test_to_term_layout(options, expected):
    doc = asciidocr.parse("one two three four five\n")
    assert doc.to_term(color=False, **options) == expected


def test_to_term_code_numbers():
    doc = asciidocr.parse("[source,sh]\n----\nls\n----\n")
    assert " 1 │ ls" in doc.to_term(color=False)
    assert "│" not in doc.to_term(color=False, code_numbers=False)


def test_to_term_links():
    doc = asciidocr.parse("link:https://example.com[site]\n")
    assert doc.to_term(color=False) == "site (https://example.com)\n"
    assert "\x1b]8;;https://example.com" in doc.to_term(links="clickable")
    with pytest.raises(ValueError, match="unknown links"):
        doc.to_term(links="nope")


@pytest.mark.parametrize(
    "attributes, expected",
    [
        ({"x": "1"}, "x is 1 set"),
        ({"x": True}, "x is set"),
        ({"x": False}, "x is {x}"),
        ({"x@": "1"}, "x is 2 set"),
        ({}, "x is 2 set"),
        (None, "x is 2 set"),
    ],
)
def test_attributes(tmp_path, attributes, expected):
    """Attributes take the place of the document's own, unless their names end
    in `@`, however the document is parsed."""
    source = ":x: 2\n\nx is {x}\nifdef::x[set]\n"
    path = tmp_path / "a.adoc"
    path.write_text(source)
    for document in (
        asciidocr.parse(source, attributes=attributes),
        asciidocr.parse_file(path, attributes=attributes),
    ):
        assert document.to_term(color=False).strip() == expected
    html = asciidocr.to_html(source, attributes=attributes)
    assert expected.split()[-1] in html
    asciidocr.to_docx(source, tmp_path / "a.docx", attributes=attributes)
    part = docx_part((tmp_path / "a.docx").read_bytes(), "word/document.xml")
    assert ("set" in part) == ("set" in expected)


def test_attributes_that_make_no_sense():
    """A name that can't be an attribute's is a ValueError, and a value that
    isn't text or a boolean is a TypeError."""
    for name in ("", "@", "a b", "x!"):
        with pytest.raises(ValueError, match="attribute"):
            asciidocr.parse("x", attributes={name: "1"})
    with pytest.raises(TypeError):
        asciidocr.parse("x", attributes={"x": 1})


def test_to_term_toc():
    """The list of headings that `:toc:` asks for can be left out."""
    doc = asciidocr.parse("= T\n:toc:\n\n== One\n")
    assert "Table of Contents" in doc.to_term(color=False)
    assert "Table of Contents" not in doc.to_term(color=False, toc=False)


def test_images_directory(tmp_path):
    """`:imagesdir:`, in the text or as an attribute, is a directory in
    `base_dir`."""
    (tmp_path / "pics").mkdir()
    (tmp_path / "pics" / "pixel.png").write_bytes(PIXEL)
    image = "image::pixel.png[]\n"
    document = asciidocr.parse(
        f":imagesdir: pics\n\n{image}", base_dir=tmp_path
    )
    assert 'src="pics/pixel.png"' in document.to_html()
    assert len(media(document.to_docx_bytes())) == 1
    document = asciidocr.parse(
        image, base_dir=tmp_path, attributes={"imagesdir": "pics"}
    )
    assert len(media(document.to_docx_bytes())) == 1


def test_backend_attributes(tmp_path):
    """A document can ask which format it is for, once it's known."""
    source = (
        "{backend}\nifdef::backend-html5[web]\nifdef::backend-htmlbook[book]\n"
    )
    options = {"embedded": True}
    assert "html5\nweb\nbook" in asciidocr.to_html(source, **options)
    html = asciidocr.to_html(source, backend="asciidoctor", **options)
    assert "html5\nweb" in html and "book" not in html
    asciidocr.to_docx(source, tmp_path / "a.docx")
    part = docx_part((tmp_path / "a.docx").read_bytes(), "word/document.xml")
    assert "docx" in part and "web" not in part

    document = asciidocr.parse(source, backend="term")
    assert document.to_term(color=False).strip() == "term"
    assert asciidocr.parse(source).to_term(color=False).strip() == "{backend}"
    path = tmp_path / "a.adoc"
    path.write_text(source)
    document = asciidocr.parse_file(path, backend="docx")
    assert document.to_term(color=False).strip() == "docx"
    by_hand = asciidocr.parse(
        source, backend="term", attributes={"backend": "x"}
    )
    assert by_hand.to_term(color=False).strip() == "x"
    with pytest.raises(ValueError, match="unknown backend"):
        asciidocr.parse(source, backend="pdf")
