//! Файловый менеджер проекта (папка res/).
use super::ui::{ACC_FILL, THEME};
use super::App;
use crate::core::types::Rect;
use crate::scene::res;
use crate::scene::{ElemType, Element};
use std::path::Path;

pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

fn ext_of(n: &str) -> String {
    n.rfind('.')
        .map(|k| n[k + 1..].to_lowercase())
        .unwrap_or_default()
}
const IMG: [&str; 6] = ["png", "jpg", "jpeg", "bmp", "webp", "gif"];
const TEXT: [&str; 8] = ["lua", "py", "txt", "json", "md", "cfg", "ini", "csv"];
const SND: [&str; 5] = ["mp3", "wav", "ogg", "flac", "m4a"];
const FONT: [&str; 2] = ["ttf", "otf"];

impl App {
    /// Результат выбора файла в менеджере (`what` — что просили выбрать, `path` — путь вида res/...).
    pub fn result(&mut self, what: &str, path: &str) {
        let ni = self.node_idx();
        if let (Some(name), Some(sel)) = (what.strip_prefix("ovr_img:"), self.sel) {
            self.set_override(ni, sel, name, path);
            self.save();
            return;
        }
        if what == "file" {
            if let Some(sel) = self.sel {
                if sel < self.pr.nodes[ni].elems.len() {
                    self.pr.nodes[ni].elems[sel].text = path.to_string();
                    self.save();
                }
            }
            return;
        }
        if what == "photo" {
            let rel = res::rel(path);
            let (w, h) = {
                let im = self.images.get(&format!("{}/{}", self.dir, rel));
                (im.w, im.h)
            };
            if w == 0 {
                self.note("Не удалось открыть картинку");
                return;
            }
            let n = &mut self.pr.nodes[ni];
            let el = Element {
                ty: ElemType::Image,
                id: n.new_elem_id("image"),
                text: path.to_string(),
                x: 80.0,
                y: 60.0,
                w: 200.0,
                h: 200.0 * h as f32 / w as f32,
                ..Default::default()
            };
            n.elems.push(el);
            self.sel = Some(n.elems.len() - 1);
            self.save();
            return;
        }
        // звук, иконка приложения и остальные виды выбора
        self.apply_result(what, 'T', path);
    }

    pub fn files_result(&mut self, what: &str, val: &str) {
        let at = |s: &Self, r: &str| s.at(r);
        match what {
            "fedit" => {
                let _ = std::fs::write(at(self, &self.ftarget.clone()), val);
                let t = res::res_path(&self.ftarget);
                self.note(&format!("Сохранено: {t}"));
            }
            _ if !res::valid_name(val) => self.note("Такое имя не подходит"),
            "frename" => {
                let (from, to) = (
                    res::join(&self.fdir, &self.fsel),
                    res::join(&self.fdir, val),
                );
                if Path::new(&at(self, &to)).exists() {
                    self.note(&format!("Уже есть: {val}"));
                } else if std::fs::rename(at(self, &from), at(self, &to)).is_err() {
                    self.note("Не удалось переименовать");
                } else {
                    let _ = std::fs::rename(
                        at(self, &format!("{from}.rgba")),
                        at(self, &format!("{to}.rgba")),
                    );
                    self.fix_refs(&from, &to);
                    self.fsel = val.to_string();
                    self.save();
                }
            }
            "fnewdir" => {
                let p = res::join(&self.fdir, val);
                if Path::new(&at(self, &p)).exists() {
                    self.note(&format!("Уже есть: {val}"));
                } else {
                    let _ = std::fs::create_dir_all(at(self, &p));
                    self.fsel = val.to_string();
                }
            }
            _ => {
                let name = if val.contains('.') {
                    val.to_string()
                } else {
                    format!("{val}.lua")
                };
                let rel = res::join(&self.fdir, &name);
                if Path::new(&at(self, &rel)).exists() {
                    self.note(&format!("Уже есть: {name}"));
                } else {
                    let _ = std::fs::write(at(self, &rel), "");
                    self.fsel = name;
                }
            }
        }
        self.fdirty = true;
    }

    fn open_in_editor(&mut self, path: &str) {
        let code = std::fs::read_to_string(self.at(path)).unwrap_or_default();
        if code.len() > 60000 {
            self.note("Файл слишком большой для редактора");
            return;
        }
        self.ftarget = path.to_string();
        let lang = if ext_of(path) == "lua" { "lua" } else { "txt" };
        self.ask_code("fedit", &res::res_path(path), &code, lang);
    }

    /// Перейти в папку с записью в историю (кнопки ‹ ›).
    pub fn fgo(&mut self, dir: String) {
        self.fhist_fix();
        if dir == self.fdir {
            return;
        }
        self.fhist.truncate(self.fhist_i + 1);
        self.fhist.push(dir.clone());
        self.fhist_i = self.fhist.len() - 1;
        self.fdir = dir;
        self.fsel.clear();
        self.fdirty = true;
        self.scroll_f = 0.0;
    }

