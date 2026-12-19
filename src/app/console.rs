//! Консоль «Вывод» как в Godot: print() и ошибки скриптов. Открывается из редактора и поверх запущенной игры.
use super::ui::THEME;
use super::App;
use crate::core::log::{self, Level};
use crate::core::types::{Color, Rect};

const COL_INFO: u32 = 0xe6e0e9;
const COL_WARN: u32 = 0xf5c542;
const COL_ERR: u32 = 0xff6b6b;

fn level_color(l: Level) -> Color {
    Color::rgb(match l {
        Level::Info => COL_INFO,
        Level::Warn => COL_WARN,
        Level::Error => COL_ERR,
    })
}

/// Строка консоли после переноса: первая строка записи несёт время и счётчик повторов.
#[derive(Clone)]
pub struct ConRow {
    pub text: String,
    pub level: Level,
    pub head: Option<(f32, u32)>,
}

#[derive(Default)]
pub struct ConCache {
    sig: (usize, u32, usize, i32, u8),
    pub rows: Vec<ConRow>,
    pub counts: [usize; 3],
}

impl App {
    fn wrap_line(&mut self, s: &str, size: f32, width: f32, out: &mut Vec<String>) {
        for raw in s.split('\n') {
            let mut cur: Vec<(char, f32)> = Vec::new();
            let mut cw = 0.0f32;
            for ch in raw.chars() {
                let w = self.cv.text_width(&ch.to_string(), size);
                if cw + w > width && !cur.is_empty() && ch != ' ' {
                    // переносим по последнему пробелу, а если его нет — прямо по символу
                    let at = cur.iter().rposition(|(c, _)| *c == ' ').filter(|i| *i > 0);
                    let rest: Vec<(char, f32)> = match at {
                        Some(i) => cur.split_off(i + 1),
                        None => Vec::new(),
                    };
                    out.push(
                        cur.iter()
                            .map(|(c, _)| *c)
                            .collect::<String>()
                            .trim_end()
                            .to_string(),
                    );
                    cur = rest;
                    cw = cur.iter().map(|(_, w)| *w).sum();
                }
                cur.push((ch, w));
                cw += w;
            }
            out.push(cur.iter().map(|(c, _)| *c).collect());
        }
    }

    /// Строки по фильтру. Пересчитываются только когда журнал или ширина изменились.
    fn con_rows(&mut self, width: f32, size: f32) {
        let entries = log::entries();
        let last = entries
            .last()
            .map(|e| (e.count, e.text.len()))
            .unwrap_or((0, 0));
        let sig = (entries.len(), last.0, last.1, width as i32, self.con_filter);
        if self.con_cache.sig == sig && (!self.con_cache.rows.is_empty() || entries.is_empty()) {
            return;
        }
        let mut counts = [0usize; 3];
        let mut rows = Vec::new();
        for e in &entries {
            let k = match e.level {
                Level::Info => 0,
                Level::Warn => 1,
                Level::Error => 2,
            };
            counts[k] += e.count as usize;
            let show = match self.con_filter {
                1 => e.level != Level::Info,
                2 => e.level == Level::Error,
                _ => true,
            };
            if !show {
                continue;
            }
            let mut lines = Vec::new();
            let badge = if e.count > 1 { 40.0 * self.ui.u } else { 0.0 };
            self.wrap_line(&e.text, size, width - badge, &mut lines);
            for (i, l) in lines.into_iter().enumerate() {
                rows.push(ConRow {
                    text: l,
                    level: e.level,
                    head: if i == 0 { Some((e.t, e.count)) } else { None },
                });
            }
        }
        self.con_cache = ConCache { sig, rows, counts };
    }

