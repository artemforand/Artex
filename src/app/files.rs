//! Файловый менеджер проекта (папка res/).
use super::ui::THEME;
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
    n.rfind('.').map(|k| n[k + 1..].to_lowercase()).unwrap_or_default()
}
const IMG: [&str; 6] = ["png", "jpg", "jpeg", "bmp", "webp", "gif"];
const TEXT: [&str; 7] = ["lua", "txt", "json", "md", "cfg", "ini", "csv"];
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
            let el = Element { ty: ElemType::Image, id: n.new_elem_id("image"), text: path.to_string(), x: 80.0, y: 60.0, w: 200.0, h: 200.0 * h as f32 / w as f32, ..Default::default() };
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
                let (from, to) = (res::join(&self.fdir, &self.fsel), res::join(&self.fdir, val));
                if Path::new(&at(self, &to)).exists() {
                    self.note(&format!("Уже есть: {val}"));
                } else if std::fs::rename(at(self, &from), at(self, &to)).is_err() {
                    self.note("Не удалось переименовать");
                } else {
                    let _ = std::fs::rename(at(self, &format!("{from}.rgba")), at(self, &format!("{to}.rgba")));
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
                let name = if val.contains('.') { val.to_string() } else { format!("{val}.lua") };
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

    pub fn draw_files(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.fill_rect(0.0, 0.0, w, h, THEME.bg, 0.0);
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
                    self.flist.push(Entry { name: nm, dir: md.as_ref().map_or(false, |m| m.is_dir()), size: md.map_or(0, |m| m.len()) });
                }
            }
            self.flist.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.cmp(&b.name)));
            if !self.flist.iter().any(|e| e.name == self.fsel) {
                self.fsel.clear();
            }
        }
        let cols = 5;
        let close_lbl = if self.fpick.is_empty() { "Закрыть" } else { "Отмена" };
        let tools = [(close_lbl, 1, true), ("↑ Вверх", 0, !self.fdir.is_empty()), ("+ Папка", 0, true), ("+ Файл", 0, true), (if self.fpick == "sound_el" { "+ Звук" } else { "+ Фото" }, 0, true)];
        let mut tool_hit = [false; 5];
        for (i, (name, style, on)) in tools.iter().enumerate() {
            let bw = w / cols as f32;
            let r = Rect::new(i as f32 * bw + 2.0 * u, 3.0 * u, bw - 4.0 * u, 38.0 * u);
            tool_hit[i] = self.ui.button(&mut self.cv, r, name, *style, *on, 13.0 * u);
        }
        if tool_hit[0] {
            self.files = false;
            self.fpick.clear();
            if !self.fplaying.is_empty() {
                self.fplaying.clear();
                self.pending.push(super::Request::Music { cmd: "stop".into(), arg: String::new(), volume: 0.0 });
            }
        }
        if tool_hit[4] && self.fpick == "sound_el" {
            tool_hit[4] = false;
            self.editing = std::mem::take(&mut self.fpick);
            self.files = false;
            let images_dir = format!(":sound:{}", self.pr.paths.sounds);
            self.pending.push(super::Request::Pick { dir: self.dir.clone(), images_dir });
        }
        if tool_hit[1] {
            self.fdir = res::parent_of(&self.fdir);
            self.fsel.clear();
            self.fdirty = true;
            self.scroll_f = 0.0;
        }
        if tool_hit[2] {
            self.ask("fnewdir", "Новая папка", "", false);
        }
        if tool_hit[3] {
            self.ask("fnewfile", "Новый файл (без расширения — .lua)", "script.lua", false);
        }
        if tool_hit[4] {
            self.ask_pick_sys("fphoto");
        }
        let mut y = 48.0 * u;
        let cur_e = self.flist.iter().find(|e| e.name == self.fsel).map(|e| (e.name.clone(), e.dir));
        self.ui.label(&mut self.cv, Rect::new(10.0 * u, y, w - 60.0 * u, 22.0 * u), &res::res_path(&self.fdir), 15.0 * u, THEME.acc, 0);
        if let Some((n, false)) = &cur_e {
            if IMG.contains(&ext_of(n).as_str()) {
                let im = self.images.get(&self.at(&res::join(&self.fdir, n))).clone();
                if im.w > 0 {
                    let k = (36.0 * u / im.w as f32).min(36.0 * u / im.h as f32);
                    self.cv.blit(&im, w - 44.0 * u, y - 6.0 * u, im.w as f32 * k, im.h as f32 * k);
                }
            }
        }
        y += 28.0 * u;

        if let Some((name, is_dir)) = cur_e {
            let ext = ext_of(&name);
            let path = res::join(&self.fdir, &name);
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
            if !self.fpick.is_empty() && !is_dir {
                acts.push(("Выбрать", 7, 1));
            } else if is_img {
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
                acts.push((if self.fdoomed == path { "Точно?" } else { "Удалить" }, 5, 2));
            }
            let bw = w / acts.len().max(1) as f32;
            let mut pressed = -1;
            for (a, (label, id, style)) in acts.iter().enumerate() {
                if self.ui.button(&mut self.cv, Rect::new(a as f32 * bw + 3.0 * u, y, bw - 6.0 * u, 38.0 * u), label, *style, true, 13.0 * u) {
                    pressed = *id;
                }
            }
            y += 44.0 * u;
            if pressed != 5 && pressed >= 0 {
                self.fdoomed.clear();
            }
            let ni = self.node_idx();
            match pressed {
                0 => {
                    self.fdir = path.clone();
                    self.fsel.clear();
                    self.fdirty = true;
                    self.scroll_f = 0.0;
                }
                1 => self.open_in_editor(&path),
                2 => {
                    let im = self.images.get(&self.at(&path)).clone();
                    if im.w == 0 {
                        self.note("Нет .rgba - добавьте картинку через + Фото");
                    } else if let Some(s) = self.sel.filter(|&s| self.pr.nodes[ni].elems[s].ty == ElemType::Image) {
                        self.pr.nodes[ni].elems[s].text = res::res_path(&path);
                        self.save();
                        self.files = false;
                    } else {
                        let n = &mut self.pr.nodes[ni];
                        n.elems.push(Element { ty: ElemType::Image, id: n.new_elem_id("image"), text: res::res_path(&path), x: 80.0, y: 60.0, w: 200.0, h: 200.0 * im.h as f32 / im.w as f32, ..Default::default() });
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
                        format!("Скрипт {} -> {}", res::res_path(&path), self.pr.nodes[ni].elems[s].id)
                    } else {
                        self.pr.nodes[ni].script = path.clone();
                        format!("Скрипт {} -> нода {}", res::res_path(&path), self.pr.nodes[ni].name)
                    };
                    self.save();
                    self.note(&msg);
                }
                4 => self.ask("frename", "Новое имя", &name, false),
                5 => {
                    if self.fdoomed == path {
                        let _ = if is_dir { std::fs::remove_dir_all(self.at(&path)) } else { std::fs::remove_file(self.at(&path)) };
                        let _ = std::fs::remove_file(self.at(&format!("{path}.rgba")));
                        self.fix_refs(&path, "");
                        self.save();
                        self.fdoomed.clear();
                        self.fsel.clear();
                        self.fdirty = true;
                    } else {
                        self.fdoomed = path;
                    }
                }
                7 => {
                    let what = std::mem::take(&mut self.fpick);
                    self.files = false;
                    if !self.fplaying.is_empty() {
                        self.fplaying.clear();
                        self.pending.push(super::Request::Music { cmd: "stop".into(), arg: String::new(), volume: 0.0 });
                    }
                    self.result(&what, &res::res_path(&path));
                }
                _ => {}
            }
        }

        let area = Rect::new(0.0, y, w, h - y);
        let row_h = 44.0 * u;
        self.ui.scroll(area, &mut self.scroll_f, self.flist.len() as f32 * row_h + 8.0 * u);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        if self.flist.is_empty() {
            self.ui.label(&mut self.cv, Rect::new(0.0, area.y + 20.0 * u, w, 24.0 * u), "Пусто", 15.0 * u, THEME.dim, 1);
        }
        let mut ry = area.y - self.scroll_f;
        let mut action: Option<(usize, bool)> = None; // (индекс, только выбрать)
        let mut play_req: Option<String> = None;
        let flist_snap: Vec<(String, bool, u64)> = self.flist.iter().map(|e| (e.name.clone(), e.dir, e.size)).collect();
        for (i, (ename, edir, esize)) in flist_snap.iter().enumerate() {
            let ext = ext_of(ename);
            let is_snd = !*edir && SND.contains(&ext.as_str());
            let extra_w = if is_snd { 48.0 * u } else { 0.0 };
            let r = Rect::new(4.0 * u, ry, w - 60.0 * u - extra_w, row_h - 4.0 * u);
            let pr = Rect::new(r.x + r.w + 4.0 * u, ry, 44.0 * u, row_h - 4.0 * u);
            let m = Rect::new(w - 52.0 * u, ry, 48.0 * u, row_h - 4.0 * u);
            ry += row_h;
            if ry < area.y || ry - row_h > area.y + area.h {
                continue;
            }
            let on = *ename == self.fsel;
            self.cv.fill_rect(r.x, r.y, r.w, r.h, if on { crate::app::ui::ACC_FILL } else { THEME.panel2 }, 12.0 * u);
            self.cv.fill_rect(m.x, m.y, m.w, m.h, THEME.panel2, 12.0 * u);
            self.ui.label(&mut self.cv, m, "...", 16.0 * u, THEME.dim, 1);

            let rel_path = res::join(&self.fdir, ename);
            if is_snd {
                let is_playing = self.fplaying == rel_path;
                self.cv.fill_rect(pr.x, pr.y, pr.w, pr.h, if is_playing { crate::app::ui::ACC_FILL } else { THEME.panel2 }, 12.0 * u);
                self.ui.label(&mut self.cv, pr, if is_playing { "■" } else { "▶" }, 15.0 * u, if is_playing { crate::core::types::Color::WHITE } else { THEME.acc }, 1);
            }

            let ics = (row_h - 12.0 * u).max(20.0 * u);
            let icx = r.x + 8.0 * u;
            let icy = r.y + (r.h - ics) * 0.5;
            if *edir {
                super::draw_kind_icon(&mut self.cv, icx, icy, ics, "dir");
            } else if IMG.contains(&ext.as_str()) {
                let im = self.images.get(&self.at(&rel_path)).clone();
                if im.w > 0 && im.h > 0 {
                    let k = (ics / im.w as f32).min(ics / im.h as f32);
                    let dw = im.w as f32 * k;
                    let dh = im.h as f32 * k;
                    self.cv.blit(&im, icx + (ics - dw) * 0.5, icy + (ics - dh) * 0.5, dw, dh);
                } else {
                    super::draw_kind_icon(&mut self.cv, icx, icy, ics, "image");
                }
            } else if FONT.contains(&ext.as_str()) {
                let full_fp = self.at(&rel_path);
                let has_font = if let Some(f) = self.fonts.get(&full_fp) {
                    f.is_some()
                } else {
                    let loaded = std::fs::read(&full_fp).ok().map(crate::gfx::font::Font::load).filter(|f| f.ok());
                    let ok = loaded.is_some();
                    self.fonts.insert(full_fp.clone(), loaded);
                    ok
                };
                self.cv.fill_rect(icx, icy, ics, ics, crate::core::types::Color::rgb(0xec4899), (ics * 0.22).max(2.0));
                if has_font {
                    if let Some(Some(f)) = self.fonts.get_mut(&full_fp) {
                        self.cv.swap_font(f);
                        self.cv.text("Aa", icx + ics * 0.5, icy + ics * 0.5, ics * 0.52, crate::core::types::Color::WHITE, 1);
                        self.cv.swap_font(f);
                    }
                } else {
                    self.cv.text("Aa", icx + ics * 0.5, icy + ics * 0.5, ics * 0.52, crate::core::types::Color::WHITE, 1);
                }
            } else if is_snd {
                super::draw_kind_icon(&mut self.cv, icx, icy, ics, "sound");
            } else if ext == "lua" {
                super::draw_kind_icon(&mut self.cv, icx, icy, ics, "lua");
            } else if ext == "tsene" {
                super::draw_kind_icon(&mut self.cv, icx, icy, ics, "node");
            } else {
                super::draw_kind_icon(&mut self.cv, icx, icy, ics, "file");
            }

            let mut sw = 0.0;
            if !*edir {
                let b = if *esize < 1024 { format!("{} B", esize) } else if *esize < 1024 * 1024 { format!("{:.1} KB", *esize as f64 / 1024.0) } else { format!("{:.1} MB", *esize as f64 / 1048576.0) };
                sw = 74.0 * u;
                self.ui.label(&mut self.cv, Rect::new(r.x + r.w - sw - 6.0 * u, r.y, sw, r.h), &b, 12.0 * u, THEME.dim, 2);
            }
            let tx = icx + ics + 8.0 * u;
            // длинное имя не мельчим, а обрезаем посередине (расширение остаётся видно)
            let room = (r.x + r.w - sw - 10.0 * u - tx).max(20.0 * u);
            let chars: Vec<char> = ename.chars().collect();
            let mut shown: String = chars.iter().collect();
            let mut keep = chars.len();
            while keep > 8 && self.cv.text_width(&shown, 15.0 * u) > room {
                keep -= 1;
                let tail = keep / 3;
                shown = chars[..keep - tail].iter().chain(['…'].iter()).chain(&chars[chars.len() - tail..]).collect();
            }
            self.ui.label(&mut self.cv, Rect::new(tx, r.y, room, r.h), &shown, 15.0 * u, THEME.text, 0);
            if !area.contains(self.ui.p.x, self.ui.p.y) {
                continue;
            }
            if is_snd && self.ui.clicked(pr) {
                play_req = Some(rel_path);
            } else if self.ui.clicked(m) {
                action = Some((i, true));
            } else if self.ui.clicked(r) {
                action = Some((i, false));
            }
        }
        if let Some(p) = play_req {
            if self.fplaying == p {
                self.fplaying.clear();
                self.pending.push(super::Request::Music { cmd: "stop".into(), arg: String::new(), volume: 0.0 });
            } else {
                self.fplaying = p.clone();
                self.pending.push(super::Request::Music { cmd: "play".into(), arg: self.at(&p), volume: 1.0 });
            }
        }
        self.cv.reset_clip();
        if let Some((i, only_select)) = action {
            let (name, dir) = (self.flist[i].name.clone(), self.flist[i].dir);
            let on = name == self.fsel;
            if only_select {
                self.fsel = name;
                self.fdoomed.clear();
            } else if dir {
                self.fdir = res::join(&self.fdir, &name);
                self.fsel.clear();
                self.fdirty = true;
                self.scroll_f = 0.0;
            } else if !self.fpick.is_empty() {
                let p = res::join(&self.fdir, &name);
                let what = std::mem::take(&mut self.fpick);
                self.files = false;
                if !self.fplaying.is_empty() {
                    self.fplaying.clear();
                    self.pending.push(super::Request::Music { cmd: "stop".into(), arg: String::new(), volume: 0.0 });
                }
                self.result(&what, &res::res_path(&p));
            } else if on && TEXT.contains(&ext_of(&name).as_str()) && !(self.fdir.is_empty() && name == "project.lua") {
                let p = res::join(&self.fdir, &name);
                self.open_in_editor(&p);
            } else {
                self.fsel = name;
                self.fdoomed.clear();
            }
        }
    }
}
