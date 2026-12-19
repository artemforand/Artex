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
    /// surface
    pub bg: Color,
    /// surface container
    pub panel: Color,
    /// surface container highest
    pub panel2: Color,
    /// outline variant
    pub line: Color,
    /// on surface
    pub text: Color,
    /// on surface variant
    pub dim: Color,
    /// primary
    pub acc: Color,
    /// error
    pub danger: Color,
    pub ok: Color,
    /// surface container low
    pub low: Color,
    /// surface container high
    pub high: Color,
    /// outline
    pub outline: Color,
}

/// Material 3: тёмная базовая схема (baseline dark)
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
    low: Color::rgb(0x1d1b20),
    high: Color::rgb(0x2b2930),
    outline: Color::rgb(0x938f99),
};

/// primary container и error container: заливки под светлый текст
pub const ACC_FILL: Color = Color::rgb(0x4f378b);
pub const DANGER_FILL: Color = Color::rgb(0x8c1d18);
/// on primary / on secondary container / on error container
pub const ON_ACC: Color = Color::rgb(0x381e72);
pub const SEC_CONT: Color = Color::rgb(0x4a4458);
pub const ON_SEC_CONT: Color = Color::rgb(0xe8def8);
/// snackbar: inverse surface / inverse on surface
pub const SNACK_BG: Color = Color::rgb(0xe6e0e9);
pub const SNACK_FG: Color = Color::rgb(0x322f35);
pub const ON_ERR_CONT: Color = Color::rgb(0xf9dedc);

