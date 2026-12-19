//! Экран «Переменные»: глобальные переменные проекта.
use super::ui::THEME;
use super::App;
use crate::core::types::{Color, Rect};
use crate::lua::syntax;
use crate::scene::{Var, VarValue};
use crate::script::editor_vm;

impl App {
    pub fn begin_new_var(&mut self) {
        let name = if self.pr.vars.iter().all(|v| v.name != "score") {
            "score".to_string()
        } else {
            (1..)
                .map(|i| format!("var{i}"))
                .find(|n| self.pr.vars.iter().all(|v| &v.name != n))
                .unwrap()
        };
        self.var_edit = None;
        self.ask(
            "varnew",
            "Новая переменная: имя = значение",
            &format!("{name} = 0"),
            false,
        );
    }

    /// Ответ диалога: `имя = значение`.
    pub fn vars_result(&mut self, what: &str, val: &str) {
        let (name, value) = match val.split_once('=') {
            Some((n, v)) => (n.trim().to_string(), VarValue::parse(v)),
            None => (val.trim().to_string(), VarValue::Int(0)),
        };
        if name.is_empty() && what == "varedit" {
            return;
        }
        if !syntax::is_identifier(&name) {
            self.note("Имя: латиница, цифры и _, не с цифры");
            return;
        }
        if syntax::is_reserved(&name) {
            self.note("Это имя занято движком или Lua");
            return;
        }
        let edit = if what == "varedit" {
            self.var_edit
        } else {
            None
        };
        if self
            .pr
            .vars
            .iter()
            .enumerate()
            .any(|(i, v)| v.name == name && Some(i) != edit)
        {
            self.note("Такая переменная уже есть");
            return;
        }
        match edit {
            Some(i) if i < self.pr.vars.len() => self.pr.vars[i] = Var { name, value },
            _ => self.pr.vars.push(Var { name, value }),
        }
        self.vars_changed();
    }

