//! Минимальный растеризатор TrueType (glyf, quad-кривые, составные глифы, cmap 4/12)
//! с антиалиасингом по точному покрытию. Масштаб — как у stb_truetype:
//! `px` = высота строки (ascent - descent).
use crate::core::hash::FastMap;

#[derive(Default, Clone)]
pub struct Glyph {
    pub w: i32,
    pub h: i32,
    pub xoff: i32,
    pub yoff: i32,
    pub adv: f32,
    pub bmp: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Pt {
    x: f32,
    y: f32,
    on: bool,
}

pub struct Font {
    data: Vec<u8>,
    ok: bool,
    asc: f32,
    desc: f32,
    /// unitsPerEm: размер шрифта = размер em-квадрата (как в Godot/CSS), а не высота строки
    em: f32,
    num_glyphs: u32,
    num_hm: u32,
    long_loca: bool,
    glyf: usize,
    loca: usize,
    hmtx: usize,
    cmap: usize,
    cmap_fmt: u16,
    cache: FastMap<(u32, u32), Glyph>,
    stroke_cache: FastMap<(u32, u32, u32), Glyph>,
}

impl Default for Font {
    fn default() -> Self {
        Font {
            data: Vec::new(),
            ok: false,
            asc: 0.0,
            desc: 0.0,
            em: 0.0,
            num_glyphs: 0,
            num_hm: 0,
            long_loca: false,
            glyf: 0,
            loca: 0,
            hmtx: 0,
            cmap: 0,
            cmap_fmt: 0,
            cache: FastMap::default(),
            stroke_cache: FastMap::default(),
        }
    }
}

impl Font {
    fn u16(&self, o: usize) -> u32 {
        if o + 2 > self.data.len() {
            0
        } else {
            u16::from_be_bytes([self.data[o], self.data[o + 1]]) as u32
        }
    }
    fn i16(&self, o: usize) -> i32 {
        self.u16(o) as u16 as i16 as i32
    }
    fn u32(&self, o: usize) -> u32 {
        if o + 4 > self.data.len() {
            0
        } else {
            u32::from_be_bytes([
                self.data[o],
                self.data[o + 1],
                self.data[o + 2],
                self.data[o + 3],
            ])
        }
    }
    fn u8(&self, o: usize) -> u32 {
        self.data.get(o).copied().unwrap_or(0) as u32
    }

    pub fn load(data: Vec<u8>) -> Font {
        let mut f = Font {
            data,
            ..Default::default()
        };
        f.ok = f.init();
        f
    }
    pub fn ok(&self) -> bool {
        self.ok
    }

    fn table(&self, base: usize, tag: &[u8; 4]) -> Option<usize> {
        let n = self.u16(base + 4) as usize;
        for i in 0..n {
            let rec = base + 12 + i * 16;
            if self.data.get(rec..rec + 4)? == tag {
                return Some(self.u32(rec + 8) as usize);
            }
        }
        None
    }

    fn init(&mut self) -> bool {
        if self.data.len() < 12 {
            return false;
        }
        let mut base = 0usize;
        if &self.data[0..4] == b"ttcf" {
            base = self.u32(12) as usize;
        }
        let (Some(head), Some(maxp), Some(hhea), Some(hmtx), Some(loca), Some(glyf), Some(cmap)) = (
            self.table(base, b"head"),
            self.table(base, b"maxp"),
            self.table(base, b"hhea"),
            self.table(base, b"hmtx"),
            self.table(base, b"loca"),
            self.table(base, b"glyf"),
            self.table(base, b"cmap"),
        ) else {
            return false;
        };
        self.long_loca = self.i16(head + 50) != 0;
        self.num_glyphs = self.u16(maxp + 4);
        self.asc = self.i16(hhea + 4) as f32;
        self.desc = self.i16(hhea + 6) as f32;
        let upem = self.u16(head + 18) as f32;
        self.em = if upem >= 16.0 {
            upem
        } else {
            self.asc - self.desc
        };
        self.num_hm = self.u16(hhea + 34);
        self.hmtx = hmtx;
        self.loca = loca;
        self.glyf = glyf;
        // выбор подтаблицы cmap
        let n = self.u16(cmap + 2) as usize;
        let mut best: Option<(u32, usize, u16)> = None;
        for i in 0..n {
            let rec = cmap + 4 + i * 8;
            let (pid, eid, off) = (self.u16(rec), self.u16(rec + 2), self.u32(rec + 4) as usize);
            let sub = cmap + off;
            let fmt = self.u16(sub) as u16;
            let score = match (pid, eid, fmt) {
                (3, 10, 12) => 4,
                (0, _, 12) => 3,
                (3, 1, 4) => 2,
                (0, _, 4) => 1,
                _ => 0,
            };
            if score > 0 && best.map_or(true, |b| score > b.0) {
                best = Some((score, sub, fmt));
            }
        }
        let Some((_, sub, fmt)) = best else {
            return false;
        };
        self.cmap = sub;
        self.cmap_fmt = fmt;
        self.asc != self.desc
    }

