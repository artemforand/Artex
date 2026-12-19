use crate::core::types::{Color, Rect};
use crate::gfx::Canvas;

#[derive(Default, Clone, Copy)]
pub struct Pointer {
    pub x: f32,
    pub y: f32,
    pub px: f32,
    pub py: f32,
    pub sx: f32,
    pub sy: f32,
    pub travel: f32,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
}

pub struct Theme {
    pub bg: Color,
    pub panel: Color,
    pub panel2: Color,
    pub line: Color,
    pub text: Color,
    pub dim: Color,
    pub acc: Color,
    pub danger: Color,
    pub ok: Color,
}

/// Material 3: тёмная базовая схема
pub const THEME: Theme = Theme {
    bg: Color::rgb(0x141218),
    panel: Color::rgb(0x211f26),
    panel2: Color::rgb(0x36343b),
    line: Color::rgb(0x49454f),
    text: Color::rgb(0xe6e0e9),
    dim: Color::rgb(0xcac4d0),
    acc: Color::rgb(0xd0bcff),
    danger: Color::rgb(0xf2b8b5),
    ok: Color::rgb(0xa8dab5),
};

/// primary container и error container: заливки под светлый текст
pub const ACC_FILL: Color = Color::rgb(0x4f378b);
pub const DANGER_FILL: Color = Color::rgb(0x8c1d18);

/// Наименьшая сторона экрана в dp (Android сообщает при старте); 0 — неизвестно, тогда судим по пропорциям.
pub static SMALLEST_DP: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

pub struct Ui {
    pub u: f32,
    pub enabled: bool,
    pub p: Pointer,
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            u: 1.0,
            enabled: true,
            p: Pointer::default(),
        }
    }
}

impl Ui {
    pub fn new() -> Ui {
        Ui::default()
    }
    pub fn begin(&mut self, cv: &Canvas) {
        let (short, long) = (cv.w.min(cv.h) as f32, cv.w.max(cv.h) as f32);
        // планшеты и раскладные (почти квадратные большие экраны): больше места, а не крупнее кнопки
        let dp = SMALLEST_DP.load(std::sync::atomic::Ordering::Relaxed);
        let tablet = if dp > 0 {
            dp >= 600 && short >= 600.0
        } else {
            short >= 700.0 && long / short < 1.65
        };
        let base = if tablet { 540.0 } else { 360.0 };
        self.u = (short / base).max(1.0);
    }
    pub fn end(&mut self) {
        self.p.pressed = false;
        self.p.released = false;
        self.p.px = self.p.x;
        self.p.py = self.p.y;
    }
    pub fn down(&mut self, x: f32, y: f32) {
        self.p = Pointer {
            x,
            y,
            px: x,
            py: y,
            sx: x,
            sy: y,
            travel: 0.0,
            down: true,
            pressed: true,
            released: self.p.released,
        };
    }
    pub fn mv(&mut self, x: f32, y: f32) {
        self.p.x = x;
        self.p.y = y;
        self.p.travel = self.p.travel.max((x - self.p.sx).hypot(y - self.p.sy));
    }
    pub fn up(&mut self, x: f32, y: f32) {
        self.mv(x, y);
        self.p.down = false;
        self.p.released = true;
    }
    pub fn clicked(&self, r: Rect) -> bool {
        self.enabled
            && self.p.released
            && r.contains(self.p.sx, self.p.sy)
            && r.contains(self.p.x, self.p.y)
            && self.p.travel < 14.0 * self.u
    }
    pub fn consume_click(&mut self) {
        self.p.released = false;
        self.p.sx = -1000.0;
        self.p.sy = -1000.0;
    }
    pub fn held(&self, r: Rect) -> bool {
        self.enabled
            && self.p.down
            && r.contains(self.p.sx, self.p.sy)
            && r.contains(self.p.x, self.p.y)
    }
    pub fn label(&self, cv: &mut Canvas, r: Rect, s: &str, size: f32, c: Color, align: i32) {
        let x = match align {
            0 => r.x,
            1 => r.cx(),
            _ => r.x + r.w,
        };
        let mut fs = size;
        while fs > 8.0 && cv.text_width(s, fs) > r.w {
            fs *= 0.93;
        }
        cv.text(s, x, r.cy(), fs, c, align);
    }
    /// style: 0 обычная, 1 акцент, 2 опасная, 3 прозрачная
    pub fn button(
        &self,
        cv: &mut Canvas,
        r: Rect,
        label: &str,
        style: i32,
        on: bool,
        fs: f32,
    ) -> bool {
        let mut bg = match style {
            1 => ACC_FILL,
            2 => DANGER_FILL,
            3 => Color::CLEAR,
            _ => THEME.panel2,
        };
        if !on {
            bg = bg.alpha(0.4);
        }
        if on && self.held(r) {
            bg = bg.shade(1.22);
        }
        cv.fill_rect(r.x, r.y, r.w, r.h, bg, r.h / 2.0);
        self.label(
            cv,
            r.inset(4.0 * self.u),
            label,
            if fs > 0.0 { fs } else { 15.0 * self.u },
            if on { THEME.text } else { THEME.dim },
            1,
        );
        on && self.clicked(r)
    }
    pub fn scroll(&self, view: Rect, scroll: &mut f32, content_h: f32) {
        if self.enabled
            && self.p.down
            && view.contains(self.p.sx, self.p.sy)
            && self.p.travel > 6.0 * self.u
        {
            *scroll -= self.p.y - self.p.py;
        }
        *scroll = scroll.clamp(0.0, (content_h - view.h).max(0.0));
    }
    pub fn scroll_h(&self, view: Rect, scroll: &mut f32, content_w: f32) {
        if self.enabled
            && self.p.down
            && view.contains(self.p.sx, self.p.sy)
            && self.p.travel > 6.0 * self.u
        {
            *scroll -= self.p.x - self.p.px;
        }
        *scroll = scroll.clamp(0.0, (content_w - view.w).max(0.0));
    }
}
