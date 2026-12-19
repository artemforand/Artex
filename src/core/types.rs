#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orientation {
    Portrait,
    Landscape,
    Auto,
}

impl Orientation {
    pub fn name(self) -> &'static str {
        match self {
            Orientation::Portrait => "portrait",
            Orientation::Landscape => "landscape",
            Orientation::Auto => "auto",
        }
    }
    pub fn parse(s: &str) -> Orientation {
        match s {
            "landscape" => Orientation::Landscape,
            "auto" => Orientation::Auto,
            _ => Orientation::Portrait,
        }
    }
    pub fn index(self) -> i32 {
        self as i32
    }
    pub fn next(self) -> Orientation {
        match self {
            Orientation::Portrait => Orientation::Landscape,
            Orientation::Landscape => Orientation::Auto,
            Orientation::Auto => Orientation::Portrait,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Orientation::Portrait => "Портрет",
            Orientation::Landscape => "Альбом",
            Orientation::Auto => "Авто",
        }
    }
}

/// Частота кадров проекта (при запуске игры).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FpsMode {
    /// Как у экрана устройства (по умолчанию).
    #[default]
    Device,
    F30,
    F60,
    F90,
    F120,
    /// Самая высокая частота, которую поддерживает экран, без ограничения.
    Max,
}

impl FpsMode {
    pub const ALL: [FpsMode; 6] = [
        FpsMode::Device,
        FpsMode::F30,
        FpsMode::F60,
        FpsMode::F90,
        FpsMode::F120,
        FpsMode::Max,
    ];
    pub fn name(self) -> &'static str {
        match self {
            FpsMode::Device => "device",
            FpsMode::F30 => "30",
            FpsMode::F60 => "60",
            FpsMode::F90 => "90",
            FpsMode::F120 => "120",
            FpsMode::Max => "max",
        }
    }
    pub fn parse(s: &str) -> FpsMode {
        match s.trim() {
            "30" => FpsMode::F30,
            "60" => FpsMode::F60,
            "90" => FpsMode::F90,
            "120" => FpsMode::F120,
            "max" | "0" | "-1" => FpsMode::Max,
            _ => FpsMode::Device,
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            FpsMode::Device => "От устройства",
            FpsMode::F30 => "30 FPS",
            FpsMode::F60 => "60 FPS",
            FpsMode::F90 => "90 FPS",
            FpsMode::F120 => "120 FPS",
            FpsMode::Max => "Максимально",
        }
    }
    pub fn next(self) -> FpsMode {
        let i = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
    /// Программный потолок кадров в секунду (`None` — не ограничивать, ритм задаёт экран).
    pub fn cap(self) -> Option<f64> {
        match self {
            FpsMode::F30 => Some(30.0),
            FpsMode::F60 => Some(60.0),
            FpsMode::F90 => Some(90.0),
            FpsMode::F120 => Some(120.0),
            _ => None,
        }
    }
    /// Код для платформы: 0 — как у устройства, 30/60/90/120 — запрошенная частота, -1 — максимум экрана.
    pub fn code(self) -> i32 {
        match self {
            FpsMode::Device => 0,
            FpsMode::F30 => 30,
            FpsMode::F60 => 60,
            FpsMode::F90 => 90,
            FpsMode::F120 => 120,
            FpsMode::Max => -1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const WHITE: Color = Color {
        r: 255,
        g: 255,
        b: 255,
        a: 255,
    };
    pub const BLACK: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };
    pub const CLEAR: Color = Color {
        r: 0,
        g: 0,
        b: 0,
        a: 0,
    };

    pub const fn rgb(v: u32) -> Color {
        Color {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
            a: 255,
        }
    }
    pub const fn rgba(v: u32, a: u8) -> Color {
        Color {
            r: (v >> 16) as u8,
            g: (v >> 8) as u8,
            b: v as u8,
            a,
        }
    }
    pub fn parse(s: &str, def: Color) -> Color {
        let s = s.trim().trim_start_matches('#');
        let s: String = if s.len() == 3 {
            s.chars().flat_map(|c| [c, c]).collect()
        } else {
            s.to_string()
        };
        if s.len() != 6 && s.len() != 8 {
            return def;
        }
        match u32::from_str_radix(&s, 16) {
            Ok(v) if s.len() == 6 => Color::rgb(v),
            Ok(v) => Color::rgba(v >> 8, (v & 255) as u8),
            Err(_) => def,
        }
    }
    pub fn hex(&self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }
    pub fn alpha(self, k: f32) -> Color {
        Color {
            a: (self.a as f32 * k).clamp(0.0, 255.0) as u8,
            ..self
        }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t + 0.5) as u8;
        Color {
            r: m(self.r, o.r),
            g: m(self.g, o.g),
            b: m(self.b, o.b),
            a: m(self.a, o.a),
        }
    }
    pub fn shade(self, k: f32) -> Color {
        if k < 1.0 {
            self.mix(
                Color {
                    r: 0,
                    g: 0,
                    b: 0,
                    a: self.a,
                },
                1.0 - k,
            )
        } else {
            self.mix(
                Color {
                    r: 255,
                    g: 255,
                    b: 255,
                    a: self.a,
                },
                k - 1.0,
            )
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect {
            x: self.x + d,
            y: self.y + d,
            w: (self.w - 2.0 * d).max(0.0),
            h: (self.h - 2.0 * d).max(0.0),
        }
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        Rect {
            x: self.x + dx,
            y: self.y + dy,
            ..*self
        }
    }
}

/// Конвертация HSV (h: 0..360, s: 0..1, v: 0..1) в RGB (0..255).
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = s.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r1, g1, b1) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    (
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Конвертация RGB (0..255) в HSV (h: 0..360, s: 0..1, v: 0..1).
pub fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let h = if d <= 1e-6 {
        0.0
    } else if (max - rf).abs() <= 1e-6 {
        60.0 * (((gf - bf) / d).rem_euclid(6.0))
    } else if (max - gf).abs() <= 1e-6 {
        60.0 * (((bf - rf) / d) + 2.0)
    } else {
        60.0 * (((rf - gf) / d) + 4.0)
    };
    let s = if max <= 1e-6 { 0.0 } else { d / max };
    (h, s, max)
}

