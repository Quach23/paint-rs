#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;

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

/// Иконка окна рисуется программно (без внешних файлов): синий скруглённый
/// квадрат с белой кистью и жёлтым кончиком.
fn app_icon() -> egui::IconData {
    const N: usize = 64;
    let n = N as f32;
    let radius = 15.0_f32;
    let bg_top = [0x56, 0x93, 0xff];
    let bg_bottom = [0x1d, 0x4e, 0xd8];
    let mut rgba = vec![0u8; N * N * 4];

    for y in 0..N {
        for x in 0..N {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // Расстояние до скруглённого квадрата.
            let qx = (px - n / 2.0).abs() - (n / 2.0 - radius);
            let qy = (py - n / 2.0).abs() - (n / 2.0 - radius);
            let sd = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt()
                + qx.max(qy).min(0.0)
                - radius;
            let alpha = (0.5 - sd).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }

            let t = py / n;
            let mut col = [
                lerp(bg_top[0] as f32, bg_bottom[0] as f32, t),
                lerp(bg_top[1] as f32, bg_bottom[1] as f32, t),
                lerp(bg_top[2] as f32, bg_bottom[2] as f32, t),
            ];

            // Белая ручка кисти.
            let d_handle = seg_dist(px, py, 20.0, 45.0, 42.0, 23.0);
            let c_handle = (3.8 + 0.5 - d_handle).clamp(0.0, 1.0);
            col = mix(col, [255.0, 255.0, 255.0], c_handle);

            // Круглая «головка» кисти.
            let d_bulb = ((px - 45.0).powi(2) + (py - 20.0).powi(2)).sqrt();
            let c_bulb = (7.5 + 0.5 - d_bulb).clamp(0.0, 1.0);
            col = mix(col, [255.0, 255.0, 255.0], c_bulb);

            // Жёлтый кончик.
            let d_tip = ((px - 17.0).powi(2) + (py - 48.0).powi(2)).sqrt();
            let c_tip = (5.5 + 0.5 - d_tip).clamp(0.0, 1.0);
            col = mix(col, [0xfb as f32, 0xbf as f32, 0x24 as f32], c_tip);

            let i = (y * N + x) * 4;
            rgba[i] = col[0].round() as u8;
            rgba[i + 1] = col[1].round() as u8;
            rgba[i + 2] = col[2].round() as u8;
            rgba[i + 3] = (alpha * 255.0).round() as u8;
        }
    }

    egui::IconData {
        rgba,
        width: N as u32,
        height: N as u32,
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 1e-9 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let qx = ax + t * dx - px;
    let qy = ay + t * dy - py;
    (qx * qx + qy * qy).sqrt()
}
