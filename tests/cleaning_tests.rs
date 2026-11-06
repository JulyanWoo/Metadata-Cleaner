mod common;

use ai_metadata_cleaner::core::cleaner::{CleanMode, CleanOptions, MetadataCleaner};
use ai_metadata_cleaner::core::detector::Detector;
use ai_metadata_cleaner::formats::jpeg::{JpegFile, JpegSegment};
use ai_metadata_cleaner::formats::webp::{WebPChunk, WebPFile};
use ai_metadata_cleaner::metadata::DetectionState;

#[test]
fn test_jpeg_app11_c2pa_cleaning() {
    let mut custom_segments = Vec::new();

    // Insert APP11 JUMBF / C2PA segment
    let jumbf_payload = b"\x00\x00\x00\x38jumb\x00\x00\x00\x18jumd\x63\x32\x70\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01c2pa\0\x00\x00\x00\x18cborChatGPT OpenAI Media Service API trainedAlgorithmicMedia";
    custom_segments.push(JpegSegment::Marker {
        marker: 0xEB, // APP11
        data: jumbf_payload.to_vec(),
    });

    let jpeg_bytes = common::create_minimal_jpeg(custom_segments);

    // Verify before
    let before = Detector::analyze_bytes(&jpeg_bytes, None).unwrap();
    assert!(before.has_c2pa);
    assert!(before.detection_state.is_ai());

    // Clean
    let options = CleanOptions {
        mode: CleanMode::AiOnly,
        keep_exif_orientation: true,
        custom_description: None,
    };
    let (cleaned_bytes, result) = MetadataCleaner::clean(&jpeg_bytes, &options).unwrap();
    assert!(result.bytes_saved > 0);

    // Verify after
    let after = Detector::analyze_bytes(&cleaned_bytes, None).unwrap();
    assert!(!after.has_c2pa);
    assert!(!after.detection_state.is_ai());

    // Verify APP11 is physically absent
    let cleaned_jpeg = JpegFile::parse(&cleaned_bytes).unwrap();
    for seg in cleaned_jpeg.segments {
        if let JpegSegment::Marker { marker, .. } = seg {
            assert_ne!(marker, 0xEB, "APP11 marker must be removed");
        }
    }
}

#[test]
fn test_webp_c2pa_and_exif_cleaning() {
    let custom_chunks = vec![
        WebPChunk::new(*b"C2PA", b"OpenAI ChatGPT trainedAlgorithmicMedia".to_vec()),
        WebPChunk::new(*b"EXIF", b"ExifData".to_vec()),
    ];
    let webp_bytes = common::create_minimal_webp(custom_chunks);

    let before = Detector::analyze_bytes(&webp_bytes, None).unwrap();
    assert!(before.has_c2pa);

    let options = CleanOptions {
        mode: CleanMode::DeepClean,
        keep_exif_orientation: false,
        custom_description: None,
    };
    let (cleaned_bytes, result) = MetadataCleaner::clean(&webp_bytes, &options).unwrap();
    assert!(result.bytes_saved > 0);

    let after = Detector::analyze_bytes(&cleaned_bytes, None).unwrap();
    assert!(!after.has_c2pa);
    assert!(!after.has_exif);

    // Check chunk absence in RIFF
    let cleaned_webp = WebPFile::parse(&cleaned_bytes).unwrap();
    for c in cleaned_webp.chunks {
        assert_ne!(&c.fourcc, b"C2PA");
        assert_ne!(&c.fourcc, b"EXIF");
    }
}

#[test]
fn test_stable_diffusion_parameters_chunk() {
    use ai_metadata_cleaner::formats::png::{PngChunk, PngFile};

    let base = common::create_minimal_png();
    let mut png = PngFile::parse(&base).unwrap();

    let a1111_params = "photo of a futuristic city, cyberpunk\nNegative prompt: blurry, ugly\nSteps: 25, Sampler: DPM++ 2M Karras, CFG scale: 7, Seed: 12345678, Size: 512x512, Model hash: cc6f68eca3, Model: v1-5-pruned-emaonly";
    let mut text_payload = Vec::new();
    text_payload.extend_from_slice(b"parameters\0");
    text_payload.extend_from_slice(a1111_params.as_bytes());

    let iend_pos = png.chunks.iter().position(|c| c.is_type(b"IEND")).unwrap();
    png.chunks.insert(iend_pos, PngChunk::new(*b"tEXt", text_payload));

    let png_bytes = png.serialize().unwrap();

    // Inspect
    let report = Detector::analyze_bytes(&png_bytes, None).unwrap();
    match &report.detection_state {
        DetectionState::AiDetected { provider, tool, .. } => {
            assert_eq!(provider, "Stable Diffusion");
            assert_eq!(tool.as_deref(), Some("AUTOMATIC1111 / WebUI"));
        }
        other => panic!("Expected Stable Diffusion detection, got: {other:?}"),
    }

    // Clean with AiOnly
    let options = CleanOptions {
        mode: CleanMode::AiOnly,
        keep_exif_orientation: true,
        custom_description: None,
    };
    let (cleaned_bytes, res) = MetadataCleaner::clean(&png_bytes, &options).unwrap();
    assert!(res.bytes_saved > 0);

    let after_report = Detector::analyze_bytes(&cleaned_bytes, None).unwrap();
    assert!(!after_report.detection_state.is_ai());
}

#[test]
fn test_clean_file_without_metadata() {
    let clean_png = common::create_minimal_png();
    let report = Detector::analyze_bytes(&clean_png, None).unwrap();
    assert_eq!(report.detection_state, DetectionState::NoKnownFootprints);
    assert!(!report.has_c2pa);
    assert!(!report.has_exif);
    assert!(!report.has_xmp);
}

#[test]
fn test_legitimate_c2pa_without_ai() {
    use ai_metadata_cleaner::formats::png::{PngChunk, PngFile};

    let base = common::create_minimal_png();
    let mut png = PngFile::parse(&base).unwrap();

    // JUMBF container for a Leica camera with no AI assertions
    let leica_c2pa = b"\x00\x00\x00\x28jumb\x00\x00\x00\x18jumd\x63\x32\x70\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01c2pa\0\x00\x00\x00\x08cbor";
    let iend_pos = png.chunks.iter().position(|c| c.is_type(b"IEND")).unwrap();
    png.chunks.insert(iend_pos, PngChunk::new(*b"caBX", leica_c2pa.to_vec()));

    let png_bytes = png.serialize().unwrap();
    let report = Detector::analyze_bytes(&png_bytes, None).unwrap();

    // Should detect provenance, but NOT AI!
    assert!(report.has_c2pa);
    match &report.detection_state {
        DetectionState::ProvenanceDetected { .. } => {
            // Correct! Not marked as AI
        }
        other => panic!("Expected ProvenanceDetected, got: {other:?}"),
    }
}
