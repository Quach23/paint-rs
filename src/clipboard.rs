//! Системный буфер обмена: обмен картинками с другими приложениями.
//!
//! Запись: `CF_DIB` (24 бита, понимают все приложения Windows, включая
//! «Ножницы», Word, Paint) и зарегистрированный формат `PNG` (для программ,
//! которые предпочитают PNG).
//! Чтение: `CF_DIBV5`, `CF_DIB` (1/4/8/16/24/32 бита, BI_RGB и BI_BITFIELDS,
//! обычный и «перевёрнутый» DIB) и `PNG`. Кодирование и разбор DIB не зависят
//! от Win32 и покрыты тестами.

use image::ImageEncoder;

use crate::canvas::{Canvas, WHITE};

/// Предельный размер изображения из буфера обмена.
const MAX_SIDE: usize = 8192;

fn rd_u16(b: &[u8], o: usize) -> u32 {
    u16::from_le_bytes([b[o], b[o + 1]]) as u32
}

fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn rd_i32(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Кодировать холст в `CF_DIB`: BITMAPINFOHEADER (40 байт) + строки 24 бита
/// снизу вверх, выровненные по 4 байта.
pub fn encode_dib(c: &Canvas) -> Vec<u8> {
    let w = c.width;
    let h = c.height;
    let stride = (w * 3 + 3) / 4 * 4;
    let image_size = stride * h;
    let mut out = Vec::with_capacity(40 + image_size);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(image_size as u32).to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes()); // 72 dpi
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        let row = &c.pixels[y * w * 4..(y + 1) * w * 4];
        let start = out.len();
        for x in 0..w {
            out.push(row[x * 4 + 2]);
            out.push(row[x * 4 + 1]);
            out.push(row[x * 4]);
        }
        out.resize(start + stride, 0);
    }
    out
}

/// Достать канал из значения пикселя по битовой маске.
fn extract_channel(v: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let m = (v & mask) >> shift;
    if bits >= 8 {
        (m >> (bits - 8)) as u8
    } else {
        (m * 255 / ((1u32 << bits) - 1)) as u32 as u8
    }
}