    fn fhist_fix(&mut self) {
        if self.fhist.get(self.fhist_i) != Some(&self.fdir) {
            self.fhist = vec![self.fdir.clone()];
            self.fhist_i = 0;
        }
    }

    fn fstep(&mut self, d: i32) {
        self.fhist_fix();
        let i = self.fhist_i as i32 + d;
        if i >= 0 && (i as usize) < self.fhist.len() {
            self.fhist_i = i as usize;
            self.fdir = self.fhist[self.fhist_i].clone();
            self.fsel.clear();
            self.fdirty = true;
            self.scroll_f = 0.0;
        }
    }

    fn pick_title(&self) -> (&'static str, &'static str) {
        match self.fpick.as_str() {
            "" => ("Файлы проекта", "res://"),
            "sound_el" => ("Открыть звук", "аудиофайл для элемента"),
            "script" => ("Открыть скрипт", "файл .lua"),
            "ps_app_icon" => ("Иконка приложения", "картинка PNG/JPG"),
            "photo" => ("Добавить картинку", "в текущую сцену"),
            w if w.starts_with("ovr_img:") => ("Выбрать картинку", "параметр экземпляра"),
            _ => ("Открыть файл", "ресурс проекта"),
        }
    }

    fn close_files(&mut self) {
        self.files = false;
        self.fpick.clear();
        if !self.fplaying.is_empty() {
            self.fplaying.clear();
            self.pending.push(super::Request::Music {
                cmd: "stop".into(),
                arg: String::new(),
                volume: 0.0,
            });
        }
    }

    fn pick_done(&mut self, rel: &str) {
        let what = std::mem::take(&mut self.fpick);
        self.files = false;
        if !self.fplaying.is_empty() {
            self.fplaying.clear();
            self.pending.push(super::Request::Music {
                cmd: "stop".into(),
                arg: String::new(),
                volume: 0.0,
            });
        }
        self.result(&what, &res::res_path(rel));
    }

    /// Круглая кнопка навигации с рисованным значком.
    fn nav_btn(&mut self, r: Rect, kind: u8, on: bool) -> bool {
        let u = self.ui.u;
        let held = on && self.ui.held(r);
        let bg = if held {
            THEME.panel2.shade(1.3)
        } else {
            THEME.panel2
        };
        self.cv.fill_rect(
            r.x,
            r.y,
            r.w,
            r.h,
            if on { bg } else { bg.alpha(0.35) },
            r.h * 0.3,
        );
        let c = if on { THEME.text } else { THEME.dim.alpha(0.4) };
        let (cx, cy, d) = (r.cx(), r.cy(), r.h * 0.17);
        let lw = 1.9 * u;
        match kind {
            0 => {
                self.cv
                    .line(cx + d * 0.5, cy - d * 1.2, cx - d * 0.7, cy, lw, c);
                self.cv
                    .line(cx - d * 0.7, cy, cx + d * 0.5, cy + d * 1.2, lw, c);
            }
            1 => {
                self.cv
                    .line(cx - d * 0.5, cy - d * 1.2, cx + d * 0.7, cy, lw, c);
                self.cv
                    .line(cx + d * 0.7, cy, cx - d * 0.5, cy + d * 1.2, lw, c);
            }
            2 => {
                self.cv
                    .line(cx - d * 1.2, cy + d * 0.5, cx, cy - d * 0.7, lw, c);
                self.cv
                    .line(cx, cy - d * 0.7, cx + d * 1.2, cy + d * 0.5, lw, c);
            }
            _ => {
                let rr = r.h * 0.22;
                let pt = |deg: f32| {
                    (
                        (deg.to_radians()).cos() * rr + cx,
                        (deg.to_radians()).sin() * rr + cy,
                    )
                };
                let mut a = 50.0f32;
                while a < 310.0 {
                    let (p0, p1) = (pt(a), pt(a + 20.0));
                    self.cv.line(p0.0, p0.1, p1.0, p1.1, lw, c);
                    a += 20.0;
                }
                let tip = pt(330.0);
                self.cv
                    .line(tip.0, tip.1, tip.0 - rr * 0.1, tip.1 - rr * 0.85, lw, c);
                self.cv
                    .line(tip.0, tip.1, tip.0 + rr * 0.8, tip.1 + rr * 0.35, lw, c);
            }
        }
        on && self.ui.clicked(r)
    }

