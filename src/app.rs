use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use eframe::egui;
use image::RgbaImage;

use crate::{
    capture::crop_rgba,
    config::{self, AppConfig, AppPaths},
    ocr::OcrEngine,
    storage::Storage,
};

#[derive(Debug, Clone, Copy)]
pub enum AppCommand {
    Capture,
    Ocr,
    Pin,
    Quit,
}

pub struct AppState {
    pub config: AppConfig,
    paths: AppPaths,
    storage: Storage,
    last_image: Arc<Mutex<Option<RgbaImage>>>,
    status: Arc<Mutex<String>>,
    commands: Receiver<AppCommand>,
    _hotkey: crate::hotkey::kde::KdeHotkey,
}

impl AppState {
    pub fn new() -> Result<Self> {
        let paths = AppPaths::discover()?;
        let config = config::load(&paths)?;
        let storage = Storage::new(paths.clone(), config.clone())?;
        let (tx, commands) = mpsc::channel();
        crate::tray::spawn(tx.clone());
        let hotkey = crate::hotkey::kde::KdeHotkey::spawn(config.hotkey.clone(), move || {
            let _ = tx.send(AppCommand::Capture);
        });
        Ok(Self {
            config,
            paths,
            storage,
            last_image: Arc::new(Mutex::new(None)),
            status: Arc::new(Mutex::new("Ready".into())),
            commands,
            _hotkey: hotkey,
        })
    }

    fn set_status(&self, value: impl Into<String>) {
        if let Ok(mut status) = self.status.lock() {
            *status = value.into();
        }
    }

    pub fn capture(&self) {
        self.set_status("Capturing with KWin ScreenShot2...");
        let image = match crate::capture::kwin::capture_blocking().and_then(|frame| frame.to_rgba())
        {
            Ok(image) => image,
            Err(error) => {
                self.set_status(format!("Capture failed: {error:#}"));
                return;
            }
        };
        let cropped = match crate::wayland::overlay::run_selection(image.clone()) {
            Ok(Some(rect)) => crop_rgba(
                &image,
                rect.x.max(0.0) as u32,
                rect.y.max(0.0) as u32,
                rect.width as u32,
                rect.height as u32,
            ),
            Ok(None) => {
                self.set_status("Selection cancelled");
                return;
            }
            Err(error) => {
                self.set_status(format!("Selection overlay failed: {error:#}"));
                return;
            }
        };
        if let Ok(mut last) = self.last_image.lock() {
            *last = Some(cropped.clone());
        }
        let mut bytes = Vec::new();
        if let Err(error) = cropped.write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        ) {
            self.set_status(format!("PNG encode failed: {error}"));
            return;
        }
        match self.storage.save_image("latest.png", &bytes) {
            Ok(path) => self.set_status(format!(
                "Captured {}x{} -> {}",
                cropped.width(),
                cropped.height(),
                path.display()
            )),
            Err(error) => self.set_status(format!("Save failed: {error:#}")),
        }
    }

    pub fn ocr(&self) {
        let Some(image) = self.last_image.lock().ok().and_then(|image| image.clone()) else {
            self.set_status("Capture an image first");
            return;
        };
        let model_dir = self
            .config
            .model_dir
            .clone()
            .unwrap_or_else(|| self.paths.cache.join("models"));
        let status = Arc::clone(&self.status);
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new();
            let result = match runtime {
                Ok(runtime) => runtime
                    .block_on(OcrEngine { model_dir }.recognize(&image))
                    .map(|result| result.text),
                Err(error) => Err(anyhow::anyhow!(error)),
            };
            if let Ok(mut status) = status.lock() {
                *status = match result {
                    Ok(text) => format!("OCR: {text}"),
                    Err(error) => format!("OCR unavailable: {error:#}"),
                };
            }
        });
    }

    pub fn pin_latest(&self) {
        let Some(image) = self.last_image.lock().ok().and_then(|image| image.clone()) else {
            self.set_status("Capture an image first");
            return;
        };
        std::thread::spawn(move || {
            if let Err(error) = crate::wayland::overlay::run_pin(image) {
                tracing::warn!(%error, "pin surface closed with an error");
            }
        });
    }
}

impl eframe::App for AppState {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        for command in self.commands.try_iter() {
            match command {
                AppCommand::Capture => self.capture(),
                AppCommand::Ocr => self.ocr(),
                AppCommand::Pin => self.pin_latest(),
                AppCommand::Quit => std::process::exit(0),
            }
        }
        ui.vertical(|ui| {
            ui.heading("eshot");
            ui.label("Native Rust screenshot, pinning, and offline OCR for KDE Wayland");
            ui.horizontal(|ui| {
                if ui.button("Capture screen").clicked() {
                    self.capture();
                }
                if ui.button("OCR latest").clicked() {
                    self.ocr();
                }
                if ui.button("Pin latest").clicked() {
                    self.pin_latest();
                }
            });
            let status = self
                .status
                .lock()
                .map(|status| status.clone())
                .unwrap_or_else(|_| "status unavailable".into());
            ui.separator();
            ui.label(status);
            ui.separator();
            ui.collapsing("Settings", |ui| {
                ui.checkbox(
                    &mut self.config.hotkey_enabled,
                    "Enable KDE global shortcut",
                );
                ui.horizontal(|ui| {
                    ui.label("Shortcut");
                    ui.text_edit_singleline(&mut self.config.hotkey);
                });
                ui.horizontal(|ui| {
                    ui.label("Recent limit");
                    ui.add(egui::DragValue::new(&mut self.config.recent_limit).range(1..=100));
                });
                if ui.button("Save settings").clicked() {
                    match config::save(&self.paths, &self.config) {
                        Ok(()) => self.set_status("Settings saved"),
                        Err(error) => self.set_status(format!("Settings failed: {error:#}")),
                    }
                }
            });
        });
    }
}
