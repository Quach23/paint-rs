//! Растровый холст и все примитивы рисования.
//!
//! Холст хранится как RGBA8 (4 байта на пиксель, альфа всегда 255).
//! Координаты рисования — непрерывные, в пикселях холста: пиксель `(x, y)`
//! занимает квадрат `[x, x+1) × [y, y+1)`, его центр — `(x + 0.5, y + 0.5)`.
//! Это позволяет получать сглаженные края у кистей и фигур.

pub type Rgba = [u8; 4];

pub const WHITE: Rgba = [255, 255, 255, 255];

/// Линейное смешивание двух цветов: `a` — непрозрачность источника (0..=255).
#[inline]
pub fn blend_channel(dst: u8, src: u8, a: u32) -> u8 {
    ((dst as u32 * (255 - a) + src as u32 * a + 127) / 255) as u8
}

/// Наложить `src` с непрозрачностью `a` (0..=255) на пиксель `dst` (RGBA).
#[inline]
pub fn blend_rgba(dst: &mut [u8], src: Rgba, a: u32) {
    if a == 0 {
        return;
    }
    if a >= 255 {
        dst[..4].copy_from_slice(&src);
        return;
    }
    dst[0] = blend_channel(dst[0], src[0], a);
    dst[1] = blend_channel(dst[1], src[1], a);
    dst[2] = blend_channel(dst[2], src[2], a);
    dst[3] = blend_channel(dst[3], src[3], a);
}

/// Перевести долю покрытия и общую непрозрачность в 0..=255.
#[inline]
fn alpha_byte(coverage: f32, opacity: f32) -> u32 {
    (coverage.clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u32
}

/// Пересечение дробного прямоугольника с холстом, в целых пиксельных координатах.
fn clamp_bbox(c: &Canvas, x0: f32, y0: f32, x1: f32, y1: f32) -> Option<(i32, i32, i32, i32)> {
    let w = c.width as f32;
    let h = c.height as f32;
    if !(x1 >= 0.0 && y1 >= 0.0 && x0 < w && y0 < h) {
        return None;
    }
    let xa = (x0.floor().max(0.0) as i32).min(c.width as i32 - 1);
    let ya = (y0.floor().max(0.0) as i32).min(c.height as i32 - 1);
    let xb = (x1.ceil().min(w) as i32 - 1).max(0);
    let yb = (y1.ceil().min(h) as i32 - 1).max(0);
    if xa > xb || ya > yb {
        return None;
    }
    Some((xa, ya, xb, yb))
}

/// Квадрат расстояния со знаком до прямоугольника с полуразмерами `hx`, `hy`.
#[inline]
fn sd_box(px: f32, py: f32, hx: f32, hy: f32) -> f32 {
    let qx = px.abs() - hx;
    let qy = py.abs() - hy;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0)
}

/// Приближённое расстояние со знаком до эллипса (отрицательное внутри).
#[inline]
fn sd_ellipse(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let nx = dx / rx;
    let ny = dy / ry;
    let f = (nx * nx + ny * ny).sqrt();
    if f < 1e-4 {
        return -rx.min(ry);
    }
    let gx = dx / (rx * rx);
    let gy = dy / (ry * ry);
    let grad = (gx * gx + gy * gy).sqrt() / f;
    if grad < 1e-6 {
        return -rx.min(ry);
    }
    // Расстояние ≈ (f - 1) / |∇f| — поправка на градиент даёт примерно
    // одинаковую толщину сглаживания по всему контуру, а не только по осям.
    (f - 1.0) / grad
}

#[inline]
fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 1e-12 {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let qx = ax + t * dx - px;
    let qy = ay + t * dy - py;
    (qx * qx + qy * qy).sqrt()
}

