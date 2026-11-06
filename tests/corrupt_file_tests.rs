use std::fs;
use ai_metadata_cleaner::core::cleaner::{CleanOptions, MetadataCleaner};
use ai_metadata_cleaner::core::detector::Detector;
use ai_metadata_cleaner::core::verifier::{VerificationStatus, Verifier};
use ai_metadata_cleaner::metadata::DetectionState;

#[test]
fn test_truncated_png_header() {
    let truncated_png = b"\x89PNG\r\n\x1a"; // only 7 bytes instead of 8
    let report = Detector::analyze_bytes(truncated_png, Some(std::path::Path::new("test.png"))).unwrap();
    match report.detection_state {
        DetectionState::IncompleteAnalysis { .. } => {}
        other => panic!("Expected IncompleteAnalysis, got {other:?}"),
    }
}

#[test]
fn test_corrupt_chunk_length() {
    let bad_png = b"\x89PNG\r\n\x1a\n\xFF\xFF\xFF\xFFIHDRbad".to_vec();
    let res = MetadataCleaner::clean(&bad_png, &CleanOptions::default());
    assert!(res.is_err(), "Must return Err on corrupt chunk length instead of panicking");
}

#[test]
fn test_garbage_file_cleaner_and_verifier() {
    let temp_dir = std::env::temp_dir().join("ai_cleaner_corrupt_test");
    let _ = fs::create_dir_all(&temp_dir);

    let corrupt_file = temp_dir.join("corrupt.png");
    let out_file = temp_dir.join("corrupt_clean.png");
    fs::write(&corrupt_file, b"NOT AN IMAGE JUST RANDOM TEXT CONTENT").unwrap();

    let options = CleanOptions::default();
    let report = Verifier::process_and_verify(&corrupt_file, &out_file, &options);

    assert_eq!(report.status, VerificationStatus::CorruptFile);
    assert!(!out_file.exists(), "Should not create output file for corrupt input");

    let _ = fs::remove_file(&corrupt_file);
    let _ = fs::remove_dir(&temp_dir);
}
