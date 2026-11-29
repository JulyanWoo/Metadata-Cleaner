use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, Vec2};
use crossbeam_channel::unbounded;

use crate::app::state::{AppState, ItemStatus, OutputDestinationMode};
use crate::core::batch::{BatchEvent, BatchProcessor};
use crate::core::cleaner::CleanMode;
use crate::core::detector::Detector;
use crate::core::verifier::VerificationStatus;
use crate::metadata::{DetectionState, MetadataCategory};
use crate::utils::files::format_file_size;

pub struct MetadataCleanerApp {
    pub state: AppState,
    pub textures: std::collections::HashMap<usize, egui::TextureHandle>,
}

impl MetadataCleanerApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // Set dark visual style
        let mut visuals = egui::Visuals::dark();
        visuals.override_text_color = Some(Color32::from_rgb(235, 238, 245));
        visuals.panel_fill = Color32::from_rgb(18, 19, 23);
        visuals.window_fill = Color32::from_rgb(22, 24, 29);
        visuals.faint_bg_color = Color32::from_rgb(28, 30, 37);
        visuals.extreme_bg_color = Color32::from_rgb(14, 15, 18);
        visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(25, 27, 33);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(42, 45, 55));
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(32, 35, 43);
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(52, 56, 68));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 49, 60);
        visuals.widgets.active.bg_fill = Color32::from_rgb(60, 65, 80);
        _cc.egui_ctx.set_visuals(visuals);

        Self {
            state: AppState::default(),
            textures: std::collections::HashMap::new(),
        }
    }

    /// Process incoming background worker events
    fn poll_events(&mut self, ctx: &egui::Context) {
        // 1. Poll analysis events
        if let Some(ref rx) = self.state.analysis_event_rx {
            while let Ok((id, report_res)) = rx.try_recv() {
                if let Some(item) = self.state.files.iter_mut().find(|f| f.id == id) {
                    match report_res {
                        Ok(report) => {
                            item.status = ItemStatus::Analyzed;
                            item.report = Some(report);
                        }
                        Err(e) => {
                            item.status = ItemStatus::Failed(e);
                        }
                    }
                }
            }
        }

        // 2. Poll batch events
        if let Some(ref rx) = self.state.batch_event_rx {
            while let Ok(event) = rx.try_recv() {
                match event {
                    BatchEvent::Started { total } => {
                        self.state.is_processing = true;
                        self.state.total_progress = total;
                        self.state.current_progress = 0;
                    }
                    BatchEvent::FileProgress { current, total, filename } => {
                        self.state.current_progress = current;
                        self.state.total_progress = total;
                        self.state.current_file_label = filename;
                    }
                    BatchEvent::FileCompleted(report) => {
                        if let Some(item) = self.state.files.iter_mut().find(|f| f.path == report.input_path) {
                            item.status = ItemStatus::Completed(report.clone());
                        }
                    }
                    BatchEvent::Finished { total, cleaned, unchanged, errors } => {
                        self.state.is_processing = false;
                        self.state.summary_message = Some(format!(
                            "Limpieza finalizada: {total} archivos procesados, {cleaned} limpiados, {unchanged} sin cambios, {errors} errores."
                        ));
                        self.state.cancel_token = None;
                    }
                    BatchEvent::Cancelled => {
                        self.state.is_processing = false;
                        self.state.summary_message = Some("Procesamiento cancelado por el usuario.".to_string());
                        self.state.cancel_token = None;
                    }
                }
                ctx.request_repaint();
            }
        }

        // Check if pending analysis remains
        let pending_ids: Vec<(usize, PathBuf)> = self.state.files.iter()
            .filter(|f| f.status == ItemStatus::PendingAnalysis)
            .map(|f| (f.id, f.path.clone()))
            .collect();

        if !pending_ids.is_empty() && self.state.analysis_event_rx.is_none() {
            let (tx, rx) = unbounded();
            self.state.analysis_event_rx = Some(rx);

            std::thread::spawn(move || {
                for (id, path) in pending_ids {
                    let res = Detector::analyze_path(&path);
                    let _ = tx.send((id, res));
                }
            });
        }
    }

    /// Trigger batch cleaning of files
    fn start_batch_clean(&mut self, file_ids: Vec<usize>) {
        if file_ids.is_empty() || self.state.is_processing {
            return;
        }

        if self.state.destination_mode == OutputDestinationMode::CustomFolder
            && self.state.custom_output_dir.is_none()
        {
            let Some(folder) = rfd::FileDialog::new()
                .set_title("Elegir carpeta para las imágenes limpias")
                .pick_folder()
            else {
                return;
            };
            self.state.custom_output_dir = Some(folder);
        }
        if self.state.destination_mode == OutputDestinationMode::Overwrite
            && !self.state.overwrite_confirmed
        {
            self.state.summary_message = Some("Confirma la sobrescritura o elige otra carpeta de destino.".to_string());
            return;
        }
        self.state.is_processing = true;

        let paths: Vec<PathBuf> = self.state.files.iter()
            .filter(|f| file_ids.contains(&f.id))
            .map(|f| f.path.clone())
            .collect();

        for item in self.state.files.iter_mut() {
            if file_ids.contains(&item.id) {
                item.status = ItemStatus::Processing;
            }
        }

        let cancel_token = Arc::new(AtomicBool::new(false));
        self.state.cancel_token = Some(cancel_token.clone());

        let (tx, rx) = unbounded();
        self.state.batch_event_rx = Some(rx);

        let options = self.state.clean_options.clone();
        let out_dir = match self.state.destination_mode {
            OutputDestinationMode::CustomFolder => self.state.custom_output_dir.clone(),
            _ => None,
        };
        let overwrite = self.state.destination_mode == OutputDestinationMode::Overwrite && self.state.overwrite_confirmed;

        // Remember output directory for quick-open button
        if let Some(ref d) = out_dir {
            self.state.last_output_dir = Some(d.clone());
        } else if let Some(first_path) = paths.first() {
            self.state.last_output_dir = first_path.parent().map(|p| p.to_path_buf());
        }

        std::thread::spawn(move || {
            BatchProcessor::process_batch(
                paths,
                options,
                out_dir,
                overwrite,
                cancel_token,
                tx,
            );
        });
    }

    /// Handle dropped files
    fn handle_drag_and_drop(&mut self, ctx: &egui::Context) {
        ctx.input(|i| {
            if !i.raw.dropped_files.is_empty() {
                let paths: Vec<PathBuf> = i.raw.dropped_files.iter()
                    .filter_map(|df| df.path.clone())
                    .collect();
                if !paths.is_empty() {
                    self.state.add_paths(paths);
                }
            }
        });
    }

    /// Render thumbnail image for selected file
    fn get_or_load_texture(&mut self, ctx: &egui::Context, id: usize, path: &Path) -> Option<egui::TextureHandle> {
        if let Some(handle) = self.textures.get(&id) {
            return Some(handle.clone());
        }

        // Try loading thumbnail
        if let Ok(img) = image::open(path) {
            let thumb = img.thumbnail(220, 160);
            let rgba = thumb.to_rgba8();
            let size = [thumb.width() as usize, thumb.height() as usize];
            let pixels = rgba.as_flat_samples();
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_slice());
            let handle = ctx.load_texture(format!("thumb_{id}"), color_image, egui::TextureOptions::LINEAR);
            self.textures.insert(id, handle.clone());
            return Some(handle);
        }

        None
    }
}

