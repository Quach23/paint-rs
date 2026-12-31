//! Приложение «Paint RS»: состояние, интерфейс и обработка ввода.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    self, Align, Align2, CentralPanel, Color32, ColorImage, Context, CornerRadius, CursorIcon, Event,
    FontData, FontDefinitions, FontFamily, FontId, Frame, Key, Layout, Margin, Panel, PointerButton, Pos2,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2,
    ViewportCommand, pos2, vec2,
};
use image::{ExtendedColorType, ImageEncoder};

use crate::bmp::{self, BmpDepth};
use crate::canvas::{Canvas, PaintStroke, Rgba, WHITE, point_in_polygon};
use crate::clipboard;
use crate::printing;
use crate::text::{self, FONTS};

// ----------------------------------------------------------------------
// Константы оформления
// ----------------------------------------------------------------------

const APP_NAME: &str = "Paint RS";
const MIN_SIDE: u32 = 1;
const MAX_SIDE: u32 = 4096;
const MAX_UNDO_STEPS: usize = 40;
/// Предельный объём истории отмены. В историю пишутся только изменённые
/// области, поэтому обычные штрихи занимают килобайты, а не мегабайты.
const MAX_UNDO_BYTES: usize = 128 * 1024 * 1024;
const RECENT_MAX: usize = 8;
const MIN_ZOOM: f32 = 0.02;
const MAX_ZOOM: f32 = 32.0;
const ZOOM_STEPS: [f32; 22] = [
    0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0,
    16.0, 24.0, 32.0,
];

const C_BG: Color32 = Color32::from_rgb(0x1b, 0x1d, 0x21);
const C_BG_PANEL: Color32 = Color32::from_rgb(0x23, 0x26, 0x2c);
const C_WORKSPACE: Color32 = Color32::from_rgb(0x20, 0x23, 0x29);
const C_INPUT_BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x19);
const C_BTN: Color32 = Color32::from_rgb(0x2a, 0x2d, 0x34);
const C_HOVER: Color32 = Color32::from_rgb(0x36, 0x3a, 0x43);
const C_ACTIVE: Color32 = Color32::from_rgb(0x42, 0x47, 0x52);
const C_BORDER: Color32 = Color32::from_rgb(0x33, 0x37, 0x40);
const C_TILE: Color32 = Color32::from_rgb(0x24, 0x27, 0x2e);
const C_TILE_HOVER: Color32 = Color32::from_rgb(0x30, 0x34, 0x3d);
const C_ACCENT: Color32 = Color32::from_rgb(0x3b, 0x82, 0xf6);
const C_ACCENT_HOVER: Color32 = Color32::from_rgb(0x5b, 0x96, 0xfa);
const C_ACCENT_DOWN: Color32 = Color32::from_rgb(0x2b, 0x67, 0xd6);
/// Мягкая подложка для выбранных переключателей и активных карточек.
const C_ACCENT_SOFT: Color32 = Color32::from_rgb(0x22, 0x32, 0x52);
const C_TEXT: Color32 = Color32::from_rgb(0xea, 0xec, 0xf0);
const C_TEXT_DIM: Color32 = Color32::from_rgb(0xbc, 0xc1, 0xcb);
const C_MUTED: Color32 = Color32::from_rgb(0x8c, 0x93, 0xa1);
const C_OK: Color32 = Color32::from_rgb(0x6e, 0xd3, 0x8f);
const C_OK_SOFT: Color32 = Color32::from_rgb(0x1e, 0x33, 0x28);
const C_OK_BORDER: Color32 = Color32::from_rgb(0x2e, 0x5b, 0x42);
const C_DANGER: Color32 = Color32::from_rgb(0xf8, 0x71, 0x71);
const C_DANGER_SOFT: Color32 = Color32::from_rgb(0x46, 0x25, 0x28);

/// Палитра быстрого выбора (8 × 4).
const PALETTE: [Color32; 32] = [
    Color32::from_rgb(0x00, 0x00, 0x00),
    Color32::from_rgb(0x3f, 0x3f, 0x46),
    Color32::from_rgb(0x71, 0x71, 0x7a),
    Color32::from_rgb(0xa1, 0xa1, 0xaa),
    Color32::from_rgb(0xd4, 0xd4, 0xd8),
    Color32::from_rgb(0xe4, 0xe4, 0xe7),
    Color32::from_rgb(0xf4, 0xf4, 0xf5),
    Color32::from_rgb(0xff, 0xff, 0xff),
    Color32::from_rgb(0x7f, 0x1d, 0x1d),
    Color32::from_rgb(0xdc, 0x26, 0x26),
    Color32::from_rgb(0xf9, 0x73, 0x16),
    Color32::from_rgb(0xf5, 0x9e, 0x0b),
    Color32::from_rgb(0xea, 0xb3, 0x08),
    Color32::from_rgb(0x84, 0xcc, 0x16),
    Color32::from_rgb(0x22, 0xc5, 0x5e),
    Color32::from_rgb(0x10, 0xb9, 0x81),
    Color32::from_rgb(0x0d, 0x94, 0x88),
    Color32::from_rgb(0x06, 0xb6, 0xd4),
    Color32::from_rgb(0x0e, 0xa5, 0xe9),
    Color32::from_rgb(0x25, 0x63, 0xeb),
    Color32::from_rgb(0x4f, 0x46, 0xe5),
    Color32::from_rgb(0x7c, 0x3a, 0xed),
    Color32::from_rgb(0xa8, 0x55, 0xf7),
    Color32::from_rgb(0xd9, 0x46, 0xef),
    Color32::from_rgb(0xec, 0x48, 0x99),
    Color32::from_rgb(0xf4, 0x3f, 0x5e),
    Color32::from_rgb(0x92, 0x40, 0x0e),
    Color32::from_rgb(0xb4, 0x53, 0x09),
    Color32::from_rgb(0x78, 0x35, 0x0f),
    Color32::from_rgb(0x36, 0x53, 0x14),
    Color32::from_rgb(0x14, 0x53, 0x2d),
    Color32::from_rgb(0x1e, 0x3a, 0x8a),
];

// ----------------------------------------------------------------------
// Инструменты
// ----------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Select,
    Lasso,
    Pencil,
    Brush,
    Eraser,
    Spray,
    Text,
    Line,
    Curve,
    Rect,
    RoundedRect,
    Ellipse,
    Polygon,
    Fill,
    Picker,
}

impl Tool {
    const ALL: [Tool; 15] = [
        Tool::Select,
        Tool::Lasso,
        Tool::Pencil,
        Tool::Brush,
        Tool::Eraser,
        Tool::Spray,
        Tool::Text,
        Tool::Line,
        Tool::Curve,
        Tool::Rect,
        Tool::RoundedRect,
        Tool::Ellipse,
        Tool::Polygon,
        Tool::Fill,
        Tool::Picker,
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::Select => "Выделение",
            Tool::Lasso => "Лассо",
            Tool::Pencil => "Карандаш",
            Tool::Brush => "Кисть",
            Tool::Eraser => "Ластик",
            Tool::Spray => "Распылитель",
            Tool::Text => "Текст",
            Tool::Line => "Линия",
            Tool::Curve => "Кривая",
            Tool::Rect => "Прямоугольник",
            Tool::RoundedRect => "Скруглённый прямоугольник",
            Tool::Ellipse => "Эллипс",
            Tool::Polygon => "Многоугольник",
            Tool::Fill => "Заливка",
            Tool::Picker => "Пипетка",
        }
    }

    fn key(self) -> Key {
        match self {
            Tool::Select => Key::S,
            Tool::Lasso => Key::Q,
            Tool::Pencil => Key::P,
            Tool::Brush => Key::B,
            Tool::Eraser => Key::E,
            Tool::Spray => Key::A,
            Tool::Text => Key::T,
            Tool::Line => Key::L,
            Tool::Curve => Key::C,
            Tool::Rect => Key::R,
            Tool::RoundedRect => Key::U,
            Tool::Ellipse => Key::O,
            Tool::Polygon => Key::G,
            Tool::Fill => Key::F,
            Tool::Picker => Key::I,
        }
    }

    fn shortcut(self) -> &'static str {
        match self.key() {
            Key::S => "S",
            Key::Q => "Q",
            Key::P => "P",
            Key::B => "B",
            Key::E => "E",
            Key::A => "A",
            Key::T => "T",
            Key::L => "L",
            Key::C => "C",
            Key::R => "R",
            Key::U => "U",
            Key::O => "O",
            Key::G => "G",
            Key::F => "F",
            Key::I => "I",
            _ => "",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Tool::Select => {
                "ЛКМ — рамка выделения; перетаскивание внутри — переместить фрагмент (Shift — ровно по оси)."
            }
            Tool::Lasso => {
                "Обведите область от руки; перетаскивание внутри — переместить фрагмент."
            }
            Tool::Pencil => "ЛКМ — основной цвет, ПКМ — дополнительный. Линия 1 px без сглаживания.",
            Tool::Brush => "ЛКМ — основной цвет, ПКМ — дополнительный. Размер и непрозрачность — слева.",
            Tool::Eraser => "Стирает к белому фону; непрозрачность — степень стирания.",
            Tool::Spray => "Распыляет точки основным (ЛКМ) или дополнительным (ПКМ) цветом.",
            Tool::Text => {
                "Клик — поставить текст, ввести и нажать «Готово» или Ctrl+Enter. Esc — отмена."
            }
            Tool::Line => "Потяните мышь, чтобы провести отрезок (Shift — угол кратен 45°).",
            Tool::Curve => {
                "Протяните отрезок, затем изгибайте мышью; Enter или клик — готово, Esc — отмена."
            }
            Tool::Rect => "Потяните от угла к углу (Shift — квадрат). «Заливать фигуру» — сплошной или контур.",
            Tool::RoundedRect => "Потяните от угла к углу (Shift — квадрат). Радиус скругления — слева.",
            Tool::Ellipse => "Потяните мышь, чтобы вписать эллипс (Shift — круг).",
            Tool::Polygon => {
                "Клики — вершины; двойной клик или Enter — замкнуть. Backspace — убрать вершину."
            }
            Tool::Fill => "Клик заливает замкнутую область; «Допуск» помогает захватить сглаженные края.",
            Tool::Picker => "Клик по холсту берёт цвет в основной (ЛКМ) или дополнительный (ПКМ).",
        }
    }

    /// Использует ли инструмент параметр «Размер».
    fn uses_size(self) -> bool {
        matches!(
            self,
            Tool::Brush
                | Tool::Eraser
                | Tool::Line
                | Tool::Curve
                | Tool::Rect
                | Tool::RoundedRect
                | Tool::Ellipse
                | Tool::Polygon
                | Tool::Spray
        )
    }

    /// Использует ли инструмент параметр «Непрозрачность».
    fn uses_opacity(self) -> bool {
        !matches!(
            self,
            Tool::Fill | Tool::Picker | Tool::Select | Tool::Lasso | Tool::Text
        )
    }
}

#[inline]
fn to_rgba(c: Color32) -> Rgba {
    [c.r(), c.g(), c.b(), 255]
}

#[inline]
fn from_rgba(c: Rgba) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

#[inline]
fn luminance(c: Color32) -> f32 {
    0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32
}

// ----------------------------------------------------------------------
// Действия и вспомогательные структуры
// ----------------------------------------------------------------------

struct ShapeState {
    tool: Tool,
    start: (f32, f32),
    current: (f32, f32),
    color: Rgba,
    opacity: f32,
    width: f32,
    filled: bool,
    /// Радиус скругления углов (для `Tool::RoundedRect`).
    radius: f32,
    /// Пиксели холста до начала фигуры (для предпросмотра и отмены).
    base: Vec<u8>,
}

/// Запись истории «Отменить» / «Повторить».
///
/// Хранит не весь холст, а только то, что нужно восстановить: прямоугольную
/// область (штрих, фигура, заливка, перемещение выделения) либо холст целиком
/// (операции, меняющие размеры или всё изображение). Поэтому история занимает
/// единицы мегабайт вместо сотен.
enum HistoryEntry {
    Region {
        cw: usize,
        ch: usize,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
        pixels: Vec<u8>,
    },
    Full(Canvas),
}

impl HistoryEntry {
    fn bytes(&self) -> usize {
        match self {
            HistoryEntry::Region { pixels, .. } => pixels.len(),
            HistoryEntry::Full(c) => c.pixels.len(),
        }
    }
}

/// Применить запись истории к холсту и вернуть обратную запись
/// (состояние затронутой области до применения).
fn swap_canvas_with_history(canvas: &mut Canvas, entry: HistoryEntry) -> HistoryEntry {
    match entry {
        HistoryEntry::Region {
            cw,
            ch,
            x,
            y,
            w,
            h,
            pixels,
        } => {
            if canvas.width != cw || canvas.height != ch {
                // Не должно случаться: размеры холста меняются только вместе
                // с записью Full, которая лежит в истории ниже.
                return HistoryEntry::Region {
                    cw,
                    ch,
                    x,
                    y,
                    w,
                    h,
                    pixels,
                };
            }
            let stride = w * 4;
            let mut cur = vec![0u8; stride * h];
            for row in 0..h {
                let di = ((y + row) * cw + x) * 4;
                let rs = row * stride;
                cur[rs..rs + stride].copy_from_slice(&canvas.pixels[di..di + stride]);
                canvas.pixels[di..di + stride].copy_from_slice(&pixels[rs..rs + stride]);
            }
            HistoryEntry::Region {
                cw,
                ch,
                x,
                y,
                w,
                h,
                pixels: cur,
            }
        }
        HistoryEntry::Full(mut old) => {
            std::mem::swap(canvas, &mut old);
            HistoryEntry::Full(old)
        }
    }
}

/// Наименьший прямоугольник, в котором `b` отличается от `a` (оба — RGBA8
/// одного размера `w × h`). `None`, если массивы совпадают.
fn diff_bbox(a: &[u8], b: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, usize)> {
    if w == 0 || h == 0 || a.len() != w * h * 4 || b.len() != w * h * 4 {
        return None;
    }
    let row_bytes = w * 4;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0usize, 0usize);
    let mut any = false;
    for y in 0..h {
        let s = y * row_bytes;
        let ra = &a[s..s + row_bytes];
        let rb = &b[s..s + row_bytes];
        if ra == rb {
            continue;
        }
        let mut first = 0;
        while ra[first * 4..first * 4 + 4] == rb[first * 4..first * 4 + 4] {
            first += 1;
        }
        let mut last = w - 1;
        while ra[last * 4..last * 4 + 4] == rb[last * 4..last * 4 + 4] {
            last -= 1;
        }
        any = true;
        min_x = min_x.min(first);
        max_x = max_x.max(last);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    if any {
        Some((min_x, min_y, max_x - min_x + 1, max_y - min_y + 1))
    } else {
        None
    }
}

/// Ограничить конечную точку фигуры при зажатом Shift:
/// линия — угол кратен 45°, прямоугольник и эллипс — квадрат / круг.
fn constrain_shape(tool: Tool, start: (f32, f32), cur: (f32, f32), shift: bool) -> (f32, f32) {
    if !shift {
        return cur;
    }
    let (dx, dy) = (cur.0 - start.0, cur.1 - start.1);
    match tool {
        Tool::Line => {
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1e-6 {
                return cur;
            }
            let step = std::f32::consts::FRAC_PI_4;
            let ang = (dy.atan2(dx) / step).round() * step;
            let (sn, cs) = ang.sin_cos();
            if cs.abs() < 1e-4 {
                (start.0, start.1 + len * sn.signum())
            } else if sn.abs() < 1e-4 {
                (start.0 + len * cs.signum(), start.1)
            } else {
                (start.0 + len * cs, start.1 + len * sn)
            }
        }
        Tool::Rect | Tool::RoundedRect | Tool::Ellipse => {
            let side = dx.abs().max(dy.abs());
            (
                start.0 + side * if dx < 0.0 { -1.0 } else { 1.0 },
                start.1 + side * if dy < 0.0 { -1.0 } else { 1.0 },
            )
        }
        _ => cur,
    }
}

/// Прямоугольное выделение в пикселях холста: `[x0, x1) × [y0, y1)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct SelRect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl SelRect {
    /// Нормализованный прямоугольник по двум углам в координатах холста
    /// (углы обрезаются по границам холста).
    fn from_corners(a: (f32, f32), b: (f32, f32), w: usize, h: usize) -> Option<Self> {
        let wf = w as f32;
        let hf = h as f32;
        let x0 = a.0.min(b.0).floor().clamp(0.0, wf) as usize;
        let x1 = a.0.max(b.0).ceil().clamp(0.0, wf) as usize;
        let y0 = a.1.min(b.1).floor().clamp(0.0, hf) as usize;
        let y1 = a.1.max(b.1).ceil().clamp(0.0, hf) as usize;
        if x1 > x0 && y1 > y0 {
            Some(Self { x0, y0, x1, y1 })
        } else {
            None
        }
    }

    /// Пересечение прямоугольника (`x`, `y`, `w`, `h`) с холстом.
    fn intersect(x: i64, y: i64, w: i64, h: i64, cw: usize, ch: usize) -> Option<Self> {
        let x0 = x.max(0).min(cw as i64);
        let y0 = y.max(0).min(ch as i64);
        let x1 = (x + w).max(0).min(cw as i64);
        let y1 = (y + h).max(0).min(ch as i64);
        if x1 > x0 && y1 > y0 {
            Some(Self {
                x0: x0 as usize,
                y0: y0 as usize,
                x1: x1 as usize,
                y1: y1 as usize,
            })
        } else {
            None
        }
    }

    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 as f32 && x < self.x1 as f32 && y >= self.y0 as f32 && y < self.y1 as f32
    }
}

/// Произвольное выделение «Лассо»: рамка (`SelRect`) плюс маска пикселей
/// внутри неё (1 — пиксель выделен) и исходный контур для отрисовки.
#[derive(Clone)]
struct LassoSelection {
    /// Точки контура в координатах холста (замкнутая ломаная).
    points: Vec<(f32, f32)>,
    /// Маска `w × h` внутри рамки выделения.
    mask: Vec<u8>,
    w: usize,
    h: usize,
}

impl LassoSelection {
    fn contains(&self, sel: SelRect, x: f32, y: f32) -> bool {
        if !sel.contains(x, y) {
            return false;
        }
        let ix = (x.floor() as usize).saturating_sub(sel.x0);
        let iy = (y.floor() as usize).saturating_sub(sel.y0);
        if ix >= self.w || iy >= self.h {
            return false;
        }
        self.mask[iy * self.w + ix] != 0
    }
}

