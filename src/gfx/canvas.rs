use super::font::Font;
use super::image::Img;
use crate::core::types::Color;

#[inline]
fn blend(d: &mut u32, c: Color, cov: f32) {
    let a = (cov * c.a as f32 + 0.5) as i32;
    if a <= 0 {
        return;
    }
    if a >= 255 {
        *d = c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16 | 0xFF00_0000;
        return;
    }
    let (mut dr, mut dg, mut db) = ((*d & 255) as i32, ((*d >> 8) & 255) as i32, ((*d >> 16) & 255) as i32);
    dr += (c.r as i32 - dr) * a / 255;
    dg += (c.g as i32 - dg) * a / 255;
    db += (c.b as i32 - db) * a / 255;
    *d = dr as u32 | (dg as u32) << 8 | (db as u32) << 16 | 0xFF00_0000;
}

#[inline]
fn blend_span(span: &mut [u32], c: Color) {
    let a = c.a as u32;
    if a == 0 {
        return;
    }
    if a >= 255 {
        span.fill(c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16 | 0xFF00_0000);
        return;
    }
    let a = a + (a >> 7);
    let k = 256 - a;
    let pre_rb = (c.r as u32 | (c.b as u32) << 16) * a;
    let pre_g = (c.g as u32) * a;
    for d in span.iter_mut() {
        let dv = *d;
        let rb = (((dv & 0x00FF_00FF) * k + pre_rb) >> 8) & 0x00FF_00FF;
        let g = (((dv & 0x0000_FF00) * k + (pre_g << 8)) >> 8) & 0x0000_FF00;
        *d = rb | g | 0xFF00_0000;
    }
}

#[inline]
fn blend_u8(d: &mut u32, c: Color, cov: u8) {
    let a = if c.a == 255 { cov as i32 } else { (cov as i32 * c.a as i32 + 127) / 255 };
    if a <= 0 {
        return;
    }
    if a >= 255 {
        *d = c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16 | 0xFF00_0000;
        return;
    }
    let (mut dr, mut dg, mut db) = ((*d & 255) as i32, ((*d >> 8) & 255) as i32, ((*d >> 16) & 255) as i32);
    dr += (c.r as i32 - dr) * a / 255;
    dg += (c.g as i32 - dg) * a / 255;
    db += (c.b as i32 - db) * a / 255;
    *d = dr as u32 | (dg as u32) << 8 | (db as u32) << 16 | 0xFF00_0000;
}

fn sd_round(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    (mx * mx + my * my).sqrt() + qx.max(qy).min(0.0) - r
}

fn sd_round4(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, radii: [f32; 4]) -> f32 {
    let left = px < cx;
    let top = py < cy;
    let r = match (left, top) { (true, true) => radii[0], (false, true) => radii[1], (true, false) => radii[2], (false, false) => radii[3] };
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let (mx, my) = (qx.max(0.0), qy.max(0.0));
    (mx * mx + my * my).sqrt() + qx.max(qy).min(0.0) - r
}

fn sd_ell(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let (nx, ny) = ((px - cx) / rx, (py - cy) / ry);
    ((nx * nx + ny * ny).sqrt() - 1.0) * rx.min(ry)
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    pub font: Font,
    pub ts: f32,
    pub tx: f32,
    pub ty: f32,
    pub cx0: i32,
    pub cy0: i32,
    pub cx1: i32,
    pub cy1: i32,
}

