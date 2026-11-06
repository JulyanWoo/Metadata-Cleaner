pub mod state;
pub mod ui;

pub use state::AppState;
pub use ui::MetadataCleanerApp;

pub fn run_app() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([880.0, 560.0])
            .with_title("AI Metadata Cleaner — Privacidad y Eliminación de Metadatos de IA"),
        ..Default::default()
    };

    eframe::run_native(
        "AI Metadata Cleaner",
        native_options,
        Box::new(|cc| Ok(Box::new(MetadataCleanerApp::new(cc)))),
    )
}