/// Растеризовать замкнутый контур лассо в маску и плотную рамку.
/// Возвращает `None`, если внутри контура нет ни одного пикселя холста.
fn rasterize_lasso(
    points: &[(f32, f32)],
    cw: usize,
    ch: usize,
) -> Option<(SelRect, LassoSelection)> {
    if points.len() < 3 || cw == 0 || ch == 0 {
        return None;
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) =
        (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &(x, y) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let bx0 = (min_x.floor().max(0.0) as usize).min(cw);
    let by0 = (min_y.floor().max(0.0) as usize).min(ch);
    let bx1 = (max_x.ceil().clamp(0.0, cw as f32) as usize).max(bx0);
    let by1 = (max_y.ceil().clamp(0.0, ch as f32) as usize).max(by0);
    if bx1 <= bx0 || by1 <= by0 {
        return None;
    }
    let (bw, bh) = (bx1 - bx0, by1 - by0);
    let mut mask = vec![0u8; bw * bh];
    let (mut tx0, mut ty0, mut tx1, mut ty1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for py in 0..bh {
        let cy = by0 as f32 + py as f32 + 0.5;
        for px in 0..bw {
            let cx = bx0 as f32 + px as f32 + 0.5;
            if point_in_polygon(cx, cy, points) {
                mask[py * bw + px] = 1;
                tx0 = tx0.min(px);
                ty0 = ty0.min(py);
                tx1 = tx1.max(px + 1);
                ty1 = ty1.max(py + 1);
            }
        }
    }
    if tx0 == usize::MAX {
        return None;
    }
    // Обрезать маску до плотной рамки.
    let (tw, th) = (tx1 - tx0, ty1 - ty0);
    let mut tight = vec![0u8; tw * th];
    for y in 0..th {
        let src = (ty0 + y) * bw + tx0;
        tight[y * tw..(y + 1) * tw].copy_from_slice(&mask[src..src + tw]);
    }
    let sel = SelRect {
        x0: bx0 + tx0,
        y0: by0 + ty0,
        x1: bx0 + tx1,
        y1: by0 + ty1,
    };
    Some((
        sel,
        LassoSelection {
            points: points.to_vec(),
            mask: tight,
            w: tw,
            h: th,
        },
    ))
}

/// Перемещение выделенного фрагмента.
struct MoveSelState {
    /// Холст до начала перемещения (запись для «Отменить»).
    orig: Vec<u8>,
    /// Холст с вырезанным фрагментом (на его месте белое).
    base: Vec<u8>,
    /// Сам фрагмент.
    clip: Canvas,
    /// Точка холста, где началось перетаскивание.
    start_pos: (f32, f32),
    /// Текущая позиция фрагмента (левый верхний угол).
    dest: (i64, i64),
    /// Позиция на момент начала перетаскивания.
    start_dest: (i64, i64),
}

/// Диалог «Изменить размер изображения».
#[derive(Clone, Copy)]
struct ResizeDialog {
    width: u32,
    height: u32,
    lock: bool,
    src_w: u32,
    src_h: u32,
}

/// Диалог «Размер холста» (без масштабирования, с якорем).
#[derive(Clone, Copy)]
struct CanvasSizeDialog {
    width: u32,
    height: u32,
    anchor_x: i8,
    anchor_y: i8,
    src_w: u32,
    src_h: u32,
}

/// Диалог «Повернуть на угол».
#[derive(Clone, Copy)]
struct RotateDialog {
    angle: f32,
}

/// Диалог сохранения BMP с выбором глубины цвета.
#[derive(Clone)]
struct BmpSaveDialog {
    path: PathBuf,
    depth: BmpDepth,
}

/// Распылитель (аэрозоль): состояние непрерывного действия.
struct SprayState {
    base: Vec<u8>,
    color: Rgba,
    opacity: f32,
    radius: f32,
    rng: u32,
    /// Дробный остаток числа точек, чтобы плотность не зависела от FPS.
    carry: f32,
    last: (f32, f32),
}

/// Кривая (квадратичная кривая Безье): потянуть отрезок, затем изогнуть.
struct CurveState {
    base: Vec<u8>,
    a: (f32, f32),
    b: (f32, f32),
    /// Точка, через которую проходит середина кривой.
    bend: (f32, f32),
    color: Rgba,
    opacity: f32,
    width: f32,
    /// 0 — тянем отрезок A→B; 1 — ждём второго нажатия; 2 — тянем изгиб.
    stage: u8,
    hover: (f32, f32),
}

impl CurveState {
    fn points(&self) -> Vec<(f32, f32)> {
        curve_points(self.a, self.b, self.bend)
    }
}

/// Точки квадратичной кривой Безье из A в B, проходящей через `bend`
/// в середине (t = 0.5).
fn curve_points(a: (f32, f32), b: (f32, f32), bend: (f32, f32)) -> Vec<(f32, f32)> {
    let cx = 2.0 * bend.0 - 0.5 * (a.0 + b.0);
    let cy = 2.0 * bend.1 - 0.5 * (a.1 + b.1);
    let approx_len = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
        + 2.0 * ((bend.0 - 0.5 * (a.0 + b.0)).powi(2) + (bend.1 - 0.5 * (a.1 + b.1)).powi(2)).sqrt();
    let segments = ((approx_len / 4.0).ceil() as usize).clamp(16, 96);
    let mut out = Vec::with_capacity(segments + 1);
    for i in 0..=segments {
        let t = i as f32 / segments as f32;
        let u = 1.0 - t;
        out.push((
            u * u * a.0 + 2.0 * u * t * cx + t * t * b.0,
            u * u * a.1 + 2.0 * u * t * cy + t * t * b.1,
        ));
    }
    out
}

fn preview_curve(canvas: &mut Canvas, st: &CurveState) {
    canvas.pixels.copy_from_slice(&st.base);
    let pts = st.points();
    if pts.len() >= 2 {
        canvas.draw_path(&pts, false, st.width, st.color, st.opacity);
    }
}

/// Многоугольник: последовательные клики задают вершины.
struct PolyState {
    base: Vec<u8>,
    points: Vec<(f32, f32)>,
    hover: (f32, f32),
    color: Rgba,
    opacity: f32,
    width: f32,
    filled: bool,
    /// Первый кадр после создания — клик создания не считается новым.
    fresh: bool,
}

fn preview_polygon(canvas: &mut Canvas, st: &PolyState) {
    canvas.pixels.copy_from_slice(&st.base);
    let mut poly = st.points.clone();
    if poly.is_empty() {
        return;
    }
    if st.fresh {
        // Только что поставленная вершина.
        canvas.draw_disc(
            poly[0].0,
            poly[0].1,
            (st.width * 0.5).max(1.0),
            st.color,
            st.opacity,
        );
        return;
    }
    poly.push(st.hover);
    if st.filled {
        if poly.len() >= 3 {
            canvas.fill_polygon(&poly, st.color, st.opacity);
        }
        canvas.draw_path(&poly, false, st.width.max(1.0), st.color, st.opacity);
    } else {
        canvas.draw_path(&poly, false, st.width, st.color, st.opacity);
    }
}

/// Редактируемый текст: предпросмотр рисуется поверх снимка `base`.
struct TextState {
    base: Vec<u8>,
    /// Левый верхний угол текста в координатах холста.
    pos: (f32, f32),
    text: String,
    family: usize,
    size: f32,
    bold: bool,
    italic: bool,
    color: Rgba,
    opacity: f32,
    dirty: bool,
    /// Поле ввода ещё не получило фокус: запрашивать его каждый кадр.
    focus: bool,
}

enum ActionKind {
    Pencil {
        base: Vec<u8>,
        last_px: (i64, i64),
        color: Rgba,
        opacity: f32,
    },
    Freehand {
        stroke: PaintStroke,
        last: (f32, f32),
    },
    Shape(ShapeState),
    Picker,
    /// Рамка выделения: от `anchor` к текущей позиции курсора.
    Select { anchor: (f32, f32) },
    /// Контур лассо: накопленные точки.
    Lasso { points: Vec<(f32, f32)> },
    /// Перетаскивание содержимого выделения.
    MoveSel(MoveSelState),
    Spray(SprayState),
    Curve(CurveState),
    Polygon(PolyState),
}

struct ActiveAction {
    /// Какой кнопкой мыши начато действие (`true` — левой).
    primary: bool,
    kind: ActionKind,
}

#[derive(Clone, Copy)]
struct NewDialog {
    width: u32,
    height: u32,
}

#[derive(Clone, Copy)]
enum ViewRequest {
    ZoomIn,
    ZoomOut,
    ActualSize,
    Fit,
}

#[derive(Clone, Copy, Default)]
struct PointerSnapshot {
    hover_pos: Option<Pos2>,
    latest_pos: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_double_click: bool,
    secondary_double_click: bool,
    primary_down: bool,
    secondary_down: bool,
    delta: Vec2,
    scroll: Vec2,
    ctrl: bool,
    shift: bool,
    middle_down: bool,
}

fn read_pointer(ctx: &Context) -> PointerSnapshot {
    ctx.input(|i| PointerSnapshot {
        hover_pos: i.pointer.hover_pos(),
        latest_pos: i.pointer.latest_pos(),
        primary_pressed: i.pointer.button_pressed(PointerButton::Primary),
        secondary_pressed: i.pointer.button_pressed(PointerButton::Secondary),
        primary_double_click: i.pointer.button_double_clicked(PointerButton::Primary),
        secondary_double_click: i.pointer.button_double_clicked(PointerButton::Secondary),
        primary_down: i.pointer.button_down(PointerButton::Primary),
        secondary_down: i.pointer.button_down(PointerButton::Secondary),
        delta: i.pointer.delta(),
        scroll: i.smooth_scroll_delta,
        ctrl: i.modifiers.ctrl || i.modifiers.command,
        shift: i.modifiers.shift,
        middle_down: i.pointer.button_down(PointerButton::Middle),
    })
}

// ----------------------------------------------------------------------
// Приложение
// ----------------------------------------------------------------------

pub struct PaintApp {
    canvas: Canvas,
    texture: Option<TextureHandle>,
    tex_nearest: bool,
    dirty_tex: bool,

    tool: Tool,
    primary: Color32,
    secondary: Color32,
    size: f32,
    opacity: f32,
    tolerance_pct: u32,
    filled: bool,

    zoom: f32,
    offset: Vec2,
    pending_fit: bool,
    view_request: Option<ViewRequest>,

    action: Option<ActiveAction>,
    panning: bool,
    space_down: bool,
    hover_pixel: Option<(usize, usize)>,

    selection: Option<SelRect>,
    /// Маска произвольного выделения (действует вместе с `selection`).
    lasso: Option<LassoSelection>,
    clipboard: Option<Canvas>,
    recent: Vec<PathBuf>,

    round_radius: f32,
    text_edit: Option<TextState>,
    text_family: usize,
    text_size: f32,
    text_bold: bool,
    text_italic: bool,
    /// Последний прямоугольник холста на экране (для позиционирования
    /// панели ввода текста).
    last_canvas_rect: Rect,

    undo: VecDeque<HistoryEntry>,
    redo: Vec<HistoryEntry>,
    undo_bytes: usize,

    path: Option<PathBuf>,
    modified: bool,
    title_cache: String,

    new_dialog: Option<NewDialog>,
    resize_dialog: Option<ResizeDialog>,
    canvas_size_dialog: Option<CanvasSizeDialog>,
    rotate_dialog: Option<RotateDialog>,
    bmp_save_dialog: Option<BmpSaveDialog>,
    error: Option<String>,
    confirm_exit: bool,
    force_close: bool,
    about_open: bool,
    toast: Option<(String, f64)>,
    pending_open: Option<PathBuf>,
}

impl PaintApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>) -> Self {
        setup_fonts(&cc.egui_ctx);
        setup_style(&cc.egui_ctx);

        let canvas = Canvas::new(1280, 800, WHITE);
        let image =
            ColorImage::from_rgba_unmultiplied([canvas.width, canvas.height], &canvas.pixels);
        let texture = Some(cc.egui_ctx.load_texture("canvas", image, TextureOptions::LINEAR));

        Self {
            canvas,
            texture,
            tex_nearest: false,
            dirty_tex: false,
            tool: Tool::Brush,
            primary: Color32::from_rgb(0x18, 0x18, 0x1c),
            secondary: Color32::WHITE,
            size: 8.0,
            opacity: 1.0,
            tolerance_pct: 12,
            filled: false,
            zoom: 1.0,
            offset: Vec2::ZERO,
            pending_fit: true,
            view_request: None,
            action: None,
            panning: false,
            space_down: false,
            hover_pixel: None,
            selection: None,
            lasso: None,
            clipboard: None,
            recent: load_recent(),
            round_radius: 14.0,
            text_edit: None,
            text_family: 0,
            text_size: 32.0,
            text_bold: false,
            text_italic: false,
            last_canvas_rect: Rect::NOTHING,
            undo: VecDeque::new(),
            redo: Vec::new(),
            undo_bytes: 0,
            path: None,
            modified: false,
            title_cache: String::new(),
            new_dialog: None,
            resize_dialog: None,
            canvas_size_dialog: None,
            rotate_dialog: None,
            bmp_save_dialog: None,
            error: None,
            confirm_exit: false,
            force_close: false,
            about_open: false,
            toast: None,
            pending_open: initial,
        }
    }

    // ------------------------------------------------------------------
    // Сервисные методы
    // ------------------------------------------------------------------

    fn modal_open(&self) -> bool {
        self.new_dialog.is_some()
            || self.resize_dialog.is_some()
            || self.canvas_size_dialog.is_some()
            || self.rotate_dialog.is_some()
            || self.bmp_save_dialog.is_some()
            || self.error.is_some()
            || self.confirm_exit
    }

    fn toast_now(&mut self, ctx: &Context, msg: impl Into<String>) {
        let t = ctx.input(|i| i.time);
        self.toast = Some((msg.into(), t));
    }

    fn tolerance(&self) -> u8 {
        ((self.tolerance_pct.min(100) as u16 * 255 + 50) / 100) as u8
    }

    fn clear_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.undo_bytes = 0;
    }

    /// Добавить запись в историю «Отменить», очистить «Повторить» и
    /// подрезать историю по лимитам.
    fn push_history(&mut self, entry: HistoryEntry) {
        self.undo_bytes += entry.bytes();
        self.undo.push_back(entry);
        self.drop_redo();
        while self.undo.len() > MAX_UNDO_STEPS
            || (self.undo_bytes > MAX_UNDO_BYTES && self.undo.len() > 1)
        {
            if let Some(old) = self.undo.pop_front() {
                self.undo_bytes = self.undo_bytes.saturating_sub(old.bytes());
            }
        }
        self.modified = true;
    }

    fn drop_redo(&mut self) {
        for e in self.redo.drain(..) {
            self.undo_bytes = self.undo_bytes.saturating_sub(e.bytes());
        }
    }

    /// Записать в историю изменение, сделанное поверх снимка `base`
    /// (холст тех же размеров). В историю попадает только область, которая
    /// реально изменилась, — обычно это небольшой прямоугольник вокруг штриха.
    fn push_undo(&mut self, base: Vec<u8>) {
        let (cw, ch) = (self.canvas.width, self.canvas.height);
        let Some((x, y, w, h)) = diff_bbox(&base, &self.canvas.pixels, cw, ch) else {
            return; // ничего не изменилось — нечего отменять
        };
        let mut pixels = Vec::with_capacity(w * h * 4);
        for row in y..y + h {
            let s = (row * cw + x) * 4;
            pixels.extend_from_slice(&base[s..s + w * 4]);
        }
        self.push_history(HistoryEntry::Region {
            cw,
            ch,
            x,
            y,
            w,
            h,
            pixels,
        });
    }

    /// Выполнить операцию над всем холстом как один шаг истории.
    fn replace_canvas(&mut self, f: impl FnOnce(&mut Canvas)) {
        if self.action.is_some() {
            return;
        }
        let before = self.canvas.clone();
        f(&mut self.canvas);
        if self.canvas.width != before.width || self.canvas.height != before.height {
            self.push_history(HistoryEntry::Full(before));
            self.selection = None;
            self.lasso = None;
            self.pending_fit = true;
        } else if diff_bbox(&before.pixels, &self.canvas.pixels, before.width, before.height)
            .is_some()
        {
            self.push_undo(before.pixels);
        }
        self.dirty_tex = true;
    }

    fn undo(&mut self) {
        if self.action.is_some() {
            return;
        }
        // Незавершённый ввод текста сначала фиксируется как шаг истории,
        // чтобы Ctrl+Z отменил именно его.
        if self.text_edit.is_some() {
            self.commit_text();
        }
        if let Some(prev) = self.undo.pop_back() {
            let (bw, bh) = (self.canvas.width, self.canvas.height);
            self.undo_bytes = self.undo_bytes.saturating_sub(prev.bytes());
            let cur = swap_canvas_with_history(&mut self.canvas, prev);
            self.undo_bytes += cur.bytes();
            self.redo.push(cur);
            self.modified = true;
            self.dirty_tex = true;
            self.after_history_change(bw != self.canvas.width || bh != self.canvas.height);
        }
    }

    fn redo(&mut self) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        if let Some(next) = self.redo.pop() {
            let (bw, bh) = (self.canvas.width, self.canvas.height);
            self.undo_bytes = self.undo_bytes.saturating_sub(next.bytes());
            let cur = swap_canvas_with_history(&mut self.canvas, next);
            self.undo_bytes += cur.bytes();
            self.undo.push_back(cur);
            self.modified = true;
            self.dirty_tex = true;
            self.after_history_change(bw != self.canvas.width || bh != self.canvas.height);
        }
    }

    /// После отмены/повтора: если изменились размеры холста — снять выделение
    /// и заново вписать холст в окно; иначе выделение не должно выходить за границы.
    fn after_history_change(&mut self, dims_changed: bool) {
        if dims_changed {
            self.selection = None;
            self.lasso = None;
            self.pending_fit = true;
        } else if let Some(s) = self.selection {
            if s.x1 > self.canvas.width || s.y1 > self.canvas.height {
                self.selection = None;
                self.lasso = None;
            }
        }
        if let Some(l) = &self.lasso {
            if let Some(s) = self.selection {
                if (l.w, l.h) != (s.x1 - s.x0, s.y1 - s.y0) {
                    self.lasso = None;
                }
            } else {
                self.lasso = None;
            }
        }
    }

    fn clear_canvas(&mut self) {
        self.replace_canvas(|c| c.fill(WHITE));
    }

    fn fill_all_with_primary(&mut self) {
        let col = to_rgba(self.primary);
        self.replace_canvas(|c| c.fill(col));
    }

    fn swap_colors(&mut self) {
        std::mem::swap(&mut self.primary, &mut self.secondary);
    }

    fn reset_colors(&mut self) {
        self.primary = Color32::from_rgb(0x18, 0x18, 0x1c);
        self.secondary = Color32::WHITE;
    }

    // ------------------------------------------------------------------
    // Выделение, буфер обмена, операции с изображением
    // ------------------------------------------------------------------

    // ------------------------------------------------------------------
    // Текст, незавершённые действия и лассо
    // ------------------------------------------------------------------

    /// Зафиксировать введённый текст как шаг истории.
    fn commit_text(&mut self) -> bool {
        let Some(st) = self.text_edit.take() else {
            return false;
        };
        self.text_family = st.family.min(FONTS.len() - 1);
        self.text_size = st.size;
        self.text_bold = st.bold;
        self.text_italic = st.italic;
        if st.base.len() != self.canvas.pixels.len() {
            self.dirty_tex = true;
            return false;
        }
        if st.text.trim().is_empty() {
            self.canvas.pixels.copy_from_slice(&st.base);
            self.dirty_tex = true;
            return false;
        }
        let _ = text::render_text(
            &mut self.canvas,
            &st.base,
            st.pos,
            &st.text,
            st.family,
            st.size,
            st.bold,
            st.italic,
            st.color,
            st.opacity,
        );
        self.push_undo(st.base);
        self.dirty_tex = true;
        true
    }

    fn cancel_text(&mut self) {
        if let Some(st) = self.text_edit.take() {
            if st.base.len() == self.canvas.pixels.len() {
                self.canvas.pixels.copy_from_slice(&st.base);
            }
            self.dirty_tex = true;
        }
    }

    /// Обновить предпросмотр текста на холсте, если он изменился.
    fn refresh_text_preview(&mut self) {
        let Some(st) = self.text_edit.as_mut() else {
            return;
        };
        if !st.dirty {
            return;
        }
        st.dirty = false;
        let ok = text::render_text(
            &mut self.canvas,
            &st.base,
            st.pos,
            &st.text,
            st.family,
            st.size,
            st.bold,
            st.italic,
            st.color,
            st.opacity,
        );
        if !ok {
            self.canvas.pixels.copy_from_slice(&st.base);
        }
        self.dirty_tex = true;
    }

    /// Завершить отложенные действия (кривая, многоугольник, распылитель),
    /// оставив нарисованное на холсте.
    fn finish_pending_action(&mut self) {
        let pending = matches!(
            self.action.as_ref().map(|a| &a.kind),
            Some(ActionKind::Curve(_)) | Some(ActionKind::Polygon(_)) | Some(ActionKind::Spray(_))
        );
        if !pending {
            return;
        }
        let Some(action) = self.action.take() else {
            return;
        };
        match action.kind {
            ActionKind::Curve(st) => {
                self.push_undo(st.base);
                self.dirty_tex = true;
            }
            ActionKind::Spray(st) => {
                self.push_undo(st.base);
            }
            ActionKind::Polygon(st) => self.commit_polygon(st, true),
            _ => {}
        }
    }

    /// Клавиши Enter / Esc / Backspace для отложенных действий (кривая,
    /// многоугольник). Вызывается до обработки остальных горячих клавиш,
    /// чтобы работать и при курсоре вне холста.
    fn handle_action_keys(&mut self, ctx: &Context) {
        if self.modal_open() {
            return;
        }
        let Some(action) = self.action.take() else {
            return;
        };
        let primary = action.primary;
        match action.kind {
            ActionKind::Curve(st) => {
                let esc = ctx.input(|i| i.key_pressed(Key::Escape));
                let enter = ctx.input(|i| i.key_pressed(Key::Enter));
                if esc {
                    self.canvas.pixels.copy_from_slice(&st.base);
                    self.dirty_tex = true;
                } else if enter {
                    preview_curve(&mut self.canvas, &st);
                    self.dirty_tex = true;
                    self.push_undo(st.base);
                } else {
                    self.action = Some(ActiveAction {
                        primary,
                        kind: ActionKind::Curve(st),
                    });
                }
            }
            ActionKind::Polygon(mut st) => {
                let esc = ctx.input(|i| i.key_pressed(Key::Escape));
                let enter = ctx.input(|i| i.key_pressed(Key::Enter));
                let backspace = ctx.input(|i| i.key_pressed(Key::Backspace));
                if esc {
                    self.canvas.pixels.copy_from_slice(&st.base);
                    self.dirty_tex = true;
                } else if enter {
                    self.commit_polygon(st, true);
                } else if backspace {
                    if st.points.len() > 1 {
                        st.points.pop();
                        preview_polygon(&mut self.canvas, &st);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Polygon(st),
                        });
                    } else {
                        self.commit_polygon(st, false);
                    }
                } else {
                    self.action = Some(ActiveAction {
                        primary,
                        kind: ActionKind::Polygon(st),
                    });
                }
            }
            other => {
                self.action = Some(ActiveAction {
                    primary,
                    kind: other,
                });
            }
        }
    }

    fn commit_polygon(&mut self, st: PolyState, keep: bool) {
        if st.base.len() == self.canvas.pixels.len() {
            self.canvas.pixels.copy_from_slice(&st.base);
        }
        self.dirty_tex = true;
        if keep && st.points.len() >= 3 {
            if st.filled {
                self.canvas.fill_polygon(&st.points, st.color, st.opacity);
            } else {
                self.canvas
                    .draw_path(&st.points, true, st.width, st.color, st.opacity);
            }
            self.push_undo(st.base);
        }
    }

    /// Находится ли точка холста внутри текущего выделения (с учётом маски).
    fn hover_inside_selection(&self, x: f32, y: f32) -> bool {
        let Some(sel) = self.selection else {
            return false;
        };
        match &self.lasso {
            Some(l) if (l.w, l.h) == (sel.x1 - sel.x0, sel.y1 - sel.y0) => l.contains(sel, x, y),
            _ => sel.contains(x, y),
        }
    }

    /// Вырезать фрагмент по рамке; для лассо пиксели вне маски прозрачны.
    fn masked_clip(&self, sel: SelRect) -> Canvas {
        let mut clip = self.canvas.cropped(sel.x0, sel.y0, sel.x1, sel.y1);
        if let Some(l) = &self.lasso {
            let (w, h) = (sel.x1 - sel.x0, sel.y1 - sel.y0);
            if (l.w, l.h) == (w, h) {
                for i in 0..w * h {
                    if l.mask[i] == 0 {
                        clip.pixels[i * 4..i * 4 + 4].copy_from_slice(&[0, 0, 0, 0]);
                    }
                }
            }
        }
        clip
    }

    /// Закрасить выделенные пиксели белым (с учётом маски лассо).
    fn erase_selection_pixels(
        lasso: Option<&LassoSelection>,
        sel: SelRect,
        cw: usize,
        pixels: &mut [u8],
    ) {
        if let Some(l) = lasso {
            let (w, h) = (sel.x1 - sel.x0, sel.y1 - sel.y0);
            if (l.w, l.h) == (w, h) {
                for py in 0..h {
                    for px in 0..w {
                        if l.mask[py * w + px] != 0 {
                            let i = ((sel.y0 + py) * cw + sel.x0 + px) * 4;
                            pixels[i..i + 4].copy_from_slice(&WHITE);
                        }
                    }
                }
                return;
            }
        }
        for y in sel.y0..sel.y1 {
            for x in sel.x0..sel.x1 {
                let i = (y * cw + x) * 4;
                pixels[i..i + 4].copy_from_slice(&WHITE);
            }
        }
    }

    // ------------------------------------------------------------------
    // Выделение, буфер обмена, операции с изображением
    // ------------------------------------------------------------------

    /// Переключить инструмент; при уходе с выделения рамка снимается,
    /// незавершённый текст и отложенные фигуры фиксируются.
    fn set_tool(&mut self, tool: Tool) {
        if self.tool == tool {
            return;
        }
        self.commit_text();
        self.finish_pending_action();
        if matches!(self.tool, Tool::Select | Tool::Lasso)
            && !matches!(tool, Tool::Select | Tool::Lasso)
        {
            self.selection = None;
            self.lasso = None;
        }
        self.tool = tool;
    }

    fn select_all(&mut self) {
        self.selection = Some(SelRect {
            x0: 0,
            y0: 0,
            x1: self.canvas.width,
            y1: self.canvas.height,
        });
        self.lasso = None;
        self.tool = Tool::Select;
    }

    fn copy_selection(&mut self, ctx: &Context) {
        let Some(sel) = self.selection else {
            return;
        };
        let clip = self.masked_clip(sel);
        let (w, h) = (clip.width, clip.height);
        let sys = clipboard::opaque_over_white(&clip);
        let sys_ok = clipboard::system_write_image(&sys);
        self.clipboard = Some(clip);
        if sys_ok {
            self.toast_now(ctx, format!("Скопировано в буфер обмена: {w} × {h}"));
        } else {
            self.toast_now(ctx, format!("Скопировано: {w} × {h} (системный буфер недоступен)"));
        }
    }

    fn cut_selection(&mut self, ctx: &Context) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        let Some(sel) = self.selection else {
            return;
        };
        let clip = self.masked_clip(sel);
        let (w, h) = (clip.width, clip.height);
        let base = self.canvas.pixels.clone();
        Self::erase_selection_pixels(
            self.lasso.as_ref(),
            sel,
            self.canvas.width,
            &mut self.canvas.pixels,
        );
        self.push_undo(base);
        let sys = clipboard::opaque_over_white(&clip);
        let _ = clipboard::system_write_image(&sys);
        self.clipboard = Some(clip);
        self.dirty_tex = true;
        self.toast_now(ctx, format!("Вырезано: {w} × {h}"));
    }

    fn delete_selection(&mut self, ctx: &Context) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        let Some(sel) = self.selection else {
            return;
        };
        let base = self.canvas.pixels.clone();
        Self::erase_selection_pixels(
            self.lasso.as_ref(),
            sel,
            self.canvas.width,
            &mut self.canvas.pixels,
        );
        self.push_undo(base);
        self.dirty_tex = true;
        self.toast_now(ctx, "Выделение очищено");
    }

    fn paste_clipboard(&mut self, ctx: &Context, fallback: Option<Canvas>) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        // Свежая картинка из системного буфера имеет приоритет; если это наш
        // же прямоугольный фрагмент — берём внутреннюю копию (с альфой лассо).
        // `fallback` — картинка, которую egui-winit уже прочитал из буфера
        // (событие PasteImage), на случай если прямое чтение Win32 не удалось.
        let internal = self.clipboard.clone();
        let clip = match clipboard::system_read_image().or(fallback) {
            Some(sys) => match &internal {
                Some(int)
                    if int.width == sys.width
                        && int.height == sys.height
                        && clipboard::opaque_over_white(int).pixels == sys.pixels =>
                {
                    Some(int.clone())
                }
                _ => Some(sys),
            },
            None => internal,
        };
        let Some(clip) = clip else {
            self.toast_now(ctx, "В буфере обмена нет изображения");
            return;
        };
        let (cw, ch) = (self.canvas.width, self.canvas.height);
        let (pw, ph) = (clip.width, clip.height);
        // Вставка в левый верхний угол текущего выделения, иначе — в центр холста.
        let (dx, dy) = match self.selection {
            Some(s) => (s.x0 as i64, s.y0 as i64),
            None => (
                ((cw as i64 - pw as i64) / 2).max(0),
                ((ch as i64 - ph as i64) / 2).max(0),
            ),
        };
        let base = self.canvas.pixels.clone();
        self.canvas.blit(&clip.pixels, pw, ph, dx, dy);
        self.push_undo(base);
        self.selection = SelRect::intersect(dx, dy, pw as i64, ph as i64, cw, ch);
        self.lasso = None;
        self.clipboard = Some(clip);
        self.tool = Tool::Select;
        self.dirty_tex = true;
        self.toast_now(ctx, format!("Вставлено: {pw} × {ph}"));
    }

    fn crop_to_selection(&mut self) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        let Some(sel) = self.selection else {
            return;
        };
        if sel.x0 == 0 && sel.y0 == 0 && sel.x1 == self.canvas.width && sel.y1 == self.canvas.height
        {
            return;
        }
        let mut cropped = self.canvas.cropped(sel.x0, sel.y0, sel.x1, sel.y1);
        if let Some(l) = &self.lasso {
            let (w, h) = (cropped.width, cropped.height);
            if (l.w, l.h) == (w, h) {
                for i in 0..w * h {
                    if l.mask[i] == 0 {
                        cropped.pixels[i * 4..i * 4 + 4].copy_from_slice(&WHITE);
                    }
                }
            }
        }
        self.replace_canvas(|c| *c = cropped);
        self.selection = None;
        self.lasso = None;
    }

    fn open_resize_dialog(&mut self) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        self.resize_dialog = Some(ResizeDialog {
            width: self.canvas.width as u32,
            height: self.canvas.height as u32,
            lock: true,
            src_w: self.canvas.width as u32,
            src_h: self.canvas.height as u32,
        });
    }

    fn open_canvas_size_dialog(&mut self) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        self.canvas_size_dialog = Some(CanvasSizeDialog {
            width: self.canvas.width as u32,
            height: self.canvas.height as u32,
            anchor_x: 0,
            anchor_y: 0,
            src_w: self.canvas.width as u32,
            src_h: self.canvas.height as u32,
        });
    }

    fn open_rotate_dialog(&mut self) {
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        self.rotate_dialog = Some(RotateDialog { angle: 45.0 });
    }

    fn print_document(&mut self, ctx: &Context) {
        self.finish_pending_action();
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        match printing::print_canvas(&self.canvas) {
            Ok(true) => self.toast_now(ctx, "Изображение отправлено на печать"),
            Ok(false) => {}
            Err(msg) => self.error = Some(msg),
        }
    }

    fn touch_recent(&mut self, path: &Path) {
        let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        self.recent.retain(|p| p != &abs);
        self.recent.insert(0, abs);
        self.recent.truncate(RECENT_MAX);
        save_recent(&self.recent);
    }

    // ------------------------------------------------------------------
    // Документ и файлы
    // ------------------------------------------------------------------

    fn new_document(&mut self, ctx: &Context, width: u32, height: u32) {
        self.cancel_text();
        let w = width.clamp(MIN_SIDE, MAX_SIDE) as usize;
        let h = height.clamp(MIN_SIDE, MAX_SIDE) as usize;
        self.canvas = Canvas::new(w, h, WHITE);
        self.clear_history();
        self.action = None;
        self.panning = false;
        self.selection = None;
        self.lasso = None;
        self.path = None;
        self.modified = false;
        self.pending_fit = true;
        self.dirty_tex = true;
        self.toast = None;
        ctx.request_repaint();
    }

    fn open_new_dialog(&mut self) {
        self.finish_pending_action();
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        self.new_dialog = Some(NewDialog {
            width: (self.canvas.width as u32).clamp(MIN_SIDE, MAX_SIDE),
            height: (self.canvas.height as u32).clamp(MIN_SIDE, MAX_SIDE),
        });
    }

    fn open_dialog(&mut self, ctx: &Context) {
        self.finish_pending_action();
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        let mut dialog = rfd::FileDialog::new()
            .set_title("Открыть изображение")
            .add_filter(
                "Изображения",
                &["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff", "ico"],
            )
            .add_filter("Все файлы", &["*"]);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_path(ctx, &path);
        }
    }

    fn open_path(&mut self, ctx: &Context, path: &Path) {
        match decode_image(path) {
            Ok(canvas) => {
                self.cancel_text();
                let w = canvas.width;
                let h = canvas.height;
                self.canvas = canvas;
                self.clear_history();
                self.action = None;
                self.panning = false;
                self.selection = None;
                self.lasso = None;
                self.path = Some(path.to_path_buf());
                self.modified = false;
                self.pending_fit = true;
                self.dirty_tex = true;
                self.touch_recent(path);
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "файл".into());
                self.toast_now(ctx, format!("Открыто: {name} ({w} × {h})"));
                ctx.request_repaint();
            }
            Err(msg) => self.error = Some(msg),
        }
    }

    fn save(&mut self, ctx: &Context) {
        self.commit_text();
        self.finish_pending_action();
        if let Some(path) = self.path.clone() {
            self.save_to(ctx, &path);
        } else {
            self.save_as_dialog(ctx);
        }
    }

    fn save_as_dialog(&mut self, ctx: &Context) {
        self.finish_pending_action();
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        let default_name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "рисунок.png".to_owned());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Сохранить как")
            .add_filter("PNG-изображение", &["png"])
            .add_filter("JPEG-изображение", &["jpg", "jpeg"])
            .add_filter("BMP-изображение", &["bmp"])
            .add_filter("GIF-изображение", &["gif"])
            .add_filter("TIFF-изображение", &["tif", "tiff"])
            .add_filter("Значок Windows (ICO)", &["ico"])
            .set_file_name(&default_name);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.save_file() {
            let path = if path.extension().is_none() {
                path.with_extension("png")
            } else {
                path
            };
            self.save_to(ctx, &path);
        }
    }

    /// «Сохранить BMP с глубиной цвета…»: выбрать файл и показать диалог
    /// выбора глубины (1 / 4 / 8 / 24 бита).
    fn open_bmp_depth_dialog(&mut self) {
        self.finish_pending_action();
        if self.action.is_some() {
            return;
        }
        self.commit_text();
        let default_name = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| format!("{}.bmp", s.to_string_lossy()))
            .unwrap_or_else(|| "рисунок.bmp".to_owned());
        let mut dialog = rfd::FileDialog::new()
            .set_title("Сохранить BMP с глубиной цвета")
            .add_filter("BMP-изображение", &["bmp"])
            .set_file_name(&default_name);
        if let Some(dir) = self.path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(path) = dialog.save_file() {
            let path = if path.extension().is_none() {
                path.with_extension("bmp")
            } else {
                path
            };
            self.bmp_save_dialog = Some(BmpSaveDialog {
                path,
                depth: BmpDepth::Palette256,
            });
        }
    }

    fn save_to(&mut self, ctx: &Context, path: &Path) {
        match self.write_image(path) {
            Ok(()) => {
                self.path = Some(path.to_path_buf());
                self.modified = false;
                self.touch_recent(path);
                let name = path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "файл".into());
                // Если это было сохранение перед выходом — закрываем окно.
                if self.force_close {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                } else {
                    self.toast_now(ctx, format!("Сохранено: {name}"));
                }
            }
            Err(msg) => self.error = Some(msg),
        }
    }

    fn write_image(&self, path: &Path) -> Result<(), String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        let bytes = encode_canvas(&self.canvas, &ext)?;
        std::fs::write(path, bytes)
            .map_err(|e| format!("Не удалось сохранить файл:\n{}\n\n{e}", path.display()))
    }

    fn request_exit(&mut self, ctx: &Context) {
        if self.modified {
            self.confirm_exit = true;
        } else {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }

    // ------------------------------------------------------------------
    // Масштаб и панорамирование
    // ------------------------------------------------------------------

    fn canvas_size(&self) -> Vec2 {
        vec2(self.canvas.width as f32, self.canvas.height as f32)
    }

    fn canvas_rect(&self, vp: Rect) -> Rect {
        Rect::from_center_size(vp.center() + self.offset, self.canvas_size() * self.zoom)
    }

    fn fit_to(&mut self, vp: Rect) {
        let pad = 40.0;
        let zw = ((vp.width() - pad).max(16.0)) / self.canvas.width as f32;
        let zh = ((vp.height() - pad).max(16.0)) / self.canvas.height as f32;
        self.zoom = zw.min(zh).clamp(MIN_ZOOM, 8.0);
        self.offset = Vec2::ZERO;
    }

    /// Изменить масштаб, оставив точку `anchor` (экранные координаты) на месте.
    fn zoom_about(&mut self, new_zoom: f32, anchor: Pos2, vp: Rect) {
        let new_zoom = new_zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let rect = self.canvas_rect(vp);
        let p = canvas_point(anchor, rect, self.zoom);
        self.zoom = new_zoom;
        self.offset = anchor
            - vp.center()
            + self.canvas_size() * (new_zoom * 0.5)
            - vec2(p.0, p.1) * new_zoom;
    }

    fn handle_view_request(&mut self, req: ViewRequest, vp: Rect) {
        match req {
            ViewRequest::Fit => self.fit_to(vp),
            ViewRequest::ActualSize => {
                self.zoom = 1.0;
                self.offset = Vec2::ZERO;
            }
            ViewRequest::ZoomIn => {
                if let Some(z) = zoom_step(self.zoom, 1) {
                    self.zoom_about(z, vp.center(), vp);
                }
            }
            ViewRequest::ZoomOut => {
                if let Some(z) = zoom_step(self.zoom, -1) {
                    self.zoom_about(z, vp.center(), vp);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Ввод на холсте
    // ------------------------------------------------------------------

    fn process_canvas_input(
        &mut self,
        ctx: &Context,
        canvas_rect: Rect,
        ptr: &PointerSnapshot,
        over_canvas_layer: bool,
    ) {
        if self.panning || !over_canvas_layer || self.space_down || self.modal_open() {
            return;
        }
        let w = self.canvas.width as f32;
        let h = self.canvas.height as f32;
        let zoom = self.zoom;
        // Действие создано в этом кадре: его первый кадр не должен
        // обрабатываться как «продолжение» (повторный клик и т.п.).
        let mut started = false;

        // --- Начало действия ---
        if self.action.is_none() {
            let primary_pressed = ptr.primary_pressed && !ptr.secondary_down;
            let secondary_pressed = ptr.secondary_pressed && !ptr.primary_down;
            if primary_pressed || secondary_pressed {
                let pos = ptr.hover_pos.unwrap_or(canvas_rect.min);
                let cp = canvas_point(pos, canvas_rect, zoom);
                let primary = primary_pressed;
                let color = to_rgba(if primary { self.primary } else { self.secondary });
                let inside = cp.0 >= 0.0 && cp.1 >= 0.0 && cp.0 < w && cp.1 < h;
                match self.tool {
                    Tool::Select | Tool::Lasso => {
                        if primary_pressed && self.hover_inside_selection(cp.0, cp.1) {
                            // Захватить фрагмент (прямоугольный или по маске лассо)
                            // и перетаскивать его.
                            let sel = self.selection.unwrap();
                            let orig = self.canvas.pixels.clone();
                            let clip = self.masked_clip(sel);
                            let mut base_canvas = self.canvas.clone();
                            match &self.lasso {
                                Some(l)
                                    if (l.w, l.h) == (sel.x1 - sel.x0, sel.y1 - sel.y0) =>
                                {
                                    for py in 0..l.h {
                                        for px in 0..l.w {
                                            if l.mask[py * l.w + px] != 0 {
                                                let i = ((sel.y0 + py) * self.canvas.width
                                                    + sel.x0
                                                    + px)
                                                    * 4;
                                                base_canvas.pixels[i..i + 4]
                                                    .copy_from_slice(&WHITE);
                                            }
                                        }
                                    }
                                }
                                _ => base_canvas.fill_region(sel.x0, sel.y0, sel.x1, sel.y1, WHITE),
                            }
                            self.selection = None;
                            self.lasso = None;
                            self.action = Some(ActiveAction {
                                primary: true,
                                kind: ActionKind::MoveSel(MoveSelState {
                                    orig,
                                    base: base_canvas.pixels,
                                    clip,
                                    start_pos: cp,
                                    dest: (sel.x0 as i64, sel.y0 as i64),
                                    start_dest: (sel.x0 as i64, sel.y0 as i64),
                                }),
                            });
                            started = true;
                        } else if primary_pressed {
                            // Новая рамка (или новый контур лассо).
                            self.selection = None;
                            self.lasso = None;
                            let kind = if self.tool == Tool::Lasso {
                                ActionKind::Lasso { points: vec![cp] }
                            } else {
                                ActionKind::Select { anchor: cp }
                            };
                            self.action = Some(ActiveAction { primary: true, kind });
                            started = true;
                        }
                    }
                    Tool::Picker => {
                        if inside {
                            let picked = from_rgba(
                                self.canvas
                                    .pixel(cp.0.floor() as usize, cp.1.floor() as usize),
                            );
                            if primary {
                                self.primary = picked;
                            } else {
                                self.secondary = picked;
                            }
                        }
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Picker,
                        });
                        started = true;
                    }
                    Tool::Fill => {
                        if inside {
                            let base = self.canvas.pixels.clone();
                            let tol = self.tolerance();
                            let sx = cp.0.floor() as i32;
                            let sy = cp.1.floor() as i32;
                            if self.canvas.flood_fill(sx, sy, color, tol) {
                                self.push_undo(base);
                                self.dirty_tex = true;
                            }
                        }
                    }
                    Tool::Pencil => {
                        let base = self.canvas.pixels.clone();
                        let px = (cp.0.floor() as i64, cp.1.floor() as i64);
                        self.canvas
                            .draw_line_1px(px.0, px.1, px.0, px.1, color, self.opacity);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Pencil {
                                base,
                                last_px: px,
                                color,
                                opacity: self.opacity,
                            },
                        });
                        started = true;
                    }
                    Tool::Brush | Tool::Eraser => {
                        let radius = (self.size * 0.5).max(0.5);
                        let col = if self.tool == Tool::Eraser { WHITE } else { color };
                        let stroke =
                            PaintStroke::new(&mut self.canvas, cp, radius, col, self.opacity);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Freehand {
                                stroke,
                                last: cp,
                            },
                        });
                        started = true;
                    }
                    Tool::Spray => {
                        // Небольшое облако даже на минимальном размере: иначе
                        // распылитель вырождается в отдельные точки.
                        let radius = (self.size * 0.5 + 8.0).max(1.0);
                        let t = ctx.input(|i| i.time);
                        let seed = ((t * 1000.0) as u64 as u32)
                            .wrapping_mul(2654435761)
                            .wrapping_add((cp.0.abs() as u32).rotate_left(13))
                            .wrapping_add(cp.1.abs() as u32)
                            | 1;
                        let mut st = SprayState {
                            base: self.canvas.pixels.clone(),
                            color,
                            opacity: self.opacity,
                            radius,
                            rng: seed,
                            carry: 0.0,
                            last: cp,
                        };
                        self.canvas
                            .spray(cp.0, cp.1, radius, 14, color, self.opacity, &mut st.rng);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Spray(st),
                        });
                        started = true;
                    }
                    Tool::Text => {
                        self.commit_text();
                        if inside {
                            let base = self.canvas.pixels.clone();
                            self.text_edit = Some(TextState {
                                base,
                                pos: cp,
                                text: String::new(),
                                family: self.text_family.min(FONTS.len() - 1),
                                size: self.text_size,
                                bold: self.text_bold,
                                italic: self.text_italic,
                                color,
                                opacity: 1.0,
                                dirty: true,
                                focus: true,
                            });
                            self.dirty_tex = true;
                        }
                    }
                    Tool::Line | Tool::Rect | Tool::RoundedRect | Tool::Ellipse => {
                        let st = ShapeState {
                            tool: self.tool,
                            start: cp,
                            current: cp,
                            color,
                            opacity: self.opacity,
                            width: self.size,
                            filled: self.filled,
                            radius: self.round_radius,
                            base: self.canvas.pixels.clone(),
                        };
                        preview_shape(&mut self.canvas, &st);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Shape(st),
                        });
                        started = true;
                    }
                    Tool::Curve => {
                        let st = CurveState {
                            base: self.canvas.pixels.clone(),
                            a: cp,
                            b: cp,
                            bend: cp,
                            color,
                            opacity: self.opacity,
                            width: self.size,
                            stage: 0,
                            hover: cp,
                        };
                        preview_curve(&mut self.canvas, &st);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Curve(st),
                        });
                        started = true;
                    }
                    Tool::Polygon => {
                        let st = PolyState {
                            base: self.canvas.pixels.clone(),
                            points: vec![cp],
                            hover: cp,
                            color,
                            opacity: self.opacity,
                            width: self.size,
                            filled: self.filled,
                            fresh: true,
                        };
                        preview_polygon(&mut self.canvas, &st);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Polygon(st),
                        });
                        started = true;
                    }
                }
            }
        }

        // --- Продолжение/завершение действия ---
        if let Some(action) = self.action.take() {
            let primary_btn = action.primary;
            let still_down = if primary_btn {
                ptr.primary_down
            } else {
                ptr.secondary_down
            };
            let pressed = if primary_btn {
                ptr.primary_pressed
            } else {
                ptr.secondary_pressed
            };
            let double = if primary_btn {
                ptr.primary_double_click
            } else {
                ptr.secondary_double_click
            };
            let cp_opt = ptr
                .latest_pos
                .map(|p| canvas_point(p, canvas_rect, zoom));
            let mut kept_kind: Option<ActionKind> = None;
            match action.kind {
                ActionKind::Picker => {
                    if let Some(cp) = cp_opt {
                        if cp.0 >= 0.0 && cp.1 >= 0.0 && cp.0 < w && cp.1 < h {
                            let c = from_rgba(
                                self.canvas
                                    .pixel(cp.0.floor() as usize, cp.1.floor() as usize),
                            );
                            if primary_btn {
                                self.primary = c;
                            } else {
                                self.secondary = c;
                            }
                        }
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::Picker);
                    }
                }
                ActionKind::Pencil {
                    base,
                    mut last_px,
                    color,
                    opacity,
                } => {
                    if let Some(cp) = cp_opt {
                        let cur = (cp.0.floor() as i64, cp.1.floor() as i64);
                        if cur != last_px {
                            self.canvas.draw_line_1px(
                                last_px.0, last_px.1, cur.0, cur.1, color, opacity,
                            );
                            last_px = cur;
                            self.dirty_tex = true;
                        }
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::Pencil {
                            base,
                            last_px,
                            color,
                            opacity,
                        });
                    } else {
                        self.push_undo(base);
                    }
                }
                ActionKind::Freehand { mut stroke, mut last } => {
                    if let Some(cp) = cp_opt {
                        if cp != last {
                            stroke.add_point(&mut self.canvas, cp);
                            last = cp;
                            self.dirty_tex = true;
                        }
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::Freehand { stroke, last });
                    } else {
                        let base = stroke.finish(&mut self.canvas, last);
                        self.push_undo(base);
                    }
                }
                ActionKind::Shape(mut st) => {
                    if let Some(cp) = cp_opt {
                        let eff = constrain_shape(st.tool, st.start, cp, ptr.shift);
                        if eff != st.current {
                            st.current = eff;
                            preview_shape(&mut self.canvas, &st);
                            self.dirty_tex = true;
                        }
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::Shape(st));
                    } else {
                        let base = std::mem::take(&mut st.base);
                        self.push_undo(base);
                    }
                }
                ActionKind::Select { anchor } => {
                    if let Some(cp) = cp_opt {
                        let r = SelRect::from_corners(
                            anchor,
                            cp,
                            self.canvas.width,
                            self.canvas.height,
                        );
                        self.selection = r;
                        self.lasso = None;
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::Select { anchor });
                    }
                }
                ActionKind::Lasso { mut points } => {
                    if let Some(cp) = cp_opt {
                        if !started {
                            let min_d = (1.2 / zoom.max(0.05)).max(0.5);
                            let far = points.last().is_none_or(|&(lx, ly)| {
                                (cp.0 - lx).powi(2) + (cp.1 - ly).powi(2) >= min_d * min_d
                            });
                            if far {
                                points.push(cp);
                            }
                        }
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::Lasso { points });
                    } else {
                        match rasterize_lasso(&points, self.canvas.width, self.canvas.height) {
                            Some((sel, lasso)) => {
                                self.selection = Some(sel);
                                self.lasso = Some(lasso);
                            }
                            None => {
                                self.selection = None;
                                self.lasso = None;
                            }
                        }
                    }
                }
                ActionKind::Spray(mut st) => {
                    if still_down {
                        let dt = ctx.input(|i| i.stable_dt).clamp(0.004, 0.05);
                        st.carry += dt * 900.0;
                        let n = st.carry.floor() as u32;
                        st.carry -= n as f32;
                        let cp = cp_opt.unwrap_or(st.last);
                        let (dx, dy) = (cp.0 - st.last.0, cp.1 - st.last.1);
                        let dist = (dx * dx + dy * dy).sqrt();
                        if dist > st.radius * 0.35 {
                            let steps =
                                (dist / (st.radius * 0.35)).ceil().clamp(1.0, 24.0) as u32;
                            let per = ((n.max(1) as f32) / steps as f32).ceil().max(1.0) as u32;
                            for s in 1..=steps {
                                let t = s as f32 / steps as f32;
                                let x = st.last.0 + dx * t;
                                let y = st.last.1 + dy * t;
                                self.canvas.spray(
                                    x, y, st.radius, per, st.color, st.opacity, &mut st.rng,
                                );
                            }
                            self.dirty_tex = true;
                        } else if n > 0 {
                            self.canvas.spray(
                                cp.0, cp.1, st.radius, n, st.color, st.opacity, &mut st.rng,
                            );
                            self.dirty_tex = true;
                        }
                        st.last = cp;
                        ctx.request_repaint();
                        kept_kind = Some(ActionKind::Spray(st));
                    } else {
                        let base = st.base;
                        self.push_undo(base);
                    }
                }
                ActionKind::Curve(mut st) => match st.stage {
                    0 => {
                        if let Some(cp) = cp_opt {
                            st.hover = cp;
                            if !started {
                                let eff = constrain_shape(Tool::Line, st.a, cp, ptr.shift);
                                if eff != st.b {
                                    st.b = eff;
                                    st.bend = ((st.a.0 + st.b.0) * 0.5, (st.a.1 + st.b.1) * 0.5);
                                    preview_curve(&mut self.canvas, &st);
                                    self.dirty_tex = true;
                                }
                            }
                        }
                        if still_down {
                            kept_kind = Some(ActionKind::Curve(st));
                        } else {
                            // Отрезок задан — ждём второго нажатия/протяжки.
                            st.stage = 1;
                            st.bend = ((st.a.0 + st.b.0) * 0.5, (st.a.1 + st.b.1) * 0.5);
                            preview_curve(&mut self.canvas, &st);
                            self.dirty_tex = true;
                            kept_kind = Some(ActionKind::Curve(st));
                        }
                    }
                    1 => {
                        if let Some(cp) = cp_opt {
                            st.hover = cp;
                        }
                        if pressed || (still_down && started) {
                            // Второе нажатие — тянем изгиб.
                            st.stage = 2;
                            st.bend = st.hover;
                            preview_curve(&mut self.canvas, &st);
                            self.dirty_tex = true;
                            kept_kind = Some(ActionKind::Curve(st));
                        } else {
                            if st.hover != st.bend {
                                st.bend = st.hover;
                                preview_curve(&mut self.canvas, &st);
                                self.dirty_tex = true;
                            }
                            kept_kind = Some(ActionKind::Curve(st));
                        }
                    }
                    _ => {
                        if let Some(cp) = cp_opt {
                            st.hover = cp;
                            if cp != st.bend {
                                st.bend = cp;
                                preview_curve(&mut self.canvas, &st);
                                self.dirty_tex = true;
                            }
                        }
                        if still_down {
                            kept_kind = Some(ActionKind::Curve(st));
                        } else {
                            preview_curve(&mut self.canvas, &st);
                            self.dirty_tex = true;
                            self.push_undo(st.base);
                        }
                    }
                },
                ActionKind::Polygon(mut st) => {
                    if started {
                        st.fresh = false;
                        if let Some(cp) = cp_opt {
                            st.hover = cp;
                        }
                        kept_kind = Some(ActionKind::Polygon(st));
                    } else {
                        if let Some(cp) = cp_opt {
                            st.hover = cp;
                        }
                        let snap = (10.0 / zoom.max(0.05)).clamp(3.0, 24.0);
                        let mut finish = false;
                        let near_first = cp_opt.is_some_and(|cp| {
                            st.points.len() >= 3
                                && (cp.0 - st.points[0].0).powi(2)
                                    + (cp.1 - st.points[0].1).powi(2)
                                    <= snap * snap
                        });
                        if double {
                            finish = true;
                        } else if pressed {
                            if near_first {
                                finish = true;
                            } else if let Some(cp) = cp_opt {
                                st.points.push(cp);
                                st.fresh = false;
                            }
                        }
                        if finish {
                            self.commit_polygon(st, true);
                        } else {
                            preview_polygon(&mut self.canvas, &st);
                            self.dirty_tex = true;
                            kept_kind = Some(ActionKind::Polygon(st));
                        }
                    }
                }
                ActionKind::MoveSel(mut st) => {
                    if let Some(cp) = cp_opt {
                        let mut dx = (cp.0 - st.start_pos.0).round() as i64;
                        let mut dy = (cp.1 - st.start_pos.1).round() as i64;
                        if ptr.shift {
                            if dx.abs() >= dy.abs() {
                                dy = 0;
                            } else {
                                dx = 0;
                            }
                        }
                        let dest = (st.start_dest.0 + dx, st.start_dest.1 + dy);
                        if dest != st.dest {
                            st.dest = dest;
                            self.canvas.pixels.copy_from_slice(&st.base);
                            self.canvas.blit(
                                &st.clip.pixels,
                                st.clip.width,
                                st.clip.height,
                                dest.0,
                                dest.1,
                            );
                            self.dirty_tex = true;
                        }
                    }
                    if still_down {
                        kept_kind = Some(ActionKind::MoveSel(st));
                    } else {
                        let (x, y) = st.dest;
                        let (cw, ch) = (self.canvas.width, self.canvas.height);
                        self.push_undo(st.orig);
                        self.selection = SelRect::intersect(
                            x,
                            y,
                            st.clip.width as i64,
                            st.clip.height as i64,
                            cw,
                            ch,
                        );
                        self.lasso = None;
                    }
                }
            }
            if let Some(kind) = kept_kind {
                self.action = Some(ActiveAction {
                    primary: primary_btn,
                    kind,
                });
            }
        }
    }

    // ------------------------------------------------------------------
    // Клавиатура и drag-and-drop
    // ------------------------------------------------------------------

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if self.action.is_some() || ctx.egui_wants_keyboard_input() || self.modal_open() {
            return;
        }
        // Ctrl-комбинации
        if shortcut(ctx, Key::Z, true, false) {
            self.undo();
        }
        if shortcut(ctx, Key::Y, true, false) || shortcut(ctx, Key::Z, true, true) {
            self.redo();
        }
        if shortcut(ctx, Key::N, true, false) {
            self.open_new_dialog();
        }
        if shortcut(ctx, Key::O, true, false) {
            self.open_dialog(ctx);
        }
        if shortcut(ctx, Key::P, true, false) {
            self.print_document(ctx);
        }
        if shortcut(ctx, Key::E, true, false) {
            self.open_canvas_size_dialog();
        }
        if shortcut(ctx, Key::S, true, true) {
            self.save_as_dialog(ctx);
        } else if shortcut(ctx, Key::S, true, false) {
            self.save(ctx);
        }
        if shortcut(ctx, Key::Num0, true, false) {
            self.view_request = Some(ViewRequest::ActualSize);
        }
        if shortcut(ctx, Key::Equals, true, false) || shortcut(ctx, Key::Plus, true, false) {
            self.view_request = Some(ViewRequest::ZoomIn);
        }
        if shortcut(ctx, Key::Minus, true, false) {
            self.view_request = Some(ViewRequest::ZoomOut);
        }
        // Одиночные клавиши (по физической клавише — работают и в русской раскладке)
        for tool in Tool::ALL {
            if key_plain(ctx, tool.key()) {
                self.set_tool(tool);
            }
        }
        if key_plain(ctx, Key::X) {
            self.swap_colors();
        }
        if key_plain(ctx, Key::OpenBracket) {
            let step = (self.size * 0.1).round().max(1.0);
            self.size = (self.size - step).max(1.0);
        }
        if key_plain(ctx, Key::CloseBracket) {
            let step = (self.size * 0.1).round().max(1.0);
            self.size = (self.size + step).min(200.0);
        }
        // Выделение и буфер обмена. egui-winit превращает Ctrl+C / X / V в
        // события Copy / Cut / Paste, поэтому слушаем и их, и «сырые» клавиши.
        let (ev_copy, ev_cut, ev_paste, ev_image) = clipboard_event(ctx);
        if shortcut(ctx, Key::A, true, false) {
            self.select_all();
        }
        if ev_copy || shortcut(ctx, Key::C, true, false) {
            self.copy_selection(ctx);
        }
        if ev_cut || shortcut(ctx, Key::X, true, false) {
            self.cut_selection(ctx);
        }
        if ev_paste || ev_image.is_some() || shortcut(ctx, Key::V, true, false) {
            self.paste_clipboard(ctx, ev_image);
        }
        if key_plain(ctx, Key::Delete) || key_plain(ctx, Key::Backspace) {
            self.delete_selection(ctx);
        }
        if key_plain(ctx, Key::Escape) && self.selection.is_some() {
            self.selection = None;
            self.lasso = None;
        }
    }

    fn handle_dropped_files(&mut self, ctx: &Context) {
        if self.modal_open() {
            return;
        }
        let dropped: Option<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .next_back()
                .map(|f| f.path().to_path_buf())
        });
        if let Some(path) = dropped {
            self.open_path(ctx, &path);
        }
    }

    // ------------------------------------------------------------------
    // Синхронизация текстуры и заголовка
    // ------------------------------------------------------------------

    fn sync_texture(&mut self, ctx: &Context) {
        let nearest = self.zoom >= 0.999;
        let options = if nearest {
            TextureOptions::NEAREST
        } else {
            TextureOptions::LINEAR
        };
        let need_upload =
            self.dirty_tex || self.texture.is_none() || nearest != self.tex_nearest;
        if !need_upload {
            return;
        }
        let size = [self.canvas.width, self.canvas.height];
        let image = ColorImage::from_rgba_unmultiplied(size, &self.canvas.pixels);
        match &mut self.texture {
            Some(tex) if tex.resolution() == size => tex.set(image, options),
            slot => *slot = Some(ctx.load_texture("canvas", image, options)),
        }
        self.tex_nearest = nearest;
        self.dirty_tex = false;
    }

    fn update_title(&mut self, ctx: &Context) {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Безымянный".to_owned());
        let star = if self.modified { "*" } else { "" };
        let title = format!("{name}{star} — {APP_NAME}");
        if title != self.title_cache {
            self.title_cache = title.clone();
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }

    // ------------------------------------------------------------------
    // Верхняя панель и меню
    // ------------------------------------------------------------------

    fn top_bar_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;

            ui.menu_button(RichText::new("Файл").size(13.5), |ui| {
                ui.set_min_width(240.0);
                if menu_item(ui, "Создать…", "Ctrl+N").clicked() {
                    self.open_new_dialog();
                    ui.close();
                }
                if menu_item(ui, "Открыть…", "Ctrl+O").clicked() {
                    self.open_dialog(ui.ctx());
                    ui.close();
                }
                let recent = self.recent.clone();
                if recent.is_empty() {
                    menu_item_enabled(ui, "Недавние файлы", "", false);
                } else {
                    let mut open_recent: Option<PathBuf> = None;
                    ui.menu_button("Недавние файлы", |ui| {
                        ui.set_min_width(260.0);
                        for path in &recent {
                            let name = path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.display().to_string());
                            if ui
                                .add(egui::Button::new(name))
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                open_recent = Some(path.clone());
                                ui.close();
                            }
                        }
                    });
                    if let Some(path) = open_recent {
                        self.open_path(ui.ctx(), &path);
                        ui.close();
                    }
                }
                ui.separator();
                if menu_item(ui, "Сохранить", "Ctrl+S").clicked() {
                    self.save(ui.ctx());
                    ui.close();
                }
                if menu_item(ui, "Сохранить как…", "Ctrl+Shift+S").clicked() {
                    self.save_as_dialog(ui.ctx());
                    ui.close();
                }
                if menu_item(ui, "Сохранить BMP с глубиной цвета…", "").clicked() {
                    self.open_bmp_depth_dialog();
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, "Печать…", "Ctrl+P").clicked() {
                    self.print_document(ui.ctx());
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, "Выход", "").clicked() {
                    self.request_exit(ui.ctx());
                    ui.close();
                }
            });

            ui.menu_button(RichText::new("Правка").size(13.5), |ui| {
                ui.set_min_width(230.0);
                let undo = menu_item_enabled(ui, "Отменить", "Ctrl+Z", !self.undo.is_empty());
                if undo.clicked() {
                    self.undo();
                    ui.close();
                }
                let redo = menu_item_enabled(ui, "Повторить", "Ctrl+Y", !self.redo.is_empty());
                if redo.clicked() {
                    self.redo();
                    ui.close();
                }
                ui.separator();
                let has_sel = self.selection.is_some();
                let can_edit = self.action.is_none();
                if menu_item_enabled(ui, "Вырезать", "Ctrl+X", has_sel && can_edit).clicked() {
                    self.cut_selection(ui.ctx());
                    ui.close();
                }
                if menu_item_enabled(ui, "Копировать", "Ctrl+C", has_sel).clicked() {
                    self.copy_selection(ui.ctx());
                    ui.close();
                }
                if menu_item_enabled(ui, "Вставить", "Ctrl+V", can_edit).clicked() {
                    self.paste_clipboard(ui.ctx(), None);
                    ui.close();
                }
                if menu_item_enabled(ui, "Очистить выделение", "Delete", has_sel && can_edit)
                    .clicked()
                {
                    self.delete_selection(ui.ctx());
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, "Выделить всё", "Ctrl+A").clicked() {
                    self.select_all();
                    ui.close();
                }
                if menu_item_enabled(ui, "Снять выделение", "Esc", has_sel).clicked() {
                    self.selection = None;
                    self.lasso = None;
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, "Очистить холст (белый)", "").clicked() {
                    self.clear_canvas();
                    ui.close();
                }
                if menu_item(ui, "Залить основным цветом", "").clicked() {
                    self.fill_all_with_primary();
                    ui.close();
                }
            });

            ui.menu_button(RichText::new("Изображение").size(13.5), |ui| {
                ui.set_min_width(270.0);
                let can = self.action.is_none();
                if menu_item_enabled(ui, "Отразить по горизонтали", "", can).clicked() {
                    self.replace_canvas(|c| c.flip_horizontal());
                    ui.close();
                }
                if menu_item_enabled(ui, "Отразить по вертикали", "", can).clicked() {
                    self.replace_canvas(|c| c.flip_vertical());
                    ui.close();
                }
                ui.separator();
                if menu_item_enabled(ui, "Повернуть на 90° по часовой", "", can).clicked() {
                    self.replace_canvas(|c| c.rotate_90_cw());
                    ui.close();
                }
                if menu_item_enabled(ui, "Повернуть на 90° против часовой", "", can).clicked() {
                    self.replace_canvas(|c| c.rotate_90_ccw());
                    ui.close();
                }
                if menu_item_enabled(ui, "Повернуть на угол…", "", can).clicked() {
                    self.open_rotate_dialog();
                    ui.close();
                }
                ui.separator();
                if menu_item_enabled(ui, "Инвертировать цвета", "", can).clicked() {
                    self.replace_canvas(|c| c.invert_colors());
                    ui.close();
                }
                if menu_item_enabled(ui, "Оттенки серого", "", can).clicked() {
                    self.replace_canvas(|c| c.grayscale());
                    ui.close();
                }
                ui.separator();
                if menu_item_enabled(ui, "Обрезать по выделению", "", self.selection.is_some() && can)
                    .clicked()
                {
                    self.crop_to_selection();
                    ui.close();
                }
                if menu_item_enabled(ui, "Изменить размер…", "", can).clicked() {
                    self.open_resize_dialog();
                    ui.close();
                }
                if menu_item_enabled(ui, "Размер холста…", "Ctrl+E", can).clicked() {
                    self.open_canvas_size_dialog();
                    ui.close();
                }
            });

            ui.menu_button(RichText::new("Вид").size(13.5), |ui| {
                ui.set_min_width(230.0);
                if menu_item(ui, "Приблизить", "Ctrl++").clicked() {
                    self.view_request = Some(ViewRequest::ZoomIn);
                    ui.close();
                }
                if menu_item(ui, "Отдалить", "Ctrl+−").clicked() {
                    self.view_request = Some(ViewRequest::ZoomOut);
                    ui.close();
                }
                if menu_item(ui, "Масштаб 100 %", "Ctrl+0").clicked() {
                    self.view_request = Some(ViewRequest::ActualSize);
                    ui.close();
                }
                if menu_item(ui, "По размеру окна", "").clicked() {
                    self.view_request = Some(ViewRequest::Fit);
                    ui.close();
                }
            });

            ui.menu_button(RichText::new("Справка").size(13.5), |ui| {
                ui.set_min_width(200.0);
                if menu_item(ui, "О программе и клавиши", "").clicked() {
                    self.about_open = true;
                    ui.close();
                }
            });

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(2.0);

            if bar_icon_button(
                ui,
                Icon::Undo,
                "Отменить",
                !self.undo.is_empty(),
                "Отменить последнее действие (Ctrl+Z)",
            ) {
                self.undo();
            }
            if bar_icon_button(
                ui,
                Icon::Redo,
                "Повторить",
                !self.redo.is_empty(),
                "Повторить отменённое действие (Ctrl+Y)",
            ) {
                self.redo();
            }
            if bar_icon_button(
                ui,
                Icon::Trash,
                "Очистить",
                true,
                "Залить холст белым цветом",
            ) {
                self.clear_canvas();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if bar_icon_button(
                    ui,
                    Icon::Fit,
                    "По размеру",
                    true,
                    "Вписать холст в окно",
                ) {
                    self.view_request = Some(ViewRequest::Fit);
                }
                ui.add_space(2.0);
                let zoom_pct = (self.zoom * 100.0).round().max(1.0) as i32;
                match zoom_group(ui, zoom_pct) {
                    Some(ZoomClick::Out) => self.view_request = Some(ViewRequest::ZoomOut),
                    Some(ZoomClick::Reset) => self.view_request = Some(ViewRequest::ActualSize),
                    Some(ZoomClick::In) => self.view_request = Some(ViewRequest::ZoomIn),
                    None => {}
                }
            });
        });
    }

    // ------------------------------------------------------------------
    // Левая панель
    // ------------------------------------------------------------------

    fn left_panel_ui(&mut self, ui: &mut Ui) {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                section_title(ui, "ИНСТРУМЕНТЫ");
                let gap = 3.0;
                let cell_w = ((ui.available_width() - gap * 2.0) / 3.0).floor().max(60.0);
                for chunk in Tool::ALL.chunks(3) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &tool in chunk {
                            let resp = tool_tile(
                                ui,
                                tool,
                                self.tool == tool,
                                vec2(cell_w, 53.0),
                            );
                            if resp.clicked() {
                                self.set_tool(tool);
                            }
                        }
                    });
                    ui.add_space(gap);
                }

                ui.add_space(3.0);
                section_title(ui, "ЦВЕТА");
                self.colors_ui(ui);

                ui.add_space(8.0);
                let tool_tag = format!("{}  ·  {}", self.tool.name(), self.tool.shortcut());
                section_title_right(ui, "ПАРАМЕТРЫ", &tool_tag);
                self.params_ui(ui);
                ui.add_space(6.0);
            });
    }

    fn colors_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            self.swatches_ui(ui);
            let w = ui.available_width().max(96.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                if mini_button(
                    ui,
                    Icon::Swap,
                    "Поменять",
                    w,
                    "Поменять основной и дополнительный цвета (X)",
                ) {
                    self.swap_colors();
                }
                if mini_button(
                    ui,
                    Icon::Reset,
                    "Сброс",
                    w,
                    "Вернуть чёрный основной и белый дополнительный",
                ) {
                    self.reset_colors();
                }
            });
        });

        ui.add_space(6.0);
        self.palette_ui(ui);
    }

    fn swatches_ui(&mut self, ui: &mut Ui) {
        let (area_rect, _) = ui.allocate_exact_size(vec2(78.0, 54.0), Sense::hover());
        let sec_rect = Rect::from_min_size(area_rect.min + vec2(36.0, 16.0), vec2(40.0, 38.0));
        let pri_rect = Rect::from_min_size(area_rect.min + vec2(2.0, 2.0), vec2(40.0, 38.0));

        let pri_resp = ui.interact(pri_rect, ui.scope_id().with("primary_swatch"), Sense::click());
        let sec_resp = ui.interact(sec_rect, ui.scope_id().with("secondary_swatch"), Sense::click());

        {
            let p = ui.painter();
            draw_swatch(p, sec_rect, self.secondary, sec_resp.hovered());
            draw_swatch(p, pri_rect, self.primary, pri_resp.hovered());
        }

        let pri_resp = pri_resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!(
            "Основной цвет: #{:02X}{:02X}{:02X}\nЛКМ по холсту рисует этим цветом.\nНажмите, чтобы открыть палитру",
            self.primary.r(),
            self.primary.g(),
            self.primary.b()
        ));
        let sec_resp = sec_resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!(
            "Дополнительный цвет: #{:02X}{:02X}{:02X}\nПКМ по холсту рисует этим цветом.\nНажмите, чтобы открыть палитру",
            self.secondary.r(),
            self.secondary.g(),
            self.secondary.b()
        ));

        egui::Popup::from_toggle_button_response(&pri_resp).show(|ui| {
            ui.set_min_width(224.0);
            egui::color_picker::color_picker_color32(
                ui,
                &mut self.primary,
                egui::color_picker::Alpha::Opaque,
            );
            self.primary = self.primary.to_opaque();
        });
        egui::Popup::from_toggle_button_response(&sec_resp).show(|ui| {
            ui.set_min_width(224.0);
            egui::color_picker::color_picker_color32(
                ui,
                &mut self.secondary,
                egui::color_picker::Alpha::Opaque,
            );
            self.secondary = self.secondary.to_opaque();
        });
    }

    fn palette_ui(&mut self, ui: &mut Ui) {
        let gap = 4.0;
        let avail = ui.available_width();
        let cell = (((avail - gap * 7.0) / 8.0).floor()).clamp(16.0, 26.0);
        let pad = (((avail - (cell * 8.0 + gap * 7.0)) / 2.0) - gap).max(0.0);
        for row in 0..4 {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..8 {
                    let color = PALETTE[row * 8 + col];
                    let (rect, resp) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                    {
                        let p = ui.painter();
                        p.rect_filled(rect, CornerRadius::same(6), color);
                        let is_pri = color == self.primary;
                        let is_sec = color == self.secondary;
                        if is_pri {
                            let dot = contrast_on(color, 200);
                            p.circle_filled(rect.center(), (cell * 0.17).max(2.5), dot);
                        }
                        if is_sec {
                            let dot = contrast_on(color, 220);
                            let c = rect.right_bottom() - vec2(7.0, 7.0);
                            p.add(Shape::convex_polygon(
                                vec![c + vec2(0.0, 4.5), c + vec2(-4.5, -2.5), c + vec2(4.5, -2.5)],
                                dot,
                                Stroke::NONE,
                            ));
                        }
                        let (stroke_w, stroke_c) = if resp.hovered() {
                            (2.0, Color32::WHITE)
                        } else if is_pri {
                            (1.5, Color32::from_white_alpha(120))
                        } else {
                            (1.0, Color32::from_white_alpha(30))
                        };
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(6),
                            Stroke::new(stroke_w, stroke_c),
                            StrokeKind::Inside,
                        );
                    }
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    if resp.clicked() {
                        self.primary = color;
                    }
                    if resp.secondary_clicked() {
                        self.secondary = color;
                    }
                    resp.on_hover_text(format!(
                        "#{:02X}{:02X}{:02X}\nЛКМ — основной, ПКМ — дополнительный",
                        color.r(),
                        color.g(),
                        color.b()
                    ));
                }
            });
            if row < 3 {
                ui.add_space(gap);
            }
        }
    }

    fn params_ui(&mut self, ui: &mut Ui) {
        let tool = self.tool;
        let mut any = false;
        let width = ui.available_width();

        if tool.uses_size() {
            any = true;
            let label = match tool {
                Tool::Eraser => "Размер ластика",
                Tool::Spray => "Радиус факела",
                Tool::Line | Tool::Curve => "Толщина линии",
                Tool::Rect | Tool::RoundedRect | Tool::Ellipse | Tool::Polygon => {
                    "Толщина контура"
                }
                _ => "Размер кисти",
            };
            param_slider(ui, "param_size", label, &mut self.size, 1.0, 200.0, 1.0, " px", 0);
            ui.add_space(4.0);
        }

        if tool.uses_opacity() {
            any = true;
            let mut pct = (self.opacity * 100.0).round().clamp(1.0, 100.0);
            if param_slider(
                ui,
                "param_opacity",
                "Непрозрачность",
                &mut pct,
                1.0,
                100.0,
                1.0,
                " %",
                0,
            ) {
                self.opacity = pct / 100.0;
            }
            ui.add_space(4.0);
        }

        if tool == Tool::Fill {
            any = true;
            let mut tol = self.tolerance_pct.min(100) as f32;
            if param_slider(
                ui,
                "param_tolerance",
                "Допуск цвета",
                &mut tol,
                0.0,
                100.0,
                1.0,
                " %",
                0,
            ) {
                self.tolerance_pct = tol.round().clamp(0.0, 100.0) as u32;
            }
            ui.add_space(4.0);
            hint_text(
                ui,
                "Чем выше допуск, тем больше близких оттенков захватит заливка — удобно для сглаженных краёв.",
            );
        }

        if tool == Tool::RoundedRect {
            any = true;
            param_slider(
                ui,
                "param_radius",
                "Радиус скругления",
                &mut self.round_radius,
                0.0,
                200.0,
                1.0,
                " px",
                0,
            );
            ui.add_space(4.0);
        }

        if matches!(
            tool,
            Tool::Rect | Tool::RoundedRect | Tool::Ellipse | Tool::Polygon
        ) {
            any = true;
            toggle_chip(ui, "toggle_filled", "Заливать фигуру", &mut self.filled, width);
            ui.add_space(2.0);
        }

        if tool == Tool::Text {
            any = true;
            let cur = FONTS
                .get(self.text_family)
                .map(|f| f.name)
                .unwrap_or(FONTS[0].name);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("Шрифт").size(12.5).color(C_TEXT_DIM));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("text_tool_family")
                        .width(width - 52.0)
                        .selected_text(RichText::new(cur).size(12.5))
                        .show_ui(ui, |ui| {
                            for (i, f) in FONTS.iter().enumerate() {
                                ui.selectable_value(&mut self.text_family, i, f.name);
                            }
                        });
                });
            });
            ui.add_space(4.0);
            param_slider(
                ui,
                "param_text_size",
                "Размер шрифта",
                &mut self.text_size,
                6.0,
                400.0,
                1.0,
                " px",
                0,
            );
            ui.add_space(4.0);
            let half = ((width - 6.0) / 2.0).max(60.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                toggle_chip(ui, "toggle_bold", "Полужирный", &mut self.text_bold, half);
                toggle_chip(ui, "toggle_italic", "Курсив", &mut self.text_italic, half);
            });
            ui.add_space(5.0);
            hint_text(ui, "Кликните по холсту и введите текст.");
        }

        if matches!(tool, Tool::Select | Tool::Lasso) {
            any = true;
            let idle = self.action.is_none();
            let has_sel = self.selection.is_some();
            if panel_button(ui, "Выделить всё", width, idle, "Выделить весь холст (Ctrl+A)") {
                self.select_all();
            }
            ui.add_space(4.0);
            if panel_button(
                ui,
                "Снять выделение",
                width,
                idle && has_sel,
                "Снять выделение (Esc)",
            ) {
                self.selection = None;
                self.lasso = None;
            }
            ui.add_space(4.0);
            if panel_button(
                ui,
                "Обрезать по выделению",
                width,
                idle && has_sel,
                "Оставить на холсте только выделенную область",
            ) {
                self.crop_to_selection();
            }
            ui.add_space(6.0);
            hint_text(
                ui,
                if tool == Tool::Lasso {
                    "Обведите область от руки, затем перетаскивайте фрагмент внутри выделения. Shift — строго по горизонтали или вертикали."
                } else {
                    "Потяните рамку, затем перетаскивайте фрагмент внутри неё. Shift — строго по горизонтали или вертикали."
                },
            );
        }

        if !any {
            hint_text(ui, "У этого инструмента нет дополнительных параметров.");
        }
    }

    // ------------------------------------------------------------------
    // Нижняя строка состояния
    // ------------------------------------------------------------------

    fn status_bar_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut shown_toast = false;
            if let Some((msg, t0)) = self.toast.clone() {
                if now - t0 < 4.0 {
                    Frame::NONE
                        .fill(C_OK_SOFT)
                        .stroke(Stroke::new(1.0, C_OK_BORDER))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (r, _) =
                                ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                            paint_icon(ui.painter(), Icon::Check, r, C_OK);
                            ui.label(
                                RichText::new(msg).size(12.0).color(C_OK),
                            );
                        });
                    shown_toast = true;
                } else {
                    self.toast = None;
                }
            }
            if !shown_toast {
                ui.label(
                    RichText::new(self.tool.name())
                        .size(12.5)
                        .strong()
                        .color(C_TEXT),
                );
                ui.label(RichText::new("—").size(12.5).color(C_MUTED));
                ui.add(
                    egui::Label::new(
                        RichText::new(self.tool.hint()).size(12.5).color(C_TEXT_DIM),
                    )
                    .truncate(),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(
                    RichText::new(format!("{} %", (self.zoom * 100.0).round().max(1.0) as i32))
                        .size(12.5)
                        .color(C_TEXT),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("{} × {} px", self.canvas.width, self.canvas.height))
                        .size(12.5)
                        .color(C_TEXT_DIM),
                );
                ui.separator();
                let (hx, hy) = self.hover_pixel.unzip();
                // В right_to_left первый элемент оказывается правее.
                stat_coord(ui, "Y", hy);
                stat_coord(ui, "X", hx);
            });
        });
    }

    // ------------------------------------------------------------------
    // Рабочая область (холст)
    // ------------------------------------------------------------------

    fn central_ui(&mut self, ui: &mut Ui, ctx: &Context) {
        let vp = ui.available_rect_before_wrap();
        let _ = ui.allocate_rect(vp, Sense::hover());
        if vp.width() <= 2.0 || vp.height() <= 2.0 {
            return;
        }
        let layer_id = ui.layer_id();

        if self.pending_fit {
            self.fit_to(vp);
            self.pending_fit = false;
        }
        if let Some(req) = self.view_request.take() {
            self.handle_view_request(req, vp);
        }

        let modal_open = self.modal_open();
        let ptr = read_pointer(ctx);
        let wanted_keyboard = ctx.egui_wants_keyboard_input();
        let space_held = ctx.input(|i| i.key_down(Key::Space)) && !wanted_keyboard;
        self.space_down = space_held && !modal_open;

        // Указатель именно над холстом, а не над всплывающим окном/попапом.
        let own_layer_at = |p: Pos2| -> bool {
            ctx.layer_id_at(p).is_none_or(|l| l == layer_id)
        };
        let over_vp = ptr
            .hover_pos
            .is_some_and(|p| vp.contains(p) && own_layer_at(p));

        // Колесо мыши: Ctrl — масштаб к курсору, иначе — прокрутка.
        if over_vp && !modal_open {
            if ptr.ctrl {
                if ptr.scroll.y.abs() > 0.5 {
                    let dir = if ptr.scroll.y > 0.0 { 1 } else { -1 };
                    if let Some(nz) = zoom_step(self.zoom, dir) {
                        self.zoom_about(nz, ptr.hover_pos.unwrap(), vp);
                    }
                }
            } else if ptr.scroll != Vec2::ZERO {
                if ptr.shift {
                    self.offset.x += ptr.scroll.y;
                } else {
                    self.offset.x += ptr.scroll.x;
                    self.offset.y += ptr.scroll.y;
                }
            }
        }

        // Панорамирование средней кнопкой мыши.
        if over_vp && !modal_open && ptr.middle_down && ptr.delta != Vec2::ZERO {
            self.offset += ptr.delta;
        }

        // Панорамирование: пробел + ЛКМ.
        if !modal_open && self.space_down && ptr.primary_pressed && over_vp && self.action.is_none()
        {
            self.panning = true;
        }
        if self.panning {
            if ptr.primary_down && !modal_open && self.space_down {
                self.offset += ptr.delta;
            } else {
                self.panning = false;
            }
        }

        let canvas_rect = self.canvas_rect(vp);
        self.last_canvas_rect = canvas_rect;

        // Координаты пикселя под курсором для строки состояния.
        self.hover_pixel = None;
        if let Some(p) = ptr.hover_pos {
            if vp.contains(p) && own_layer_at(p) {
                let cp = canvas_point(p, canvas_rect, self.zoom);
                if cp.0 >= 0.0 && cp.1 >= 0.0 {
                    let (ix, iy) = (cp.0.floor() as usize, cp.1.floor() as usize);
                    if ix < self.canvas.width && iy < self.canvas.height {
                        self.hover_pixel = Some((ix, iy));
                    }
                }
            }
        }

        if !modal_open {
            let over_canvas_layer = ptr
                .hover_pos
                .is_some_and(|p| vp.contains(p) && own_layer_at(p));
            self.process_canvas_input(ctx, canvas_rect, &ptr, over_canvas_layer);
        }

        // ----- Отрисовка -----
        let painter = ui.painter_at(vp);

        // Мягкая многослойная тень и тонкая тёмная окантовка под холст.
        let shadow_far = canvas_rect.translate(vec2(0.0, 12.0)).expand(12.0);
        painter.rect_filled(shadow_far, CornerRadius::same(10), Color32::from_black_alpha(22));
        let shadow_mid = canvas_rect.translate(vec2(0.0, 6.0)).expand(5.0);
        painter.rect_filled(shadow_mid, CornerRadius::same(5), Color32::from_black_alpha(40));
        painter.rect_filled(
            canvas_rect.expand(1.0),
            CornerRadius::same(1),
            Color32::from_black_alpha(110),
        );

        if let Some(tex) = &self.texture {
            painter.image(
                tex.id(),
                canvas_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(canvas_rect, CornerRadius::same(0), Color32::WHITE);
        }
        painter.rect_stroke(
            canvas_rect,
            CornerRadius::same(0),
            Stroke::new(1.0, Color32::from_white_alpha(46)),
            StrokeKind::Outside,
        );

        // Выделение поверх холста: прямоугольная рамка или контур лассо.
        let lasso_outline = self
            .lasso
            .as_ref()
            .filter(|_| self.selection.is_some())
            .map(|l| l.points.clone());
        if let Some(points) = lasso_outline {
            if points.len() >= 3 {
                let pts: Vec<Pos2> = points
                    .iter()
                    .map(|&(x, y)| canvas_rect.min + vec2(x * self.zoom, y * self.zoom))
                    .collect();
                painter.add(Shape::closed_line(
                    pts.clone(),
                    Stroke::new(3.0, Color32::from_black_alpha(150)),
                ));
                painter.add(Shape::closed_line(pts, Stroke::new(1.0, Color32::WHITE)));
            }
        } else {
            let sel_box = if let Some(s) = self.selection {
                Some((s.x0 as f32, s.y0 as f32, s.x1 as f32, s.y1 as f32))
            } else if let Some(ActiveAction {
                kind: ActionKind::MoveSel(st),
                ..
            }) = &self.action
            {
                SelRect::intersect(
                    st.dest.0,
                    st.dest.1,
                    st.clip.width as i64,
                    st.clip.height as i64,
                    self.canvas.width,
                    self.canvas.height,
                )
                .map(|r| (r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32))
            } else {
                None
            };
            if let Some((x0, y0, x1, y1)) = sel_box {
                let min = canvas_rect.min + vec2(x0 * self.zoom, y0 * self.zoom);
                let max = canvas_rect.min + vec2(x1 * self.zoom, y1 * self.zoom);
                let r = Rect::from_min_max(min, max);
                painter.rect_filled(
                    r,
                    CornerRadius::same(0),
                    Color32::from_rgba_unmultiplied(59, 130, 246, 28),
                );
                painter.rect_stroke(
                    r,
                    CornerRadius::same(0),
                    Stroke::new(1.0, Color32::from_black_alpha(210)),
                    StrokeKind::Outside,
                );
                painter.rect_stroke(
                    r,
                    CornerRadius::same(0),
                    Stroke::new(1.0, Color32::WHITE),
                    StrokeKind::Inside,
                );
            }
        }

        // Контур, который сейчас обводится лассо.
        if let Some(ActiveAction {
            kind: ActionKind::Lasso { points },
            ..
        }) = &self.action
        {
            if !points.is_empty() {
                let mut pts: Vec<Pos2> = points
                    .iter()
                    .map(|&(x, y)| canvas_rect.min + vec2(x * self.zoom, y * self.zoom))
                    .collect();
                if let Some(p) = ptr.hover_pos {
                    if !self.panning && !self.space_down {
                        pts.push(p);
                    }
                }
                if pts.len() >= 2 {
                    painter.add(Shape::line(
                        pts.clone(),
                        Stroke::new(3.0, Color32::from_black_alpha(140)),
                    ));
                    painter.add(Shape::line(pts, Stroke::new(1.0, Color32::WHITE)));
                }
            }
        }

        // Маркер точки вставки текста, пока поле пустое.
        if let Some(st) = &self.text_edit {
            if st.text.is_empty() {
                let p = canvas_rect.min + vec2(st.pos.0 * self.zoom, st.pos.1 * self.zoom);
                let h = (st.size * self.zoom).clamp(8.0, 2000.0);
                painter.line_segment(
                    [p, p + vec2(0.0, h)],
                    Stroke::new(2.0, C_ACCENT_HOVER),
                );
            }
        }

        // Подсказка при перетаскивании файла в окно.
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering_files {
            let overlay = vp.shrink(28.0);
            painter.rect_filled(
                overlay,
                CornerRadius::same(14),
                Color32::from_rgba_unmultiplied(0x14, 0x16, 0x1a, 225),
            );
            painter.rect_stroke(
                overlay,
                CornerRadius::same(14),
                Stroke::new(2.0, C_ACCENT),
                StrokeKind::Inside,
            );
            painter.text(
                overlay.center(),
                Align2::CENTER_CENTER,
                "Отпустите файл, чтобы открыть изображение",
                FontId::proportional(18.0),
                C_TEXT,
            );
        }

        if !modal_open {
            let hover_sel = ptr.hover_pos.is_some_and(|p| {
                let cp = canvas_point(p, canvas_rect, self.zoom);
                self.hover_inside_selection(cp.0, cp.1)
            });
            let moving_sel = matches!(
                self.action.as_ref().map(|a| &a.kind),
                Some(ActionKind::MoveSel(_))
            );
            let cursor = if self.panning {
                CursorIcon::Grabbing
            } else if self.space_down && over_vp {
                CursorIcon::Grab
            } else if moving_sel {
                CursorIcon::Grabbing
            } else if matches!(self.tool, Tool::Select | Tool::Lasso)
                && over_vp
                && hover_sel
                && self.action.is_none()
            {
                CursorIcon::Move
            } else if self.tool == Tool::Text
                && self.action.is_none()
                && over_vp
                && canvas_rect.contains(ptr.hover_pos.unwrap_or(Pos2::ZERO))
            {
                CursorIcon::Text
            } else if self.action.is_some()
                || (over_vp && canvas_rect.contains(ptr.hover_pos.unwrap_or(Pos2::ZERO)))
            {
                CursorIcon::Crosshair
            } else {
                CursorIcon::Default
            };
            ctx.set_cursor_icon(cursor);
        }
    }

    // ------------------------------------------------------------------
    // Диалоги
    // ------------------------------------------------------------------

    fn show_new_dialog(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.new_dialog else {
            return;
        };
        let mut create = false;
        let mut cancel = false;

        let modal = egui::Modal::new(egui::Id::unique("new_doc_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                dialog_title(
                    ui,
                    "Новый рисунок",
                    &format!(
                        "Размер холста в пикселях — от {MIN_SIDE} до {MAX_SIDE} по каждой стороне."
                    ),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    size_field(ui, "Ширина", &mut dlg.width, "px");
                    size_field(ui, "Высота", &mut dlg.height, "px");
                });

                ui.add_space(16.0);
                ui.label(
                    RichText::new("БЫСТРЫЙ ВЫБОР")
                        .size(11.0)
                        .strong()
                        .color(C_MUTED),
                );
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let presets: [(u32, u32, &str); 6] = [
                        (640, 480, "640 × 480"),
                        (800, 600, "800 × 600"),
                        (1280, 800, "1280 × 800"),
                        (1920, 1080, "1920 × 1080"),
                        (2560, 1440, "2560 × 1440"),
                        (3840, 2160, "4K UHD"),
                    ];
                    for (w, h, name) in presets {
                        let active = dlg.width == w && dlg.height == h;
                        if pill_button(ui, name, active) {
                            dlg.width = w;
                            dlg.height = h;
                        }
                    }
                });

                let (ok, no) = dialog_footer(ui, "Создать", "Отмена");
                create = ok;
                cancel = no;
            });

        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if create || enter {
            let (w, h) = (dlg.width, dlg.height);
            self.new_dialog = None;
            self.new_document(ctx, w, h);
        } else if cancel || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.new_dialog = None;
        } else {
            self.new_dialog = Some(dlg);
        }
    }

    fn show_resize_dialog(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.resize_dialog else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;

        let modal = egui::Modal::new(egui::Id::unique("resize_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                dialog_title(
                    ui,
                    "Изменить размер изображения",
                    &format!(
                        "Сейчас: {} × {} px. Рисунок масштабируется билинейно.",
                        dlg.src_w, dlg.src_h
                    ),
                );
                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let rw = size_field(ui, "Ширина", &mut dlg.width, "px");
                    let rh = size_field(ui, "Высота", &mut dlg.height, "px");
                    if dlg.lock {
                        if rw {
                            let h = ((dlg.width as f64) * dlg.src_h as f64 / dlg.src_w as f64)
                                .round() as u32;
                            dlg.height = h.clamp(MIN_SIDE, MAX_SIDE);
                        } else if rh {
                            let w = ((dlg.height as f64) * dlg.src_w as f64 / dlg.src_h as f64)
                                .round() as u32;
                            dlg.width = w.clamp(MIN_SIDE, MAX_SIDE);
                        }
                    }
                });

                ui.add_space(14.0);
                let width = ui.available_width();
                toggle_chip(
                    ui,
                    "resize_lock",
                    "Сохранять пропорции",
                    &mut dlg.lock,
                    width,
                );

                ui.add_space(12.0);
                ui.label(
                    RichText::new("БЫСТРЫЙ ВЫБОР")
                        .size(11.0)
                        .strong()
                        .color(C_MUTED),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for (pct, name) in [(50u64, "50 %"), (200u64, "200 %")] {
                        let w = ((dlg.src_w as u64 * pct + 50) / 100) as u32;
                        let h = ((dlg.src_h as u64 * pct + 50) / 100) as u32;
                        let active = dlg.width == w.clamp(MIN_SIDE, MAX_SIDE)
                            && dlg.height == h.clamp(MIN_SIDE, MAX_SIDE);
                        if pill_button(ui, name, active) {
                            dlg.width = w.clamp(MIN_SIDE, MAX_SIDE);
                            dlg.height = h.clamp(MIN_SIDE, MAX_SIDE);
                        }
                    }
                });

                let (ok, no) = dialog_footer(ui, "Применить", "Отмена");
                apply = ok;
                cancel = no;
            });

        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if apply || enter {
            self.resize_dialog = None;
            let (nw, nh) = (dlg.width as usize, dlg.height as usize);
            if nw != self.canvas.width || nh != self.canvas.height {
                self.replace_canvas(|c| *c = c.resized(nw, nh));
                self.toast_now(ctx, format!("Новый размер: {nw} × {nh}"));
            }
        } else if cancel || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.resize_dialog = None;
        } else {
            self.resize_dialog = Some(dlg);
        }
    }

    /// «Размер холста»: изменить размеры без масштабирования, с выбором
    /// якоря (куда прирастает или от чего отрезается рисунок).
    fn show_canvas_size_dialog(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.canvas_size_dialog else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;

        let modal = egui::Modal::new(egui::Id::unique("canvas_size_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(430.0);
                dialog_title(
                    ui,
                    "Размер холста",
                    "Пиксели остаются как есть, свободное место заполняется белым. \
                     Якорь показывает, от какого края холст растёт или уменьшается.",
                );
                ui.add_space(14.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    size_field(ui, "Ширина", &mut dlg.width, "px");
                    size_field(ui, "Высота", &mut dlg.height, "px");
                });

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("БЫЛО").size(11.0).strong().color(C_MUTED));
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("{} × {}", dlg.src_w, dlg.src_h))
                                .size(16.0)
                                .color(C_TEXT_DIM),
                        );
                        ui.add_space(10.0);
                        ui.label(RichText::new("СТАНЕТ").size(11.0).strong().color(C_MUTED));
                        ui.add_space(4.0);
                        let changed = dlg.width != dlg.src_w || dlg.height != dlg.src_h;
                        ui.label(
                            RichText::new(format!("{} × {}", dlg.width, dlg.height))
                                .size(16.0)
                                .strong()
                                .color(if changed { C_ACCENT_HOVER } else { C_TEXT }),
                        );
                    });
                    ui.add_space(24.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Якорь").size(12.0).color(C_TEXT_DIM));
                        ui.add_space(6.0);
                        egui::Grid::new("canvas_anchor_grid")
                            .spacing([4.0, 4.0])
                            .show(ui, |ui| {
                                // Стрелки рисуем сами: в шрифте egui нет «↖ ↗ ↙ ↘»
                                // (они отображались бы пустыми квадратиками).
                                for gy in -1i8..=1 {
                                    for gx in -1i8..=1 {
                                        let selected = dlg.anchor_x == gx && dlg.anchor_y == gy;
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(36.0, 30.0),
                                            Sense::click(),
                                        );
                                        let resp = resp.on_hover_cursor(
                                            egui::CursorIcon::PointingHand,
                                        );
                                        let p = ui.painter();
                                        let fill = if selected {
                                            C_ACCENT
                                        } else if resp.hovered() {
                                            C_HOVER
                                        } else {
                                            C_BTN
                                        };
                                        let fg = if selected {
                                            Color32::WHITE
                                        } else {
                                            C_TEXT_DIM
                                        };
                                        p.rect_filled(rect, CornerRadius::same(6), fill);
                                        if !selected && !resp.hovered() {
                                            p.rect_stroke(
                                                rect,
                                                CornerRadius::same(6),
                                                Stroke::new(1.0, Color32::from_white_alpha(20)),
                                                StrokeKind::Inside,
                                            );
                                        }
                                        let c = rect.center();
                                        if gx == 0 && gy == 0 {
                                            p.circle_filled(c, 3.5, fg);
                                        } else {
                                            let dir = vec2(gx as f32, gy as f32).normalized();
                                            let perp = vec2(-dir.y, dir.x);
                                            let tip = c + dir * 6.5;
                                            let tail = c - dir * 6.5;
                                            let stroke = Stroke::new(1.8, fg);
                                            p.line_segment([tail, tip], stroke);
                                            p.line_segment(
                                                [tip, tip + (-dir + perp * 0.8) * 4.2],
                                                stroke,
                                            );
                                            p.line_segment(
                                                [tip, tip + (-dir - perp * 0.8) * 4.2],
                                                stroke,
                                            );
                                        }
                                        if resp.clicked() {
                                            dlg.anchor_x = gx;
                                            dlg.anchor_y = gy;
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                });

                let (ok, no) = dialog_footer(ui, "Применить", "Отмена");
                apply = ok;
                cancel = no;
            });

        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if apply || enter {
            self.canvas_size_dialog = None;
            let (nw, nh) = (dlg.width as usize, dlg.height as usize);
            if nw != self.canvas.width || nh != self.canvas.height {
                let (ax, ay) = (dlg.anchor_x, dlg.anchor_y);
                self.replace_canvas(|c| *c = c.resized_canvas(nw, nh, ax, ay));
                self.toast_now(ctx, format!("Холст: {nw} × {nh}"));
            }
        } else if cancel || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.canvas_size_dialog = None;
        } else {
            self.canvas_size_dialog = Some(dlg);
        }
    }

    /// «Повернуть на угол…»: произвольный поворот всего изображения.
    fn show_rotate_dialog(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.rotate_dialog else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;

        let modal = egui::Modal::new(egui::Id::unique("rotate_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                dialog_title(
                    ui,
                    "Повернуть на угол",
                    "Изображение поворачивается целиком вокруг центра; положительный \
                     угол — по часовой стрелке. Пустые углы заполняются белым, размер \
                     холста подстраивается.",
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    ui.label(RichText::new("Угол поворота").size(12.5).color(C_TEXT_DIM));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        Frame::NONE
                            .fill(C_INPUT_BG)
                            .stroke(Stroke::new(1.0, C_BORDER))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.spacing_mut().interact_size.y = 20.0;
                                ui.add(
                                    egui::DragValue::new(&mut dlg.angle)
                                        .range(-360.0..=360.0)
                                        .speed(1.0)
                                        .max_decimals(2)
                                        .suffix("°"),
                                );
                            });
                    });
                });
                ui.add_space(4.0);
                ui.spacing_mut().slider_width = ui.available_width() - 8.0;
                ui.add(
                    egui::Slider::new(&mut dlg.angle, -360.0..=360.0)
                        .show_value(false)
                        .step_by(0.5),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for (label, value) in [
                        ("−90°", -90.0f32),
                        ("−45°", -45.0),
                        ("−15°", -15.0),
                        ("15°", 15.0),
                        ("45°", 45.0),
                        ("90°", 90.0),
                        ("180°", 180.0),
                    ] {
                        let active = (dlg.angle - value).abs() < 0.01;
                        if pill_button(ui, label, active) {
                            dlg.angle = value;
                        }
                    }
                });
                let rad = dlg.angle.abs().to_radians();
                let (cos_a, sin_a) = (rad.cos().abs(), rad.sin().abs());
                let nw = (self.canvas.width as f32 * cos_a
                    + self.canvas.height as f32 * sin_a)
                    .round()
                    .max(1.0) as usize;
                let nh = (self.canvas.width as f32 * sin_a
                    + self.canvas.height as f32 * cos_a)
                    .round()
                    .max(1.0) as usize;
                ui.add_space(12.0);
                Frame::NONE
                    .fill(C_INPUT_BG)
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new(format!(
                                    "{} × {}",
                                    self.canvas.width, self.canvas.height
                                ))
                                .size(13.0)
                                .color(C_TEXT_DIM),
                            );
                            ui.label(RichText::new("→").size(13.0).color(C_MUTED));
                            let changed = nw != self.canvas.width || nh != self.canvas.height;
                            ui.label(
                                RichText::new(format!("{nw} × {nh}"))
                                    .size(13.0)
                                    .strong()
                                    .color(if changed { C_ACCENT_HOVER } else { C_TEXT }),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("новый размер холста")
                                        .size(11.5)
                                        .color(C_MUTED),
                                );
                            });
                        });
                    });

                let (ok, no) = dialog_footer(ui, "Повернуть", "Отмена");
                apply = ok;
                cancel = no;
            });

        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if apply || enter {
            self.rotate_dialog = None;
            let angle = dlg.angle.clamp(-360.0, 360.0);
            if angle.abs() > 0.001 {
                self.replace_canvas(|c| *c = c.rotated(angle, WHITE));
                self.toast_now(ctx, format!("Повёрнуто на {}", format_angle(angle)));
            }
        } else if cancel || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.rotate_dialog = None;
        } else {
            self.rotate_dialog = Some(dlg);
        }
    }

    /// Диалог выбора глубины цвета при сохранении BMP.
    fn show_bmp_save_dialog(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.bmp_save_dialog.clone() else {
            return;
        };
        let mut save = false;
        let mut cancel = false;

        let modal = egui::Modal::new(egui::Id::unique("bmp_depth_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                dialog_title(
                    ui,
                    "Сохранить BMP с глубиной цвета",
                    "Выберите глубину цвета (бит на пиксель) — от неё зависит палитра и размер файла.",
                );
                ui.add_space(12.0);
                for depth in BmpDepth::ALL {
                    let desc = match depth {
                        BmpDepth::Mono => "1 бит — только чёрный и белый",
                        BmpDepth::Palette16 => "4 бита — 16 фиксированных цветов Windows",
                        BmpDepth::Palette256 => {
                            "8 бит — палитра из 256 цветов (куб 6×6×6 и оттенки серого)"
                        }
                        BmpDepth::True24 => "24 бита — истинный цвет, без потерь",
                    };
                    let active = dlg.depth == depth;
                    ui.push_id(depth as u8, |ui| {
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                        let hovered = resp.hovered();
                        let (bg, border) = if active {
                            (C_ACCENT_SOFT, C_ACCENT)
                        } else if hovered {
                            (C_TILE_HOVER, C_BORDER)
                        } else {
                            (C_TILE, Color32::from_rgb(0x2c, 0x30, 0x38))
                        };
                        {
                            let p = ui.painter();
                            let rad = CornerRadius::same(8);
                            p.rect_filled(rect, rad, bg);
                            p.rect_stroke(rect, rad, Stroke::new(1.0, border), StrokeKind::Inside);
                            // Радиокнопка.
                            let c = pos2(rect.min.x + 20.0, rect.center().y);
                            p.circle_stroke(
                                c,
                                7.0,
                                Stroke::new(
                                    1.6,
                                    if active { C_ACCENT_HOVER } else { C_MUTED },
                                ),
                            );
                            if active {
                                p.circle_filled(c, 3.6, C_ACCENT_HOVER);
                            }
                            p.text(
                                pos2(rect.min.x + 38.0, rect.min.y + 13.0),
                                Align2::LEFT_CENTER,
                                depth.label(),
                                FontId::proportional(13.0),
                                if active { Color32::WHITE } else { C_TEXT },
                            );
                            p.text(
                                pos2(rect.min.x + 38.0, rect.min.y + 31.0),
                                Align2::LEFT_CENTER,
                                desc,
                                FontId::proportional(11.5),
                                C_MUTED,
                            );
                        }
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            dlg.depth = depth;
                        }
                    });
                    ui.add_space(6.0);
                }
                ui.add_space(4.0);
                Frame::NONE
                    .fill(C_INPUT_BG)
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Файл: {}", dlg.path.display()))
                                    .size(12.0)
                                    .color(C_TEXT_DIM),
                            )
                            .truncate(),
                        );
                    });

                let (ok, no) = dialog_footer(ui, "Сохранить", "Отмена");
                save = ok;
                cancel = no;
            });

        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        if save || enter {
            self.bmp_save_dialog = None;
            match bmp::write_bmp(&self.canvas, dlg.depth, &dlg.path) {
                Ok(()) => {
                    self.path = Some(dlg.path.clone());
                    self.modified = false;
                    self.touch_recent(&dlg.path);
                    self.toast_now(
                        ctx,
                        format!(
                            "Сохранено: {} ({})",
                            dlg.path
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_default(),
                            dlg.depth.label()
                        ),
                    );
                }
                Err(msg) => self.error = Some(msg),
            }
        } else if cancel || modal.should_close() || ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.bmp_save_dialog = None;
        } else {
            self.bmp_save_dialog = Some(dlg);
        }
    }

    fn show_error_dialog(&mut self, ctx: &Context) {
        let Some(msg) = self.error.clone() else {
            return;
        };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("error_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    let p = ui.painter();
                    p.circle_filled(rect.center(), 15.0, C_DANGER_SOFT);
                    p.circle_stroke(rect.center(), 15.0, Stroke::new(1.0, C_DANGER));
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "!",
                        FontId::proportional(17.0),
                        C_DANGER,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            RichText::new("Что-то пошло не так")
                                .size(16.0)
                                .strong()
                                .color(C_TEXT),
                        );
                        ui.label(
                            RichText::new("Сообщение об ошибке")
                                .size(11.5)
                                .color(C_MUTED),
                        );
                    });
                });
                ui.add_space(12.0);
                Frame::NONE
                    .fill(C_INPUT_BG)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(&msg).size(13.0).color(C_TEXT_DIM));
                    });
                ui.add_space(14.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if accent_button(ui, "Понятно", 108.0, 32.0) {
                        close = true;
                    }
                });
            });
        if close || modal.should_close() {
            self.error = None;
        }
    }

    fn show_confirm_exit(&mut self, ctx: &Context) {
        if !self.confirm_exit {
            return;
        }
        let mut choice = 0u8; // 1 — сохранить, 2 — не сохранять, 3 — отмена
        let modal = egui::Modal::new(egui::Id::unique("confirm_exit_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                dialog_title(
                    ui,
                    "Выйти из Paint RS?",
                    "В рисунке есть несохранённые изменения. Сохранить их перед выходом?",
                );
                ui.add_space(16.0);
                ui.separator();
                ui.add_space(10.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if accent_button(ui, "Сохранить", 112.0, 32.0) {
                        choice = 1;
                    }
                    if secondary_button(ui, "Не сохранять", 116.0, 32.0) {
                        choice = 2;
                    }
                    if secondary_button(ui, "Отмена", 88.0, 32.0) {
                        choice = 3;
                    }
                });
            });

        if choice == 0 && modal.should_close() {
            choice = 3;
        }
        match choice {
            1 => {
                self.confirm_exit = false;
                // Если файл уже сохранён ранее — просто перезаписываем и выходим.
                if let Some(path) = self.path.clone() {
                    match self.write_image(&path) {
                        Ok(()) => {
                            self.modified = false;
                            self.force_close = true;
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                        }
                        Err(msg) => {
                            self.error = Some(msg);
                        }
                    }
                } else {
                    self.save_as_dialog(ctx);
                    // Если пользователь успешно выбрал файл, modified станет false.
                    if !self.modified {
                        self.force_close = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
            2 => {
                self.confirm_exit = false;
                self.force_close = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            3 => {
                self.confirm_exit = false;
            }
            _ => {}
        }
    }

    fn show_about(&mut self, ctx: &Context) {
        if !self.about_open {
            return;
        }
        let mut open = true;
        let modal = egui::Modal::new(egui::Id::unique("about_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_width(540.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(rect, CornerRadius::same(9), C_ACCENT);
                    paint_icon(
                        p,
                        Icon::Swap,
                        Rect::from_center_size(rect.center(), vec2(20.0, 20.0)),
                        Color32::WHITE,
                    );
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(APP_NAME).size(19.0).strong().color(C_TEXT));
                            Frame::NONE
                                .fill(C_ACCENT_SOFT)
                                .corner_radius(CornerRadius::same(9))
                                .inner_margin(Margin::symmetric(7, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                            .size(11.0)
                                            .color(C_ACCENT_HOVER),
                                    );
                                });
                        });
                        ui.label(
                            RichText::new("Растровый графический редактор на Rust (egui / eframe).")
                                .size(12.5)
                                .color(C_TEXT_DIM),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.label(
                    RichText::new("ГОРЯЧИЕ КЛАВИШИ")
                        .size(11.0)
                        .strong()
                        .color(C_MUTED),
                );
                ui.add_space(5.0);
                Frame::NONE
                    .fill(C_INPUT_BG)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        egui::Grid::new("about_keys")
                            .num_columns(2)
                            .spacing([16.0, 5.0])
                            .show(ui, |ui| {
                                for (k, v) in [
                                    ("S / Q", "Выделение рамкой / лассо (произвольное)"),
                                    ("P / B / E", "Карандаш / кисть / ластик"),
                                    ("A / T", "Распылитель / текст"),
                                    ("L / C", "Линия / кривая (отрезок, затем изгиб)"),
                                    ("R / U / O", "Прямоугольник / скруглённый / эллипс"),
                                    ("G", "Многоугольник (Enter или двойной клик — замкнуть)"),
                                    ("F / I", "Заливка / пипетка"),
                                    ("Shift при фигуре", "Угол 45° у линии, квадрат, круг"),
                                    ("X", "Поменять основной и дополнительный цвета"),
                                    ("[ и ]", "Уменьшить / увеличить размер"),
                                    ("Ctrl+Z, Ctrl+Y", "Отменить / повторить"),
                                    ("Ctrl+C / X / V", "Копировать / вырезать / вставить (буфер обмена)"),
                                    ("Ctrl+A, Delete", "Выделить всё / очистить выделение"),
                                    ("Esc / Enter", "Отменить действие / завершить фигуру"),
                                    ("Ctrl+N, Ctrl+O", "Новый рисунок / открыть"),
                                    ("Ctrl+S, Ctrl+Shift+S", "Сохранить / сохранить как"),
                                    ("Ctrl+E", "Размер холста (без масштабирования)"),
                                    ("Ctrl+P", "Печать"),
                                    ("Ctrl+колесо", "Масштаб к курсору"),
                                    ("Ctrl+0, Ctrl+±", "100 %, приблизить / отдалить"),
                                    ("Колесо, Shift+колесо", "Прокрутка по вертикали / горизонтали"),
                                    ("Пробел+ЛКМ, СКМ", "Перемещение по холсту"),
                                ] {
                                    ui.label(
                                        RichText::new(k).strong().size(12.0).color(C_TEXT),
                                    );
                                    ui.label(
                                        RichText::new(v).size(12.0).color(C_TEXT_DIM),
                                    );
                                    ui.end_row();
                                }
                            });
                    });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "ЛКМ рисует основным цветом, ПКМ — дополнительным. \
                         Форматы: PNG, JPEG, BMP (1 / 4 / 8 / 24 бита), GIF, TIFF, ICO \
                         (открываются также WebP и другие форматы image).",
                    )
                    .size(11.5)
                    .color(C_MUTED),
                );
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if accent_button(ui, "Закрыть", 108.0, 32.0) {
                        open = false;
                    }
                });
            });
        if !open || modal.should_close() {
            self.about_open = false;
        }
    }

    /// Плавающая панель ввода текста рядом с точкой вставки.
    fn text_panel_ui(&mut self, ctx: &Context) {
        let Some(st) = self.text_edit.as_ref() else {
            return;
        };
        let screen = ctx.content_rect();
        let zoom = self.zoom;
        let anchor = self.last_canvas_rect.min + vec2(st.pos.0 * zoom, st.pos.1 * zoom);
        let panel_w = 372.0;
        let panel_h = 205.0;
        let mut x = anchor.x;
        let mut y = anchor.y + (st.size * zoom).max(18.0) + 10.0;
        if y + panel_h > screen.bottom() - 8.0 {
            y = (anchor.y - panel_h - 8.0).max(screen.top() + 8.0);
        }
        x = x.clamp(
            screen.left() + 8.0,
            (screen.right() - panel_w - 8.0).max(screen.left() + 8.0),
        );

        let mut commit = false;
        let mut cancel = false;
        egui::Area::new(egui::Id::unique("text_editor_area"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(x, y))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(C_BG_PANEL)
                    .stroke(Stroke::new(1.0, C_BORDER))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let Some(st) = self.text_edit.as_mut() else {
                            return;
                        };
                        ui.set_width(panel_w - 20.0);
                        let before = (st.text.clone(), st.family, st.size, st.bold, st.italic);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Текст")
                                    .size(13.0)
                                    .strong()
                                    .color(C_TEXT),
                            );
                            ui.label(
                                RichText::new("Ctrl+Enter — готово · Esc — отмена")
                                    .size(11.0)
                                    .color(C_MUTED),
                            );
                        });
                        ui.add_space(4.0);
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut st.text)
                                .id(text_input_id())
                                .desired_width(f32::INFINITY)
                                .desired_rows(2)
                                .hint_text("Введите текст…")
                                .font(FontId::proportional(14.0)),
                        );
                        // Запрашиваем фокус, пока поле его не получит. Клик по
                        // холсту, создавший редактор, завершается отпусканием
                        // кнопки уже после запроса и сбрасывает фокус, поэтому
                        // ждём кадра, где кнопка мыши отпущена.
                        if st.focus {
                            resp.request_focus();
                            if resp.has_focus() && !ctx.input(|i| i.pointer.any_down()) {
                                st.focus = false;
                            }
                            ctx.request_repaint();
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let cur = FONTS
                                .get(st.family)
                                .map(|f| f.name)
                                .unwrap_or(FONTS[0].name);
                            egui::ComboBox::from_id_salt("text_panel_family")
                                .width(126.0)
                                .selected_text(RichText::new(cur).size(12.5))
                                .show_ui(ui, |ui| {
                                    for (i, f) in FONTS.iter().enumerate() {
                                        ui.selectable_value(&mut st.family, i, f.name);
                                    }
                                });
                            ui.add(
                                egui::DragValue::new(&mut st.size)
                                    .range(6.0..=400.0)
                                    .speed(1.0)
                                    .max_decimals(0)
                                    .suffix(" px"),
                            );
                            if ui
                                .selectable_label(
                                    st.bold,
                                    RichText::new("Ж").strong().size(13.0),
                                )
                                .on_hover_text("Полужирный")
                                .clicked()
                            {
                                st.bold = !st.bold;
                            }
                            if ui
                                .selectable_label(
                                    st.italic,
                                    RichText::new("К").italics().size(13.0),
                                )
                                .on_hover_text("Курсив")
                                .clicked()
                            {
                                st.italic = !st.italic;
                            }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if accent_button(ui, "Готово", 96.0, 30.0) {
                                commit = true;
                            }
                            if secondary_button(ui, "Отмена", 84.0, 30.0) {
                                cancel = true;
                            }
                        });
                        let after =
                            (st.text.clone(), st.family, st.size, st.bold, st.italic);
                        if after != before {
                            st.dirty = true;
                        }
                    });
            });

        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let ctrl_enter =
            ctx.input(|i| i.key_pressed(Key::Enter) && (i.modifiers.ctrl || i.modifiers.command));
        if cancel || esc {
            self.cancel_text();
        } else if commit || ctrl_enter {
            self.commit_text();
        } else {
            self.refresh_text_preview();
        }
    }

    /// Диалоги рисуются поверх панелей, поэтому вызываются после CentralPanel.
    fn dialogs(&mut self, ctx: &Context) {
        if self.confirm_exit {
            self.show_confirm_exit(ctx);
        } else if self.error.is_some() {
            self.show_error_dialog(ctx);
        } else if self.new_dialog.is_some() {
            self.show_new_dialog(ctx);
        } else if self.resize_dialog.is_some() {
            self.show_resize_dialog(ctx);
        } else if self.canvas_size_dialog.is_some() {
            self.show_canvas_size_dialog(ctx);
        } else if self.rotate_dialog.is_some() {
            self.show_rotate_dialog(ctx);
        } else if self.bmp_save_dialog.is_some() {
            self.show_bmp_save_dialog(ctx);
        }
        if self.about_open {
            self.show_about(ctx);
        }
    }
}

