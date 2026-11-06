use serde::{Deserialize, Serialize};
use crate::formats::{
    detect_format, ImageFormat, PngFile, PngChunk, JpegFile, JpegSegment, WebPFile,
};
use crate::metadata::inspect_metadata;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CleanMode {
    /// Strips only AI-specific manifests, text prompts, generation parameters, and AI C2PA/XMP.
    AiOnly,
    /// Deep clean: safely removes all C2PA, EXIF, XMP, IPTC, GPS, camera serials, timestamps, comments.
    DeepClean,
    /// Normalization: replaces editable fields with standardized neutral values.
    Normalize,
}

impl CleanMode {
    pub fn title(&self) -> &'static str {
        match self {
            Self::AiOnly => "Solo huellas de IA",
            Self::DeepClean => "Limpieza profunda",
            Self::Normalize => "Normalización de metadatos",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::AiOnly => "Elimina C2PA de IA, prompts de Stable Diffusion / ComfyUI / Midjourney y firmas generativas.",
            Self::DeepClean => "Elimina C2PA, EXIF, XMP, IPTC, GPS y metadatos personales, preservando 100% la calidad visual.",
            Self::Normalize => "Sustituye etiquetas editables por valores neutros predefinidos sin alterar la imagen.",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanOptions {
    pub mode: CleanMode,
    pub keep_exif_orientation: bool,
    pub custom_description: Option<String>,
}

impl Default for CleanOptions {
    fn default() -> Self {
        Self {
            mode: CleanMode::AiOnly,
            keep_exif_orientation: true,
            custom_description: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanResult {
    pub original_size: usize,
    pub cleaned_size: usize,
    pub bytes_saved: i64,
    pub removed_sections: Vec<String>,
    pub visual_data_preserved: bool,
}

pub struct MetadataCleaner;

impl MetadataCleaner {
    /// Cleans binary bytes according to the selected format and options.
    /// Operates losslessly on container structures.
    pub fn clean(bytes: &[u8], options: &CleanOptions) -> Result<(Vec<u8>, CleanResult), String> {
        let format = detect_format(bytes, None);
        if !format.is_clean_supported_lossless() {
            return Err(format!(
                "El formato {} no soporta limpieza binaria sin pérdida.",
                format.name()
            ));
        }

        let original_size = bytes.len();

        let (cleaned_bytes, removed_sections) = match format {
            ImageFormat::Png => Self::clean_png(bytes, options)?,
            ImageFormat::Jpeg => Self::clean_jpeg(bytes, options)?,
            ImageFormat::WebP => Self::clean_webp(bytes, options)?,
            _ => return Err("Formato no implementado para limpieza".to_string()),
        };

        let cleaned_size = cleaned_bytes.len();
        let bytes_saved = original_size as i64 - cleaned_size as i64;

        let result = CleanResult {
            original_size,
            cleaned_size,
            bytes_saved,
            removed_sections,
            visual_data_preserved: true,
        };

        Ok((cleaned_bytes, result))
    }

    // ==========================================
    // PNG Cleaner
    // ==========================================
    fn clean_png(bytes: &[u8], options: &CleanOptions) -> Result<(Vec<u8>, Vec<String>), String> {
        let png = PngFile::parse(bytes)?;
        let mut new_chunks = Vec::new();
        let mut removed = Vec::new();

        let report = inspect_metadata(bytes, None).ok();
        let is_ai = report.as_ref().map(|r| r.detection_state.is_ai()).unwrap_or(false);

        for chunk in png.chunks {
            let chunk_type = &chunk.chunk_type;

            // 1. C2PA / JUMBF chunk in PNG (caBX or c2pa)
            if chunk_type == b"caBX" || chunk_type == b"c2pa" {
                removed.push(format!("PNG Chunk C2PA ({})", String::from_utf8_lossy(chunk_type)));
                continue;
            }

            // 2. EXIF chunk (eXIf)
            if chunk_type == b"eXIf" {
                match options.mode {
                    CleanMode::DeepClean => {
                        removed.push("PNG Chunk eXIf (EXIF)".to_string());
                        continue;
                    }
                    CleanMode::AiOnly => {
                        if is_ai {
                            removed.push("PNG Chunk eXIf (EXIF con IA)".to_string());
                            continue;
                        }
                    }
                    CleanMode::Normalize => {
                        // Keep or sanitize
                    }
                }
            }

            // 3. Timestamp chunk (tIME)
            if chunk_type == b"tIME" {
                if options.mode == CleanMode::DeepClean {
                    removed.push("PNG Chunk tIME (Fecha/Hora)".to_string());
                    continue;
                }
            }

            // 4. Text chunks (tEXt, zTXt, iTXt)
            if chunk_type == b"tEXt" || chunk_type == b"zTXt" || chunk_type == b"iTXt" {
                let type_name = String::from_utf8_lossy(chunk_type);
                match options.mode {
                    CleanMode::DeepClean => {
                        removed.push(format!("PNG Chunk de texto {type_name}"));
                        continue;
                    }
                    CleanMode::AiOnly => {
                        let text_chunk_is_ai = Self::is_png_text_chunk_ai(&chunk);
                        if text_chunk_is_ai || is_ai {
                            removed.push(format!("PNG Chunk {type_name} (Parámetros/Prompt de IA)"));
                            continue;
                        }
                    }
                    CleanMode::Normalize => {
                        // Replace with generic or strip
                        removed.push(format!("PNG Chunk {type_name} (Normalizado)"));
                        continue;
                    }
                }
            }

            // All other chunks (IHDR, PLTE, IDAT, tRNS, iCCP, cHRM, sRGB, acTL, fcTL, fdAT, IEND)
            // are strictly preserved!
            new_chunks.push(chunk);
        }

        // In normalize mode, inject a single neutral description chunk if requested
        if options.mode == CleanMode::Normalize {
            let neutral_text = options
                .custom_description
                .as_deref()
                .unwrap_or("Imagen exportada");
            let mut payload = Vec::new();
            payload.extend_from_slice(b"Description\0");
            payload.extend_from_slice(neutral_text.as_bytes());

            let norm_chunk = PngChunk::new(*b"tEXt", payload);
            // Insert right before IEND
            let iend_pos = new_chunks.iter().position(|c| c.is_type(b"IEND")).unwrap_or(new_chunks.len());
            new_chunks.insert(iend_pos, norm_chunk);
        }

        let new_png = PngFile { chunks: new_chunks };
        let serialized = new_png.serialize().map_err(|e| format!("Error al serializar PNG limpio: {e}"))?;

        Ok((serialized, removed))
    }

    fn is_png_text_chunk_ai(chunk: &PngChunk) -> bool {
        let data = &chunk.data;
        if data.is_empty() {
            return false;
        }

        let lower = String::from_utf8_lossy(data).to_lowercase();
        let ai_markers = [
            "parameters",
            "prompt",
            "workflow",
            "steps: ",
            "sampler: ",
            "cfg scale: ",
            "seed: ",
            "model hash: ",
            "comfyui",
            "midjourney",
            "dall-e",
            "chatgpt",
            "openai",
            "trainedalgorithmicmedia",
            "sd-metadata",
            "generation_data",
            "novelai",
        ];

        for marker in &ai_markers {
            if lower.contains(marker) {
                return true;
            }
        }

        false
    }

    // ==========================================
    // JPEG Cleaner
    // ==========================================
    fn clean_jpeg(bytes: &[u8], options: &CleanOptions) -> Result<(Vec<u8>, Vec<String>), String> {
        let jpeg = JpegFile::parse(bytes)?;
        let mut new_segments = Vec::new();
        let mut removed = Vec::new();

        let report = inspect_metadata(bytes, None).ok();
        let is_ai = report.as_ref().map(|r| r.detection_state.is_ai()).unwrap_or(false);

        for seg in jpeg.segments {
            match seg {
                JpegSegment::Marker { marker, ref data } => {
                    // 1. APP11 (0xEB) - C2PA / JUMBF
                    if marker == 0xEB {
                        removed.push("JPEG Segmento APP11 (C2PA / JUMBF)".to_string());
                        continue;
                    }

                    // 2. APP1 (0xE1) - EXIF or XMP
                    if marker == 0xE1 {
                        let is_exif = data.len() >= 6 && &data[0..6] == b"Exif\0\0";
                        let is_xmp = data.starts_with(b"http://ns.adobe.com/xap/1.0/\0");

                        match options.mode {
                            CleanMode::DeepClean => {
                                if is_exif {
                                    removed.push("JPEG Segmento APP1 (EXIF)".to_string());
                                } else if is_xmp {
                                    removed.push("JPEG Segmento APP1 (XMP)".to_string());
                                } else {
                                    removed.push("JPEG Segmento APP1".to_string());
                                }
                                continue;
                            }
                            CleanMode::AiOnly => {
                                if is_xmp {
                                    let xmp_text = String::from_utf8_lossy(data);
                                    if is_ai || xmp_text.contains("trainedAlgorithmicMedia") || xmp_text.contains("CreatorTool") {
                                        removed.push("JPEG Segmento APP1 (XMP con IA)".to_string());
                                        continue;
                                    }
                                } else if is_exif && is_ai {
                                    removed.push("JPEG Segmento APP1 (EXIF con IA)".to_string());
                                    continue;
                                }
                            }
                            CleanMode::Normalize => {
                                if is_xmp || is_exif {
                                    removed.push("JPEG Segmento APP1 (Normalizado)".to_string());
                                    continue;
                                }
                            }
                        }
                    }

                    // 3. APP13 (0xED) - IPTC / Photoshop
                    if marker == 0xED {
                        if options.mode == CleanMode::DeepClean || (options.mode == CleanMode::AiOnly && is_ai) {
                            removed.push("JPEG Segmento APP13 (IPTC / Photoshop)".to_string());
                            continue;
                        }
                    }

                    // 4. COM (0xFE) - Comments
                    if marker == 0xFE {
                        if options.mode == CleanMode::DeepClean || (options.mode == CleanMode::AiOnly && is_ai) {
                            removed.push("JPEG Segmento COM (Comentarios)".to_string());
                            continue;
                        }
                    }

                    // All other markers: APP0 (JFIF), APP2 (ICC profile), DQT, DHT, SOF, SOS, etc.
                    // are preserved byte-for-byte!
                    new_segments.push(seg);
                }
                // Standalone markers and raw entropy scan data are strictly preserved
                other => new_segments.push(other),
            }
        }

        let new_jpeg = JpegFile { segments: new_segments };
        let serialized = new_jpeg.serialize().map_err(|e| format!("Error al serializar JPEG limpio: {e}"))?;

        Ok((serialized, removed))
    }

    // ==========================================
    // WebP Cleaner
    // ==========================================
    fn clean_webp(bytes: &[u8], options: &CleanOptions) -> Result<(Vec<u8>, Vec<String>), String> {
        let webp = WebPFile::parse(bytes)?;
        let mut new_chunks = Vec::new();
        let mut removed = Vec::new();

        let report = inspect_metadata(bytes, None).ok();
        let is_ai = report.as_ref().map(|r| r.detection_state.is_ai()).unwrap_or(false);

        let mut has_exif_left = false;
        let mut has_xmp_left = false;

        for chunk in webp.chunks {
            let fourcc = &chunk.fourcc;

            // 1. C2PA / JUMBF chunks
            if fourcc == b"C2PA" || fourcc == b"caBX" || fourcc == b"JUMB" {
                removed.push(format!("WebP Chunk C2PA ({})", String::from_utf8_lossy(fourcc)));
                continue;
            }

            // 2. EXIF chunk
            if fourcc == b"EXIF" {
                if options.mode == CleanMode::DeepClean || (options.mode == CleanMode::AiOnly && is_ai) {
                    removed.push("WebP Chunk EXIF".to_string());
                    continue;
                }
                has_exif_left = true;
            }

            // 3. XMP chunk
            if fourcc == b"XMP " {
                if options.mode == CleanMode::DeepClean || (options.mode == CleanMode::AiOnly && is_ai) {
                    removed.push("WebP Chunk XMP".to_string());
                    continue;
                }
                has_xmp_left = true;
            }

            new_chunks.push(chunk);
        }

        let mut clean_file = WebPFile { chunks: new_chunks };
        // Update VP8X bitflags according to remaining EXIF / XMP chunks
        clean_file.update_vp8x_flags(has_exif_left, has_xmp_left);

        let serialized = clean_file.serialize().map_err(|e| format!("Error al serializar WebP limpio: {e}"))?;

        Ok((serialized, removed))
    }
}