impl eframe::App for MetadataCleanerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_events(ctx);
        self.handle_drag_and_drop(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            // 1. Header Section
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.heading(
                        RichText::new("AI Metadata Cleaner")
                            .size(22.0)
                            .strong()
                            .color(Color32::from_rgb(240, 243, 250)),
                    );
                    ui.label(
                        RichText::new("Elimina metadatos y protege tu privacidad • Procesamiento local • Sin pérdida de calidad")
                            .size(12.5)
                            .color(Color32::from_rgb(150, 155, 170)),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(ref dir) = self.state.last_output_dir {
                        if ui.button("📁 Abrir carpeta de resultados").clicked() {
                            let _ = open_folder(dir);
                        }
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            // 2. Control Toolbar & Cleaning Mode Selector
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Modo de limpieza:").strong());
                ui.radio_value(&mut self.state.clean_options.mode, CleanMode::AiOnly, "Solo huellas de IA");
                ui.radio_value(&mut self.state.clean_options.mode, CleanMode::DeepClean, "Limpieza profunda");
                ui.radio_value(&mut self.state.clean_options.mode, CleanMode::Normalize, "Normalización");

            });

            ui.add_space(6.0);
            ui.add_enabled_ui(!self.state.is_processing, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Guardar imágenes limpias en:").strong());
                    egui::ComboBox::from_id_salt("dest_mode")
                        .selected_text(match self.state.destination_mode {
                            OutputDestinationMode::SameFolderCleanSuffix => "Junto al original (_clean)",
                            OutputDestinationMode::CustomFolder => "Otra carpeta",
                            OutputDestinationMode::Overwrite => "Sobrescribir original",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.state.destination_mode,
                                OutputDestinationMode::SameFolderCleanSuffix,
                                "Junto al original (_clean)",
                            );
                            ui.selectable_value(
                                &mut self.state.destination_mode,
                                OutputDestinationMode::CustomFolder,
                                "Otra carpeta",
                            );
                            ui.selectable_value(
                                &mut self.state.destination_mode,
                                OutputDestinationMode::Overwrite,
                                "Sobrescribir original (¡Precaución!)",
                            );
                        });

                    if self.state.destination_mode == OutputDestinationMode::CustomFolder {
                        if ui.button("Elegir carpeta...").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().set_title("Elegir carpeta para las imágenes limpias").pick_folder() {
                                self.state.custom_output_dir = Some(folder);
                            }
                        }
                    } else if self.state.destination_mode == OutputDestinationMode::Overwrite {
                        ui.checkbox(&mut self.state.overwrite_confirmed, "Confirmo sobrescribir");
                    }
                });
                if self.state.destination_mode == OutputDestinationMode::CustomFolder {
                    if let Some(ref dir) = self.state.custom_output_dir {
                        ui.label(format!("Destino: {}", dir.display()));
                    } else {
                        ui.label("Elige una carpeta. Los originales se conservarán y los resultados se guardarán allí con el sufijo _clean.");
                    }
                }
            });

            ui.add_space(4.0);
            ui.label(
                RichText::new(self.state.clean_options.mode.description())
                    .size(11.5)
                    .color(Color32::from_rgb(130, 135, 150)),
            );

            ui.add_space(8.0);

            // 3. Main Workspace: Split between File List (Left) and Inspection Panel (Right)
            ui.columns(2, |columns| {
                // LEFT COLUMN: File drop area + file list
                columns[0].vertical(|ui| {
                    ui.group(|ui| {
                        ui.set_min_height(75.0);
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("Arrastra tus archivos aquí")
                                    .size(15.0)
                                    .strong()
                                    .color(Color32::from_rgb(200, 205, 220)),
                            );
                            ui.label(
                                RichText::new("o presiona '+ Agregar Archivos' o '+ Agregar Carpeta'")
                                    .size(12.0)
                                    .color(Color32::from_rgb(140, 145, 160)),
                            );
                            ui.label(
                                RichText::new("PNG • JPG • JPEG • WebP • TIFF • HEIC")
                                    .size(11.0)
                                    .color(Color32::from_rgb(99, 102, 241)),
                            );
                            ui.add_space(8.0);
                        });
                    });

                    ui.add_space(6.0);

                    // Action buttons
                    ui.horizontal(|ui| {
                        if ui.button("➕ Agregar Archivos").clicked() {
                            if let Some(files) = rfd::FileDialog::new()
                                .add_filter("Imágenes", &["png", "jpg", "jpeg", "webp", "tiff", "heic"])
                                .pick_files()
                            {
                                self.state.add_paths(files);
                            }
                        }

                        if ui.button("📁 Agregar Carpeta").clicked() {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                let collected = BatchProcessor::collect_files(&folder, true);
                                self.state.add_paths(collected);
                            }
                        }

                        if !self.state.files.is_empty() {
                            if ui.button("🗑 Limpiar Lista").clicked() {
                                self.state.clear_all();
                                self.textures.clear();
                            }
                        }
                    });

                    ui.add_space(6.0);

                    // File Table
                    ui.label(RichText::new(format!("Archivos cargados ({})", self.state.files.len())).strong());
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .id_salt("file_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            let mut id_to_remove = None;
                            let mut id_to_clean = None;

                            for item in &self.state.files {
                                let is_selected = self.state.selected_file_id == Some(item.id);

                                ui.group(|ui| {
                                    if is_selected {
                                        ui.visuals_mut().widgets.noninteractive.bg_fill = Color32::from_rgb(38, 42, 54);
                                    }

                                    ui.horizontal(|ui| {
                                        let click_res = ui.selectable_label(
                                            is_selected,
                                            RichText::new(&item.filename).strong(),
                                        );
                                        if click_res.clicked() {
                                            self.state.selected_file_id = Some(item.id);
                                        }

                                        // Status badge
                                        render_status_badge(ui, &item.status, item.report.as_ref());

                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.small_button("✕").on_hover_text("Quitar de la lista").clicked() {
                                                id_to_remove = Some(item.id);
                                            }

                                            if !self.state.is_processing {
                                                if ui.small_button("⚡ Limpiar").on_hover_text("Limpiar este archivo").clicked() {
                                                    id_to_clean = Some(item.id);
                                                }
                                            }
                                        });
                                    });
                                });
                                ui.add_space(2.0);
                            }

                            if let Some(id) = id_to_remove {
                                self.state.remove_file(id);
                                self.textures.remove(&id);
                            }
                            if let Some(id) = id_to_clean {
                                self.start_batch_clean(vec![id]);
                            }
                        });
                });

                // RIGHT COLUMN: Metadata Inspection Panel
                columns[1].vertical(|ui| {
                    ui.heading(RichText::new("Panel de Inspección").size(16.0).strong());
                    ui.separator();

                    if let Some(selected_item) = self.state.selected_file().cloned() {
                        let tex = self.get_or_load_texture(ctx, selected_item.id, &selected_item.path);

                        ui.horizontal(|ui| {
                            if let Some(handle) = tex {
                                ui.image((handle.id(), Vec2::new(100.0, 75.0)));
                            }

                            ui.vertical(|ui| {
                                ui.label(RichText::new(&selected_item.filename).size(14.0).strong());
                                ui.label(
                                    RichText::new(format!("{}", selected_item.path.display()))
                                        .size(10.5)
                                        .color(Color32::from_rgb(140, 145, 160)),
                                );

                                if let Some(ref rep) = selected_item.report {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(rep.format.name()).strong());
                                        ui.label("•");
                                        ui.label(format_file_size(rep.file_size));
                                        if let Some((w, h)) = rep.dimensions {
                                            ui.label("•");
                                            ui.label(format!("{w} × {h} px"));
                                        }
                                    });
                                }
                            });
                        });

                        ui.add_space(6.0);

                        if let Some(ref report) = selected_item.report {
                            // AI Footprint Banner
                            match &report.detection_state {
                                DetectionState::AiDetected { provider, tool, confidence, details } => {
                                    ui.group(|ui| {
                                        ui.visuals_mut().widgets.noninteractive.bg_fill = Color32::from_rgb(45, 30, 20);
                                        ui.label(
                                            RichText::new(format!("⚠️ Huellas de IA: DETECTADAS ({provider})"))
                                                .color(Color32::from_rgb(245, 158, 11))
                                                .strong(),
                                        );
                                        if let Some(t) = tool {
                                            ui.label(format!("Herramienta / Modelo: {t}"));
                                        }
                                        ui.label(format!("Confianza: {:.0}%", confidence * 100.0));
                                        for d in details {
                                            ui.label(RichText::new(format!("• {d}")).size(11.0));
                                        }
                                    });
                                }
                                DetectionState::ProvenanceDetected { details } => {
                                    ui.group(|ui| {
                                        ui.visuals_mut().widgets.noninteractive.bg_fill = Color32::from_rgb(25, 35, 45);
                                        ui.label(
                                            RichText::new("ℹ️ Metadatos de Procedencia Detectados (C2PA)")
                                                .color(Color32::from_rgb(96, 165, 250))
                                                .strong(),
                                        );
                                        for d in details {
                                            ui.label(RichText::new(format!("• {d}")).size(11.0));
                                        }
                                    });
                                }
                                DetectionState::NoKnownFootprints => {
                                    ui.group(|ui| {
                                        ui.visuals_mut().widgets.noninteractive.bg_fill = Color32::from_rgb(20, 38, 28);
                                        ui.label(
                                            RichText::new("✓ Sin huellas conocidas de IA")
                                                .color(Color32::from_rgb(52, 211, 153))
                                                .strong(),
                                        );
                                    });
                                }
                                DetectionState::IncompleteAnalysis { reason } => {
                                    ui.group(|ui| {
                                        ui.visuals_mut().widgets.noninteractive.bg_fill = Color32::from_rgb(45, 20, 20);
                                        ui.label(
                                            RichText::new(format!("✕ Análisis Incompleto: {reason}"))
                                                .color(Color32::from_rgb(248, 113, 113)),
                                        );
                                    });
                                }
                            }

                            ui.add_space(6.0);

                            // Collapsible Categories
                            egui::ScrollArea::vertical()
                                .id_salt("inspector_scroll")
                                .max_height(240.0)
                                .show(ui, |ui| {
                                    render_category_section(ui, report, MetadataCategory::AiTraces);
                                    render_category_section(ui, report, MetadataCategory::C2pa);
                                    render_category_section(ui, report, MetadataCategory::Exif);
                                    render_category_section(ui, report, MetadataCategory::Xmp);
                                    render_category_section(ui, report, MetadataCategory::IptcOrText);
                                    render_category_section(ui, report, MetadataCategory::ContainerInfo);
                                });
                        } else {
                            ui.label("Analizando metadatos del archivo...");
                        }
                    } else {
                        ui.vertical_centered(|ui| {
                            ui.add_space(40.0);
                            ui.label(
                                RichText::new("Selecciona una imagen de la lista para inspeccionar sus metadatos")
                                    .color(Color32::from_rgb(120, 125, 140))
                                    .italics(),
                            );
                        });
                    }
                });
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            // 4. Bottom Batch Actions & Progress Bar
            ui.horizontal(|ui| {
                let has_files = !self.state.files.is_empty();

                if self.state.is_processing {
                    if ui.button(RichText::new("⏹ Cancelar").color(Color32::from_rgb(239, 68, 68))).clicked() {
                        if let Some(ref token) = self.state.cancel_token {
                            token.store(true, Ordering::Relaxed);
                        }
                    }

                    let progress_fraction = if self.state.total_progress > 0 {
                        self.state.current_progress as f32 / self.state.total_progress as f32
                    } else {
                        0.0
                    };

                    ui.add(egui::ProgressBar::new(progress_fraction).show_percentage());
                    ui.label(format!("{}/{} {}", self.state.current_progress, self.state.total_progress, self.state.current_file_label));
                } else {
                    let btn_clean_all = egui::Button::new(
                        RichText::new(format!("⚡ Limpiar todos ({})", self.state.files.len()))
                            .size(14.0)
                            .strong()
                            .color(Color32::WHITE),
                    ).fill(Color32::from_rgb(79, 70, 229));

                    if ui.add_enabled(has_files, btn_clean_all).clicked() {
                        let all_ids = self.state.files.iter().map(|f| f.id).collect();
                        self.start_batch_clean(all_ids);
                    }

                    if let Some(selected_id) = self.state.selected_file_id {
                        if ui.button("⚡ Limpiar seleccionado").clicked() {
                            self.start_batch_clean(vec![selected_id]);
                        }
                    }
                }

                if let Some(ref msg) = self.state.summary_message {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(msg).color(Color32::from_rgb(52, 211, 153)).strong());
                    });
                }
            });
        });
    }
}

