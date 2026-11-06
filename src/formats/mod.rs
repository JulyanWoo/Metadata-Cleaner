pub mod types;
pub mod png;
pub mod jpeg;
pub mod webp;

pub use types::{ImageFormat, FormatSupport};
pub use png::{PngFile, PngChunk, PngTextEntry};
pub use jpeg::{JpegFile, JpegSegment};
pub use webp::{WebPFile, WebPChunk};

use std::path::Path;

/// Fast dimension extraction without decoding uncompressed pixel buffers.
pub fn read_dimensions(bytes: &[u8], format: ImageFormat) -> Option<(u32, u32)> {
    match format {
        ImageFormat::Png => {
            if let Ok(png) = PngFile::parse(bytes) {
                return png.dimensions();
            }
        }
        ImageFormat::Jpeg => {
            if let Ok(jpeg) = JpegFile::parse(bytes) {
                return jpeg.dimensions();
            }
        }
        ImageFormat::WebP => {
            if let Ok(webp) = WebPFile::parse(bytes) {
                return webp.dimensions();
            }
        }
        _ => {}
    }

    // Fallback: use image reader limits to probe dimensions without decoding raster
    if let Ok(reader) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format() {
        if let Ok(dim) = reader.into_dimensions() {
            return Some(dim);
        }
    }

    None
}

/// Detect format from bytes and optional file path
pub fn detect_format(bytes: &[u8], path: Option<&Path>) -> ImageFormat {
    ImageFormat::detect(bytes, path)
}

