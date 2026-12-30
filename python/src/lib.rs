//! The extension module behind the `asciidocr` Python package. The package's `__init__.py` adds
//! the one-step helpers (`to_html`, `to_docx`) on top of it.
//!
//! Text that is parsed from a string reads no files unless the caller says where its files are
//! (`base_dir`), since the string may come from someone who shouldn't be able to put local files
//! in the output.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use asciidocr::{
    backends::{
        Backends,
        asciidoctor::{render_asciidoctor_html, render_asciidoctor_html_embedded},
        docx::{DocxOptions, render_docx_to_bytes, render_docx_with},
        htmlbook::{render_htmlbook, render_htmlbook_embedded},
        term::{LinkStyle, TermOptions, render_term},
    },
    errors::{ConversionError as RenderError, ParserError},
    graph::asg::{Asg, Doctype},
    parser::Parser,
    scanner::Scanner,
};
use pyo3::{
    create_exception,
    exceptions::{PyException, PyOSError, PyValueError},
    prelude::*,
    types::PyBytes,
};

create_exception!(
    asciidocr,
    AsciidocrError,
    PyException,
    "The base class of asciidocr's errors."
);
create_exception!(
    asciidocr,
    ParseError,
    AsciidocrError,
    "The document couldn't be parsed. `line` is the line the problem is on, or None."
);
create_exception!(
    asciidocr,
    ConversionError,
    AsciidocrError,
    "The document couldn't be rendered."
);

fn parse_error(py: Python<'_>, error: ParserError) -> PyErr {
    let exception = ParseError::new_err(error.to_string());
    match exception.value(py).setattr("line", error.line()) {
        Ok(()) => exception,
        Err(e) => e,
    }
}

/// An `OSError` (or the subclass for its kind, such as `FileNotFoundError`) naming the file
fn os_error(error: &io::Error, path: PathBuf) -> PyErr {
    match error.raw_os_error() {
        // On Windows the number is a Windows error code, which Python only reads as one when it is
        // given as the `winerror` (the fourth argument); as the `errno` it would be taken for a
        // Unix one (3, "path not found", becoming `ProcessLookupError`)
        #[cfg(windows)]
        Some(number) => PyOSError::new_err((number, error.kind().to_string(), path, number)),
        #[cfg(not(windows))]
        Some(number) => PyOSError::new_err((number, error.kind().to_string(), path)),
        None => PyOSError::new_err(format!("{}: {error}", path.display())),
    }
}

/// A path without the `\\?\` prefix that Windows' `canonicalize` adds, which Python's own
/// `Path.resolve()` leaves off, so that the two can be compared
fn plain_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(rest) = path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        return match rest.strip_prefix(r"UNC\") {
            Some(share) => PathBuf::from(format!(r"\\{share}")),
            None => PathBuf::from(rest),
        };
    }
    path.to_path_buf()
}

fn conversion_error(error: RenderError) -> PyErr {
    match error {
        RenderError::OutputFile(path, error) => os_error(&error, path),
        // (the reason an image can't be read is in the error's source)
        error => {
            let mut message = error.to_string();
            let mut source = std::error::Error::source(&error);
            while let Some(cause) = source {
                let cause_text = cause.to_string();
                if !message.contains(&cause_text) {
                    message = format!("{message}: {cause_text}");
                }
                source = cause.source();
            }
            ConversionError::new_err(message)
        }
    }
}

/// An `include::` that was left out of a document
#[pyclass(frozen, get_all, module = "asciidocr")]
#[derive(Clone)]
struct UnresolvedInclude {
    /// the target, as written
    target: String,
    /// the line the directive is on, in its file
    line: usize,
    /// the includes that lead to that file, outermost first (empty for the document itself)
    files: Vec<String>,
}

#[pymethods]
impl UnresolvedInclude {
    fn __repr__(&self) -> String {
        format!(
            "UnresolvedInclude(target={:?}, line={}, files={:?})",
            self.target, self.line, self.files
        )
    }
}

/// An attribute's value: text, or whether it is set
#[derive(FromPyObject)]
enum AttributeValue {
    // (first, as a boolean isn't text)
    IsSet(bool),
    Text(String),
}

type Attributes = BTreeMap<String, AttributeValue>;

/// Gives the parser the caller's attributes. A name that ends in `@` is for a value that the
/// document can change, as on the command line
fn set_attributes(parser: &mut Parser, attributes: &Attributes) -> PyResult<()> {
    for (key, value) in attributes {
        let name = key.strip_suffix('@').unwrap_or(key);
        let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        if name.is_empty() || !name.chars().all(is_name) {
            return Err(PyValueError::new_err(format!(
                "{key:?} can't be an attribute's name, which is letters, digits, \"-\" and \"_\""
            )));
        }
        let value = match value {
            AttributeValue::IsSet(true) => Some(""),
            AttributeValue::IsSet(false) => None,
            AttributeValue::Text(text) => Some(text.as_str()),
        };
        parser.set_attribute(name, value, name != key);
    }
    Ok(())
}

