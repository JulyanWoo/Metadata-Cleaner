mod common;

use std::time::Instant;
use ai_metadata_cleaner::core::cleaner::{CleanMode, CleanOptions, MetadataCleaner};
use ai_metadata_cleaner::formats::jpeg::JpegSegment;
use ai_metadata_cleaner::formats::webp::WebPChunk;

#[test]
fn benchmark_cleaning_throughput() {
    println!("\n=======================================================");
    println!("       AI METADATA CLEANER - REAL PERFORMANCE BENCHMARK");
    println!("=======================================================");

    let options = CleanOptions {
        mode: CleanMode::AiOnly,
        keep_exif_orientation: true,
        custom_description: None,
    };

    // 1. Single PNG Benchmark
    let png_bytes = common::create_chatgpt_test_png();
    let start = Instant::now();
    let iterations = 1000;
    for _ in 0..iterations {
        let _ = MetadataCleaner::clean(&png_bytes, &options).unwrap();
    }
    let elapsed = start.elapsed();
    let per_op = elapsed.as_secs_f64() / iterations as f64 * 1_000_000.0; // microseconds
    let throughput_png = (iterations as f64 / elapsed.as_secs_f64()) as u64;
    println!("• PNG con C2PA ChatGPT ({} ops):", iterations);
    println!("   Tiempo total: {:.2?}, Promedio: {:.2} µs/img, Rendimiento: {} img/seg", elapsed, per_op, throughput_png);

    // 2. Single JPEG Benchmark
    let jpeg_bytes = common::create_minimal_jpeg(vec![JpegSegment::Marker {
        marker: 0xEB,
        data: b"ChatGPT OpenAI Media Service API trainedAlgorithmicMedia".to_vec(),
    }]);
    let start = Instant::now();
    for _ in 0..iterations {
        let _ = MetadataCleaner::clean(&jpeg_bytes, &options).unwrap();
    }
    let elapsed = start.elapsed();
    let per_op = elapsed.as_secs_f64() / iterations as f64 * 1_000_000.0;
    let throughput_jpeg = (iterations as f64 / elapsed.as_secs_f64()) as u64;
    println!("• JPEG con APP11 C2PA ({} ops):", iterations);
    println!("   Tiempo total: {:.2?}, Promedio: {:.2} µs/img, Rendimiento: {} img/seg", elapsed, per_op, throughput_jpeg);

    // 3. Single WebP Benchmark
    let webp_bytes = common::create_minimal_webp(vec![WebPChunk::new(
        *b"C2PA",
        b"ChatGPT OpenAI Media Service API trainedAlgorithmicMedia".to_vec(),
    )]);
    let start = Instant::now();
    for _ in 0..iterations {
        let _ = MetadataCleaner::clean(&webp_bytes, &options).unwrap();
    }
    let elapsed = start.elapsed();
    let per_op = elapsed.as_secs_f64() / iterations as f64 * 1_000_000.0;
    let throughput_webp = (iterations as f64 / elapsed.as_secs_f64()) as u64;
    println!("• WebP con C2PA ({} ops):", iterations);
    println!("   Tiempo total: {:.2?}, Promedio: {:.2} µs/img, Rendimiento: {} img/seg", elapsed, per_op, throughput_webp);

    // 4. Batch 100 Images
    let batch_100: Vec<Vec<u8>> = (0..100).map(|_| common::create_chatgpt_test_png()).collect();
    let start = Instant::now();
    for img in &batch_100 {
        let _ = MetadataCleaner::clean(img, &options).unwrap();
    }
    let elapsed_100 = start.elapsed();
    println!("• Lote de 100 imágenes consecutivas:");
    println!("   Tiempo total: {:.2?}, Promedio por imagen: {:.2} ms", elapsed_100, elapsed_100.as_secs_f64() / 100.0 * 1000.0);

    // 5. Large file benchmark (5 MB with multiple C2PA assertion chunks)
    let large_png_bytes = common::create_minimal_png();
    use ai_metadata_cleaner::formats::png::{PngChunk, PngFile};
    let mut png = PngFile::parse(&large_png_bytes).unwrap();
    // Add 5 MB dummy C2PA assertion chunk
    let large_c2pa = vec![0x41; 5 * 1024 * 1024];
    let iend_pos = png.chunks.iter().position(|c| c.is_type(b"IEND")).unwrap();
    png.chunks.insert(iend_pos, PngChunk::new(*b"caBX", large_c2pa));
    let large_file = png.serialize().unwrap();

    let start = Instant::now();
    let (cleaned_large, res) = MetadataCleaner::clean(&large_file, &options).unwrap();
    let elapsed_large = start.elapsed();
    println!("• Archivo grande (5.0 MB con C2PA):");
    println!("   Tiempo de procesamiento: {:.2?}, Bytes eliminados: {} bytes", elapsed_large, res.bytes_saved);
    assert_eq!(res.bytes_saved, 5 * 1024 * 1024 + 12);
    assert!(cleaned_large.len() < 2000);

    println!("=======================================================\n");
}
