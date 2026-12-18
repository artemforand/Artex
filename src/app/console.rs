//! Консоль («Вывод» как в Godot): print() и ошибки скриптов. На экран игры ничего не рисуется.
use super::ui::THEME;
use super::App;
use crate::core::log::{self, Level};
use crate::core::types::{Color, Rect};

/// Перенос строки по ширине (по символам).
fn wrap(app: &mut App, s: &str, size: f32, width: f32) -> Vec<String> {
    let mut out = Vec::new();
    for raw in s.split('\n') {
        let mut cur = String::new();
        for ch in raw.chars() {
            cur.push(ch);
            if app.cv.text_width(&cur, size) > width && cur.chars().count() > 1 {
                cur.pop();
                out.push(std::mem::take(&mut cur));
                cur.push(ch);
            }
        }
        out.push(cur);
    }
    out
}

impl App {
    pub(super) fn draw_console(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        self.cv.fill_rect(0.0, 0.0, g.w, g.h, THEME.bg, 0.0);
        let body = Rect::new(0.0, 52.0 * u, g.w, g.h - 52.0 * u);
        let entries = log::entries();
        let size = 12.0 * u;
        let line_h = 16.0 * u;
        let tw = g.w - 28.0 * u;
        // готовим строки с цветом
        let mut rows: Vec<(String, Color, bool)> = Vec::new();
        for e in &entries {
            let col = match e.level {
                Level::Info => Color::rgb(0xe6e0e9),
                Level::Warn => Color::rgb(0xf5c542),
                Level::Error => Color::rgb(0xff6b6b),
            };
            let tag = match e.level { Level::Info => "", Level::Warn => "⚠ ", Level::Error => "✖ " };
            let rep = if e.count > 1 { format!("  ×{}", e.count) } else { String::new() };
            let text = format!("[{:6.2}] {tag}{}{rep}", e.t, e.text);
            for (k, l) in wrap(self, &text, size, tw).into_iter().enumerate() {
                rows.push((if k == 0 { l } else { format!("      {l}") }, col, k == 0));
            }
        }
        let total = rows.len() as f32 * line_h + 20.0 * u;
        let at_bottom = self.scroll_con >= self.con_h - body.h - 4.0 * u;
        if self.con_n != entries.len() && at_bottom {
            self.scroll_con = (total - body.h).max(0.0);
        }
        self.con_n = entries.len();
        self.con_h = total;
        self.ui.scroll(body, &mut self.scroll_con, total);
        self.cv.set_clip(body.x, body.y, body.w, body.h);
        let mut y = body.y + 8.0 * u - self.scroll_con;
        if rows.is_empty() {
            self.ui.label(&mut self.cv, Rect::new(14.0 * u, body.y + 20.0 * u, g.w - 28.0 * u, 22.0 * u), "Пусто. Сюда попадают print() и ошибки скриптов.", 13.0 * u, THEME.dim, 0);
        }
        for (txt, col, _) in &rows {
            if y + line_h >= body.y && y <= body.y + body.h {
                self.ui.label(&mut self.cv, Rect::new(14.0 * u, y, g.w - 20.0 * u, line_h), txt, size, *col, 0);
            }
            y += line_h;
        }
        self.cv.reset_clip();

        self.cv.fill_rect(0.0, 0.0, g.w, body.y, THEME.panel, 0.0);
        if self.ui.button(&mut self.cv, Rect::new(6.0 * u, 7.0 * u, 80.0 * u, 38.0 * u), "Назад", 0, true, 13.0 * u) {
            self.console_open = false;
        }
        let errs = log::error_count();
        let title = if errs > 0 { format!("Консоль · ошибок: {errs}") } else { "Консоль".to_string() };
        self.ui.label(&mut self.cv, Rect::new(96.0 * u, 7.0 * u, g.w - 200.0 * u, 38.0 * u), &title, 16.0 * u, if errs > 0 { Color::rgb(0xff6b6b) } else { THEME.text }, 0);
        if self.ui.button(&mut self.cv, Rect::new(g.w - 96.0 * u, 7.0 * u, 90.0 * u, 38.0 * u), "Очистить", 0, true, 12.0 * u) {
            log::clear();
            self.scroll_con = 0.0;
        }
    }

    /// Раз в кадр: при выходе из запуска открывает консоль, если появились новые ошибки.
    pub(super) fn console_on_stop(&mut self) {
        if log::error_count() > self.con_err_at_start {
            self.console_open = true;
            self.scroll_con = f32::MAX;
            self.con_h = 0.0;
        }
    }
}