    fn gid(&self, cp: u32) -> u32 {
        let t = self.cmap;
        if self.cmap_fmt == 12 {
            let n = self.u32(t + 12) as usize;
            let (mut lo, mut hi) = (0usize, n);
            while lo < hi {
                let mid = (lo + hi) / 2;
                let g = t + 16 + mid * 12;
                let (s, e) = (self.u32(g), self.u32(g + 4));
                if cp < s {
                    hi = mid;
                } else if cp > e {
                    lo = mid + 1;
                } else {
                    return self.u32(g + 8) + (cp - s);
                }
            }
            0
        } else {
            if cp > 0xFFFF {
                return 0;
            }
            let segx2 = self.u16(t + 6) as usize;
            let ends = t + 14;
            let starts = ends + segx2 + 2;
            let deltas = starts + segx2;
            let ranges = deltas + segx2;
            for i in 0..segx2 / 2 {
                if self.u16(ends + i * 2) >= cp {
                    let s = self.u16(starts + i * 2);
                    if s > cp {
                        return 0;
                    }
                    let delta = self.u16(deltas + i * 2);
                    let ro = self.u16(ranges + i * 2) as usize;
                    if ro == 0 {
                        return (cp + delta) & 0xFFFF;
                    }
                    let g = self.u16(ranges + i * 2 + ro + 2 * (cp - s) as usize);
                    return if g == 0 { 0 } else { (g + delta) & 0xFFFF };
                }
            }
            0
        }
    }

    fn glyph_range(&self, gid: u32) -> Option<(usize, usize)> {
        if gid >= self.num_glyphs {
            return None;
        }
        let (a, b) = if self.long_loca {
            (
                self.u32(self.loca + gid as usize * 4) as usize,
                self.u32(self.loca + gid as usize * 4 + 4) as usize,
            )
        } else {
            (
                self.u16(self.loca + gid as usize * 2) as usize * 2,
                self.u16(self.loca + gid as usize * 2 + 2) as usize * 2,
            )
        };
        if b <= a {
            None
        } else {
            Some((self.glyf + a, self.glyf + b))
        }
    }

    fn advance(&self, gid: u32) -> f32 {
        if self.num_hm == 0 {
            return 0.0;
        }
        let i = gid.min(self.num_hm - 1) as usize;
        self.u16(self.hmtx + i * 4) as f32
    }

    /// Контуры глифа в единицах шрифта.
    fn outline(&self, gid: u32, depth: u32) -> Vec<Vec<Pt>> {
        let Some((o, _)) = self.glyph_range(gid) else {
            return Vec::new();
        };
        let nc = self.i16(o);
        if nc >= 0 {
            self.simple(o, nc as usize)
        } else if depth < 6 {
            self.composite(o, depth)
        } else {
            Vec::new()
        }
    }

