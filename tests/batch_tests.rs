mod common;

use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use crossbeam_channel::unbounded;
use ai_metadata_cleaner::core::batch::{BatchEvent, BatchProcessor};
use ai_metadata_cleaner::core::cleaner::{CleanMode, CleanOptions};

#[test]
fn test_batch_processing_and_cancellation() {
    let temp_dir = std::env::temp_dir().join("ai_cleaner_batch_test");
    let _ = fs::create_dir_all(&temp_dir);

    // Create 10 test files
    let mut files = Vec::new();
    for i in 0..10 {
        let path = temp_dir.join(format!("test_img_{i}.png"));
        let bytes = common::create_chatgpt_test_png();
        fs::write(&path, &bytes).unwrap();
        files.push(path);
    }

    // 1. Process batch completely
    let (tx, rx) = unbounded();
    let cancel_token = Arc::new(AtomicBool::new(false));
    let options = CleanOptions {
        mode: CleanMode::AiOnly,
        keep_exif_orientation: true,
        custom_description: None,
    };

    BatchProcessor::process_batch(
        files.clone(),
        options.clone(),
        None,
        false,
        cancel_token.clone(),
        tx,
    );

    let mut completed_count = 0;
    let mut finished = false;

    while let Ok(event) = rx.recv() {
        match event {
            BatchEvent::FileCompleted(rep) => {
                completed_count += 1;
                assert!(rep.status.is_success());
            }
            BatchEvent::Finished { total, cleaned, .. } => {
                assert_eq!(total, 10);
                assert_eq!(cleaned, 10);
                finished = true;
                break;
            }
            _ => {}
        }
    }

    assert!(finished);
    assert_eq!(completed_count, 10);

    // 2. Test cancellation
    let (tx2, rx2) = unbounded();
    let cancel_token2 = Arc::new(AtomicBool::new(true)); // Pre-cancelled!

    BatchProcessor::process_batch(
        files.clone(),
        options,
        None,
        false,
        cancel_token2,
        tx2,
    );

    let mut cancelled = false;
    while let Ok(event) = rx2.recv() {
        if let BatchEvent::Cancelled = event {
            cancelled = true;
            break;
        }
    }
    assert!(cancelled, "Batch should report Cancelled when token is set");

    // Cleanup
    for f in &files {
        let _ = fs::remove_file(f);
        let clean_path = f.with_file_name(format!("{}_clean.png", f.file_stem().unwrap().to_str().unwrap()));
        let _ = fs::remove_file(clean_path);
    }
    let _ = fs::remove_dir(&temp_dir);
}

#[test]
fn test_custom_destination_keeps_source_folder_unchanged() {
    let root = std::env::temp_dir().join(format!("ai_cleaner_destination_{}", std::process::id()));
    let source = root.join("originals");
    let destination = root.join("results");
    fs::create_dir_all(&source).unwrap();
    let input = source.join("photo.png");
    let original = common::create_chatgpt_test_png();
    fs::write(&input, &original).unwrap();
    let (tx, rx) = unbounded();
    BatchProcessor::process_batch(
        vec![input.clone()], CleanOptions::default(), Some(destination.clone()), false,
        Arc::new(AtomicBool::new(false)), tx,
    );
    let reports: Vec<_> = rx.try_iter().filter_map(|event| match event {
        BatchEvent::FileCompleted(report) => Some(report),
        _ => None,
    }).collect();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].status.is_success());
    assert_eq!(reports[0].output_path, destination.join("photo_clean.png"));
    assert!(destination.join("photo_clean.png").is_file());
    assert_eq!(fs::read(&input).unwrap(), original);
    assert_eq!(fs::read_dir(&source).unwrap().count(), 1);
    fs::remove_dir_all(&root).unwrap();
}