/// Разобрать DIB (содержимое `CF_DIB` / `CF_DIBV5`) в непрозрачный холст.
/// Альфа-канал, если он есть, накладывается на белый фон.
pub fn decode_dib(data: &[u8]) -> Option<Canvas> {
    if data.len() < 12 {
        return None;
    }
    let hdr = rd_u32(data, 0) as usize;
    // (w, h, bpp, compression, clr_used, top_down, pal_off, pal_step)
    let (w, h, bpp, used, top_down, mut pal_off, pal_step): (
        usize,
        usize,
        u32,
        u32,
        bool,
        usize,
        usize,
    );
    let mut rmask = 0u32;
    let mut gmask = 0u32;
    let mut bmask = 0u32;
    let mut amask = 0u32;

    if hdr == 12 {
        if data.len() < 12 {
            return None;
        }
        let cw = rd_u16(data, 4) as usize;
        let ch = rd_u16(data, 6) as usize;
        bpp = rd_u16(data, 10);
        used = 0;
        top_down = false;
        pal_off = 12;
        pal_step = 3;
        w = cw;
        h = ch;
    } else if (40..=124).contains(&hdr) {
        if data.len() < hdr || data.len() < 40 {
            return None;
        }
        let cw = rd_i32(data, 4);
        let ch = rd_i32(data, 8);
        if cw <= 0 || ch == 0 || ch == i32::MIN {
            return None;
        }
        w = cw as usize;
        h = ch.unsigned_abs() as usize;
        top_down = ch < 0;
        bpp = rd_u16(data, 14);
        let planes = rd_u16(data, 12);
        if planes != 1 {
            return None;
        }
        let comp = rd_u32(data, 16);
        used = rd_u32(data, 32);
        pal_step = 4;
        pal_off = hdr;
        if comp == 3 || comp == 6 {
            if hdr < 52 {
                // Маски идут сразу после 40-байтового заголовка.
                if data.len() < 52 {
                    return None;
                }
                rmask = rd_u32(data, 40);
                gmask = rd_u32(data, 44);
                bmask = rd_u32(data, 48);
                pal_off = 52;
                if comp == 6 {
                    if data.len() < 56 {
                        return None;
                    }
                    amask = rd_u32(data, 52);
                    pal_off = 56;
                }
            } else {
                // BITMAPV2..V5: маски внутри заголовка.
                rmask = rd_u32(data, 40);
                gmask = rd_u32(data, 44);
                bmask = rd_u32(data, 48);
                if hdr >= 56 {
                    amask = rd_u32(data, 52);
                }
            }
        } else if comp == 0 {
            if bpp == 16 {
                rmask = 0x7C00;
                gmask = 0x03E0;
                bmask = 0x001F;
            }
        } else {
            // RLE и прочее не поддерживаем.
            return None;
        }
    } else {
        return None;
    }

    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    if !matches!(bpp, 1 | 4 | 8 | 16 | 24 | 32) {
        return None;
    }

    // Палитра для индексированных режимов.
    let mut palette: Vec<[u8; 3]> = Vec::new();
    if bpp <= 8 {
        let max_colors = 1usize << bpp;
        let count = if used == 0 || used as usize > max_colors {
            max_colors
        } else {
            used as usize
        };
        let bytes = count * pal_step;
        if data.len() < pal_off + bytes {
            return None;
        }
        for i in 0..count {
            let o = pal_off + i * pal_step;
            palette.push([data[o + 2], data[o + 1], data[o]]);
        }
    }
    let pixel_off = pal_off + palette.len() * pal_step;

    let stride = (w * bpp as usize + 31) / 32 * 4;
    let need = stride.checked_mul(h)?;
    if data.len() < pixel_off.checked_add(need)? {
        return None;
    }
    let bits = &data[pixel_off..pixel_off + need];

    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        let sy = if top_down { y } else { h - 1 - y };
        let row = &bits[sy * stride..(sy + 1) * stride];
        for x in 0..w {
            let (r, g, b, a): (u8, u8, u8, u8) = match bpp {
                1 => {
                    let idx = ((row[x / 8] >> (7 - x % 8)) & 1) as usize;
                    let c = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                    (c[0], c[1], c[2], 255)
                }
                4 => {
                    let byte = row[x / 2];
                    let idx = (if x % 2 == 0 { byte >> 4 } else { byte & 0x0F }) as usize;
                    let c = palette.get(idx).copied().unwrap_or([0, 0, 0]);
                    (c[0], c[1], c[2], 255)
                }
                8 => {
                    let c = palette.get(row[x] as usize).copied().unwrap_or([0, 0, 0]);
                    (c[0], c[1], c[2], 255)
                }
                16 => {
                    let v = u16::from_le_bytes([row[x * 2], row[x * 2 + 1]]) as u32;
                    (
                        extract_channel(v, rmask),
                        extract_channel(v, gmask),
                        extract_channel(v, bmask),
                        255,
                    )
                }
                24 => (row[x * 3 + 2], row[x * 3 + 1], row[x * 3], 255),
                32 => {
                    let v = rd_u32(row, x * 4);
                    if rmask != 0 || gmask != 0 || bmask != 0 {
                        let a = if amask != 0 {
                            extract_channel(v, amask)
                        } else {
                            255
                        };
                        (
                            extract_channel(v, rmask),
                            extract_channel(v, gmask),
                            extract_channel(v, bmask),
                            a,
                        )
                    } else {
                        (row[x * 4 + 2], row[x * 4 + 1], row[x * 4], 255)
                    }
                }
                _ => unreachable!(),
            };
            let i = (y * w + x) * 4;
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = a;
        }
    }
    // Если альфа-канал есть, но весь нулевой (так делают многие программы) —
    // считаем изображение непрозрачным.
    if rgba.chunks_exact(4).all(|p| p[3] == 0) {
        for p in rgba.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    Canvas::from_rgba_over_white(w, h, &rgba)
}

/// Закодировать холст в PNG (в память).
pub fn encode_png(c: &Canvas) -> Vec<u8> {
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    let _ = enc.write_image(
        &c.pixels,
        c.width as u32,
        c.height as u32,
        image::ExtendedColorType::Rgba8,
    );
    out
}

