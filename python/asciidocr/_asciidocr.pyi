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
) -> Document: ...
def parse_file(
    path: str | PathLike[str], *, skip_missing_includes: bool = False
) -> Document: ...