// ----------------------------------------------------------------------
// Реализация eframe::App (egui 0.38: корневой Ui и панели внутри него)
// ----------------------------------------------------------------------

impl eframe::App for PaintApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // Перехват закрытия окна при наличии несохранённых изменений.
        let close_requested = ctx.input(|i| i.viewport().close_requested());
        if close_requested && self.modified && !self.force_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_exit = true;
        }

        self.handle_dropped_files(&ctx);
        self.handle_action_keys(&ctx);
        self.handle_shortcuts(&ctx);
        if let Some(path) = self.pending_open.take() {
            self.open_path(&ctx, &path);
        }

        Panel::top("top_bar")
            .frame(
                Frame::NONE
                    .fill(C_BG)
                    .inner_margin(Margin::symmetric(10, 5)),
            )
            .show_separator_line(false)
            .show(ui, |ui| self.top_bar_ui(ui));

        Panel::bottom("status_bar")
            .frame(
                Frame::NONE
                    .fill(C_BG)
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show_separator_line(false)
            .show(ui, |ui| self.status_bar_ui(ui, &ctx));

        Panel::left("tool_panel")
            .exact_size(276.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                Frame::NONE
                    .fill(C_BG)
                    .inner_margin(Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| self.left_panel_ui(ui));

        CentralPanel::default()
            .frame(Frame::NONE.fill(C_WORKSPACE))
            .show(ui, |ui| self.central_ui(ui, &ctx));

        self.dialogs(&ctx);
        self.text_panel_ui(&ctx);
        self.sync_texture(&ctx);
        self.update_title(&ctx);
    }
}

