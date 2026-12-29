#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod app;
mod file_ops;
mod files;
mod model;
mod navigation;
mod scanner;
mod theme;
mod treemap;
mod view;

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "Dust Desktop",
        eframe::NativeOptions {
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1320.0, 850.0])
                .with_min_inner_size([780.0, 600.0]),
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
