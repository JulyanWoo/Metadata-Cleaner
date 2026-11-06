use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use crossbeam_channel::Receiver;

use crate::core::cleaner::CleanOptions;
use crate::core::verifier::VerificationReport;
use crate::metadata::MetadataReport;

#[derive(Debug, Clone, PartialEq)]
pub enum ItemStatus {
    PendingAnalysis,
    Analyzed,
    Processing,
    Completed(VerificationReport),
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct FileItem {
    pub id: usize,
    pub path: PathBuf,
    pub filename: String,
    pub report: Option<MetadataReport>,
    pub status: ItemStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputDestinationMode {
    SameFolderCleanSuffix,
    CustomFolder,
    Overwrite,
}

pub struct AppState {
    pub files: Vec<FileItem>,
    pub selected_file_id: Option<usize>,
    pub clean_options: CleanOptions,
    pub destination_mode: OutputDestinationMode,
    pub custom_output_dir: Option<PathBuf>,
    pub overwrite_confirmed: bool,

    // Concurrency & Task tracking
    pub is_processing: bool,
    pub is_analyzing: bool,
    pub current_progress: usize,
    pub total_progress: usize,
    pub current_file_label: String,
    pub cancel_token: Option<Arc<AtomicBool>>,

    // Background channels
    pub batch_event_rx: Option<Receiver<crate::core::BatchEvent>>,
    pub analysis_event_rx: Option<Receiver<(usize, Result<MetadataReport, String>)>>,

    // Results summary
    pub summary_message: Option<String>,
    pub last_output_dir: Option<PathBuf>,

    // Cached thumbnail images (file_id -> (width, height, raw rgba))
    pub thumbnails: HashMap<usize, (usize, usize, Vec<u8>)>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            selected_file_id: None,
            clean_options: CleanOptions::default(),
            destination_mode: OutputDestinationMode::SameFolderCleanSuffix,
            custom_output_dir: None,
            overwrite_confirmed: false,
            is_processing: false,
            is_analyzing: false,
            current_progress: 0,
            total_progress: 0,
            current_file_label: String::new(),
            cancel_token: None,
            batch_event_rx: None,
            analysis_event_rx: None,
            summary_message: None,
            last_output_dir: None,
            thumbnails: HashMap::new(),
        }
    }
}

impl AppState {
    pub fn add_paths(&mut self, paths: Vec<PathBuf>) {
        let mut next_id = self.files.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        for path in paths {
            if !self.files.iter().any(|f| f.path == path) {
                let filename = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "archivo".to_string());

                self.files.push(FileItem {
                    id: next_id,
                    path,
                    filename,
                    report: None,
                    status: ItemStatus::PendingAnalysis,
                });
                next_id += 1;
            }
        }

        if self.selected_file_id.is_none() && !self.files.is_empty() {
            self.selected_file_id = Some(self.files[0].id);
        }
    }

    pub fn selected_file(&self) -> Option<&FileItem> {
        self.selected_file_id
            .and_then(|id| self.files.iter().find(|f| f.id == id))
    }

    pub fn remove_file(&mut self, id: usize) {
        self.files.retain(|f| f.id != id);
        self.thumbnails.remove(&id);
        if self.selected_file_id == Some(id) {
            self.selected_file_id = self.files.first().map(|f| f.id);
        }
    }

    pub fn clear_all(&mut self) {
        self.files.clear();
        self.thumbnails.clear();
        self.selected_file_id = None;
        self.summary_message = None;
    }
}
