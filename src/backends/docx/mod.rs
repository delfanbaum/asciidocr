//! This module contains document and style-building code for the docx output
mod document;
mod numbering;
mod picture;
mod schema;
mod styles;
mod title_page;

use std::{fs, io::Cursor, path::Path};

use docx_rs::{Docx, PageNumType, Paragraph};
use log::warn;

use crate::errors::ConversionError;
use crate::graph::{asg::Asg, header::Header};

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
}

/// docx-rs hardcodes `useFELayout` and `balanceSingleByteDoubleByteWidth` into `settings.xml`.
/// Word and LibreOffice treat those as East Asian layout modes and add extra space at the
/// boundaries of bold/italic runs, which shows up as doubled spaces around emphasis. docx-rs
/// offers no way to turn them off, so we remove them from the generated settings part.
fn strip_east_asian_layout_flags(settings: Vec<u8>) -> Vec<u8> {
    String::from_utf8_lossy(&settings)
        .replace("<w:useFELayout />", "")
        .replace("<w:balanceSingleByteDoubleByteWidth />", "")
        .into_bytes()
}

/// docx-rs always writes its own empty `Normal` style ahead of the styles we add, so
/// `styles.xml` ends up with two definitions. Word uses the first one (and so ignores our font,
/// size, spacing and indent) while LibreOffice uses the last; we drop the empty one.
fn strip_default_normal_style(styles: Vec<u8>) -> Vec<u8> {
    const EMPTY_NORMAL: &str = r#"<w:style w:type="paragraph" w:styleId="Normal"><w:name w:val="Normal" /><w:rPr /><w:pPr><w:rPr /></w:pPr><w:qFormat /></w:style>"#;
    String::from_utf8_lossy(&styles)
        .replacen(EMPTY_NORMAL, "", 1)
        .into_bytes()
}

/// docx-rs writes neither a note's number at the start of the note nor the two notes that draw
/// the lines above footnotes, so we put them into the generated footnotes part
fn finish_footnotes(footnotes: Vec<u8>) -> Vec<u8> {
    let number = format!(
        r#"<w:t xml:space="preserve">{}</w:t>"#,
        document::FOOTNOTE_NUMBER
    );
    let separator = |kind: &str, id: i8| {
        format!(
            r#"<w:footnote w:type="{kind}" w:id="{id}"><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto" /></w:pPr><w:r><w:{kind} /></w:r></w:p></w:footnote>"#
        )
    };
    let footnotes = String::from_utf8_lossy(&footnotes).replace(&number, "<w:footnoteRef />");
    // a document with no footnotes has an empty part, which needs nothing
    match footnotes.find("<w:footnote ") {
        Some(first) => {
            let (before, notes) = footnotes.split_at(first);
            let separators = separator("separator", -1) + &separator("continuationSeparator", 0);
            format!("{before}{separators}{notes}").into_bytes()
        }
        None => footnotes.into_bytes(),
    }
}

/// docx-rs lists links' relationships in a random order, so we sort the relationships, to write
/// the same file for the same document
fn sort_relationships(rels: Vec<u8>) -> Vec<u8> {
    const START: &str = "<Relationship ";
    let rels = String::from_utf8_lossy(&rels);
    let (Some(first), Some(end)) = (rels.find(START), rels.rfind("</Relationships>")) else {
        return rels.into_owned().into_bytes();
    };
    let mut each: Vec<&str> = rels[first..end].split_inclusive("/>").collect();
    each.sort_unstable();
    format!("{}{}{}", &rels[..first], each.concat(), &rels[end..]).into_bytes()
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

/// !Experimental! Renders a Docx file. Some [`Asg`] blocks are still unsupported.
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
/// The images the document names are still read from disk.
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
    let mut writer = document::DocxWriter::new();
    writer.set_base_directory(graph.base_directory.clone());
    writer.set_cross_reference_targets(&graph.blocks);
    let author = graph.header.as_ref().and_then(running_header_name);
    let mut docx = document::asciidocr_default_docx(author);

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
            docx = docx.add_paragraph(writer.add_inlines_to_para(para, header.title()));
        }
        None if options.title_page => {
            warn!("A title page needs a document title, so none was written");
        }
        None => {}
    }

    // Add document contents
    for block in graph.blocks.iter() {
        docx = writer.add_block_to_doc(docx, block)?
    }
    writer.finish(&mut docx);
    let mut xml_docx = docx.build();
    xml_docx.settings = strip_east_asian_layout_flags(xml_docx.settings);
    xml_docx.styles = strip_default_normal_style(xml_docx.styles);
    xml_docx.footnotes = finish_footnotes(xml_docx.footnotes);
    xml_docx.document_rels = sort_relationships(xml_docx.document_rels);
    // (last, as the changes above look for docx-rs's own output)
    for part in [
        &mut xml_docx.document,
        &mut xml_docx.styles,
        &mut xml_docx.numberings,
        &mut xml_docx.footnotes,
    ]
    .into_iter()
    .chain(&mut xml_docx.headers)
    {
        *part = schema::order_elements(std::mem::take(part));
    }
    let mut file = Cursor::new(Vec::new());
    xml_docx
        .pack(&mut file)
        .map_err(|e| ConversionError::DocxRender(DocxRenderError::ZipFileError(e.into())))?;
    Ok(file.into_inner())
}
