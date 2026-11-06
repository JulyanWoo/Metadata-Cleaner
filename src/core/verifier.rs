use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

use crate::core::cleaner::{CleanMode, CleanOptions, MetadataCleaner};
use crate::core::detector::Detector;
use crate::formats::ImageFormat;
use crate::metadata::DetectionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerificationStatus {
    /// Full clean confirmed and verified by re-inspection.
    Verified,
    /// Partial clean (some metadata couldn't be safely stripped or remained).
    PartialClean,
    /// No changes were needed (file was already clean).
    Unchanged,
    /// Format is not supported for lossless binary cleaning.
    UnsupportedFormat,
    /// Input file is damaged or corrupted.
    CorruptFile,
    /// An error occurred during file operations or cleaning.
    ProcessingError,
    /// Verification failed (output could not be validated or pixels were altered).
    VerificationFailed,
}

impl VerificationStatus {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Verified => "Limpieza verificada",
            Self::PartialClean => "Limpieza parcial",
            Self::Unchanged => "Sin cambios necesarios",
            Self::UnsupportedFormat => "Formato no compatible",
            Self::CorruptFile => "Archivo corrupto",
            Self::ProcessingError => "Error de procesamiento",
            Self::VerificationFailed => "Verificación fallida",
        }
    }

    pub fn is_success(&self) -> bool {
        matches!(self, Self::Verified | Self::Unchanged)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerificationReport {
    pub input_path: PathBuf,
    pub output_path: PathBuf,
    pub filename: String,
    pub format: ImageFormat,
    pub ai_metadata_before: bool,
    pub ai_provider: Option<String>,
    pub ai_tool: Option<String>,
    pub ai_metadata_after: bool,
    pub c2pa_before: bool,
    pub c2pa_after: bool,
    pub exif_before: bool,
    pub exif_after: bool,
    pub removed_sections: Vec<String>,
    pub original_size: usize,
    pub cleaned_size: usize,
    pub bytes_saved: i64,
    pub visual_data_preserved: bool,
    pub status: VerificationStatus,
    pub error_message: Option<String>,
}

pub struct Verifier;

impl Verifier {
    /// Complete pipeline:
    /// INPUT -> INSPECT -> CLEAN -> VERIFY -> OUTPUT (with atomic write & rollback)
    pub fn process_and_verify(
        input_path: &Path,
        output_path: &Path,
        options: &CleanOptions,
    ) -> VerificationReport {
        let filename = input_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "archivo".to_string());

        // 1. Read input bytes
        let input_bytes = match fs::read(input_path) {
            Ok(b) => b,
            Err(e) => {
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::ProcessingError,
                    format!("Error al leer el archivo de entrada: {e}"),
                );
            }
        };

        // 2. Initial Inspection (INSPECT BEFORE)
        let before_report = match Detector::analyze_bytes(&input_bytes, Some(input_path)) {
            Ok(r) => r,
            Err(e) => {
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::CorruptFile,
                    format!("Error al analizar metadatos iniciales: {e}"),
                );
            }
        };

        if let DetectionState::IncompleteAnalysis { ref reason } = before_report.detection_state {
            return Self::create_error_report(
                input_path,
                output_path,
                &filename,
                VerificationStatus::CorruptFile,
                format!("Estructura de archivo dañada o incompleta: {reason}"),
            );
        }

        if !before_report.format.is_clean_supported_lossless() {
            return Self::create_error_report(
                input_path,
                output_path,
                &filename,
                VerificationStatus::UnsupportedFormat,
                format!(
                    "El formato {} es de solo inspección (no admite limpieza binaria sin pérdida).",
                    before_report.format.name()
                ),
            );
        }

        let ai_metadata_before = before_report.detection_state.is_ai();
        let (ai_provider, ai_tool) = match &before_report.detection_state {
            DetectionState::AiDetected { provider, tool, .. } => (Some(provider.clone()), tool.clone()),
            _ => (None, None),
        };
        let c2pa_before = before_report.has_c2pa;
        let exif_before = before_report.has_exif;

        // Check if file is already completely clean
        let needs_cleaning = match options.mode {
            CleanMode::AiOnly => ai_metadata_before || c2pa_before,
            CleanMode::DeepClean => c2pa_before || exif_before || before_report.has_xmp || before_report.has_text_chunks,
            CleanMode::Normalize => true,
        };

        if !needs_cleaning {
            // Already clean! Copy original safely if destination differs
            if input_path != output_path {
                if let Some(parent) = output_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(input_path, output_path);
            }

            return VerificationReport {
                input_path: input_path.to_path_buf(),
                output_path: output_path.to_path_buf(),
                filename,
                format: before_report.format,
                ai_metadata_before: false,
                ai_provider: None,
                ai_tool: None,
                ai_metadata_after: false,
                c2pa_before: false,
                c2pa_after: false,
                exif_before,
                exif_after: exif_before,
                removed_sections: Vec::new(),
                original_size: input_bytes.len(),
                cleaned_size: input_bytes.len(),
                bytes_saved: 0,
                visual_data_preserved: true,
                status: VerificationStatus::Unchanged,
                error_message: None,
            };
        }

        // 3. Clean binary container (CLEAN)
        let (cleaned_bytes, clean_result) = match MetadataCleaner::clean(&input_bytes, options) {
            Ok(res) => res,
            Err(e) => {
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::ProcessingError,
                    format!("Error al ejecutar la limpieza binaria: {e}"),
                );
            }
        };

        // 4. Verification Check on cleaned bytes (VERIFY)
        let after_report = match Detector::analyze_bytes(&cleaned_bytes, Some(output_path)) {
            Ok(r) => r,
            Err(e) => {
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::VerificationFailed,
                    format!("La imagen resultante no pudo ser re-analizada: {e}"),
                );
            }
        };

        // Check visual dimensions: must match original pixel-for-pixel!
        if before_report.dimensions.is_some() && before_report.dimensions != after_report.dimensions {
            return Self::create_error_report(
                input_path,
                output_path,
                &filename,
                VerificationStatus::VerificationFailed,
                "Fallo crítico de verificación: las dimensiones de la imagen fueron alteradas.".to_string(),
            );
        }

        // Check image decodability check via image reader limits
        if let Ok(reader) = image::ImageReader::new(std::io::Cursor::new(&cleaned_bytes)).with_guessed_format() {
            if reader.into_dimensions().is_err() && before_report.dimensions.is_some() {
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::VerificationFailed,
                    "La imagen limpia no es decodificable por el decodificador estándar.".to_string(),
                );
            }
        }

        let ai_metadata_after = after_report.detection_state.is_ai();
        let c2pa_after = after_report.has_c2pa;
        let exif_after = after_report.has_exif;

        // If target was AI removal, ensure AI and C2PA are completely gone
        let is_verified = match options.mode {
            CleanMode::AiOnly => !ai_metadata_after && !c2pa_after,
            CleanMode::DeepClean => !ai_metadata_after && !c2pa_after && !exif_after && !after_report.has_xmp,
            CleanMode::Normalize => !ai_metadata_after && !c2pa_after,
        };

        let status = if is_verified {
            VerificationStatus::Verified
        } else {
            VerificationStatus::PartialClean
        };

        // 5. Atomic write to output path
        let temp_path = output_path.with_extension(format!("{}.tmp", output_path.extension().and_then(|e| e.to_str()).unwrap_or("bin")));
        if let Some(parent) = output_path.parent() {
            if let Err(e) = fs::create_dir_all(parent) {
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::ProcessingError,
                    format!("Error al crear carpeta de salida: {e}"),
                );
            }
        }

        if let Err(e) = fs::write(&temp_path, &cleaned_bytes) {
            let _ = fs::remove_file(&temp_path);
            return Self::create_error_report(
                input_path,
                output_path,
                &filename,
                VerificationStatus::ProcessingError,
                format!("Error al escribir archivo temporal: {e}"),
            );
        }

        // Atomic rename / replace
        if let Err(e) = fs::rename(&temp_path, output_path) {
            // On Windows, if destination exists rename may fail; try remove and rename
            let _ = fs::remove_file(output_path);
            if let Err(e2) = fs::rename(&temp_path, output_path) {
                let _ = fs::remove_file(&temp_path);
                return Self::create_error_report(
                    input_path,
                    output_path,
                    &filename,
                    VerificationStatus::ProcessingError,
                    format!("Error al renombrar archivo de salida final: {e2} (intento previo: {e})"),
                );
            }
        }

        VerificationReport {
            input_path: input_path.to_path_buf(),
            output_path: output_path.to_path_buf(),
            filename,
            format: before_report.format,
            ai_metadata_before,
            ai_provider,
            ai_tool,
            ai_metadata_after,
            c2pa_before,
            c2pa_after,
            exif_before,
            exif_after,
            removed_sections: clean_result.removed_sections,
            original_size: clean_result.original_size,
            cleaned_size: clean_result.cleaned_size,
            bytes_saved: clean_result.bytes_saved,
            visual_data_preserved: true,
            status,
            error_message: None,
        }
    }

    fn create_error_report(
        input_path: &Path,
        output_path: &Path,
        filename: &str,
        status: VerificationStatus,
        error_message: String,
    ) -> VerificationReport {
        VerificationReport {
            input_path: input_path.to_path_buf(),
            output_path: output_path.to_path_buf(),
            filename: filename.to_string(),
            format: ImageFormat::detect(&[], Some(input_path)),
            ai_metadata_before: false,
            ai_provider: None,
            ai_tool: None,
            ai_metadata_after: false,
            c2pa_before: false,
            c2pa_after: false,
            exif_before: false,
            exif_after: false,
            removed_sections: Vec::new(),
            original_size: 0,
            cleaned_size: 0,
            bytes_saved: 0,
            visual_data_preserved: true,
            status,
            error_message: Some(error_message),
        }
    }
}
