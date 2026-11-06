use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use crate::formats::ImageFormat;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DetectionState {
    /// Explicit AI statements or specific AI indicators found.
    AiDetected {
        provider: String,
        tool: Option<String>,
        confidence: f32,
        details: Vec<String>,
    },
    /// C2PA / provenance records present without explicit AI claim.
    ProvenanceDetected {
        details: Vec<String>,
    },
    /// No known AI footprints or suspicious provenance found.
    NoKnownFootprints,
    /// Unsupported, corrupted or unparseable metadata structures.
    IncompleteAnalysis {
        reason: String,
    },
}

impl DetectionState {
    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::AiDetected { .. } => "Huellas de IA detectadas",
            Self::ProvenanceDetected { .. } => "Metadatos de procedencia",
            Self::NoKnownFootprints => "Sin huellas conocidas",
            Self::IncompleteAnalysis { .. } => "Análisis incompleto",
        }
    }

    pub fn is_ai(&self) -> bool {
        matches!(self, Self::AiDetected { .. })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MetadataCategory {
    AiTraces,
    C2pa,
    Exif,
    Xmp,
    IptcOrText,
    ContainerInfo,
}

impl MetadataCategory {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::AiTraces => "Huellas de IA",
            Self::C2pa => "Content Credentials (C2PA / JUMBF)",
            Self::Exif => "EXIF",
            Self::Xmp => "XMP",
            Self::IptcOrText => "IPTC / Parámetros de texto",
            Self::ContainerInfo => "Estructura del archivo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetadataField {
    pub category: MetadataCategory,
    pub name: String,
    pub value: String,
    pub is_binary: bool,
    pub size_bytes: usize,
}

impl MetadataField {
    pub fn new(category: MetadataCategory, name: impl Into<String>, value: impl Into<String>) -> Self {
        let v = value.into();
        let size = v.len();
        Self {
            category,
            name: name.into(),
            value: v,
            is_binary: false,
            size_bytes: size,
        }
    }

    pub fn binary(category: MetadataCategory, name: impl Into<String>, description: impl Into<String>, size_bytes: usize) -> Self {
        Self {
            category,
            name: name.into(),
            value: description.into(),
            is_binary: true,
            size_bytes,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataReport {
    pub file_path: PathBuf,
    pub file_name: String,
    pub format: ImageFormat,
    pub dimensions: Option<(u32, u32)>,
    pub file_size: u64,
    pub detection_state: DetectionState,
    pub fields: Vec<MetadataField>,
    pub has_c2pa: bool,
    pub has_exif: bool,
    pub has_xmp: bool,
    pub has_text_chunks: bool,
}

impl MetadataReport {
    pub fn count_by_category(&self, cat: MetadataCategory) -> usize {
        self.fields.iter().filter(|f| f.category == cat).count()
    }

    pub fn total_fields(&self) -> usize {
        self.fields.len()
    }
}

