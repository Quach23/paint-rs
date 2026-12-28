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

use crate::canvas::{Canvas, PaintStroke, Rgba, WHITE};

// ----------------------------------------------------------------------
// Константы оформления
// ----------------------------------------------------------------------

const APP_NAME: &str = "Paint RS";
const MIN_SIDE: u32 = 1;
const MAX_SIDE: u32 = 4096;
const MAX_UNDO_STEPS: usize = 40;
const MAX_UNDO_BYTES: usize = 256 * 1024 * 1024;
const MIN_ZOOM: f32 = 0.02;
const MAX_ZOOM: f32 = 32.0;
const ZOOM_STEPS: [f32; 22] = [
    0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0,
    16.0, 24.0, 32.0,
];

const C_BG: Color32 = Color32::from_rgb(0x1c, 0x1e, 0x22);
const C_BG_PANEL: Color32 = Color32::from_rgb(0x22, 0x24, 0x29);
const C_WORKSPACE: Color32 = Color32::from_rgb(0x2a, 0x2d, 0x33);
const C_INPUT_BG: Color32 = Color32::from_rgb(0x17, 0x19, 0x1c);
const C_BTN: Color32 = Color32::from_rgb(0x2d, 0x30, 0x37);
const C_HOVER: Color32 = Color32::from_rgb(0x3a, 0x3e, 0x47);
const C_ACTIVE: Color32 = Color32::from_rgb(0x45, 0x4a, 0x55);
const C_BORDER: Color32 = Color32::from_rgb(0x3b, 0x3f, 0x48);
const C_ACCENT: Color32 = Color32::from_rgb(0x3b, 0x82, 0xf6);
const C_ACCENT_HOVER: Color32 = Color32::from_rgb(0x57, 0x93, 0xf8);
const C_TEXT: Color32 = Color32::from_rgb(0xe8, 0xea, 0xee);
const C_TEXT_DIM: Color32 = Color32::from_rgb(0xb6, 0xbb, 0xc5);
const C_MUTED: Color32 = Color32::from_rgb(0x8b, 0x92, 0x9f);
const C_OK: Color32 = Color32::from_rgb(0x6e, 0xd3, 0x8f);
const C_DANGER: Color32 = Color32::from_rgb(0xf8, 0x71, 0x71);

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
    Pencil,
    Brush,
    Eraser,
    Line,
    Rect,
    Ellipse,
    Fill,
    Picker,
}

impl Tool {
    const ALL: [Tool; 8] = [
        Tool::Pencil,
        Tool::Brush,
        Tool::Eraser,
        Tool::Line,
        Tool::Rect,
        Tool::Ellipse,
        Tool::Fill,
        Tool::Picker,
    ];

    fn name(self) -> &'static str {
        match self {
            Tool::Pencil => "Карандаш",
            Tool::Brush => "Кисть",
            Tool::Eraser => "Ластик",
            Tool::Line => "Линия",
            Tool::Rect => "Прямоугольник",
            Tool::Ellipse => "Эллипс",
            Tool::Fill => "Заливка",
            Tool::Picker => "Пипетка",
        }
    }

    fn key(self) -> Key {
        match self {
            Tool::Pencil => Key::P,
            Tool::Brush => Key::B,
            Tool::Eraser => Key::E,
            Tool::Line => Key::L,
            Tool::Rect => Key::R,
            Tool::Ellipse => Key::O,
            Tool::Fill => Key::F,
            Tool::Picker => Key::I,
        }
    }

    fn shortcut(self) -> &'static str {
        match self.key() {
            Key::P => "P",
            Key::B => "B",
            Key::E => "E",
            Key::L => "L",
            Key::R => "R",
            Key::O => "O",
            Key::F => "F",
            Key::I => "I",
            _ => "",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Tool::Pencil => "ЛКМ — основной цвет, ПКМ — дополнительный. Рисует линию в 1 пиксель без сглаживания.",
            Tool::Brush => "ЛКМ — основной цвет, ПКМ — дополнительный. Размер и непрозрачность — слева.",
            Tool::Eraser => "Стирает к белому фону. Размер и непрозрачность — слева.",
            Tool::Line => "Потяните мышь, чтобы провести отрезок. Толщина — «Размер».",
            Tool::Rect => "Потяните мышь от угла к углу. «Заливать фигуру» — сплошной или контурный.",
            Tool::Ellipse => "Потяните мышь, чтобы вписать эллипс в прямоугольник.",
            Tool::Fill => "Клик заливает замкнутую область. «Допуск» помогает захватить сглаженные края.",
            Tool::Picker => "Клик по холсту берёт цвет в основной (ЛКМ) или дополнительный (ПКМ).",
        }
    }

    /// Использует ли инструмент параметр «Размер».
    fn uses_size(self) -> bool {
        matches!(
            self,
            Tool::Brush | Tool::Eraser | Tool::Line | Tool::Rect | Tool::Ellipse
        )
    }

    /// Использует ли инструмент параметр «Непрозрачность».
    fn uses_opacity(self) -> bool {
        !matches!(self, Tool::Fill | Tool::Picker)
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
    /// Пиксели холста до начала фигуры (для предпросмотра и отмены).
    base: Vec<u8>,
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

    undo: VecDeque<Vec<u8>>,
    redo: Vec<Vec<u8>>,
    undo_bytes: usize,

    path: Option<PathBuf>,
    modified: bool,
    title_cache: String,

    new_dialog: Option<NewDialog>,
    error: Option<String>,
    confirm_exit: bool,
    force_close: bool,
    about_open: bool,
    toast: Option<(String, f64)>,
}

