from collections.abc import Mapping
from os import PathLike
from pathlib import Path
from typing import Any, Literal, final

__version__: str

class AsciidocrError(Exception): ...

class ParseError(AsciidocrError):
    line: int | None

class ConversionError(AsciidocrError): ...

@final
class UnresolvedInclude:
    @property
    def target(self) -> str: ...
    @property
    def line(self) -> int: ...
    @property
    def files(self) -> list[str]: ...

@final
class Document:
    def to_html(
        self,
        *,
        backend: Literal["htmlbook", "asciidoctor"] = "htmlbook",
        embedded: bool = False,
    ) -> str: ...
    def to_docx(
        self,
        path: str | PathLike[str],
        *,
        title_page: bool = False,
        round_word_count: bool = False,
    ) -> None: ...
    def to_docx_bytes(
        self, *, title_page: bool = False, round_word_count: bool = False
    ) -> bytes: ...
    def to_term(
        self,
        *,
        width: int = 80,
        color: bool = True,
        links: Literal["auto", "clickable", "inline"] = "auto",
        line_numbers: bool = False,
        code_numbers: bool = True,
        toc: bool = True,
    ) -> str:
        """The document as styled text to read in a terminal.

        Lines are wrapped to ``width`` columns (at least 20). Without
        ``color`` the text has no styles. ``links="auto"`` writes each
        address out, as ``"inline"`` does; ``"clickable"`` makes the text a
        link. ``toc=False`` leaves out the list of headings that ``:toc:``
        asks for. Control characters in the document are left out.
        """
    def to_dict(self) -> dict[str, Any]: ...
    def word_count(self) -> int: ...
    @property
    def doctype(self) -> Literal["article", "book"]: ...
    @property
    def included_files(self) -> list[Path]: ...
    @property
    def unresolved_includes(self) -> list[UnresolvedInclude]: ...

def parse(
    source: str,
    *,
    base_dir: str | PathLike[str] | None = None,
    skip_missing_includes: bool = False,
    backend: Literal["htmlbook", "asciidoctor", "docx", "term"] | None = None,
    attributes: Mapping[str, str | bool] | None = None,
) -> Document:
    """Parses AsciiDoc text.

    It reads no files (includes are skipped with a warning, and images are
    left out of DOCX) unless ``base_dir`` names the directory to find them
    from.

    ``base_dir`` is a switch, not a sandbox: once files are read, the text can
    name any file the process can read, by an absolute path or with ``../``.
    Don't pass it for text from someone you don't trust.

    ``backend`` is the format that the document is for, which its conditionals
    can ask about (``ifdef::backend-html5[]``). Without it, ``{backend}`` and
    the attributes like it aren't set, since one document can be converted to
    several formats.

    ``attributes`` take the place of the document's own (``:name: value``):
    ``True`` sets one with no value, and ``False`` unsets it. One whose name
    ends in ``@`` is a default, which the document can change.
    """

def parse_file(
    path: str | PathLike[str],
    *,
    skip_missing_includes: bool = False,
    backend: Literal["htmlbook", "asciidoctor", "docx", "term"] | None = None,
    attributes: Mapping[str, str | bool] | None = None,
) -> Document:
    """Parses an AsciiDoc file, finding its includes and images from its
    directory.

    Like ``parse`` with a ``base_dir``, it is not a sandbox: the file can name
    any file the process can read. ``backend`` and
    ``attributes`` are as in ``parse``.
    """
