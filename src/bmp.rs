//! Запись BMP с выбором глубины цвета: 1 бит (монохром), 4 бита (16 цветов),
//! 8 бит (256 цветов) и 24 бита. Кодировщик `image` умеет только 24-битный
//! BMP, поэтому заголовки и палитры собираются вручную.

use std::path::Path;

use crate::canvas::Canvas;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum BmpDepth {
    /// 1 бит на пиксель: чёрный и белый.
    Mono,
    /// 4 бита: стандартные 16 цветов Windows.
    Palette16,
    /// 8 бит: 256 цветов (куб 6 × 6 × 6 + 40 оттенков серого).
    Palette256,
    /// 24 бита: истинный цвет (по умолчанию).
    #[default]
    True24,
}

impl BmpDepth {
    pub const ALL: [BmpDepth; 4] = [
        BmpDepth::Mono,
        BmpDepth::Palette16,
        BmpDepth::Palette256,
        BmpDepth::True24,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BmpDepth::Mono => "Монохромный (1 бит)",
            BmpDepth::Palette16 => "16 цветов (4 бита)",
            BmpDepth::Palette256 => "256 цветов (8 бит)",
            BmpDepth::True24 => "24 бита (истинный цвет)",
        }
    }

    pub fn bits(self) -> u16 {
        match self {
            BmpDepth::Mono => 1,
            BmpDepth::Palette16 => 4,
            BmpDepth::Palette256 => 8,
            BmpDepth::True24 => 24,
        }
    }
}

/// Стандартная 16-цветная палитра (VGA / Windows).
const PALETTE16: [[u8; 3]; 16] = [
    [0x00, 0x00, 0x00],
    [0x80, 0x00, 0x00],
    [0x00, 0x80, 0x00],
    [0x80, 0x80, 0x00],
    [0x00, 0x00, 0x80],
    [0x80, 0x00, 0x80],
    [0x00, 0x80, 0x80],
    [0xC0, 0xC0, 0xC0],
    [0x80, 0x80, 0x80],
    [0xFF, 0x00, 0x00],
    [0x00, 0xFF, 0x00],
    [0xFF, 0xFF, 0x00],
    [0x00, 0x00, 0xFF],
    [0xFF, 0x00, 0xFF],
    [0x00, 0xFF, 0xFF],
    [0xFF, 0xFF, 0xFF],
];

/// Палитра на 256 цветов: 216 цветов равномерного куба 6 × 6 × 6 и 40 серых.
fn palette256() -> Vec<[u8; 3]> {
    let levels = [0u8, 51, 102, 153, 204, 255];
    let mut pal = Vec::with_capacity(256);
    for &r in &levels {
        for &g in &levels {
            for &b in &levels {
                pal.push([r, g, b]);
            }
        }
    }
    for i in 0..40u32 {
        let v = ((i * 255 + 19) / 39) as u8;
        pal.push([v, v, v]);
    }
    pal
}

fn luma(r: u8, g: u8, b: u8) -> u32 {
    (299 * r as u32 + 587 * g as u32 + 114 * b as u32) / 1000
}

fn sq_dist(a: [u8; 3], b: [u8; 3]) -> u32 {
    let dr = a[0] as i32 - b[0] as i32;
    let dg = a[1] as i32 - b[1] as i32;
    let db = a[2] as i32 - b[2] as i32;
    (dr * dr + dg * dg + db * db) as u32
}