// ----------------------------------------------------------------------
// Свободные функции: тема, шрифты, иконки, виджеты
// ----------------------------------------------------------------------

/// Закодировать холст в выбранный формат (по расширению без точки).
fn encode_canvas(canvas: &Canvas, ext: &str) -> Result<Vec<u8>, String> {
    let (w, h) = (canvas.width as u32, canvas.height as u32);
    match ext {
        "png" => {
            let mut out = Vec::new();
            image::codecs::png::PngEncoder::new(&mut out)
                .write_image(&canvas.pixels, w, h, ExtendedColorType::Rgba8)
                .map_err(|e| format!("Ошибка кодирования PNG: {e}"))?;
            Ok(out)
        }
        "jpg" | "jpeg" => {
            let mut out = Vec::new();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
            enc.encode(&canvas.to_rgb(), w, h, ExtendedColorType::Rgb8)
                .map_err(|e| format!("Ошибка кодирования JPEG: {e}"))?;
            Ok(out)
        }
        "bmp" => Ok(bmp::encode_bmp(canvas, BmpDepth::True24)),
        "gif" => {
            let mut out = Vec::new();
            let enc = image::codecs::gif::GifEncoder::new_with_speed(&mut out, 10);
            enc.write_image(&canvas.to_rgb(), w, h, ExtendedColorType::Rgb8)
                .map_err(|e| format!("Ошибка кодирования GIF: {e}"))?;
            Ok(out)
        }
        "tif" | "tiff" => {
            let mut cur = std::io::Cursor::new(Vec::new());
            let enc = image::codecs::tiff::TiffEncoder::new(&mut cur);
            ImageEncoder::write_image(
                enc,
                &canvas.to_rgb(),
                w,
                h,
                ExtendedColorType::Rgb8,
            )
            .map_err(|e| format!("Ошибка кодирования TIFF: {e}"))?;
            Ok(cur.into_inner())
        }
        "ico" => {
            // ICO хранит значки не больше 256 × 256: больший холст
            // пропорционально уменьшается.
            let max_side = w.max(h);
            let (iw, ih, pixels) = if max_side > 256 {
                let scale = 256.0 / max_side as f32;
                let nw = ((w as f32 * scale).round() as u32).clamp(1, 256);
                let nh = ((h as f32 * scale).round() as u32).clamp(1, 256);
                let small = canvas.resized(nw as usize, nh as usize);
                (nw, nh, small.pixels)
            } else {
                (w, h, canvas.pixels.clone())
            };
            let mut cur = std::io::Cursor::new(Vec::new());
            let enc = image::codecs::ico::IcoEncoder::new(&mut cur);
            ImageEncoder::write_image(enc, &pixels, iw, ih, ExtendedColorType::Rgba8)
                .map_err(|e| format!("Ошибка кодирования ICO: {e}"))?;
            Ok(cur.into_inner())
        }
        other => Err(format!(
            "Формат «.{other}» не поддерживается.\n\
             Сохраните рисунок как PNG, JPEG, BMP, GIF, TIFF или ICO."
        )),
    }
}