    fn entry_icon(&mut self, rel_path: &str, name: &str, dir: bool, x: f32, y: f32, s: f32) {
        let ext = ext_of(name);
        if dir {
            super::draw_kind_icon(&mut self.cv, x, y, s, "dir");
        } else if IMG.contains(&ext.as_str()) {
            let im = self.images.get(&self.at(rel_path)).clone();
            if im.w > 0 && im.h > 0 {
                self.cv.fill_rect(
                    x,
                    y,
                    s,
                    s,
                    crate::core::types::Color::rgb(0x0c0a10),
                    (s * 0.18).max(2.0),
                );
                let k = (s / im.w as f32).min(s / im.h as f32);
                let (dw, dh) = (im.w as f32 * k, im.h as f32 * k);
                self.cv
                    .blit(&im, x + (s - dw) * 0.5, y + (s - dh) * 0.5, dw, dh);
            } else {
                super::draw_kind_icon(&mut self.cv, x, y, s, "image");
            }
        } else if FONT.contains(&ext.as_str()) {
            super::draw_kind_icon(&mut self.cv, x, y, s, "font");
        } else if SND.contains(&ext.as_str()) {
            super::draw_kind_icon(&mut self.cv, x, y, s, "sound");
        } else if ext == "lua" {
            super::draw_kind_icon(&mut self.cv, x, y, s, "lua");
        } else if ext == "tsene" {
            super::draw_kind_icon(&mut self.cv, x, y, s, "node");
        } else {
            super::draw_kind_icon(&mut self.cv, x, y, s, "file");
        }
    }