    /// Сама панель: заголовок с фильтрами и журнал. `play` — поверх игры (полупрозрачная, со строкой команды).
    pub(super) fn draw_console_panel(&mut self, r: Rect, play: bool) {
        let u = self.ui.u;
        let hh = 42.0 * u;
        let bg = if play {
            Color::rgba(0x100e14, 238)
        } else {
            THEME.bg
        };
        let corners = if play {
            [14.0 * u, 14.0 * u, 0.0, 0.0]
        } else {
            [0.0; 4]
        };
        self.cv.fill_rect_corners(r.x, r.y, r.w, r.h, bg, corners);
        if play {
            self.cv.fill_rect(
                r.x + r.w * 0.5 - 18.0 * u,
                r.y + 5.0 * u,
                36.0 * u,
                3.0 * u,
                THEME.line,
                1.5 * u,
            );
        }
        let hdr = Rect::new(r.x, r.y, r.w, hh);
        self.cv.fill_rect_corners(
            hdr.x,
            hdr.y,
            hdr.w,
            hdr.h,
            if play {
                Color::rgba(0x211f26, 245)
            } else {
                THEME.panel
            },
            corners,
        );
        self.cv
            .fill_rect(hdr.x, hdr.y + hdr.h - 1.0, hdr.w, 1.0, THEME.line, 0.0);

        let size = 12.0 * u;
        let line_h = 17.0 * u;
        let stamp = 50.0 * u;
        let text_w = (r.w - stamp - 26.0 * u).max(60.0 * u);
        self.con_rows(text_w, size);
        let counts = self.con_cache.counts;

        // заголовок: «Вывод», три фильтра, очистка, закрытие
        let bh = 28.0 * u;
        let by = hdr.y + (hh - bh) * 0.5;
        let mut right = r.x + r.w - 8.0 * u;
        if play {
            let cl = Rect::new(right - 30.0 * u, by, 30.0 * u, bh);
            right = cl.x - 6.0 * u;
            self.cv.fill_rect(
                cl.x,
                cl.y,
                cl.w,
                cl.h,
                if self.ui.held(cl) {
                    THEME.panel2.shade(1.3)
                } else {
                    THEME.panel2
                },
                bh / 2.0,
            );
            let (cx, cy, d) = (cl.cx(), cl.cy(), 5.0 * u);
            self.cv
                .line(cx - d, cy - d, cx + d, cy + d, 1.8 * u, THEME.text);
            self.cv
                .line(cx - d, cy + d, cx + d, cy - d, 1.8 * u, THEME.text);
            if self.ui.clicked(cl) {
                self.play_con = false;
            }
        }
        let clr = Rect::new(right - 64.0 * u, by, 64.0 * u, bh);
        right = clr.x - 6.0 * u;
        if self
            .ui
            .button(&mut self.cv, clr, "Очистить", 0, true, 11.0 * u)
        {
            log::clear();
            self.scroll_con = 0.0;
            self.con_cache = ConCache::default();
        }
        let chip_w = 58.0 * u;
        let mut x = r.x + 10.0 * u;
        let title_w = 52.0 * u;
        self.ui.label(
            &mut self.cv,
            Rect::new(x, hdr.y, title_w, hh),
            "Вывод",
            14.0 * u,
            THEME.text,
            0,
        );
        x += title_w;
        let chips: [(String, u32); 3] = [
            (
                format!("Все {}", counts[0] + counts[1] + counts[2]),
                COL_INFO,
            ),
            (format!("! {}", counts[1]), COL_WARN),
            (format!("× {}", counts[2]), COL_ERR),
        ];
        for (i, (label, col)) in chips.iter().enumerate() {
            if x + chip_w > right {
                break;
            }
            let cr = Rect::new(x, by, chip_w, bh);
            x += chip_w + 4.0 * u;
            let on = self.con_filter as usize == i;
            let tint = Color::rgb(*col);
            self.cv.fill_rect(
                cr.x,
                cr.y,
                cr.w,
                cr.h,
                if on {
                    tint.alpha(0.22)
                } else {
                    THEME.panel2.alpha(0.6)
                },
                bh / 2.0,
            );
            if on {
                self.cv
                    .stroke_rect(cr.x, cr.y, cr.w, cr.h, u, tint.alpha(0.7), bh / 2.0);
            }
            self.ui.label(
                &mut self.cv,
                cr.inset(3.0 * u),
                label,
                11.0 * u,
                if on { tint } else { THEME.dim },
                1,
            );
            if self.ui.clicked(cr) {
                self.con_filter = i as u8;
                self.scroll_con = f32::MAX;
            }
        }

        // журнал
        let foot = if play { 40.0 * u } else { 0.0 };
        let body = Rect::new(r.x, hdr.y + hh, r.w, (r.h - hh - foot).max(1.0));
        let rows = self.con_cache.rows.clone();
        let total = rows.len() as f32 * line_h + 16.0 * u;
        let n = log::count();
        let at_bottom = self.scroll_con >= self.con_h - body.h - 4.0 * u;
        if self.con_n != n && (at_bottom || self.con_h <= body.h) {
            self.scroll_con = (total - body.h).max(0.0);
        }
        self.con_n = n;
        self.con_h = total;
        self.ui.scroll(body, &mut self.scroll_con, total);
        self.cv.set_clip(body.x, body.y, body.w, body.h);
        let mut y = body.y + 8.0 * u - self.scroll_con;
        if rows.is_empty() {
            self.ui.label(
                &mut self.cv,
                Rect::new(
                    body.x + 14.0 * u,
                    body.y + 18.0 * u,
                    body.w - 28.0 * u,
                    20.0 * u,
                ),
                "Пусто. Сюда попадают print() и ошибки скриптов.",
                13.0 * u,
                THEME.dim,
                0,
            );
        }
        for row in &rows {
            if y + line_h >= body.y && y <= body.y + body.h {
                let col = level_color(row.level);
                if row.level != Level::Info {
                    self.cv
                        .fill_rect(body.x, y, body.w, line_h, col.alpha(0.07), 0.0);
                    self.cv
                        .fill_rect(body.x, y, 3.0 * u, line_h, col.alpha(0.8), 0.0);
                }
                if let Some((t, count)) = row.head {
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(body.x + 8.0 * u, y, stamp - 4.0 * u, line_h),
                        &format!("{t:.2}"),
                        10.0 * u,
                        THEME.dim.alpha(0.8),
                        0,
                    );
                    if count > 1 {
                        let pw = 32.0 * u;
                        let pr = Rect::new(
                            body.x + body.w - pw - 14.0 * u,
                            y + 2.0 * u,
                            pw,
                            line_h - 4.0 * u,
                        );
                        self.cv
                            .fill_rect(pr.x, pr.y, pr.w, pr.h, col.alpha(0.25), pr.h / 2.0);
                        self.ui
                            .label(&mut self.cv, pr, &format!("×{count}"), 10.0 * u, col, 1);
                    }
                }
                self.ui.label(
                    &mut self.cv,
                    Rect::new(body.x + stamp + 6.0 * u, y, text_w + 20.0 * u, line_h),
                    &row.text,
                    size,
                    col,
                    0,
                );
            }
            y += line_h;
        }
        self.cv.reset_clip();
        if total > body.h {
            let th = (body.h * body.h / total).max(24.0 * u);
            let ty = body.y + (body.h - th) * (self.scroll_con / (total - body.h).max(1.0));
            self.cv.fill_rect(
                body.x + body.w - 5.0 * u,
                ty,
                3.0 * u,
                th,
                THEME.dim.alpha(0.45),
                1.5 * u,
            );
        }

