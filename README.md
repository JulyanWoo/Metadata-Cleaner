# AI Metadata Cleaner

A high-performance, native desktop and command-line application engineered in Rust for detecting, inspecting, stripping, and verifying embedded artificial intelligence provenance manifests and digital privacy metadata across image formats.

AI Metadata Cleaner provides a completely local, zero-telemetry, and lossless alternative to web-based services. It operates directly at the binary container level to physically excise metadata structures without re-encoding pixels or degrading visual quality.

---

## Key Capabilities

### Verifiable Structural Metadata Stripping
Unlike tools that merely blank visible fields or modify text strings, the engine physically removes underlying binary manifest structures:
- PNG: `caBX` (C2PA/JUMBF chunk), `eXIf`, `tEXt`, `zTXt`, `iTXt`, and `tIME`.
- JPEG: `APP11` (JUMBF/C2PA segments), `APP1` (EXIF/XMP), `APP13` (IPTC/Photoshop), and `COM` (comments).
- WebP: RIFF `C2PA`, `EXIF`, and `XMP ` chunks, with automated `VP8X` header flag synchronization.

### Strict Visual Content Preservation
- Zero pixel modification, zero re-compression, and zero generational loss.
- Compression tables and entropy-coded data streams (`IDAT`, `SOS`, `VP8`, `VP8L`) remain byte-for-byte untouched.
- Embedded ICC color profiles (`iCCP`, `APP2`), alpha transparency channels (`tRNS`, `ALPH`), and animation frames (`acTL`, `fcTL`, `fdAT`, `ANIM`, `ANMF`) are strictly preserved.

### Comprehensive AI Footprint Detection
The signature engine identifies provenance records, manifests, and generative parameters from:
- OpenAI (ChatGPT, DALL-E, GPT-Image, OpenAI Media Service API)
- Google (Gemini, Imagen 2/3, SynthID, Google Photos AI)
- Anthropic (Claude)
- Midjourney (v5/v6 parameters, aspect ratios, stylize flags, job identifiers)
- Stable Diffusion (AUTOMATIC1111, SD-WebUI generation parameter blocks)
- ComfyUI (Structured node execution graphs, KSampler workflows, prompt JSON)
- Adobe Firefly and Content Authenticity Initiative manifests
- Black Forest Labs (Flux.1)
- Leonardo AI, Ideogram, and Microsoft Designer / Bing Image Creator
- IPTC DigitalSourceType standards (`trainedAlgorithmicMedia`, `compositeSynthetic`)

### Three Operating Modes
1. **AI Footprints Only (Mode A):** Selectively targets AI manifests, prompts, and generative claims while preserving benign capture metadata.
2. **Deep Clean (Mode B):** Safely removes all C2PA, EXIF, XMP, IPTC, GPS coordinates, device serials, and timestamps, preserving rendering metadata.
3. **Metadata Normalization (Mode C):** Standardizes editable text tags to neutral default values (e.g., `Description: "Exported Image"`).

### Closed-Loop Verification Pipeline
Processing enforces an `INPUT -> INSPECT -> CLEAN -> VERIFY -> OUTPUT` cycle:
- Cleaned files are written to atomic temporary files (`.tmp`).
- Output files are re-read and re-evaluated by the detection engine.
- Visual dimensions and decoding integrity are verified against originals.
- Successful verification triggers atomic replacement; verification failure aborts without altering originals.

### High-Throughput Batch Processing
- Parallel execution using `rayon` with configurable thread limits.
- Bounded memory footprint with streaming chunk processing.
- Real-time task progress reporting and non-blocking cancellation.

---

## Real Performance Benchmarks

Measured on native Windows 10/11 x64 systems:

| Test Scenario | Execution Time | Measured Throughput |
|---|---|---|
| PNG with ChatGPT C2PA (1,000 operations) | 35.01 us per image | ~28,559 images/sec |
| JPEG with APP11 C2PA (1,000 operations) | 9.88 us per image | ~101,210 images/sec |
| WebP with C2PA (1,000 operations) | 7.43 us per image | ~134,622 images/sec |
| Sequential batch of 100 images | 3.21 ms total | ~31,150 images/sec |
| Large 5.0 MB image with multi-block C2PA | 301.14 ms | 5.24 MB manifest stripped |

---

## Project Architecture

