use std::path::Path;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ImageFormat {
    Png,
    Jpeg,
    WebP,
    Tiff,
    Heic,
    Unknown,
}

impl ImageFormat {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::WebP => "WebP",
            Self::Tiff => "TIFF",
            Self::Heic => "HEIC",
            Self::Unknown => "Desconocido",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
            Self::Tiff => "tiff",
            Self::Heic => "heic",
            Self::Unknown => "bin",
        }
    }

    pub fn is_clean_supported_lossless(&self) -> bool {
        matches!(self, Self::Png | Self::Jpeg | Self::WebP)
    }

    pub fn support_level(&self) -> FormatSupport {
        match self {
            Self::Png | Self::Jpeg | Self::WebP => FormatSupport::SupportedCleanLossless,
            Self::Tiff | Self::Heic => FormatSupport::InspectionOnly,
            Self::Unknown => FormatSupport::Unsupported,
        }
    }

    /// Sniff format from the first bytes (magic numbers) of the buffer.
    pub fn from_magic_bytes(bytes: &[u8]) -> Self {
        if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
            return Self::Png;
        }

        if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            return Self::Jpeg;
        }

        if bytes.len() >= 12
            && &bytes[0..4] == b"RIFF"
            && &bytes[8..12] == b"WEBP"
        {
            return Self::WebP;
        }

        if bytes.len() >= 4
            && ((&bytes[0..4] == b"II*\x00") || (&bytes[0..4] == b"MM\x00*"))
        {
            return Self::Tiff;
        }

        if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
            let brand = &bytes[8..12];
            if brand == b"heic"
                || brand == b"heix"
                || brand == b"heim"
                || brand == b"heis"
                || brand == b"mif1"
                || brand == b"msf1"
            {
                return Self::Heic;
            }
        }

        Self::Unknown
    }

    /// Helper to identify format from bytes first, and if unknown fallback to file extension.
    pub fn detect(bytes: &[u8], path: Option<&Path>) -> Self {
        let magic = Self::from_magic_bytes(bytes);
        if magic != Self::Unknown {
            return magic;
        }

        if let Some(p) = path {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                let ext_lower = ext.to_lowercase();
                return match ext_lower.as_str() {
                    "png" => Self::Png,
                    "jpg" | "jpeg" | "jpe" => Self::Jpeg,
                    "webp" => Self::WebP,
                    "tif" | "tiff" => Self::Tiff,
                    "heic" | "heif" => Self::Heic,
                    _ => Self::Unknown,
                };
            }
        }

        Self::Unknown
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FormatSupport {
    /// Fully supported: lossless container-level stripping, zero pixel changes.
    SupportedCleanLossless,
    /// Metadata inspection supported, but binary cleaning not safely available.
    InspectionOnly,
    /// Unsupported file format.
    Unsupported,
}

