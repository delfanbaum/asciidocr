mod cli;
mod logger;
#[cfg(feature = "term")]
mod pager;
#[cfg(feature = "json")]
mod tck;
#[cfg(feature = "term")]
mod term;

use anyhow::{Context, Result, bail};
use clap::Parser;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;

use asciidocr::{
    backends::{
        Backends,
        asciidoctor::{render_asciidoctor_html, render_asciidoctor_html_embedded},
        htmlbook::{render_htmlbook, render_htmlbook_embedded},
    },
    parser::Parser as AdocParser,
    paths,
    scanner::Scanner,
};

#[cfg(feature = "docx")]
use asciidocr::backends::docx::{DocxOptions, render_docx_with};

use cli::{Cli, read_input, read_output};

fn main() {
    let args = Cli::parse();

    // debug is the more detailed level, so it wins when both flags are given
    let verbosity = if args.debug {
        log::LevelFilter::Debug
    } else if args.verbose {
        log::LevelFilter::Info
    } else {
        log::LevelFilter::Warn
    };

    #[cfg(feature = "term")]
    let verbosity = if args.warnings == Some(cli::Warnings::Off) {
        log::LevelFilter::Error
    } else {
        verbosity
    };

    logger::init(verbosity);

    if let Err(e) = run(args) {
        // warnings held for a pager that is never going to start
        #[cfg(feature = "term")]
        logger::take_warnings()
            .iter()
            .for_each(|warning| log::warn!("{warning}"));
        // (`#` adds the underlying error to the context, if there is any)
        eprintln!(
            "Error converting document: {}",
            logger::clean(&format!("{:#}", e))
        );
        std::process::exit(1)
    }
}

fn run(args: Cli) -> Result<()> {
    if args.file != "-" && !is_asciidoc_file(Path::new(&args.file)) {
        bail!(
            "{} is not an AsciiDoc file (.adoc, .asciidoc or .txt)",
            args.file
        );
    }

    #[cfg(feature = "docx")]
    if args.title_page && !matches!(args.backend, Backends::Docx) {
        bail!("--title-page is only for the docx backend");
    }

    #[cfg(feature = "term")]
    if let Some(option) = args.term_option()
        && !matches!(args.backend, Backends::Term)
    {
        bail!("{option} is only for the term backend");
    }

    let output = read_output(&args);
    // checked before anything is read, let alone written
    if !args.count
        && let Some(path) = &output
        && args.file != "-"
        && is_same_file(Path::new(&args.file), path)
    {
        bail!(
            "writing to {} would overwrite the input file; name another with -o",
            path.display()
        );
    }

    let mut parser = AdocParser::new(PathBuf::from(&args.file));
    if args.do_not_resolve_targets {
        parser.resolve_targets = false;
        parser.skip_unresolved_includes = true;
    }

    parser.set_backend(&args.backend);
    for attribute in &args.attributes {
        parser.set_attribute(
            &attribute.name,
            attribute.value.as_deref(),
            attribute.is_default,
        );
    }

    let input = read_input(&args);
    #[cfg(feature = "json")]
    if matches!(args.backend, Backends::Json)
        && args.file == "-"
        && let Some(request) = tck::Request::read(&input)
    {
        request.check()?;
        request.set_attributes(&mut parser);
        let answer = request.answer(&parser.parse(Scanner::new(&request.contents))?)?;
        return render_string(serde_json::to_string_pretty(&answer)?, output);
    }
    #[cfg(feature = "term")]
    let destination = (matches!(args.backend, Backends::Term) && !args.count)
        .then(|| term::Destination::new(&args, output.clone()));
    let graph = parser.parse(Scanner::new(&input))?;
    if args.count {
        let count = graph.word_count();
        let words = if count == 1 { "word" } else { "words" };
        println!("{count} {words} in {}", args.file);
        return Ok(());
    }

    if let Some(path) = &output
        && parser
            .included_files()
            .iter()
            .any(|included| is_same_file(included, path))
    {
        bail!(
            "writing to {} would overwrite an included file; name another with -o",
            path.display()
        );
    }

    match args.backend {
        Backends::Htmlbook => match args.embedded {
            true => render_string(render_htmlbook_embedded(&graph)?, output),
            false => render_string(render_htmlbook(&graph)?, output),
        },

        Backends::Asciidoctor => match args.embedded {
            true => render_string(render_asciidoctor_html_embedded(&graph)?, output),
            false => render_string(render_asciidoctor_html(&graph)?, output),
        },

        #[cfg(feature = "json")]
        Backends::Json => render_string(serde_json::to_string_pretty(&graph)?, output),

        #[cfg(feature = "docx")]
        Backends::Docx => {
            if args.do_not_resolve_targets {
                eprintln!(
                    "Error: the docx backend does not support parsing without target resolution."
                );
                std::process::exit(1)
            }

            if let Some(output_path) = output {
                let mut options = DocxOptions::default();
                options.title_page = args.title_page;
                options.round_word_count = args.round_word_count;
                render_docx_with(&graph, &output_path, &options)?;
                Ok(())
            } else {
                eprintln!("Error: can't send docx backend to stdout");
                std::process::exit(1)
            }
        }

        #[cfg(feature = "term")]
        Backends::Term => match destination {
            Some(destination) => destination.show(&args, &graph),
            None => Ok(()),
        },

        // (`Backends` is non-exhaustive, so a new one has to be added here too)
        _ => bail!("the command line can't render this backend"),
    }
}

/// Whether a file's extension is one AsciiDoc files have
fn is_asciidoc_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["adoc", "asciidoc", "txt"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// Whether two paths name the same file; a path to nothing is no file's
fn is_same_file(first: &Path, second: &Path) -> bool {
    // hard links to a file have paths of their own
    #[cfg(unix)]
    if let (Ok(first), Ok(second)) = (fs::metadata(first), fs::metadata(second)) {
        return first.dev() == second.dev() && first.ino() == second.ino();
    }
    match (paths::canonicalize(first), paths::canonicalize(second)) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}

fn render_string(result: String, output_destination: Option<PathBuf>) -> Result<()> {
    match output_destination {
        Some(out_file) => fs::write(&out_file, result)
            .with_context(|| format!("unable to write {}", out_file.display()))?,
        None => println!("{}", result),
    }
    Ok(())
}
