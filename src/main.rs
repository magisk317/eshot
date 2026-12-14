use anyhow::Result;

fn main() -> Result<()> {
    tracing_subscriber::fmt().with_env_filter("info").init();
    let state = eshot::AppState::new()?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("eshot"),
        ..Default::default()
    };
    eframe::run_native("eshot", options, Box::new(|_cc| Ok(Box::new(state))))
        .map_err(|error| anyhow::anyhow!(error.to_string()))
}