    fn simple(&self, o: usize, nc: usize) -> Vec<Vec<Pt>> {
        if nc == 0 {
            return Vec::new();
        }
        let ends: Vec<usize> = (0..nc).map(|i| self.u16(o + 10 + i * 2) as usize).collect();
        let npts = ends[nc - 1] + 1;
        let ilen = self.u16(o + 10 + nc * 2) as usize;
        let mut p = o + 12 + nc * 2 + ilen;
        let mut flags = Vec::with_capacity(npts);
        while flags.len() < npts {
            let f = self.u8(p) as u8;
            p += 1;
            flags.push(f);
            if f & 8 != 0 {
                let rep = self.u8(p);
                p += 1;
                for _ in 0..rep {
                    if flags.len() < npts {
                        flags.push(f);
                    }
                }
            }
            if p > self.data.len() {
                return Vec::new();
            }
        }
        let mut xs = vec![0i32; npts];
        let mut v = 0i32;
        for i in 0..npts {
            let f = flags[i];
            if f & 2 != 0 {
                let d = self.u8(p) as i32;
                p += 1;
                v += if f & 0x10 != 0 { d } else { -d };
            } else if f & 0x10 == 0 {
                v += self.i16(p);
                p += 2;
            }
            xs[i] = v;
        }
        let mut ys = vec![0i32; npts];
        v = 0;
        for i in 0..npts {
            let f = flags[i];
            if f & 4 != 0 {
                let d = self.u8(p) as i32;
                p += 1;
                v += if f & 0x20 != 0 { d } else { -d };
            } else if f & 0x20 == 0 {
                v += self.i16(p);
                p += 2;
            }
            ys[i] = v;
        }
        let mut out = Vec::new();
        let mut s = 0;
        for &e in &ends {
            if e < s || e >= npts {
                break;
            }
            out.push(
                (s..=e)
                    .map(|i| Pt {
                        x: xs[i] as f32,
                        y: ys[i] as f32,
                        on: flags[i] & 1 != 0,
                    })
                    .collect(),
            );
            s = e + 1;
        }
        out
    }

    fn composite(&self, o: usize, depth: u32) -> Vec<Vec<Pt>> {
        let mut p = o + 10;
        let mut out = Vec::new();
        loop {
            let flags = self.u16(p);
            let gi = self.u16(p + 2);
            p += 4;
            let (dx, dy);
            if flags & 1 != 0 {
                dx = self.i16(p) as f32;
                dy = self.i16(p + 2) as f32;
                p += 4;
            } else {
                dx = self.u8(p) as u8 as i8 as f32;
                dy = self.u8(p + 1) as u8 as i8 as f32;
                p += 2;
            }
            let (dx, dy) = if flags & 2 != 0 { (dx, dy) } else { (0.0, 0.0) };
            let f2 = |s: &Font, o: usize| s.i16(o) as f32 / 16384.0;
            let (mut a, mut b, mut c, mut d) = (1.0, 0.0, 0.0, 1.0);
            if flags & 8 != 0 {
                a = f2(self, p);
                d = a;
                p += 2;
            } else if flags & 0x40 != 0 {
                a = f2(self, p);
                d = f2(self, p + 2);
                p += 4;
            } else if flags & 0x80 != 0 {
                a = f2(self, p);
                b = f2(self, p + 2);
                c = f2(self, p + 4);
                d = f2(self, p + 6);
                p += 8;
            }
            for mut contour in self.outline(gi, depth + 1) {
                for pt in contour.iter_mut() {
                    let (x, y) = (pt.x, pt.y);
                    pt.x = a * x + c * y + dx;
                    pt.y = b * x + d * y + dy;
                }
                out.push(contour);
            }
            if flags & 0x20 == 0 || p > self.data.len() {
                break;
            }
        }
        out
    }

    pub fn vmetrics(&self, px: i32) -> (f32, f32) {
        if !self.ok {
            return (px as f32 * 0.8, -(px as f32) * 0.2);
        }
        let sc = px as f32 / self.em;
        (self.asc * sc, self.desc * sc)
    }

    /// Ширина строки без растеризации: берём продвижение из hmtx (или из кэша, если глиф уже нарисован).
    pub fn width(&mut self, s: &str, px: i32) -> f32 {
        if !self.ok {
            return 0.0;
        }
        let sc = px as f32 / self.em;
        let mut sum = 0.0;
        for c in s.chars() {
            sum += match self.cache.get(&(c as u32, px as u32)) {
                Some(g) => g.adv,
                None => self.advance(self.gid(c as u32)) * sc,
            };
        }
        sum
    }

    pub fn trim(&mut self) {
        if self.cache.len() > 5000 {
            self.cache.clear();
        }
    }

