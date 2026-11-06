use std::path::{Path, PathBuf};
use crate::core::cleaner::{CleanMode, CleanOptions};
use crate::core::detector::Detector;
use crate::core::verifier::Verifier;
use crate::core::batch::BatchProcessor;
use crate::utils::files::get_cleaned_output_path;

pub fn print_help() {
    println!(r#"AI Metadata Cleaner v{}
Uso:
  ai-metadata-cleaner [COMANDO] [OPCIONES]

Comandos:
  (sin argumentos)              Abre la interfaz gráfica nativa (GUI)
  inspect <archivo>             Inspecciona metadatos y muestra el reporte de detección
  clean <archivo> [opciones]    Limpia los metadatos del archivo y verifica el resultado
  batch <directorio> [opciones] Limpia por lotes todos los archivos en un directorio
  help, --help, -h              Muestra esta ayuda
  version, --version, -V        Muestra la versión

Opciones para 'clean' y 'batch':
  --mode <ai-only|deep|norm>   Modo de limpieza (defecto: ai-only)
                                - ai-only: Elimina C2PA de IA, prompts y firmas
                                - deep:    Elimina C2PA, EXIF, XMP, IPTC, GPS
                                - norm:    Normaliza etiquetas con valores neutros
  --out <ruta>                 Archivo de salida (solo para comando 'clean')
  --out-dir <directorio>       Carpeta de salida (solo para comando 'batch')
  --overwrite                  Sobrescribir archivo original
  --keep-orientation           Preservar etiqueta de orientación EXIF (defecto: true)
  --json                       Salida en formato JSON estructurado
"#, env!("CARGO_PKG_VERSION"));
}

pub fn run_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let command = args.get(1).map(|s| s.as_str()).unwrap_or("");

    match command {
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("AI Metadata Cleaner v{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "inspect" => {
            if args.len() < 3 {
                eprintln!("Error: Se requiere la ruta del archivo a inspeccionar.");
                eprintln!("Uso: ai-metadata-cleaner inspect <archivo> [--json]");
                std::process::exit(1);
            }
            let file_path = Path::new(&args[2]);
            let json_mode = args.iter().any(|a| a == "--json");

            match Detector::analyze_path(file_path) {
                Ok(report) => {
                    if json_mode {
                        println!("{}", serde_json::to_string_pretty(&report)?);
                    } else {
                        println!("=======================================================");
                        println!(" REPORTE DE METADATOS: {}", report.file_name);
                        println!("=======================================================");
                        println!("Formato:       {}", report.format.name());
                        println!("Tamaño:        {} bytes", report.file_size);
                        if let Some((w, h)) = report.dimensions {
                            println!("Resolución:    {} × {} px", w, h);
                        }
                        println!("Estado IA:     {}", report.detection_state.badge_label());
                        println!("C2PA Presente: {}", if report.has_c2pa { "Sí" } else { "No" });
                        println!("EXIF Presente: {}", if report.has_exif { "Sí" } else { "No" });
                        println!("XMP Presente:  {}", if report.has_xmp { "Sí" } else { "No" });
                        println!("Total Campos:  {}", report.fields.len());
                        println!("-------------------------------------------------------");
                        for f in &report.fields {
                            println!("[{:?}] {}: {}", f.category, f.name, f.value);
                        }
                        println!("=======================================================");
                    }
                    Ok(())
                }
                Err(e) => {
                    eprintln!("Error al analizar {}: {e}", file_path.display());
                    std::process::exit(1);
                }
            }
        }
        "clean" => {
            if args.len() < 3 {
                eprintln!("Error: Se requiere la ruta del archivo a limpiar.");
                eprintln!("Uso: ai-metadata-cleaner clean <archivo> [--mode ai-only|deep|norm] [--out <ruta>]");
                std::process::exit(1);
            }
            let input_path = Path::new(&args[2]);
            let json_mode = args.iter().any(|a| a == "--json");
            let overwrite = args.iter().any(|a| a == "--overwrite");

            let mut mode = CleanMode::AiOnly;
            let mut custom_out = None;

            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--mode" => {
                        if i + 1 < args.len() {
                            mode = match args[i + 1].as_str() {
                                "deep" => CleanMode::DeepClean,
                                "norm" | "normalize" => CleanMode::Normalize,
                                _ => CleanMode::AiOnly,
                            };
                            i += 1;
                        }
                    }
                    "--out" => {
                        if i + 1 < args.len() {
                            custom_out = Some(PathBuf::from(&args[i + 1]));
                            i += 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }

            let output_path = match custom_out {
                Some(p) => p,
                None => get_cleaned_output_path(input_path, None, overwrite),
            };

            let options = CleanOptions {
                mode,
                keep_exif_orientation: true,
                custom_description: None,
            };

            let report = Verifier::process_and_verify(input_path, &output_path, &options);

            if json_mode {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("=======================================================");
                println!(" RESULTADO DE LIMPIEZA: {}", report.filename);
                println!("=======================================================");
                println!("Estado:            {}", report.status.label());
                println!("Salida:            {}", report.output_path.display());
                println!("Huellas IA Antes:  {}", report.ai_metadata_before);
                println!("Huellas IA Después:{}", report.ai_metadata_after);
                println!("C2PA Antes:        {}", report.c2pa_before);
                println!("C2PA Después:      {}", report.c2pa_after);
                println!("Bytes Ahorrados:   {} bytes", report.bytes_saved);
                println!("Secciones Removidas:");
                for s in &report.removed_sections {
                    println!(" • {s}");
                }
                println!("=======================================================");
            }

            if !report.status.is_success() {
                std::process::exit(1);
            }
            Ok(())
        }
        "batch" => {
            if args.len() < 3 {
                eprintln!("Error: Se requiere la carpeta a procesar.");
                eprintln!("Uso: ai-metadata-cleaner batch <directorio> [--out-dir <carpeta>] [--mode ai-only|deep]");
                std::process::exit(1);
            }
            let dir_path = Path::new(&args[2]);
            let files = BatchProcessor::collect_files(dir_path, true);
            println!("Archivos encontrados: {}", files.len());

            let mut out_dir = None;
            let mut mode = CleanMode::AiOnly;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--out-dir" => {
                        if i + 1 < args.len() {
                            out_dir = Some(PathBuf::from(&args[i + 1]));
                            i += 1;
                        }
                    }
                    "--mode" => {
                        if i + 1 < args.len() {
                            mode = match args[i + 1].as_str() {
                                "deep" => CleanMode::DeepClean,
                                "norm" | "normalize" => CleanMode::Normalize,
                                _ => CleanMode::AiOnly,
                            };
                            i += 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }

            let options = CleanOptions {
                mode,
                keep_exif_orientation: true,
                custom_description: None,
            };

            let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let (tx, rx) = crossbeam_channel::unbounded();

            let handle = std::thread::spawn(move || {
                BatchProcessor::process_batch(
                    files,
                    options,
                    out_dir,
                    false,
                    cancel_token,
                    tx,
                );
            });

            while let Ok(event) = rx.recv() {
                match event {
                    crate::core::batch::BatchEvent::FileProgress { current, total, filename } => {
                        println!("[{current}/{total}] Procesando {filename}...");
                    }
                    crate::core::batch::BatchEvent::Finished { total, cleaned, unchanged, errors } => {
                        println!("\nLote finalizado: {total} total, {cleaned} limpiados, {unchanged} sin cambios, {errors} errores.");
                        break;
                    }
                    _ => {}
                }
            }

            let _ = handle.join();
            Ok(())
        }
        unknown => {
            eprintln!("Comando desconocido: '{unknown}'");
            print_help();
            std::process::exit(1);
        }
    }
}