/// The backend whose attributes (`{backend}`, `backend-html5`, ...) a document is parsed with
fn backend_named(name: &str) -> PyResult<Backends> {
    match name {
        "htmlbook" => Ok(Backends::Htmlbook),
        "asciidoctor" => Ok(Backends::Asciidoctor),
        "docx" => Ok(Backends::Docx),
        "term" => Ok(Backends::Term),
        _ => Err(PyValueError::new_err(format!(
            "unknown backend {name:?}; use \"htmlbook\", \"asciidoctor\", \"docx\" or \"term\""
        ))),
    }
}

/// A parsed AsciiDoc document. Make one with `parse` or `parse_file`.
#[pyclass(frozen, module = "asciidocr")]
struct Document {
    graph: Asg,
    /// whether rendering may read the files the document names (its images, for DOCX)
    reads_files: bool,
    included_files: Vec<PathBuf>,
    unresolved_includes: Vec<UnresolvedInclude>,
}

impl Document {
    /// Parses a document. `origin` is the file it is (or would be) in, from whose directory its
    /// files are found; without one, it reads no files
    fn new(
        py: Python<'_>,
        source: &str,
        origin: Option<PathBuf>,
        skip_missing_includes: bool,
        backend: Option<&str>,
        attributes: Option<Attributes>,
    ) -> PyResult<Self> {
        let reads_files = origin.is_some();
        let mut parser = match origin {
            Some(origin) => Parser::new(origin),
            None => Parser::default(),
        };
        parser.read_includes = reads_files;
        parser.resolve_targets = reads_files;
        parser.skip_unresolved_includes = skip_missing_includes;
        if let Some(name) = backend {
            parser.set_backend(&backend_named(name)?);
        }
        set_attributes(&mut parser, &attributes.unwrap_or_default())?;
        py.detach(|| {
            let graph = parser.parse(Scanner::new(source))?;
            Ok(Document {
                graph,
                reads_files,
                included_files: parser
                    .included_files()
                    .iter()
                    .map(|file| plain_path(file))
                    .collect(),
                unresolved_includes: parser
                    .unresolved_includes()
                    .iter()
                    .map(|include| UnresolvedInclude {
                        target: include.target.clone(),
                        line: include.line,
                        files: include.files.clone(),
                    })
                    .collect(),
            })
        })
        .map_err(|error| parse_error(py, error))
    }

    fn docx_options(&self, title_page: bool, round_word_count: bool) -> PyResult<DocxOptions> {
        if round_word_count && !title_page {
            return Err(PyValueError::new_err(
                "round_word_count needs title_page=True",
            ));
        }
        let mut options = DocxOptions::default();
        options.title_page = title_page;
        options.round_word_count = round_word_count;
        options.skip_images = !self.reads_files;
        Ok(options)
    }
}

#[pymethods]
impl Document {
    /// Renders HTML with the "htmlbook" or "asciidoctor" backend: a whole page, or with
    /// `embedded=True` only the contents of its body.
    #[pyo3(signature = (*, backend = "htmlbook", embedded = false))]
    fn to_html(&self, py: Python<'_>, backend: &str, embedded: bool) -> PyResult<String> {
        let render = match (backend, embedded) {
            ("htmlbook", false) => render_htmlbook,
            ("htmlbook", true) => render_htmlbook_embedded,
            ("asciidoctor", false) => render_asciidoctor_html,
            ("asciidoctor", true) => render_asciidoctor_html_embedded,
            _ => {
                return Err(PyValueError::new_err(format!(
                    "unknown backend {backend:?}; use \"htmlbook\" or \"asciidoctor\""
                )));
            }
        };
        py.detach(|| render(&self.graph)).map_err(conversion_error)
    }

    /// Writes a manuscript-styled DOCX file.
    #[pyo3(signature = (path, *, title_page = false, round_word_count = false))]
    fn to_docx(
        &self,
        py: Python<'_>,
        path: PathBuf,
        title_page: bool,
        round_word_count: bool,
    ) -> PyResult<()> {
        let options = self.docx_options(title_page, round_word_count)?;
        py.detach(|| render_docx_with(&self.graph, &path, &options))
            .map_err(conversion_error)
    }

