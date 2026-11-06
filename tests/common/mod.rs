#![allow(dead_code)]

use byteorder::{BigEndian, ByteOrder};
use ai_metadata_cleaner::formats::png::{PngChunk, PngFile};
use ai_metadata_cleaner::formats::jpeg::{JpegFile, JpegSegment};
use ai_metadata_cleaner::formats::webp::{WebPChunk, WebPFile};

/// Creates a minimal valid 1x1 RGBA PNG
pub fn create_minimal_png() -> Vec<u8> {
    let mut chunks = Vec::new();

    // IHDR: 1x1, 8-bit RGBA (color type 6)
    let mut ihdr = Vec::new();
    let mut w_bytes = [0u8; 4];
    BigEndian::write_u32(&mut w_bytes, 1448);
    let mut h_bytes = [0u8; 4];
    BigEndian::write_u32(&mut h_bytes, 1086);
    ihdr.extend_from_slice(&w_bytes);
    ihdr.extend_from_slice(&h_bytes);
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type (RGBA)
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    chunks.push(PngChunk::new(*b"IHDR", ihdr));

    // IDAT: minimal zlib stream with 1 line of RGBA (filter 0 + 4 bytes RGBA)
    // 0x78, 0x01 = zlib header (no compression)
    // 0x01 = final block, 5 bytes len
    let idat = vec![
        0x78, 0x01, 0x01, 0x05, 0x00, 0xFA, 0xFF,
        0x00, 0xFF, 0x00, 0x00, 0xFF, // 0 filter, RGBA: (255, 0, 0, 255)
        0x03, 0x05, 0x01, 0x00, // adler32
    ];
    chunks.push(PngChunk::new(*b"IDAT", idat));

    // IEND
    chunks.push(PngChunk::new(*b"IEND", Vec::new()));

    let png = PngFile { chunks };
    png.serialize().unwrap()
}

/// Creates a test PNG with the exact mandatory ChatGPT C2PA structure:
/// - Claim Generator Info Name: OpenAI Media Service API
/// - Actions Software Agent Name: ChatGPT
/// - Actions Software Agent Version: gpt-image
/// - AI Generation Claims: trainedAlgorithmicMedia
/// - Actions: c2pa.created, c2pa.converted, c2pa.watermarked.unbound
/// - JUMD Label: c2pa
pub fn create_chatgpt_test_png() -> Vec<u8> {
    let base_png = create_minimal_png();
    let mut png = PngFile::parse(&base_png).unwrap();

    // Build synthetic JUMBF / C2PA payload for caBX chunk
    let mut c2pa_payload = Vec::new();

    // JUMBF superbox 'jumb'
    let mut jumbf_content = Vec::new();

    // JUMD box: type 'jumd'
    let mut jumd_content = Vec::new();
    jumd_content.extend_from_slice(b"\x63\x32\x70\x61\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00"); // 16 bytes UUID
    jumd_content.push(0x01); // requestable
    jumd_content.extend_from_slice(b"c2pa\0"); // label "c2pa"

    let mut jumd_box = Vec::new();
    let mut jumd_len = [0u8; 4];
    BigEndian::write_u32(&mut jumd_len, (jumd_content.len() + 8) as u32);
    jumd_box.extend_from_slice(&jumd_len);
    jumd_box.extend_from_slice(b"jumd");
    jumd_box.extend_from_slice(&jumd_content);
    jumbf_content.extend_from_slice(&jumd_box);

    // CBOR / JSON assertion store containing ChatGPT claims
    let assertion_text = r#"{
        "dc:title": "ChatGPT Generated Image",
        "claim_generator": "OpenAI Media Service API 2.2.0",
        "claim_generator_info_name": "OpenAI Media Service API",
        "claim_generator_info_spec_version": "2.2.0",
        "softwareAgent": "ChatGPT",
        "softwareAgentVersion": "gpt-image",
        "digitalSourceType": "trainedAlgorithmicMedia",
        "c2pa.created": true,
        "c2pa.converted": true,
        "c2pa.watermarked.unbound": true,
        "ai_generation_claims": ["trainedAlgorithmicMedia"]
    }"#;

    let mut cbor_box = Vec::new();
    let mut cbor_len = [0u8; 4];
    BigEndian::write_u32(&mut cbor_len, (assertion_text.len() + 8) as u32);
    cbor_box.extend_from_slice(&cbor_len);
    cbor_box.extend_from_slice(b"cbor");
    cbor_box.extend_from_slice(assertion_text.as_bytes());
    jumbf_content.extend_from_slice(&cbor_box);

    // Assemble superbox
    let mut superbox_len = [0u8; 4];
    BigEndian::write_u32(&mut superbox_len, (jumbf_content.len() + 8) as u32);
    c2pa_payload.extend_from_slice(&superbox_len);
    c2pa_payload.extend_from_slice(b"jumb");
    c2pa_payload.extend_from_slice(&jumbf_content);

    // Insert caBX chunk before IEND
    let cabx_chunk = PngChunk::new(*b"caBX", c2pa_payload);
    let iend_pos = png.chunks.iter().position(|c| c.is_type(b"IEND")).unwrap();
    png.chunks.insert(iend_pos, cabx_chunk);

    png.serialize().unwrap()
}

