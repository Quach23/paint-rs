//! Генератор иконки Paint RS.
//!
//! Рисует иконку программно (без внешних картинок): синий скруглённый квадрат
//! с белой палитрой, четырьмя красками и оранжевой кистью. Каждый размер
//! растеризуется отдельно с суперсэмплингом, поэтому мелкие значки (16–32 px)
//! остаются чёткими и используют чуть более толстые штрихи.
//!
//! Запуск (из каталога `paint-rs`):
//!   cargo run --release --offline --manifest-path tools/icon-gen/Cargo.toml
//! Результат: `assets/icon.ico` (16…256 px) и `assets/icon.png` (256 px) для
//! иконки окна.

use std::path::PathBuf;

use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};

const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let preview_dir = args
        .windows(2)
        .find(|w| w[0] == "--preview")
        .map(|w| PathBuf::from(&w[1]));

    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let assets = manifest.join("..").join("..").join("assets");
    std::fs::create_dir_all(&assets).expect("не удалось создать assets");

    // --- PNG 256 x 256 для окна ---
    let big = render(256);
    let png256 = encode_png(256, &big);
    std::fs::write(assets.join("icon.png"), &png256).expect("не удалось записать icon.png");

    // --- ICO: 16…128 в формате BMP (DIB), 256 — PNG ---
    let mut blobs: Vec<(u32, Vec<u8>)> = Vec::new();
    for &size in &SIZES {
        if size == 256 {
            blobs.push((size, png256.clone()));
        } else {
            let rgba = render(size);
            blobs.push((size, encode_dib(size, &rgba)));
        }
    }
    let ico = encode_ico(&blobs);
    std::fs::write(assets.join("icon.ico"), &ico).expect("не удалось записать icon.ico");

    println!(
        "icon.ico: {} байт ({} размеров), icon.png: {} байт",
        ico.len(),
        blobs.len(),
        png256.len()
    );

    if let Some(dir) = preview_dir {
        std::fs::create_dir_all(&dir).expect("не удалось создать каталог превью");
        for &size in &SIZES {
            let rgba = render(size);
            let img = image::RgbaImage::from_raw(size, size, rgba).unwrap();
            let scale = if size <= 64 { 6 } else { 1 };
            let up = image::imageops::resize(
                &img,
                size * scale,
                size * scale,
                image::imageops::FilterType::Nearest,
            );
            up.save(dir.join(format!("preview-{size}.png"))).unwrap();
        }
        // Лист со всеми размерами в один ряд (на тёмном и светлом фоне).
        let pad = 12u32;
        let w: u32 = SIZES.iter().map(|s| s + pad).sum::<u32>() + pad;
        let h = 280;
        let mut sheet = image::RgbaImage::from_pixel(w, h, image::Rgba([32, 34, 40, 255]));
        let mut x = pad;
        for &size in &SIZES {
            let rgba = render(size);
            let img = image::RgbaImage::from_raw(size, size, rgba).unwrap();
            image::imageops::overlay(&mut sheet, &img, x as i64, (h as i64 - size as i64) / 2);
            x += size + pad;
        }
        sheet.save(dir.join("preview-sheet.png")).unwrap();
    }
}

// ----------------------------------------------------------------------
// Кодирование PNG / DIB / ICO
// ----------------------------------------------------------------------

fn encode_png(n: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Best, PngFilter::Adaptive)
        .write_image(rgba, n, n, ExtendedColorType::Rgba8)
        .expect("ошибка кодирования PNG");
    out
}

/// Изображение значка в формате BMP (BITMAPINFOHEADER + BGRA снизу вверх + AND-маска).
fn encode_dib(n: u32, rgba: &[u8]) -> Vec<u8> {
    let w = n as usize;
    let mask_row = (w + 31) / 32 * 4;
    let xor_size = w * w * 4;
    let and_size = mask_row * w;
    let mut out = Vec::with_capacity(40 + xor_size + and_size);

    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(n as i32).to_le_bytes()); // biWidth
    out.extend_from_slice(&((n * 2) as i32).to_le_bytes()); // biHeight = XOR + AND
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    out.extend_from_slice(&((xor_size + and_size) as u32).to_le_bytes()); // biSizeImage
    out.extend_from_slice(&[0u8; 16]); // ppi, clrUsed, clrImportant

    for y in (0..w).rev() {
        for x in 0..w {
            let i = (y * w + x) * 4;
            out.push(rgba[i + 2]);
            out.push(rgba[i + 1]);
            out.push(rgba[i]);
            out.push(rgba[i + 3]);
        }
    }
    for y in (0..w).rev() {
        let mut row = vec![0u8; mask_row];
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] == 0 {
                row[x / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend_from_slice(&row);
    }
    out
}

