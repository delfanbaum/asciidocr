use asciidocr::backends::Backends;
use clap::Parser;
use log::warn;
use std::{fs, io, path::PathBuf};

/// A document attribute given on the command line
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub name: String,
    /// `None` to unset it
    pub value: Option<String>,
    /// Whether the document can change it
    pub is_default: bool,
}

/// Reads `name`, `name=value` or `name!`, any of them with an `@` at the end (of the name or the
/// value), as Asciidoctor does
fn read_attribute(text: &str) -> Result<Attribute, String> {
    let (name, value) = text.split_once('=').unwrap_or((text, ""));
    let (name, name_has_at) = name.strip_suffix('@').map_or((name, false), |n| (n, true));
    let (value, value_has_at) = value
        .strip_suffix('@')
        .map_or((value, false), |v| (v, true));
    let unset = name.strip_suffix('!').or_else(|| name.strip_prefix('!'));
    let is_unset = unset.is_some();
    let name = unset.unwrap_or(name);
    let is_name = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    if name.is_empty() || !name.chars().all(is_name) {
        return Err("an attribute's name is letters, digits, `-` and `_`".to_string());
    }
    Ok(Attribute {
        name: name.to_string(),
        value: (!is_unset).then(|| value.to_string()),
        is_default: name_has_at || value_has_at,
    })
}

/// Main entrypoint for asciidocr when called as executable
#[derive(Parser)]
#[command(name = "asciidocr", version, about)]
pub struct Cli {
    /// Asciidoc file for processing (.adoc, .asciidoc or .txt). To read from standard input
    /// (stdin), use "-".
    pub file: String,

    /// Optionally provide a filename for the output.
    /// To send to standard out (stdout), use "-".
    #[arg(short = 'o', long = "out-file")]
    pub output: Option<String>,

    /// Optionally select a backend for conversion.
    #[arg(value_enum, short = 'b', long = "backend", default_value = "htmlbook")]
    pub backend: Backends,

    /// Set a document attribute, in place of any value the document gives it. `name!` unsets it,
    /// and with an `@` at the end (`name=value@`) the document can still change it. Can be given
    /// more than once.
    #[arg(short = 'a', long = "attribute", value_name = "NAME[=VALUE]", value_parser = read_attribute)]
    pub attributes: Vec<Attribute>,

    /// Print the document's word count (excluding comments, markup characters, etc.) instead of
    /// converting it.
    #[arg(short, long = "count-words")]
    pub count: bool,

    /// If this flag is given alongside an HTML backend (htmlbook or asciidoctor), an "embeddable"
    /// document is output, i.e., one that includes only the <body> element contents (excluding any
    /// headers, footers, etc.)
    #[arg(short, long = "embedded")]
    pub embedded: bool,

    /// Show verbose processing output
    #[arg(short, long)]
    pub verbose: bool,

    /// Show debug processing output
    #[arg(short, long)]
    pub debug: bool,

    /// Allow missing resources: by default, a missing include fails the conversion (a missing
    /// image only logs a warning, except with the docx backend, which needs the file). With this
    /// option, a missing include is skipped with a warning, and other targets aren't checked.
    /// (The docx backend doesn't support it.)
    #[arg(short = 'x', long = "allow-unresolved-targets")]
    pub do_not_resolve_targets: bool,

    /// Give a docx manuscript a title page, with contact details (the author, and the `address`,
    /// `address2`, `address3` and `phone` attributes), the word count, the title and the byline.
    #[cfg(feature = "docx")]
    #[arg(long = "title-page")]
    pub title_page: bool,

    /// Round the title page's word count to the nearest hundred.
    #[cfg(feature = "docx")]
    #[arg(long = "round-word-count", requires = "title_page")]
    pub round_word_count: bool,

    /// Wrap the term backend's lines at this many columns [default: 80, or the terminal's width
    /// if that is narrower]
    #[cfg(feature = "term")]
    #[arg(long, value_name = "N")]
    pub width: Option<u16>,

