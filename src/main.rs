#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bmp;
mod canvas;
mod clipboard;
mod printing;
mod text;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    // Путь к изображению можно передать аргументом командной строки:
    // `PaintRS.exe рисунок.png`, а также перетащить файл на значок программы.
    let initial: Option<PathBuf> = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Paint RS")
            .with_app_id("paint-rs")
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([980.0, 640.0])
            .with_icon(app_icon()),
        renderer: eframe::Renderer::Glow,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "Paint RS",
        options,
        Box::new(move |cc| Ok(Box::new(app::PaintApp::new(cc, initial)))),
    )
}

/// Иконка окна (панель задач, Alt+Tab) — тот же рисунок, что встроен в exe
/// ресурсом `assets/icon.ico` (256 px-вариант лежит в `assets/icon.png`,
/// генерируется `tools/icon-gen`).
fn app_icon() -> egui::IconData {
    const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .expect("assets/icon.png повреждена")
        .to_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    }
}