    /// Like `to_docx`, but returns the file's contents.
    #[pyo3(signature = (*, title_page = false, round_word_count = false))]
    fn to_docx_bytes<'py>(
        &self,
        py: Python<'py>,
        title_page: bool,
        round_word_count: bool,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let options = self.docx_options(title_page, round_word_count)?;
        let file = py
            .detach(|| render_docx_to_bytes(&self.graph, &options))
            .map_err(conversion_error)?;
        Ok(PyBytes::new(py, &file))
    }

    /// The document as styled text to read in a terminal, wrapped to `width` columns. `links`
    /// is "auto", "clickable" or "inline".
    #[pyo3(signature = (*, width = 80, color = true, links = "auto", line_numbers = false, code_numbers = true, toc = true))]
    // (in Python these are keyword arguments, so there can be a good number of them)
    #[allow(clippy::too_many_arguments)]
    fn to_term(
        &self,
        py: Python<'_>,
        width: usize,
        color: bool,
        links: &str,
        line_numbers: bool,
        code_numbers: bool,
        toc: bool,
    ) -> PyResult<String> {
        let mut options = TermOptions::default();
        options.links = match links {
            "auto" => LinkStyle::Auto,
            "clickable" => LinkStyle::Clickable,
            "inline" => LinkStyle::Inline,
            _ => {
                return Err(PyValueError::new_err(format!(
                    "unknown links {links:?}; use \"auto\", \"clickable\" or \"inline\""
                )));
            }
        };
        options.width = width;
        options.color = color;
        options.line_numbers = line_numbers;
        options.code_numbers = code_numbers;
        options.toc = toc;
        py.detach(|| render_term(&self.graph, &options))
            .map_err(conversion_error)
    }

    /// The document's Abstract Syntax Graph, as dicts and lists.
    fn to_dict<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        pythonize::pythonize(py, &self.graph).map_err(|e| ConversionError::new_err(e.to_string()))
    }

    /// The number of words in the document's text, not counting markup or comments.
    fn word_count(&self) -> usize {
        self.graph.word_count()
    }

    /// "article" or "book"
    #[getter]
    fn doctype(&self) -> &'static str {
        match self.graph.doctype {
            Doctype::Book => "book",
            _ => "article",
        }
    }

    /// The files the document included, directly or through other includes
    #[getter]
    fn included_files(&self) -> Vec<PathBuf> {
        self.included_files.clone()
    }

    /// The includes that were left out, because includes were off or their files missing
    #[getter]
    fn unresolved_includes(&self) -> Vec<UnresolvedInclude> {
        self.unresolved_includes.clone()
    }
}

/// Parses AsciiDoc text. It reads no files (includes are skipped with a warning, and images are
/// left out of DOCX) unless `base_dir` names the directory to find them from.
///
/// `base_dir` is a switch, not a sandbox: once files are read, the text can name any file the
/// process can read, by an absolute path or with `../`. Don't pass it for text from someone you
/// don't trust.
///
/// `backend` is the format the document is for, if it asks (`ifdef::backend-html5[]`).
/// `attributes` are document attributes that take the place of the document's own.
#[pyfunction]
#[pyo3(signature = (source, *, base_dir = None, skip_missing_includes = false, backend = None, attributes = None))]
fn parse(
    py: Python<'_>,
    source: &str,
    base_dir: Option<PathBuf>,
    skip_missing_includes: bool,
    backend: Option<&str>,
    attributes: Option<Attributes>,
) -> PyResult<Document> {
    // the parser wants the document's own path; any name in the directory will do
    let origin = base_dir.map(|directory| directory.join("<string>"));
    Document::new(
        py,
        source,
        origin,
        skip_missing_includes,
        backend,
        attributes,
    )
}

/// Parses an AsciiDoc file, finding its includes and images from its directory. Like `parse` with
/// a `base_dir`, it is not a sandbox: the file can name any file the process can read.
#[pyfunction]
#[pyo3(signature = (path, *, skip_missing_includes = false, backend = None, attributes = None))]
fn parse_file(
    py: Python<'_>,
    path: PathBuf,
    skip_missing_includes: bool,
    backend: Option<&str>,
    attributes: Option<Attributes>,
) -> PyResult<Document> {
    let bytes = fs::read(&path).map_err(|e| os_error(&e, path.clone()))?;
    let source = String::from_utf8(bytes)
        .map_err(|e| PyValueError::new_err(format!("{} is not UTF-8: {e}", path.display())))?;
    Document::new(
        py,
        &source,
        Some(path),
        skip_missing_includes,
        backend,
        attributes,
    )
}

#[pymodule]
fn _asciidocr(m: &Bound<'_, PyModule>) -> PyResult<()> {
    // warnings about a document go to Python's `logging`, under "asciidocr". Only the loggers are
    // cached, so that a change to the logging configuration takes effect
    pyo3_log::Logger::new(m.py(), pyo3_log::Caching::Loggers)?
        .install()
        .map_err(|e| AsciidocrError::new_err(format!("unable to set up logging: {e}")))?;
    let py = m.py();
    m.add("AsciidocrError", py.get_type::<AsciidocrError>())?;
    m.add("ParseError", py.get_type::<ParseError>())?;
    m.add("ConversionError", py.get_type::<ConversionError>())?;
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_class::<Document>()?;
    m.add_class::<UnresolvedInclude>()?;
    m.add_function(wrap_pyfunction!(parse, m)?)?;
    m.add_function(wrap_pyfunction!(parse_file, m)?)?;
    Ok(())
}