/// Id поля ввода текста на плавающей панели (один и тот же для запроса
/// фокуса в начале кадра и для самого TextEdit).
fn text_input_id() -> egui::Id {
    egui::Id::unique("text_editor_input")
}

/// Угол для сообщений: целые значения без дробной части, иначе с десятыми.
fn format_angle(angle: f32) -> String {
    if (angle - angle.round()).abs() < 0.005 {
        format!("{}°", angle.round() as i32)
    } else {
        format!("{angle:.1}°")
    }
}

fn setup_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    // Segoe UI — системный шрифт Windows с полной кириллицей; остальные
    // глифы, которых в нём нет, берутся из встроенных шрифтов egui.
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "segoe_ui".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = C_BG;
    v.window_fill = C_BG_PANEL;
    v.window_stroke = Stroke::new(1.0, C_BORDER);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = C_INPUT_BG;
    v.faint_bg_color = C_BTN;
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(140),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };

    v.widgets.noninteractive.bg_fill = C_BTN;
    v.widgets.noninteractive.weak_bg_fill = C_BTN;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, C_BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, C_TEXT);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(6);

    v.widgets.inactive.bg_fill = C_BTN;
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::TRANSPARENT);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, C_TEXT);
    v.widgets.inactive.corner_radius = CornerRadius::same(6);

    v.widgets.hovered.bg_fill = C_HOVER;
    v.widgets.hovered.weak_bg_fill = C_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::TRANSPARENT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.hovered.corner_radius = CornerRadius::same(6);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = C_ACTIVE;
    v.widgets.active.weak_bg_fill = C_ACTIVE;
    v.widgets.active.bg_stroke = Stroke::new(1.0, Color32::TRANSPARENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.active.corner_radius = CornerRadius::same(6);
    v.widgets.active.expansion = 0.0;

    v.widgets.open.bg_fill = C_HOVER;
    v.widgets.open.weak_bg_fill = C_HOVER;
    v.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    v.widgets.open.corner_radius = CornerRadius::same(6);

    v.selection.bg_fill = C_ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = C_ACCENT_HOVER;
    v.warn_fg_color = Color32::from_rgb(0xfb, 0xbf, 0x24);
    v.slider_trailing_fill = true;

    ctx.set_visuals(v);

    ctx.style_mut_of(egui::Theme::Dark, |s| {
        s.spacing.item_spacing = vec2(8.0, 6.0);
        s.spacing.button_padding = vec2(9.0, 4.0);
        s.spacing.slider_width = 118.0;
        s.spacing.interact_size.y = 26.0;
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.window_margin = Margin::same(16);
    });
}

