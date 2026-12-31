//! Растеризация текста на холст: шрифты Windows (.ttf из C:\Windows\Fonts)
//! через `ab_glyph`. Поддерживаются семейства, размер в пикселях, полужирный
//! и курсив, многострочный текст и сглаживание (coverage).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};

use crate::canvas::{Canvas, Rgba};

/// Описание семейства шрифтов: имя для интерфейса и файлы начертаний.
pub struct FontChoice {
    pub name: &'static str,
    regular: &'static str,
    bold: &'static str,
    italic: &'static str,
    bold_italic: &'static str,
}

pub const FONTS: [FontChoice; 10] = [
    FontChoice {
        name: "Segoe UI",
        regular: "segoeui.ttf",
        bold: "segoeuib.ttf",
        italic: "segoeuii.ttf",
        bold_italic: "segoeuiz.ttf",
    },
    FontChoice {
        name: "Arial",
        regular: "arial.ttf",
        bold: "arialbd.ttf",
        italic: "ariali.ttf",
        bold_italic: "arialbi.ttf",
    },
    FontChoice {
        name: "Times New Roman",
        regular: "times.ttf",
        bold: "timesbd.ttf",
        italic: "timesi.ttf",
        bold_italic: "timesbi.ttf",
    },
    FontChoice {
        name: "Courier New",
        regular: "cour.ttf",
        bold: "courbd.ttf",
        italic: "couri.ttf",
        bold_italic: "courbi.ttf",
    },
    FontChoice {
        name: "Consolas",
        regular: "consola.ttf",
        bold: "consolab.ttf",
        italic: "consolai.ttf",
        bold_italic: "consolaz.ttf",
    },
    FontChoice {
        name: "Verdana",
        regular: "verdana.ttf",
        bold: "verdanab.ttf",
        italic: "verdanai.ttf",
        bold_italic: "verdanaz.ttf",
    },
    FontChoice {
        name: "Tahoma",
        regular: "tahoma.ttf",
        bold: "tahomabd.ttf",
        italic: "tahoma.ttf",
        bold_italic: "tahomabd.ttf",
    },
    FontChoice {
        name: "Georgia",
        regular: "georgia.ttf",
        bold: "georgiab.ttf",
        italic: "georgiai.ttf",
        bold_italic: "georgiaz.ttf",
    },
    FontChoice {
        name: "Comic Sans MS",
        regular: "comic.ttf",
        bold: "comicbd.ttf",
        italic: "comici.ttf",
        bold_italic: "comicz.ttf",
    },
    FontChoice {
        name: "Impact",
        regular: "impact.ttf",
        bold: "impact.ttf",
        italic: "impact.ttf",
        bold_italic: "impact.ttf",
    },
];

impl FontChoice {
    /// Файл начертания для семейства и стиля.
    pub fn file(&self, bold: bool, italic: bool) -> &'static str {
        match (bold, italic) {
            (true, true) => self.bold_italic,
            (true, false) => self.bold,
            (false, true) => self.italic,
            (false, false) => self.regular,
        }
    }
}