fn render_status_badge(ui: &mut egui::Ui, status: &ItemStatus, report: Option<&crate::metadata::MetadataReport>) {
    match status {
        ItemStatus::PendingAnalysis => {
            ui.label(RichText::new("Analizando...").size(11.0).color(Color32::from_rgb(160, 165, 180)));
        }
        ItemStatus::Analyzed => {
            if let Some(rep) = report {
                match &rep.detection_state {
                    DetectionState::AiDetected { provider, .. } => {
                        ui.label(
                            RichText::new(format!("🤖 {provider}"))
                                .size(11.0)
                                .color(Color32::from_rgb(245, 158, 11))
                                .strong(),
                        );
                    }
                    DetectionState::ProvenanceDetected { .. } => {
                        ui.label(
                            RichText::new("📜 C2PA")
                                .size(11.0)
                                .color(Color32::from_rgb(96, 165, 250)),
                        );
                    }
                    DetectionState::NoKnownFootprints => {
                        ui.label(
                            RichText::new("✓ Limpio")
                                .size(11.0)
                                .color(Color32::from_rgb(52, 211, 153)),
                        );
                    }
                    DetectionState::IncompleteAnalysis { .. } => {
                        ui.label(
                            RichText::new("✕ Dañado")
                                .size(11.0)
                                .color(Color32::from_rgb(248, 113, 113)),
                        );
                    }
                }
                ui.label(
                    RichText::new(format!("({} campos)", rep.fields.len()))
                        .size(10.5)
                        .color(Color32::from_rgb(130, 135, 150)),
                );
            }
        }
        ItemStatus::Processing => {
            ui.label(RichText::new("⏳ Limpiando...").size(11.0).color(Color32::from_rgb(129, 140, 248)));
        }
        ItemStatus::Completed(v_rep) => {
            match v_rep.status {
                VerificationStatus::Verified => {
                    ui.label(
                        RichText::new("🛡️ Limpieza verificada")
                            .size(11.0)
                            .color(Color32::from_rgb(52, 211, 153))
                            .strong(),
                    );
                }
                VerificationStatus::Unchanged => {
                    ui.label(
                        RichText::new("Sin cambios")
                            .size(11.0)
                            .color(Color32::from_rgb(156, 163, 175)),
                    );
                }
                _ => {
                    ui.label(
                        RichText::new(v_rep.status.label())
                            .size(11.0)
                            .color(Color32::from_rgb(248, 113, 113)),
                    );
                }
            }
        }
        ItemStatus::Failed(err) => {
            ui.label(RichText::new(format!("Error: {err}")).size(11.0).color(Color32::from_rgb(248, 113, 113)));
        }
    }
}

fn render_category_section(ui: &mut egui::Ui, report: &crate::metadata::MetadataReport, cat: MetadataCategory) {
    let cat_fields: Vec<&crate::metadata::MetadataField> = report.fields.iter().filter(|f| f.category == cat).collect();
    if cat_fields.is_empty() {
        return;
    }

    egui::CollapsingHeader::new(format!("{} ({})", cat.display_name(), cat_fields.len()))
        .default_open(cat == MetadataCategory::C2pa || cat == MetadataCategory::AiTraces)
        .show(ui, |ui| {
            for f in cat_fields {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&f.name).strong().size(11.0));
                    ui.label(":");
                    if f.is_binary {
                        ui.label(
                            RichText::new(&f.value)
                                .size(11.0)
                                .color(Color32::from_rgb(156, 163, 175))
                                .italics(),
                        );
                    } else {
                        ui.label(RichText::new(&f.value).size(11.0));
                    }
                });
            }
        });
}

fn open_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer").arg(path).spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
}