    /// Style the term backend's output; `auto` does in a terminal, unless `NO_COLOR` is set
    /// [default: auto]
    #[cfg(feature = "term")]
    #[arg(value_enum, long, value_name = "WHEN")]
    pub color: Option<ColorChoice>,

    /// How the term backend shows links; `auto` shows the address unless the terminal is known
    /// to make links [default: auto]
    #[cfg(feature = "term")]
    #[arg(value_enum, long, value_name = "HOW")]
    pub links: Option<LinkChoice>,

    /// Show the source line each line of the term backend's output starts on
    #[cfg(feature = "term")]
    #[arg(long = "with-line-numbers")]
    pub with_line_numbers: bool,

    /// Don't number the lines of source blocks in the term backend's output
    #[cfg(feature = "term")]
    #[arg(long = "no-code-numbers")]
    pub no_code_numbers: bool,

    /// Don't show a table of contents in the term backend's output, even if the document asks for
    /// one with `:toc:`
    #[cfg(feature = "term")]
    #[arg(long = "no-toc")]
    pub no_toc: bool,

    /// Print the term backend's output instead of paging it. The pager is `ASCIIDOCR_PAGER`,
    /// `PAGER` or `less`
    #[cfg(feature = "term")]
    #[arg(long = "no-pager")]
    pub no_pager: bool,

    /// Whether the term backend shows the document's warnings [default: on]
    #[cfg(feature = "term")]
    #[arg(value_enum, long, value_name = "ON|OFF")]
    pub warnings: Option<Warnings>,
}

#[cfg(feature = "term")]
impl Cli {
    /// The first option given that only the term backend has
    pub fn term_option(&self) -> Option<&'static str> {
        [
            ("--width", self.width.is_some()),
            ("--color", self.color.is_some()),
            ("--links", self.links.is_some()),
            ("--with-line-numbers", self.with_line_numbers),
            ("--no-code-numbers", self.no_code_numbers),
            ("--no-toc", self.no_toc),
            ("--no-pager", self.no_pager),
            ("--warnings", self.warnings.is_some()),
        ]
        .into_iter()
        .find_map(|(name, given)| given.then_some(name))
    }
}

#[cfg(feature = "term")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum ColorChoice {
    Auto,
    Always,
    Never,
}

#[cfg(feature = "term")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum LinkChoice {
    Auto,
    Clickable,
    Inline,
}

#[cfg(feature = "term")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Warnings {
    On,
    Off,
}

pub fn read_input(args: &Cli) -> String {
    match args.file.as_str() {
        "-" => io::read_to_string(io::stdin()).expect("Error reading from stdin"),
        _ => match fs::read_to_string(args.file.as_str()) {
            Ok(file_string) => file_string,
            Err(e) => {
                warn!("Unable to read file {:?}: {e}", &args.file.as_str());
                std::process::exit(1)
            }
        },
    }
}

/// Where the output goes: `None` is standard output
pub fn read_output(args: &Cli) -> Option<PathBuf> {
    match args.output {
        Some(ref output) => {
            if output == "-" {
                None
            } else {
                Some(PathBuf::from(output.clone()))
            }
        }
        None => {
            // text to read goes to the terminal, not to a file
            #[cfg(feature = "term")]
            if matches!(args.backend, Backends::Term) {
                return None;
            }
            if args.file == "-" {
                // we put to stdout if stdin following asciidoctor
                None
            } else {
                let mut out_destination = PathBuf::new();
                out_destination.push(args.file.clone());
                match args.backend {
                    Backends::Htmlbook => out_destination.set_extension("html"),
                    Backends::Asciidoctor => out_destination.set_extension("html"),
                    #[cfg(feature = "json")]
                    Backends::Json => out_destination.set_extension("json"),
                    #[cfg(feature = "docx")]
                    Backends::Docx => out_destination.set_extension("docx"),
                    // (`Backends` is non-exhaustive; `run` reports a backend it can't render)
                    _ => false,
                };
                Some(out_destination)
            }
        }
    }
}
