import io
import json
import logging
import struct
import zipfile
import zlib
from pathlib import Path

import pytest

import asciidocr

DATA = Path(__file__).parents[2] / "tests" / "data"

def png_chunk(kind: bytes, data: bytes) -> bytes:
    length = struct.pack(">I", len(data))
    return length + kind + data + struct.pack(">I", zlib.crc32(kind + data))


# a white 1x1 grayscale PNG
PIXEL = (
    b"\x89PNG\r\n\x1a\n"
    + png_chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 0, 0, 0, 0))
    + png_chunk(b"IDAT", zlib.compress(b"\x00\xff"))
    + png_chunk(b"IEND", b"")
)


def docx_part(file: bytes, name: str) -> str:
    with zipfile.ZipFile(io.BytesIO(file)) as archive:
        return archive.read(name).decode()


def media(file: bytes) -> list[str]:
    with zipfile.ZipFile(io.BytesIO(file)) as archive:
        return [
            name
            for name in archive.namelist()
            if name.startswith("word/media/") and not name.endswith("/")
        ]


def test_htmlbook_is_the_default():
    html = asciidocr.to_html("== A\n\ntext\n", embedded=True)
    assert '<section data-type="sect1" id="_a">' in html
    assert "<!DOCTYPE" not in html
    assert asciidocr.to_html("text\n").startswith("<!DOCTYPE html>")


def test_asciidoctor_backend():
    html = asciidocr.to_html("text\n", backend="asciidoctor", embedded=True)
    assert '<div class="paragraph">' in html


def test_unknown_backend():
    with pytest.raises(ValueError, match="unknown backend"):
        asciidocr.parse("x").to_html(backend="docbook")


def test_to_dict_is_the_asg():
    source = (DATA / "blocks" / "para-single-line.adoc").read_text()
    expected = json.loads((DATA / "blocks" / "para-single-line.json").read_text())
    assert asciidocr.parse(source).to_dict() == expected


def test_word_count_and_doctype():
    document = asciidocr.parse("= T\n:doctype: book\n\n== One\n\ntwo three\n")
    assert document.word_count() == 4
    assert document.doctype == "book"
    assert asciidocr.parse("x").doctype == "article"


def test_docx(tmp_path):
    document = asciidocr.parse("= A Story\nJane Doe\n\nIt was a dark night.\n")
    path = tmp_path / "story.docx"
    document.to_docx(path, title_page=True, round_word_count=True)
    assert "dark night" in docx_part(path.read_bytes(), "word/document.xml")
    assert document.to_docx_bytes().startswith(b"PK")
    asciidocr.to_docx("text\n", str(tmp_path / "text.docx"))


def test_round_word_count_needs_a_title_page():
    with pytest.raises(ValueError, match="title_page"):
        asciidocr.parse("x").to_docx_bytes(round_word_count=True)


def test_unwritable_output(tmp_path):
    with pytest.raises(FileNotFoundError) as raised:
        asciidocr.parse("x").to_docx(tmp_path / "missing" / "a.docx")
    assert raised.value.filename.name == "a.docx"


def test_a_string_reads_no_files(tmp_path, monkeypatch, caplog):
    (tmp_path / "part.adoc").write_text("Secret.\n")
    (tmp_path / "pixel.png").write_bytes(PIXEL)
    # not even from the current directory, or by an absolute path
    monkeypatch.chdir(tmp_path)
    for target in ("part.adoc", str(tmp_path / "part.adoc")):
        document = asciidocr.parse(f"include::{target}[]\n\nimage::pixel.png[]\n")
        assert "Secret" not in document.to_html()
        assert document.included_files == []
        [skipped] = document.unresolved_includes
        assert (skipped.target, skipped.line, skipped.files) == (target, 1, [])
        assert media(document.to_docx_bytes()) == []
    assert "Includes are turned off" in caplog.text
    assert "Images are not being read" in caplog.text


def test_base_dir_reads_files(tmp_path):
    (tmp_path / "part.adoc").write_text("Included.\n")
    (tmp_path / "pixel.png").write_bytes(PIXEL)
    document = asciidocr.parse(
        "include::part.adoc[]\n\nimage::pixel.png[]\n", base_dir=tmp_path
    )
    assert "Included." in document.to_html()
    assert document.included_files == [(tmp_path / "part.adoc").resolve()]
    assert len(media(document.to_docx_bytes())) == 1
    assert "Included." in asciidocr.to_html("include::part.adoc[]\n", base_dir=tmp_path)


def test_parse_file(tmp_path):
    (tmp_path / "part.adoc").write_text("Included.\n")
    main = tmp_path / "main.adoc"
    main.write_text("include::part.adoc[]\n")
    assert "Included." in asciidocr.parse_file(main).to_html()
    assert "Included." in asciidocr.parse_file(str(main)).to_html()


def test_parse_file_that_cannot_be_read(tmp_path):
    with pytest.raises(FileNotFoundError):
        asciidocr.parse_file(tmp_path / "missing.adoc")
    latin = tmp_path / "latin.adoc"
    latin.write_bytes(b"caf\xe9\n")
    with pytest.raises(ValueError, match="not UTF-8"):
        asciidocr.parse_file(latin)


def test_missing_include(tmp_path):
    source = "text\n\ninclude::missing.adoc[]\n"
    with pytest.raises(asciidocr.ParseError) as raised:
        asciidocr.parse(source, base_dir=tmp_path)
    assert raised.value.line == 3
    assert "missing.adoc" in str(raised.value)
    assert isinstance(raised.value, asciidocr.AsciidocrError)

    document = asciidocr.parse(source, base_dir=tmp_path, skip_missing_includes=True)
    assert [include.target for include in document.unresolved_includes] == [
        "missing.adoc"
    ]


def test_unreadable_image(tmp_path):
    document = asciidocr.parse("image::missing.png[]\n", base_dir=tmp_path)
    with pytest.raises(asciidocr.ConversionError, match="missing.png"):
        document.to_docx_bytes()


def test_warnings_go_to_logging(caplog):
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
    assert asciidocr.__version__.count(".") == 2
