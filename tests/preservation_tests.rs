mod common;

use ai_metadata_cleaner::core::cleaner::{CleanMode, CleanOptions, MetadataCleaner};
use ai_metadata_cleaner::formats::jpeg::{JpegFile, JpegSegment};
use ai_metadata_cleaner::formats::png::{PngChunk, PngFile};

#[test]
fn test_png_transparency_and_icc_preservation() {
    let base = common::create_minimal_png();
    let mut png = PngFile::parse(&base).unwrap();

    // Add transparency chunk tRNS
    let trns_data = vec![0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
    let trns_pos = png.chunks.iter().position(|c| c.is_type(b"IDAT")).unwrap();
    png.chunks.insert(trns_pos, PngChunk::new(*b"tRNS", trns_data.clone()));

    // Add ICC profile chunk iCCP
    let mut iccp_data = Vec::new();
    iccp_data.extend_from_slice(b"sRGB Profile\0\0");
    iccp_data.extend_from_slice(&[0x78, 0x01, 0x01, 0x00, 0x00, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x01]);
    let iccp_pos = png.chunks.iter().position(|c| c.is_type(b"IDAT")).unwrap();
    png.chunks.insert(iccp_pos, PngChunk::new(*b"iCCP", iccp_data.clone()));

    // Add C2PA chunk to be cleaned
    let c2pa_chunk = PngChunk::new(*b"caBX", b"ChatGPT OpenAI Media Service API trainedAlgorithmicMedia".to_vec());
    let iend_pos = png.chunks.iter().position(|c| c.is_type(b"IEND")).unwrap();
    png.chunks.insert(iend_pos, c2pa_chunk);

    let original_bytes = png.serialize().unwrap();

    // Clean
    let options = CleanOptions {
        mode: CleanMode::AiOnly,
        keep_exif_orientation: true,
        custom_description: None,
    };

    let (cleaned_bytes, result) = MetadataCleaner::clean(&original_bytes, &options).unwrap();
    assert!(result.visual_data_preserved);

    // Verify cleaned PNG still contains tRNS and iCCP with exact bytes
    let cleaned_png = PngFile::parse(&cleaned_bytes).unwrap();

    let has_trns = cleaned_png.chunks.iter().any(|c| c.is_type(b"tRNS") && c.data == trns_data);
    let has_iccp = cleaned_png.chunks.iter().any(|c| c.is_type(b"iCCP") && c.data == iccp_data);
    let has_cabx = cleaned_png.chunks.iter().any(|c| c.is_type(b"caBX"));

    assert!(has_trns, "tRNS chunk must be preserved byte-for-byte");
    assert!(has_iccp, "iCCP chunk must be preserved byte-for-byte");
    assert!(!has_cabx, "caBX chunk must be stripped");
}

#[test]
fn test_png_animation_apng_preservation() {
    let base = common::create_minimal_png();
    let mut png = PngFile::parse(&base).unwrap();

    // Insert APNG animation chunks: acTL, fcTL, fdAT
    let actl_data = vec![0x00, 0x00, 0x00, 0x05, 0x00, 0x00, 0x00, 0x00]; // 5 frames, infinite loop
    let actl_pos = png.chunks.iter().position(|c| c.is_type(b"IDAT")).unwrap();
    png.chunks.insert(actl_pos, PngChunk::new(*b"acTL", actl_data.clone()));

    let original_bytes = png.serialize().unwrap();

    let options = CleanOptions {
        mode: CleanMode::DeepClean,
        keep_exif_orientation: false,
        custom_description: None,
    };

    let (cleaned_bytes, _) = MetadataCleaner::clean(&original_bytes, &options).unwrap();
    let cleaned_png = PngFile::parse(&cleaned_bytes).unwrap();

    let has_actl = cleaned_png.chunks.iter().any(|c| c.is_type(b"acTL") && c.data == actl_data);
    assert!(has_actl, "APNG acTL chunk must be preserved for animated images");
}

#[test]
fn test_jpeg_app2_icc_preservation() {
    let mut custom_segments = Vec::new();

    // Insert APP2 ICC profile segment
    let icc_payload = b"ICC_PROFILE\0\x01\x01\x00\x00\x00\x10CustomColorSpace";
    custom_segments.push(JpegSegment::Marker {
        marker: 0xE2, // APP2
        data: icc_payload.to_vec(),
    });

    // Insert APP11 C2PA segment
    custom_segments.push(JpegSegment::Marker {
        marker: 0xEB, // APP11
        data: b"ChatGPT C2PA".to_vec(),
    });

    let jpeg_bytes = common::create_minimal_jpeg(custom_segments);

    let options = CleanOptions {
        mode: CleanMode::DeepClean,
        keep_exif_orientation: false,
        custom_description: None,
    };

    let (cleaned_bytes, _) = MetadataCleaner::clean(&jpeg_bytes, &options).unwrap();
    let cleaned_jpeg = JpegFile::parse(&cleaned_bytes).unwrap();

    let mut found_icc = false;
    let mut found_c2pa = false;

    for seg in cleaned_jpeg.segments {
        if let JpegSegment::Marker { marker, data } = seg {
            if marker == 0xE2 && data.starts_with(b"ICC_PROFILE\0") {
                found_icc = true;
            }
            if marker == 0xEB {
                found_c2pa = true;
            }
        }
    }

    assert!(found_icc, "APP2 ICC profile must be preserved in JPEG");
    assert!(!found_c2pa, "APP11 C2PA must be stripped in JPEG");
}