impl Canvas {
    pub fn swap_font(&mut self, font: &mut Font) {
        std::mem::swap(&mut self.font, font);
    }
    pub fn new(font: Font) -> Canvas {
        Canvas { w: 0, h: 0, px: Vec::new(), font, ts: 1.0, tx: 0.0, ty: 0.0, cx0: 0, cy0: 0, cx1: 0, cy1: 0 }
    }
    pub fn resize(&mut self, w: i32, h: i32) {
        if w == self.w && h == self.h {
            return;
        }
        self.w = w;
        self.h = h;
        self.px = vec![0xFF00_0000; (w.max(0) * h.max(0)) as usize];
        self.reset_clip();
    }
    pub fn clear(&mut self, c: Color) {
        let v = c.r as u32 | (c.g as u32) << 8 | (c.b as u32) << 16 | 0xFF00_0000;
        self.px.fill(v);
    }
    pub fn set_transform(&mut self, s: f32, x: f32, y: f32) {
        self.ts = s;
        self.tx = x;
        self.ty = y;
    }
    pub fn identity(&mut self) {
        self.ts = 1.0;
        self.tx = 0.0;
        self.ty = 0.0;
    }
    pub fn set_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.cx0 = (x.floor() as i32).max(0);
        self.cy0 = (y.floor() as i32).max(0);
        self.cx1 = ((x + w).ceil() as i32).min(self.w);
        self.cy1 = ((y + h).ceil() as i32).min(self.h);
    }
    pub fn clip_rect(&self) -> (i32, i32, i32, i32) {
        (self.cx0, self.cy0, self.cx1, self.cy1)
    }
    pub fn restore_clip(&mut self, c: (i32, i32, i32, i32)) {
        (self.cx0, self.cy0, self.cx1, self.cy1) = c;
    }
    pub fn clip_intersect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.cx0 = self.cx0.max(x.floor() as i32).max(0);
        self.cy0 = self.cy0.max(y.floor() as i32).max(0);
        self.cx1 = self.cx1.min((x + w).ceil() as i32).min(self.w);
        self.cy1 = self.cy1.min((y + h).ceil() as i32).min(self.h);
    }
    pub fn reset_clip(&mut self) {
        self.cx0 = 0;
        self.cy0 = 0;
        self.cx1 = self.w;
        self.cy1 = self.h;
    }

    fn raster<F: Fn(f32, f32) -> (f32, Color)>(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, f: F) {
        let ix0 = self.cx0.max(x0.floor() as i32);
        let iy0 = self.cy0.max(y0.floor() as i32);
        let ix1 = self.cx1.min(x1.ceil() as i32);
        let iy1 = self.cy1.min(y1.ceil() as i32);
        for j in iy0..iy1 {
            let row = j as usize * self.w as usize;
            for i in ix0..ix1 {
                let (a, c) = f(i as f32 + 0.5, j as f32 + 0.5);
                if a > 0.0 {
                    blend(&mut self.px[row + i as usize], c, a.min(1.0));
                }
            }
        }
    }

    /// Скруглённый прямоугольник: середина строки заливается сплошным куском, SDF считается только у краёв.
    fn rrect<G: Fn(f32) -> Color>(&mut self, x: f32, y: f32, ww: f32, hh: f32, r: f32, col: G) {
        let (cx, cy, hx, hy) = (x + ww / 2.0, y + hh / 2.0, ww / 2.0, hh / 2.0);
        let ix0 = self.cx0.max((x - 1.0).floor() as i32);
        let iy0 = self.cy0.max((y - 1.0).floor() as i32);
        let ix1 = self.cx1.min((x + ww + 1.0).ceil() as i32);
        let iy1 = self.cy1.min((y + hh + 1.0).ceil() as i32);
        let (ax, ay) = (hx - r - 1.0, hy - r - 1.0);
        let fx0 = if ax >= 0.0 { ((cx - ax - 0.5).ceil() as i32).max(ix0) } else { ix1 };
        let fx1 = if ax >= 0.0 { (((cx + ax - 0.5).floor() as i32) + 1).min(ix1) } else { ix1 };
        let wide = self.w as usize;
        for j in iy0..iy1 {
            let py = j as f32 + 0.5;
            let c = col(py);
            let row = j as usize * wide;
            let solid = ay >= 0.0 && (py - cy).abs() <= ay && fx0 < fx1;
            let (e0, e1) = if solid { (fx0, fx1) } else { (ix1, ix1) };
            for i in ix0..e0.min(ix1) {
                let a = 0.5 - sd_round(i as f32 + 0.5, py, cx, cy, hx, hy, r);
                if a > 0.0 {
                    blend(&mut self.px[row + i as usize], c, a.min(1.0));
                }
            }
            if solid {
                blend_span(&mut self.px[row + e0 as usize..row + e1 as usize], c);
                for i in e1..ix1 {
                    let a = 0.5 - sd_round(i as f32 + 0.5, py, cx, cy, hx, hy, r);
                    if a > 0.0 {
                        blend(&mut self.px[row + i as usize], c, a.min(1.0));
                    }
                }
            }
        }
    }

    pub fn fill_rect_corners(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color, radii: [f32; 4]) {
        let (ts, tx, ty) = (self.ts, self.tx, self.ty);
        let (x, y, ww, hh) = (x * ts + tx, y * ts + ty, w * ts, h * ts);
        let max_r = ww.min(hh) / 2.0;
        let rs = radii.map(|r| (r * ts).clamp(0.0, max_r));
        if (rs[0] - rs[1]).abs() < 0.01 && (rs[1] - rs[2]).abs() < 0.01 && (rs[2] - rs[3]).abs() < 0.01 {
            self.rrect(x, y, ww, hh, rs[0], |_| c);
            return;
        }
        let (cx, cy, hx, hy) = (x + ww / 2.0, y + hh / 2.0, ww / 2.0, hh / 2.0);
        let ix0 = self.cx0.max((x - 1.0).floor() as i32);
        let iy0 = self.cy0.max((y - 1.0).floor() as i32);
        let ix1 = self.cx1.min((x + ww + 1.0).ceil() as i32);
        let iy1 = self.cy1.min((y + hh + 1.0).ceil() as i32);
        let wide = self.w as usize;
        for j in iy0..iy1 {
            let py = j as f32 + 0.5;
            let row = j as usize * wide;
            let top = py < cy;
            let (rl, rr) = if top { (rs[0], rs[1]) } else { (rs[2], rs[3]) };
            let in_y = py >= y + 0.5 && py <= y + hh - 0.5;
            let lpad = if (top && py < y + rl + 0.5) || (!top && py > y + hh - rl - 0.5) { rl } else { 0.0 };
            let rpad = if (top && py < y + rr + 0.5) || (!top && py > y + hh - rr - 0.5) { rr } else { 0.0 };
            let fx0 = ((x + lpad + 0.5).ceil() as i32).max(ix0);
            let fx1 = (((x + ww - rpad - 0.5).floor() as i32) + 1).min(ix1);
            if in_y && fx0 < fx1 {
                for i in ix0..fx0.min(ix1) {
                    let a = 0.5 - sd_round4(i as f32 + 0.5, py, cx, cy, hx, hy, rs);
                    if a > 0.0 {
                        blend(&mut self.px[row + i as usize], c, a.min(1.0));
                    }
                }
                blend_span(&mut self.px[row + fx0 as usize..row + fx1 as usize], c);
                for i in fx1..ix1 {
                    let a = 0.5 - sd_round4(i as f32 + 0.5, py, cx, cy, hx, hy, rs);
                    if a > 0.0 {
                        blend(&mut self.px[row + i as usize], c, a.min(1.0));
                    }
                }
            } else {
                for i in ix0..ix1 {
                    let a = 0.5 - sd_round4(i as f32 + 0.5, py, cx, cy, hx, hy, rs);
                    if a > 0.0 {
                        blend(&mut self.px[row + i as usize], c, a.min(1.0));
                    }
                }
            }
        }
    }


    /// Повёрнутый прямоугольник со скруглёнными углами (угол в градусах).
    pub fn fill_rect_rot(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color, radii: [f32; 4], deg: f32) {
        if deg.abs() < 0.05 {
            self.fill_rect_corners(x, y, w, h, c, radii);
            return;
        }
        if c.a == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let ts = self.ts;
        let (sx, sy, sw, sh) = (x * ts + self.tx, y * ts + self.ty, w * ts, h * ts);
        let (cx, cy, hx, hy) = (sx + sw * 0.5, sy + sh * 0.5, sw * 0.5, sh * 0.5);
        let rad = deg.to_radians();
        let (sn, cs) = rad.sin_cos();
        let bound = hx * cs.abs() + hy * sn.abs() + 2.0;
        let bound_y = hx * sn.abs() + hy * cs.abs() + 2.0;
        let lim = sw.min(sh) * 0.5;
        let rs = [(radii[0] * ts).min(lim), (radii[1] * ts).min(lim), (radii[2] * ts).min(lim), (radii[3] * ts).min(lim)];
        let ix0 = self.cx0.max((cx - bound).floor() as i32);
        let iy0 = self.cy0.max((cy - bound_y).floor() as i32);
        let ix1 = self.cx1.min((cx + bound).ceil() as i32);
        let iy1 = self.cy1.min((cy + bound_y).ceil() as i32);
        let wide = self.w as usize;
        for j in iy0..iy1 {
            let dy = j as f32 + 0.5 - cy;
            let row = j as usize * wide;
            for i in ix0..ix1 {
                let dx = i as f32 + 0.5 - cx;
                let lx = dx * cs + dy * sn;
                let ly = -dx * sn + dy * cs;
                let a = 0.5 - sd_round4(cx + lx, cy + ly, cx, cy, hx, hy, rs);
                if a > 0.0 {
                    blend(&mut self.px[row + i as usize], c, a.min(1.0));
                }
            }
        }
    }

    /// Быстрая горизонтальная линия в 1 пиксель кадра (без сглаживания и без преобразования ts/tx/ty), с учётом обрезки.
    /// Для сетки и разделителей: обычный `fill_rect` считает SDF для каждого пикселя тонкой полоски.
    pub fn hline_px(&mut self, x0: i32, x1: i32, y: i32, c: Color) {
        if y < self.cy0 || y >= self.cy1 {
            return;
        }
        let (a, b) = (x0.max(self.cx0), x1.min(self.cx1));
        if a < b {
            let row = y as usize * self.w as usize;
            blend_span(&mut self.px[row + a as usize..row + b as usize], c);
        }
    }

    /// Быстрая вертикальная линия в 1 пиксель кадра (см. `hline_px`).
    pub fn vline_px(&mut self, x: i32, y0: i32, y1: i32, c: Color) {
        if x < self.cx0 || x >= self.cx1 {
            return;
        }
        let (a, b) = (y0.max(self.cy0), y1.min(self.cy1));
        let w = self.w as usize;
        for j in a..b {
            blend_span(&mut self.px[j as usize * w + x as usize..j as usize * w + x as usize + 1], c);
        }
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color, radius: f32) {
        let (ts, tx, ty) = (self.ts, self.tx, self.ty);
        let (x, y, ww, hh) = (x * ts + tx, y * ts + ty, w * ts, h * ts);
        let r = (radius * ts).min(ww.min(hh) / 2.0);
        self.rrect(x, y, ww, hh, r, |_| c);
    }

    /// Вертикальный градиент в скруглённом прямоугольнике.
    pub fn fill_gradient(&mut self, x: f32, y: f32, w: f32, h: f32, top: Color, bottom: Color, radius: f32) {
        let (ts, tx, ty) = (self.ts, self.tx, self.ty);
        let (x, y, ww, hh) = (x * ts + tx, y * ts + ty, w * ts, h * ts);
        let r = (radius * ts).min(ww.min(hh) / 2.0);
        self.rrect(x, y, ww, hh, r, |py| top.mix(bottom, ((py - y) / hh.max(1.0)).clamp(0.0, 1.0)));
    }

    pub fn stroke_rect(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: Color, radius: f32) {
        self.stroke_rect_impl(x, y, w, h, t, c, radius, true);
    }

    /// Обводка. Раньше считалась по всей площади прямоугольника (SDF на каждый пиксель, в том числе внутри),
    /// теперь — только по полосам у краёв: результат тот же, но у крупной рамки в десятки раз меньше пикселей.
    fn stroke_rect_impl(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: Color, radius: f32, banded: bool) {
        let (ts, tx, ty) = (self.ts, self.tx, self.ty);
        let (x, y, ww, hh, th) = (x * ts + tx, y * ts + ty, w * ts, h * ts, (t * ts).max(1.0));
        let r = (radius * ts).min(ww.min(hh) / 2.0);
        let (cx, cy, hx, hy) = (x + ww / 2.0, y + hh / 2.0, ww / 2.0, hh / 2.0);
        let f = move |px: f32, py: f32| {
            let d = sd_round(px, py, cx, cy, hx, hy, r);
            (0.5 - ((d + th / 2.0).abs() - th / 2.0), c)
        };
        let (ix0, iy0) = ((x - 1.0).floor() as i32, (y - 1.0).floor() as i32);
        let (ix1, iy1) = ((x + ww + 1.0).ceil() as i32, (y + hh + 1.0).ceil() as i32);
        let tb = th.ceil() as i32 + 2; // ширина полосы вдоль прямой стороны
        let rb = r.ceil() as i32 + tb; // ширина полосы в зоне скруглённого угла
        if !banded || iy1 - iy0 < 2 * (rb + 4) || ix1 - ix0 < 2 * (rb + 4) {
            self.raster(ix0 as f32, iy0 as f32, ix1 as f32, iy1 as f32, f);
            return;
        }
        let ff = |s: &mut Self, a: i32, b: i32, c2: i32, d: i32| s.raster(a as f32, b as f32, c2 as f32, d as f32, &f);
        // сверху и снизу — на всю ширину
        ff(self, ix0, iy0, ix1, iy0 + tb + 2);
        ff(self, ix0, iy1 - tb - 2, ix1, iy1);
        // зоны скруглённых углов: только левый и правый края шириной rb
        for (ya, yb) in [(iy0 + tb + 2, iy0 + rb + 2), (iy1 - rb - 2, iy1 - tb - 2)] {
            ff(self, ix0, ya, ix0 + rb, yb);
            ff(self, ix1 - rb, ya, ix1, yb);
        }
        // середина — две узкие полосы
        let (ym0, ym1) = (iy0 + rb + 2, iy1 - rb - 2);
        ff(self, ix0, ym0, ix0 + tb, ym1);
        ff(self, ix1 - tb, ym0, ix1, ym1);
    }

    #[cfg(test)]
    pub fn stroke_rect_reference(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, c: Color, radius: f32) {
        self.stroke_rect_impl(x, y, w, h, t, c, radius, false);
    }

    pub fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Color) {
        let (x, y) = (cx * self.ts + self.tx, cy * self.ts + self.ty);
        let (rx, ry) = ((rx * self.ts).max(0.5), (ry * self.ts).max(0.5));
        self.raster(x - rx - 1.0, y - ry - 1.0, x + rx + 1.0, y + ry + 1.0, |px, py| (0.5 - sd_ell(px, py, x, y, rx, ry), c));
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        self.fill_ellipse(cx, cy, r, r, c);
    }

    pub fn fill_ellipse_gradient(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, top: Color, bottom: Color) {
        let (x, y) = (cx * self.ts + self.tx, cy * self.ts + self.ty);
        let (rx, ry) = ((rx * self.ts).max(0.5), (ry * self.ts).max(0.5));
        self.raster(x - rx - 1.0, y - ry - 1.0, x + rx + 1.0, y + ry + 1.0, |px, py| {
            let t = ((py - (y - ry)) / (2.0 * ry)).clamp(0.0, 1.0);
            (0.5 - sd_ell(px, py, x, y, rx, ry), top.mix(bottom, t))
        });
    }

    pub fn stroke_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, t: f32, c: Color) {
        let (x, y) = (cx * self.ts + self.tx, cy * self.ts + self.ty);
        let (rx, ry, th) = ((rx * self.ts).max(0.5), (ry * self.ts).max(0.5), (t * self.ts).max(1.0));
        self.raster(x - rx - 1.0, y - ry - 1.0, x + rx + 1.0, y + ry + 1.0, |px, py| {
            let d = sd_ell(px, py, x, y, rx, ry);
            (0.5 - ((d + th / 2.0).abs() - th / 2.0), c)
        });
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, c: Color) {
        let (ax, ay, bx, by) = (x1 * self.ts + self.tx, y1 * self.ts + self.ty, x2 * self.ts + self.tx, y2 * self.ts + self.ty);
        let r = (width * self.ts / 2.0).max(0.5);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        self.raster(ax.min(bx) - r - 1.0, ay.min(by) - r - 1.0, ax.max(bx) + r + 1.0, ay.max(by) + r + 1.0, |px, py| {
            let t = if len2 > 0.0 { (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let (qx, qy) = (px - (ax + dx * t), py - (ay + dy * t));
            (0.5 - ((qx * qx + qy * qy).sqrt() - r), c)
        });
    }

    /// Мягкая тень: плавные расширяющиеся полупрозрачные слои без резких ступенек.
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, spread: f32, c: Color) {
        if spread <= 0.5 {
            self.fill_rect(x, y, w, h, c, radius);
            return;
        }
        let steps = 6;
        let base_a = c.a as f32 / 255.0;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let g = spread * (1.0 - t);
            let a = base_a * (0.04 + 0.14 * t * t);
            self.fill_rect(x - g * 0.6, y - g * 0.6, w + g * 1.2, h + g * 1.2, c.alpha(a), radius + g * 0.6);
        }
    }

    pub fn shadow_corners(&mut self, x: f32, y: f32, w: f32, h: f32, radii: [f32; 4], spread: f32, c: Color, rot: f32) {
        if spread <= 0.5 {
            self.fill_rect_rot(x, y, w, h, c, radii, rot);
            return;
        }
        let steps = 6;
        let base_a = c.a as f32 / 255.0;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let g = spread * (1.0 - t);
            let a = base_a * (0.04 + 0.14 * t * t);
            let rs = radii.map(|r| if r > 0.0 { r + g * 0.6 } else { g * 0.6 });
            self.fill_rect_rot(x - g * 0.6, y - g * 0.6, w + g * 1.2, h + g * 1.2, c.alpha(a), rs, rot);
        }
    }

    pub fn overlay(&mut self, c: Color) {
        if c.a == 0 {
            return;
        }
        for p in self.px.iter_mut() {
            blend(p, c, 1.0);
        }
    }

    pub fn text_width(&mut self, s: &str, size: f32) -> f32 {
        let p = ((size * self.ts).round() as i32).max(6);
        self.font.width(s, p) / self.ts
    }

    fn draw_stroke_rings(&mut self, s: &str, x: f32, yc: f32, size: f32, stroke: f32, stroke_c: Color, align: i32) {
        self.text_impl(s, x, yc, size, stroke_c, align, stroke * self.ts);
    }

    pub fn text_stroked(&mut self, s: &str, x: f32, yc: f32, size: f32, c: Color, stroke: f32, stroke_c: Color, align: i32) {
        if stroke > 0.0 {
            self.draw_stroke_rings(s, x, yc, size, stroke, stroke_c, align);
        }
        self.text(s, x, yc, size, c, align);
    }

    pub fn text_godot(&mut self, s: &str, x: f32, yc: f32, size: f32, c: Color, stroke: f32, stroke_c: Color, sx: f32, sy: f32, shadow_c: Color, align: i32) {
        let has_shadow = sx.abs() > 0.01 || sy.abs() > 0.01;
        if stroke > 0.0 {
            if has_shadow {
                self.draw_stroke_rings(s, x + sx, yc + sy, size, stroke, stroke_c, align);
            }
            self.draw_stroke_rings(s, x, yc, size, stroke, stroke_c, align);
        }
        if has_shadow {
            self.text(s, x + sx, yc + sy, size, shadow_c, align);
        }
        self.text(s, x, yc, size, c, align);
    }

    /// align: 0 — слева, 1 — по центру, 2 — справа. `yc` — вертикальный центр строки.
    pub fn text(&mut self, s: &str, x: f32, yc: f32, size: f32, c: Color, align: i32) {
        self.text_impl(s, x, yc, size, c, align, 0.0);
    }

    fn text_impl(&mut self, s: &str, x: f32, yc: f32, size: f32, c: Color, align: i32, stroke_px: f32) {
        if s.is_empty() {
            return;
        }
        let p = ((size * self.ts).round() as i32).max(6);
        let wpx = self.font.width(s, p);
        let (asc, desc) = self.font.vmetrics(p);
        let mut xx = x * self.ts + self.tx;
        let yy = yc * self.ts + self.ty;
        if align == 1 {
            xx -= wpx / 2.0;
        } else if align == 2 {
            xx -= wpx;
        }
        let by = (yy + (asc + desc) / 2.0).round() as i32;
        let mut pen = xx;
        let (cx0, cy0, cx1, cy1, w) = (self.cx0, self.cy0, self.cx1, self.cy1, self.w as usize);
        for ch in s.chars() {
            let adv = self.font.glyph(ch, p).adv;
            let g = if stroke_px > 0.05 { self.font.stroked_glyph(ch, p, stroke_px) } else { self.font.glyph(ch, p) };
            let (gx, gy) = (pen.round() as i32 + g.xoff, by + g.yoff);
            let j0 = (cy0 - gy).max(0);
            let j1 = (cy1 - gy).min(g.h);
            let i0 = (cx0 - gx).max(0);
            let i1 = (cx1 - gx).min(g.w);
            if j0 < j1 && i0 < i1 {
                for j in j0..j1 {
                    let row = (gy + j) as usize * w;
                    let grow = (j * g.w) as usize;
                    for i in i0..i1 {
                        let a = g.bmp[grow + i as usize];
                        if a != 0 {
                            blend_u8(&mut self.px[row + (gx + i) as usize], c, a);
                        }
                    }
                }
            }
            pen += adv;
        }
    }

    /// Разбивает текст на строки по ширине (в пикселях холста при текущем масштабе).
    pub fn wrap(&mut self, s: &str, size: f32, max_w: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for para in s.split('\n') {
            let mut cur = String::new();
            for word in para.split(' ') {
                let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                if self.text_width(&trial, size) <= max_w {
                    cur = trial;
                    continue;
                }
                if !cur.is_empty() {
                    lines.push(std::mem::take(&mut cur));
                }
                for ch in word.chars() {
                    let part = format!("{cur}{ch}");
                    if !cur.is_empty() && self.text_width(&part, size) > max_w {
                        lines.push(std::mem::take(&mut cur));
                    }
                    cur.push(ch);
                }
            }
            lines.push(cur);
        }
        lines
    }

    /// Явный размер шрифта: слова не рвутся по буквам. Если самое длинное слово шире рамки,
    /// размер уменьшается (не ниже min_size); по высоте текст может выходить за рамку.
    pub fn wrap_words(&mut self, s: &str, size: f32, min_size: f32, max_w: f32) -> (f32, Vec<String>) {
        let mut fs = size.max(min_size);
        while fs > min_size
            && s.split(|c| c == ' ' || c == '\n').any(|w| !w.is_empty() && self.text_width(w, fs) > max_w)
        {
            fs = (fs * 0.92).max(min_size);
        }
        let lines = self.wrap(s, fs, max_w);
        (fs, lines)
    }

    /// Подбирает размер шрифта и переносит по словам так, чтобы текст поместился в (max_w, max_h),
    /// не разрывая слова по буквам, пока шрифт не дойдёт до min_size.
    pub fn wrap_fit(&mut self, s: &str, max_size: f32, min_size: f32, max_w: f32, max_h: f32) -> (f32, Vec<String>) {
        let mut fs = max_size.max(min_size);
        if !s.contains('\n') && self.text_width(s, fs) <= max_w && fs * 1.2 <= max_h {
            return (fs, vec![s.to_string()]);
        }
        loop {
            let word_overflow = fs > min_size
                && s.split(|c| c == ' ' || c == '\n')
                    .any(|w| !w.is_empty() && self.text_width(w, fs) > max_w);
            if word_overflow {
                fs = (fs * 0.9).max(min_size);
                continue;
            }
            let lines = self.wrap(s, fs, max_w);
            let total_h = lines.len() as f32 * fs * 1.2;
            if total_h <= max_h || fs <= min_size {
                return (fs, lines);
            }
            fs = (fs * 0.9).max(min_size);
        }
    }

    /// Картинка (предумноженная альфа) в прямоугольник экранных координат с билинейной фильтрацией.
    pub fn blit(&mut self, im: &Img, x: f32, y: f32, w: f32, h: f32) {
        if im.w == 0 || im.h == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let (j0, j1) = (self.cy0.max(y as i32), self.cy1.min((y + h) as i32));
        let (i0, i1) = (self.cx0.max(x as i32), self.cx1.min((x + w) as i32));
        if j0 >= j1 || i0 >= i1 {
            return;
        }
        let step_x = ((im.w as f64 / w as f64) * 65536.0) as i64;
        let start_x = (((i0 as f64 + 0.5 - x as f64) * im.w as f64 / w as f64 - 0.5) * 65536.0) as i64;
        let max_sx = (im.w - 1) as i64;
        let max_sy = (im.h - 1) as i64;
        let max_sx_fp = max_sx << 16;
        let max_sy_fp = max_sy << 16;
        let wide = self.w as usize;
        let iw = im.w as usize;
        if im.opaque {
            for j in j0..j1 {
                let sy_fp = ((((j as f64 + 0.5 - y as f64) * im.h as f64 / h as f64 - 0.5) * 65536.0) as i64).clamp(0, max_sy_fp);
                let y0 = (sy_fp >> 16) as usize;
                let (y1, fy) = if y0 < max_sy as usize { (y0 + 1, ((sy_fp >> 8) & 255) as u32) } else { (y0, 0) };
                let iy = 256 - fy;
                let row0 = &im.px[y0 * iw..y0 * iw + iw];
                let row1 = &im.px[y1 * iw..y1 * iw + iw];
                let dst = &mut self.px[j as usize * wide..];
                let mut sx_fp = start_x;
                for i in i0..i1 {
                    let cx = sx_fp.clamp(0, max_sx_fp);
                    let x0 = (cx >> 16) as usize;
                    let (x1, fx) = if x0 < max_sx as usize { (x0 + 1, ((cx >> 8) & 255) as u32) } else { (x0, 0) };
                    let ix = 256 - fx;
                    let w00 = ix * iy;
                    let w10 = fx * iy;
                    let w01 = ix * fy;
                    let w11 = fx * fy;
                    let p00 = row0[x0];
                    let p10 = row0[x1];
                    let p01 = row1[x0];
                    let p11 = row1[x1];
                    let r = ((p00 & 255) * w00 + (p10 & 255) * w10 + (p01 & 255) * w01 + (p11 & 255) * w11) >> 16;
                    let g = (((p00 >> 8) & 255) * w00 + ((p10 >> 8) & 255) * w10 + ((p01 >> 8) & 255) * w01 + ((p11 >> 8) & 255) * w11) >> 16;
                    let b = (((p00 >> 16) & 255) * w00 + ((p10 >> 16) & 255) * w10 + ((p01 >> 16) & 255) * w01 + ((p11 >> 16) & 255) * w11) >> 16;
                    dst[i as usize] = r | (g << 8) | (b << 16) | 0xFF00_0000;
                    sx_fp += step_x;
                }
            }
            return;
        }
        for j in j0..j1 {
            let sy_fp = ((((j as f64 + 0.5 - y as f64) * im.h as f64 / h as f64 - 0.5) * 65536.0) as i64).clamp(0, max_sy_fp);
            let y0 = (sy_fp >> 16) as usize;
            let (y1, fy) = if y0 < max_sy as usize { (y0 + 1, ((sy_fp >> 8) & 255) as u32) } else { (y0, 0) };
            let iy = 256 - fy;
            let row0 = &im.px[y0 * iw..y0 * iw + iw];
            let row1 = &im.px[y1 * iw..y1 * iw + iw];
            let dst = &mut self.px[j as usize * wide..];
            let mut sx_fp = start_x;
            for i in i0..i1 {
                let cx = sx_fp.clamp(0, max_sx_fp);
                let x0 = (cx >> 16) as usize;
                let (x1, fx) = if x0 < max_sx as usize { (x0 + 1, ((cx >> 8) & 255) as u32) } else { (x0, 0) };
                let ix = 256 - fx;
                let w00 = ix * iy;
                let w10 = fx * iy;
                let w01 = ix * fy;
                let w11 = fx * fy;
                let p00 = row0[x0];
                let p10 = row0[x1];
                let p01 = row1[x0];
                let p11 = row1[x1];
                let a = ((p00 >> 24) * w00 + (p10 >> 24) * w10 + (p01 >> 24) * w01 + (p11 >> 24) * w11) >> 16;
                if a != 0 {
                    let r = ((p00 & 255) * w00 + (p10 & 255) * w10 + (p01 & 255) * w01 + (p11 & 255) * w11) >> 16;
                    let g = (((p00 >> 8) & 255) * w00 + ((p10 >> 8) & 255) * w10 + ((p01 >> 8) & 255) * w01 + ((p11 >> 8) & 255) * w11) >> 16;
                    let b = (((p00 >> 16) & 255) * w00 + ((p10 >> 16) & 255) * w10 + ((p01 >> 16) & 255) * w01 + ((p11 >> 16) & 255) * w11) >> 16;
                    if a == 255 {
                        dst[i as usize] = r | (g << 8) | (b << 16) | 0xFF00_0000;
                    } else {
                        let d = dst[i as usize];
                        let k = 255 - a;
                        let dr = (r + ((d & 255) * k / 255)).min(255);
                        let dg = (g + (((d >> 8) & 255) * k / 255)).min(255);
                        let db = (b + (((d >> 16) & 255) * k / 255)).min(255);
                        dst[i as usize] = dr | (dg << 8) | (db << 16) | 0xFF00_0000;
                    }
                }
                sx_fp += step_x;
            }
        }
    }


    /// Картинка с общей прозрачностью `alpha` (0..1) и билинейной фильтрацией.
    pub fn blit_alpha(&mut self, im: &Img, x: f32, y: f32, w: f32, h: f32, alpha: f32) {
        if alpha >= 0.999 {
            self.blit(im, x, y, w, h);
            return;
        }
        if alpha <= 0.001 || im.w == 0 || im.h == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let (j0, j1) = (self.cy0.max(y as i32), self.cy1.min((y + h) as i32));
        let (i0, i1) = (self.cx0.max(x as i32), self.cx1.min((x + w) as i32));
        if j0 >= j1 || i0 >= i1 {
            return;
        }
        let step_x = ((im.w as f64 / w as f64) * 65536.0) as i64;
        let start_x = (((i0 as f64 + 0.5 - x as f64) * im.w as f64 / w as f64 - 0.5) * 65536.0) as i64;
        let max_sx = (im.w - 1) as i64;
        let max_sy = (im.h - 1) as i64;
        let max_sx_fp = max_sx << 16;
        let max_sy_fp = max_sy << 16;
        let wide = self.w as usize;
        let iw = im.w as usize;
        let au = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
        for j in j0..j1 {
            let sy_fp = ((((j as f64 + 0.5 - y as f64) * im.h as f64 / h as f64 - 0.5) * 65536.0) as i64).clamp(0, max_sy_fp);
            let y0 = (sy_fp >> 16) as usize;
            let (y1, fy) = if y0 < max_sy as usize { (y0 + 1, ((sy_fp >> 8) & 255) as u32) } else { (y0, 0) };
            let iy = 256 - fy;
            let row0 = &im.px[y0 * iw..y0 * iw + iw];
            let row1 = &im.px[y1 * iw..y1 * iw + iw];
            let dst = &mut self.px[j as usize * wide..];
            let mut sx_fp = start_x;
            for i in i0..i1 {
                let cx = sx_fp.clamp(0, max_sx_fp);
                let x0 = (cx >> 16) as usize;
                let (x1, fx) = if x0 < max_sx as usize { (x0 + 1, ((cx >> 8) & 255) as u32) } else { (x0, 0) };
                let ix = 256 - fx;
                let w00 = ix * iy;
                let w10 = fx * iy;
                let w01 = ix * fy;
                let w11 = fx * fy;
                let p00 = row0[x0];
                let p10 = row0[x1];
                let p01 = row1[x0];
                let p11 = row1[x1];
                let ca = ((p00 >> 24) * w00 + (p10 >> 24) * w10 + (p01 >> 24) * w01 + (p11 >> 24) * w11) >> 16;
                let a = (ca * au) / 255;
                if a != 0 {
                    let cr = ((p00 & 255) * w00 + (p10 & 255) * w10 + (p01 & 255) * w01 + (p11 & 255) * w11) >> 16;
                    let cg = (((p00 >> 8) & 255) * w00 + ((p10 >> 8) & 255) * w10 + ((p01 >> 8) & 255) * w01 + ((p11 >> 8) & 255) * w11) >> 16;
                    let cb = (((p00 >> 16) & 255) * w00 + ((p10 >> 16) & 255) * w10 + ((p01 >> 16) & 255) * w01 + ((p11 >> 16) & 255) * w11) >> 16;
                    let d = dst[i as usize];
                    let k = 255 - a;
                    let r = ((cr * au / 255) + ((d & 255) * k / 255)).min(255);
                    let g = ((cg * au / 255) + (((d >> 8) & 255) * k / 255)).min(255);
                    let b = ((cb * au / 255) + (((d >> 16) & 255) * k / 255)).min(255);
                    dst[i as usize] = r | (g << 8) | (b << 16) | 0xFF00_0000;
                }
                sx_fp += step_x;
            }
        }
    }


    /// Картинка с прозрачностью, отражением по горизонтали и билинейной фильтрацией.
    pub fn blit_ex(&mut self, im: &Img, x: f32, y: f32, w: f32, h: f32, alpha: f32, flip_h: bool) {
        if !flip_h {
            self.blit_alpha(im, x, y, w, h, alpha);
            return;
        }
        if alpha <= 0.001 || im.w == 0 || im.h == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let (j0, j1) = (self.cy0.max(y as i32), self.cy1.min((y + h) as i32));
        let (i0, i1) = (self.cx0.max(x as i32), self.cx1.min((x + w) as i32));
        if j0 >= j1 || i0 >= i1 {
            return;
        }
        let step_x = ((im.w as f64 / w as f64) * 65536.0) as i64;
        let start_x = (((i0 as f64 + 0.5 - x as f64) * im.w as f64 / w as f64 - 0.5) * 65536.0) as i64;
        let max_sx = (im.w - 1) as i64;
        let max_sy = (im.h - 1) as i64;
        let max_sx_fp = max_sx << 16;
        let max_sy_fp = max_sy << 16;
        let wide = self.w as usize;
        let iw = im.w as usize;
        let au = (alpha.clamp(0.0, 1.0) * 255.0) as u32;
        for j in j0..j1 {
            let sy_fp = ((((j as f64 + 0.5 - y as f64) * im.h as f64 / h as f64 - 0.5) * 65536.0) as i64).clamp(0, max_sy_fp);
            let y0 = (sy_fp >> 16) as usize;
            let (y1, fy) = if y0 < max_sy as usize { (y0 + 1, ((sy_fp >> 8) & 255) as u32) } else { (y0, 0) };
            let iy = 256 - fy;
            let row0 = &im.px[y0 * iw..y0 * iw + iw];
            let row1 = &im.px[y1 * iw..y1 * iw + iw];
            let dst = &mut self.px[j as usize * wide..];
            let mut sx_fp = start_x;
            for i in i0..i1 {
                let cx = (max_sx_fp - sx_fp).clamp(0, max_sx_fp);
                let x0 = (cx >> 16) as usize;
                let (x1, fx) = if x0 < max_sx as usize { (x0 + 1, ((cx >> 8) & 255) as u32) } else { (x0, 0) };
                let ix = 256 - fx;
                let w00 = ix * iy;
                let w10 = fx * iy;
                let w01 = ix * fy;
                let w11 = fx * fy;
                let p00 = row0[x0];
                let p10 = row0[x1];
                let p01 = row1[x0];
                let p11 = row1[x1];
                let ca = ((p00 >> 24) * w00 + (p10 >> 24) * w10 + (p01 >> 24) * w01 + (p11 >> 24) * w11) >> 16;
                let a = (ca * au) / 255;
                if a != 0 {
                    let cr = ((p00 & 255) * w00 + (p10 & 255) * w10 + (p01 & 255) * w01 + (p11 & 255) * w11) >> 16;
                    let cg = (((p00 >> 8) & 255) * w00 + ((p10 >> 8) & 255) * w10 + ((p01 >> 8) & 255) * w01 + ((p11 >> 8) & 255) * w11) >> 16;
                    let cb = (((p00 >> 16) & 255) * w00 + ((p10 >> 16) & 255) * w10 + ((p01 >> 16) & 255) * w01 + ((p11 >> 16) & 255) * w11) >> 16;
                    if a == 255 {
                        dst[i as usize] = cr | (cg << 8) | (cb << 16) | 0xFF00_0000;
                    } else {
                        let d = dst[i as usize];
                        let k = 255 - a;
                        let r = ((cr * au / 255) + ((d & 255) * k / 255)).min(255);
                        let g = ((cg * au / 255) + (((d >> 8) & 255) * k / 255)).min(255);
                        let b = ((cb * au / 255) + (((d >> 16) & 255) * k / 255)).min(255);
                        dst[i as usize] = r | (g << 8) | (b << 16) | 0xFF00_0000;
                    }
                }
                sx_fp += step_x;
            }
        }
    }

    /// Быстрая отрисовка 1:1 (картинка уже нужного размера) в целочисленную позицию.
    /// Непрозрачная — построчное копирование, с альфой — «over» без умножений на пиксель там, где она 0 или 255.
    pub fn blit_1to1(&mut self, im: &Img, x: i32, y: i32, alpha: f32, flip_h: bool) {
        if im.w <= 0 || im.h <= 0 {
            return;
        }
        let au = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
        if au == 0 {
            return;
        }
        let (i0, i1) = (self.cx0.max(x), self.cx1.min(x + im.w));
        let (j0, j1) = (self.cy0.max(y), self.cy1.min(y + im.h));
        if i0 >= i1 || j0 >= j1 {
            return;
        }
        let (wide, iw) = (self.w as usize, im.w as usize);
        let len = (i1 - i0) as usize;
        let full = au >= 256;
        for j in j0..j1 {
            let srow = &im.px[(j - y) as usize * iw..(j - y) as usize * iw + iw];
            let drow = &mut self.px[j as usize * wide + i0 as usize..j as usize * wide + i1 as usize];
            if im.opaque && full {
                if flip_h {
                    let from = (x + im.w - i1) as usize; // столбец источника, соответствующий правому краю
                    for (d, s) in drow.iter_mut().zip(srow[from..from + len].iter().rev()) {
                        *d = *s;
                    }
                } else {
                    let from = (i0 - x) as usize;
                    drow.copy_from_slice(&srow[from..from + len]);
                }
                continue;
            }
            let put = |d: &mut u32, p: u32| {
                let p = if full {
                    p
                } else {
                    let rb = (((p & 0x00FF_00FF) * au) >> 8) & 0x00FF_00FF;
                    let g = (((p & 0x0000_FF00) * au) >> 8) & 0x0000_FF00;
                    let a = ((p >> 24) * au) >> 8;
                    rb | g | (a << 24)
                };
                let a = p >> 24;
                if a == 255 {
                    *d = p | 0xFF00_0000;
                } else if a != 0 {
                    let k = 256 - a;
                    let dv = *d;
                    let rb = (((dv & 0x00FF_00FF) * k) >> 8) & 0x00FF_00FF;
                    let g = (((dv & 0x0000_FF00) * k) >> 8) & 0x0000_FF00;
                    *d = ((p & 0x00FF_FFFF) + rb + g) | 0xFF00_0000;
                }
            };
            if flip_h {
                let from = (x + im.w - i1) as usize;
                for (d, s) in drow.iter_mut().zip(srow[from..from + len].iter().rev()) {
                    put(d, *s);
                }
            } else {
                let from = (i0 - x) as usize;
                for (d, s) in drow.iter_mut().zip(srow[from..from + len].iter()) {
                    put(d, *s);
                }
            }
        }
    }

    pub fn save_png(&self, path: &str) -> std::io::Result<()> {
        super::png::save(path, &self.px, self.w as usize, self.h as usize)
    }
}