/// Кодировать холст в BMP указанной глубины.
pub fn encode_bmp(canvas: &Canvas, depth: BmpDepth) -> Vec<u8> {
    let w = canvas.width;
    let h = canvas.height;
    let bpp = depth.bits() as usize;

    let (palette, palette_count): (Vec<[u8; 3]>, u32) = match depth {
        BmpDepth::Mono => (vec![[0, 0, 0], [255, 255, 255]], 2),
        BmpDepth::Palette16 => (PALETTE16.to_vec(), 16),
        BmpDepth::Palette256 => (palette256(), 256),
        BmpDepth::True24 => (Vec::new(), 0),
    };

    let stride = (w * bpp + 31) / 32 * 4;
    let data_size = stride * h;
    let data_offset = 14 + 40 + palette_count as usize * 4;
    let file_size = data_offset + data_size;
    let mut out = Vec::with_capacity(file_size);

    // BITMAPFILEHEADER
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(data_offset as u32).to_le_bytes());

    // BITMAPINFOHEADER
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(bpp as u16).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes()); // 72 dpi
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&palette_count.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Палитра: B, G, R, 0.
    for c in &palette {
        out.extend_from_slice(&[c[2], c[1], c[0], 0]);
    }

    // LUT 4 бита на канал (r>>4, g>>4, b>>4) → индекс ближайшего цвета.
    let lut16: Vec<u8> = if depth == BmpDepth::Palette16 {
        let mut lut = vec![0u8; 4096];
        for r in 0..16usize {
            for g in 0..16usize {
                for b in 0..16usize {
                    let c = [(r * 17) as u8, (g * 17) as u8, (b * 17) as u8];
                    let mut best = 0usize;
                    let mut best_d = u32::MAX;
                    for (i, p) in PALETTE16.iter().enumerate() {
                        let d = sq_dist(c, *p);
                        if d < best_d {
                            best_d = d;
                            best = i;
                        }
                    }
                    lut[(r << 8) | (g << 4) | b] = best as u8;
                }
            }
        }
        lut
    } else {
        Vec::new()
    };

    let pal256 = if depth == BmpDepth::Palette256 {
        palette
    } else {
        Vec::new()
    };

    let row_bytes = |row: &[u8]| -> Vec<u8> {
        let mut buf = vec![0u8; stride];
        match depth {
            BmpDepth::True24 => {
                for x in 0..w {
                    let p = &row[x * 4..x * 4 + 4];
                    buf[x * 3] = p[2];
                    buf[x * 3 + 1] = p[1];
                    buf[x * 3 + 2] = p[0];
                }
            }
            BmpDepth::Palette256 => {
                for x in 0..w {
                    let p = &row[x * 4..x * 4 + 4];
                    buf[x] = map256(p[0], p[1], p[2], &pal256);
                }
            }
            BmpDepth::Palette16 => {
                for x in 0..w {
                    let p = &row[x * 4..x * 4 + 4];
                    let idx = lut16[(((p[0] >> 4) as usize) << 8)
                        | (((p[1] >> 4) as usize) << 4)
                        | ((p[2] >> 4) as usize)];
                    if x % 2 == 0 {
                        buf[x / 2] |= idx << 4;
                    } else {
                        buf[x / 2] |= idx;
                    }
                }
            }
            BmpDepth::Mono => {
                for x in 0..w {
                    let p = &row[x * 4..x * 4 + 4];
                    if luma(p[0], p[1], p[2]) >= 128 {
                        buf[x / 8] |= 0x80 >> (x % 8);
                    }
                }
            }
        }
        buf
    };

    // Строки снизу вверх.
    for y in (0..h).rev() {
        let row = &canvas.pixels[y * w * 4..(y + 1) * w * 4];
        out.extend_from_slice(&row_bytes(row));
    }
    debug_assert_eq!(out.len(), file_size);
    out
}

/// Ближайший цвет 256-цветной палитры: кандидат из куба 6 × 6 × 6 или из
/// 40 оттенков серого — что окажется ближе.
fn map256(r: u8, g: u8, b: u8, pal: &[[u8; 3]]) -> u8 {
    let q = |v: u8| -> u8 { ((v as u32 * 5 + 127) / 255) as u8 };
    let (qr, qg, qb) = (q(r), q(g), q(b));
    let cube = |qr: u8, qg: u8, qb: u8| -> usize { qr as usize * 36 + qg as usize * 6 + qb as usize };
    let cube_level = |qn: u8| -> u8 { qn * 51 };
    let mut best_idx = cube(qr, qg, qb);
    let mut best_d = sq_dist([r, g, b], [cube_level(qr), cube_level(qg), cube_level(qb)]);

    // Ближайший серый: 40 уровней 0..=255.
    let gray_level = |gi: u32| -> u8 { ((gi * 255 + 19) / 39) as u8 };
    let lum = luma(r, g, b);
    let gi = ((lum * 39 + 127) / 255).min(39);
    let gv = gray_level(gi);
    // Проверим соседние серые уровни (на случай округления).
    for cand in [gi.saturating_sub(1), gi.min(39)] {
        let gval = gray_level(cand);
        let d = sq_dist([r, g, b], [gval, gval, gval]);
        if d < best_d {
            best_d = d;
            best_idx = 216 + cand as usize;
        }
    }
    let _ = (gv, pal);
    best_idx as u8
}