    pub fn draw_files(&mut self) {
        use crate::core::types::Color;
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.fill_rect(0.0, 0.0, w, h, THEME.bg, 0.0);
        let picking = !self.fpick.is_empty();
        if self.fdirty {
            self.fdirty = false;
            self.flist.clear();
            if let Ok(rd) = std::fs::read_dir(self.at(&self.fdir)) {
                for it in rd.flatten() {
                    let nm = it.file_name().to_string_lossy().to_string();
                    if nm.is_empty() || nm.starts_with('.') || ext_of(&nm) == "rgba" {
                        continue;
                    }
                    let md = it.metadata().ok();
                    self.flist.push(Entry {
                        name: nm,
                        dir: md.as_ref().map_or(false, |m| m.is_dir()),
                        size: md.map_or(0, |m| m.len()),
                    });
                }
            }
            self.flist.sort_by(|a, b| {
                b.dir
                    .cmp(&a.dir)
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            if !self.flist.iter().any(|e| e.name == self.fsel) {
                self.fsel.clear();
            }
            self.ffav.clear();
            if let Ok(rd) = std::fs::read_dir(self.at("")) {
                for it in rd.flatten() {
                    let nm = it.file_name().to_string_lossy().to_string();
                    if !nm.starts_with('.') && it.metadata().map_or(false, |m| m.is_dir()) {
                        self.ffav.push(nm);
                    }
                }
            }
            self.ffav.sort();
        }
        let wide = w / u >= 640.0;
        let very_wide = w / u >= 820.0;
        let line = Color::rgb(0x2f2c36);

        // --- заголовок ---
        let (title, sub) = self.pick_title();
        let (title, sub) = (title.to_string(), sub.to_string());
        self.cv.fill_rect(0.0, 0.0, w, 50.0 * u, THEME.panel, 0.0);
        self.cv
            .text(&title, 16.0 * u, 20.0 * u, 17.0 * u, THEME.text, 0);
        self.cv
            .text(&sub, 16.0 * u, 38.0 * u, 11.0 * u, THEME.dim, 0);
        let close = Rect::new(w - 46.0 * u, 7.0 * u, 36.0 * u, 36.0 * u);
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
            18.0 * u,
        );
        let (cx, cy, d) = (close.cx(), close.cy(), 6.0 * u);
        self.cv
            .line(cx - d, cy - d, cx + d, cy + d, 2.0 * u, THEME.text);
        self.cv
            .line(cx - d, cy + d, cx + d, cy - d, 2.0 * u, THEME.text);
        if self.ui.clicked(close) {
            self.close_files();
            return;
        }
        self.cv.fill_rect(0.0, 50.0 * u, w, 1.0, line, 0.0);

        // --- строка пути: ‹ › ↑ [res://…] ⟳ ---
        let mut y = 58.0 * u;
        let bh = 36.0 * u;
        let m = 10.0 * u;
        self.fhist_fix();
        let can_back = self.fhist_i > 0;
        let can_fwd = self.fhist_i + 1 < self.fhist.len();
        let mut x = m;
        if self.nav_btn(Rect::new(x, y, bh, bh), 0, can_back) {
            self.fstep(-1);
        }
        x += bh + 4.0 * u;
        if self.nav_btn(Rect::new(x, y, bh, bh), 1, can_fwd) {
            self.fstep(1);
        }
        x += bh + 4.0 * u;
        if self.nav_btn(Rect::new(x, y, bh, bh), 2, !self.fdir.is_empty()) {
            let up = res::parent_of(&self.fdir);
            self.fgo(up);
        }
        x += bh + 8.0 * u;
        let refresh = Rect::new(w - m - bh, y, bh, bh);
        let pf = Rect::new(x, y, refresh.x - x - 6.0 * u, bh);
        self.cv
            .fill_rect(pf.x, pf.y, pf.w, pf.h, Color::rgb(0x0f0d13), bh * 0.3);
        self.cv.stroke_rect(
            pf.x,
            pf.y,
            pf.w,
            pf.h,
            u,
            if self.ui.held(pf) {
                THEME.acc
            } else {
                THEME.line
            },
            bh * 0.3,
        );
        let shown = format!(
            "res://{}",
            if self.fdir.is_empty() {
                String::new()
            } else {
                format!("{}/", self.fdir)
            }
        );
        let mut folder_icon = Rect::new(pf.x + 9.0 * u, pf.y + 8.0 * u, 20.0 * u, 20.0 * u);
        folder_icon.w = 20.0 * u;
        super::draw_kind_icon(
            &mut self.cv,
            folder_icon.x,
            folder_icon.y,
            folder_icon.w,
            "dir",
        );
        let (head, tail) = shown.split_at(6);
        self.cv
            .text(head, pf.x + 36.0 * u, pf.cy(), 13.5 * u, THEME.dim, 0);
        let hw = self.cv.text_width(head, 13.5 * u);
        self.ui.label(
            &mut self.cv,
            Rect::new(pf.x + 36.0 * u + hw, pf.y, pf.w - 44.0 * u - hw, pf.h),
            tail,
            13.5 * u,
            THEME.acc,
            0,
        );
        if self.ui.clicked(pf) {
            self.ask(
                "fgoto",
                "Перейти в папку (например images/ui)",
                &self.fdir.clone(),
                false,
            );
        }
        if self.nav_btn(refresh, 3, true) {
            self.fdirty = true;
            self.images.forget();
        }
        y += bh + 8.0 * u;

        // --- фильтры и создание ---
        let tools: [(&str, i32); 3] = [
            ("+ Папка", 0),
            ("+ Файл", 1),
            (
                if self.fpick == "sound_el" {
                    "+ Звук"
                } else {
                    "+ Фото"
                },
                2,
            ),
        ];
        let chips = ["Все", "Фото", "Звук", "Lua", "Сцены", "Шрифт"];
        let th = 32.0 * u;
        let tools_inline = w / u >= 640.0;
        let tool_w = 78.0 * u;
        let chips_right = if tools_inline {
            w - m - 3.0 * (tool_w + 4.0 * u)
        } else {
            w - m
        };
        let cw = ((chips_right - m) / chips.len() as f32 - 4.0 * u).min(70.0 * u);
        for (i, c) in chips.iter().enumerate() {
            let r = Rect::new(m + i as f32 * (cw + 4.0 * u), y, cw, th);
            let on = self.ffilter as usize == i;
            self.cv.fill_rect(
                r.x,
                r.y,
                r.w,
                r.h,
                if on {
                    ACC_FILL
                } else {
                    THEME.panel2.alpha(0.7)
                },
                th / 2.0,
            );
            self.ui.label(
                &mut self.cv,
                r.inset(3.0 * u),
                c,
                12.0 * u,
                if on { Color::WHITE } else { THEME.dim },
                1,
            );
            if self.ui.clicked(r) {
                self.ffilter = i as u8;
                self.scroll_f = 0.0;
            }
        }
        let mut tool_hit = [false; 3];
        let ty = if tools_inline { y } else { y + th + 6.0 * u };
        for (i, (name, _)) in tools.iter().enumerate() {
            let r = if tools_inline {
                Rect::new(
                    w - m - (3 - i) as f32 * (tool_w + 4.0 * u) + 4.0 * u,
                    ty,
                    tool_w,
                    th,
                )
            } else {
                let bw = (w - 2.0 * m - 8.0 * u) / 3.0;
                Rect::new(m + i as f32 * (bw + 4.0 * u), ty, bw, th)
            };
            tool_hit[i] = self.ui.button(&mut self.cv, r, name, 0, true, 12.0 * u);
        }
        y += th + if tools_inline { 8.0 * u } else { th + 14.0 * u };
        if tool_hit[0] {
            self.ask("fnewdir", "Новая папка", "", false);
        }
        if tool_hit[1] {
            self.ask(
                "fnewfile",
                "Новый файл (без расширения — .lua)",
                "script.lua",
                false,
            );
        }
        if tool_hit[2] {
            if self.fpick == "sound_el" {
                self.editing = std::mem::take(&mut self.fpick);
                self.files = false;
                let images_dir = format!(":sound:{}", self.pr.paths.sounds);
                self.pending.push(super::Request::Pick {
                    dir: self.dir.clone(),
                    images_dir,
                });
                return;
            }
            self.ask_pick_sys("fphoto");
        }
        self.cv.fill_rect(0.0, y - 4.0 * u, w, 1.0, line, 0.0);

        // --- нижняя панель ---
        let cur_e = self
            .flist
            .iter()
            .find(|e| e.name == self.fsel)
            .map(|e| (e.name.clone(), e.dir));
        let narrow = w / u < 480.0;
        let foot_h = if narrow && picking {
            106.0 * u
        } else {
            58.0 * u
        };
        let foot = Rect::new(0.0, h - foot_h, w, foot_h);
        let body = Rect::new(0.0, y, w, (foot.y - y).max(1.0));
        let side_w = if wide { 150.0 * u } else { 0.0 };
        let prev_w = if very_wide { 230.0 * u } else { 0.0 };
        let list_r = Rect::new(side_w, body.y, w - side_w - prev_w, body.h);

        // боковая панель «Избранное»
        if wide {
            self.cv
                .fill_rect(0.0, body.y, side_w, body.h, Color::rgb(0x100e14), 0.0);
            self.cv
                .fill_rect(side_w - 1.0, body.y, 1.0, body.h, line, 0.0);
            self.cv.text(
                "ИЗБРАННОЕ",
                12.0 * u,
                body.y + 16.0 * u,
                10.0 * u,
                THEME.dim,
                0,
            );
            let mut sy = body.y + 30.0 * u;
            let mut favs: Vec<(String, String)> = vec![("res://".into(), String::new())];
            for d in self.ffav.clone() {
                favs.push((format!("{d}/"), d));
            }
            for (label, dir) in favs {
                let r = Rect::new(6.0 * u, sy, side_w - 12.0 * u, 34.0 * u);
                sy += 36.0 * u;
                if r.y + r.h > body.y + body.h {
                    break;
                }
                let on = self.fdir == dir
                    || (!dir.is_empty() && self.fdir.starts_with(&format!("{dir}/")));
                if on {
                    self.cv
                        .fill_rect(r.x, r.y, r.w, r.h, ACC_FILL.alpha(0.55), 9.0 * u);
                } else if self.ui.held(r) {
                    self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 9.0 * u);
                }
                super::draw_kind_icon(&mut self.cv, r.x + 6.0 * u, r.y + 6.0 * u, 22.0 * u, "dir");
                self.ui.label(
                    &mut self.cv,
                    Rect::new(r.x + 34.0 * u, r.y, r.w - 38.0 * u, r.h),
                    &label,
                    12.5 * u,
                    if on { THEME.text } else { THEME.dim },
                    0,
                );
                if self.ui.clicked(r) {
                    self.fgo(dir);
                }
            }
        }

        // список файлов с фильтром
        let exts: Vec<&str> = match self.ffilter {
            1 => IMG.to_vec(),
            2 => SND.to_vec(),
            3 => vec!["lua"],
            4 => vec!["tsene"],
            5 => FONT.to_vec(),
            _ => Vec::new(),
        };
        let shown_idx: Vec<usize> = (0..self.flist.len())
            .filter(|&i| {
                self.flist[i].dir
                    || exts.is_empty()
                    || exts.contains(&ext_of(&self.flist[i].name).as_str())
            })
            .collect();
        let row_h = 50.0 * u;
        let total = shown_idx.len() as f32 * row_h + 10.0 * u;
        self.ui.scroll(list_r, &mut self.scroll_f, total);
        self.cv.set_clip(list_r.x, list_r.y, list_r.w, list_r.h);
        if shown_idx.is_empty() {
            let msg = if self.flist.is_empty() {
                "Папка пуста"
            } else {
                "Нет файлов этого типа"
            };
            self.ui.label(
                &mut self.cv,
                Rect::new(list_r.x, list_r.y + 28.0 * u, list_r.w, 24.0 * u),
                msg,
                14.0 * u,
                THEME.dim,
                1,
            );
        }
        let mut action: Option<(usize, bool)> = None;
        let mut play_req: Option<String> = None;
        let mut ry = list_r.y + 6.0 * u - self.scroll_f;
        let inside = list_r.contains(self.ui.p.x, self.ui.p.y);
        for &i in &shown_idx {
            let (ename, edir, esize) = (
                self.flist[i].name.clone(),
                self.flist[i].dir,
                self.flist[i].size,
            );
            let y0 = ry;
            ry += row_h;
            if y0 + row_h < list_r.y || y0 > list_r.y + list_r.h {
                continue;
            }
            let ext = ext_of(&ename);
            let is_snd = !edir && SND.contains(&ext.as_str());
            let on = ename == self.fsel;
            let pw = if is_snd { 46.0 * u } else { 0.0 };
            let more = Rect::new(
                list_r.x + list_r.w - 44.0 * u,
                y0 + 2.0 * u,
                38.0 * u,
                row_h - 8.0 * u,
            );
            let r = Rect::new(
                list_r.x + 6.0 * u,
                y0 + 2.0 * u,
                list_r.w - 56.0 * u - pw,
                row_h - 8.0 * u,
            );
            let held = inside && self.ui.held(r);
            self.cv.fill_rect(
                r.x,
                r.y,
                r.w,
                r.h,
                if on {
                    ACC_FILL
                } else if held {
                    THEME.panel2.shade(1.2)
                } else {
                    THEME.panel
                },
                11.0 * u,
            );
            if on {
                self.cv
                    .stroke_rect(r.x, r.y, r.w, r.h, 1.5 * u, THEME.acc.alpha(0.8), 11.0 * u);
            }
            let rel_path = res::join(&self.fdir, &ename);
            let ics = row_h - 18.0 * u;
            let (icx, icy) = (r.x + 8.0 * u, r.y + (r.h - ics) * 0.5);
            self.entry_icon(&rel_path, &ename, edir, icx, icy, ics);
            let mut sw = 0.0;
            if !edir {
                let b = if esize < 1024 {
                    format!("{esize} B")
                } else if esize < 1024 * 1024 {
                    format!("{:.1} KB", esize as f64 / 1024.0)
                } else {
                    format!("{:.1} MB", esize as f64 / 1048576.0)
                };
                sw = 70.0 * u;
                self.ui.label(
                    &mut self.cv,
                    Rect::new(r.x + r.w - sw - 6.0 * u, r.y, sw, r.h),
                    &b,
                    11.5 * u,
                    THEME.dim,
                    2,
                );
            }
            let tx = icx + ics + 10.0 * u;
            let room = (r.x + r.w - sw - 10.0 * u - tx).max(20.0 * u);
            let chars: Vec<char> = ename.chars().collect();
            let mut shown: String = if edir {
                format!("{ename}/")
            } else {
                ename.clone()
            };
            let mut keep = chars.len();
            while keep > 8 && self.cv.text_width(&shown, 14.5 * u) > room {
                keep -= 1;
                let tail = keep / 3;
                shown = chars[..keep - tail]
                    .iter()
                    .chain(['…'].iter())
                    .chain(&chars[chars.len() - tail..])
                    .collect();
            }
            self.ui.label(
                &mut self.cv,
                Rect::new(tx, r.y, room, r.h),
                &shown,
                14.5 * u,
                THEME.text,
                0,
            );
            self.cv
                .fill_rect(more.x, more.y, more.w, more.h, THEME.panel, 11.0 * u);
            self.ui
                .label(&mut self.cv, more, "⋯", 16.0 * u, THEME.dim, 1);
            let pr = Rect::new(r.x + r.w + 4.0 * u, r.y, pw - 6.0 * u, r.h);
            if is_snd {
                let playing = self.fplaying == rel_path;
                self.cv.fill_rect(
                    pr.x,
                    pr.y,
                    pr.w,
                    pr.h,
                    if playing { ACC_FILL } else { THEME.panel },
                    11.0 * u,
                );
                self.ui.label(
                    &mut self.cv,
                    pr,
                    if playing { "■" } else { "▶" },
                    14.0 * u,
                    if playing { Color::WHITE } else { THEME.acc },
                    1,
                );
            }
            if !inside {
                continue;
            }
            if is_snd && self.ui.clicked(pr) {
                play_req = Some(rel_path);
            } else if self.ui.clicked(more) {
                action = Some((i, true));
            } else if self.ui.clicked(r) {
                action = Some((i, false));
            }
        }
        self.cv.reset_clip();
        if total > list_r.h {
            let thb = (list_r.h * list_r.h / total).max(24.0 * u);
            let tyb = list_r.y + (list_r.h - thb) * (self.scroll_f / (total - list_r.h).max(1.0));
            self.cv.fill_rect(
                list_r.x + list_r.w - 4.0 * u,
                tyb,
                3.0 * u,
                thb,
                THEME.dim.alpha(0.4),
                1.5 * u,
            );
        }
        if let Some(p) = play_req {
            if self.fplaying == p {
                self.fplaying.clear();
                self.pending.push(super::Request::Music {
                    cmd: "stop".into(),
                    arg: String::new(),
                    volume: 0.0,
                });
            } else {
                self.fplaying = p.clone();
                self.pending.push(super::Request::Music {
                    cmd: "play".into(),
                    arg: self.at(&p),
                    volume: 1.0,
                });
            }
        }

        // панель предпросмотра
        if very_wide {
            let pr = Rect::new(w - prev_w, body.y, prev_w, body.h);
            self.cv
                .fill_rect(pr.x, pr.y, pr.w, pr.h, Color::rgb(0x100e14), 0.0);
            self.cv.fill_rect(pr.x, pr.y, 1.0, pr.h, line, 0.0);
            self.cv.text(
                "ПРЕДПРОСМОТР",
                pr.x + 14.0 * u,
                pr.y + 16.0 * u,
                10.0 * u,
                THEME.dim,
                0,
            );
            if let Some((name, is_dir)) = &cur_e {
                let rel_path = res::join(&self.fdir, name);
                let box_r = Rect::new(
                    pr.x + 14.0 * u,
                    pr.y + 30.0 * u,
                    pr.w - 28.0 * u,
                    pr.w - 28.0 * u,
                );
                self.cv.fill_rect(
                    box_r.x,
                    box_r.y,
                    box_r.w,
                    box_r.h,
                    Color::rgb(0x0a090d),
                    12.0 * u,
                );
                self.cv
                    .stroke_rect(box_r.x, box_r.y, box_r.w, box_r.h, u, THEME.line, 12.0 * u);
                let mut dims = String::new();
                if !is_dir && IMG.contains(&ext_of(name).as_str()) {
                    let im = self.images.get(&self.at(&rel_path)).clone();
                    if im.w > 0 {
                        let k = ((box_r.w - 16.0 * u) / im.w as f32)
                            .min((box_r.h - 16.0 * u) / im.h as f32);
                        let (dw, dh) = (im.w as f32 * k, im.h as f32 * k);
                        self.cv.blit(
                            &im,
                            box_r.x + (box_r.w - dw) * 0.5,
                            box_r.y + (box_r.h - dh) * 0.5,
                            dw,
                            dh,
                        );
                        dims = format!("{} × {} px", im.w, im.h);
                    }
                } else {
                    let s = 56.0 * u;
                    self.entry_icon(
                        &rel_path,
                        name,
                        *is_dir,
                        box_r.cx() - s / 2.0,
                        box_r.cy() - s / 2.0,
                        s,
                    );
                }
                let mut ly = box_r.y + box_r.h + 20.0 * u;
                self.ui.label(
                    &mut self.cv,
                    Rect::new(pr.x + 14.0 * u, ly - 10.0 * u, pr.w - 28.0 * u, 20.0 * u),
                    name,
                    13.0 * u,
                    THEME.text,
                    0,
                );
                ly += 20.0 * u;
                if !dims.is_empty() {
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(pr.x + 14.0 * u, ly - 10.0 * u, pr.w - 28.0 * u, 18.0 * u),
                        &dims,
                        11.5 * u,
                        THEME.dim,
                        0,
                    );
                    ly += 18.0 * u;
                }
                self.ui.label(
                    &mut self.cv,
                    Rect::new(pr.x + 14.0 * u, ly - 10.0 * u, pr.w - 28.0 * u, 18.0 * u),
                    &format!("res://{rel_path}"),
                    11.0 * u,
                    THEME.acc,
                    0,
                );
            } else {
                self.ui.label(
                    &mut self.cv,
                    Rect::new(pr.x + 10.0 * u, pr.y + 60.0 * u, pr.w - 20.0 * u, 40.0 * u),
                    "Выберите файл",
                    12.5 * u,
                    THEME.dim,
                    1,
                );
            }
        }