fn dialog_frame(ctx: &Context) -> Frame {
    let style = ctx.style_of(egui::Theme::Dark);
    Frame::popup(style.as_ref())
        .fill(C_BG_PANEL)
        .inner_margin(Margin::same(18))
        .corner_radius(CornerRadius::same(12))
}

fn section_title(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(11.0)
            .strong()
            .color(C_MUTED),
    );
    ui.add_space(3.0);
}

/// Заголовок раздела с поясняющей меткой справа (например, активный инструмент).
fn section_title_right(ui: &mut Ui, text: &str, right: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new(text)
                .size(11.0)
                .strong()
                .color(C_MUTED),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(
                egui::Label::new(RichText::new(right).size(11.0).color(C_ACCENT_HOVER))
                    .truncate(),
            );
        });
    });
    ui.add_space(3.0);
}

/// Пункт меню с подсказкой-сочетанием справа.
fn menu_item(ui: &mut Ui, label: &str, shortcut: &str) -> egui::Response {
    menu_item_enabled(ui, label, shortcut, true)
}

fn menu_item_enabled(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool) -> egui::Response {
    let mut button = egui::Button::new(label);
    if !shortcut.is_empty() {
        button = button.shortcut_text(shortcut);
    }
    ui.add_enabled(enabled, button)
}

