//! UniChat's desktop window. It currently runs on synthetic data only.

mod app;
mod sidebar;
mod synthetic;
mod theme;
mod time;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("UniChat (synthetic data)")
            .with_app_id("unichat")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "unichat",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            let backend = Box::new(synthetic::SyntheticBackend::sample());
            Ok(Box::new(app::UniChatApp::new(&cc.egui_ctx, backend)?))
        }),
    )
}
