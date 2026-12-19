//! Полноэкранные «Параметры» элемента или ноды (как инспектор в Godot).
use super::ui::THEME;
use super::App;
use crate::core::types::{Color, Rect};
use crate::scene::res;
use crate::scene::ElemType;

#[derive(PartialEq, Clone, Copy)]
enum Act {
    None,
    Minus,
    Plus,
    Tap,
}

impl App {
    pub(super) fn rule_lines(&self, ni: usize, sel: usize) -> Vec<String> {
        self.pr.nodes[ni].elems[sel]
            .text_rules
            .split(|c| c == ';' || c == '\n')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    /// Меняет правило номер `idx` (вид, цвет, шрифт, размер) и сохраняет проект.
    pub(super) fn rule_edit(
        &mut self,
        ni: usize,
        sel: usize,
        idx: usize,
        f: impl FnOnce(&mut crate::gfx::rich::Rule),
    ) {
        let mut lines = self.rule_lines(ni, sel);
        if let Some(rule) = lines
            .get(idx)
            .and_then(|l| crate::gfx::rich::parse_rules(l).into_iter().next())
        {
            let mut rule = rule;
            f(&mut rule);
            lines[idx] = crate::gfx::rich::rule_to_line(&rule.kind, &rule.st);
            self.pr.nodes[ni].elems[sel].text_rules = lines.join("; ");
            self.save();
        }
    }

    pub(super) fn rule_remove(&mut self, ni: usize, sel: usize, idx: usize) {
        let mut lines = self.rule_lines(ni, sel);
        if idx < lines.len() {
            lines.remove(idx);
            self.pr.nodes[ni].elems[sel].text_rules = lines.join("; ");
            self.save();
        }
    }

    pub(super) fn proj_rule_lines(&self) -> Vec<String> {
        self.pr
            .text_rules
            .split(|c| c == ';' || c == '\n')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    pub(super) fn proj_rule_edit(
        &mut self,
        idx: usize,
        f: impl FnOnce(&mut crate::gfx::rich::Rule),
    ) {
        let mut lines = self.proj_rule_lines();
        if let Some(rule) = lines
            .get(idx)
            .and_then(|l| crate::gfx::rich::parse_rules(l).into_iter().next())
        {
            let mut rule = rule;
            f(&mut rule);
            lines[idx] = crate::gfx::rich::rule_to_line(&rule.kind, &rule.st);
            self.pr.text_rules = lines.join("; ");
            self.save();
        }
    }

    pub(super) fn proj_rule_remove(&mut self, idx: usize) {
        let mut lines = self.proj_rule_lines();
        if idx < lines.len() {
            lines.remove(idx);
            self.pr.text_rules = lines.join("; ");
            self.save();
        }
    }

    fn card(&mut self, r: Rect) {
        let u = self.ui.u;
        let held = self.ui.held(r);
        self.cv.fill_rect(
            r.x,
            r.y,
            r.w,
            r.h,
            if held {
                THEME.panel2.shade(1.16)
            } else {
                Color::rgb(0x1d1b20)
            },
            6.0 * u,
        );
        self.cv
            .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.line, 6.0 * u);
    }

    fn section(&mut self, y: &mut f32, title: &str) {
        let (u, m) = (self.ui.u, 14.0 * self.ui.u);
        self.cv.fill_rect(
            m,
            *y + 6.0 * u,
            3.0 * u,
            14.0 * u,
            THEME.acc.alpha(0.75),
            1.5 * u,
        );
        self.cv
            .text(title, m + 9.0 * u, *y + 13.0 * u, 11.0 * u, THEME.dim, 0);
        *y += 26.0 * u;
    }

    fn sec_open(&mut self, area: Rect, y: &mut f32, bit: u32, title: &str) -> bool {
        let (u, w) = (self.ui.u, self.g.w);
        let m = 12.0 * u;
        let open = (self.insp_sec & (1 << bit)) != 0;
        let r = Rect::new(m, *y, w - 2.0 * m, 32.0 * u);
        *y += 35.0 * u;
        if r.y + r.h >= area.y && r.y <= area.y + area.h {
            let held = self.ui.held(r);
            let bg = if held {
                Color::rgb(0x36343b)
            } else if open {
                Color::rgb(0x2b2930)
            } else {
                Color::rgb(0x1d1b20)
            };
            self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 6.0 * u);
            if open {
                self.cv.fill_rect(
                    r.x,
                    r.y + 4.0 * u,
                    3.5 * u,
                    r.h - 8.0 * u,
                    THEME.acc,
                    1.5 * u,
                );
            }
            let arrow = if open { "▾" } else { "▸" };
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 12.0 * u, r.y, r.w - 22.0 * u, r.h),
                &format!("{arrow}  {title}"),
                12.0 * u,
                if open { THEME.text } else { THEME.dim },
                0,
            );
            if area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r) {
                self.insp_sec ^= 1 << bit;
                return !open;
            }
        }
        open
    }

    fn link_row(&mut self, area: Rect, y: &mut f32, label: &str, value: &str, col: Color) -> bool {
        let (u, w) = (self.ui.u, self.g.w);
        let m = 12.0 * u;
        let r = Rect::new(m, *y, w - 2.0 * m, 40.0 * u);
        *y += 44.0 * u;
        if r.y + r.h < area.y || r.y > area.y + area.h {
            return false;
        }
        self.card(r);
        self.ui.label(
            &mut self.cv,
            Rect::new(r.x + 12.0 * u, r.y, r.w * 0.40, r.h),
            label,
            13.5 * u,
            THEME.dim,
            0,
        );
        let vr = Rect::new(
            r.x + r.w * 0.44,
            r.y + 5.0 * u,
            r.w * 0.56 - 6.0 * u,
            r.h - 10.0 * u,
        );
        self.cv
            .fill_rect(vr.x, vr.y, vr.w, vr.h, Color::rgb(0x0f0d13), 5.0 * u);
        if value.starts_with('#') && value.len() >= 7 {
            let sw = Rect::new(
                vr.x + 6.0 * u,
                vr.y + 6.0 * u,
                vr.h - 12.0 * u,
                vr.h - 12.0 * u,
            );
            self.cv.fill_rect(sw.x, sw.y, sw.w, sw.h, col, 4.0 * u);
            self.cv
                .stroke_rect(sw.x, sw.y, sw.w, sw.h, u, THEME.line, 4.0 * u);
        }
        self.ui
            .label(&mut self.cv, vr.inset(8.0 * u), value, 13.5 * u, col, 2);
        area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r)
    }

    fn step_row(&mut self, area: Rect, y: &mut f32, label: &str, value: &str) -> Act {
        let (u, w) = (self.ui.u, self.g.w);
        let m = 12.0 * u;
        let r = Rect::new(m, *y, w - 2.0 * m, 40.0 * u);
        *y += 44.0 * u;
        if r.y + r.h < area.y || r.y > area.y + area.h {
            return Act::None;
        }
        let ok = area.contains(self.ui.p.x, self.ui.p.y);
        self.cv
            .fill_rect(r.x, r.y, r.w, r.h, Color::rgb(0x1d1b20), 6.0 * u);
        self.cv
            .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.line, 6.0 * u);
        self.ui.label(
            &mut self.cv,
            Rect::new(r.x + 12.0 * u, r.y, r.w * 0.36, r.h),
            label,
            13.5 * u,
            THEME.dim,
            0,
        );
        let (bw, vw) = (36.0 * u, (r.w * 0.25).min(92.0 * u));
        let plus = Rect::new(r.x + r.w - 6.0 * u - bw, r.y + 5.0 * u, bw, r.h - 10.0 * u);
        let val = Rect::new(plus.x - 4.0 * u - vw, plus.y, vw, plus.h);
        let minus = Rect::new(val.x - 4.0 * u - bw, plus.y, bw, plus.h);
        let mut act = Act::None;
        if self.ui.button(&mut self.cv, minus, "−", 0, true, 17.0 * u) && ok {
            act = Act::Minus;
        }
        if self.ui.button(&mut self.cv, plus, "+", 0, true, 17.0 * u) && ok {
            act = Act::Plus;
        }
        self.cv
            .fill_rect(val.x, val.y, val.w, val.h, Color::rgb(0x0f0d13), 5.0 * u);
        self.cv
            .stroke_rect(val.x, val.y, val.w, val.h, u, THEME.line, 5.0 * u);
        self.ui.label(
            &mut self.cv,
            val.inset(4.0 * u),
            value,
            14.0 * u,
            THEME.text,
            1,
        );
        if ok && self.ui.clicked(val) {
            act = Act::Tap;
        }
        act
    }

    fn chip_grid(&mut self, area: Rect, y: &mut f32, items: &[&str]) -> Option<usize> {
        let (u, w) = (self.ui.u, self.g.w);
        let m = 14.0 * u;
        let cw = (w - 2.0 * m - 12.0 * u) / 3.0;
        let mut hit = None;
        for (i, name) in items.iter().enumerate() {
            let r = Rect::new(
                m + (i % 3) as f32 * (cw + 6.0 * u),
                *y + (i / 3) as f32 * 46.0 * u,
                cw,
                40.0 * u,
            );
            if r.y + r.h < area.y || r.y > area.y + area.h {
                continue;
            }
            if self.ui.button(&mut self.cv, r, name, 0, true, 13.0 * u)
                && area.contains(self.ui.p.x, self.ui.p.y)
            {
                hit = Some(i);
            }
        }
        *y += items.len().div_ceil(3) as f32 * 46.0 * u + 8.0 * u;
        hit
    }

    pub fn draw_inspector(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        let ni = self.node_idx();
        let node = self.pr.nodes[ni].clone();
        self.cv.clear(THEME.bg);
        let m = 14.0 * u;
        let title = match self.sel {
            Some(s) => node.elems[s].id.clone(),
            None => node.name.clone(),
        };
        self.cv
            .text("Параметры", m, 28.0 * u, 26.0 * u, THEME.text, 0);
        self.ui.label(
            &mut self.cv,
            Rect::new(m, 52.0 * u, w - 90.0 * u, 16.0 * u),
            &title,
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
            self.insp_open = false;
            return;
        }
        let area = Rect::new(0.0, 76.0 * u, w, h - 76.0 * u);
        self.ui.scroll(area, &mut self.scroll_i, self.insp_h);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let top = area.y - self.scroll_i;
        let mut y = top + 4.0 * u;
        let mut changed = false;
        let n0 = |v: f32| format!("{}", v.round() as i64);

        if let Some(sel) = self.sel {
            let el = node.elems[sel].clone();
            // схема: экран и положение элемента на нём
            let bh = 110.0 * u;
            let bw = (bh * g.vw / g.vh).min(w - 2.0 * m);
            let bh = bw * g.vh / g.vw;
            let (bx, by) = ((w - bw) / 2.0, y + 4.0 * u);
            self.cv
                .fill_rect(bx, by, bw, bh, Color::rgb(0x0f0d13), 8.0 * u);
            let k = bw / g.vw;
            self.cv.fill_rect(
                bx + el.x * k,
                by + el.y * k,
                (el.w * k).max(2.0),
                (el.h * k).max(2.0),
                el.color.alpha(0.55),
                0.0,
            );
            self.cv.stroke_rect(
                bx + el.x * k,
                by + el.y * k,
                (el.w * k).max(2.0),
                (el.h * k).max(2.0),
                1.5 * u,
                THEME.acc,
                0.0,
            );
            self.cv.stroke_rect(bx, by, bw, bh, u, THEME.line, 8.0 * u);
            y += bh + 20.0 * u;

            if el.ty == ElemType::Sound {
                if self.link_row(area, &mut y, "Имя", &el.id, THEME.text) {
                    self.ask("id", "Имя элемента", &el.id, false);
                }
                let file = if el.text.is_empty() {
                    "выбрать…"
                } else {
                    el.text.rsplit('/').next().unwrap_or("")
                };
                if self.link_row(area, &mut y, "Файл", file, THEME.acc) {
                    self.insp_open = false;
                    self.ask_pick("sound_el");
                    self.fdir = self.pr.paths.sounds.clone();
                }
                if !el.text.is_empty()
                    && self.link_row(area, &mut y, "Проверить звук", "▶", THEME.acc)
                {
                    let path = self.at(&res::rel(&el.text));
                    self.pending.push(crate::platform::Request::Sound { path });
                }
                if self.link_row(
                    area,
                    &mut y,
                    "Автозапуск",
                    if el.solid { "да" } else { "нет" },
                    THEME.text,
                ) {
                    self.pr.nodes[ni].elems[sel].solid = !el.solid;
                    changed = true;
                }
                let global = el.global || el.fixed;
                if self.link_row(
                    area,
                    &mut y,
                    "Глобальный",
                    if global { "да" } else { "нет" },
                    THEME.text,
                ) {
                    self.pr.nodes[ni].elems[sel].global = !global;
                    self.pr.nodes[ni].elems[sel].fixed = !global;
                    changed = true;
                }
                let vol = (el.value.clamp(0.0, 1.0) * 10.0).round() as i32;
                if self.link_row(
                    area,
                    &mut y,
                    "Громкость",
                    &format!("{}%", vol * 10),
                    THEME.text,
                ) {
                    self.pr.nodes[ni].elems[sel].value = (vol % 10 + 1) as f32 / 10.0;
                    changed = true;
                }
            } else {
                if self.sec_open(area, &mut y, 0, "ПОЛОЖЕНИЕ И РАЗМЕР") {
                    let rows = [("X", el.x), ("Y", el.y), ("Ширина", el.w), ("Высота", el.h)];
                    let keys = ["x", "y", "w", "h"];
                    for (i, (label, v)) in rows.iter().enumerate() {
                        let a = self.step_row(area, &mut y, label, &n0(*v));
                        let e = &mut self.pr.nodes[ni].elems[sel];
                        let slot = [&mut e.x, &mut e.y, &mut e.w, &mut e.h]
                            .into_iter()
                            .nth(i)
                            .unwrap();
                        match a {
                            Act::Minus => {
                                *slot = (*slot - 10.0).max(if i >= 2 { 10.0 } else { -9999.0 });
                                changed = true;
                            }
                            Act::Plus => {
                                *slot += 10.0;
                                changed = true;
                            }
                            Act::Tap => self.ask(keys[i], label, &n0(*v), false),
                            Act::None => {}
                        }
                    }
                }
                if self.sec_open(area, &mut y, 1, "БЫСТРЫЙ РАЗМЕР") {
                    if let Some(i) = self.chip_grid(
                        area,
                        &mut y,
                        &[
                            "На весь экран",
                            "Вся ширина",
                            "Вся высота",
                            "По центру",
                            "Квадрат",
                            "100 × 60",
                        ],
                    ) {
                        let e = &mut self.pr.nodes[ni].elems[sel];
                        match i {
                            0 => (e.x, e.y, e.w, e.h) = (0.0, 0.0, g.vw, g.vh),
                            1 => (e.x, e.w) = (0.0, g.vw),
                            2 => (e.y, e.h) = (0.0, g.vh),
                            3 => {
                                e.x = ((g.vw - e.w) / 2.0).round();
                                e.y = ((g.vh - e.h) / 2.0).round();
                            }
                            4 => e.h = e.w,
                            _ => (e.w, e.h) = (100.0, 60.0),
                        }
                        changed = true;
                    }
                    let r2 = |v: f32| (v * 100.0).round() / 100.0;
                    let sx_txt = format!("{}", r2(el.scale_x));
                    match self.step_row(area, &mut y, "Масштаб X", &sx_txt) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].scale_x = r2(el.scale_x - 0.1).max(0.1);
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].scale_x = r2(el.scale_x + 0.1).min(20.0);
                            changed = true;
                        }
                        Act::Tap => {
                            self.ask("scale_x", "Масштаб по ширине (1 = 100%)", &sx_txt, false)
                        }
                        Act::None => {}
                    }
                    let sy_txt = format!("{}", r2(el.scale_y));
                    match self.step_row(area, &mut y, "Масштаб Y", &sy_txt) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].scale_y = r2(el.scale_y - 0.1).max(0.1);
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].scale_y = r2(el.scale_y + 0.1).min(20.0);
                            changed = true;
                        }
                        Act::Tap => {
                            self.ask("scale_y", "Масштаб по высоте (1 = 100%)", &sy_txt, false)
                        }
                        Act::None => {}
                    }
                    if let Some(ci) =
                        self.chip_grid(area, &mut y, &["0.5", "0.75", "1", "1.5", "2", "3"])
                    {
                        let v = [0.5, 0.75, 1.0, 1.5, 2.0, 3.0][ci];
                        self.pr.nodes[ni].elems[sel].scale_x = v;
                        self.pr.nodes[ni].elems[sel].scale_y = v;
                        changed = true;
                    }
                }
                if self.sec_open(area, &mut y, 2, "ВЫРАВНИВАНИЕ") {
                    if let Some(i) = self.chip_grid(
                        area,
                        &mut y,
                        &["Лево", "Центр", "Право", "Верх", "Середина", "Низ"],
                    ) {
                        let e = &mut self.pr.nodes[ni].elems[sel];
                        if i < 3 {
                            e.x = ((g.vw - e.w) * i as f32 / 2.0).round();
                        } else {
                            e.y = ((g.vh - e.h) * (i - 3) as f32 / 2.0).round();
                        }
                        changed = true;
                    }
                }
                if el.ty == ElemType::Instance {
                    self.section(&mut y, "ЭКЗЕМПЛЯР НОДЫ");
                    let others: Vec<(String, String)> = self
                        .pr
                        .nodes
                        .iter()
                        .filter(|n| n.id != self.cur)
                        .map(|n| (n.id.clone(), n.name.clone()))
                        .collect();
                    let src_name = self
                        .pr
                        .nodes
                        .iter()
                        .find(|n| n.id == el.source || n.name == el.source)
                        .map_or("нет", |n| n.name.as_str())
                        .to_string();
                    if self.link_row(area, &mut y, "Источник (нода)", &src_name, THEME.acc)
                        && !others.is_empty()
                    {
                        self.insp_open = false;
                        self.node_pick_mode = 2;
                        self.scroll_np = 0.0;
                    }
                    if let Some(target_id) = self
                        .pr
                        .nodes
                        .iter()
                        .find(|n| n.id == el.source || n.name == el.source)
                        .map(|n| n.id.clone())
                    {
                        if self.link_row(area, &mut y, "Открыть сцену", "перейти →", THEME.ok)
                        {
                            self.insp_open = false;
                            self.open_node_tab(&target_id);
                            self.res_dirty = true;
                        }
                    }

                    let params = self.instance_params(&el);
                    let exports = self.instance_exports(&el);
                    if !params.is_empty() || !exports.is_empty() {
                        self.section(&mut y, "ПАРАМЕТРЫ ЭКЗЕМПЛЯРА");
                    }
                    for (name, is_img) in &params {
                        let cur = el
                            .overrides
                            .iter()
                            .find(|(k, _)| k == name)
                            .map(|(_, v)| v.clone());
                        let shown = cur.clone().unwrap_or_else(|| "—".into());
                        if self.link_row(
                            area,
                            &mut y,
                            name,
                            &shown,
                            if cur.is_some() { THEME.text } else { THEME.dim },
                        ) {
                            if *is_img {
                                self.insp_open = false;
                                self.ask_pick(&format!("ovr_img:{name}"));
                            } else {
                                self.ask(
                                    &format!("ovr_set:{name}"),
                                    &format!("Значение для {{{name}}} (пусто = сбросить)"),
                                    &cur.unwrap_or_default(),
                                    false,
                                );
                            }
                        }
                    }
                    for exp in &exports {
                        if params.iter().any(|(n, _)| n == &exp.name) {
                            continue;
                        }
                        let cur = el
                            .overrides
                            .iter()
                            .find(|(k, _)| k == &exp.name)
                            .map(|(_, v)| v.clone());
                        let shown = cur.clone().unwrap_or_else(|| exp.default.clone());
                        let col = if cur.is_some() { THEME.text } else { THEME.dim };
                        let label = format!("{} ({})", exp.name, exp.ty.label());
                        if self.link_row(area, &mut y, &label, &shown, col) {
                            if exp.ty == crate::lua::pp::ExportType::Bool {
                                let next = if shown == "true" { "false" } else { "true" };
                                self.set_override(ni, sel, &exp.name, next);
                                changed = true;
                            } else {
                                self.ask(
                                    &format!("ovr_set:{}", exp.name),
                                    &format!(
                                        "{} ({}, пусто = по умолчанию)",
                                        exp.name,
                                        exp.ty.label()
                                    ),
                                    &shown,
                                    false,
                                );
                            }
                        }
                    }
                    for (oi, (ok, ov)) in el.overrides.clone().iter().enumerate() {
                        if params.iter().any(|(n, _)| n == ok)
                            || exports.iter().any(|e| &e.name == ok)
                        {
                            continue;
                        }
                        if self.link_row(area, &mut y, ok, ov, THEME.text) {
                            self.ask(
                                &format!("ovr:{oi}"),
                                &format!("Значение для {ok} (пусто = удалить)"),
                                ov,
                                false,
                            );
                        }
                    }
                    if self.link_row(area, &mut y, "Свой параметр", "+", THEME.acc) {
                        self.ask(
                            "ovr_add",
                            "ключ=значение (icon=res/images/a.png, hp.value=50)",
                            "",
                            false,
                        );
                    }
                }
                if self.sec_open(area, &mut y, 3, "ВИД") {
                    if self.link_row(area, &mut y, "Имя", &el.id, THEME.text) {
                        self.ask("id", "Имя элемента", &el.id, false);
                    }
                    if el.ty == ElemType::Image {
                        if self.link_row(
                            area,
                            &mut y,
                            "Файл / Ресурс",
                            &res::disp(&res::img_rel(&el.text)),
                            THEME.text,
                        ) {
                            self.open_godot_picker("file");
                        }
                    } else {
                        if self.link_row(area, &mut y, "Текст", &el.text, THEME.text) {
                            self.ask(
                                "text",
                                "Текст (можно {таблица.поле} или {выражение})",
                                &el.text,
                                true,
                            );
                        }
                        if self.link_row(
                            area,
                            &mut y,
                            "ƒ Вставить формулу в текст",
                            "{...}",
                            THEME.acc,
                        ) {
                            self.open_formula_editor("text", "Формула в тексте", &el.text, true);
                        }
                        let col_lbl = match el.fill_mode {
                            1 => "Градиент 1D".into(),
                            2 => "Градиент 2D".into(),
                            3 => "Текстура".into(),
                            _ => el.color.hex(),
                        };
                        if self.link_row(area, &mut y, "Цвет / Заливка", &col_lbl, el.color)
                        {
                            self.open_godot_picker("color");
                        }
                    }
                    let pv = if el.press < 1.0 {
                        format!("{}%", n0(el.press * 100.0))
                    } else {
                        "нет".into()
                    };
                    match self.step_row(area, &mut y, "Нажатие", &pv) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].press = (el.press - 0.05).max(0.5);
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].press = (el.press + 0.05).min(1.0);
                            changed = true;
                        }
                        Act::Tap => self.ask(
                            "press",
                            "Нажатие, % от размера",
                            &n0(el.press * 100.0),
                            false,
                        ),
                        Act::None => {}
                    }
                    if matches!(el.ty, ElemType::Rect | ElemType::Button | ElemType::Bar) {
                        match self.step_row(area, &mut y, "Поворот (°)", &n0(el.rotation)) {
                            Act::Minus => {
                                self.pr.nodes[ni].elems[sel].rotation =
                                    (el.rotation - 15.0) % 360.0;
                                changed = true;
                            }
                            Act::Plus => {
                                self.pr.nodes[ni].elems[sel].rotation =
                                    (el.rotation + 15.0) % 360.0;
                                changed = true;
                            }
                            Act::Tap => {
                                self.ask("rotation", "Поворот в градусах", &n0(el.rotation), false)
                            }
                            Act::None => {}
                        }
                    }
                    if self.link_row(
                        area,
                        &mut y,
                        "Видимый",
                        if el.visible { "да" } else { "нет" },
                        THEME.text,
                    ) {
                        self.pr.nodes[ni].elems[sel].visible = !el.visible;
                        changed = true;
                    }
                    let av = format!("{}%", n0(el.alpha * 100.0));
                    match self.step_row(area, &mut y, "Прозрачность", &av) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].alpha = (el.alpha - 0.1).max(0.0);
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].alpha = (el.alpha + 0.1).min(1.0);
                            changed = true;
                        }
                        Act::Tap => self.ask(
                            "alpha",
                            "Прозрачность (0..100%)",
                            &n0(el.alpha * 100.0),
                            false,
                        ),
                        Act::None => {}
                    }
                    match self.step_row(area, &mut y, "Слой (Z)", &format!("{}", el.z_index)) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].z_index -= 1;
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].z_index += 1;
                            changed = true;
                        }
                        Act::Tap => self.ask(
                            "z_index",
                            "Слой (Z-index)",
                            &format!("{}", el.z_index),
                            false,
                        ),
                        Act::None => {}
                    }
                    if self.link_row(
                        area,
                        &mut y,
                        "Твёрдый (стена)",
                        if el.solid { "да" } else { "нет" },
                        if el.solid { THEME.ok } else { THEME.dim },
                    ) {
                        self.pr.nodes[ni].elems[sel].solid = !el.solid;
                        changed = true;
                    }
                    if self.link_row(
                        area,
                        &mut y,
                        "Фикс. HUD (экран)",
                        if el.fixed { "да" } else { "нет" },
                        if el.fixed { THEME.acc } else { THEME.dim },
                    ) {
                        self.pr.nodes[ni].elems[sel].fixed = !el.fixed;
                        changed = true;
                    }
                    if self.link_row(
                        area,
                        &mut y,
                        "Группа",
                        if el.group.is_empty() {
                            "нет"
                        } else {
                            &el.group
                        },
                        THEME.text,
                    ) {
                        self.ask("group", "Группа (wall, enemy, bullet...)", &el.group, false);
                    }
                    if el.ty == ElemType::Bar {
                        let fill_desc = match el.fill_mode {
                            1 => format!("Градиент 1D ({} точ.)", el.grad_1d.len()),
                            2 => "Градиент 2D".into(),
                            3 => {
                                if el.fill_texture.is_empty() {
                                    "Изображение (не выбрано)".into()
                                } else {
                                    res::disp(&res::img_rel(&el.fill_texture))
                                }
                            }
                            _ => format!("Цвет ({})", el.color.hex()),
                        };
                        if self.link_row(
                            area,
                            &mut y,
                            "Заливка (Фото / Градиент)",
                            &fill_desc,
                            THEME.acc,
                        ) {
                            self.open_godot_picker("bar_fill");
                        }
                        let bg_desc = if el.bg_texture.is_empty() {
                            "стандартный фон".into()
                        } else {
                            res::disp(&res::img_rel(&el.bg_texture))
                        };
                        if self.link_row(area, &mut y, "Фон шкалы (Текстура)", &bg_desc, THEME.text)
                        {
                            self.open_godot_picker("bar_bg");
                        }
                        if !el.bg_texture.is_empty()
                            && self.link_row(
                                area,
                                &mut y,
                                "Сбросить фон шкалы",
                                "очистить",
                                THEME.danger,
                            )
                        {
                            self.pr.nodes[ni].elems[sel].bg_texture.clear();
                            changed = true;
                        }
                        let val_disp = if el.value_var.is_empty() {
                            n0(el.value)
                        } else {
                            format!("{{{}}}", el.value_var)
                        };
                        let val_edit = if el.value_var.is_empty() {
                            n0(el.value)
                        } else {
                            el.value_var.clone()
                        };
                        if self.link_row(area, &mut y, "Значение", &val_disp, THEME.ok) {
                            self.ask(
                                "value",
                                "Значение (число, формула или переменная)",
                                &val_edit,
                                false,
                            );
                        }
                        let max_disp = if el.max_var.is_empty() {
                            n0(el.max_value)
                        } else {
                            format!("{{{}}}", el.max_var)
                        };
                        let max_edit = if el.max_var.is_empty() {
                            n0(el.max_value)
                        } else {
                            el.max_var.clone()
                        };
                        if self.link_row(area, &mut y, "Максимум", &max_disp, THEME.text) {
                            self.ask(
                                "max_value",
                                "Максимум (число, формула или переменная)",
                                &max_edit,
                                false,
                            );
                        }
                    }
                    if el.ty == ElemType::Joystick {
                        self.section(&mut y, "ДЖОЙСТИК");
                        if self.link_row(
                            area,
                            &mut y,
                            "Стиль",
                            crate::scene::model::joy_style_name(el.joy_style),
                            THEME.acc,
                        ) {
                            self.pr.nodes[ni].elems[sel].joy_style = (el.joy_style + 1) % 4;
                            changed = true;
                        }
                        let jt = if el.joy_target.is_empty() {
                            "не привязан"
                        } else {
                            &el.joy_target
                        };
                        if self.link_row(area, &mut y, "Цель (объект)", jt, THEME.text) {
                            self.ask(
                                "joy_target",
                                "ID объекта для движения (напр. player)",
                                &el.joy_target,
                                false,
                            );
                        }
                        match self.step_row(area, &mut y, "Скорость", &n0(el.joy_speed)) {
                            Act::Minus => {
                                self.pr.nodes[ni].elems[sel].joy_speed =
                                    (el.joy_speed - 20.0).max(0.0);
                                changed = true;
                            }
                            Act::Plus => {
                                self.pr.nodes[ni].elems[sel].joy_speed =
                                    (el.joy_speed + 20.0).min(2000.0);
                                changed = true;
                            }
                            Act::Tap => self.ask(
                                "joy_speed",
                                "Скорость движения (px/сек)",
                                &n0(el.joy_speed),
                                false,
                            ),
                            Act::None => {}
                        }
                    }
                    if matches!(el.ty, ElemType::Rect | ElemType::Button | ElemType::Bar) {
                        let label = if self.corners_open {
                            "Углы ▾"
                        } else {
                            "Углы ▸"
                        };
                        if self.link_row(
                            area,
                            &mut y,
                            label,
                            if self.corners_open {
                                "скрыть"
                            } else {
                                "показать"
                            },
                            THEME.acc,
                        ) {
                            self.corners_open = !self.corners_open;
                        }
                        if self.corners_open {
                            let corners = [
                                ("Верхний левый", el.radius_tl),
                                ("Верхний правый", el.radius_tr),
                                ("Нижний левый", el.radius_bl),
                                ("Нижний правый", el.radius_br),
                            ];
                            for (i, (label, value)) in corners.iter().enumerate() {
                                let a = self.step_row(area, &mut y, label, &n0(*value));
                                if a == Act::Tap {
                                    self.ask(
                                        ["radius_tl", "radius_tr", "radius_bl", "radius_br"][i],
                                        label,
                                        &n0(*value),
                                        false,
                                    );
                                } else if a == Act::Minus || a == Act::Plus {
                                    let e = &mut self.pr.nodes[ni].elems[sel];
                                    let max_radius = e.w.min(e.h) / 2.0;
                                    let slot = match i {
                                        0 => &mut e.radius_tl,
                                        1 => &mut e.radius_tr,
                                        2 => &mut e.radius_bl,
                                        _ => &mut e.radius_br,
                                    };
                                    if a == Act::Minus {
                                        *slot = (*slot - 2.0).max(0.0);
                                    } else {
                                        *slot = (*slot + 2.0).min(max_radius);
                                    }
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                if self.sec_open(area, &mut y, 4, "СЛОИ И БУФЕР") {
                    let actions: &[&str] = if self.pr.nodes.len() > 1 {
                        &["Слой ▲", "Слой ▼", "Копировать", "Вставить", "В ноду →"]
                    } else {
                        &["Слой ▲", "Слой ▼", "Копировать", "Вставить"]
                    };
                    if let Some(i) = self.chip_grid(area, &mut y, actions) {
                        match i {
                            0 => {
                                if sel > 0 {
                                    self.pr.nodes[ni].elems.swap(sel, sel - 1);
                                    self.sel = Some(sel - 1);
                                    changed = true;
                                }
                            }
                            1 => {
                                if sel + 1 < self.pr.nodes[ni].elems.len() {
                                    self.pr.nodes[ni].elems.swap(sel, sel + 1);
                                    self.sel = Some(sel + 1);
                                    changed = true;
                                }
                            }
                            2 => self.copy_elem(ni, sel),
                            3 => {
                                self.paste_elem(ni);
                            }
                            _ => {
                                self.move_elem_next_node(ni, sel);
                            }
                        }
                    }
                    if self.link_row(
                        area,
                        &mut y,
                        "Родитель",
                        if el.parent.is_empty() {
                            "нет"
                        } else {
                            &el.parent
                        },
                        THEME.text,
                    ) {
                        self.ask("parent", "ID родителя (пусто — корень)", &el.parent, false);
                    }
                    if self.link_row(
                        area,
                        &mut y,
                        "В редакторе",
                        if el.editor_visible { "нет" } else { "да" },
                        THEME.text,
                    ) {
                        self.pr.nodes[ni].elems[sel].editor_visible = !el.editor_visible;
                        changed = true;
                    }
                }
                if self.sec_open(area, &mut y, 5, "ТЕКСТ И ЭФФЕКТЫ") {
                    if el.ty != ElemType::Image
                        && el.ty != ElemType::Joystick
                        && self.link_row(
                            area,
                            &mut y,
                            "Шрифт",
                            &super::font_label(&el.font),
                            if el.font.is_empty() {
                                THEME.dim
                            } else {
                                THEME.acc
                            },
                        )
                    {
                        self.font_pick = true;
                        self.scroll_fp = 0.0;
                    }
                    let fs_txt = if el.font_size <= 0.0 {
                        "авто".into()
                    } else {
                        n0(el.font_size)
                    };
                    match self.step_row(area, &mut y, "Размер текста", &fs_txt) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].font_size = (el.font_size - 2.0).max(0.0);
                            changed = true;
                        }
                        Act::Plus => {
                            let cur = if el.font_size <= 0.0 {
                                16.0
                            } else {
                                el.font_size + 2.0
                            };
                            self.pr.nodes[ni].elems[sel].font_size = cur;
                            changed = true;
                        }
                        Act::Tap => self.ask(
                            "font_size",
                            "Размер текста (0 = авто)",
                            &n0(el.font_size),
                            false,
                        ),
                        Act::None => {}
                    }
                    if let Some(ci) =
                        self.chip_grid(area, &mut y, &["Авто", "16", "24", "32", "48", "64"])
                    {
                        let vals = [0.0, 16.0, 24.0, 32.0, 48.0, 64.0];
                        self.pr.nodes[ni].elems[sel].font_size = vals[ci];
                        changed = true;
                    }
                    if self.sec_open(area, &mut y, 7, "ОБВОДКА И ПАРАБОЛА") {
                        match self.step_row(area, &mut y, "Обводка текста", &n0(el.text_stroke))
                        {
                            Act::Minus => {
                                self.pr.nodes[ni].elems[sel].text_stroke =
                                    (el.text_stroke - 1.0).max(0.0);
                                changed = true;
                            }
                            Act::Plus => {
                                self.pr.nodes[ni].elems[sel].text_stroke = el.text_stroke + 1.0;
                                changed = true;
                            }
                            Act::Tap => self.ask(
                                "text_stroke",
                                "Обводка текста",
                                &n0(el.text_stroke),
                                false,
                            ),
                            Act::None => {}
                        }
                        if let Some(ci) =
                            self.chip_grid(area, &mut y, &["0", "1", "2", "3", "4", "6"])
                        {
                            self.pr.nodes[ni].elems[sel].text_stroke =
                                [0.0, 1.0, 2.0, 3.0, 4.0, 6.0][ci];
                            changed = true;
                        }
                        if el.text_stroke > 0.0
                            && self.link_row(
                                area,
                                &mut y,
                                "Цвет обводки",
                                &el.text_stroke_color.hex(),
                                el.text_stroke_color,
                            )
                        {
                            self.palette = "text_stroke_color".into();
                        }
                        match self.step_row(area, &mut y, "Обводка вниз", &n0(el.text_curve))
                        {
                            Act::Minus => {
                                self.pr.nodes[ni].elems[sel].text_curve =
                                    (el.text_curve - 1.0).max(0.0);
                                changed = true;
                            }
                            Act::Plus => {
                                self.pr.nodes[ni].elems[sel].text_curve =
                                    (el.text_curve + 1.0).min(40.0);
                                changed = true;
                            }
                            Act::Tap => self.ask(
                                "text_curve",
                                "Изгиб параболой (>0 края вниз, <0 вверх)",
                                &n0(el.text_curve),
                                false,
                            ),
                            Act::None => {}
                        }
                    }
                    if el.ty != ElemType::Image
                        && el.ty != ElemType::Joystick
                        && self.sec_open(area, &mut y, 8, "СТИЛИ КУСКОВ ТЕКСТА")
                    {
                        if el.text_rules.trim().is_empty() && !self.pr.text_rules.trim().is_empty()
                        {
                            self.section(&mut y, "Сейчас действуют глобальные правила проекта");
                        }
                        let rules: Vec<String> = el
                            .text_rules
                            .split(|c| c == ';' || c == '\n')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        for (ri, line) in rules.iter().enumerate() {
                            let Some(rule) = crate::gfx::rich::parse_rules(line).into_iter().next()
                            else {
                                if self.link_row(area, &mut y, "<?>", line, THEME.danger) {
                                    self.ask(&format!("text_rule:{ri}"), "Правило: число цвет=#ffcc00 размер=1.3 шрифт=… (пусто — удалить)", line, false);
                                }
                                continue;
                            };
                            let col = rule.st.color.unwrap_or(THEME.text);
                            if self.link_row(
                                area,
                                &mut y,
                                "Вид",
                                &format!("{}  ⟳", rule.kind.label()),
                                col,
                            ) {
                                self.rule_edit(ni, sel, ri, |x| {
                                    x.kind = crate::gfx::rich::next_kind(&x.kind)
                                });
                            }
                            if let crate::gfx::rich::Kind::Lang(ref lcode) = rule.kind {
                                if self.link_row(
                                    area,
                                    &mut y,
                                    "  Язык (свой код)",
                                    &format!("{}  ✎", lcode),
                                    THEME.acc,
                                ) {
                                    self.ask(&format!("rule_lang:{ri}"), "Код языка (ru, en, uk, de, fr, ja, ko, zh, ar, ka, hy, any…)", lcode, false);
                                }
                            }
                            if self.link_row(
                                area,
                                &mut y,
                                "  Цвет",
                                &rule
                                    .st
                                    .color
                                    .map_or("как у текста".to_string(), |c| c.hex()),
                                col,
                            ) {
                                self.rule_proj = false;
                                self.palette = format!("rule_color:{ri}");
                            }
                            if self.link_row(
                                area,
                                &mut y,
                                "  Шрифт",
                                &rule
                                    .st
                                    .font
                                    .as_deref()
                                    .map_or("как у элемента".to_string(), super::font_label),
                                if rule.st.font.is_some() {
                                    THEME.acc
                                } else {
                                    THEME.dim
                                },
                            ) {
                                self.rule_proj = false;
                                self.rule_font = Some(ri);
                                self.font_pick = true;
                                self.scroll_fp = 0.0;
                            }
                            let zt = rule.st.size.map_or("×1".to_string(), |z| {
                                format!("×{}", (z * 100.0).round() / 100.0)
                            });
                            match self.step_row(area, &mut y, "  Размер", &zt) {
                                Act::Minus => self.rule_edit(ni, sel, ri, |x| {
                                    x.st.size = Some((x.st.size.unwrap_or(1.0) - 0.1).max(0.3))
                                }),
                                Act::Plus => self.rule_edit(ni, sel, ri, |x| {
                                    x.st.size = Some((x.st.size.unwrap_or(1.0) + 0.1).min(4.0))
                                }),
                                Act::Tap => self.ask(
                                    &format!("rule_size:{ri}"),
                                    "Размер куска (множитель, 0 = обычный)",
                                    &rule.st.size.map_or(String::new(), |z| z.to_string()),
                                    false,
                                ),
                                Act::None => {}
                            }
                            if self.link_row(area, &mut y, "  Удалить", "✕", THEME.danger)
                            {
                                self.rule_remove(ni, sel, ri);
                            }
                        }
                        if let Some(ci) = self.chip_grid(
                            area,
                            &mut y,
                            &[
                                "+ Текст",
                                "+ Числа",
                                "+ Символы",
                                "+ Язык RU",
                                "+ Цифры #fc0",
                                "Очистить",
                            ],
                        ) {
                            if ci == 5 {
                                self.pr.nodes[ni].elems[sel].text_rules.clear();
                            } else {
                                let add = [
                                    "текст цвет=#8ab4ff",
                                    "число цвет=#ffffff",
                                    "символ цвет=#ff6b9a",
                                    "язык=ru цвет=#7dff9a",
                                    "число цвет=#ffcc00 размер=1.15",
                                ][ci];
                                let mut v = el.text_rules.trim().trim_end_matches(';').to_string();
                                if !v.is_empty() {
                                    v.push_str("; ");
                                }
                                v.push_str(add);
                                self.pr.nodes[ni].elems[sel].text_rules = v;
                            }
                            changed = true;
                        }
                        if self.link_row(
                            area,
                            &mut y,
                            "Правила вручную",
                            if el.text_rules.is_empty() {
                                "нет"
                            } else {
                                "изменить"
                            },
                            THEME.acc,
                        ) {
                            self.ask(
                                "text_rules",
                                "Правила через «;»: число цвет=#fc0; язык=ru шрифт=res/fonts/a.ttf",
                                &el.text_rules,
                                false,
                            );
                        }
                        self.section(&mut y, "В тексте: <цвет=#f00>…</цвет>  <шрифт=…>  <размер=1.5>  <число=#fc0>…</число>");
                    }
                    if el.ty != ElemType::Text {
                        match self.step_row(area, &mut y, "Тень (размытие)", &n0(el.shadow))
                        {
                            Act::Minus => {
                                self.pr.nodes[ni].elems[sel].shadow = (el.shadow - 2.0).max(0.0);
                                changed = true;
                            }
                            Act::Plus => {
                                self.pr.nodes[ni].elems[sel].shadow = el.shadow + 2.0;
                                changed = true;
                            }
                            Act::Tap => self.ask("shadow", "Размытие тени", &n0(el.shadow), false),
                            Act::None => {}
                        }
                    }
                    match self.step_row(area, &mut y, "Сдвиг тени X", &n0(el.shadow_x)) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].shadow_x = el.shadow_x - 1.0;
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].shadow_x = el.shadow_x + 1.0;
                            changed = true;
                        }
                        Act::Tap => {
                            self.ask("shadow_x", "Сдвиг тени по X", &n0(el.shadow_x), false)
                        }
                        Act::None => {}
                    }
                    match self.step_row(area, &mut y, "Сдвиг тени Y", &n0(el.shadow_y)) {
                        Act::Minus => {
                            self.pr.nodes[ni].elems[sel].shadow_y = el.shadow_y - 1.0;
                            changed = true;
                        }
                        Act::Plus => {
                            self.pr.nodes[ni].elems[sel].shadow_y = el.shadow_y + 1.0;
                            changed = true;
                        }
                        Act::Tap => {
                            self.ask("shadow_y", "Сдвиг тени по Y", &n0(el.shadow_y), false)
                        }
                        Act::None => {}
                    }
                    if (el.shadow > 0.0 || el.shadow_x.abs() > 0.01 || el.shadow_y.abs() > 0.01)
                        && self.link_row(
                            area,
                            &mut y,
                            "Цвет тени",
                            &el.shadow_color.hex(),
                            el.shadow_color,
                        )
                    {
                        self.palette = "shadow_color".into();
                    }
                }
            }
            if self.sec_open(area, &mut y, 6, "ЛОГИКА") {
                if self.link_row(
                    area,
                    &mut y,
                    "Блочный конструктор",
                    if el.blocks.is_empty() {
                        "открыть"
                    } else {
                        "изменить"
                    },
                    Color::rgb(0xffa726),
                ) {
                    self.insp_open = false;
                    self.blocks_open = true;
                    self.blocks_picker = false;
                    self.scroll_b = 0.0;
                }
                if self.link_row(
                    area,
                    &mut y,
                    "Lua",
                    if el.script.is_empty() {
                        "создать"
                    } else {
                        "открыть"
                    },
                    THEME.acc,
                ) {
                    self.cv.reset_clip();
                    self.open_script(ni, Some(sel));
                }
            }
        } else {
            self.section(&mut y, "НОДА");
            if self.link_row(area, &mut y, "Имя", &node.name, THEME.text) {
                self.ask("node", "Имя ноды", &node.name, false);
            }
            if self.link_row(area, &mut y, "Фон", &node.bg.hex(), node.bg) {
                self.palette = "bg".into();
            }
            if self.link_row(
                area,
                &mut y,
                "Стартовая",
                if self.pr.start == self.cur {
                    "да"
                } else {
                    "нет"
                },
                THEME.text,
            ) {
                self.pr.start = self.cur.clone();
                changed = true;
            }
            self.section(&mut y, "ОРИЕНТАЦИЯ");
            if self.link_row(
                area,
                &mut y,
                "Эта нода",
                node.orient.map_or("как проект", |o| o.title()),
                THEME.text,
            ) {
                let next = super::next_node_orient(node.orient);
                self.set_node_orientation(ni, next);
            }
            if self.link_row(
                area,
                &mut y,
                "Весь проект",
                self.pr.orientation.title(),
                THEME.text,
            ) {
                let next = self.pr.orientation.next();
                self.set_project_orientation(next);
            }
            if self.clipboard.is_some() {
                self.section(&mut y, "БУФЕР");
                if self.link_row(area, &mut y, "Элемент", "Вставить", THEME.acc) {
                    self.paste_elem(ni);
                }
            }
            let node_exports = self.node_exports(&node);
            if !node_exports.is_empty() {
                self.section(&mut y, "@EXPORT (LUA)");
                for exp in &node_exports {
                    let tag = exp.ty.label();
                    let shown = format!("{}  ·  {}", exp.default, tag);
                    let _ = self.link_row(area, &mut y, &exp.name, &shown, THEME.acc);
                }
            }
            let nvars = node.collected_local_vars();
            if !nvars.is_empty() {
                self.section(&mut y, "ПЕРЕМЕННЫЕ НОДЫ");
                for (v, from_ic) in &nvars {
                    let tag = if *from_ic {
                        "перехват"
                    } else {
                        "n_ нода"
                    };
                    let shown = format!("{}  ·  {}", v.value.shown(), tag);
                    if self.link_row(area, &mut y, &v.name, &shown, THEME.acc) {
                        self.ask(
                            &format!("node_var:{}", v.name),
                            &format!("Значение {} (только для ноды)", v.name),
                            &v.value.literal(),
                            false,
                        );
                    }
                }
            }
            self.section(&mut y, "ЛОГИКА");
            if self.link_row(
                area,
                &mut y,
                "Блочный конструктор",
                if node.blocks.is_empty() {
                    "открыть"
                } else {
                    "изменить"
                },
                Color::rgb(0xffa726),
            ) {
                self.insp_open = false;
                self.blocks_open = true;
                self.blocks_picker = false;
                self.scroll_b = 0.0;
            }
            if self.link_row(
                area,
                &mut y,
                "Lua",
                if node.script.is_empty() {
                    "создать"
                } else {
                    "открыть"
                },
                THEME.acc,
            ) {
                self.cv.reset_clip();
                self.open_script(ni, None);
            }
            self.section(&mut y, "ЭКСПОРТ");
            if self.link_row(
                area,
                &mut y,
                "Собрать APK",
                "экспорт .apk",
                Color::rgb(0x2fb872),
            ) {
                self.insp_open = false;
                self.save();
                self.pending.push(crate::platform::Request::ExportApk {
                    dir: self.dir.clone(),
                    name: self.pr.effective_app_name(),
                    pkg: self.pr.effective_package_name(),
                    version: self.pr.effective_version(),
                    icon: self.pr.app_icon.clone(),
                });
            }
        }
        self.insp_h = y + self.scroll_i - area.y + 24.0 * u;
        self.cv.reset_clip();
        if changed {
            self.save();
        }
    }
}