impl PaintApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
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
            undo: VecDeque::new(),
            redo: Vec::new(),
            undo_bytes: 0,
            path: None,
            modified: false,
            title_cache: String::new(),
            new_dialog: None,
            error: None,
            confirm_exit: false,
            force_close: false,
            about_open: false,
            toast: None,
        }
    }

    // ------------------------------------------------------------------
    // Сервисные методы
    // ------------------------------------------------------------------

    fn modal_open(&self) -> bool {
        self.new_dialog.is_some() || self.error.is_some() || self.confirm_exit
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

    fn push_undo(&mut self, snapshot: Vec<u8>) {
        self.undo_bytes += snapshot.len();
        self.undo.push_back(snapshot);
        self.redo.clear();
        while self.undo.len() > MAX_UNDO_STEPS
            || (self.undo_bytes > MAX_UNDO_BYTES && self.undo.len() > 1)
        {
            if let Some(old) = self.undo.pop_front() {
                self.undo_bytes = self.undo_bytes.saturating_sub(old.len());
            }
        }
        self.modified = true;
    }

    fn undo(&mut self) {
        if self.action.is_some() {
            return;
        }
        if let Some(prev) = self.undo.pop_back() {
            self.undo_bytes = self.undo_bytes.saturating_sub(prev.len());
            let cur = std::mem::replace(&mut self.canvas.pixels, prev);
            self.redo.push(cur);
            self.modified = true;
            self.dirty_tex = true;
        }
    }

    fn redo(&mut self) {
        if self.action.is_some() {
            return;
        }
        if let Some(next) = self.redo.pop() {
            let cur = std::mem::replace(&mut self.canvas.pixels, next);
            self.undo_bytes += cur.len();
            self.undo.push_back(cur);
            self.modified = true;
            self.dirty_tex = true;
        }
    }

    fn clear_canvas(&mut self) {
        if self.action.is_some() {
            return;
        }
        let base = self.canvas.pixels.clone();
        self.canvas.fill(WHITE);
        self.push_undo(base);
        self.dirty_tex = true;
    }

    fn fill_all_with_primary(&mut self) {
        if self.action.is_some() {
            return;
        }
        let base = self.canvas.pixels.clone();
        self.canvas.fill(to_rgba(self.primary));
        self.push_undo(base);
        self.dirty_tex = true;
    }

    fn swap_colors(&mut self) {
        std::mem::swap(&mut self.primary, &mut self.secondary);
    }

    fn reset_colors(&mut self) {
        self.primary = Color32::from_rgb(0x18, 0x18, 0x1c);
        self.secondary = Color32::WHITE;
    }

    // ------------------------------------------------------------------
    // Документ и файлы
    // ------------------------------------------------------------------

    fn new_document(&mut self, ctx: &Context, width: u32, height: u32) {
        let w = width.clamp(MIN_SIDE, MAX_SIDE) as usize;
        let h = height.clamp(MIN_SIDE, MAX_SIDE) as usize;
        self.canvas = Canvas::new(w, h, WHITE);
        self.clear_history();
        self.action = None;
        self.panning = false;
        self.path = None;
        self.modified = false;
        self.pending_fit = true;
        self.dirty_tex = true;
        self.toast = None;
        ctx.request_repaint();
    }

    fn open_new_dialog(&mut self) {
        if self.action.is_some() {
            return;
        }
        self.new_dialog = Some(NewDialog {
            width: (self.canvas.width as u32).clamp(MIN_SIDE, MAX_SIDE),
            height: (self.canvas.height as u32).clamp(MIN_SIDE, MAX_SIDE),
        });
    }

    fn open_dialog(&mut self, ctx: &Context) {
        if self.action.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new()
            .set_title("Открыть изображение")
            .add_filter("Изображения", &["png", "jpg", "jpeg", "bmp", "gif", "webp"])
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
                let w = canvas.width;
                let h = canvas.height;
                self.canvas = canvas;
                self.clear_history();
                self.action = None;
                self.panning = false;
                self.path = Some(path.to_path_buf());
                self.modified = false;
                self.pending_fit = true;
                self.dirty_tex = true;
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
        if let Some(path) = self.path.clone() {
            self.save_to(ctx, &path);
        } else {
            self.save_as_dialog(ctx);
        }
    }

    fn save_as_dialog(&mut self, ctx: &Context) {
        if self.action.is_some() {
            return;
        }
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

    fn save_to(&mut self, ctx: &Context, path: &Path) {
        match self.write_image(path) {
            Ok(()) => {
                self.path = Some(path.to_path_buf());
                self.modified = false;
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
        let (w, h) = (self.canvas.width as u32, self.canvas.height as u32);
        match ext.as_str() {
            "png" => {
                let file = std::fs::File::create(path)
                    .map_err(|e| format!("Не удалось создать файл:\n{}\n\n{e}", path.display()))?;
                let enc = image::codecs::png::PngEncoder::new(std::io::BufWriter::new(file));
                enc.write_image(&self.canvas.pixels, w, h, ExtendedColorType::Rgba8)
                    .map_err(|e| format!("Ошибка кодирования PNG: {e}"))
            }
            "jpg" | "jpeg" => {
                let file = std::fs::File::create(path)
                    .map_err(|e| format!("Не удалось создать файл:\n{}\n\n{e}", path.display()))?;
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                    std::io::BufWriter::new(file),
                    92,
                );
                enc.encode(&self.canvas.to_rgb(), w, h, ExtendedColorType::Rgb8)
                    .map_err(|e| format!("Ошибка кодирования JPEG: {e}"))
            }
            "bmp" => {
                let img = image::RgbImage::from_raw(w, h, self.canvas.to_rgb())
                    .ok_or_else(|| "Не удалось подготовить BMP".to_owned())?;
                img.save_with_format(path, image::ImageFormat::Bmp)
                    .map_err(|e| format!("Ошибка сохранения BMP: {e}"))
            }
            other => Err(format!(
                "Формат «.{other}» не поддерживается.\nСохраните рисунок как PNG, JPEG или BMP."
            )),
        }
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
                    }
                    Tool::Line | Tool::Rect | Tool::Ellipse => {
                        let st = ShapeState {
                            tool: self.tool,
                            start: cp,
                            current: cp,
                            color,
                            opacity: self.opacity,
                            width: self.size,
                            filled: self.filled,
                            base: self.canvas.pixels.clone(),
                        };
                        preview_shape(&mut self.canvas, &st);
                        self.dirty_tex = true;
                        self.action = Some(ActiveAction {
                            primary,
                            kind: ActionKind::Shape(st),
                        });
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
                        if cp != st.current {
                            st.current = cp;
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
                self.tool = tool;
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

            ui.menu_button("Файл", |ui| {
                ui.set_min_width(240.0);
                if menu_item(ui, "Создать…", "Ctrl+N").clicked() {
                    self.open_new_dialog();
                    ui.close();
                }
                if menu_item(ui, "Открыть…", "Ctrl+O").clicked() {
                    self.open_dialog(ui.ctx());
                    ui.close();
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
                ui.separator();
                if menu_item(ui, "Выход", "").clicked() {
                    self.request_exit(ui.ctx());
                    ui.close();
                }
            });

            ui.menu_button("Правка", |ui| {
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
                if menu_item(ui, "Очистить холст (белый)", "").clicked() {
                    self.clear_canvas();
                    ui.close();
                }
                if menu_item(ui, "Залить основным цветом", "").clicked() {
                    self.fill_all_with_primary();
                    ui.close();
                }
            });

            ui.menu_button("Вид", |ui| {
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

            ui.menu_button("Справка", |ui| {
                ui.set_min_width(200.0);
                if menu_item(ui, "О программе и клавиши", "").clicked() {
                    self.about_open = true;
                    ui.close();
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);

            if bar_button(ui, "Отменить", !self.undo.is_empty(), "Отменить последнее действие (Ctrl+Z)") {
                self.undo();
            }
            if bar_button(ui, "Повторить", !self.redo.is_empty(), "Повторить отменённое действие (Ctrl+Y)") {
                self.redo();
            }
            if bar_button(ui, "Очистить", true, "Залить холст белым цветом") {
                self.clear_canvas();
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if bar_button(ui, "По размеру", true, "Вписать холст в окно") {
                    self.view_request = Some(ViewRequest::Fit);
                }
                ui.add_space(4.0);
                if bar_button(ui, "+", true, "Приблизить (Ctrl+колесо мыши вверх)") {
                    self.view_request = Some(ViewRequest::ZoomIn);
                }
                let zoom_txt = format!("{}%", (self.zoom * 100.0).round().max(1.0) as i32);
                if bar_button(ui, &zoom_txt, true, "Установить масштаб 100 % (Ctrl+0)") {
                    self.view_request = Some(ViewRequest::ActualSize);
                }
                if bar_button(ui, "−", true, "Отдалить (Ctrl+колесо мыши вниз)") {
                    self.view_request = Some(ViewRequest::ZoomOut);
                }
            });
        });
    }

    // ------------------------------------------------------------------
    // Левая панель
    // ------------------------------------------------------------------

    fn left_panel_ui(&mut self, ui: &mut Ui) {
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.add_space(2.0);
            section_title(ui, "ИНСТРУМЕНТЫ");
            for tool in Tool::ALL {
                let selected = self.tool == tool;
                if tool_button(ui, tool, selected, ui.available_width()) {
                    self.tool = tool;
                }
                ui.add_space(4.0);
            }

            ui.add_space(6.0);
            section_title(ui, "ЦВЕТА");
            self.colors_ui(ui);

            ui.add_space(12.0);
            section_title(ui, "ПАРАМЕТРЫ");
            self.params_ui(ui);
            ui.add_space(10.0);
        });
    }

    fn colors_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            self.swatches_ui(ui);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let w = ui.available_width().max(70.0);
                if ui
                    .add_sized([w, 25.0], egui::Button::new(RichText::new("Поменять").size(12.5)))
                    .on_hover_text("Поменять основной и дополнительный цвета (X)")
                    .clicked()
                {
                    self.swap_colors();
                }
                if ui
                    .add_sized([w, 25.0], egui::Button::new(RichText::new("Сброс").size(12.5)))
                    .on_hover_text("Чёрный — основной, белый — дополнительный")
                    .clicked()
                {
                    self.reset_colors();
                }
            });
        });

        ui.add_space(8.0);
        self.palette_ui(ui);
    }

    fn swatches_ui(&mut self, ui: &mut Ui) {
        let (area_rect, _) = ui.allocate_exact_size(vec2(80.0, 58.0), Sense::hover());
        let sec_rect = Rect::from_min_size(area_rect.min + vec2(36.0, 20.0), vec2(40.0, 40.0));
        let pri_rect = Rect::from_min_size(area_rect.min + vec2(2.0, 2.0), vec2(40.0, 40.0));

        let pri_resp = ui.interact(pri_rect, ui.scope_id().with("primary_swatch"), Sense::click());
        let sec_resp = ui.interact(sec_rect, ui.scope_id().with("secondary_swatch"), Sense::click());

        {
            let p = ui.painter();
            draw_swatch(p, sec_rect, self.secondary, sec_resp.hovered());
            draw_swatch(p, pri_rect, self.primary, pri_resp.hovered());
        }

        let pri_resp = pri_resp.on_hover_text("Основной цвет (ЛКМ)\nНажмите, чтобы открыть палитру");
        let sec_resp = sec_resp.on_hover_text("Дополнительный цвет (ПКМ)\nНажмите, чтобы открыть палитру");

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
        let gap = 3.0;
        let cell = ((ui.available_width() - gap * 7.0) / 8.0).floor().max(16.0);
        for row in 0..4 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..8 {
                    let color = PALETTE[row * 8 + col];
                    let (rect, resp) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                    {
                        let p = ui.painter();
                        p.rect_filled(rect, CornerRadius::same(4), color);
                        let (stroke_w, stroke_c) = if resp.hovered() {
                            (1.8, Color32::WHITE)
                        } else {
                            (1.0, Color32::from_white_alpha(36))
                        };
                        p.rect_stroke(
                            rect,
                            CornerRadius::same(4),
                            Stroke::new(stroke_w, stroke_c),
                            StrokeKind::Inside,
                        );
                        if color == self.primary || color == self.secondary {
                            let dot = if luminance(color) > 150.0 {
                                Color32::from_black_alpha(170)
                            } else {
                                Color32::from_white_alpha(220)
                            };
                            p.circle_filled(rect.center(), (cell * 0.17).max(2.0), dot);
                        }
                    }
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

        if tool.uses_size() {
            any = true;
            ui.label(RichText::new("Размер кисти / линии").size(12.0).color(C_TEXT_DIM));
            ui.add_space(2.0);
            ui.add(
                egui::Slider::new(&mut self.size, 1.0..=200.0)
                    .integer()
                    .suffix(" px"),
            );
            ui.add_space(4.0);
        }

        if tool.uses_opacity() {
            any = true;
            ui.label(RichText::new("Непрозрачность").size(12.0).color(C_TEXT_DIM));
            ui.add_space(2.0);
            let mut pct = (self.opacity * 100.0).round() as u32;
            if ui
                .add(egui::Slider::new(&mut pct, 1..=100).suffix(" %"))
                .changed()
            {
                self.opacity = pct as f32 / 100.0;
            }
            ui.add_space(4.0);
        }

        if tool == Tool::Fill {
            any = true;
            ui.label(RichText::new("Допуск цвета").size(12.0).color(C_TEXT_DIM));
            ui.add_space(2.0);
            let mut tol = self.tolerance_pct;
            ui.add(egui::Slider::new(&mut tol, 0..=100).suffix(" %"));
            self.tolerance_pct = tol.min(100);
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Чем выше допуск, тем больше близких оттенков захватит заливка — удобно для сглаженных краёв.",
                )
                .size(11.0)
                .color(C_MUTED),
            );
        }

        if matches!(tool, Tool::Rect | Tool::Ellipse) {
            any = true;
            ui.add_space(2.0);
            ui.checkbox(&mut self.filled, RichText::new("Заливать фигуру").size(13.0));
        }

        if !any {
            ui.label(
                RichText::new("У этого инструмента нет дополнительных параметров.")
                    .size(12.0)
                    .color(C_MUTED),
            );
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
                    ui.label(RichText::new(msg).size(12.0).color(C_OK));
                    shown_toast = true;
                } else {
                    self.toast = None;
                }
            }
            if !shown_toast {
                ui.label(
                    RichText::new(format!("{} — {}", self.tool.name(), self.tool.hint()))
                        .size(12.0)
                        .color(C_MUTED),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.label(
                    RichText::new(format!("{}%", (self.zoom * 100.0).round().max(1.0) as i32))
                        .size(12.0)
                        .color(C_TEXT_DIM),
                );
                ui.label(
                    RichText::new(format!("{} × {}", self.canvas.width, self.canvas.height))
                        .size(12.0)
                        .color(C_MUTED),
                );
                if let Some((x, y)) = self.hover_pixel {
                    ui.label(
                        RichText::new(format!("X: {x}   Y: {y}"))
                            .size(12.0)
                            .color(C_TEXT_DIM),
                    );
                } else {
                    ui.label(RichText::new("X: —   Y: —").size(12.0).color(C_MUTED));
                }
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
            self.process_canvas_input(canvas_rect, &ptr, over_canvas_layer);
        }

        // ----- Отрисовка -----
        let painter = ui.painter_at(vp);

        // Тень и подложка под холст.
        let shadow_rect = canvas_rect.translate(vec2(0.0, 6.0)).expand(4.0);
        painter.rect_filled(shadow_rect, CornerRadius::same(4), Color32::from_black_alpha(64));
        painter.rect_filled(
            canvas_rect.expand(1.0),
            CornerRadius::same(1),
            Color32::from_black_alpha(90),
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
            let cursor = if self.panning {
                CursorIcon::Grabbing
            } else if self.space_down && over_vp {
                CursorIcon::Grab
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
                ui.set_width(380.0);
                ui.label(RichText::new("Новый рисунок").size(17.0).strong().color(C_TEXT));
                ui.add_space(8.0);
                ui.label(RichText::new("Размер холста в пикселях:").color(C_TEXT_DIM));

                egui::Grid::new("new_size_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Ширина:");
                        ui.add(
                            egui::DragValue::new(&mut dlg.width)
                                .range(MIN_SIDE..=MAX_SIDE)
                                .speed(4),
                        );
                        ui.end_row();
                        ui.label("Высота:");
                        ui.add(
                            egui::DragValue::new(&mut dlg.height)
                                .range(MIN_SIDE..=MAX_SIDE)
                                .speed(4),
                        );
                        ui.end_row();
                    });

                ui.add_space(8.0);
                ui.label(RichText::new("Быстрый выбор:").size(12.0).color(C_MUTED));
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    let presets: [(u32, u32, &str); 6] = [
                        (640, 480, "640 × 480"),
                        (800, 600, "800 × 600"),
                        (1280, 800, "1280 × 800"),
                        (1920, 1080, "1920 × 1080"),
                        (2560, 1440, "2560 × 1440"),
                        (3840, 2160, "4K UHD"),
                    ];
                    for (w, h, name) in presets {
                        if ui.button(name).clicked() {
                            dlg.width = w;
                            dlg.height = h;
                        }
                    }
                });

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Создать").strong().color(Color32::WHITE))
                                .fill(C_ACCENT)
                                .min_size(vec2(110.0, 30.0)),
                        )
                        .clicked()
                    {
                        create = true;
                    }
                    if ui
                        .add(egui::Button::new("Отмена").min_size(vec2(90.0, 30.0)))
                        .clicked()
                    {
                        cancel = true;
                    }
                    ui.label(
                        RichText::new(format!("до {MAX_SIDE} × {MAX_SIDE}"))
                            .size(11.0)
                            .color(C_MUTED),
                    );
                });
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

    fn show_error_dialog(&mut self, ctx: &Context) {
        let Some(msg) = self.error.clone() else {
            return;
        };
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("error_modal"))
            .frame(dialog_frame(ctx))
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("!").size(22.0).strong().color(C_DANGER));
                    ui.label(RichText::new("Что-то пошло не так").size(16.0).strong().color(C_TEXT));
                });
                ui.add_space(8.0);
                ui.label(RichText::new(&msg).size(13.0).color(C_TEXT_DIM));
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("Понятно").min_size(vec2(100.0, 30.0)))
                        .clicked()
                    {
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
                ui.set_width(400.0);
                ui.label(
                    RichText::new("Выйти из Paint RS?")
                        .size(16.0)
                        .strong()
                        .color(C_TEXT),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("В рисунке есть несохранённые изменения.")
                        .size(13.0)
                        .color(C_TEXT_DIM),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Сохранить").strong().color(Color32::WHITE))
                                .fill(C_ACCENT)
                                .min_size(vec2(108.0, 30.0)),
                        )
                        .clicked()
                    {
                        choice = 1;
                    }
                    if ui
                        .add(egui::Button::new("Не сохранять").min_size(vec2(108.0, 30.0)))
                        .clicked()
                    {
                        choice = 2;
                    }
                    if ui
                        .add(egui::Button::new("Отмена").min_size(vec2(84.0, 30.0)))
                        .clicked()
                    {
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
                ui.set_max_width(520.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(APP_NAME).size(20.0).strong().color(C_TEXT));
                    ui.label(
                        RichText::new(format!("версия {}", env!("CARGO_PKG_VERSION")))
                            .size(12.0)
                            .color(C_MUTED),
                    );
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Растровый графический редактор на Rust (egui / eframe).")
                        .size(13.0)
                        .color(C_TEXT_DIM),
                );
                ui.add_space(12.0);
                ui.label(RichText::new("Горячие клавиши").size(13.0).strong().color(C_TEXT));
                ui.add_space(4.0);
                egui::Grid::new("about_keys")
                    .num_columns(2)
                    .spacing([18.0, 5.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for (k, v) in [
                            ("P / B / E", "Карандаш / кисть / ластик"),
                            ("L / R / O", "Линия / прямоугольник / эллипс"),
                            ("F / I", "Заливка / пипетка"),
                            ("X", "Поменять основной и дополнительный цвета"),
                            ("[ и ]", "Уменьшить / увеличить размер"),
                            ("Ctrl+Z, Ctrl+Y", "Отменить / повторить"),
                            ("Ctrl+N, Ctrl+O", "Новый рисунок / открыть"),
                            ("Ctrl+S, Ctrl+Shift+S", "Сохранить / сохранить как"),
                            ("Ctrl+колесо", "Масштаб к курсору"),
                            ("Ctrl+0, Ctrl+±", "100 %, приблизить / отдалить"),
                            ("Колесо, Shift+колесо", "Прокрутка по вертикали / горизонтали"),
                            ("Пробел+ЛКМ, СКМ", "Перемещение по холсту"),
                        ] {
                            ui.label(RichText::new(k).strong().size(12.5).color(C_TEXT));
                            ui.label(RichText::new(v).size(12.5).color(C_TEXT_DIM));
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "ЛКМ рисует основным цветом, ПКМ — дополнительным. \
                         Форматы: PNG, JPEG, BMP (открываются также GIF и WebP).",
                    )
                    .size(12.0)
                    .color(C_MUTED),
                );
                ui.add_space(12.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new("Закрыть").min_size(vec2(100.0, 30.0)))
                        .clicked()
                    {
                        open = false;
                    }
                });
            });
        if !open || modal.should_close() {
            self.about_open = false;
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
        self.handle_shortcuts(&ctx);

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
            .exact_size(236.0)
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
        self.sync_texture(&ctx);
        self.update_title(&ctx);
    }
}

