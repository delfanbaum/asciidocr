use asciidocr::backends::Backends;
use clap::Parser;
use log::warn;
use std::{fs, io, path::PathBuf};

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
