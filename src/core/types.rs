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
    pub const ALL: [FpsMode; 6] = [FpsMode::Device, FpsMode::F30, FpsMode::F60, FpsMode::F90, FpsMode::F120, FpsMode::Max];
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
    pub const WHITE: Color = Color { r: 255, g: 255, b: 255, a: 255 };
    pub const BLACK: Color = Color { r: 0, g: 0, b: 0, a: 255 };
    pub const CLEAR: Color = Color { r: 0, g: 0, b: 0, a: 0 };

    pub const fn rgb(v: u32) -> Color {
        Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a: 255 }
    }
    pub const fn rgba(v: u32, a: u8) -> Color {
        Color { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8, a }
    }
    pub fn parse(s: &str, def: Color) -> Color {
        let s = s.trim().trim_start_matches('#');
        let s: String = if s.len() == 3 { s.chars().flat_map(|c| [c, c]).collect() } else { s.to_string() };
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
        Color { a: (self.a as f32 * k).clamp(0.0, 255.0) as u8, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t + 0.5) as u8;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn shade(self, k: f32) -> Color {
        if k < 1.0 {
            self.mix(Color { r: 0, g: 0, b: 0, a: self.a }, 1.0 - k)
        } else {
            self.mix(Color { r: 255, g: 255, b: 255, a: self.a }, k - 1.0)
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
        Rect { x: self.x + d, y: self.y + d, w: (self.w - 2.0 * d).max(0.0), h: (self.h - 2.0 * d).max(0.0) }
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        Rect { x: self.x + dx, y: self.y + dy, ..*self }
    }
}