/// Скругления сегментов списка: крайние — крупные, внутренние — мелкие (как в M3 Expressive).
pub fn seg_radii(i: usize, n: usize, u: f32) -> [f32; 4] {
    let (big, small) = (22.0 * u, 5.0 * u);
    let t = if i == 0 { big } else { small };
    let b = if i + 1 >= n { big } else { small };
    [t, t, b, b]
}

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
    /// style: 0 tonal, 1 filled (primary), 2 опасная (error container), 3 text
    pub fn button(
        &self,
        cv: &mut Canvas,
        r: Rect,
        label: &str,
        style: i32,
        on: bool,
        fs: f32,
    ) -> bool {
        let (bg, fg) = match style {
            1 => (THEME.acc, ON_ACC),
            2 => (DANGER_FILL, ON_ERR_CONT),
            3 => (Color::CLEAR, THEME.acc),
            _ => (SEC_CONT, ON_SEC_CONT),
        };
        let (mut bg, fg) = if on {
            (bg, fg)
        } else if style == 3 {
            (Color::CLEAR, THEME.text.alpha(0.38))
        } else {
            (THEME.text.alpha(0.12), THEME.text.alpha(0.38))
        };
        // state layer: 12 % цвета содержимого при нажатии
        if on && self.held(r) {
            bg = if style == 3 { fg.alpha(0.12) } else { bg.mix(fg, 0.14) };
        }
        cv.fill_rect(r.x, r.y, r.w, r.h, bg, r.h / 2.0);
        self.label(
            cv,
            r.inset(4.0 * self.u),
            label,
            if fs > 0.0 { fs } else { 15.0 * self.u },
            fg,
            1,
        );
        on && self.clicked(r)
    }

    /// Нажатие, которое не превратилось в прокрутку: для state layer.
    pub fn pressed_tap(&self, r: Rect) -> bool {
        self.held(r) && self.p.travel < 8.0 * self.u
    }

    /// Стрелка «назад» (иконка 24 dp) по центру `c`.
    pub fn icon_back(&self, cv: &mut Canvas, cx: f32, cy: f32, col: Color) {
        let u = self.u;
        cv.line(cx - 8.0 * u, cy, cx + 8.0 * u, cy, 2.0 * u, col);
        cv.line(cx - 8.0 * u, cy, cx - 1.0 * u, cy - 7.0 * u, 2.0 * u, col);
        cv.line(cx - 8.0 * u, cy, cx - 1.0 * u, cy + 7.0 * u, 2.0 * u, col);
    }

    /// Small top app bar: стрелка «назад» слева, заголовок 22 sp. `lifted` — полоса приподнята (контент прокручен).
    pub fn top_app_bar(&self, cv: &mut Canvas, w: f32, title: &str, lifted: bool) -> bool {
        let u = self.u;
        let h = 64.0 * u;
        cv.fill_rect(0.0, 0.0, w, h, if lifted { THEME.high } else { THEME.bg }, 0.0);
        let ib = Rect::new(4.0 * u, 8.0 * u, 48.0 * u, 48.0 * u);
        if self.pressed_tap(ib) {
            cv.fill_circle(ib.cx(), ib.cy(), 20.0 * u, THEME.text.alpha(0.12));
        }
        self.icon_back(cv, ib.cx(), ib.cy(), THEME.text);
        self.label(
            cv,
            Rect::new(64.0 * u, 0.0, w - 76.0 * u, h),
            title,
            22.0 * u,
            THEME.text,
            0,
        );
        self.clicked(ib)
    }

    /// Заголовок раздела (label large, primary).
    pub fn section_title(&self, cv: &mut Canvas, x: f32, y: f32, title: &str) {
        let u = self.u;
        cv.text(title, x + 16.0 * u, y + 16.0 * u, 13.5 * u, THEME.acc, 0);
    }

    /// Высота элемента списка: одна строка 56 dp, со вспомогательным текстом 72 dp.
    pub fn item_h(&self, support: &str) -> f32 {
        (if support.is_empty() { 56.0 } else { 72.0 }) * self.u
    }

    /// Фон элемента сегментированного списка со state layer.
    pub fn item_bg(&self, cv: &mut Canvas, r: Rect, i: usize, n: usize, tint: Color) {
        let rad = seg_radii(i, n, self.u);
        cv.fill_rect_corners(r.x, r.y, r.w, r.h, THEME.panel, rad);
        if self.pressed_tap(r) {
            cv.fill_rect_corners(r.x, r.y, r.w, r.h, tint.alpha(0.10), rad);
        }
    }

    /// Элемент списка M3: заголовок, вспомогательный текст, значение справа (и цветная метка).
    /// `view` — видимая область прокрутки (касания вне неё игнорируются).
    #[allow(clippy::too_many_arguments)]
    pub fn list_item(
        &self,
        cv: &mut Canvas,
        view: Rect,
        r: Rect,
        pos: (usize, usize),
        title: &str,
        support: &str,
        value: &str,
        value_col: Color,
        swatch: Option<Color>,
    ) -> bool {
        let u = self.u;
        self.item_bg(cv, r, pos.0, pos.1, THEME.text);
        let vw = if value.is_empty() { 0.0 } else { (r.w * 0.42).min(190.0 * u) };
        let tx = r.x + 16.0 * u;
        let tw = (r.w - 32.0 * u - vw - if vw > 0.0 { 8.0 * u } else { 0.0 }).max(20.0 * u);
        if support.is_empty() {
            self.label(cv, Rect::new(tx, r.y, tw, r.h), title, 15.0 * u, THEME.text, 0);
        } else {
            self.label(
                cv,
                Rect::new(tx, r.y + 10.0 * u, tw, 24.0 * u),
                title,
                15.0 * u,
                THEME.text,
                0,
            );
            self.label(
                cv,
                Rect::new(tx, r.y + 36.0 * u, tw, 22.0 * u),
                support,
                12.0 * u,
                THEME.dim,
                0,
            );
        }
        if vw > 0.0 {
            let mut vr = Rect::new(r.x + r.w - 16.0 * u - vw, r.y, vw, r.h);
            if let Some(c) = swatch {
                let tw = cv.text_width(value, 14.0 * u).min(vr.w - 24.0 * u);
                cv.fill_circle(vr.x + vr.w - tw - 18.0 * u, r.cy(), 8.0 * u, c);
                cv.stroke_ellipse(vr.x + vr.w - tw - 18.0 * u, r.cy(), 8.0 * u, 8.0 * u, u, THEME.outline);
                vr.w -= 0.0;
            }
            self.label(cv, vr, value, 14.0 * u, value_col, 2);
        }
        self.enabled && view.contains(self.p.sx, self.p.sy) && self.clicked(r)
    }

    /// Выключатель M3 (52×32 dp).
    pub fn switch_ctl(&self, cv: &mut Canvas, right: f32, cy: f32, on: bool) {
        let u = self.u;
        let (w, h) = (52.0 * u, 32.0 * u);
        let (x, y) = (right - w, cy - h / 2.0);
        if on {
            cv.fill_rect(x, y, w, h, THEME.acc, h / 2.0);
            let (tx, ty) = (x + w - 16.0 * u, cy);
            cv.fill_circle(tx, ty, 12.0 * u, ON_ACC);
            let c = THEME.acc;
            cv.line(tx - 5.0 * u, ty, tx - 1.5 * u, ty + 3.5 * u, 2.0 * u, c);
            cv.line(tx - 1.5 * u, ty + 3.5 * u, tx + 5.0 * u, ty - 3.5 * u, 2.0 * u, c);
        } else {
            cv.fill_rect(x, y, w, h, THEME.panel2, h / 2.0);
            cv.stroke_rect(x, y, w, h, 2.0 * u, THEME.outline, h / 2.0);
            cv.fill_circle(x + 16.0 * u, cy, 8.0 * u, THEME.outline);
        }
    }

    /// Элемент списка с переключателем. Возвращает true, когда его нажали.
    #[allow(clippy::too_many_arguments)]
    pub fn switch_item(
        &self,
        cv: &mut Canvas,
        view: Rect,
        r: Rect,
        pos: (usize, usize),
        title: &str,
        support: &str,
        on: bool,
    ) -> bool {
        let u = self.u;
        self.item_bg(cv, r, pos.0, pos.1, THEME.text);
        let tw = r.w - 32.0 * u - 52.0 * u - 12.0 * u;
        let tx = r.x + 16.0 * u;
        if support.is_empty() {
            self.label(cv, Rect::new(tx, r.y, tw, r.h), title, 15.0 * u, THEME.text, 0);
        } else {
            self.label(cv, Rect::new(tx, r.y + 10.0 * u, tw, 24.0 * u), title, 15.0 * u, THEME.text, 0);
            self.label(cv, Rect::new(tx, r.y + 36.0 * u, tw, 22.0 * u), support, 12.0 * u, THEME.dim, 0);
        }
        self.switch_ctl(cv, r.x + r.w - 16.0 * u, r.cy(), on);
        self.enabled && view.contains(self.p.sx, self.p.sy) && self.clicked(r)
    }

    /// Маленькая круглая tonal-кнопка со знаком (− / +).
    pub fn icon_btn(&self, cv: &mut Canvas, r: Rect, glyph: &str) -> bool {
        let u = self.u;
        let bg = if self.pressed_tap(r) { SEC_CONT.mix(ON_SEC_CONT, 0.14) } else { SEC_CONT };
        cv.fill_rect(r.x, r.y, r.w, r.h, bg, r.h / 2.0);
        cv.text(glyph, r.cx(), r.cy(), 18.0 * u, ON_SEC_CONT, 1);
        self.clicked(r)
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

/// Плавное замедление к концу (0..1 → 0..1).
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Замедление с лёгким «перелётом» — для всплывающих уведомлений и кнопок.
pub fn ease_out_back(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let (c1, c3) = (1.2f32, 2.2f32);
    1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
}

impl Ui {
    /// Лупа (иконка поиска).
    pub fn icon_search(&self, cv: &mut Canvas, cx: f32, cy: f32, col: Color) {
        let u = self.u;
        cv.stroke_ellipse(cx - 1.5 * u, cy - 1.5 * u, 6.5 * u, 6.5 * u, 2.0 * u, col);
        cv.line(cx + 3.2 * u, cy + 3.2 * u, cx + 8.0 * u, cy + 8.0 * u, 2.2 * u, col);
    }
    /// Плюс.
    pub fn icon_plus(&self, cv: &mut Canvas, cx: f32, cy: f32, col: Color) {
        let u = self.u;
        cv.line(cx - 8.0 * u, cy, cx + 8.0 * u, cy, 2.4 * u, col);
        cv.line(cx, cy - 8.0 * u, cx, cy + 8.0 * u, 2.4 * u, col);
    }
    /// Крестик.
    pub fn icon_close(&self, cv: &mut Canvas, cx: f32, cy: f32, col: Color) {
        let u = self.u;
        cv.line(cx - 5.0 * u, cy - 5.0 * u, cx + 5.0 * u, cy + 5.0 * u, 2.0 * u, col);
        cv.line(cx - 5.0 * u, cy + 5.0 * u, cx + 5.0 * u, cy - 5.0 * u, 2.0 * u, col);
    }
}
