use std::fs;
use std::path::Path;
use crate::metadata::{inspect_metadata, MetadataReport};

pub struct Detector;

impl Detector {
    pub fn analyze_path(path: &Path) -> Result<MetadataReport, String> {
        if !path.exists() {
            return Err(format!("El archivo no existe: {}", path.display()));
        }

        let bytes = fs::read(path).map_err(|e| format!("Error al leer {}: {e}", path.display()))?;
        Self::analyze_bytes(&bytes, Some(path))
    }

    pub fn analyze_bytes(bytes: &[u8], path: Option<&Path>) -> Result<MetadataReport, String> {
        inspect_metadata(bytes, path)
    }
}

