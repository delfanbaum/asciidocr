//! Makes a DOCX manuscript of a book from a Markdown file for each chapter:
//!
//! ```console
//! cargo run -p asciidocr-markdown --example book -- "Title" "Author" book.docx one.md two.md
//! ```
//!
//! A `#` heading starts a chapter, images are found from the file they are in, and a code block
//! marked `verse` is a poem.

use std::error::Error;
use std::path::{Path, PathBuf};

use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
use asciidocr::graph::build::{Block, DocumentBuilder, Inline};
use asciidocr_markdown::{CodeBlock, Options, convert_with, inlines, use_github_ids};

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args().skip(1);
    let (Some(title), Some(author), Some(output)) =
        (arguments.next(), arguments.next(), arguments.next())
    else {
        return Err("usage: book TITLE AUTHOR OUTPUT.docx CHAPTER.md...".into());
    };

    let mut book = DocumentBuilder::new();
    book.title([Inline::text(&title)]).author(&author, None);
    book.attribute("doctype", "book");
    // (so that images are read; each file's are from its own directory, below)
    book.base_directory("");
    use_github_ids(&mut book);

    for file in arguments.map(PathBuf::from) {
        let mut options = Options::default();
        options.first_heading_is_title = false;
        options.smart_punctuation = true;
        options.image_directory = file.parent().unwrap_or(Path::new("")).display().to_string();
        let markdown = std::fs::read_to_string(&file)?;
        for block in convert_with(&markdown, &options, |code| poem(code, &options)).blocks {
            book.push(block);
        }
    }

    let docx = render_docx_to_bytes(&book.finish()?, &DocxOptions::default())?;
    std::fs::write(output, docx)?;
    Ok(())
}

/// A poem, if that is what a code block is marked as. Its lines have Markdown in them, and keep the
/// spaces they start with
fn poem(code: &CodeBlock, options: &Options) -> Option<Vec<Block>> {
    if code.language() != Some("verse") {
        return None;
    }
    let mut poem = vec![];
    for (number, line) in code.code.lines().enumerate() {
        if number > 0 {
            poem.push(Inline::text("\n"));
        }
        let words = line.trim_start();
        poem.push(Inline::text(&line[..line.len() - words.len()]));
        poem.extend(inlines(words, code.line + 1 + number, options));
    }
    Some(vec![Block::verse(poem).at_line(code.line)])
}