```text
src/
├── main.rs                   Application entry point (GUI/CLI dispatcher)
├── lib.rs                    Core library interface
├── cli.rs                    Command-line interface commands and options
├── app/
│   ├── mod.rs                Native eframe window configuration
│   ├── state.rs              Reactive GUI state and crossbeam channels
│   └── ui.rs                 Minimalist dark egui desktop layout
├── core/
│   ├── mod.rs
│   ├── detector.rs           Metadata inspection coordinator
│   ├── cleaner.rs            Lossless container cleaning engine
│   ├── verifier.rs           Closed-loop verification and atomic writer
│   └── batch.rs              Multithreaded batch processing engine
├── formats/
│   ├── mod.rs                Format probing and fast dimension readers
│   ├── types.rs              Image format definitions and support levels
│   ├── png.rs                PNG chunk parser, serializer, and CRC32 recalculation
│   ├── jpeg.rs               JPEG marker segment parser and scan data preservation
│   └── webp.rs               WebP RIFF chunk parser and VP8X bitmask synchronizer
├── metadata/
│   ├── mod.rs                Unified inspection interface
│   ├── models.rs             Report structures, categories, and detection states
│   ├── c2pa.rs               ISO/IEC 19566-5 JUMBF box and CBOR assertion parser
│   ├── exif.rs               TIFF IFD parser supporting Little and Big Endian
│   ├── xmp.rs                XMP XML/RDF packet parser
│   └── signatures.rs         Extensible heuristic signature matching database
└── utils/
    ├── mod.rs
    └── files.rs              Output naming patterns and file size formatters

tests/
├── common/mod.rs             Synthetic valid image generator fixtures
├── chatgpt_c2pa_test.rs      Mandatory ChatGPT C2PA verification test
├── cleaning_tests.rs         Cleaning tests for PNG, JPEG, WebP, SD, and camera C2PA
├── preservation_tests.rs     Integrity tests for transparency, ICC profiles, and APNG
├── corrupt_file_tests.rs     Fault tolerance for malformed and truncated inputs
├── batch_tests.rs            Batch processing and real-time cancellation tests
└── benchmarks.rs             Throughput and latency benchmark suite
```

---

## Prerequisites and Building

### Prerequisites
- Rust stable toolchain 1.80 or later (`rustup`).
- Platform: Windows 10/11 (x64), Linux, or macOS.

### Building and Running the Desktop Application

```bash
# Run the native desktop GUI in development mode
cargo run

# Build the optimized release binary
cargo build --release
```

The optimized release executable will be located at:
`target/release/ai-metadata-cleaner.exe`

### Running the Test Suite

```bash
cargo test -- --nocapture
```

---

## Command-Line Interface (CLI)

The application includes headless CLI support for automated workflows and scripting:

```bash
# Display help and options
ai-metadata-cleaner --help

# Inspect a file and print human-readable metadata details
ai-metadata-cleaner inspect path/to/image.png

# Inspect a file and output structured JSON
ai-metadata-cleaner inspect path/to/image.png --json

# Clean an individual file (defaults to AI-only mode with _clean suffix)
ai-metadata-cleaner clean path/to/image.png

# Clean using Deep Clean mode with explicit output path
ai-metadata-cleaner clean path/to/image.jpg --mode deep --out path/to/output.jpg

# Batch process an entire directory
ai-metadata-cleaner batch path/to/input_folder --out-dir path/to/output_folder --mode ai-only
```

---

## Independent Verification

Results can be cross-verified against standard industry utilities:

### Verification with ExifTool
```bash
# View metadata before cleaning
exiftool sample.png

# View metadata after cleaning
exiftool sample_clean.png
```

### Verification with c2patool
```bash
# Inspect original C2PA manifest
c2patool sample.png

# Confirm absence of C2PA manifest after cleaning
c2patool sample_clean.png
# Expected output: No claim found / Error reading manifest
```

---

## Packaging for Windows

The release binary produced by `cargo build --release` is self-contained and portable:

1. **Portable Archive:** Compress `target/release/ai-metadata-cleaner.exe` into a `.zip` archive for distribution.
2. **Inno Setup Installer:** Use the provided configuration to compile a standard Windows installer (`Setup.exe`).
3. **WiX Toolset:** Generates enterprise-ready `.msi` installers using standard WiX v3/v4 configurations.

---

## License

This project is dual-licensed under the MIT and Apache 2.0 licenses.