// ----------------------------------------------------------------------
// Векторные иконки интерфейса
// ----------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Icon {
    Undo,
    Redo,
    Trash,
    Fit,
    Swap,
    Reset,
    Check,
}

/// Значки панелей и диалогов, нарисованные примитивами egui.
fn paint_icon(p: &egui::Painter, icon: Icon, rect: Rect, color: Color32) {
    let pt = |x: f32, y: f32| {
        pos2(
            rect.min.x + x * rect.width(),
            rect.min.y + y * rect.height(),
        )
    };
    let w = (rect.width() * 0.105).max(1.5);
    let stroke = Stroke::new(w, color);

    match icon {
        Icon::Undo | Icon::Redo => {
            let flip = if matches!(icon, Icon::Undo) { 1.0 } else { -1.0 };
            let cx = 0.52;
            let cy = 0.52;
            let r = 0.30;
            // Дуга от левой верхней точки через верх, право и низ к левой нижней.
            let mut pts = Vec::new();
            for i in 0..=16 {
                let t = i as f32 / 16.0;
                let a = (0.62 + t * 0.86) * std::f32::consts::TAU;
                let x = cx - flip * a.sin() * r;
                let y = cy - a.cos() * r;
                pts.push(pt(x, y));
            }
            p.add(Shape::line(pts, Stroke::new(w * 1.15, color)));
            // Наконечник стрелки у начала дуги (слева сверху).
            let tip = pt(cx - flip * 0.0 - flip * 0.58 * r, cy - 0.81 * r);
            let s = rect.width();
            let head = 0.17 * s;
            let dir = vec2(if matches!(icon, Icon::Undo) { 1.0 } else { -1.0 }, 0.35).normalized();
            p.line_segment([tip, tip + (-dir * 0.9 + vec2(-dir.y, dir.x)) * head], stroke);
            p.line_segment([tip, tip + (-dir * 0.9 - vec2(-dir.y, dir.x)) * head], stroke);
        }
        Icon::Trash => {
            let thin = Stroke::new((w * 0.85).max(1.3), color);
            // Крышка и ручка.
            p.line_segment([pt(0.14, 0.26), pt(0.86, 0.26)], Stroke::new(w * 1.2, color));
            p.line_segment([pt(0.38, 0.14), pt(0.62, 0.14)], Stroke::new(w * 1.2, color));
            p.line_segment([pt(0.38, 0.14), pt(0.38, 0.26)], thin);
            p.line_segment([pt(0.62, 0.14), pt(0.62, 0.26)], thin);
            // Корпус.
            let body = vec![pt(0.22, 0.34), pt(0.78, 0.34), pt(0.72, 0.90), pt(0.28, 0.90)];
            p.add(Shape::closed_line(body, thin));
            p.line_segment([pt(0.42, 0.46), pt(0.42, 0.78)], thin);
            p.line_segment([pt(0.58, 0.46), pt(0.58, 0.78)], thin);
        }
        Icon::Fit => {
            let thin = Stroke::new((w * 1.25).max(1.6), color);
            let a = 0.14;
            let b = 0.34;
            // Четыре уголка рамки.
            for &(cx, cy, sx, sy) in &[
                (a, a, 1.0, 1.0),
                (1.0 - a, a, -1.0, 1.0),
                (a, 1.0 - a, 1.0, -1.0),
                (1.0 - a, 1.0 - a, -1.0, -1.0),
            ] {
                p.line_segment([pt(cx, cy), pt(cx + sx * (b - a), cy)], thin);
                p.line_segment([pt(cx, cy), pt(cx, cy + sy * (b - a))], thin);
            }
        }
        Icon::Swap => {
            let thin = Stroke::new((w * 1.15).max(1.5), color);
            // Верхняя стрелка слева направо.
            p.line_segment([pt(0.16, 0.32), pt(0.84, 0.32)], thin);
            p.line_segment([pt(0.84, 0.32), pt(0.64, 0.14)], thin);
            p.line_segment([pt(0.84, 0.32), pt(0.64, 0.50)], thin);
            // Нижняя стрелка справа налево.
            p.line_segment([pt(0.84, 0.68), pt(0.16, 0.68)], thin);
            p.line_segment([pt(0.16, 0.68), pt(0.36, 0.50)], thin);
            p.line_segment([pt(0.16, 0.68), pt(0.36, 0.86)], thin);
        }
        Icon::Reset => {
            let thin = Stroke::new((w * 1.15).max(1.5), color);
            // Круговая стрелка против часовой с наконечником сверху.
            let c = pt(0.5, 0.52);
            let r = rect.width() * 0.30;
            let mut pts = Vec::new();
            for i in 0..=18 {
                let t = i as f32 / 18.0;
                let a = (-0.30 + t * 0.86) * std::f32::consts::TAU;
                pts.push(pos2(c.x + a.sin() * r, c.y - a.cos() * r));
            }
            let tip = *pts.last().unwrap();
            p.add(Shape::line(pts, thin));
            let h = rect.width() * 0.20;
            p.line_segment([tip, tip + vec2(h, -h * 0.2)], thin);
            p.line_segment([tip, tip + vec2(h * 0.2, -h)], thin);
        }
        Icon::Check => {
            let thin = Stroke::new((w * 1.35).max(1.8), color);
            p.line_segment([pt(0.16, 0.54), pt(0.40, 0.78)], thin);
            p.line_segment([pt(0.40, 0.78), pt(0.86, 0.24)], thin);
        }
    }
}

/// Кнопка верхней панели: векторная иконка + подпись + подсказка.
fn bar_icon_button(ui: &mut Ui, icon: Icon, label: &str, enabled: bool, tooltip: &str) -> bool {
    let font = FontId::proportional(13.0);
    let base_color = if enabled { C_TEXT } else { C_MUTED };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), base_color);
    let pad_l = 9.0;
    let icon_w = 15.0;
    let gap = 6.0;
    let pad_r = 10.0;
    let w = pad_l + icon_w + gap + galley.size().x + pad_r;
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), sense);
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    if hovered || pressed {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            if pressed { C_ACTIVE } else { C_HOVER },
        );
    }
    let fg = if hovered || pressed { Color32::WHITE } else { base_color };
    let p = ui.painter();
    let icon_rect = Rect::from_center_size(
        pos2(rect.min.x + pad_l + icon_w / 2.0, rect.center().y),
        vec2(icon_w, icon_w),
    );
    paint_icon(p, icon, icon_rect, fg);
    let galley = p.layout_no_wrap(label.to_owned(), font, fg);
    let tx = rect.min.x + pad_l + icon_w + gap;
    p.galley(
        pos2(tx, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    if tooltip.is_empty() {
        resp.clicked() && enabled
    } else {
        resp.on_hover_text(tooltip).clicked() && enabled
    }
}

#[derive(Clone, Copy)]
enum ZoomClick {
    Out,
    Reset,
    In,
}

/// Сегментированный блок масштаба: [−] [86 %] [+].
fn zoom_group(ui: &mut Ui, zoom_pct: i32) -> Option<ZoomClick> {
    let (rect, resp) = ui.allocate_exact_size(vec2(160.0, 28.0), Sense::click());
    let p = ui.painter();
    let rad = CornerRadius::same(7);
    p.rect_filled(rect, rad, C_INPUT_BG);
    p.rect_stroke(rect, rad, Stroke::new(1.0, C_BORDER), StrokeKind::Inside);

    let btn_w = 32.0;
    let min_rect = Rect::from_min_size(rect.min, vec2(btn_w, rect.height()));
    let max_rect =
        Rect::from_min_size(pos2(rect.max.x - btn_w, rect.min.y), vec2(btn_w, rect.height()));
    let mid_rect = Rect::from_min_max(
        pos2(rect.min.x + btn_w, rect.min.y),
        pos2(rect.max.x - btn_w, rect.max.y),
    );

    let ptr = resp.hover_pos().or_else(|| resp.interact_pointer_pos());
    let hover_seg = ptr.and_then(|pos| {
        if !rect.contains(pos) {
            None
        } else if pos.x < rect.min.x + btn_w {
            Some(-1i8)
        } else if pos.x > rect.max.x - btn_w {
            Some(1i8)
        } else {
            Some(0i8)
        }
    });

    let seg_rect = |seg: i8| match seg {
        -1 => min_rect,
        1 => max_rect,
        _ => mid_rect,
    };
    if let Some(seg) = hover_seg {
        let r = seg_rect(seg).shrink2(vec2(2.0, 2.0));
        p.rect_filled(r, CornerRadius::same(5), C_HOVER);
    }

    // Разделители сегментов.
    let sep = Stroke::new(1.0, C_BORDER);
    for x in [rect.min.x + btn_w, rect.max.x - btn_w] {
        p.line_segment(
            [
                pos2(x, rect.min.y + 5.0),
                pos2(x, rect.max.y - 5.0),
            ],
            sep,
        );
    }

    let fg = |seg: i8| {
        if hover_seg == Some(seg) {
            Color32::WHITE
        } else {
            C_TEXT_DIM
        }
    };
    // «−»
    let minus_c = Stroke::new(1.8, fg(-1));
    p.line_segment(
        [
            pos2(min_rect.center().x - 5.0, min_rect.center().y),
            pos2(min_rect.center().x + 5.0, min_rect.center().y),
        ],
        minus_c,
    );
    // «+»
    let plus_c = Stroke::new(1.8, fg(1));
    p.line_segment(
        [
            pos2(max_rect.center().x - 5.0, max_rect.center().y),
            pos2(max_rect.center().x + 5.0, max_rect.center().y),
        ],
        plus_c,
    );
    p.line_segment(
        [
            pos2(max_rect.center().x, max_rect.center().y - 5.0),
            pos2(max_rect.center().x, max_rect.center().y + 5.0),
        ],
        plus_c,
    );
    // Процент (клик — 100 %).
    let pct_txt = format!("{zoom_pct} %");
    let galley = p.layout_no_wrap(pct_txt, FontId::proportional(12.5), fg(0));
    p.galley(
        pos2(
            mid_rect.center().x - galley.size().x / 2.0,
            mid_rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        fg(0),
    );

    let resp = resp
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(
            "Масштаб: − и + — отдалить / приблизить, процент — 100 %.\nCtrl+колесо мыши — масштаб к курсору.",
        );
    if resp.clicked() {
        match hover_seg {
            Some(-1) => return Some(ZoomClick::Out),
            Some(1) => return Some(ZoomClick::In),
            Some(0) => return Some(ZoomClick::Reset),
            _ => {}
        }
    }
    None
}

/// Кнопка-плитка инструмента: иконка сверху, подпись под ней (до двух строк).
fn tool_tile(ui: &mut Ui, tool: Tool, selected: bool, size: Vec2) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();

    let (bg, border, fg) = if selected {
        (C_ACCENT_SOFT, C_ACCENT, Color32::WHITE)
    } else if pressed {
        (C_ACTIVE, C_BORDER, Color32::WHITE)
    } else if hovered {
        (C_TILE_HOVER, C_BORDER, Color32::WHITE)
    } else {
        (C_TILE, Color32::from_rgb(0x2c, 0x30, 0x38), C_TEXT_DIM)
    };
    {
        let p = ui.painter();
        let rad = CornerRadius::same(8);
        p.rect_filled(rect, rad, bg);
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(if selected { 1.4 } else { 1.0 }, border),
            StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.min.y + size.y * 0.30),
            vec2(20.0, 20.0),
        );
        paint_tool_icon(p, tool, icon_rect, fg);
        let wrap_w = (size.x - 4.0).max(20.0);
        let mut galley = p.layout(
            tool.name().to_owned(),
            FontId::proportional(10.0),
            fg,
            wrap_w,
        );
        // Длинное название в две строки — чуть мельче и выше, чтобы не прижаться к краю.
        let mut text_y = rect.min.y + size.y * 0.535;
        if galley.size().y > 15.0 {
            galley = p.layout(
                tool.name().to_owned(),
                FontId::proportional(9.5),
                fg,
                wrap_w,
            );
            text_y = rect.min.y + size.y * 0.495;
        }
        p.galley(
            pos2(rect.center().x - galley.size().x / 2.0, text_y),
            galley,
            fg,
        );
    }

    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.label(
                RichText::new(format!("{}  ·  {}", tool.name(), tool.shortcut()))
                    .strong()
                    .color(C_TEXT),
            );
            ui.label(RichText::new(tool.hint()).size(12.0).color(C_TEXT_DIM));
        })
}

/// Компактная кнопка с иконкой и подписью для панели цветов.
fn mini_button(ui: &mut Ui, icon: Icon, label: &str, width: f32, tooltip: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let bg = if pressed {
        C_ACTIVE
    } else if hovered {
        C_TILE_HOVER
    } else {
        C_TILE
    };
    let fg = if hovered || pressed {
        Color32::WHITE
    } else {
        C_TEXT_DIM
    };
    {
        let p = ui.painter();
        let rad = CornerRadius::same(7);
        p.rect_filled(rect, rad, bg);
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(
                1.0,
                if hovered {
                    Color32::from_white_alpha(34)
                } else {
                    Color32::from_rgb(0x2c, 0x30, 0x38)
                },
            ),
            StrokeKind::Inside,
        );
        let icon_rect = Rect::from_center_size(
            pos2(rect.min.x + 22.0, rect.center().y),
            vec2(14.0, 14.0),
        );
        paint_icon(p, icon, icon_rect, fg);
        p.text(
            pos2(rect.min.x + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            fg,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tooltip)
        .clicked()
}

/// Кнопка-строка в панели параметров (с поддержкой неактивного состояния).
fn panel_button(ui: &mut Ui, label: &str, width: f32, enabled: bool, tooltip: &str) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), sense);
    let hovered = enabled && resp.hovered();
    let pressed = enabled && resp.is_pointer_button_down_on();
    let (bg, border, fg) = if !enabled {
        (
            Color32::from_rgb(0x1e, 0x21, 0x27),
            Color32::from_rgb(0x27, 0x2a, 0x31),
            Color32::from_rgb(0x67, 0x6d, 0x79),
        )
    } else if pressed {
        (C_ACTIVE, C_BORDER, Color32::WHITE)
    } else if hovered {
        (C_TILE_HOVER, Color32::from_white_alpha(34), Color32::WHITE)
    } else {
        (C_TILE, Color32::from_rgb(0x2c, 0x30, 0x38), C_TEXT)
    };
    {
        let p = ui.painter();
        let rad = CornerRadius::same(7);
        p.rect_filled(rect, rad, bg);
        p.rect_stroke(rect, rad, Stroke::new(1.0, border), StrokeKind::Inside);
        let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(12.5), fg);
        p.galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            fg,
        );
    }
    let resp = if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    };
    if tooltip.is_empty() {
        enabled && resp.clicked()
    } else {
        enabled && resp.on_hover_text(tooltip).clicked()
    }
}

/// Контрастный маркер поверх цвета палитры (точка основного / треугольник дополнительного).
fn contrast_on(color: Color32, alpha: u8) -> Color32 {
    if luminance(color) > 150.0 {
        Color32::from_black_alpha(alpha)
    } else {
        Color32::from_white_alpha(alpha)
    }
}

/// Строка параметра: название слева, значение в плашке справа.
fn param_slider(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    step: f32,
    suffix: &str,
    decimals: usize,
) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        let width = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(label).size(12.5).color(C_TEXT_DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let txt = format!("{:.*}{}", decimals, *value, suffix);
                Frame::NONE
                    .fill(C_INPUT_BG)
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(Margin::symmetric(7, 1))
                    .show(ui, |ui| {
                        ui.label(RichText::new(txt).size(12.0).color(C_TEXT));
                    });
            });
        });
        ui.add_space(1.0);
        ui.spacing_mut().slider_width = (width - 8.0).max(60.0);
        ui.spacing_mut().interact_size.y = 16.0;
        let resp = ui.add(
            egui::Slider::new(value, min..=max)
                .step_by(step as f64)
                .show_value(false),
        );
        changed = resp.changed();
    });
    changed
}

/// Пояснение под параметром.
fn hint_text(ui: &mut Ui, text: &str) {
    ui.add(
        egui::Label::new(RichText::new(text).size(11.5).color(C_MUTED)).wrap(),
    );
}

/// Переключатель-плашка с галочкой (вместо стандартного чекбокса).
fn toggle_chip(ui: &mut Ui, id: &str, label: &str, value: &mut bool, width: f32) -> bool {
    let mut changed = false;
    ui.push_id(id, |ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
        let hovered = resp.hovered();
        let active = *value;
        let (bg, border, fg) = if active {
            (
                if hovered { C_TILE_HOVER } else { C_ACCENT_SOFT },
                if hovered { C_ACCENT_HOVER } else { C_ACCENT },
                Color32::WHITE,
            )
        } else if hovered {
            (C_TILE_HOVER, C_BORDER, C_TEXT)
        } else {
            (C_TILE, Color32::from_rgb(0x2c, 0x30, 0x38), C_TEXT_DIM)
        };
        {
            let p = ui.painter();
            let rad = CornerRadius::same(7);
            p.rect_filled(rect, rad, bg);
            p.rect_stroke(rect, rad, Stroke::new(1.0, border), StrokeKind::Inside);
            let box_rect = Rect::from_center_size(
                pos2(rect.min.x + 18.0, rect.center().y),
                vec2(14.0, 14.0),
            );
            if active {
                p.rect_filled(box_rect, CornerRadius::same(4), C_ACCENT);
                paint_icon(p, Icon::Check, box_rect.shrink(2.0), Color32::WHITE);
            } else {
                p.rect_stroke(
                    box_rect,
                    CornerRadius::same(4),
                    Stroke::new(1.4, if hovered { C_TEXT_DIM } else { C_MUTED }),
                    StrokeKind::Inside,
                );
            }
            let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(12.5), fg);
            let max_w = (rect.max.x - (rect.min.x + 33.0) - 6.0).max(10.0);
            let galley = if galley.size().x > max_w {
                p.layout(
                    label.to_owned(),
                    FontId::proportional(12.5),
                    fg,
                    max_w,
                )
            } else {
                galley
            };
            p.galley(
                pos2(
                    rect.min.x + 33.0,
                    rect.center().y - galley.size().y / 2.0,
                ),
                galley,
                fg,
            );
        }
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *value = !*value;
            changed = true;
        }
    });
    changed
}

/// Показатель координаты в строке состояния: «X 403».
fn stat_coord(ui: &mut Ui, label: &str, value: Option<usize>) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        label,
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(12.0),
            color: C_MUTED,
            ..Default::default()
        },
    );
    let txt = match value {
        Some(v) => format!(" {v}"),
        None => " —".to_owned(),
    };
    job.append(
        &txt,
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(12.5),
            color: C_TEXT,
            ..Default::default()
        },
    );
    ui.label(job);
}

/// Заголовок диалога с пояснением.
fn dialog_title(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(
        RichText::new(title)
            .size(17.0)
            .strong()
            .color(C_TEXT),
    );
    if !subtitle.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(subtitle).size(12.5).color(C_TEXT_DIM));
    }
}

/// Поле размера с подписью сверху: плашка ввода с DragValue.
fn size_field(ui: &mut Ui, label: &str, value: &mut u32, suffix: &str) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(label).size(11.5).color(C_MUTED));
        Frame::NONE
            .fill(C_INPUT_BG)
            .stroke(Stroke::new(1.0, C_BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::symmetric(10, 5))
            .show(ui, |ui| {
                ui.spacing_mut().interact_size.y = 22.0;
                let resp = ui.add_sized(
                    [128.0, 22.0],
                    egui::DragValue::new(value)
                        .range(MIN_SIDE..=MAX_SIDE)
                        .speed(4)
                        .suffix(format!(" {suffix}")),
                );
                changed = resp.changed();
            });
    });
    changed
}