/// Записать BMP на диск.
pub fn write_bmp(canvas: &Canvas, depth: BmpDepth, path: &Path) -> Result<(), String> {
    let bytes = encode_bmp(canvas, depth);
    std::fs::write(path, bytes)
        .map_err(|e| format!("Не удалось сохранить BMP:\n{}\n\n{e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::WHITE;

    fn decode(bytes: &[u8]) -> image::RgbaImage {
        image::load_from_memory_with_format(bytes, image::ImageFormat::Bmp)
            .expect("BMP должен читаться кодировщиком image")
            .to_rgba8()
    }

    #[test]
    fn true24_roundtrip_is_exact() {
        let mut c = Canvas::new(5, 3, WHITE);
        c.pixels[..4].copy_from_slice(&[10, 20, 30, 255]);
        let bytes = encode_bmp(&c, BmpDepth::True24);
        assert_eq!(&bytes[..2], b"BM");
        let img = decode(&bytes);
        assert_eq!((img.width(), img.height()), (5, 3));
        assert_eq!(img.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert_eq!(img.get_pixel(4, 2).0, WHITE);
    }

    #[test]
    fn mono_and_palettes_roundtrip_solid_colors() {
        let mut c = Canvas::new(8, 4, WHITE);
        c.fill_region(0, 0, 4, 4, [0, 0, 0, 255]);
        c.fill_region(4, 0, 6, 4, [255, 0, 0, 255]);

        let mono = decode(&encode_bmp(&c, BmpDepth::Mono));
        assert_eq!(mono.get_pixel(1, 1).0, [0, 0, 0, 255]);
        // Красный по яркости (76) темнее порога 128 — становится чёрным,
        // а белый фон остаётся белым.
        assert_eq!(mono.get_pixel(5, 1).0, [0, 0, 0, 255]);
        assert_eq!(mono.get_pixel(7, 1).0, [255, 255, 255, 255]);

        let p16 = decode(&encode_bmp(&c, BmpDepth::Palette16));
        assert_eq!(p16.get_pixel(1, 1).0, [0, 0, 0, 255]);
        assert_eq!(p16.get_pixel(5, 1).0, [255, 0, 0, 255]);

        let p256 = decode(&encode_bmp(&c, BmpDepth::Palette256));
        assert_eq!(p256.get_pixel(1, 1).0, [0, 0, 0, 255]);
        assert_eq!(p256.get_pixel(5, 1).0, [255, 0, 0, 255]);
        // Серый из второй части палитры.
        let g = Canvas::new(2, 2, [128, 128, 128, 255]);
        let dg = decode(&encode_bmp(&g, BmpDepth::Palette256));
        let v = dg.get_pixel(0, 0).0;
        assert!(v[0] == v[1] && v[1] == v[2] && (v[0] as i32 - 128).abs() <= 7, "{v:?}");
        let _ = g.pixels.len();
    }

    #[test]
    fn odd_width_rows_are_padded() {
        // Ширина 3: строка 24-бит = 9 байт → выравнивается до 12.
        let c = Canvas::new(3, 2, [1, 2, 3, 255]);
        let bytes = encode_bmp(&c, BmpDepth::True24);
        let data_off = u32::from_le_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]) as usize;
        assert_eq!(data_off, 54);
        assert_eq!(bytes.len(), data_off + 12 * 2);
        let img = decode(&bytes);
        assert_eq!(img.get_pixel(2, 0).0, [1, 2, 3, 255]);
    }
}
