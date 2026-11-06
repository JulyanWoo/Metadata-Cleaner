mod common;

use std::fs;
use ai_metadata_cleaner::core::cleaner::{CleanMode, CleanOptions};
use ai_metadata_cleaner::core::detector::Detector;
use ai_metadata_cleaner::core::verifier::{VerificationStatus, Verifier};
use ai_metadata_cleaner::formats::png::PngFile;
use ai_metadata_cleaner::metadata::DetectionState;

#[test]
fn test_chatgpt_c2pa_png_lifecycle() {
    let temp_dir = std::env::temp_dir().join("ai_cleaner_chatgpt_test");
    let _ = fs::create_dir_all(&temp_dir);

    let input_path = temp_dir.join("imagen.png");
    let output_path = temp_dir.join("imagen_clean.png");

    // 1. Generate PNG with ChatGPT C2PA metadata
    let original_bytes = common::create_chatgpt_test_png();
    fs::write(&input_path, &original_bytes).expect("Failed to write input file");

    // 2. INSPECTION BEFORE CLEANING
    let before_report = Detector::analyze_path(&input_path).expect("Analysis failed");
    assert_eq!(before_report.dimensions, Some((1448, 1086)));
    assert!(before_report.has_c2pa, "C2PA should be present before cleaning");

    match &before_report.detection_state {
        DetectionState::AiDetected { provider, tool, confidence, .. } => {
            assert_eq!(provider, "OpenAI");
            assert_eq!(tool.as_deref(), Some("ChatGPT"));
            assert!(*confidence >= 0.90);
        }
        other => panic!("Expected AiDetected for ChatGPT, got: {other:?}"),
    }

    // 3. CLEANING & POST-VERIFICATION PIPELINE
    let options = CleanOptions {
        mode: CleanMode::AiOnly,
        keep_exif_orientation: true,
        custom_description: None,
    };

    let verify_report = Verifier::process_and_verify(&input_path, &output_path, &options);

    assert_eq!(verify_report.status, VerificationStatus::Verified);
    assert!(verify_report.visual_data_preserved);
    assert!(verify_report.c2pa_before);
    assert!(!verify_report.c2pa_after);
    assert!(verify_report.ai_metadata_before);
    assert!(!verify_report.ai_metadata_after);

    // 4. INDEPENDENT RE-INSPECTION OF OUTPUT FILE
    assert!(output_path.exists(), "Output file must exist on disk");
    let after_report = Detector::analyze_path(&output_path).expect("Re-analysis of output failed");

    assert_eq!(after_report.dimensions, Some((1448, 1086)));
    assert!(!after_report.has_c2pa, "C2PA manifest must be physically removed");
    assert!(!after_report.has_text_chunks || !after_report.detection_state.is_ai());

    match &after_report.detection_state {
        DetectionState::NoKnownFootprints => {
            // Success: Cleaned verified!
        }
        other => panic!("Expected NoKnownFootprints after cleaning, got: {other:?}"),
    }

    // 5. Binary container verification: ensure caBX chunk is physically absent
    let output_bytes = fs::read(&output_path).unwrap();
    let cleaned_png = PngFile::parse(&output_bytes).unwrap();
    for chunk in cleaned_png.chunks {
        assert_ne!(&chunk.chunk_type, b"caBX", "caBX chunk must not exist in output PNG");
        assert_ne!(&chunk.chunk_type, b"c2pa", "c2pa chunk must not exist in output PNG");
    }

    // Clean up temp files
    let _ = fs::remove_file(&input_path);
    let _ = fs::remove_file(&output_path);
    let _ = fs::remove_dir(&temp_dir);
}
