"""Parse AsciiDoc and convert it to HTML, DOCX or terminal text.

>>> import asciidocr
>>> asciidocr.to_html("Some *bold* text.", embedded=True).strip()
'<p>Some <strong>bold</strong> text.</p>'

Text parsed from a string reads no files unless ``base_dir`` says where to find
them. Warnings about a document go to the ``logging`` module, under
``asciidocr``.
"""

from __future__ import annotations

from collections.abc import Mapping
from os import PathLike

from ._asciidocr import (
    AsciidocrError,
    ConversionError,
    Document,
    ParseError,
    UnresolvedInclude,
    __version__,
    parse,
    parse_file,
)

__all__ = [
    "AsciidocrError",
    "ConversionError",
    "Document",
    "ParseError",
    "UnresolvedInclude",
    "__version__",
    "parse",
    "parse_file",
    "to_docx",
    "to_html",
]


def to_html(
    source: str,
    *,
    backend: str = "htmlbook",
    embedded: bool = False,
    base_dir: str | PathLike[str] | None = None,
    attributes: Mapping[str, str | bool] | None = None,
) -> str:
    "Converts AsciiDoc text to HTML. See ``parse`` and ``Document.to_html``."
    # an empty document's `to_html` turns down a name that isn't an HTML
    # backend's, before `parse` can suggest the backends that only it takes
    parse("").to_html(backend=backend, embedded=True)
    document = parse(
        source, base_dir=base_dir, backend=backend, attributes=attributes
    )
    return document.to_html(backend=backend, embedded=embedded)


def to_docx(
    source: str,
    path: str | PathLike[str],
    *,
    base_dir: str | PathLike[str] | None = None,
    attributes: Mapping[str, str | bool] | None = None,
    title_page: bool = False,
    round_word_count: bool = False,
) -> None:
    """
    Converts AsciiDoc text to a DOCX file. See ``parse`` and
    ``Document.to_docx``.
    """
    document = parse(
        source, base_dir=base_dir, backend="docx", attributes=attributes
    )
    document.to_docx(
        path, title_page=title_page, round_word_count=round_word_count
    )
