//! This module contains document and style-building code for the docx output
mod document;
mod numbering;
mod styles;

use std::{fs, io::Cursor, path::Path};

use docx_rs::Paragraph;

use crate::errors::ConversionError;
use crate::graph::{asg::Asg, header::Header};

pub use self::document::DocxRenderError;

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
    let mut writer = document::DocxWriter::new();
    writer.set_base_directory(graph.base_directory.clone());
    let author = graph.header.as_ref().and_then(running_header_name);
    let mut docx = document::asciidocr_default_docx(author);

    // Add document title if present
    if let Some(header) = &graph.header
        && !header.title.is_empty()
    {
        let mut para = Paragraph::new().style("Title");
        para = writer.add_inlines_to_para(para, header.title());
        docx = docx.add_paragraph(para);
    }

    // Add document contents
    for block in graph.blocks.iter() {
        docx = writer.add_block_to_doc(docx, block)?
    }
    let mut xml_docx = docx.build();
    xml_docx.settings = strip_east_asian_layout_flags(xml_docx.settings);
    xml_docx.styles = strip_default_normal_style(xml_docx.styles);
    // the file is only written once the whole document is, so that a failed conversion leaves
    // an existing one alone
    let mut file = Cursor::new(Vec::new());
    xml_docx
        .pack(&mut file)
        .map_err(|_| ConversionError::DocxRender(DocxRenderError::ZipFileError))?;
    fs::write(output_path, file.into_inner())
        .map_err(|e| ConversionError::OutputFile(output_path.to_path_buf(), e))
}
