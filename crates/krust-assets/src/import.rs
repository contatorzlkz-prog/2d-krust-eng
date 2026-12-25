use image::{DynamicImage, ImageFormat};
use std::io::Cursor;

pub const MAX_TEXTURE_DIMENSION: u32 = 8192;
const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct ImportedTexture {
    pub width: u32,
    pub height: u32,
    /// Pixels are tightly packed RGBA8, row-major, top-to-bottom.
    pub rgba8: Vec<u8>,
    pub content_hash: [u8; 32],
}

#[derive(Debug)]
pub enum ImportError {
    Decode(image::ImageError),
    InvalidDimensions { width: u32, height: u32 },
    ImageTooLarge,
}
impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Decode(error) => write!(f, "could not decode PNG: {error}"),
            Self::InvalidDimensions { width, height } => {
                write!(f, "invalid image dimensions: {width}x{height}")
            }
            Self::ImageTooLarge => write!(f, "decoded image exceeds the 256 MiB import limit"),
        }
    }
}
impl std::error::Error for ImportError {}

/// Imports PNG bytes into a normalized RGBA8 representation.
pub fn import_png(bytes: &[u8]) -> Result<ImportedTexture, ImportError> {
    let image = image::load(Cursor::new(bytes), ImageFormat::Png).map_err(ImportError::Decode)?;
    convert_image(image)
}

fn convert_image(image: DynamicImage) -> Result<ImportedTexture, ImportError> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 || width > MAX_TEXTURE_DIMENSION || height > MAX_TEXTURE_DIMENSION
    {
        return Err(ImportError::InvalidDimensions { width, height });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(ImportError::ImageTooLarge)?;
    if expected > MAX_DECODED_BYTES {
        return Err(ImportError::ImageTooLarge);
    }
    let rgba8 = image.to_rgba8().into_raw();
    let content_hash = *blake3::hash(&rgba8).as_bytes();
    Ok(ImportedTexture {
        width,
        height,
        rgba8,
        content_hash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgba};

    #[test]
    fn png_import_preserves_rgba_pixels() {
        let image = ImageBuffer::from_pixel(2, 1, Rgba([10, 20, 30, 40]));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(image)
            .write_to(&mut bytes, ImageFormat::Png)
            .expect("encode");
        let imported = import_png(bytes.get_ref()).expect("import");
        assert_eq!((imported.width, imported.height), (2, 1));
        assert_eq!(imported.rgba8, vec![10, 20, 30, 40, 10, 20, 30, 40]);
    }

    #[test]
    fn identical_pixels_have_identical_hashes() {
        let image = ImageBuffer::from_pixel(1, 1, Rgba([1, 2, 3, 4]));
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(image)
            .write_to(&mut bytes, ImageFormat::Png)
            .expect("encode");
        let first = import_png(bytes.get_ref()).expect("first");
        let second = import_png(bytes.get_ref()).expect("second");
        assert_eq!(first.content_hash, second.content_hash);
    }
}
