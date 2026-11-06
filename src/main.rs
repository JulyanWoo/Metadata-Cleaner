#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ai_metadata_cleaner::app::run_app;
use ai_metadata_cleaner::cli::run_cli;
use tracing_subscriber::EnvFilter;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() > 1 {
        return run_cli(&args);
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting AI Metadata Cleaner...");

    if let Err(e) = run_app() {
        tracing::error!("Application error: {e}");
        return Err(Box::new(std::io::Error::new(
            std::io::ErrorKind::Other,
            e.to_string(),
        )));
    }

    Ok(())
}