        // --- нижняя панель: файл + кнопки ---
        self.cv
            .fill_rect(foot.x, foot.y, foot.w, foot.h, THEME.panel, 0.0);
        self.cv.fill_rect(foot.x, foot.y, foot.w, 1.0, line, 0.0);
        let ni = self.node_idx();
        let mut pressed = -1;
        let (mut path, mut name, mut is_dir) = (String::new(), String::new(), false);
        if let Some((n, d)) = &cur_e {
            name = n.clone();
            is_dir = *d;
            path = res::join(&self.fdir, n);
        }
        if picking {
            let btn_w = if narrow {
                (w - 2.0 * m - 6.0 * u) / 2.0
            } else {
                104.0 * u
            };
            let by = if narrow {
                foot.y + 56.0 * u
            } else {
                foot.y + 9.0 * u
            };
            let ok = Rect::new(w - m - btn_w, by, btn_w, 40.0 * u);
            let cancel = Rect::new(ok.x - btn_w - 6.0 * u, ok.y, btn_w, ok.h);
            let fld = if narrow {
                Rect::new(m, foot.y + 8.0 * u, w - 2.0 * m, 40.0 * u)
            } else {
                Rect::new(m, ok.y, (cancel.x - m - 8.0 * u).max(60.0 * u), ok.h)
            };
            self.cv
                .fill_rect(fld.x, fld.y, fld.w, fld.h, Color::rgb(0x0f0d13), 12.0 * u);
            self.cv
                .stroke_rect(fld.x, fld.y, fld.w, fld.h, u, THEME.line, 12.0 * u);
            if name.is_empty() {
                self.ui.label(
                    &mut self.cv,
                    Rect::new(fld.x + 12.0 * u, fld.y, fld.w - 20.0 * u, fld.h),
                    "Файл: не выбран",
                    12.5 * u,
                    THEME.dim,
                    0,
                );
            } else {
                self.ui.label(
                    &mut self.cv,
                    Rect::new(fld.x + 12.0 * u, fld.y, fld.w - 20.0 * u, fld.h),
                    &format!("res://{path}"),
                    12.5 * u,
                    THEME.acc,
                    0,
                );
            }
            if self
                .ui
                .button(&mut self.cv, cancel, "Отмена", 0, true, 13.0 * u)
            {
                self.close_files();
                return;
            }
            let can = !name.is_empty() && !is_dir;
            if self
                .ui
                .button(&mut self.cv, ok, "Открыть", 1, can, 13.0 * u)
            {
                pressed = 7;
            }
        } else if cur_e.is_some() {
            let ext = ext_of(&name);
            let locked = self.fdir.is_empty() && name == "project.lua";
            let node_dir = self.fdir == "nodes" && is_dir;
            let is_text = !is_dir && !locked && TEXT.contains(&ext.as_str());
            let is_img = !is_dir && IMG.contains(&ext.as_str());
            let mut acts: Vec<(&str, i32, i32)> = Vec::new();
            if is_dir {
                acts.push(("Открыть", 0, 1));
            }
            if is_text {
                acts.push(("Править", 1, 1));
            }
            if is_img {
                acts.push(("В сцену", 2, 1));
            }
            if !is_dir && ext == "lua" {
                acts.push(("К ноде", 6, 1));
                if self.sel.is_some() {
                    acts.push(("К элементу", 3, 1));
                }
            }
            if !locked && !node_dir {
                acts.push(("Имя", 4, 0));
            }
            if !locked {
                acts.push((
                    if self.fdoomed == path {
                        "Точно?"
                    } else {
                        "Удалить"
                    },
                    5,
                    if self.fdoomed == path { 2 } else { 0 },
                ));
            }
            let bw = ((w - 2.0 * m) / acts.len().max(1) as f32).min(130.0 * u);
            let x0 = m;
            for (a, (label, id, style)) in acts.iter().enumerate() {
                if self.ui.button(
                    &mut self.cv,
                    Rect::new(
                        x0 + a as f32 * bw + 2.0 * u,
                        foot.y + 9.0 * u,
                        bw - 4.0 * u,
                        40.0 * u,
                    ),
                    label,
                    *style,
                    true,
                    12.5 * u,
                ) {
                    pressed = *id;
                }
            }
        } else {
            let hint = format!("res://{}  ·  {} эл.", self.fdir, self.flist.len());
            self.ui.label(
                &mut self.cv,
                Rect::new(m, foot.y, w - 2.0 * m, foot.h),
                &hint,
                12.5 * u,
                THEME.dim,
                0,
            );
        }