fn encode_ico(blobs: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    out.extend_from_slice(&(blobs.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * blobs.len();
    for (size, data) in blobs {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0); // цветов в палитре
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bit count
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in blobs {
        out.extend_from_slice(data);
    }
    out
}

// ----------------------------------------------------------------------
// Рисование
// ----------------------------------------------------------------------

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn rgb(r: u8, g: u8, b: u8) -> [f32; 3] {
    [r as f32, g as f32, b as f32]
}

/// Внутри ли точка скруглённого прямоугольника [x0, x1] × [y0, y1] с радиусом r.
fn in_round_rect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let dx = (x - cx).abs() - ((x1 - x0) * 0.5 - r);
    let dy = (y - cy).abs() - ((y1 - y0) * 0.5 - r);
    let ax = dx.max(0.0);
    let ay = dy.max(0.0);
    ax * ax + ay * ay <= r * r
}

const BG_TOP: [f32; 3] = [85.0, 150.0, 255.0];
const BG_BOTTOM: [f32; 3] = [26.0, 66.0, 198.0];
const BG_R: f32 = 0.225;

fn bg_color(x: f32, y: f32) -> [f32; 3] {
    let t = (x * 0.22 + y * 0.78).clamp(0.0, 1.0);
    let mut c = mix(BG_TOP, BG_BOTTOM, t);
    // Мягкий блик в левом верхнем углу.
    let d2 = (x - 0.27).powi(2) + (y - 0.13).powi(2);
    let hl = (-d2 / 0.085).exp() * 0.26;
    c = mix(c, [255.0, 255.0, 255.0], hl);
    c
}

// Геометрия палитры (в координатах иконки 0..1).
const PAL_CX: f32 = 0.47;
const PAL_CY: f32 = 0.545;
const PAL_ANGLE: f32 = -0.20; // наклон против часовой стрелки
const PAL_RX: f32 = 0.305;
const PAL_RY: f32 = 0.25;
const HOLE_U: f32 = 0.128;
const HOLE_V: f32 = 0.083;

/// Локальные координаты палитры (u — вдоль широкой оси, v — вдоль узкой).
fn palette_local(x: f32, y: f32) -> (f32, f32) {
    let dx = x - PAL_CX;
    let dy = y - PAL_CY;
    let (s, c) = PAL_ANGLE.sin_cos();
    (dx * c + dy * s, -dx * s + dy * c)
}

fn in_palette(u: f32, v: f32) -> bool {
    (u / PAL_RX).powi(2) + (v / PAL_RY).powi(2) <= 1.0
}

/// Кисть: точка на оси (`s` — расстояние от кончика вдоль оси, `d` — расстояние
/// до оси, `len` — полная длина кисти).
const BRUSH_TIP: (f32, f32) = (0.155, 0.845);
const BRUSH_END: (f32, f32) = (0.885, 0.155);

fn brush_coords(x: f32, y: f32) -> (f32, f32, f32) {
    let ex = BRUSH_END.0 - BRUSH_TIP.0;
    let ey = BRUSH_END.1 - BRUSH_TIP.1;
    let len = (ex * ex + ey * ey).sqrt();
    let (ux, uy) = (ex / len, ey / len);
    let dx = x - BRUSH_TIP.0;
    let dy = y - BRUSH_TIP.1;
    let s = dx * ux + dy * uy;
    let q = dx * (-uy) + dy * ux;
    (s, q.abs(), len)
}

#[derive(Clone, Copy, PartialEq)]
enum BrushPart {
    None,
    Bristle,
    Ferrule,
    Handle,
}

fn in_capsule(s: f32, d: f32, s0: f32, s1: f32, r: f32) -> bool {
    let t = s.clamp(s0, s1);
    let ds = s - t;
    ds * ds + d * d <= r * r
}

fn brush_part(x: f32, y: f32, k: f32) -> BrushPart {
    let (s, d, len) = brush_coords(x, y);
    // Ручка.
    if in_capsule(s, d, 0.37, len - 0.050 * k, 0.050 * k) {
        return BrushPart::Handle;
    }
    // Металлическая обойма.
    if in_capsule(s, d, 0.300, 0.395, 0.062 * k) {
        return BrushPart::Ferrule;
    }
    // Щетина: сужается к кончику, кончик скруглён.
    let tip_r = 0.017 * k;
    if s < 0.0 {
        if s * s + d * d <= tip_r * tip_r {
            return BrushPart::Bristle;
        }
    } else if s <= 0.31 {
        let w = tip_r + (0.043 * k) * (s / 0.30).min(1.0).powf(0.8);
        if d <= w {
            return BrushPart::Bristle;
        }
    }
    BrushPart::None
}

/// Цвет точки внутри иконки; `None` — прозрачный фон за скруглённым квадратом.
fn shade(x: f32, y: f32, small: bool) -> Option<[f32; 3]> {
    if !in_round_rect(x, y, 0.0, 0.0, 1.0, 1.0, BG_R) {
        return None;
    }
    let mut c = bg_color(x, y);

    // Тонкая светлая окантовка по краю скруглённого квадрата.
    let bw = 0.013;
    if !in_round_rect(x, y, bw, bw, 1.0 - bw, 1.0 - bw, BG_R - bw) {
        c = mix(c, [255.0, 255.0, 255.0], 0.22);
    }

    let k = if small { 1.22 } else { 1.0 };
    let hole_r = if small { 0.070 } else { 0.060 };
    let blob_r = if small { 0.054 } else { 0.048 };
    let blob_pull = if small { 0.90 } else { 1.0 };

    // --- Тень палитры ---
    let (su, sv) = palette_local(x - 0.012, y - 0.022);
    let pal_shadow = in_palette(su, sv)
        && ((su - HOLE_U).powi(2) + (sv - HOLE_V).powi(2) > hole_r * hole_r);
    if pal_shadow {
        c = mix(c, [8.0, 20.0, 70.0], 0.32);
    }

    // --- Кисть: тень (за палитрой не рисуется, рисуется по её поверхности) ---
    let brush_shadow = brush_part(x - 0.012, y - 0.022, k) != BrushPart::None;

    // --- Палитра ---
    let (u, v) = palette_local(x, y);
    let on_palette = in_palette(u, v);
    let du = u - HOLE_U;
    let dv = v - HOLE_V;
    let in_hole = du * du + dv * dv <= hole_r * hole_r;
    if on_palette && !in_hole {
        // Белая палитра с лёгким градиентом сверху вниз.
        let t = ((v / PAL_RY) * 0.5 + 0.5).clamp(0.0, 1.0);
        let mut pc = mix(rgb(0xff, 0xff, 0xff), rgb(0xdf, 0xe7, 0xf8), t * t * 0.85);
        // Тёплый оттенок у нижнего края.
        pc = mix(pc, rgb(0xc9, 0xd6, 0xf2), ((v / PAL_RY) - 0.55).max(0.0) * 0.55);
        c = pc;

        // Краски на палитре (по дуге в верхней левой части).
        let blobs: [((f32, f32), [f32; 3]); 4] = [
            ((-0.195, -0.012), rgb(0xff, 0x4d, 0x5e)), // красная
            ((-0.148, -0.125), rgb(0xff, 0xc5, 0x31)), // жёлтая
            ((-0.028, -0.165), rgb(0x2e, 0xd5, 0x73)), // зелёная
            ((0.098, -0.165), rgb(0xa6, 0x6b, 0xff)),  // сиреневая
        ];
        for (i, ((bu, bv), col)) in blobs.iter().enumerate() {
            let (bu, bv) = (bu * blob_pull, bv * blob_pull);
            let dx = u - bu;
            let dy = v - bv;
            // Чуть приплюснутые «капли» краски.
            let dd = (dx * dx + dy * dy).sqrt();
            if dd <= blob_r {
                // Затемнение к краю капли для объёма.
                let edge = ((dd / blob_r) - 0.55).max(0.0) / 0.45;
                let mut bc = mix(*col, [0.0, 0.0, 0.0], edge * 0.22);
                // Блик.
                if !small {
                    let hx = dx + blob_r * 0.32;
                    let hy = dy + blob_r * 0.34;
                    if hx * hx + hy * hy <= (blob_r * 0.26).powi(2) {
                        bc = mix(bc, [255.0, 255.0, 255.0], 0.55);
                    }
                }
                let _ = i;
                c = bc;
            }
        }

        // Тень от кисти на палитре.
        if brush_shadow {
            c = mix(c, [20.0, 35.0, 95.0], 0.24);
        }
    } else if on_palette && in_hole {
        // Отверстие для большого пальца: просвет до фона + внутренняя тень сверху-слева.
        let mut hc = bg_color(x, y);
        let dd = (du * du + dv * dv).sqrt();
        if dd > hole_r - 0.018 && (du + dv) < 0.0 {
            let t = ((dd - (hole_r - 0.018)) / 0.018).clamp(0.0, 1.0);
            hc = mix(hc, [8.0, 20.0, 70.0], 0.35 * t);
        }
        c = hc;
        if brush_shadow {
            c = mix(c, [8.0, 18.0, 60.0], 0.24);
        }
    } else if brush_shadow {
        c = mix(c, [8.0, 20.0, 70.0], 0.26);
    }

    // --- Кисть ---
    let (s, _, len) = brush_coords(x, y);
    // Знаковая поперечная координата: отрицательная — сторона «вверх-влево».
    let q = {
        let ex = BRUSH_END.0 - BRUSH_TIP.0;
        let ey = BRUSH_END.1 - BRUSH_TIP.1;
        let l = (ex * ex + ey * ey).sqrt();
        let (ux, uy) = (ex / l, ey / l);
        let dx = x - BRUSH_TIP.0;
        let dy = y - BRUSH_TIP.1;
        dx * (-uy) + dy * ux
    };
    match brush_part(x, y, k) {
        BrushPart::Handle => {
            let hr = 0.050 * k;
            let t = ((s - 0.40) / (len - 0.40)).clamp(0.0, 1.0);
            let mut hc = mix(rgb(0xff, 0xa2, 0x45), rgb(0xf2, 0x70, 0x1e), t);
            // Цилиндрический блик вдоль верхней-левой стороны ручки.
            let hl = 1.0 - (q + hr * 0.42).abs() / (hr * 0.34);
            if hl > 0.0 {
                hc = mix(hc, [255.0, 255.0, 255.0], hl.clamp(0.0, 1.0) * 0.34);
            }
            // Затемнение к нижней-правой кромке.
            let sh = ((q - hr * 0.35) / (hr * 0.65)).clamp(0.0, 1.0);
            hc = mix(hc, rgb(0x9a, 0x3d, 0x0c), sh * 0.38);
            c = hc;
        }
        BrushPart::Ferrule => {
            let t = ((s - 0.295) / 0.10).clamp(0.0, 1.0);
            let mut fc = mix(rgb(0xf6, 0xf8, 0xfd), rgb(0xb3, 0xbf, 0xd6), t);
            // Тёмная канавка посередине обоймы.
            if (s - 0.347).abs() <= 0.008 {
                fc = mix(fc, rgb(0x81, 0x8f, 0xab), 0.75);
            }
            // Блик сверху-слева.
            let hl = 1.0 - (q + 0.034 * k).abs() / (0.018 * k);
            if hl > 0.0 {
                fc = mix(fc, [255.0, 255.0, 255.0], hl.clamp(0.0, 1.0) * 0.55);
            }
            c = fc;
        }
        BrushPart::Bristle => {
            let mut bc = mix(rgb(0xff, 0xf7, 0xe6), rgb(0xe9, 0xd9, 0xbc), ((s / 0.30) - 0.45).clamp(0.0, 1.0) * 0.8);
            // Кончик, обмакнутый в жёлтую краску: граница слегка волнистая.
            let edge = 0.132 + 0.010 * (q / 0.030 * 2.2).sin();
            if s <= edge {
                let t = (s / edge).clamp(0.0, 1.0);
                let mut pc = mix(rgb(0xff, 0xbe, 0x1e), rgb(0xff, 0xdd, 0x5a), t);
                if !small {
                    let hx = q + 0.022 * k;
                    let hy = s - 0.050;
                    if hx * hx + hy * hy <= (0.013 * k).powi(2) {
                        pc = mix(pc, [255.0, 255.0, 255.0], 0.5);
                    }
                }
                // Тёмная кайма на самом кончике.
                let tip_r = 0.017 * k;
                if s < -0.2 * tip_r {
                    pc = mix(pc, rgb(0xe0, 0x8a, 0x0a), 0.35);
                }
                bc = pc;
            }
            c = bc;
        }
        BrushPart::None => {}
    }

    Some(c)
}

fn render(n: u32) -> Vec<u8> {
    let nf = n as f32;
    let ss: u32 = if n <= 24 {
        8
    } else if n <= 48 {
        6
    } else {
        4
    };
    let small = n <= 24;
    let total = (ss * ss) as f32;
    let mut out = vec![0u8; (n * n * 4) as usize];
    for py in 0..n {
        for px in 0..n {
            let mut acc = [0f32; 3];
            let mut cov = 0f32;
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = (px as f32 + (sx as f32 + 0.5) / ss as f32) / nf;
                    let y = (py as f32 + (sy as f32 + 0.5) / ss as f32) / nf;
                    if let Some(c) = shade(x, y, small) {
                        acc[0] += c[0];
                        acc[1] += c[1];
                        acc[2] += c[2];
                        cov += 1.0;
                    }
                }
            }
            let i = ((py * n + px) * 4) as usize;
            if cov > 0.0 {
                out[i] = (acc[0] / cov).round().clamp(0.0, 255.0) as u8;
                out[i + 1] = (acc[1] / cov).round().clamp(0.0, 255.0) as u8;
                out[i + 2] = (acc[2] / cov).round().clamp(0.0, 255.0) as u8;
                out[i + 3] = (cov / total * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
