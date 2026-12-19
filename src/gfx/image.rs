use crate::core::hash::FastMap;
use std::rc::Rc;

/// Картинка (RGBA с предумножением): загружается напрямую из `.png` (с поддержкой `.rgba` как фолбэк).
#[derive(Default, Clone)]
pub struct Img {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    pub opaque: bool,
}

impl Img {
    pub fn load(path: &str) -> Img {
        for cand in [path.to_string(), format!("{path}.png")] {
            if let Ok(data) = std::fs::read(&cand) {
                if let Some((w, h, px, opaque)) = super::png::decode(&data) {
                    return Img { w, h, px, opaque };
                }
            }
        }
        let Ok(data) = std::fs::read(format!("{path}.rgba")) else {
            return Img::default();
        };
        if data.len() < 8 {
            return Img::default();
        }
        let w = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let h = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        if w <= 0 || h <= 0 || w > 4096 || h > 4096 {
            return Img::default();
        }
        let need = 8 + (w as usize) * (h as usize) * 4;
        if data.len() < need {
            return Img::default();
        }
        let mut opaque = true;
        let mut px = Vec::with_capacity((w as usize) * (h as usize));
        for c in data[8..need].chunks_exact(4) {
            let p = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            if (p >> 24) != 255 {
                opaque = false;
            }
            px.push(p);
        }
        Img { w, h, px, opaque }
    }
}

/// Веса одного выходного пикселя вдоль оси: (индекс источника, вес 16.16), сумма весов = 65536.
fn axis_weights(src: usize, dst: usize) -> Vec<Vec<(usize, u32)>> {
    let scale = src as f64 / dst as f64;
    let mut out = Vec::with_capacity(dst);
    for i in 0..dst {
        let mut taps: Vec<(usize, f64)> = Vec::new();
        if scale <= 1.0 {
            // увеличение: билинейно по центрам пикселей
            let c = ((i as f64 + 0.5) * scale - 0.5).clamp(0.0, (src - 1) as f64);
            let k = c.floor() as usize;
            let f = c - k as f64;
            taps.push((k, 1.0 - f));
            if k + 1 < src && f > 0.0 {
                taps.push((k + 1, f));
            }
        } else {
            // уменьшение: усреднение по площади (box-фильтр с дробными краями)
            let a = i as f64 * scale;
            let b = ((i + 1) as f64 * scale).min(src as f64);
            let mut k = a.floor() as usize;
            while (k as f64) < b && k < src {
                let w = ((k + 1) as f64).min(b) - (k as f64).max(a);
                if w > 0.0 {
                    taps.push((k, w));
                }
                k += 1;
            }
            if taps.is_empty() {
                taps.push((((a as usize).min(src - 1)), 1.0));
            }
        }
        let sum: f64 = taps.iter().map(|t| t.1).sum();
        let mut q: Vec<(usize, u32)> = taps
            .iter()
            .map(|&(k, w)| (k, (w / sum * 65536.0).round() as u32))
            .collect();
        let got: i64 = q.iter().map(|t| t.1 as i64).sum();
        let big = (0..q.len()).max_by_key(|&j| q[j].1).unwrap_or(0);
        q[big].1 = (q[big].1 as i64 + 65536 - got).max(0) as u32;
        out.push(q);
    }
    out
}

impl Img {
    /// Копия картинки, один раз приведённая к размеру `w`×`h` (предумноженная альфа сохраняется).
    pub fn scaled(&self, w: i32, h: i32) -> Img {
        if self.w <= 0 || self.h <= 0 || w <= 0 || h <= 0 {
            return Img::default();
        }
        let (sw, sh, dw, dh) = (self.w as usize, self.h as usize, w as usize, h as usize);
        let wx = axis_weights(sw, dw);
        let wy = axis_weights(sh, dh);
        // горизонтальный проход: sh строк по dw пикселей
        let mut tmp = vec![0u32; dw * sh];
        for y in 0..sh {
            let row = &self.px[y * sw..y * sw + sw];
            for (x, taps) in wx.iter().enumerate() {
                let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
                for &(k, wt) in taps {
                    let p = row[k];
                    r += (p & 255) * wt;
                    g += ((p >> 8) & 255) * wt;
                    b += ((p >> 16) & 255) * wt;
                    a += (p >> 24) * wt;
                }
                tmp[y * dw + x] =
                    (r >> 16) | ((g >> 16) << 8) | ((b >> 16) << 16) | ((a >> 16) << 24);
            }
        }
        // вертикальный проход
        let mut px = vec![0u32; dw * dh];
        for (y, taps) in wy.iter().enumerate() {
            for x in 0..dw {
                let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
                for &(k, wt) in taps {
                    let p = tmp[k * dw + x];
                    r += (p & 255) * wt;
                    g += ((p >> 8) & 255) * wt;
                    b += ((p >> 16) & 255) * wt;
                    a += (p >> 24) * wt;
                }
                px[y * dw + x] =
                    (r >> 16) | ((g >> 16) << 8) | ((b >> 16) << 16) | ((a >> 16) << 24);
            }
        }
        Img {
            w,
            h,
            px,
            opaque: self.opaque,
        }
    }