// ----------------------------------------------------------------------
// Свободные функции: тема, шрифты, иконки, виджеты
// ----------------------------------------------------------------------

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
    ui.add_space(6.0);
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

/// Плоская кнопка для верхней панели.
fn bar_button(ui: &mut Ui, label: &str, enabled: bool, tooltip: &str) -> bool {
    let text = RichText::new(label).size(13.0);
    let resp = ui.add_enabled(
        enabled,
        egui::Button::new(text).min_size(vec2(0.0, 26.0)),
    );
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip).clicked()
    } else {
        resp.clicked()
    }
}

/// Кнопка инструмента: иконка + название + подсказка сочетания клавиш.
fn tool_button(ui: &mut Ui, tool: Tool, selected: bool, width: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let hovered = response.hovered();
    let (bg, fg, sub) = if selected {
        (C_ACCENT, Color32::WHITE, Color32::from_white_alpha(200))
    } else if hovered {
        (C_HOVER, Color32::WHITE, C_TEXT_DIM)
    } else {
        (Color32::from_rgb(0x27, 0x2a, 0x30), C_TEXT_DIM, C_MUTED)
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), bg);
    if selected {
        p.rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0, Color32::from_white_alpha(40)),
            StrokeKind::Inside,
        );
    }
    let icon_rect = Rect::from_center_size(pos2(rect.min.x + 22.0, rect.center().y), vec2(20.0, 20.0));
    paint_tool_icon(p, tool, icon_rect, fg);
    p.text(
        pos2(rect.min.x + 42.0, rect.center().y),
        Align2::LEFT_CENTER,
        tool.name(),
        FontId::proportional(13.5),
        fg,
    );
    p.text(
        pos2(rect.max.x - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        tool.shortcut(),
        FontId::proportional(11.0),
        sub,
    );
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(format!("{} ({})", tool.name(), tool.shortcut()))
        .clicked()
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