/// Кнопка-«пилюля» для быстрых пресетов.
fn pill_button(ui: &mut Ui, label: &str, active: bool) -> bool {
    let font = FontId::proportional(12.0);
    let w = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::WHITE)
        .size()
        .x
        + 24.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w.max(44.0), 28.0), Sense::click());
    let hovered = resp.hovered();
    let (bg, border, fg) = if active {
        (C_ACCENT_SOFT, C_ACCENT, Color32::WHITE)
    } else if hovered {
        (C_TILE_HOVER, C_BORDER, Color32::WHITE)
    } else {
        (C_TILE, C_BORDER, C_TEXT_DIM)
    };
    {
        let p = ui.painter();
        let rad = CornerRadius::same(14);
        p.rect_filled(rect, rad, bg);
        p.rect_stroke(rect, rad, Stroke::new(1.0, border), StrokeKind::Inside);
        let galley = p.layout_no_wrap(label.to_owned(), font, fg);
        p.galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            fg,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Основная (акцентная) кнопка диалога.
fn accent_button(ui: &mut Ui, label: &str, width: f32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let bg = if pressed {
        C_ACCENT_DOWN
    } else if hovered {
        C_ACCENT_HOVER
    } else {
        C_ACCENT
    };
    {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(7), bg);
        let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), Color32::WHITE);
        p.galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            Color32::WHITE,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Обычная (второстепенная) кнопка диалога.
fn secondary_button(ui: &mut Ui, label: &str, width: f32, height: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let bg = if pressed {
        C_ACTIVE
    } else if hovered {
        C_HOVER
    } else {
        C_BTN
    };
    let fg = if hovered || pressed {
        Color32::WHITE
    } else {
        C_TEXT
    };
    {
        let p = ui.painter();
        let rad = CornerRadius::same(7);
        p.rect_filled(rect, rad, bg);
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(
                1.0,
                if hovered {
                    Color32::from_white_alpha(30)
                } else {
                    C_BORDER
                },
            ),
            StrokeKind::Inside,
        );
        let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), fg);
        p.galley(
            pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            fg,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// Нижняя часть диалога: разделитель и кнопки [Отмена] [Основная] справа.
/// Возвращает (подтверждено, отменено).
fn dialog_footer(ui: &mut Ui, primary: &str, cancel: &str) -> (bool, bool) {
    ui.add_space(14.0);
    ui.separator();
    ui.add_space(10.0);
    let mut ok = false;
    let mut no = false;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if accent_button(ui, primary, 112.0, 32.0) {
            ok = true;
        }
        if secondary_button(ui, cancel, 92.0, 32.0) {
            no = true;
        }
    });
    (ok, no)
}

/// Цветовой образец с рамкой и тенью.
fn draw_swatch(p: &egui::Painter, rect: Rect, color: Color32, hovered: bool) {
    p.rect_filled(
        rect.translate(vec2(0.0, 2.0)).expand(1.0),
        CornerRadius::same(6),
        Color32::from_black_alpha(90),
    );
    p.rect_filled(rect, CornerRadius::same(5), color);
    let border = if hovered {
        C_ACCENT_HOVER
    } else {
        Color32::from_white_alpha(70)
    };
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(if hovered { 2.0 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
}

/// Векторные иконки инструментов, нарисованные примитивами egui.
fn paint_tool_icon(p: &egui::Painter, tool: Tool, rect: Rect, color: Color32) {
    let pt = |x: f32, y: f32| {
        pos2(
            rect.min.x + x * rect.width(),
            rect.min.y + y * rect.height(),
        )
    };
    let w = (rect.width() * 0.1).max(1.5);
    let main = Stroke::new(w, color);
    let thin = Stroke::new((w * 0.72).max(1.2), color);
    let none = Stroke::NONE;

    match tool {
        Tool::Select => {
            // Пунктирная рамка выделения.
            let (x0, y0, x1, y1) = (0.10, 0.16, 0.90, 0.84);
            let dashes = |a: Pos2, b: Pos2| {
                for i in 0..3 {
                    let t0 = (i as f32 + 0.12) / 3.0;
                    let t1 = (i as f32 + 0.70) / 3.0;
                    p.line_segment([a.lerp(b, t0), a.lerp(b, t1)], thin);
                }
            };
            dashes(pt(x0, y0), pt(x1, y0));
            dashes(pt(x1, y0), pt(x1, y1));
            dashes(pt(x1, y1), pt(x0, y1));
            dashes(pt(x0, y1), pt(x0, y0));
            // Маленькая стрелка-указатель внутри — «выделить и перетащить».
            let fill = Color32::from_white_alpha(0);
            p.add(Shape::convex_polygon(
                vec![pt(0.34, 0.30), pt(0.34, 0.66), pt(0.45, 0.56), pt(0.54, 0.72), pt(0.62, 0.67), pt(0.53, 0.52), pt(0.68, 0.52)],
                color,
                Stroke::new(0.5, fill),
            ));
        }
        Tool::Lasso => {
            // Незамкнутая петля с «хвостиком».
            let loop_pts: Vec<Pos2> = (0..14)
                .map(|i| {
                    let a = i as f32 / 14.0 * std::f32::consts::TAU;
                    let r = 0.30 + 0.06 * (a * 2.0).sin();
                    pt(0.52 + a.cos() * r * 1.05, 0.44 + a.sin() * r * 0.85)
                })
                .collect();
            p.add(Shape::closed_line(loop_pts, thin));
            p.line_segment([pt(0.42, 0.70), pt(0.30, 0.92)], thin);
        }
        Tool::Spray => {
            // Облачко точек.
            p.circle_filled(pt(0.5, 0.5), w * 0.85, color);
            for &(x, y, r) in &[
                (0.24, 0.30, 0.55),
                (0.72, 0.24, 0.48),
                (0.80, 0.58, 0.55),
                (0.58, 0.80, 0.50),
                (0.26, 0.72, 0.50),
                (0.46, 0.18, 0.40),
                (0.14, 0.52, 0.38),
                (0.86, 0.84, 0.38),
            ] {
                p.circle_filled(pt(x, y), w * r, color);
            }
        }
        Tool::Text => {
            // Буква «T».
            let big = Stroke::new((w * 1.9).max(2.2), color);
            p.line_segment([pt(0.12, 0.16), pt(0.88, 0.16)], big);
            p.line_segment([pt(0.50, 0.16), pt(0.50, 0.90)], big);
            p.line_segment([pt(0.32, 0.90), pt(0.68, 0.90)], Stroke::new(w, color));
        }
        Tool::Curve => {
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    let u = 1.0 - t;
                    pt(
                        u * u * 0.12 + 2.0 * u * t * 0.82 + t * t * 0.88,
                        u * u * 0.80 + 2.0 * u * t * 0.05 + t * t * 0.78,
                    )
                })
                .collect();
            p.add(Shape::line(pts, Stroke::new(w * 1.25, color)));
            p.circle_filled(pt(0.12, 0.80), w * 1.05, color);
            p.circle_filled(pt(0.88, 0.78), w * 1.05, color);
        }
        Tool::RoundedRect => {
            let r = Rect::from_min_max(pt(0.14, 0.24), pt(0.86, 0.76));
            p.rect_stroke(r, CornerRadius::same(6), thin, StrokeKind::Middle);
        }
        Tool::Polygon => {
            // Пятиугольник.
            let mut v = Vec::with_capacity(5);
            for i in 0..5 {
                let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
                v.push(pt(0.5 + a.cos() * 0.36, 0.52 + a.sin() * 0.36));
            }
            p.add(Shape::closed_line(v, thin));
        }
        Tool::Pencil => {
            p.line_segment([pt(0.82, 0.14), pt(0.34, 0.62)], Stroke::new(w * 1.65, color));
            p.add(Shape::convex_polygon(
                vec![pt(0.10, 0.90), pt(0.17, 0.56), pt(0.44, 0.83)],
                color,
                none,
            ));
            p.line_segment([pt(0.25, 0.50), pt(0.50, 0.75)], Stroke::new((w * 0.62).max(1.0), color));
        }
        Tool::Brush => {
            p.line_segment([pt(0.88, 0.10), pt(0.50, 0.48)], Stroke::new(w * 1.8, color));
            p.add(Shape::convex_polygon(
                vec![pt(0.08, 0.92), pt(0.16, 0.60), pt(0.42, 0.86)],
                color,
                none,
            ));
            p.line_segment([pt(0.44, 0.56), pt(0.60, 0.40)], Stroke::new(w * 0.8, color));
        }
        Tool::Eraser => {
            let c = pt(0.5, 0.5);
            let u = vec2(0.707, -0.707);
            let v = vec2(0.707, 0.707);
            let s = rect.width();
            let c1 = c - u * (0.34 * s) - v * (0.16 * s);
            let c2 = c + u * (0.34 * s) - v * (0.16 * s);
            let c3 = c + u * (0.34 * s) + v * (0.16 * s);
            let c4 = c - u * (0.34 * s) + v * (0.16 * s);
            let m1 = c1.lerp(c2, 0.5);
            let m2 = c4.lerp(c3, 0.5);
            p.add(Shape::convex_polygon(vec![c1, m1, m2, c4], color, none));
            p.add(Shape::closed_line(vec![c1, c2, c3, c4], thin));
            p.line_segment([m1, m2], thin);
        }
        Tool::Line => {
            p.line_segment([pt(0.16, 0.84), pt(0.84, 0.16)], Stroke::new(w * 1.5, color));
            p.circle_filled(pt(0.16, 0.84), w * 0.95, color);
            p.circle_filled(pt(0.84, 0.16), w * 0.95, color);
        }
        Tool::Rect => {
            let r = Rect::from_min_max(pt(0.14, 0.24), pt(0.86, 0.76));
            p.rect_stroke(r, CornerRadius::same(2), thin, StrokeKind::Middle);
        }
        Tool::Ellipse => {
            p.circle_stroke(rect.center(), rect.width() * 0.31, thin);
        }
        Tool::Fill => {
            // Капля.
            let c = pt(0.5, 0.63);
            let r = rect.width() * 0.245;
            p.circle_filled(c, r, color);
            p.add(Shape::convex_polygon(
                vec![pt(0.5, 0.08), pt(0.305, 0.52), pt(0.695, 0.52)],
                color,
                none,
            ));
            // Блик.
            p.circle_filled(c - vec2(r * 0.35, r * 0.1), r * 0.24, Color32::from_white_alpha(120));
        }
        Tool::Picker => {
            p.circle_filled(pt(0.74, 0.26), rect.width() * 0.15, color);
            p.line_segment([pt(0.64, 0.36), pt(0.26, 0.74)], Stroke::new(w * 1.9, color));
            p.add(Shape::convex_polygon(
                vec![pt(0.08, 0.92), pt(0.15, 0.68), pt(0.32, 0.85)],
                color,
                none,
            ));
            p.line_segment([pt(0.56, 0.24), pt(0.76, 0.44)], Stroke::new(w * 0.9, color));
        }
    }
    let _ = main;
}

fn preview_shape(canvas: &mut Canvas, st: &ShapeState) {
    canvas.pixels.copy_from_slice(&st.base);
    match st.tool {
        Tool::Line => canvas.draw_line(st.start, st.current, st.width, st.color, st.opacity),
        Tool::Rect => canvas.draw_rect(
            st.start, st.current, st.filled, st.width, st.color, st.opacity,
        ),
        Tool::RoundedRect => canvas.draw_round_rect(
            st.start, st.current, st.radius, st.filled, st.width, st.color, st.opacity,
        ),
        Tool::Ellipse => canvas.draw_ellipse(
            st.start, st.current, st.filled, st.width, st.color, st.opacity,
        ),
        _ => {}
    }
}

fn canvas_point(pos: Pos2, rect: Rect, zoom: f32) -> (f32, f32) {
    ((pos.x - rect.min.x) / zoom, (pos.y - rect.min.y) / zoom)
}

/// Следующая «красивая» ступень масштаба в направлении `dir` (+1 / −1).
fn zoom_step(cur: f32, dir: i32) -> Option<f32> {
    if dir > 0 {
        ZOOM_STEPS
            .iter()
            .copied()
            .find(|&z| z > cur + 0.005)
            .or(Some(MAX_ZOOM))
    } else {
        ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|&z| z < cur - 0.005)
            .or(Some(MIN_ZOOM))
    }
}

fn shortcut(ctx: &Context, key: Key, ctrl: bool, shift: bool) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| match e {
            Event::Key {
                key: k,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } => {
                (*k == key || *physical_key == Some(key))
                    && modifiers.ctrl == ctrl
                    && modifiers.shift == shift
                    && !modifiers.alt
            }
            _ => false,
        })
    })
}

/// События буфера обмена за текущий кадр: (копировать, вырезать, вставить,
/// картинка из `Event::PasteImage`).
///
/// egui-winit 0.38 сам перехватывает Ctrl+C/X/V: для текста приходит
/// `Event::Paste(..)`, для картинки без текста — `Event::PasteImage(..)`,
/// а «сырое» нажатие V при этом не доставляется. Поэтому картинку из
/// события тоже нужно принимать (и она же служит запасным вариантом).
fn clipboard_event(ctx: &Context) -> (bool, bool, bool, Option<Canvas>) {
    ctx.input(|i| {
        let (mut copy, mut cut, mut paste) = (false, false, false);
        let mut image: Option<Canvas> = None;
        for e in &i.events {
            match e {
                Event::Copy => copy = true,
                Event::Cut => cut = true,
                Event::Paste(_) => paste = true,
                Event::PasteImage(img) => {
                    paste = true;
                    if image.is_none() {
                        image = canvas_from_color_image(img);
                    }
                }
                _ => {}
            }
        }
        (copy, cut, paste, image)
    })
}

/// Превратить картинку egui (`ColorImage`, sRGB с премультиплицированной
/// альфой) в непрозрачный холст, наложенный на белый фон.
fn canvas_from_color_image(img: &egui::ColorImage) -> Option<Canvas> {
    let [w, h] = img.resolution();
    let pixels = img.pixels();
    if pixels.len() != w * h {
        return None;
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for px in pixels {
        let [r, g, b, a] = px.to_array();
        if a == 0 || a == 255 {
            rgba.extend_from_slice(&[r, g, b, a]);
        } else {
            // Обратное премультиплицирование.
            let a32 = a as u32;
            let un = |c: u8| ((c as u32 * 255 + a32 / 2) / a32).min(255) as u8;
            rgba.extend_from_slice(&[un(r), un(g), un(b), a]);
        }
    }
    Canvas::from_rgba_over_white(w, h, &rgba)
}

fn key_plain(ctx: &Context, key: Key) -> bool {
    ctx.input(|i| {
        i.events.iter().any(|e| match e {
            Event::Key {
                key: k,
                physical_key,
                pressed: true,
                modifiers,
                ..
            } => {
                (*k == key || *physical_key == Some(key))
                    && !modifiers.ctrl
                    && !modifiers.alt
                    && !modifiers.mac_cmd
                    && !modifiers.command
            }
            _ => false,
        })
    })
}

/// Прочитать файл изображения и превратить его в непрозрачный холст.
fn decode_image(path: &Path) -> Result<Canvas, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| format!("Не удалось открыть файл:\n{}\n\n{e}", path.display()))?
        .with_guessed_format()
        .map_err(|e| format!("Не удалось определить формат файла:\n{}\n\n{e}", path.display()))?;
    let img = reader.decode().map_err(|e| {
        format!(
            "Не удалось прочитать изображение:\n{}\n\n{e}\n\nПоддерживаются форматы PNG, JPEG, BMP, GIF и WebP.",
            path.display()
        )
    })?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w == 0 || h == 0 || w > MAX_SIDE as usize || h > MAX_SIDE as usize {
        return Err(format!(
            "Размер изображения {w} × {h} не поддерживается.\n\
             Максимальный размер холста — {MAX_SIDE} × {MAX_SIDE} пикселей."
        ));
    }
    let rgba = img.to_rgba8();
    Canvas::from_rgba_over_white(w, h, rgba.as_raw())
        .ok_or_else(|| "Не удалось преобразовать изображение в холст.".to_owned())
}

// ----------------------------------------------------------------------
// Недавние файлы (хранятся в %APPDATA%\PaintRS\recent.txt)
// ----------------------------------------------------------------------

fn recent_file() -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|d| PathBuf::from(d).join("PaintRS").join("recent.txt"))
}

fn load_recent() -> Vec<PathBuf> {
    let Some(path) = recent_file() else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .take(RECENT_MAX)
        .collect()
}

fn save_recent(recent: &[PathBuf]) {
    let Some(path) = recent_file() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut text = String::new();
    for p in recent {
        text.push_str(&p.to_string_lossy());
        text.push('\n');
    }
    let _ = std::fs::write(&path, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_bbox_finds_changed_region() {
        let (w, h) = (4, 3);
        let a = vec![0u8; w * h * 4];
        let mut b = a.clone();
        assert_eq!(diff_bbox(&a, &b, w, h), None);
        // Изменены пиксели (1,1), (2,1) и (2,2).
        for &(x, y) in &[(1usize, 1usize), (2, 1), (2, 2)] {
            let i = (y * w + x) * 4;
            b[i] = 255;
        }
        assert_eq!(diff_bbox(&a, &b, w, h), Some((1, 1, 2, 2)));
        // Несовпадение размеров буфера — безопасный отказ.
        assert_eq!(diff_bbox(&a, &b[..8], w, h), None);
    }

    #[test]
    fn region_history_swaps_only_its_rectangle() {
        let mut c = Canvas::new(4, 3, WHITE);
        let mut b = c.pixels.clone();
        b[(1 * 4 + 2) * 4] = 9; // пиксель (2, 1)
        let (x, y, w, h) = diff_bbox(&c.pixels, &b, 4, 3).unwrap();
        assert_eq!((x, y, w, h), (2, 1, 1, 1));
        let entry = HistoryEntry::Region {
            cw: 4,
            ch: 3,
            x,
            y,
            w,
            h,
            pixels: vec![255, 255, 255, 255],
        };
        c.pixels[..].copy_from_slice(&b);
        let back = swap_canvas_with_history(&mut c, entry);
        assert_eq!(c.pixel(2, 1), WHITE);
        // В обратной записи — изменённый пиксель, остальное не тронуто.
        assert_eq!(back.bytes(), 4);
        let again = swap_canvas_with_history(&mut c, back);
        assert_eq!(c.pixel(2, 1), [9, 255, 255, 255]);
        assert_eq!(again.bytes(), 4);
    }

    #[test]
    fn constrain_shape_snaps_to_45_and_square() {
        let s = (10.0, 10.0);
        assert_eq!(
            constrain_shape(Tool::Line, s, (15.0, 12.0), false),
            (15.0, 12.0)
        );
        // Почти горизонтальная линия выпрямляется, длина сохраняется.
        let (x, y) = constrain_shape(Tool::Line, s, (20.0, 12.0), true);
        assert!((y - 10.0).abs() < 1e-3, "{x} {y}");
        assert!((x - (10.0 + 104.0_f32.sqrt())).abs() < 1e-3, "{x} {y}");
        // Диагональ 45° сохраняет длину.
        let (x, y) = constrain_shape(Tool::Line, s, (14.0, 14.0), true);
        assert!((x - y).abs() < 1e-3);
        assert!((x - (10.0 + 4.0)).abs() < 1e-3, "{x} {y}");
        // Прямоугольник и эллипс превращаются в квадрат / круг.
        assert_eq!(
            constrain_shape(Tool::Rect, s, (4.0, 13.0), true),
            (4.0, 16.0)
        );
        assert_eq!(
            constrain_shape(Tool::Ellipse, s, (13.0, 4.0), true),
            (16.0, 4.0)
        );
    }

    #[test]
    fn sel_rect_from_corners_and_intersect() {
        assert_eq!(
            SelRect::from_corners((5.0, 4.0), (1.2, 1.9), 10, 10),
            Some(SelRect {
                x0: 1,
                y0: 1,
                x1: 5,
                y1: 4
            })
        );
        assert_eq!(SelRect::from_corners((2.0, 2.0), (2.0, 2.0), 10, 10), None);
        let r = SelRect::from_corners((-5.0, -5.0), (99.0, 3.0), 10, 10).unwrap();
        assert_eq!((r.x0, r.y0, r.x1, r.y1), (0, 0, 10, 3));
        assert_eq!(
            SelRect::intersect(-2, -2, 4, 4, 10, 10),
            Some(SelRect {
                x0: 0,
                y0: 0,
                x1: 2,
                y1: 2
            })
        );
        assert_eq!(SelRect::intersect(20, 20, 4, 4, 10, 10), None);
        assert!(r.contains(0.0, 0.0) && r.contains(9.9, 2.9) && !r.contains(10.0, 0.0));
    }

    #[test]
    fn encode_canvas_all_formats_load_back() {
        let mut c = Canvas::new(24, 16, WHITE);
        c.fill_region(4, 4, 20, 12, [200, 30, 60, 255]);
        c.fill_region(4, 4, 10, 8, [10, 200, 30, 255]);
        for ext in ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "ico"] {
            let bytes = encode_canvas(&c, ext).unwrap_or_else(|e| panic!("{ext}: {e}"));
            let img = image::load_from_memory(&bytes)
                .unwrap_or_else(|e| panic!("{ext} не читается обратно: {e}"));
            assert_eq!((img.width(), img.height()), (24, 16), "{ext}");
        }
        assert!(encode_canvas(&c, "xyz").is_err());
    }

    #[test]
    fn ico_encoder_downscales_large_canvas_to_fit_256() {
        let mut c = Canvas::new(600, 300, WHITE);
        c.fill_region(0, 0, 300, 300, [255, 0, 0, 255]);
        let bytes = encode_canvas(&c, "ico").unwrap();
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (256, 128));
    }

    #[test]
    fn rasterize_lasso_marks_only_polygon_interior() {
        let pts = [(2.0, 2.0), (18.0, 2.0), (2.0, 18.0)];
        let (sel, l) = rasterize_lasso(&pts, 20, 20).expect("треугольник");
        // Пиксели на самой диагонали (x + y = 20) не входят: граница строгая.
        assert_eq!((sel.x0, sel.y0, sel.x1, sel.y1), (2, 2, 17, 17));
        assert_eq!((l.w, l.h), (15, 15));
        assert!(l.contains(sel, 5.5, 5.5));
        assert!(!l.contains(sel, 16.5, 16.5));
        assert!(l.mask.iter().any(|&m| m == 0));
        assert!(l.mask.iter().any(|&m| m != 0));
        // Вне плотной рамки и за пределами холста выделения нет.
        assert!(!l.contains(sel, 1.0, 1.0));
        assert!(rasterize_lasso(&pts[..2], 20, 20).is_none());
        assert!(rasterize_lasso(&pts, 0, 20).is_none());
    }

    #[test]
    fn curve_points_pass_through_bend_in_the_middle() {
        let pts = curve_points((0.0, 0.0), (10.0, 0.0), (5.0, 6.0));
        assert!(pts.len() >= 16);
        assert_eq!(pts[0], (0.0, 0.0));
        let last = *pts.last().unwrap();
        assert!((last.0 - 10.0).abs() < 1e-3 && last.1.abs() < 1e-3, "{last:?}");
        let mid = pts[pts.len() / 2];
        assert!((mid.0 - 5.0).abs() < 1e-3 && (mid.1 - 6.0).abs() < 1e-3, "{mid:?}");
    }
}