/// Разобрать PNG из памяти в холст.
pub fn decode_png(data: &[u8]) -> Option<Canvas> {
    let img = image::load_from_memory_with_format(data, image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    Canvas::from_rgba_over_white(w, h, rgba.as_raw())
}

/// Непрозрачная копия фрагмента (альфа накладывается на белый фон) — для
/// записи в системный буфер, где прозрачность не сохраняется.
pub fn opaque_over_white(c: &Canvas) -> Canvas {
    let mut out = Canvas::new(c.width, c.height, WHITE);
    out.blit(&c.pixels, c.width, c.height, 0, 0);
    out
}

// ----------------------------------------------------------------------
// Win32
// ----------------------------------------------------------------------

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
    };

    const CF_DIB: u32 = 8;
    const CF_DIBV5: u32 = 17;

    fn png_format() -> u32 {
        let name: Vec<u16> = "PNG\0".encode_utf16().collect();
        unsafe { RegisterClipboardFormatW(name.as_ptr()) }
    }

    /// Поместить байты в глобальную память Windows (HGLOBAL).
    unsafe fn alloc_global(data: &[u8]) -> Option<HGLOBAL> {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE, data.len());
            if h.is_null() {
                return None;
            }
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                GlobalFree(h);
                return None;
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(h);
            Some(h)
        }
    }

    unsafe fn read_format(fmt: u32) -> Option<Vec<u8>> {
        unsafe {
            if fmt == 0 || IsClipboardFormatAvailable(fmt) == 0 {
                return None;
            }
            let h: HANDLE = GetClipboardData(fmt);
            if h.is_null() {
                return None;
            }
            let size = GlobalSize(h);
            if size == 0 {
                return None;
            }
            let p = GlobalLock(h) as *const u8;
            if p.is_null() {
                return None;
            }
            let data = std::slice::from_raw_parts(p, size).to_vec();
            GlobalUnlock(h);
            Some(data)
        }
    }

    /// Прочитать картинку из системного буфера обмена.
    pub fn read_image() -> Option<Canvas> {
        for attempt in 0..6 {
            unsafe {
                if OpenClipboard(std::ptr::null_mut()) == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(6));
                    continue;
                }
                let mut out = None;
                if let Some(data) = read_format(CF_DIBV5) {
                    out = decode_dib(&data);
                }
                if out.is_none() {
                    if let Some(data) = read_format(CF_DIB) {
                        out = decode_dib(&data);
                    }
                }
                if out.is_none() {
                    if let Some(data) = read_format(png_format()) {
                        out = decode_png(&data);
                    }
                }
                CloseClipboard();
                let _ = attempt;
                return out;
            }
        }
        None
    }

    /// Записать картинку в системный буфер обмена (CF_DIB + PNG).
    pub fn write_image(c: &Canvas) -> bool {
        let dib = encode_dib(c);
        let png = encode_png(c);
        let fmt_png = png_format();
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return false;
            }
            EmptyClipboard();
            let mut ok = false;
            if let Some(h) = alloc_global(&dib) {
                if SetClipboardData(CF_DIB, h).is_null() {
                    GlobalFree(h);
                } else {
                    ok = true;
                }
            }
            if let Some(h) = alloc_global(&png) {
                if fmt_png == 0 || SetClipboardData(fmt_png, h).is_null() {
                    GlobalFree(h);
                } else {
                    ok = true;
                }
            }
            CloseClipboard();
            ok
        }
    }

    /// Записать сырые байты PNG в буфер (для тестов/отладки не используется).
    #[allow(dead_code)]
    pub fn _unused(_: *mut c_void) {}
}

#[cfg(windows)]
pub use win::{read_image as system_read_image, write_image as system_write_image};

#[cfg(not(windows))]
pub fn system_read_image() -> Option<Canvas> {
    None
}

