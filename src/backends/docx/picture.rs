//! Reads the images that go into a DOCX file

use std::io::Cursor;

use docx_rs::Pic;
use image::{GenericImageView, ImageError, ImageFormat, error};

/// The most pixels an image can have on a side; docx-rs's measurements overflow past this
const LARGEST_SIDE: u32 = 400_000;

/// Reads an image, which DOCX takes as PNG, so anything else is converted. (`Pic::new` does the
/// same, but panics on a file it can't read.)
pub(super) fn read_picture(file: Vec<u8>) -> Result<Pic, ImageError> {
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