        if play {
            let fr = Rect::new(r.x, r.y + r.h - foot, r.w, foot);
            self.cv.fill_rect(fr.x, fr.y, fr.w, 1.0, THEME.line, 0.0);
            let fld = Rect::new(
                fr.x + 8.0 * u,
                fr.y + 5.0 * u,
                fr.w - 16.0 * u,
                foot - 10.0 * u,
            );
            self.cv.fill_rect(
                fld.x,
                fld.y,
                fld.w,
                fld.h,
                if self.ui.held(fld) {
                    Color::rgb(0x1f1d24)
                } else {
                    Color::rgb(0x0b0a0e)
                },
                10.0 * u,
            );
            self.cv
                .stroke_rect(fld.x, fld.y, fld.w, fld.h, u, THEME.line, 10.0 * u);
            self.cv
                .text(">", fld.x + 12.0 * u, fld.cy(), 14.0 * u, THEME.acc, 0);
            self.ui.label(
                &mut self.cv,
                Rect::new(fld.x + 30.0 * u, fld.y, fld.w - 40.0 * u, fld.h),
                "Lua-команда в запущенной игре…",
                12.0 * u,
                THEME.dim,
                0,
            );
            if self.ui.clicked(fld) {
                self.ask(
                    "con_cmd",
                    "Lua-команда в запущенной игре (например score = 100)",
                    "",
                    false,
                );
            }
        }
    }

    /// Экран консоли из редактора.
    pub(super) fn draw_console(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        self.cv.fill_rect(0.0, 0.0, g.w, g.h, THEME.bg, 0.0);
        let bar = 52.0 * u;
        self.draw_console_panel(Rect::new(0.0, bar, g.w, g.h - bar), false);
        self.cv.fill_rect(0.0, 0.0, g.w, bar, THEME.panel, 0.0);
        if self.ui.button(
            &mut self.cv,
            Rect::new(6.0 * u, 7.0 * u, 80.0 * u, 38.0 * u),
            "Назад",
            0,
            true,
            13.0 * u,
        ) {
            self.console_open = false;
        }
        let errs = log::error_count();
        let title = if errs > 0 {
            format!("Консоль · ошибок: {errs}")
        } else {
            "Консоль".to_string()
        };
        self.ui.label(
            &mut self.cv,
            Rect::new(96.0 * u, 7.0 * u, g.w - 110.0 * u, 38.0 * u),
            &title,
            16.0 * u,
            if errs > 0 {
                Color::rgb(COL_ERR)
            } else {
                THEME.text
            },
            0,
        );
    }

    /// Кнопка консоли поверх игры (правый верхний угол).
    pub fn con_button_rect(&self) -> Rect {
        let u = self.ui.u;
        Rect::new(self.g.w - 50.0 * u - 8.0 * u, 8.0 * u, 50.0 * u, 28.0 * u)
    }

    pub(super) fn con_panel_rect(&self) -> Rect {
        let (g, u) = (self.g, self.ui.u);
        let ph = (g.h * 0.44).clamp(190.0 * u, 460.0 * u).min(g.h - 20.0 * u);
        Rect::new(0.0, g.h - ph, g.w, ph)
    }

    /// Касание попадает в консоль (кнопку или открытую панель), а не в игру.
    pub fn con_hit(&self, x: f32, y: f32) -> bool {
        self.playing
            && !self.standalone
            && !self.hud_hidden
            && ((self.pr.show_console && self.con_button_rect().contains(x, y))
                || (self.pr.show_dots && self.dev_hit(x, y))
                || (self.pr.show_console && self.play_con && self.con_panel_rect().contains(x, y)))
    }

    /// Мультитач: палец, начавший касание на консоли, целиком принадлежит ей.
    pub fn con_route(&mut self, id: i32, act: u8, x: f32, y: f32) -> bool {
        if act == 0 && self.con_ptr.is_none() && self.con_hit(x, y) {
            self.con_ptr = Some(id);
            self.ui.down(x, y);
            return true;
        }
        if self.con_ptr == Some(id) {
            match act {
                2 => self.ui.mv(x, y),
                0 => {}
                _ => {
                    self.ui.up(x, y);
                    self.con_ptr = None;
                }
            }
            return true;
        }
        false
    }

    pub(super) fn draw_play_console(&mut self) {
        if self.standalone || self.hud_hidden {
            return;
        }
        // кнопки можно скрыть в настройках проекта
        if !self.pr.show_console {
            self.play_con = false;
        }
        if !self.pr.show_dots {
            self.dev_menu = false;
            self.dev_drag = false;
        }
        if !self.pr.show_console && !self.pr.show_dots {
            return;
        }
        let u = self.ui.u;
        self.ui.enabled = true;
        self.cv.identity();
        self.cv.reset_clip();
        if !self.pr.show_console {
            self.draw_device_dots();
            return;
        }
        if self.play_con {
            let r = self.con_panel_rect();
            self.draw_console_panel(r, true);
        }
        let errs = log::error_count();
        let seen = self.con_err_seen.max(self.con_err_at_start);
        let br = self.con_button_rect();
        let new_err = errs > seen && !self.play_con;
        let held = self.ui.held(br);
        let base = if self.play_con {
            ACC
        } else if new_err {
            Color::rgb(0x8c1d18)
        } else {
            Color::rgba(0x141218, 170)
        };
        self.cv.fill_rect(
            br.x,
            br.y,
            br.w,
            br.h,
            if held { base.shade(1.3) } else { base },
            br.h / 2.0,
        );
        self.cv.stroke_rect(
            br.x,
            br.y,
            br.w,
            br.h,
            u,
            Color::rgba(0xffffff, 60),
            br.h / 2.0,
        );
        self.ui.label(
            &mut self.cv,
            br.inset(4.0 * u),
            if errs > 0 && !self.play_con {
                format!("> {errs}")
            } else {
                ">_".to_string()
            }
            .as_str(),
            12.5 * u,
            THEME.text,
            1,
        );
        if self.ui.clicked(br) && !self.dev_menu {
            self.play_con = !self.play_con;
            self.scroll_con = f32::MAX;
            self.con_h = 0.0;
        }
        if self.play_con {
            self.con_err_seen = errs;
        }
        if self.pr.show_dots {
            self.draw_device_dots();
        }
    }

    /// Раз в кадр: при выходе из запуска открывает консоль, если появились новые ошибки.
    pub(super) fn console_on_stop(&mut self) {
        self.play_con = false;
        self.hud_hidden = false;
        self.con_ptr = None;
        if log::error_count() > self.con_err_at_start {
            self.console_open = true;
            self.scroll_con = f32::MAX;
            self.con_h = 0.0;
        }
    }
}

const ACC: Color = super::ui::ACC_FILL;