#[cfg(test)]
mod stroke_tests {
    use super::*;

    #[test]
    fn banded_stroke_is_pixel_identical_to_full_raster() {
        let font = || Font::load(include_bytes!("../../assets/fonts/font.ttf").to_vec());
        let cases = [
            (10.3, 12.7, 300.0, 180.0, 1.0, 12.0),
            (5.0, 5.0, 200.0, 90.5, 2.0, 30.0),
            (20.0, 8.25, 140.0, 140.0, 3.5, 70.0),
            (0.5, 0.5, 80.0, 400.0, 1.0, 0.0),
            (-30.0, -20.0, 300.0, 200.0, 2.0, 16.0),
            (300.0, 100.0, 200.0, 300.0, 1.0, 12.0),
        ];
        for (x, y, w, h, t, r) in cases {
            let (mut a, mut b) = (Canvas::new(font()), Canvas::new(font()));
            for cv in [&mut a, &mut b] {
                cv.resize(420, 520);
                cv.clear(Color::rgb(0x202030));
            }
            a.stroke_rect(x, y, w, h, t, Color::WHITE.alpha(0.6), r);
            b.stroke_rect_reference(x, y, w, h, t, Color::WHITE.alpha(0.6), r);
            assert!(a.px == b.px, "stroke differs for {x} {y} {w} {h} {t} {r}");
        }
    }
}