/// Растровое изображение в памяти.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    /// RGBA8, длина = `width * height * 4`.
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(width: usize, height: usize, fill: Rgba) -> Self {
        let width = width.max(1);
        let height = height.max(1);
        let mut pixels = Vec::with_capacity(width * height * 4);
        for _ in 0..width * height {
            pixels.extend_from_slice(&fill);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Пиксель по индексу (x, y); паника, если вне границ.
    #[inline]
    pub fn pixel(&self, x: usize, y: usize) -> Rgba {
        let i = (y * self.width + x) * 4;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }

    /// Наложить цвет на пиксель с непрозрачностью `a` (0..=255).
    #[inline]
    pub fn blend_at(&mut self, x: i32, y: i32, color: Rgba, a: u32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let i = (y as usize * self.width + x as usize) * 4;
        blend_rgba(&mut self.pixels[i..i + 4], color, a);
    }

    pub fn fill(&mut self, color: Rgba) {
        for px in self.pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&color);
        }
    }

    /// Загрузить RGBA-буфер (например, из PNG), наложив прозрачность на белый фон.
    /// Возвращает `None`, если размер буфера не совпадает.
    pub fn from_rgba_over_white(width: usize, height: usize, rgba: &[u8]) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() != width * height * 4 {
            return None;
        }
        let mut pixels = Vec::with_capacity(width * height * 4);
        for px in rgba.chunks_exact(4) {
            let a = px[3] as u32;
            let r = blend_channel(255, px[0], a);
            let g = blend_channel(255, px[1], a);
            let b = blend_channel(255, px[2], a);
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
        Some(Self {
            width,
            height,
            pixels,
        })
    }

    /// Копия пикселей в RGB (для JPEG).
    pub fn to_rgb(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.width * self.height * 3);
        for px in self.pixels.chunks_exact(4) {
            out.extend_from_slice(&px[..3]);
        }
        out
    }

    // ------------------------------------------------------------------
    // Ластик/кисть/карандаш
    // ------------------------------------------------------------------

    /// Линия толщиной 1 пиксель без сглаживания — «карандаш».
    pub fn draw_line_1px(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Rgba, opacity: f32) {
        let a = (opacity.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
        if a == 0 {
            return;
        }
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        let (mut x, mut y) = (x0, y0);
        loop {
            if x >= 0 && y >= 0 && x < self.width as i64 && y < self.height as i64 {
                self.blend_at(x as i32, y as i32, color, a);
            }
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Круглый «оттиск» кисти с мягким сглаженным краем (только для одиночного
    /// наложения, без накопления непрозрачности).
    #[allow(dead_code)] // используется в модульных тестах
    pub fn draw_disc(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba, opacity: f32) {
        if radius <= 0.0 || opacity <= 0.0 {
            return;
        }
        let r = radius;
        let Some((xa, ya, xb, yb)) =
            clamp_bbox(self, cx - r - 1.0, cy - r - 1.0, cx + r + 1.0, cy + r + 1.0)
        else {
            return;
        };
        for y in ya..=yb {
            let py = y as f32 + 0.5 - cy;
            for x in xa..=xb {
                let px = x as f32 + 0.5 - cx;
                let d = (px * px + py * py).sqrt();
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                let a = alpha_byte(cov, opacity);
                if a > 0 {
                    self.blend_at(x, y, color, a);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Фигуры
    // ------------------------------------------------------------------

    /// Отрезок толщиной `width` с круглыми концами.
    pub fn draw_line(
        &mut self,
        a: (f32, f32),
        b: (f32, f32),
        width: f32,
        color: Rgba,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        if width <= 1.0 {
            self.draw_line_1px(
                a.0.floor() as i64,
                a.1.floor() as i64,
                b.0.floor() as i64,
                b.1.floor() as i64,
                color,
                opacity,
            );
            return;
        }
        let r = width * 0.5;
        let Some((xa, ya, xb, yb)) = clamp_bbox(
            self,
            a.0.min(b.0) - r - 1.0,
            a.1.min(b.1) - r - 1.0,
            a.0.max(b.0) + r + 1.0,
            a.1.max(b.1) + r + 1.0,
        ) else {
            return;
        };
        for y in ya..=yb {
            let py = y as f32 + 0.5;
            for x in xa..=xb {
                let px = x as f32 + 0.5;
                let d = seg_dist(px, py, a.0, a.1, b.0, b.1);
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                let al = alpha_byte(cov, opacity);
                if al > 0 {
                    self.blend_at(x, y, color, al);
                }
            }
        }
    }

    /// Прямоугольник по двум противоположным углам.
    pub fn draw_rect(
        &mut self,
        a: (f32, f32),
        b: (f32, f32),
        filled: bool,
        width: f32,
        color: Rgba,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        if filled {
            let Some((xa, ya, xb, yb)) =
                clamp_bbox(self, x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0)
            else {
                return;
            };
            let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
            let (hx, hy) = ((x1 - x0) * 0.5, (y1 - y0) * 0.5);
            for y in ya..=yb {
                let py = y as f32 + 0.5 - cy;
                for x in xa..=xb {
                    let px = x as f32 + 0.5 - cx;
                    let cov = (0.5 - sd_box(px, py, hx, hy)).clamp(0.0, 1.0);
                    let al = alpha_byte(cov, opacity);
                    if al > 0 {
                        self.blend_at(x, y, color, al);
                    }
                }
            }
            return;
        }
        if width <= 1.0 {
            let (ix0, iy0, ix1, iy1) = (
                x0.floor() as i64,
                y0.floor() as i64,
                x1.floor() as i64,
                y1.floor() as i64,
            );
            self.draw_line_1px(ix0, iy0, ix1, iy0, color, opacity);
            self.draw_line_1px(ix1, iy0, ix1, iy1, color, opacity);
            self.draw_line_1px(ix1, iy1, ix0, iy1, color, opacity);
            self.draw_line_1px(ix0, iy1, ix0, iy0, color, opacity);
            return;
        }
        let r = width * 0.5;
        let Some((xa, ya, xb, yb)) = clamp_bbox(
            self,
            x0 - r - 1.0,
            y0 - r - 1.0,
            x1 + r + 1.0,
            y1 + r + 1.0,
        ) else {
            return;
        };
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let (hx, hy) = ((x1 - x0) * 0.5, (y1 - y0) * 0.5);
        for y in ya..=yb {
            let py = y as f32 + 0.5 - cy;
            for x in xa..=xb {
                let px = x as f32 + 0.5 - cx;
                let d = sd_box(px, py, hx, hy).abs();
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                let al = alpha_byte(cov, opacity);
                if al > 0 {
                    self.blend_at(x, y, color, al);
                }
            }
        }
    }

    /// Эллипс, вписанный в прямоугольник по двум противоположным углам.
    pub fn draw_ellipse(
        &mut self,
        a: (f32, f32),
        b: (f32, f32),
        filled: bool,
        width: f32,
        color: Rgba,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let cx = (x0 + x1) * 0.5;
        let cy = (y0 + y1) * 0.5;
        let rx = (x1 - x0) * 0.5;
        let ry = (y1 - y0) * 0.5;

        // Сильно сплюснутый эллипс превращается в отрезок по длинной оси.
        if rx < 0.5 || ry < 0.5 {
            if rx >= ry {
                self.draw_line((x0, cy), (x1, cy), width, color, opacity);
            } else {
                self.draw_line((cx, y0), (cx, y1), width, color, opacity);
            }
            return;
        }

        let r = if filled {
            1.0
        } else {
            (width * 0.5).max(0.5) + 1.0
        };
        let Some((xa, ya, xb, yb)) =
            clamp_bbox(self, x0 - r, y0 - r, x1 + r, y1 + r)
        else {
            return;
        };
        let stroke_radius = (width * 0.5).max(0.5);
        for y in ya..=yb {
            let py = y as f32 + 0.5;
            for x in xa..=xb {
                let px = x as f32 + 0.5;
                let sd = sd_ellipse(px, py, cx, cy, rx, ry);
                let cov = if filled {
                    (0.5 - sd).clamp(0.0, 1.0)
                } else {
                    (stroke_radius + 0.5 - sd.abs()).clamp(0.0, 1.0)
                };
                let al = alpha_byte(cov, opacity);
                if al > 0 {
                    self.blend_at(x, y, color, al);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Заливка
    // ------------------------------------------------------------------

    /// Заливка связной области (4 соседа) начиная с пикселя `(sx, sy)`.
    /// `tolerance` — допустимое отличие цвета (0..=255) по каждому каналу.
    /// Возвращает `true`, если холст изменился.
    pub fn flood_fill(&mut self, sx: i32, sy: i32, new_color: Rgba, tolerance: u8) -> bool {
        if sx < 0 || sy < 0 || sx >= self.width as i32 || sy >= self.height as i32 {
            return false;
        }
        let (w, h) = (self.width, self.height);
        let (sx, sy) = (sx as usize, sy as usize);
        let target = self.pixel(sx, sy);
        if pixel_close(&target, &new_color, 0) {
            return false;
        }
        let tol = tolerance.min(255);
        let mut visited = vec![false; w * h];
        let mut stack: Vec<(usize, usize)> = vec![(sx, sy)];
        let pixels = &mut self.pixels;

        // Замкнутая область не может быть больше холста, поэтому
        // число итераций ограничено числом пикселей.
        while let Some((x, y)) = stack.pop() {
            let row = y * w;
            let ci = (row + x) * 4;
            if visited[row + x] || !pixel_close_slice(&pixels[ci..ci + 4], &target, tol) {
                continue;
            }
            let mut xl = x;
            while xl > 0 {
                let i = (row + xl - 1) * 4;
                if visited[row + xl - 1] || !pixel_close_slice(&pixels[i..i + 4], &target, tol) {
                    break;
                }
                xl -= 1;
            }
            let mut xr = x;
            while xr + 1 < w {
                let i = (row + xr + 1) * 4;
                if visited[row + xr + 1] || !pixel_close_slice(&pixels[i..i + 4], &target, tol) {
                    break;
                }
                xr += 1;
            }
            for xi in xl..=xr {
                visited[row + xi] = true;
                let i = (row + xi) * 4;
                pixels[i..i + 4].copy_from_slice(&new_color);
            }
            if y > 0 {
                let nrow = (y - 1) * w;
                for xi in xl..=xr {
                    let i = (nrow + xi) * 4;
                    if !visited[nrow + xi] && pixel_close_slice(&pixels[i..i + 4], &target, tol) {
                        stack.push((xi, y - 1));
                    }
                }
            }
            if y + 1 < h {
                let nrow = (y + 1) * w;
                for xi in xl..=xr {
                    let i = (nrow + xi) * 4;
                    if !visited[nrow + xi] && pixel_close_slice(&pixels[i..i + 4], &target, tol) {
                        stack.push((xi, y + 1));
                    }
                }
            }
        }
        true
    }

    // ------------------------------------------------------------------
    // Операции с изображением: отражения, повороты, фильтры, масштаб
    // ------------------------------------------------------------------

    /// Отразить по горизонтали (левое ↔ правое).
    pub fn flip_horizontal(&mut self) {
        let w = self.width;
        let row = w * 4;
        let mut tmp = vec![0u8; row];
        for y in 0..self.height {
            let start = y * row;
            for x in 0..w {
                let src = start + x * 4;
                let dst = (w - 1 - x) * 4;
                tmp[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
            self.pixels[start..start + row].copy_from_slice(&tmp);
        }
    }

    /// Отразить по вертикали (верх ↔ низ).
    pub fn flip_vertical(&mut self) {
        let row = self.width * 4;
        for y in 0..self.height / 2 {
            let a = y * row;
            let b = (self.height - 1 - y) * row;
            for i in 0..row {
                self.pixels.swap(a + i, b + i);
            }
        }
    }

    /// Повернуть на 90° по часовой стрелке (ширина и высота меняются местами).
    pub fn rotate_90_cw(&mut self) {
        let (w, h) = (self.width, self.height);
        let mut out = vec![0u8; w * h * 4];
        // Новый холст: ширина h, высота w. dst(x', y') = src(y', h - 1 - x').
        for x in 0..h {
            for y in 0..w {
                let si = ((h - 1 - x) * w + y) * 4;
                let di = (y * h + x) * 4;
                out[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        self.width = h;
        self.height = w;
        self.pixels = out;
    }

    /// Повернуть на 90° против часовой стрелки.
    pub fn rotate_90_ccw(&mut self) {
        let (w, h) = (self.width, self.height);
        let mut out = vec![0u8; w * h * 4];
        // dst(x', y') = src(w - 1 - y', x').
        for x in 0..h {
            for y in 0..w {
                let si = (x * w + (w - 1 - y)) * 4;
                let di = (y * h + x) * 4;
                out[di..di + 4].copy_from_slice(&self.pixels[si..si + 4]);
            }
        }
        self.width = h;
        self.height = w;
        self.pixels = out;
    }

    /// Инвертировать цвета (RGB → 255 − значение), альфа не меняется.
    pub fn invert_colors(&mut self) {
        for px in self.pixels.chunks_exact_mut(4) {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
    }

    /// Перевести изображение в оттенки серого (яркость по Rec. 601).
    pub fn grayscale(&mut self) {
        for px in self.pixels.chunks_exact_mut(4) {
            let g = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32 + 0.5)
                as u8;
            px[0] = g;
            px[1] = g;
            px[2] = g;
        }
    }

    /// Копия прямоугольной области `[x0, x1) × [y0, y1)` (границы обрезаются по холсту,
    /// пустая область превращается в 1 × 1).
    pub fn cropped(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Canvas {
        let x0 = x0.min(self.width - 1);
        let x1 = x1.clamp(x0 + 1, self.width);
        let y0 = y0.min(self.height - 1);
        let y1 = y1.clamp(y0 + 1, self.height);
        let (nw, nh) = (x1 - x0, y1 - y0);
        let mut pixels = Vec::with_capacity(nw * nh * 4);
        for y in y0..y1 {
            let s = (y * self.width + x0) * 4;
            pixels.extend_from_slice(&self.pixels[s..s + nw * 4]);
        }
        Canvas {
            width: nw,
            height: nh,
            pixels,
        }
    }

    /// Масштабированная копия (билинейная интерполяция по RGB).
    pub fn resized(&self, new_w: usize, new_h: usize) -> Canvas {
        let nw = new_w.max(1);
        let nh = new_h.max(1);
        if nw == self.width && nh == self.height {
            return self.clone();
        }
        let sw = self.width as f32;
        let sh = self.height as f32;
        let xs: Vec<(usize, usize, f32)> = (0..nw)
            .map(|x| {
                let fx = ((x as f32 + 0.5) * sw / nw as f32 - 0.5).clamp(0.0, sw - 1.0);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(self.width - 1);
                (x0, x1, fx - x0 as f32)
            })
            .collect();
        let mut pixels = Vec::with_capacity(nw * nh * 4);
        for y in 0..nh {
            let fy = ((y as f32 + 0.5) * sh / nh as f32 - 0.5).clamp(0.0, sh - 1.0);
            let y0 = fy.floor() as usize;
            let y1 = (y0 + 1).min(self.height - 1);
            let ty = fy - y0 as f32;
            for &(x0, x1, tx) in &xs {
                let i00 = (y0 * self.width + x0) * 4;
                let i01 = (y0 * self.width + x1) * 4;
                let i10 = (y1 * self.width + x0) * 4;
                let i11 = (y1 * self.width + x1) * 4;
                for c in 0..3 {
                    let top = self.pixels[i00 + c] as f32 * (1.0 - tx)
                        + self.pixels[i01 + c] as f32 * tx;
                    let bot = self.pixels[i10 + c] as f32 * (1.0 - tx)
                        + self.pixels[i11 + c] as f32 * tx;
                    pixels.push((top * (1.0 - ty) + bot * ty + 0.5) as u8);
                }
                pixels.push(255);
            }
        }
        Canvas {
            width: nw,
            height: nh,
            pixels,
        }
    }

    /// Залить прямоугольную область `[x0, x1) × [y0, y1)` цветом (с обрезкой по холсту).
    pub fn fill_region(&mut self, x0: usize, y0: usize, x1: usize, y1: usize, color: Rgba) {
        let x0 = x0.min(self.width);
        let x1 = x1.min(self.width);
        let y0 = y0.min(self.height);
        let y1 = y1.min(self.height);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for y in y0..y1 {
            let s = (y * self.width + x0) * 4;
            for px in self.pixels[s..s + (x1 - x0) * 4].chunks_exact_mut(4) {
                px.copy_from_slice(&color);
            }
        }
    }

    /// Наложить RGBA-буфер `bw × bh` в точку (`dx`, `dy`) холста с обрезкой по границам.
    pub fn blit(&mut self, bitmap: &[u8], bw: usize, bh: usize, dx: i64, dy: i64) {
        if bitmap.len() < bw * bh * 4 {
            return;
        }
        for by in 0..bh {
            let ty = dy + by as i64;
            if ty < 0 || ty >= self.height as i64 {
                continue;
            }
            for bx in 0..bw {
                let tx = dx + bx as i64;
                if tx < 0 || tx >= self.width as i64 {
                    continue;
                }
                let si = (by * bw + bx) * 4;
                let di = (ty as usize * self.width + tx as usize) * 4;
                let a = bitmap[si + 3] as u32;
                if a >= 255 {
                    self.pixels[di..di + 4].copy_from_slice(&bitmap[si..si + 4]);
                } else if a > 0 {
                    let src = [bitmap[si], bitmap[si + 1], bitmap[si + 2], 255];
                    blend_rgba(&mut self.pixels[di..di + 4], src, a);
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Скруглённый прямоугольник, ломаные, многоугольники, распылитель
    // ------------------------------------------------------------------

    /// Скруглённый прямоугольник по двум противоположным углам.
    pub fn draw_round_rect(
        &mut self,
        a: (f32, f32),
        b: (f32, f32),
        radius: f32,
        filled: bool,
        width: f32,
        color: Rgba,
        opacity: f32,
    ) {
        if opacity <= 0.0 {
            return;
        }
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let (hx, hy) = ((x1 - x0) * 0.5, (y1 - y0) * 0.5);
        let r = radius.max(0.0).min(hx).min(hy);
        if r <= 0.01 {
            self.draw_rect(a, b, filled, width, color, opacity);
            return;
        }
        let stroke_r = (width * 0.5).max(0.5);
        let pad = if filled { 1.0 } else { stroke_r + 1.0 };
        let Some((xa, ya, xb, yb)) =
            clamp_bbox(self, x0 - pad, y0 - pad, x1 + pad, y1 + pad)
        else {
            return;
        };
        for y in ya..=yb {
            let py = y as f32 + 0.5 - cy;
            for x in xa..=xb {
                let px = x as f32 + 0.5 - cx;
                let sd = sd_round_box(px, py, hx, hy, r);
                let cov = if filled {
                    (0.5 - sd).clamp(0.0, 1.0)
                } else {
                    (stroke_r + 0.5 - sd.abs()).clamp(0.0, 1.0)
                };
                let al = alpha_byte(cov, opacity);
                if al > 0 {
                    self.blend_at(x, y, color, al);
                }
            }
        }
    }

    /// Ломаная (или замкнутый контур при `closed`) толщиной `width` с
    /// круглыми концами и сглаженными краями; перекрытия сегментов не
    /// накапливают непрозрачность.
    pub fn draw_path(
        &mut self,
        points: &[(f32, f32)],
        closed: bool,
        width: f32,
        color: Rgba,
        opacity: f32,
    ) {
        if opacity <= 0.0 || points.is_empty() {
            return;
        }
        if points.len() == 1 {
            let r = (width * 0.5).max(0.5);
            self.draw_disc(points[0].0, points[0].1, r, color, opacity);
            return;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for &(x, y) in points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let r = (width * 0.5).max(0.5);
        let Some((xa, ya, xb, yb)) = clamp_bbox(
            self,
            min_x - r - 1.0,
            min_y - r - 1.0,
            max_x + r + 1.0,
            max_y + r + 1.0,
        ) else {
            return;
        };
        let seg_count = if closed { points.len() } else { points.len() - 1 };
        for y in ya..=yb {
            let py = y as f32 + 0.5;
            for x in xa..=xb {
                let px = x as f32 + 0.5;
                let mut best = f32::INFINITY;
                for i in 0..seg_count {
                    let a = points[i];
                    let b = points[(i + 1) % points.len()];
                    let d = seg_dist(px, py, a.0, a.1, b.0, b.1);
                    if d < best {
                        best = d;
                    }
                }
                let cov = (r + 0.5 - best).clamp(0.0, 1.0);
                let al = alpha_byte(cov, opacity);
                if al > 0 {
                    self.blend_at(x, y, color, al);
                }
            }
        }
    }

    /// Залить многоугольник (правило чётности, сглаживание суперсэмплингом
    /// 4 × 4 на пиксель).
    pub fn fill_polygon(&mut self, points: &[(f32, f32)], color: Rgba, opacity: f32) {
        if opacity <= 0.0 || points.len() < 3 {
            return;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) =
            (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for &(x, y) in points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let Some((xa, ya, xb, yb)) =
            clamp_bbox(self, min_x - 1.0, min_y - 1.0, max_x + 1.0, max_y + 1.0)
        else {
            return;
        };
        const SS: u32 = 4;
        let total = (SS * SS) as f32;
        for y in ya..=yb {
            for x in xa..=xb {
                let mut hits = 0u32;
                for sy in 0..SS {
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    for sx in 0..SS {
                        let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                        if point_in_polygon(px, py, points) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    let cov = hits as f32 / total;
                    let al = alpha_byte(cov, opacity);
                    self.blend_at(x, y, color, al);
                }
            }
        }
    }

    /// Порция аэрозоля: `count` случайных точек внутри круга радиуса `radius`
    /// (плотность выше к центру). `rng` — состояние xorshift32.
    pub fn spray(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        count: u32,
        color: Rgba,
        opacity: f32,
        rng: &mut u32,
    ) {
        if opacity <= 0.0 || count == 0 {
            return;
        }
        let radius = radius.max(1.0);
        let dot = (radius * 0.055).clamp(0.9, 2.6);
        for _ in 0..count {
            let ang = rand01(rng) * std::f32::consts::TAU;
            // Плотность точек выше к центру (как у настоящего распылителя):
            // каждая точка рисуется цветом инструмента, поэтому при долгом
            // удержании облако не превращается в сплошной диск с ровными
            // краями, а остаётся зернистым.
            let rr = radius * rand01(rng).powf(1.05);
            let x = cx + ang.cos() * rr;
            let y = cy + ang.sin() * rr;
            self.draw_disc(x, y, dot, color, opacity);
        }
    }

    // ------------------------------------------------------------------
    // Поворот на произвольный угол и изменение размера холста
    // ------------------------------------------------------------------

    /// Повернуть изображение на `angle_deg` градусов по часовой стрелке.
    /// Холст расширяется до описанного прямоугольника; пустые места
    /// заполняются цветом `fill`.
    pub fn rotated(&self, angle_deg: f32, fill: Rgba) -> Canvas {
        let angle = angle_deg.to_radians();
        let (mut sn, mut cs) = angle.sin_cos();
        if sn.abs() < 1e-5 {
            sn = 0.0;
        }
        if cs.abs() < 1e-5 {
            cs = 0.0;
        }
        let (w, h) = (self.width, self.height);
        let (wf, hf) = (w as f32, h as f32);
        let nw = ((wf * cs.abs() + hf * sn.abs()).ceil() as usize).max(1);
        let nh = ((wf * sn.abs() + hf * cs.abs()).ceil() as usize).max(1);
        let mut pixels = Vec::with_capacity(nw * nh * 4);
        let (cx, cy) = (wf * 0.5, hf * 0.5);
        for y in 0..nh {
            let dy = y as f32 + 0.5 - nh as f32 * 0.5;
            for x in 0..nw {
                let dx = x as f32 + 0.5 - nw as f32 * 0.5;
                let sxc = dx * cs + dy * sn + cx;
                let syc = -dx * sn + dy * cs + cy;
                if sxc < 0.0 || syc < 0.0 || sxc > wf || syc > hf {
                    pixels.extend_from_slice(&[fill[0], fill[1], fill[2], 255]);
                    continue;
                }
                let fx = (sxc - 0.5).clamp(0.0, wf - 1.0);
                let fy = (syc - 0.5).clamp(0.0, hf - 1.0);
                let x0 = fx.floor() as usize;
                let y0 = fy.floor() as usize;
                let x1 = (x0 + 1).min(w - 1);
                let y1 = (y0 + 1).min(h - 1);
                let tx = fx - x0 as f32;
                let ty = fy - y0 as f32;
                let i00 = (y0 * w + x0) * 4;
                let i01 = (y0 * w + x1) * 4;
                let i10 = (y1 * w + x0) * 4;
                let i11 = (y1 * w + x1) * 4;
                for k in 0..3 {
                    let top = self.pixels[i00 + k] as f32 * (1.0 - tx)
                        + self.pixels[i01 + k] as f32 * tx;
                    let bot = self.pixels[i10 + k] as f32 * (1.0 - tx)
                        + self.pixels[i11 + k] as f32 * tx;
                    pixels.push((top * (1.0 - ty) + bot * ty + 0.5) as u8);
                }
                pixels.push(255);
            }
        }
        Canvas {
            width: nw,
            height: nh,
            pixels,
        }
    }

    /// Изменить размер холста без масштабирования рисунка.
    /// `anchor_x` / `anchor_y`: −1 — левый/верхний край, 0 — центр,
    /// +1 — правый/нижний край. Новые области заполняются белым.
    pub fn resized_canvas(&self, new_w: usize, new_h: usize, anchor_x: i8, anchor_y: i8) -> Canvas {
        let nw = new_w.max(1);
        let nh = new_h.max(1);
        let mut out = Canvas::new(nw, nh, WHITE);
        let ox = match anchor_x {
            x if x < 0 => 0,
            0 => (nw as i64 - self.width as i64) / 2,
            _ => nw as i64 - self.width as i64,
        };
        let oy = match anchor_y {
            y if y < 0 => 0,
            0 => (nh as i64 - self.height as i64) / 2,
            _ => nh as i64 - self.height as i64,
        };
        out.blit(&self.pixels, self.width, self.height, ox, oy);
        out
    }
}

/// Расстояние со знаком до скруглённого прямоугольника с полуразмерами
/// `hx`, `hy` и радиусом скругления `r`.
#[inline]
fn sd_round_box(px: f32, py: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let r = r.clamp(0.0, hx.min(hy));
    let qx = px.abs() - (hx - r);
    let qy = py.abs() - (hy - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

/// Попадает ли точка внутрь многоугольника (правило чётности).
pub fn point_in_polygon(x: f32, y: f32, pts: &[(f32, f32)]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// xorshift32 — быстрый детерминированный генератор для распылителя.
#[inline]
pub fn xorshift32(state: &mut u32) -> u32 {
    let mut x = *state;
    if x == 0 {
        x = 0x9E37_79B9;
    }
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

/// Случайное число в диапазоне [0, 1).
#[inline]
pub fn rand01(state: &mut u32) -> f32 {
    (xorshift32(state) >> 8) as f32 / (1u32 << 24) as f32
}

#[inline]
fn pixel_close(a: &Rgba, b: &Rgba, tol: u8) -> bool {
    let t = tol as i32;
    (a[0] as i32 - b[0] as i32).abs() <= t
        && (a[1] as i32 - b[1] as i32).abs() <= t
        && (a[2] as i32 - b[2] as i32).abs() <= t
        && (a[3] as i32 - b[3] as i32).abs() <= t
}

#[inline]
fn pixel_close_slice(a: &[u8], b: &Rgba, tol: u8) -> bool {
    let t = tol as i32;
    (a[0] as i32 - b[0] as i32).abs() <= t
        && (a[1] as i32 - b[1] as i32).abs() <= t
        && (a[2] as i32 - b[2] as i32).abs() <= t
        && (a[3] as i32 - b[3] as i32).abs() <= t
}

// ----------------------------------------------------------------------
// Кисть/ластик одним мазком: слой покрытия, чтобы полупрозрачность
// не накапливалась на пересечениях «оттисков».
// ----------------------------------------------------------------------

/// Активный мазок кисти или ластика.
///
/// Хранит копию холста на момент начала мазка и карту покрытия. Каждый
/// «оттиск» лишь увеличивает покрытие (максимум), а цвет на холсте всегда
/// пересчитывается от исходной копии — поэтому мазок с непрозрачностью 50 %
/// выглядит равномерным, без тёмных пятен на стыках.
pub struct PaintStroke {
    base: Vec<u8>,
    mask: Vec<u8>,
    color: Rgba,
    opacity: f32,
    radius: f32,
    spacing: f32,
    acc: f32,
    last: (f32, f32),
}

impl PaintStroke {
    pub fn new(
        canvas: &mut Canvas,
        at: (f32, f32),
        radius: f32,
        color: Rgba,
        opacity: f32,
    ) -> Self {
        let radius = radius.max(0.25);
        let spacing = (radius * 0.35).clamp(0.5, 3.0);
        let mut s = Self {
            base: canvas.pixels.clone(),
            mask: vec![0u8; canvas.width * canvas.height],
            color: [color[0], color[1], color[2], 255],
            opacity: opacity.clamp(0.0, 1.0),
            radius,
            spacing,
            acc: 0.0,
            last: at,
        };
        s.stamp(canvas, at);
        s
    }

    fn stamp(&mut self, canvas: &mut Canvas, p: (f32, f32)) {
        if self.opacity <= 0.0 {
            return;
        }
        let r = self.radius;
        let Some((xa, ya, xb, yb)) = clamp_bbox(
            canvas,
            p.0 - r - 1.0,
            p.1 - r - 1.0,
            p.0 + r + 1.0,
            p.1 + r + 1.0,
        ) else {
            return;
        };
        let w = canvas.width;
        let opacity_u = (self.opacity * 255.0 + 0.5) as u32;
        for y in ya..=yb {
            let py = y as f32 + 0.5 - p.1;
            for x in xa..=xb {
                let px = x as f32 + 0.5 - p.0;
                let d = (px * px + py * py).sqrt();
                let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                let m = (cov * 255.0 + 0.5) as u8;
                let mi = y as usize * w + x as usize;
                if m > self.mask[mi] {
                    self.mask[mi] = m;
                    let a = (m as u32 * opacity_u + 127) / 255;
                    let off = mi * 4;
                    canvas.pixels[off..off + 4].copy_from_slice(&self.base[off..off + 4]);
                    blend_rgba(&mut canvas.pixels[off..off + 4], self.color, a);
                }
            }
        }
    }

    /// Продолжить мазок до точки `p`.
    pub fn add_point(&mut self, canvas: &mut Canvas, p: (f32, f32)) {
        let (lx, ly) = self.last;
        let dx = p.0 - lx;
        let dy = p.1 - ly;
        let d = (dx * dx + dy * dy).sqrt();
        if d < 1e-4 {
            return;
        }
        let mut t = self.spacing - self.acc;
        while t <= d {
            let q = (lx + dx * (t / d), ly + dy * (t / d));
            self.stamp(canvas, q);
            t += self.spacing;
        }
        let total = self.acc + d;
        self.acc = total - (total / self.spacing).floor() * self.spacing;
        self.last = p;
    }

    /// Завершить мазок в точке `p` и вернуть снимок холста до начала мазка
    /// (он же — запись для истории «Отменить»).
    pub fn finish(mut self, canvas: &mut Canvas, p: (f32, f32)) -> Vec<u8> {
        self.add_point(canvas, p);
        self.stamp(canvas, p);
        self.base
    }
}

// ----------------------------------------------------------------------
// Тесты
// ----------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgba = [0, 0, 0, 255];
    const RED: Rgba = [255, 0, 0, 255];

    #[test]
    fn new_canvas_is_filled() {
        let c = Canvas::new(4, 3, RED);
        assert_eq!(c.pixels.len(), 4 * 3 * 4);
        assert_eq!(c.pixel(0, 0), RED);
        assert_eq!(c.pixel(3, 2), RED);
    }

    #[test]
    fn blend_half_opacity() {
        let mut c = Canvas::new(1, 1, WHITE);
        c.blend_at(0, 0, BLACK, 128);
        let p = c.pixel(0, 0);
        assert!((p[0] as i32 - 127).abs() <= 1, "{p:?}");
        assert_eq!(p[3], 255);
    }

    #[test]
    fn blend_is_clamped_outside() {
        let mut c = Canvas::new(2, 2, WHITE);
        c.blend_at(-1, 0, BLACK, 255);
        c.blend_at(2, 2, BLACK, 255);
        assert!(c.pixels.iter().all(|&v| v == 255));
    }

    #[test]
    fn line_1px_is_continuous() {
        let mut c = Canvas::new(32, 32, WHITE);
        c.draw_line_1px(2, 3, 25, 17, BLACK, 1.0);
        let mut black = 0;
        for y in 0..32 {
            for x in 0..32 {
                if c.pixel(x, y) == BLACK {
                    black += 1;
                }
            }
        }
        // Длина по Брезенхему = max(|dx|, |dy|) + 1 = 24 пикселя.
        assert_eq!(black, 24);
        assert_eq!(c.pixel(2, 3), BLACK);
        assert_eq!(c.pixel(25, 17), BLACK);
    }

    #[test]
    fn disc_has_expected_extent_and_aa_edge() {
        let mut c = Canvas::new(40, 40, WHITE);
        // Центр совпадает с центром пикселя (20, 20).
        c.draw_disc(20.5, 20.5, 6.0, BLACK, 1.0);
        assert_eq!(c.pixel(20, 20), BLACK);
        // Радиус 6: на расстоянии 5.5 пиксель ещё полностью чёрный,
        // на расстоянии 6.0 — ровно половина покрытия, на 6.5 — уже белый.
        assert_eq!(c.pixel(25, 20), BLACK); // d = 5.5
        assert!((c.pixel(26, 20)[0] as i32 - 127).abs() <= 1, "{:?}", c.pixel(26, 20));
        assert_eq!(c.pixel(27, 20), WHITE); // d = 6.5
        // На самом краю есть промежуточные (сглаженные) значения.
        let edge_aa = (15..=25)
            .flat_map(|x| (15..=25).map(move |y| (x, y)))
            .map(|(x, y)| c.pixel(x, y)[0])
            .any(|v| v > 10 && v < 245);
        assert!(edge_aa, "ожидалось сглаживание на краю круга");
    }

    #[test]
    fn stroke_does_not_accumulate_opacity() {
        // Горизонтальный мазок чёрным с 50 % непрозрачности по белому.
        let mut c = Canvas::new(120, 40, WHITE);
        let mut s = PaintStroke::new(&mut c, (20.0, 20.0), 8.0, BLACK, 0.5);
        for x in 21..=100 {
            s.add_point(&mut c, (x as f32, 20.0));
        }
        let base = s.finish(&mut c, (100.0, 20.0));
        let expected = blend_channel(255, 0, 128);
        for x in 25..96 {
            let v = c.pixel(x, 20)[0];
            assert!(
                (v as i32 - expected as i32).abs() <= 1,
                "x={x}: {v} вместо {expected}"
            );
        }
        // Снимок «до» остался белым.
        assert!(base.chunks_exact(4).all(|p| p == [255, 255, 255, 255]));
    }

    #[test]
    fn stroke_is_antialiased_at_edges() {
        let mut c = Canvas::new(80, 40, WHITE);
        // Ось мазка чуть смещена от границы пикселей, чтобы крайние пиксели
        // получили заметное частичное покрытие.
        let mut s = PaintStroke::new(&mut c, (10.0, 20.3), 6.0, BLACK, 1.0);
        s.add_point(&mut c, (60.0, 20.3));
        let _ = s.finish(&mut c, (60.0, 20.3));
        assert_eq!(c.pixel(30, 20), BLACK);
        let grad = (12..=18).map(|y| c.pixel(30, y)[0]).collect::<Vec<_>>();
        assert!(
            grad.iter().any(|&v| v > 20 && v < 235),
            "нет полутонов на краю: {grad:?}"
        );
    }

    #[test]
    fn eraser_stroke_paints_white() {
        let mut c = Canvas::new(40, 40, BLACK);
        let mut s = PaintStroke::new(&mut c, (5.0, 20.0), 4.0, WHITE, 1.0);
        s.add_point(&mut c, (35.0, 20.0));
        let _ = s.finish(&mut c, (35.0, 20.0));
        assert_eq!(c.pixel(20, 20), WHITE);
        assert_eq!(c.pixel(20, 1), BLACK);
    }

    #[test]
    fn rect_filled_covers_interior_and_not_outside() {
        let mut c = Canvas::new(60, 60, WHITE);
        c.draw_rect((10.0, 10.0), (40.0, 30.0), true, 1.0, RED, 1.0);
        assert_eq!(c.pixel(10, 10), RED);
        assert_eq!(c.pixel(39, 29), RED);
        assert_eq!(c.pixel(25, 20), RED);
        assert_eq!(c.pixel(9, 20), WHITE);
        assert_eq!(c.pixel(40, 20), WHITE);
        assert_eq!(c.pixel(25, 30), WHITE);
    }

    #[test]
    fn rect_outline_is_hollow() {
        let mut c = Canvas::new(60, 60, WHITE);
        c.draw_rect((10.0, 10.0), (40.0, 30.0), false, 1.0, BLACK, 1.0);
        assert_eq!(c.pixel(10, 10), BLACK);
        assert_eq!(c.pixel(25, 10), BLACK);
        assert_eq!(c.pixel(40, 20), BLACK);
        assert_eq!(c.pixel(25, 30), BLACK);
        assert_eq!(c.pixel(25, 20), WHITE);
    }

    #[test]
    fn thick_rect_outline_has_thickness() {
        let mut c = Canvas::new(60, 60, WHITE);
        c.draw_rect((10.0, 10.0), (40.0, 30.0), false, 6.0, BLACK, 1.0);
        // Контур толщиной 6 центрирован на границе (y = 10): он занимает
        // полосу от y = 7 до y = 13, поэтому строки 7..12 чёрные.
        assert_eq!(c.pixel(25, 7), BLACK);
        assert_eq!(c.pixel(25, 10), BLACK);
        assert_eq!(c.pixel(25, 12), BLACK);
        assert_eq!(c.pixel(25, 13), WHITE);
        assert_eq!(c.pixel(25, 16), WHITE);
        assert_eq!(c.pixel(25, 20), WHITE);
    }

    #[test]
    fn ellipse_filled_and_outline() {
        let mut c = Canvas::new(80, 80, WHITE);
        c.draw_ellipse((10.0, 10.0), (70.0, 70.0), true, 2.0, RED, 1.0);
        assert_eq!(c.pixel(40, 40), RED);
        assert_eq!(c.pixel(40, 12), RED); // внутри у верхней точки
        assert_eq!(c.pixel(12, 40), RED);
        assert_eq!(c.pixel(12, 12), WHITE); // угол описанного квадрата
        assert_eq!(c.pixel(40, 8), WHITE);

        let mut c2 = Canvas::new(80, 80, WHITE);
        c2.draw_ellipse((10.0, 10.0), (70.0, 70.0), false, 4.0, BLACK, 1.0);
        assert_eq!(c2.pixel(40, 40), WHITE); // центр пуст
        assert_eq!(c2.pixel(40, 10), BLACK); // верхняя дуга
        assert_eq!(c2.pixel(10, 40), BLACK); // левая дуга
        assert_eq!(c2.pixel(12, 12), WHITE); // угол
    }

    #[test]
    fn degenerate_ellipse_becomes_line() {
        let mut c = Canvas::new(50, 50, WHITE);
        c.draw_ellipse((5.0, 25.0), (45.0, 25.0), true, 3.0, BLACK, 1.0);
        assert_eq!(c.pixel(25, 25), BLACK);
        assert_eq!(c.pixel(25, 30), WHITE);
    }

    #[test]
    fn flood_fill_stays_inside_border() {
        let mut c = Canvas::new(40, 40, WHITE);
        // Квадратная рамка 10..30.
        c.draw_rect((10.0, 10.0), (30.0, 30.0), false, 1.0, BLACK, 1.0);
        assert!(c.flood_fill(20, 20, RED, 0));
        assert_eq!(c.pixel(20, 20), RED);
        assert_eq!(c.pixel(11, 11), RED);
        assert_eq!(c.pixel(29, 29), RED);
        // Рамка и внешняя область не тронуты.
        assert_eq!(c.pixel(10, 10), BLACK);
        assert_eq!(c.pixel(5, 5), WHITE);
        assert_eq!(c.pixel(35, 35), WHITE);
    }

    #[test]
    fn flood_fill_leaks_through_gap() {
        let mut c = Canvas::new(40, 40, WHITE);
        c.draw_rect((10.0, 10.0), (30.0, 30.0), false, 1.0, BLACK, 1.0);
        c.draw_line_1px(30, 20, 30, 21, WHITE, 1.0);
        assert!(c.flood_fill(20, 20, RED, 0));
        assert_eq!(c.pixel(35, 35), RED);
    }

    #[test]
    fn flood_fill_with_tolerance_covers_antialiasing() {
        let mut c = Canvas::new(40, 40, WHITE);
        // Мягкий серый круг-препятствие.
        c.draw_disc(20.0, 20.0, 8.0, [128, 128, 128, 255], 1.0);
        assert!(c.flood_fill(2, 2, RED, 10));
        // Светло-серые пиксели сглаженного края (близкие к белому) залиты,
        // а тёмная середина круга — нет.
        assert_eq!(c.pixel(20, 20), [128, 128, 128, 255]);
        assert_eq!(c.pixel(0, 0), RED);
    }

    #[test]
    fn flood_fill_same_color_is_noop() {
        let mut c = Canvas::new(8, 8, WHITE);
        assert!(!c.flood_fill(1, 1, WHITE, 0));
    }

    #[test]
    fn load_flattens_alpha_over_white() {
        // Прозрачный, чёрный, полупрозрачный чёрный, синий.
        let rgba = [0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 128, 0, 0, 255, 255];
        let c = Canvas::from_rgba_over_white(4, 1, &rgba).unwrap();
        assert_eq!(c.pixel(0, 0), WHITE);
        assert_eq!(c.pixel(1, 0), BLACK);
        let half = c.pixel(2, 0);
        assert!((half[0] as i32 - 127).abs() <= 1, "{half:?}");
        assert_eq!(c.pixel(3, 0), [0, 0, 255, 255]);
        assert!(Canvas::from_rgba_over_white(3, 1, &rgba).is_none());
    }

    #[test]
    fn rgb_export_has_three_channels() {
        let c = Canvas::new(3, 2, [10, 20, 30, 255]);
        let rgb = c.to_rgb();
        assert_eq!(rgb.len(), 18);
        assert_eq!(&rgb[0..6], &[10, 20, 30, 10, 20, 30]);
    }

    /// Холст 3 × 2 с уникальным цветом у каждого пикселя: R = x, G = y, B = 7.
    fn sample_3x2() -> Canvas {
        let mut c = Canvas::new(3, 2, BLACK);
        for y in 0..2 {
            for x in 0..3 {
                let i = (y * 3 + x) * 4;
                c.pixels[i..i + 4].copy_from_slice(&[x as u8, y as u8, 7, 255]);
            }
        }
        c
    }

    fn px(c: &Canvas, x: usize, y: usize) -> (u8, u8, u8) {
        let p = c.pixel(x, y);
        (p[0], p[1], p[2])
    }

    #[test]
    fn flip_horizontal_and_vertical() {
        let mut c = sample_3x2();
        c.flip_horizontal();
        assert_eq!((c.width, c.height), (3, 2));
        assert_eq!(px(&c, 0, 0), (2, 0, 7));
        assert_eq!(px(&c, 2, 0), (0, 0, 7));
        assert_eq!(px(&c, 1, 1), (1, 1, 7));
        c.flip_horizontal();

        c.flip_vertical();
        assert_eq!(px(&c, 0, 0), (0, 1, 7));
        assert_eq!(px(&c, 2, 1), (2, 0, 7));
    }

    #[test]
    fn rotate_90_cw_maps_corners() {
        // [ A B C ]        [ D A ]
        // [ D E F ]  --CW-> [ E B ]
        //                  [ F C ]
        let mut c = Canvas::new(3, 2, BLACK);
        let colors: [[Rgba; 3]; 2] = [
            [[1, 0, 0, 255], [2, 0, 0, 255], [3, 0, 0, 255]],
            [[4, 0, 0, 255], [5, 0, 0, 255], [6, 0, 0, 255]],
        ];
        for y in 0..2 {
            for x in 0..3 {
                let i = (y * 3 + x) * 4;
                c.pixels[i..i + 4].copy_from_slice(&colors[y][x]);
            }
        }
        let mut cw = c.clone();
        cw.rotate_90_cw();
        assert_eq!((cw.width, cw.height), (2, 3));
        // Верхний ряд после поворота по часовой: нижний левый, верхний левый.
        assert_eq!(cw.pixel(0, 0), colors[1][0]);
        assert_eq!(cw.pixel(1, 0), colors[0][0]);
        // Нижний ряд: нижний правый, верхний правый.
        assert_eq!(cw.pixel(0, 2), colors[1][2]);
        assert_eq!(cw.pixel(1, 2), colors[0][2]);
        assert_eq!(cw.pixel(0, 1), colors[1][1]);

        let mut ccw = c.clone();
        ccw.rotate_90_ccw();
        assert_eq!((ccw.width, ccw.height), (2, 3));
        assert_eq!(ccw.pixel(0, 0), colors[0][2]);
        assert_eq!(ccw.pixel(1, 0), colors[1][2]);
        assert_eq!(ccw.pixel(0, 2), colors[0][0]);
        assert_eq!(ccw.pixel(1, 2), colors[1][0]);

        // Поворот по часовой, затем против — исходное изображение.
        cw.rotate_90_ccw();
        assert_eq!((cw.width, cw.height), (3, 2));
        assert_eq!(cw.pixels, c.pixels);
    }

    #[test]
    fn invert_and_grayscale() {
        let mut c = Canvas::new(2, 1, [10, 20, 30, 255]);
        c.invert_colors();
        assert_eq!(px(&c, 0, 0), (245, 235, 225));
        assert_eq!(c.pixel(1, 0)[3], 255);

        let mut g = Canvas::new(1, 1, [255, 0, 0, 255]);
        g.grayscale();
        let v = g.pixel(0, 0);
        assert_eq!(v[0], v[1]);
        assert_eq!(v[1], v[2]);
        assert!((v[0] as i32 - 76).abs() <= 1, "{v:?}");
    }

    #[test]
    fn crop_copies_region_and_clamps() {
        let c = sample_3x2();
        let sub = c.cropped(1, 0, 3, 2);
        assert_eq!((sub.width, sub.height), (2, 2));
        assert_eq!(px(&sub, 0, 0), (1, 0, 7));
        assert_eq!(px(&sub, 1, 1), (2, 1, 7));
        // Границы за пределами холста обрезаются.
        let clamped = c.cropped(2, 1, 99, 99);
        assert_eq!((clamped.width, clamped.height), (1, 1));
        assert_eq!(clamped.pixel(0, 0), c.pixel(2, 1));
    }

    #[test]
    fn resize_bilinear_averages_and_keeps_corners() {
        // 2 × 2: R-канал 0, 100, 200, 100.
        let mut c = Canvas::new(2, 2, BLACK);
        let vals = [[0u8, 100], [200, 100]];
        for y in 0..2 {
            for x in 0..2 {
                let i = (y * 2 + x) * 4;
                c.pixels[i..i + 4].copy_from_slice(&[vals[y][x], 0, 0, 255]);
            }
        }
        let one = c.resized(1, 1);
        assert_eq!((one.width, one.height), (1, 1));
        assert!((one.pixel(0, 0)[0] as i32 - 100).abs() <= 1, "{:?}", one.pixel(0, 0));

        let up = c.resized(4, 4);
        assert_eq!((up.width, up.height), (4, 4));
        assert_eq!(up.pixel(0, 0)[0], 0);
        assert_eq!(up.pixel(3, 0)[0], 100);
        assert_eq!(up.pixel(0, 3)[0], 200);
        assert_eq!(up.pixel(3, 3)[0], 100);
        // Тот же размер — точная копия.
        assert_eq!(c.resized(2, 2).pixels, c.pixels);
    }

    #[test]
    fn fill_region_and_blit_with_clipping() {
        let mut c = Canvas::new(6, 6, WHITE);
        c.fill_region(1, 1, 3, 3, RED);
        assert_eq!(c.pixel(1, 1), RED);
        assert_eq!(c.pixel(2, 2), RED);
        assert_eq!(c.pixel(3, 2), WHITE);
        assert_eq!(c.pixel(0, 0), WHITE);

        // Буфер 2 × 2: левый верхний — чёрный, остальные — синие.
        let buf: Vec<u8> = vec![0, 0, 0, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255];
        // Наложение с выходом за левый верхний край: виден только один пиксель.
        c.blit(&buf, 2, 2, -1, -1);
        assert_eq!(c.pixel(0, 0), [0, 0, 255, 255]);
        c.blit(&buf, 2, 2, 5, 5);
        assert_eq!(c.pixel(5, 5), [0, 0, 0, 255]);
        assert_eq!(c.pixel(4, 5), WHITE);
    }

    #[test]
    fn round_rect_clips_corners() {
        let mut c = Canvas::new(60, 60, WHITE);
        c.draw_round_rect((10.0, 10.0), (50.0, 50.0), 15.0, true, 1.0, RED, 1.0);
        assert_eq!(c.pixel(30, 30), RED); // центр
        assert_eq!(c.pixel(12, 30), RED); // середина левой стороны
        assert_eq!(c.pixel(11, 11), WHITE); // угол скруглён
        assert_eq!(c.pixel(30, 10), RED); // середина верхней стороны
        assert_eq!(c.pixel(30, 50), WHITE); // снаружи (граница на y=50)
        assert_eq!(c.pixel(30, 49), RED);

        // Контурный вариант: внутри пусто.
        let mut o = Canvas::new(60, 60, WHITE);
        o.draw_round_rect((10.0, 10.0), (50.0, 50.0), 15.0, false, 4.0, BLACK, 1.0);
        assert_eq!(o.pixel(30, 30), WHITE);
        assert_eq!(o.pixel(30, 10), BLACK);
        assert_eq!(o.pixel(10, 30), BLACK);
        assert_eq!(o.pixel(11, 11), WHITE);
        // Радиус 0 — обычный прямоугольник.
        let mut z = Canvas::new(40, 40, WHITE);
        z.draw_round_rect((5.0, 5.0), (30.0, 30.0), 0.0, true, 1.0, RED, 1.0);
        assert_eq!(z.pixel(6, 6), RED);
    }

    #[test]
    fn polygon_fill_and_point_in_polygon() {
        let tri = [(10.0, 10.0), (50.0, 10.0), (10.0, 50.0)];
        assert!(point_in_polygon(15.0, 15.0, &tri));
        assert!(!point_in_polygon(45.0, 45.0, &tri));
        let mut c = Canvas::new(64, 64, WHITE);
        c.fill_polygon(&tri, RED, 1.0);
        assert_eq!(c.pixel(12, 12), RED);
        assert_eq!(c.pixel(45, 45), WHITE);
        assert_eq!(c.pixel(5, 15), WHITE);
        // Край сглажен.
        let edge = (0..64)
            .flat_map(|x| (0..64).map(move |y| (x, y)))
            .any(|(x, y)| {
                let p = c.pixel(x, y);
                p[0] == 255 && p[1] > 20 && p[1] < 235
            });
        assert!(edge, "ожидалось сглаживание края многоугольника");
    }

    #[test]
    fn path_is_antialiased_and_not_double_blended() {
        let mut c = Canvas::new(80, 40, WHITE);
        // Два перекрывающихся сегмента с 50 % непрозрачности: в месте стыка
        // не должно быть темнее, чем на одиночном сегменте.
        c.draw_path(&[(10.0, 20.0), (40.0, 20.0), (70.0, 20.0)], false, 8.0, BLACK, 0.5);
        let expected = blend_channel(255, 0, 128);
        for x in 14..=66 {
            let v = c.pixel(x, 20)[0];
            assert!(
                (v as i32 - expected as i32).abs() <= 1,
                "x={x}: {v} вместо {expected}"
            );
        }
        assert_eq!(c.pixel(40, 5), WHITE);
        // Замкнутый контур: линия по периметру, центр пуст.
        let mut q = Canvas::new(60, 60, WHITE);
        q.draw_path(&[(10.0, 10.0), (50.0, 10.0), (50.0, 50.0), (10.0, 50.0)], true, 3.0, BLACK, 1.0);
        assert_eq!(q.pixel(30, 10), BLACK);
        assert_eq!(q.pixel(50, 30), BLACK);
        assert_eq!(q.pixel(30, 30), WHITE);
    }

    #[test]
    fn spray_draws_inside_radius_only() {
        let mut c = Canvas::new(100, 100, WHITE);
        let mut rng = 0x1234_5678u32;
        c.spray(50.0, 50.0, 20.0, 300, BLACK, 1.0, &mut rng);
        let mut dark = 0;
        for y in 0..100 {
            for x in 0..100 {
                let p = c.pixel(x, y);
                if p != WHITE {
                    dark += 1;
                    let d = ((x as f32 + 0.5 - 50.0).powi(2) + (y as f32 + 0.5 - 50.0).powi(2)).sqrt();
                    assert!(d <= 24.0, "точка ({x},{y}) вне радиуса: d={d}");
                }
            }
        }
        assert!(dark > 50, "распылитель почти ничего не нарисовал: {dark}");
        assert_eq!(c.pixel(2, 2), WHITE);
    }

    #[test]
    fn rotate_arbitrary_angle_expands_and_keeps_center() {
        // Горизонтальная красная полоса 40 × 10 на белом фоне.
        let mut c = Canvas::new(40, 10, WHITE);
        c.fill_region(0, 2, 40, 8, RED);
        // 90° по часовой: полоса становится вертикальной, размеры меняются местами.
        let r90 = c.rotated(90.0, WHITE);
        assert_eq!((r90.width, r90.height), (10, 40));
        assert_eq!(r90.pixel(5, 20), RED);
        assert_eq!(r90.pixel(2, 20), RED); // старая строка 7 → x'=2
        assert_eq!(r90.pixel(1, 20), WHITE); // старая строка 8 → x'=1
        assert_eq!(r90.pixel(9, 20), WHITE); // старая строка 0 → x'=9
        // 45°: размеры растут до описанного квадрата (≈ 36 × 36), центр цветной.
        let r45 = c.rotated(45.0, WHITE);
        assert!(r45.width >= 34 && r45.width <= 37, "w={}", r45.width);
        assert_eq!(r45.width, r45.height);
        assert_eq!(r45.pixel(r45.width / 2, r45.height / 2)[0], 255);
        // Угол 0 — точная копия.
        assert_eq!(c.rotated(0.0, WHITE).pixels, c.pixels);
        // Поворот на 360° почти совпадает.
        let r360 = c.rotated(360.0, WHITE);
        assert_eq!((r360.width, r360.height), (40, 10));
    }

    #[test]
    fn resize_canvas_with_anchors_does_not_scale() {
        // Угловой пиксель (0,0) красим в красный, (9,4) — в синий.
        let mut c = Canvas::new(10, 5, WHITE);
        c.fill_region(0, 0, 2, 2, RED);
        c.fill_region(8, 3, 10, 5, [0, 0, 255, 255]);
        // Больше, привязка к левому верхнему углу: пиксели на месте.
        let lt = c.resized_canvas(20, 10, -1, -1);
        assert_eq!((lt.width, lt.height), (20, 10));
        assert_eq!(lt.pixel(0, 0), RED);
        assert_eq!(lt.pixel(9, 4), [0, 0, 255, 255]);
        assert_eq!(lt.pixel(15, 8), WHITE);
        // Привязка к правому нижнему углу: рисунок сдвинут вправо-вниз.
        let rb = c.resized_canvas(20, 10, 1, 1);
        assert_eq!(rb.pixel(10, 5), RED);
        assert_eq!(rb.pixel(19, 9), [0, 0, 255, 255]);
        // Уменьшение с привязкой к центру обрезает края.
        let small = c.resized_canvas(6, 4, 0, 0);
        assert_eq!((small.width, small.height), (6, 4));
        assert_eq!(small.pixel(1, 1), WHITE); // (0,0) исходного остался за границей
        // Уменьшение с левым верхним якорем сохраняет (0,0).
        let crop = c.resized_canvas(6, 4, -1, -1);
        assert_eq!(crop.pixel(0, 0), RED);
        assert_eq!(crop.pixel(5, 3), WHITE);
    }
}