fn fonts_dir() -> std::path::PathBuf {
    std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

fn cache() -> &'static Mutex<HashMap<String, Option<Arc<FontVec>>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<FontVec>>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Загрузить шрифт по имени файла (с кэшем). `None`, если файла нет или он
/// не разбирается.
fn load_font(file: &str) -> Option<Arc<FontVec>> {
    let mut map = cache().lock().ok()?;
    if let Some(entry) = map.get(file) {
        return entry.clone();
    }
    let loaded = std::fs::read(fonts_dir().join(file))
        .ok()
        .and_then(|bytes| FontVec::try_from_vec(bytes).ok())
        .map(Arc::new);
    map.insert(file.to_owned(), loaded.clone());
    loaded
}

/// Ширина строки в пикселях для заданного шрифта (без переносов).
#[allow(dead_code)]
pub fn measure_line(
    family: usize,
    size: f32,
    bold: bool,
    italic: bool,
    line: &str,
) -> Option<f32> {
    let choice = FONTS.get(family).unwrap_or(&FONTS[0]);
    let font = load_font(choice.file(bold, italic))
        .or_else(|| load_font(FONTS[0].file(false, false)))?;
    let scaled = font.as_scaled(PxScale::from(size.max(1.0)));
    let mut x = 0.0f32;
    let mut prev = None;
    for ch in line.chars() {
        let c = if ch == '\t' { ' ' } else { ch };
        let id = scaled.glyph_id(c);
        if let Some(p) = prev {
            x += scaled.kern(p, id);
        }
        if ch == '\t' {
            x += scaled.h_advance(id) * 4.0;
        } else {
            x += scaled.h_advance(id);
        }
        prev = Some(id);
    }
    Some(x)
}

/// Нарисовать текст поверх `base` в `canvas`.
///
/// `pos` — левый верхний угол блока текста в координатах холста. Перед
/// отрисовкой холст восстанавливается из `base` (снимок до начала ввода).
/// Возвращает `false`, если не удалось загрузить ни один шрифт.
#[allow(clippy::too_many_arguments)]
pub fn render_text(
    canvas: &mut Canvas,
    base: &[u8],
    pos: (f32, f32),
    text: &str,
    family: usize,
    size: f32,
    bold: bool,
    italic: bool,
    color: Rgba,
    opacity: f32,
) -> bool {
    if base.len() == canvas.pixels.len() {
        canvas.pixels.copy_from_slice(base);
    }
    let choice = FONTS.get(family).unwrap_or(&FONTS[0]);
    let Some(font) = load_font(choice.file(bold, italic))
        .or_else(|| load_font(FONTS[0].file(false, false)))
    else {
        return false;
    };
    let size = size.clamp(4.0, 600.0);
    let scale = PxScale::from(size);
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent();
    let line_h = (scaled.height() + scaled.line_gap()).max(size * 1.12);
    let opacity = opacity.clamp(0.0, 1.0);

    for (line_idx, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let baseline = pos.1 + ascent + line_idx as f32 * line_h;
        let mut caret = pos.0;
        let mut prev = None;
        for ch in line.chars() {
            if ch == '\t' {
                let sp = scaled.glyph_id(' ');
                let step = scaled.h_advance(sp) * 4.0;
                caret += step;
                prev = Some(sp);
                continue;
            }
            let id = scaled.glyph_id(ch);
            if let Some(p) = prev {
                caret += scaled.kern(p, id);
            }
            let advance = scaled.h_advance(id);
            if opacity > 0.0 && !ch.is_control() && !ch.is_whitespace() {
                let glyph = id.with_scale_and_position(scale, point(caret, baseline));
                if let Some(outlined) = font.outline_glyph(glyph) {
                    let bounds = outlined.px_bounds();
                    let ox = bounds.min.x.round() as i32;
                    let oy = bounds.min.y.round() as i32;
                    outlined.draw(|gx, gy, coverage| {
                        let a = coverage.clamp(0.0, 1.0) * opacity;
                        let alpha = (a * 255.0).round().clamp(0.0, 255.0) as u32;
                        if alpha > 0 {
                            canvas.blend_at(ox + gx as i32, oy + gy as i32, color, alpha);
                        }
                    });
                }
            }
            caret += advance;
            prev = Some(id);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::WHITE;

    fn available() -> bool {
        load_font(FONTS[0].file(false, false)).is_some()
    }

    fn dark_pixels(c: &Canvas, x0: usize, y0: usize, x1: usize, y1: usize) -> usize {
        let mut n = 0;
        for y in y0..y1.min(c.height) {
            for x in x0..x1.min(c.width) {
                if c.pixel(x, y)[0] < 128 {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn render_text_draws_glyphs_on_canvas_and_restores_base() {
        if !available() {
            return;
        }
        let mut c = Canvas::new(240, 120, WHITE);
        let base = c.pixels.clone();
        let ok = render_text(
            &mut c,
            &base,
            (10.0, 10.0),
            "Hello",
            0,
            32.0,
            false,
            false,
            [0, 0, 0, 255],
            1.0,
        );
        assert!(ok);
        let painted = dark_pixels(&c, 0, 0, 240, 120);
        assert!(painted > 150, "текст почти не нарисован: {painted}");
        assert!(dark_pixels(&c, 0, 0, 240, 8) == 0);
        // Повторный вызов с тем же base не накапливает «жирность».
        let once = c.pixels.clone();
        render_text(
            &mut c,
            &base,
            (10.0, 10.0),
            "Hello",
            0,
            32.0,
            false,
            false,
            [0, 0, 0, 255],
            1.0,
        );
        assert_eq!(once, c.pixels);
        // Пустой текст возвращает исходный холст.
        render_text(
            &mut c,
            &base,
            (10.0, 10.0),
            "",
            0,
            32.0,
            false,
            false,
            [0, 0, 0, 255],
            1.0,
        );
        assert_eq!(base, c.pixels);
    }

    #[test]
    fn newline_moves_text_to_next_line_and_bold_differs() {
        if !available() {
            return;
        }
        let mut c = Canvas::new(200, 160, WHITE);
        let base = c.pixels.clone();
        render_text(
            &mut c,
            &base,
            (10.0, 10.0),
            "A\nA",
            0,
            30.0,
            false,
            false,
            [0, 0, 0, 255],
            1.0,
        );
        let first = dark_pixels(&c, 0, 0, 200, 40);
        let second = dark_pixels(&c, 0, 45, 200, 90);
        assert!(first > 15, "первая строка: {first}");
        assert!(second > 15, "вторая строка: {second}");

        let mut a = Canvas::new(200, 80, WHITE);
        let base_a = a.pixels.clone();
        render_text(
            &mut a,
            &base_a,
            (10.0, 10.0),
            "Bold",
            0,
            36.0,
            false,
            false,
            [0, 0, 0, 255],
            1.0,
        );
        let mut b = Canvas::new(200, 80, WHITE);
        let base_b = b.pixels.clone();
        render_text(
            &mut b,
            &base_b,
            (10.0, 10.0),
            "Bold",
            0,
            36.0,
            true,
            false,
            [0, 0, 0, 255],
            1.0,
        );
        assert!(
            dark_pixels(&b, 0, 0, 200, 80) > dark_pixels(&a, 0, 0, 200, 80),
            "полужирный должен давать больше закрашенных пикселей"
        );
        let w = measure_line(0, 36.0, false, false, "Bold").unwrap();
        assert!(w > 40.0 && w < 160.0, "ширина: {w}");
    }
}
