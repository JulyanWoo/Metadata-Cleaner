use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use crossbeam_channel::Sender;
use rayon::prelude::*;

use crate::core::cleaner::CleanOptions;
use crate::core::verifier::{VerificationReport, VerificationStatus, Verifier};
use crate::utils::files::get_cleaned_output_path;

#[derive(Debug, Clone)]
pub enum BatchEvent {
    Started { total: usize },
    FileProgress { current: usize, total: usize, filename: String },
    FileCompleted(VerificationReport),
    Finished {
        total: usize,
        cleaned: usize,
        unchanged: usize,
        errors: usize,
    },
    Cancelled,
}

pub struct BatchProcessor;

impl BatchProcessor {
    /// Recursively or flatly discover supported image files in a directory
    pub fn collect_files(path: &Path, recursive: bool) -> Vec<PathBuf> {
        let mut results = Vec::new();
        if path.is_file() {
            if is_candidate_image(path) {
                results.push(path.to_path_buf());
            }
            return results;
        }

        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let entry_path = entry.path();
                if entry_path.is_file() && is_candidate_image(&entry_path) {
                    results.push(entry_path);
                } else if recursive && entry_path.is_dir() {
                    results.extend(Self::collect_files(&entry_path, recursive));
                }
            }
        }

        results
    }

    /// Process a list of files in parallel using rayon with safe cancellation
    pub fn process_batch(
        files: Vec<PathBuf>,
        options: CleanOptions,
        output_dir: Option<PathBuf>,
        overwrite: bool,
        cancel_token: Arc<AtomicBool>,
        event_sender: Sender<BatchEvent>,
    ) {
        let total = files.len();
        let _ = event_sender.send(BatchEvent::Started { total });

        if total == 0 {
            let _ = event_sender.send(BatchEvent::Finished {
                total: 0,
                cleaned: 0,
                unchanged: 0,
                errors: 0,
            });
            return;
        }

        let completed_counter = std::sync::atomic::AtomicUsize::new(0);

        // Limit rayon concurrency to available CPU cores or sensible cap (e.g. 8)
        let num_threads = std::thread::available_parallelism()
            .map(|n| n.get().min(8))
            .unwrap_or(4);

        let pool = match rayon::ThreadPoolBuilder::new().num_threads(num_threads).build() {
            Ok(p) => p,
            Err(_) => {
                // Fallback to global pool
                rayon::ThreadPoolBuilder::new().build().unwrap()
            }
        };

        let reports: Vec<VerificationReport> = pool.install(|| {
            files
                .par_iter()
                .filter_map(|file_path| {
                    if cancel_token.load(Ordering::Relaxed) {
                        return None;
                    }

                    let current_idx = completed_counter.fetch_add(1, Ordering::Relaxed) + 1;
                    let filename = file_path
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default();

                    let _ = event_sender.send(BatchEvent::FileProgress {
                        current: current_idx,
                        total,
                        filename,
                    });

                    let out_path = get_cleaned_output_path(
                        file_path,
                        output_dir.as_deref(),
                        overwrite,
                    );

                    let report = Verifier::process_and_verify(file_path, &out_path, &options);
                    let _ = event_sender.send(BatchEvent::FileCompleted(report.clone()));

                    Some(report)
                })
                .collect()
        });

        if cancel_token.load(Ordering::Relaxed) {
            let _ = event_sender.send(BatchEvent::Cancelled);
            return;
        }

        let mut cleaned = 0;
        let mut unchanged = 0;
        let mut errors = 0;

        for rep in &reports {
            match rep.status {
                VerificationStatus::Verified | VerificationStatus::PartialClean => cleaned += 1,
                VerificationStatus::Unchanged => unchanged += 1,
                _ => errors += 1,
            }
        }

        let _ = event_sender.send(BatchEvent::Finished {
            total,
            cleaned,
            unchanged,
            errors,
        });
    }
}

fn is_candidate_image(path: &Path) -> bool {
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        matches!(
            ext.to_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "jpe" | "webp" | "tiff" | "tif" | "heic" | "heif"
        )
    } else {
        false
    }
}