#[cfg(not(windows))]
pub fn system_write_image(_c: &Canvas) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::WHITE;

    #[test]
    fn encode_dib_header_and_top_down_decode() {
        let mut c = Canvas::new(3, 2, WHITE);
        c.pixels[..4].copy_from_slice(&[255, 0, 0, 255]);
        let dib = encode_dib(&c);
        // Заголовок: 40 байт, ширина 3, высота 2 (снизу вверх).
        assert_eq!(rd_u32(&dib, 0), 40);
        assert_eq!(rd_i32(&dib, 4), 3);
        assert_eq!(rd_i32(&dib, 8), 2);
        assert_eq!(rd_u16(&dib, 14), 24);
        // Строка 3 × 3 = 9 байт → 12 с выравниванием; всего 40 + 24.
        assert_eq!(dib.len(), 40 + 24);
        let back = decode_dib(&dib).expect("roundtrip");
        assert_eq!((back.width, back.height), (3, 2));
        assert_eq!(back.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(back.pixel(2, 1), WHITE);
    }

    #[test]
    fn decode_dibv5_32bpp_with_alpha_and_top_down() {
        // BITMAPV5HEADER (124 байта), высота −2 (сверху вниз), 32 бита,
        // BI_BITFIELDS, маски BGRA.
        let w = 2usize;
        let h = 2usize;
        let mut data = Vec::new();
        data.extend_from_slice(&124u32.to_le_bytes());
        data.extend_from_slice(&(w as i32).to_le_bytes());
        data.extend_from_slice(&(-(h as i32)).to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&32u16.to_le_bytes());
        data.extend_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&[0u8; 16]); // разрешение и clrUsed/Important
        data.extend_from_slice(&0x00FF_0000u32.to_le_bytes()); // R
        data.extend_from_slice(&0x0000_FF00u32.to_le_bytes()); // G
        data.extend_from_slice(&0x0000_00FFu32.to_le_bytes()); // B
        data.extend_from_slice(&0xFF00_0000u32.to_le_bytes()); // A
        data.resize(124, 0);
        // Пиксель (0,0) — полупрозрачный красный, (1,0) — синий,
        // (0,1) — с нулевой альфой (но не все нули: см. ниже), (1,1) — белый.
        let px = |r: u8, g: u8, b: u8, a: u8| {
            let v = ((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
            v.to_le_bytes()
        };
        for p in [
            px(255, 0, 0, 128),
            px(0, 0, 255, 255),
            px(10, 20, 30, 0),
            px(255, 255, 255, 255),
        ] {
            data.extend_from_slice(&p);
        }
        let c = decode_dib(&data).expect("DIBV5");
        assert_eq!((c.width, c.height), (2, 2));
        let p00 = c.pixel(0, 0);
        assert!(p00[0] == 255 && (p00[1] as i32 - 127).abs() <= 2, "{p00:?}");
        assert_eq!(c.pixel(1, 0), [0, 0, 255, 255]);
        // Альфа 0 → пиксель остаётся как есть (накладывается на белый с a=0,
        // т.е. не виден) — главное, что остальные пиксели разобраны верно.
        assert_eq!(c.pixel(1, 1), WHITE);
    }

    #[test]
    fn decode_8bpp_indexed_dib() {
        let pal: [[u8; 3]; 4] = [[0, 0, 0], [255, 0, 0], [0, 255, 0], [0, 0, 255]];
        let mut data = Vec::new();
        data.extend_from_slice(&40u32.to_le_bytes());
        data.extend_from_slice(&3i32.to_le_bytes());
        data.extend_from_slice(&1i32.to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&8u16.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&4u32.to_le_bytes()); // biSizeImage
        data.extend_from_slice(&[0u8; 8]); // разрешение
        data.extend_from_slice(&4u32.to_le_bytes()); // biClrUsed
        data.extend_from_slice(&[0u8; 4]); // biClrImportant
        for c in pal {
            data.extend_from_slice(&[c[2], c[1], c[0], 0]);
        }
        data.extend_from_slice(&[1, 2, 3, 0]); // строка (3 пикселя + выравнивание)
        let c = decode_dib(&data).expect("8bpp");
        assert_eq!(c.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(c.pixel(1, 0), [0, 255, 0, 255]);
        assert_eq!(c.pixel(2, 0), [0, 0, 255, 255]);
    }

    #[test]
    fn png_roundtrip() {
        let mut c = Canvas::new(5, 4, WHITE);
        c.fill_region(1, 1, 4, 3, [10, 200, 30, 255]);
        let png = encode_png(&c);
        assert_eq!(&png[..4], &[0x89, b'P', b'N', b'G']);
        let back = decode_png(&png).expect("PNG");
        assert_eq!(back.pixels, c.pixels);
    }

    #[test]
    fn opaque_over_white_flattens_alpha() {
        let mut clip = Canvas::new(2, 1, WHITE);
        clip.pixels[..4].copy_from_slice(&[255, 0, 0, 255]);
        clip.pixels[4..8].copy_from_slice(&[0, 0, 0, 0]);
        let flat = opaque_over_white(&clip);
        assert_eq!(flat.pixel(0, 0), [255, 0, 0, 255]);
        assert_eq!(flat.pixel(1, 0), WHITE);
    }
}