    pub fn bytes(&self) -> usize {
        self.px.len() * 4
    }
}

struct Scaled {
    img: Option<Rc<Img>>,
    seen: u64,
}

/// Лимит памяти под кэш масштабированных копий и максимальный размер одной копии (в пикселях).
const SCALED_BUDGET: usize = 96 * 1024 * 1024;
const SCALED_MAX_PIXELS: i64 = 4_000_000;

#[derive(Default)]
pub struct ImageCache {
    map: FastMap<String, Rc<Img>>,
    scaled: FastMap<(String, i32, i32), Scaled>,
    scaled_bytes: usize,
    tick: u64,
}

impl ImageCache {
    pub fn get(&mut self, path: &str) -> Rc<Img> {
        if let Some(im) = self.map.get(path) {
            return Rc::clone(im);
        }
        let im = Rc::new(Img::load(path));
        self.map.insert(path.to_string(), Rc::clone(&im));
        im
    }
    pub fn forget(&mut self) {
        self.map.clear();
        self.scaled.clear();
        self.scaled_bytes = 0;
    }
    /// Убрать из кэша одну картинку (например, файл был перезаписан).
    pub fn forget_path(&mut self, path: &str) {
        self.map.remove(path);
        let keys: Vec<_> = self
            .scaled
            .keys()
            .filter(|k| k.0 == path)
            .cloned()
            .collect();
        for k in keys {
            if let Some(s) = self.scaled.remove(&k) {
                self.scaled_bytes = self
                    .scaled_bytes
                    .saturating_sub(s.img.map_or(0, |i| i.bytes()));
            }
        }
    }

    /// Вызывать раз в кадр: считает кадры и выкидывает давно не нужные копии.
    pub fn begin_frame(&mut self) {
        self.tick += 1;
        if self.tick % 60 != 0 {
            return;
        }
        let tick = self.tick;
        let mut freed = 0usize;
        self.scaled.retain(|_, s| {
            let keep = s.seen + 300 >= tick;
            if !keep {
                freed += s.img.as_ref().map_or(0, |i| i.bytes());
            }
            keep
        });
        self.scaled_bytes = self.scaled_bytes.saturating_sub(freed);
        while self.scaled_bytes > SCALED_BUDGET {
            let Some(old) = self
                .scaled
                .iter()
                .min_by_key(|(_, s)| s.seen)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(s) = self.scaled.remove(&old) {
                self.scaled_bytes = self
                    .scaled_bytes
                    .saturating_sub(s.img.map_or(0, |i| i.bytes()));
            }
        }
    }

    /// Копия картинки точно под размер на экране. `None` — размер ещё «гуляет» (анимация, масштаб пальцем)
    /// или копия слишком велика: тогда вызывающий рисует напрямую. Копия строится, только когда один и тот же
    /// размер запрошен два кадра подряд — так анимированные размеры не засоряют кэш.
    pub fn get_scaled(&mut self, path: &str, w: i32, h: i32) -> Option<Rc<Img>> {
        if w <= 0 || h <= 0 || (w as i64) * (h as i64) > SCALED_MAX_PIXELS {
            return None;
        }
        let src = self.get(path);
        if src.w <= 0 || src.h <= 0 {
            return None;
        }
        if src.w == w && src.h == h {
            return Some(src);
        }
        let key = (path.to_string(), w, h);
        let tick = self.tick;
        if let Some(e) = self.scaled.get_mut(&key) {
            let was = e.seen;
            e.seen = tick;
            if let Some(im) = &e.img {
                return Some(Rc::clone(im));
            }
            if was + 1 < tick {
                return None;
            }
        } else {
            self.scaled.insert(
                key.clone(),
                Scaled {
                    img: None,
                    seen: tick,
                },
            );
            return None;
        }
        let im = Rc::new(src.scaled(w, h));
        self.scaled_bytes += im.bytes();
        if let Some(e) = self.scaled.get_mut(&key) {
            e.img = Some(Rc::clone(&im));
        }
        Some(im)
    }
}