/// Creates a minimal valid JPEG with given custom segments
pub fn create_minimal_jpeg(custom_segments: Vec<JpegSegment>) -> Vec<u8> {
    let mut segments = Vec::new();

    // APP0 (JFIF)
    segments.push(JpegSegment::Marker {
        marker: 0xE0,
        data: vec![
            0x4A, 0x46, 0x49, 0x46, 0x00, // JFIF\0
            0x01, 0x01, // v1.01
            0x00, // aspect ratio units
            0x00, 0x01, 0x00, 0x01, // 1x1
            0x00, 0x00, // thumbnail
        ],
    });

    // Custom segments inserted here (e.g. APP1, APP11)
    segments.extend(custom_segments);

    // DQT (Quantization Table)
    let mut dqt = vec![0x00]; // table 0
    dqt.resize(65, 16);
    segments.push(JpegSegment::Marker {
        marker: 0xDB,
        data: dqt,
    });

    // SOF0: 1448 x 1086, 3 components
    segments.push(JpegSegment::Marker {
        marker: 0xC0,
        data: vec![
            0x08, // precision 8
            0x04, 0x3E, // height 1086
            0x05, 0xA8, // width 1448
            0x03, // 3 components
            0x01, 0x11, 0x00, // Y
            0x02, 0x11, 0x00, // Cb
            0x03, 0x11, 0x00, // Cr
        ],
    });

    // DHT (Huffman Table)
    segments.push(JpegSegment::Marker {
        marker: 0xC4,
        data: vec![
            0x00, // DC 0
            0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
        ],
    });

    // SOS
    segments.push(JpegSegment::Marker {
        marker: 0xDA,
        data: vec![
            0x03, // 3 components
            0x01, 0x00,
            0x02, 0x00,
            0x03, 0x00,
            0x00, 0x3F, 0x00,
        ],
    });

    // Entropy dummy stream
    segments.push(JpegSegment::EntropyData(vec![0xFF, 0x00, 0x55, 0xAA]));

    let jpeg = JpegFile { segments };
    jpeg.serialize().unwrap()
}

/// Creates a minimal valid WebP image with custom chunks
pub fn create_minimal_webp(custom_chunks: Vec<WebPChunk>) -> Vec<u8> {
    let mut chunks = Vec::new();

    // VP8X header (width: 1448, height: 1086)
    // Canvas dimensions: width - 1 = 1447 (0x05A7), height - 1 = 1085 (0x043D)
    let vp8x_data = vec![
        0x08 | 0x04, // bitflags: has EXIF (0x08) and has XMP (0x04)
        0x00, 0x00, 0x00,
        0xA7, 0x05, 0x00, // width 1448 (24-bit LE)
        0x3D, 0x04, 0x00, // height 1086 (24-bit LE)
    ];
    chunks.push(WebPChunk::new(*b"VP8X", vp8x_data));

    // Custom chunks (e.g. EXIF, XMP, C2PA)
    chunks.extend(custom_chunks);

    // Dummy VP8 image chunk
    chunks.push(WebPChunk::new(*b"VP8 ", vec![
        0x00, 0x00, 0x00, // keyframe
        0x9D, 0x01, 0x2A, // VP8 sync code
        0xA8, 0x05, 0x3E, 0x04, // 1448 x 1086
        0x00, 0x00, 0x00, 0x00,
    ]));

    let webp = WebPFile { chunks };
    webp.serialize().unwrap()
}
