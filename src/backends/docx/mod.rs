//! This module contains document and style-building code for the docx output
mod numbering;
mod page;
mod postprocess;
mod styles;
mod title_page;
mod writer;

use std::{fs, io::Cursor, path::Path};

use docx_rs::{Docx, PageNumType, Paragraph};
use log::warn;

use crate::errors::ConversionError;
use crate::graph::{asg::Asg, header::Header, toc::Toc};

pub use crate::errors::DocxRenderError;

/// What to put in a DOCX file besides the document itself. Start from the default and set what
/// you want.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DocxOptions {
    /// Give the manuscript a title page: contact details (the first author's name and email,
    /// and the `address`, `address2`, `address3` and `phone` attributes), the word count, the
    /// title and the authors. It needs a document title.
    pub title_page: bool,
    /// Round the title page's word count to the nearest hundred
    pub round_word_count: bool,
    /// Don't read the files of block images: each is left out, with a warning, and keeps its
    /// caption. For a document from someone who shouldn't be able to put local files in the
    /// output
    pub skip_images: bool,
}

/// The name the running header gives: the first author's last name, or their full name if no
/// last name could be told apart from it
fn running_header_name(header: &Header) -> Option<&str> {
    let author = header.authors.as_ref()?.first()?;
    [&author.lastname, &author.fullname]
        .into_iter()
        .map(String::as_str)
        .find(|name| !name.is_empty())
}

/// Renders a DOCX file. Some things are still left out, such as inline images.
pub fn render_docx(graph: &Asg, output_path: &Path) -> Result<(), ConversionError> {
    render_docx_with(graph, output_path, &DocxOptions::default())
}

/// Like [`render_docx`], with options
pub fn render_docx_with(
    graph: &Asg,
    output_path: &Path,
    options: &DocxOptions,
) -> Result<(), ConversionError> {
    // the file is only written once the whole document is, so that a failed conversion leaves
    // an existing one alone
    let file = render_docx_to_bytes(graph, options)?;
    fs::write(output_path, file)
        .map_err(|e| ConversionError::OutputFile(output_path.to_path_buf(), e))
}

/// Renders a DOCX file to memory, for a caller that has somewhere other than a file to put it.
/// The images the document names are read from disk, unless `options.skip_images` is set. One
/// that can't be read is left out, with a warning.
///
/// ```
/// use asciidocr::backends::docx::{DocxOptions, render_docx_to_bytes};
/// use asciidocr::parser::Parser;
/// use asciidocr::scanner::Scanner;
///
/// let graph = Parser::default().parse(Scanner::new("= A Story\n\nIt was a dark night.\n"))?;
/// let docx = render_docx_to_bytes(&graph, &DocxOptions::default())?;
/// assert!(docx.starts_with(b"PK"));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn render_docx_to_bytes(
    graph: &Asg,
    options: &DocxOptions,
) -> Result<Vec<u8>, ConversionError> {
    let mut writer = writer::DocxWriter::new();
    writer.set_skip_images(options.skip_images || graph.base_directory.is_none());
    writer.set_base_directory(graph.base_directory.clone().unwrap_or_default());
    writer.set_cross_reference_targets(&graph.blocks);
    writer.add_inline_targets(&graph.inline_ids);
    writer.set_layout(graph);
    let contents = Toc::of(graph);
    let contents_at = contents
        .as_ref()
        .and_then(|contents| contents.goes_before(&graph.blocks));
    writer.set_contents(contents);
    let author = graph.header.as_ref().and_then(running_header_name);
    let mut docx = page::asciidocr_default_docx(author);

    // the title goes on its own page, or at the top of the text
    let title = graph
        .header
        .as_ref()
        .filter(|header| !header.title.is_empty());
    match title {
        Some(header) if options.title_page => {
            let page = title_page::title_page(&mut writer, graph, header, options.round_word_count);
            docx = page
                .into_iter()
                .fold(docx, Docx::add_paragraph)
                .page_num_type(PageNumType::new().start(1));
        }
        Some(header) => {
            let para = Paragraph::new().style("Title");
            docx = docx.add_paragraph(writer.add_inlines_to_para(para, &header.title));
        }
        None if options.title_page => {
            warn!("A title page needs a document title, so none was written");
        }
        None => {}
    }

    // Add document contents
    for (i, block) in graph.blocks.iter().enumerate() {
        if contents_at == Some(i) {
            writer.write_contents(&mut docx);
        }
        writer.write_block(&mut docx, block)?
    }
    writer.finish(&mut docx);
    let mut xml_docx = docx.build();
    postprocess::fix_up(&mut xml_docx);
    let mut file = Cursor::new(Vec::new());
    xml_docx
        .pack(&mut file)
        .map_err(|e| ConversionError::DocxRender(DocxRenderError::ZipFileError(e.into())))?;
    Ok(file.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::blocks::{Block, BlockMacro, BlockMacroName};

    /// A conversion that fails leaves an existing output file alone
    #[test]
    fn failed_conversion_keeps_the_output_file() {
        let output = tempfile::NamedTempFile::new().unwrap();
        fs::write(output.path(), "earlier").unwrap();
        let video = BlockMacro::new(BlockMacroName::Video, "a.mp4".into(), None, vec![]);
        let mut graph = Asg::new();
        graph.blocks.push(Block::BlockMacro(video));
        let error = render_docx(&graph, output.path()).expect_err("DOCX has no video");
        assert!(error.to_string().contains("Video"), "{error}");
        assert_eq!(fs::read_to_string(output.path()).unwrap(), "earlier");
    }
}
