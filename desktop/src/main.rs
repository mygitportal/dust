#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod app;
mod model;
mod scanner;

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "Dust Desktop",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1200.0, 790.0])
                .with_min_inner_size([900.0, 600.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