        if pressed != 5 && pressed >= 0 {
            self.fdoomed.clear();
        }
        match pressed {
            0 => self.fgo(path.clone()),
            1 => self.open_in_editor(&path),
            2 => {
                let im = self.images.get(&self.at(&path)).clone();
                if im.w == 0 {
                    self.note("Нет .rgba - добавьте картинку через + Фото");
                } else if let Some(s) = self
                    .sel
                    .filter(|&s| self.pr.nodes[ni].elems[s].ty == ElemType::Image)
                {
                    self.pr.nodes[ni].elems[s].text = res::res_path(&path);
                    self.save();
                    self.files = false;
                } else {
                    let n = &mut self.pr.nodes[ni];
                    n.elems.push(Element {
                        ty: ElemType::Image,
                        id: n.new_elem_id("image"),
                        text: res::res_path(&path),
                        x: 80.0,
                        y: 60.0,
                        w: 200.0,
                        h: 200.0 * im.h as f32 / im.w as f32,
                        ..Default::default()
                    });
                    self.sel = Some(n.elems.len() - 1);
                    self.save();
                    self.files = false;
                }
            }
            3 | 6 => {
                let to_elem = pressed == 3 && self.sel.is_some();
                let msg = if to_elem {
                    let s = self.sel.unwrap();
                    self.pr.nodes[ni].elems[s].script = path.clone();
                    format!(
                        "Скрипт {} -> {}",
                        res::res_path(&path),
                        self.pr.nodes[ni].elems[s].id
                    )
                } else {
                    self.pr.nodes[ni].script = path.clone();
                    format!(
                        "Скрипт {} -> нода {}",
                        res::res_path(&path),
                        self.pr.nodes[ni].name
                    )
                };
                self.save();
                self.note(&msg);
            }
            4 => self.ask("frename", "Новое имя", &name, false),
            5 => {
                if self.fdoomed == path {
                    let _ = if is_dir {
                        std::fs::remove_dir_all(self.at(&path))
                    } else {
                        std::fs::remove_file(self.at(&path))
                    };
                    let _ = std::fs::remove_file(self.at(&format!("{path}.rgba")));
                    self.fix_refs(&path, "");
                    self.save();
                    self.fdoomed.clear();
                    self.fsel.clear();
                    self.fdirty = true;
                } else {
                    self.fdoomed = path.clone();
                }
            }
            7 => self.pick_done(&path),
            _ => {}
        }

        if let Some((i, only_select)) = action {
            let (nm, dir) = (self.flist[i].name.clone(), self.flist[i].dir);
            let on = nm == self.fsel;
            if only_select {
                self.fsel = nm;
                self.fdoomed.clear();
            } else if dir {
                let to = res::join(&self.fdir, &nm);
                self.fgo(to);
            } else if picking && on {
                let p = res::join(&self.fdir, &nm);
                self.pick_done(&p);
            } else if !picking
                && on
                && TEXT.contains(&ext_of(&nm).as_str())
                && !(self.fdir.is_empty() && nm == "project.lua")
            {
                let p = res::join(&self.fdir, &nm);
                self.open_in_editor(&p);
            } else {
                self.fsel = nm;
                self.fdoomed.clear();
            }
        }
    }
}
