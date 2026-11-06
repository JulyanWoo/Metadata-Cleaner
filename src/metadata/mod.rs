pub mod models;
pub mod c2pa;
pub mod exif;
pub mod xmp;
pub mod signatures;

pub use models::{DetectionState, MetadataCategory, MetadataField, MetadataReport};
pub use c2pa::{C2paInfo, C2paParser};
pub use exif::{ExifInfo, ExifParser};
pub use xmp::{XmpInfo, XmpParser};
pub use signatures::SignatureEngine;

use std::path::Path;
use crate::formats::{detect_format, ImageFormat, PngFile, JpegFile, WebPFile};

pub fn inspect_metadata(bytes: &[u8], path: Option<&Path>) -> Result<MetadataReport, String> {
    let format = detect_format(bytes, path);
    let file_name = path
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| format!("archivo.{}", format.extension()));

    let file_size = bytes.len() as u64;
    let mut fields = Vec::new();
    let mut dimensions = None;

    let mut corpus = String::new();
    let mut has_c2pa = false;
    let mut has_jumbf = false;
    let mut has_exif = false;
    let mut has_xmp = false;
    let mut has_text_chunks = false;

    // Add format and basic container info
    fields.push(MetadataField::new(
        MetadataCategory::ContainerInfo,
        "Formato",
        format.name(),
    ));
    fields.push(MetadataField::new(
        MetadataCategory::ContainerInfo,
        "Tamaño",
        crate::utils::files::format_file_size(file_size),
    ));

    match format {
        ImageFormat::Png => {
            match PngFile::parse(bytes) {
                Ok(png) => {
                    dimensions = png.dimensions();
                    if let Some((w, h)) = dimensions {
                        fields.push(MetadataField::new(
                            MetadataCategory::ContainerInfo,
                            "Resolución",
                            format!("{w} × {h}"),
                        ));
                    }

                    // Scan chunks
                    for chunk in &png.chunks {
                        let _t_name = chunk.type_name();
                        if chunk.is_type(b"caBX") || chunk.is_type(b"c2pa") {
                            has_c2pa = true;
                            has_jumbf = true;
                            let c2pa_info = C2paParser::parse(&chunk.data);
                            for f in c2pa_info.fields {
                                corpus.push_str(&f.value);
                                corpus.push(' ');
                                fields.push(f);
                            }
                        } else if chunk.is_type(b"eXIf") {
                            has_exif = true;
                            let exif_info = ExifParser::parse(&chunk.data);
                            for f in exif_info.fields {
                                corpus.push_str(&f.value);
                                corpus.push(' ');
                                fields.push(f);
                            }
                        }
                    }

                    // Extract text chunks (tEXt, zTXt, iTXt)
                    let text_entries = png.extract_text_entries();
                    if !text_entries.is_empty() {
                        has_text_chunks = true;
                        for entry in text_entries {
                            corpus.push_str(&entry.keyword);
                            corpus.push(' ');
                            corpus.push_str(&entry.text);
                            corpus.push(' ');

                            // Check if this text entry itself represents an XMP packet or C2PA
                            if entry.keyword.to_lowercase() == "xml:com.adobe.xmp" {
                                has_xmp = true;
                                let xmp_info = XmpParser::parse(&entry.text);
                                for f in xmp_info.fields {
                                    corpus.push_str(&f.value);
                                    corpus.push(' ');
                                    fields.push(f);
                                }
                            } else {
                                fields.push(MetadataField::new(
                                    MetadataCategory::IptcOrText,
                                    format!("{}: {}", entry.chunk_type, entry.keyword),
                                    entry.text,
                                ));
                            }
                        }
                    }
                }
                Err(err) => {
                    return Ok(MetadataReport {
                        file_path: path.map(|p| p.to_path_buf()).unwrap_or_default(),
                        file_name,
                        format,
                        dimensions: None,
                        file_size,
                        detection_state: DetectionState::IncompleteAnalysis { reason: err },
                        fields,
                        has_c2pa: false,
                        has_exif: false,
                        has_xmp: false,
                        has_text_chunks: false,
                    });
                }
            }
        }
        ImageFormat::Jpeg => {
            match JpegFile::parse(bytes) {
                Ok(jpeg) => {
                    dimensions = jpeg.dimensions();
                    if let Some((w, h)) = dimensions {
                        fields.push(MetadataField::new(
                            MetadataCategory::ContainerInfo,
                            "Resolución",
                            format!("{w} × {h}"),
                        ));
                    }

                    // EXIF from APP1
                    if let Some(exif_bytes) = jpeg.extract_app1_exif() {
                        has_exif = true;
                        let exif_info = ExifParser::parse(exif_bytes);
                        for f in exif_info.fields {
                            corpus.push_str(&f.value);
                            corpus.push(' ');
                            fields.push(f);
                        }
                    }

                    // XMP from APP1
                    if let Some(xmp_str) = jpeg.extract_app1_xmp() {
                        has_xmp = true;
                        let xmp_info = XmpParser::parse(xmp_str);
                        for f in xmp_info.fields {
                            corpus.push_str(&f.value);
                            corpus.push(' ');
                            fields.push(f);
                        }
                    }

                    // APP11 C2PA / JUMBF
                    let jumbf_slices = jpeg.extract_app11_jumbf();
                    if !jumbf_slices.is_empty() {
                        has_c2pa = true;
                        has_jumbf = true;
                        for slice in jumbf_slices {
                            let c2pa_info = C2paParser::parse(slice);
                            for f in c2pa_info.fields {
                                corpus.push_str(&f.value);
                                corpus.push(' ');
                                fields.push(f);
                            }
                        }
                    }

                    // Comments
                    let comments = jpeg.extract_comments();
                    if !comments.is_empty() {
                        has_text_chunks = true;
                        for c in comments {
                            corpus.push_str(&c);
                            corpus.push(' ');
                            fields.push(MetadataField::new(
                                MetadataCategory::IptcOrText,
                                "JPEG Comment",
                                c,
                            ));
                        }
                    }
                }
                Err(err) => {
                    return Ok(MetadataReport {
                        file_path: path.map(|p| p.to_path_buf()).unwrap_or_default(),
                        file_name,
                        format,
                        dimensions: None,
                        file_size,
                        detection_state: DetectionState::IncompleteAnalysis { reason: err },
                        fields,
                        has_c2pa: false,
                        has_exif: false,
                        has_xmp: false,
                        has_text_chunks: false,
                    });
                }
            }
        }
        ImageFormat::WebP => {
            match WebPFile::parse(bytes) {
                Ok(webp) => {
                    dimensions = webp.dimensions();
                    if let Some((w, h)) = dimensions {
                        fields.push(MetadataField::new(
                            MetadataCategory::ContainerInfo,
                            "Resolución",
                            format!("{w} × {h}"),
                        ));
                    }

                    if let Some(exif_bytes) = webp.extract_exif() {
                        has_exif = true;
                        let exif_info = ExifParser::parse(exif_bytes);
                        for f in exif_info.fields {
                            corpus.push_str(&f.value);
                            corpus.push(' ');
                            fields.push(f);
                        }
                    }

                    if let Some(xmp_str) = webp.extract_xmp() {
                        has_xmp = true;
                        let xmp_info = XmpParser::parse(xmp_str);
                        for f in xmp_info.fields {
                            corpus.push_str(&f.value);
                            corpus.push(' ');
                            fields.push(f);
                        }
                    }

                    if let Some(c2pa_bytes) = webp.extract_c2pa() {
                        has_c2pa = true;
                        has_jumbf = true;
                        let c2pa_info = C2paParser::parse(c2pa_bytes);
                        for f in c2pa_info.fields {
                            corpus.push_str(&f.value);
                            corpus.push(' ');
                            fields.push(f);
                        }
                    }
                }
                Err(err) => {
                    return Ok(MetadataReport {
                        file_path: path.map(|p| p.to_path_buf()).unwrap_or_default(),
                        file_name,
                        format,
                        dimensions: None,
                        file_size,
                        detection_state: DetectionState::IncompleteAnalysis { reason: err },
                        fields,
                        has_c2pa: false,
                        has_exif: false,
                        has_xmp: false,
                        has_text_chunks: false,
                    });
                }
            }
        }
        _ => {
            // Unsupported or generic format probe
            let is_c2pa = bytes.windows(4).any(|w| w == b"jumb" || w == b"c2pa");
            if is_c2pa {
                has_c2pa = true;
                let c2pa_info = C2paParser::parse(bytes);
                for f in c2pa_info.fields {
                    corpus.push_str(&f.value);
                    corpus.push(' ');
                    fields.push(f);
                }
            }
        }
    }

    // Evaluate signature matching
    let engine = SignatureEngine::new();
    let detection_state = engine.evaluate(&corpus, has_c2pa, has_jumbf);

    Ok(MetadataReport {
        file_path: path.map(|p| p.to_path_buf()).unwrap_or_default(),
        file_name,
        format,
        dimensions,
        file_size,
        detection_state,
        fields,
        has_c2pa,
        has_exif,
        has_xmp,
        has_text_chunks,
    })
}