    pub fn stroked_glyph(&mut self, c: char, px: i32, radius: f32) -> &Glyph {
        let rq = ((radius * 2.0).round() as u32).clamp(1, 48);
        let key = (c as u32, px as u32, rq);
        if !self.stroke_cache.contains_key(&key) {
            if self.stroke_cache.len() > 4000 {
                self.stroke_cache.clear();
            }
            let base = self.glyph(c, px).clone();
            let g = dilate_glyph(&base, rq as f32 / 2.0);
            self.stroke_cache.insert(key, g);
        }
        &self.stroke_cache[&key]
    }

    pub fn glyph(&mut self, c: char, px: i32) -> &Glyph {
        let key = (c as u32, px as u32);
        // `render` берёт `&self`, поэтому `entry()` здесь не подходит (конфликт заимствований).
        #[allow(clippy::map_entry)]
        if !self.cache.contains_key(&key) {
            let g = if self.ok {
                self.render(c as u32, px)
            } else {
                Glyph::default()
            };
            self.cache.insert(key, g);
        }
        &self.cache[&key]
    }

    fn render(&self, cp: u32, px: i32) -> Glyph {
        let gid = self.gid(cp);
        let sc = px as f32 / self.em;
        let mut g = Glyph {
            adv: self.advance(gid) * sc,
            ..Default::default()
        };
        let contours = self.outline(gid, 0);
        if contours.is_empty() {
            return g;
        }
        // в пиксели, ось Y вниз
        let mut polys: Vec<Vec<(f32, f32)>> = Vec::new();
        for c in &contours {
            let pts: Vec<Pt> = c
                .iter()
                .map(|p| Pt {
                    x: p.x * sc,
                    y: -p.y * sc,
                    on: p.on,
                })
                .collect();
            polys.push(flatten(&pts));
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for poly in &polys {
            for &(x, y) in poly {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        if x0 > x1 {
            return g;
        }
        let (ox, oy) = (x0.floor() as i32, y0.floor() as i32);
        let w = ((x1.ceil() as i32) - ox).clamp(1, 512);
        let h = ((y1.ceil() as i32) - oy).clamp(1, 512);
        let stride = w as usize + 2;
        let mut acc = vec![0f32; stride * h as usize + 4];
        for poly in &polys {
            let n = poly.len();
            for i in 0..n {
                let (ax, ay) = poly[i];
                let (bx, by) = poly[(i + 1) % n];
                draw_line(
                    &mut acc,
                    stride,
                    w as usize,
                    h as usize,
                    (ax - ox as f32, ay - oy as f32),
                    (bx - ox as f32, by - oy as f32),
                );
            }
        }
        let mut bmp = vec![0u8; (w * h) as usize];
        for row in 0..h as usize {
            let mut sum = 0f32;
            for x in 0..stride {
                sum += acc[row * stride + x];
                if x < w as usize {
                    bmp[row * w as usize + x] = (sum.abs().min(1.0) * 255.0 + 0.5) as u8;
                }
            }
        }
        g.w = w;
        g.h = h;
        g.xoff = ox;
        g.yoff = oy;
        g.bmp = bmp;
        g
    }
}

fn flatten(pts: &[Pt]) -> Vec<(f32, f32)> {
    let n = pts.len();
    if n == 0 {
        return Vec::new();
    }
    let mid = |a: Pt, b: Pt| Pt {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
        on: true,
    };
    let first_on = pts.iter().position(|p| p.on);
    let (start, begin, count) = match first_on {
        Some(i) => (pts[i], i + 1, n - 1),
        None => (mid(pts[0], pts[n - 1]), 0, n),
    };
    let mut out = vec![(start.x, start.y)];
    let mut cur = start;
    let mut ctrl: Option<Pt> = None;
    let quad = |out: &mut Vec<(f32, f32)>, a: Pt, c: Pt, b: Pt| {
        let len = ((c.x - a.x).hypot(c.y - a.y) + (b.x - c.x).hypot(b.y - c.y)).max(0.01);
        let steps = (len / 1.5).ceil().clamp(2.0, 24.0) as i32;
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let u = 1.0 - t;
            out.push((
                u * u * a.x + 2.0 * u * t * c.x + t * t * b.x,
                u * u * a.y + 2.0 * u * t * c.y + t * t * b.y,
            ));
        }
    };
    for k in 0..count {
        let p = pts[(begin + k) % n];
        if p.on {
            match ctrl.take() {
                Some(c) => quad(&mut out, cur, c, p),
                None => out.push((p.x, p.y)),
            }
            cur = p;
        } else {
            if let Some(c) = ctrl {
                let m = mid(c, p);
                quad(&mut out, cur, c, m);
                cur = m;
            }
            ctrl = Some(p);
        }
    }
    match ctrl {
        Some(c) => quad(&mut out, cur, c, start),
        None => out.push((start.x, start.y)),
    }
    out
}

/// Накопление знакового покрытия (метод font-rs / stb_truetype v2).
fn draw_line(a: &mut [f32], stride: usize, w: usize, h: usize, p0: (f32, f32), p1: (f32, f32)) {
    if p0.1 == p1.1 {
        return;
    }
    let (dir, p0, p1) = if p0.1 < p1.1 {
        (1.0f32, p0, p1)
    } else {
        (-1.0f32, p1, p0)
    };
    let dxdy = (p1.0 - p0.0) / (p1.1 - p0.1);
    let mut x = p0.0;
    let y0 = if p0.1 < 0.0 { 0 } else { p0.1 as usize };
    if p0.1 < 0.0 {
        x -= p0.1 * dxdy;
    }
    let wf = w as f32;
    let ymax = h.min(p1.1.ceil().max(0.0) as usize);
    for y in y0..ymax {
        let line = y * stride;
        let dy = ((y + 1) as f32).min(p1.1) - (y as f32).max(p0.1);
        let xnext = x + dxdy * dy;
        let d = dy * dir;
        let (xa, xb) = if x < xnext { (x, xnext) } else { (xnext, x) };
        let xa = xa.clamp(0.0, wf);
        let xb = xb.clamp(0.0, wf);
        let x0floor = xa.floor();
        let x0i = x0floor as usize;
        let x1ceil = xb.ceil();
        let x1i = x1ceil as usize;
        if x1i <= x0i + 1 {
            let xmf = 0.5 * (xa + xb) - x0floor;
            a[line + x0i] += d - d * xmf;
            a[line + x0i + 1] += d * xmf;
        } else {
            let s = 1.0 / (xb - xa);
            let x0f = xa - x0floor;
            let a0 = 0.5 * s * (1.0 - x0f) * (1.0 - x0f);
            let x1f = xb - x1ceil + 1.0;
            let am = 0.5 * s * x1f * x1f;
            a[line + x0i] += d * a0;
            if x1i == x0i + 2 {
                a[line + x0i + 1] += d * (1.0 - a0 - am);
            } else {
                let a1 = s * (1.5 - x0f);
                a[line + x0i + 1] += d * (a1 - a0);
                for xi in x0i + 2..x1i - 1 {
                    a[line + xi] += d * s;
                }
                let a2 = a1 + (x1i - x0i - 3) as f32 * s;
                a[line + x1i - 1] += d * (1.0 - a2 - am);
            }
            a[line + x1i] += d * am;
        }
        x = xnext;
    }
}

fn dilate_glyph(base: &Glyph, r: f32) -> Glyph {
    let pad = r.ceil() as i32 + 1;
    let mut g = Glyph {
        adv: base.adv,
        ..Default::default()
    };
    if base.w <= 0 || base.h <= 0 {
        return g;
    }
    let (w, h) = (base.w + pad * 2, base.h + pad * 2);
    let mut offs: Vec<(i32, i32, u32)> = Vec::new();
    for dy in -pad..=pad {
        for dx in -pad..=pad {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            let wt = (r + 0.5 - d).clamp(0.0, 1.0);
            if wt > 0.0 {
                offs.push((dx, dy, (wt * 256.0) as u32));
            }
        }
    }
    let mut out = vec![0u8; (w * h) as usize];
    for y in 0..base.h {
        for x in 0..base.w {
            let a = base.bmp[(y * base.w + x) as usize] as u32;
            if a == 0 {
                continue;
            }
            for &(dx, dy, wt) in &offs {
                let v = ((a * wt) >> 8) as u8;
                let o = ((y + pad + dy) * w + (x + pad + dx)) as usize;
                if out[o] < v {
                    out[o] = v;
                }
            }
        }
    }
    g.w = w;
    g.h = h;
    g.xoff = base.xoff - pad;
    g.yoff = base.yoff - pad;
    g.bmp = out;
    g
}