    pub fn draw_vars(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.fill_gradient(
            0.0,
            0.0,
            w,
            h,
            Color::rgb(0x0f0d13),
            Color::rgb(0x1d1b20),
            0.0,
        );
        self.cv.fill_ellipse(
            w * 0.05,
            h * 0.05,
            w * 0.55,
            w * 0.55,
            Color::rgb(0xff6fb5).alpha(0.06),
        );
        let m = 14.0 * u;
        self.cv
            .text("Переменные", m, 30.0 * u, 26.0 * u, THEME.text, 0);
        self.ui.label(
            &mut self.cv,
            Rect::new(m, 54.0 * u, w - 90.0 * u, 16.0 * u),
            "Глобальные: видны во всех скриптах и в тексте",
            12.0 * u,
            THEME.dim,
            0,
        );
        let close = Rect::new(w - 52.0 * u, 12.0 * u, 40.0 * u, 40.0 * u);
        self.cv.fill_rect(
            close.x,
            close.y,
            close.w,
            close.h,
            if self.ui.held(close) {
                THEME.panel2.shade(1.3)
            } else {
                THEME.panel2
            },
            20.0 * u,
        );
        let (cx, cy, d) = (close.cx(), close.cy(), 7.0 * u);
        self.cv
            .line(cx - d, cy - d, cx + d, cy + d, 2.0 * u, THEME.text);
        self.cv
            .line(cx - d, cy + d, cx + d, cy - d, 2.0 * u, THEME.text);
        if self.ui.clicked(close) {
            self.vars_open = false;
            return;
        }
        if self.ui.button(
            &mut self.cv,
            Rect::new(m, 78.0 * u, w - 2.0 * m, 44.0 * u),
            "+ Новая переменная",
            1,
            true,
            15.0 * u,
        ) {
            self.begin_new_var();
        }
        let area = Rect::new(0.0, 132.0 * u, w, h - 132.0 * u);
        let row_h = 62.0 * u;
        let hint_h = 128.0 * u;
        let n = self.pr.vars.len();
        let total = if n == 0 { 90.0 * u } else { n as f32 * row_h } + hint_h + 12.0 * u;
        self.ui.scroll(area, &mut self.scroll_v, total);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y - self.scroll_v;
        let names = self.pr.var_names();
        if n == 0 {
            self.ui.label(
                &mut self.cv,
                Rect::new(m, y + 14.0 * u, w - 2.0 * m, 22.0 * u),
                "Переменных пока нет",
                16.0 * u,
                THEME.text,
                1,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(m, y + 40.0 * u, w - 2.0 * m, 18.0 * u),
                "Создайте первую — например score = 0",
                12.0 * u,
                THEME.dim,
                1,
            );
            y += 90.0 * u;
        }
        let (mut edit, mut kill): (Option<usize>, Option<usize>) = (None, None);
        for i in 0..n {
            let v = self.pr.vars[i].clone();
            let r = Rect::new(m, y + 3.0 * u, w - 2.0 * m, row_h - 8.0 * u);
            y += row_h;
            if r.y + r.h < area.y || r.y > area.y + area.h {
                continue;
            }
            let held = self.ui.held(r);
            self.cv.fill_gradient(
                r.x,
                r.y,
                r.w,
                r.h,
                if held {
                    Color::rgb(0x36343b)
                } else {
                    Color::rgb(0x2b2930)
                },
                Color::rgb(0x1d1b20),
                14.0 * u,
            );
            self.cv
                .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.line, 14.0 * u);
            let tag = match &v.value {
                VarValue::Bool(_) => 0x45e08a,
                VarValue::Str(_) => 0xffd24d,
                _ => 0x6aa6ff,
            };
            self.cv.fill_rect(
                r.x + 10.0 * u,
                r.y + 10.0 * u,
                4.0 * u,
                r.h - 20.0 * u,
                Color::rgb(tag),
                2.0 * u,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 24.0 * u, r.y + 8.0 * u, r.w * 0.45, 24.0 * u),
                &v.name,
                17.0 * u,
                THEME.text,
                0,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 24.0 * u, r.y + 31.0 * u, r.w * 0.4, 16.0 * u),
                &format!("{{{}}}  ·  {}", v.name, v.value.kind()),
                11.0 * u,
                THEME.dim,
                0,
            );
            let shown = editor_vm::value_of(&v.name);
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + r.w * 0.45, r.y, r.w * 0.55 - 56.0 * u, r.h),
                &shown,
                18.0 * u,
                Color::rgb(tag),
                2,
            );
            let del = Rect::new(
                r.x + r.w - 46.0 * u,
                r.y + (r.h - 34.0 * u) / 2.0,
                38.0 * u,
                34.0 * u,
            );
            let sure = self.var_doomed == Some(i);
            self.cv.fill_rect(
                del.x,
                del.y,
                del.w,
                del.h,
                if sure { THEME.danger } else { THEME.panel2 },
                10.0 * u,
            );
            if sure {
                self.ui.label(
                    &mut self.cv,
                    del.inset(2.0 * u),
                    "?",
                    16.0 * u,
                    THEME.text,
                    1,
                );
            } else {
                let (cx, cy, d) = (del.cx(), del.cy(), 5.0 * u);
                self.cv
                    .line(cx - d, cy - d, cx + d, cy + d, 1.6 * u, THEME.dim);
                self.cv
                    .line(cx - d, cy + d, cx + d, cy - d, 1.6 * u, THEME.dim);
            }
            if area.contains(self.ui.p.x, self.ui.p.y) {
                if self.ui.clicked(del) {
                    if sure {
                        kill = Some(i)
                    } else {
                        self.var_doomed = Some(i)
                    }
                } else if self.ui.clicked(r) {
                    edit = Some(i);
                    self.var_doomed = None;
                }
            }
        }
        // подсказка с подсвеченным кодом
        let hr = Rect::new(m, y + 10.0 * u, w - 2.0 * m, hint_h - 14.0 * u);
        self.cv
            .fill_rect(hr.x, hr.y, hr.w, hr.h, Color::rgb(0x0f0d13), 14.0 * u);
        self.cv
            .stroke_rect(hr.x, hr.y, hr.w, hr.h, u, THEME.line, 14.0 * u);
        self.cv.text(
            "КАК ПОЛЬЗОВАТЬСЯ",
            hr.x + 14.0 * u,
            hr.y + 16.0 * u,
            10.0 * u,
            THEME.dim,
            0,
        );
        let lines = [
            ("Lua", "score += 1"),
            ("Lua", "hp -= 10"),
            ("Текст", "Счёт: {score}"),
        ];
        for (i, (label, code)) in lines.iter().enumerate() {
            let ly = hr.y + 40.0 * u + i as f32 * 24.0 * u;
            self.cv
                .text(label, hr.x + 14.0 * u, ly, 11.0 * u, THEME.dim, 0);
            let mut x = hr.x + 64.0 * u;
            let segs = if *label == "Lua" {
                syntax::segments(code, &names)
            } else {
                vec![(code.to_string(), if names.is_empty() { 0 } else { 2 })]
            };
            for (s, class) in segs {
                let col = Color::rgb(syntax::PALETTE[class as usize]);
                self.cv.text(&s, x, ly, 14.0 * u, col, 0);
                x += self.cv.text_width(&s, 14.0 * u);
            }
        }
        self.cv.reset_clip();
        if let Some(i) = kill {
            self.pr.vars.remove(i);
            self.var_doomed = None;
            self.vars_changed();
        }
        if let Some(i) = edit {
            let v = self.pr.vars[i].clone();
            self.var_edit = Some(i);
            self.ask(
                "varedit",
                "Переменная: имя = значение",
                &format!("{} = {}", v.name, v.value.literal()),
                false,
            );
        }
    }
}