/// Точка 1D-градиента (GradientTexture).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradStop {
    pub pos: f32,
    pub color: Color,
}

/// Точка 2D-градиента (MultipointGradient2D).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradPoint2D {
    pub x: f32,
    pub y: f32,
    pub color: Color,
    pub weight: f32,
}

/// 2D многоточечный градиент (аналог MultipointGradient2D из Godot).
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient2D {
    pub width: u32,
    pub height: u32,
    pub points: Vec<GradPoint2D>,
    /// 0 = Linear, 1 = Quadratic, 2 = Cubic, 3 = Inverse
    pub falloff_mode: u8,
    pub falloff_strength: f32,
    pub linear_mixing: bool,
}

impl Default for Gradient2D {
    fn default() -> Self {
        Self {
            width: 256,
            height: 256,
            points: vec![
                GradPoint2D {
                    x: 0.25,
                    y: 0.35,
                    color: Color::rgb(0x4f6bff),
                    weight: 1.0,
                },
                GradPoint2D {
                    x: 0.50,
                    y: 0.72,
                    color: Color::rgb(0xff3d3d),
                    weight: 1.0,
                },
                GradPoint2D {
                    x: 0.80,
                    y: 0.32,
                    color: Color::rgb(0x52e06b),
                    weight: 1.0,
                },
            ],
            falloff_mode: 1, // Quadratic
            falloff_strength: 1.0,
            linear_mixing: true,
        }
    }
}

fn srgb_to_lin(c: u8) -> f32 {
    let x = c as f32 / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn lin_to_srgb(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Вычислить цвет 1D-градиента в позиции t (0..1).
pub fn sample_gradient_1d(stops: &[GradStop], t: f32, fallback: Color) -> Color {
    if stops.is_empty() {
        return fallback;
    }
    let t = t.clamp(0.0, 1.0);
    if stops.len() == 1 || t <= stops[0].pos {
        return stops[0].color;
    }
    let last = stops[stops.len() - 1];
    if t >= last.pos {
        return last.color;
    }
    for i in 0..stops.len() - 1 {
        let a = stops[i];
        let b = stops[i + 1];
        if t >= a.pos && t <= b.pos {
            let span = (b.pos - a.pos).max(1e-6);
            return a.color.mix(b.color, ((t - a.pos) / span).clamp(0.0, 1.0));
        }
    }
    last.color
}

impl Gradient2D {
    pub fn sample(&self, u: f32, v: f32, fallback: Color) -> Color {
        if self.points.is_empty() {
            return fallback;
        }
        if self.points.len() == 1 {
            return self.points[0].color;
        }
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let strength = self.falloff_strength.max(0.01);
        let mut w_sum = 0.0f32;
        let (mut r_sum, mut g_sum, mut b_sum, mut a_sum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for p in &self.points {
            let pw = p.weight.max(0.0001);
            let dx = u - p.x;
            let dy = v - p.y;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 1e-5 {
                return p.color;
            }
            let denom = match self.falloff_mode {
                0 => d.powf(strength),               // Linear
                2 => d.powf(3.0 * strength),         // Cubic
                3 => (1.0 + d * 4.0).powf(strength), // Smooth/Inverse
                _ => d.powf(2.0 * strength),         // Quadratic (default)
            };
            let w = pw / denom.max(1e-7);
            w_sum += w;
            if self.linear_mixing {
                r_sum += srgb_to_lin(p.color.r) * w;
                g_sum += srgb_to_lin(p.color.g) * w;
                b_sum += srgb_to_lin(p.color.b) * w;
            } else {
                r_sum += (p.color.r as f32 / 255.0) * w;
                g_sum += (p.color.g as f32 / 255.0) * w;
                b_sum += (p.color.b as f32 / 255.0) * w;
            }
            a_sum += (p.color.a as f32 / 255.0) * w;
        }
        if w_sum <= 1e-8 {
            return fallback;
        }
        let inv = 1.0 / w_sum;
        let (r, g, b) = if self.linear_mixing {
            (
                lin_to_srgb(r_sum * inv),
                lin_to_srgb(g_sum * inv),
                lin_to_srgb(b_sum * inv),
            )
        } else {
            (
                (r_sum * inv * 255.0).round().clamp(0.0, 255.0) as u8,
                (g_sum * inv * 255.0).round().clamp(0.0, 255.0) as u8,
                (b_sum * inv * 255.0).round().clamp(0.0, 255.0) as u8,
            )
        };
        let a = (a_sum * inv * 255.0).round().clamp(0.0, 255.0) as u8;
        Color { r, g, b, a }
    }
}
