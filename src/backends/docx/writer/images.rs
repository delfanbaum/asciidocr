//! Writes images

use std::{fs, io};

use docx_rs::{Docx, LineSpacing, Paragraph, Pic, Run};
use log::warn;

use crate::errors::DocxRenderError;
use crate::graph::blocks::{BlockMacro, BlockMacroName};

use crate::backends::docx::page::{ADMONITION_INDENT, TEXT_HEIGHT};
use crate::backends::docx::styles::DocumentStyles;

use super::inlines::{LinkTarget, Piece};
use super::*;
use crate::graph::substitutions::{decode_references, percent_decode};
use image::{GenericImageView, ImageError, ImageFormat, error};
use std::io::Cursor;

impl DocxWriter {
    pub(super) fn add_block_macro(
        &mut self,
        docx: &mut Docx,
        block: &BlockMacro,
    ) -> Result<(), DocxRenderError> {
        if matches!(block.name, BlockMacroName::Toc) {
            self.add_contents_macro(docx, block);
            return Ok(());
        }
        if !matches!(block.name, BlockMacroName::Image) {
            return Err(DocxRenderError::UnsupportedBlock(format!(
                "{:?}",
                block.name
            )));
        }
        if self.skip_images {
            let line = block.line();
            warn!(
                "Line {line}: Images are not being read; leaving out {}",
                block.target
            );
        } else {
            match self.add_picture(docx, block) {
                // One picture shouldn't cost the whole document
                Err(DocxRenderError::ImageError(target, error)) => {
                    let line = block.line();
                    warn!("Line {line}: Unable to read image {target:?}: {error}; leaving it out");
                }
                written => written?,
            }
        }
        if block.caption.is_empty() {
            return Ok(());
        }
        self.figure_count += 1;
        let number = format!("Figure {}. ", self.figure_count);
        self.in_style(docx, DocumentStyles::Caption, |writer, docx| {
            let para = Paragraph::new().add_run(Run::new().add_text(number));
            let para = writer.add_inlines_to_para(para, &block.caption);
            writer.add_paragraph(docx, para);
            Ok(())
        })
    }

    /// Reads a block image's file and writes the picture
    fn add_picture(&mut self, docx: &mut Docx, block: &BlockMacro) -> Result<(), DocxRenderError> {
        let target = decode_references(&block.target);
        let buf = self
            .read_image_file(&target)
            .map_err(|e| DocxRenderError::ImageError(target.clone(), e))?;
        let mut image = read_picture(buf).map_err(|e| {
            let reason = std::io::Error::new(std::io::ErrorKind::InvalidData, e);
            DocxRenderError::ImageError(target, reason)
        })?;
        self.picture_count += 1;
        image.id = format!("rIdImage{}", self.picture_count);
        let image = self.fit_to_page(image);
        let link = block
            .metadata()
            .and_then(|metadata| metadata.attributes.get("link"))
            .filter(|link| !link.is_empty())
            .map(|link| decode_references(link));
        self.in_style(docx, DocumentStyles::Figure, |writer, docx| {
            let picture = Run::new().add_image(image);
            let piece = match link {
                Some(link) => Piece::Link(LinkTarget::Address(link), vec![picture]),
                None => Piece::run(picture),
            };
            let para = writer.add_pieces(Paragraph::new(), vec![piece]);
            let para = if block.caption.is_empty() {
                para.line_spacing(LineSpacing::new().line(240).after(240))
            } else {
                para.keep_next(true)
            };
            writer.add_paragraph(docx, para);
            Ok(())
        })
    }

    /// Reads the file with this path or, if there is none, the one it is when read as part of a URL
    /// (`a%23b.png` is `a#b.png`), which is how HTML needs some names to be written
    fn read_image_file(&self, target: &str) -> io::Result<Vec<u8>> {
        fs::read(self.base_directory.join(target)).or_else(|error| {
            let decoded = percent_decode(target);
            if error.kind() == io::ErrorKind::NotFound && decoded != target {
                fs::read(self.base_directory.join(decoded)).map_err(|_| error)
            } else {
                Err(error)
            }
        })
    }

    /// Scales an image that is wider or taller than the room for it, keeping its shape
    fn fit_to_page(&self, image: Pic) -> Pic {
        let mut indent = self.context.block_indent;
        if self.context.in_admonition {
            indent += 2 * ADMONITION_INDENT;
        }
        // (image sizes are in EMUs, 635 to a twentieth of a point)
        let emus = |twips: usize| twips as u64 * 635;
        let max_width = emus(self.room(indent));
        let max_height = emus(TEXT_HEIGHT);
        let (mut width, mut height) = (u64::from(image.size.0), u64::from(image.size.1));
        if width > max_width {
            (width, height) = (max_width, height * max_width / width);
        }
        if height > max_height {
            (width, height) = (width * max_height / height, max_height);
        }
        image.size(width as u32, height as u32)
    }
}

/// The most pixels an image can have on a side; docx-rs's measurements overflow past this
const LARGEST_SIDE: u32 = 400_000;

/// Reads an image, which DOCX takes as PNG, so anything else is converted. (`Pic::new` does the
/// same, but panics on a file it can't read.)
fn read_picture(file: Vec<u8>) -> Result<Pic, ImageError> {
    let format = image::guess_format(&file)?;
    let image = image::load_from_memory_with_format(&file, format)?;
    let (width, height) = image.dimensions();
    if width.max(height) > LARGEST_SIDE {
        return Err(ImageError::Limits(error::LimitError::from_kind(
            error::LimitErrorKind::DimensionError,
        )));
    }
    let png = if format == ImageFormat::Png {
        file
    } else {
        let mut png = Cursor::new(vec![]);
        image.write_to(&mut png, ImageFormat::Png)?;
        png.into_inner()
    };
    Ok(Pic::new_with_dimensions(png, width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_block_macros_are_an_error() {
        let block = BlockMacro::new(BlockMacroName::Video, String::new(), None, vec![]);
        let result = DocxWriter::new().add_block_macro(&mut Docx::new(), &block);
        assert!(matches!(result, Err(DocxRenderError::UnsupportedBlock(_))));
    }
}
