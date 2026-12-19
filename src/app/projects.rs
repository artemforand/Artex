//! Менеджер проектов в стиле Godot: иконка, имя, путь, панель действий.
use super::*;

pub(super) struct Card {
    stamp: Option<std::time::SystemTime>,
    name: String,
    info: String,
    icon: String,
    py: bool,
}

fn read_card(dir: &std::path::Path, stamp: Option<std::time::SystemTime>) -> Card {
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    match load_project(&dir.to_string_lossy()) {
        Ok(p) => {
            let rel = res::rel(&p.app_icon);
            let icon = if rel.is_empty() || !res::safe(&rel) {
                String::new()
            } else {
                dir.join(rel).to_string_lossy().to_string()
            };
            let py = App::py_link(&dir.to_string_lossy()).is_some() || dir.join("bot.json").exists();
            let info = if let Some(link) = App::py_link(&dir.to_string_lossy()) {
                let f = std::path::Path::new(&link)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                format!("Python-скрипт: {f}")
            } else if dir.join("bot.json").exists() {
                format!("Telegram-бот (Python)  v{}", p.effective_version())
            } else {
                format!("{}  v{}", p.effective_app_name(), p.effective_version())
            };
            Card {
                stamp,
                name: folder,
                info,
                icon,
                py,
            }
        }
        Err(_) => Card {
            stamp,
            name: folder,
            info: "не читается project.lua".into(),
            icon: String::new(),
            py: false,
        },
    }
}

/// Копия папки проекта под свободным именем «имя_copy», «имя_copy2»…
fn duplicate(src: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    fn copy(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            let target = to.join(e.file_name());
            if e.file_type()?.is_dir() {
                copy(&e.path(), &target)?;
            } else if e.file_type()?.is_file() {
                std::fs::copy(e.path(), target)?;
            }
        }
        Ok(())
    }
    let base = format!("{}_copy", src.to_string_lossy());
    let dst = (1..)
        .map(|i| {
            std::path::PathBuf::from(if i == 1 {
                base.clone()
            } else {
                format!("{base}{i}")
            })
        })
        .find(|p| !p.exists())
        .unwrap();
    copy(src, &dst)?;
    Ok(dst)
}

impl App {
    pub(super) fn draw_menu(&mut self) {
        let mut list: Vec<std::path::PathBuf> = std::fs::read_dir(&self.root)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.join("project.lua").exists())
                    .collect()
            })
            .unwrap_or_default();
        list.sort();
        for p in &list {
            let stamp = std::fs::metadata(p.join("project.lua"))
                .and_then(|m| m.modified())
                .ok();
            if self.proj_cache.get(p).map_or(true, |c| c.stamp != stamp) {
                self.proj_cache.insert(p.clone(), read_card(p, stamp));
            }
        }
        let selected = list
            .iter()
            .find(|p| p.to_string_lossy() == self.proj_sel.as_str())
            .cloned();
        let total = list.len();
        let q = self.proj_query.to_lowercase();
        let filter = self.proj_filter;
        let shown: Vec<std::path::PathBuf> = list
            .iter()
            .filter(|p| {
                let c = &self.proj_cache[*p];
                (q.is_empty() || c.name.to_lowercase().contains(&q))
                    && match filter {
                        1 => !c.py,
                        2 => c.py,
                        _ => true,
                    }
            })
            .cloned()
            .collect();

        // --- таймеры анимаций ---
        let dt = self.dt.min(0.05);
        if self.now - self.menu_seen > 0.4 {
            self.menu_t = 0.0;
            self.sheet_t = 0.0;
            self.dlg_t = 0.0;
        }
        self.menu_seen = self.now;
        self.menu_t = (self.menu_t + dt / 1.2).min(1.0);
        let step = |v: f32, on: bool| -> f32 {
            if on {
                (v + dt / 0.30).min(1.0)
            } else {
                (v - dt / 0.22).max(0.0)
            }
        };
        self.sheet_t = step(self.sheet_t, selected.is_some());
        self.dlg_t = step(self.dlg_t, self.new_proj_open);
        if selected.is_some() {
            self.sheet_key = self.proj_sel.clone();
        }
        let animating = self.menu_t < 1.0
            || (self.sheet_t > 0.0 && self.sheet_t < 1.0)
            || (self.dlg_t > 0.0 && self.dlg_t < 1.0)
            || (selected.is_none() && self.sheet_t > 0.0)
            || (!self.new_proj_open && self.dlg_t > 0.0);
        if animating {
            self.busy_until = self.now + 0.1;
        }
        let elapsed = self.menu_t * 1.2;

        let (w, h, u) = (self.cv.w as f32, self.cv.h as f32, self.ui.u);
        self.cv.identity();
        self.cv.reset_clip();
        self.cv.clear(THEME.bg);
        self.ui.enabled = true;
        let modal = selected.is_some() || self.sheet_t > 0.0 || self.new_proj_open || self.dlg_t > 0.0;
        let bw = (w - 32.0 * u).min(560.0 * u);
        let x = (w - bw) / 2.0;

        // --- заголовок ---
        self.cv.text("Проекты", x + 4.0 * u, 40.0 * u, 30.0 * u, THEME.text, 0);
        let (sub, sub_col) = if !self.message.is_empty() {
            (self.message.clone(), THEME.danger)
        } else if !q.is_empty() || filter != 0 {
            (format!("Найдено: {}", shown.len()), THEME.dim)
        } else {
            (format!("{} {}", total, plural_projects(total)), THEME.dim)
        };
        self.ui.label(
            &mut self.cv,
            Rect::new(x + 4.0 * u, 62.0 * u, bw - 8.0 * u, 22.0 * u),
            &sub,
            13.0 * u,
            sub_col,
            0,
        );

        // --- поиск ---
        let sr = Rect::new(x, 96.0 * u, bw, 52.0 * u);
        let sbg = if self.ui.pressed_tap(sr) && !modal {
            THEME.high.mix(THEME.text, 0.08)
        } else {
            THEME.high
        };
        self.cv.fill_rect(sr.x, sr.y, sr.w, sr.h, sbg, sr.h / 2.0);
        self.ui.icon_search(&mut self.cv, sr.x + 28.0 * u, sr.cy(), THEME.dim);
        let (stxt, scol) = if self.proj_query.is_empty() {
            ("Поиск проектов".to_string(), THEME.dim)
        } else {
            (self.proj_query.clone(), THEME.text)
        };
        let clear_r = Rect::new(sr.x + sr.w - 52.0 * u, sr.y, 52.0 * u, sr.h);
        let has_q = !self.proj_query.is_empty();
        self.ui.label(
            &mut self.cv,
            Rect::new(sr.x + 52.0 * u, sr.y, sr.w - if has_q { 108.0 } else { 68.0 } * u, sr.h),
            &stxt,
            15.0 * u,
            scol,
            0,
        );
        if has_q {
            self.ui.icon_close(&mut self.cv, clear_r.cx(), clear_r.cy(), THEME.dim);
        }
        if !modal {
            if has_q && self.ui.clicked(clear_r) {
                self.proj_query.clear();
                self.scroll_m = 0.0;
            } else if self.ui.clicked(sr) {
                let cur = self.proj_query.clone();
                self.ask("proj_search", "Поиск проектов", &cur, false);
            }
        }

        // --- фильтры (chips) ---
        let mut cx = x;
        let cy = 162.0 * u;
        for (i, label) in ["Все", "Игры", "Python"].iter().enumerate() {
            let sel = filter as usize == i;
            let tw = self.cv.text_width(label, 13.5 * u);
            let cw = tw + 32.0 * u + if sel { 22.0 * u } else { 0.0 };
            let r = Rect::new(cx, cy, cw, 36.0 * u);
            cx += cw + 8.0 * u;
            let tint = if sel { ui::ON_SEC_CONT } else { THEME.dim };
            if sel {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, ui::SEC_CONT, 10.0 * u);
            } else {
                self.cv.stroke_rect(r.x, r.y, r.w, r.h, u, THEME.outline.alpha(0.7), 10.0 * u);
            }
            if self.ui.pressed_tap(r) && !modal {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, tint.alpha(0.10), 10.0 * u);
            }
            let tx0 = if sel { r.x + 38.0 * u } else { r.x + 16.0 * u };
            if sel {
                let (ix, iy) = (r.x + 21.0 * u, r.cy());
                self.cv.line(ix - 5.0 * u, iy, ix - 1.5 * u, iy + 3.5 * u, 2.0 * u, tint);
                self.cv.line(ix - 1.5 * u, iy + 3.5 * u, ix + 5.0 * u, iy - 4.0 * u, 2.0 * u, tint);
            }
            self.cv.text(label, tx0, r.cy(), 13.5 * u, tint, 0);
            if !modal && self.ui.clicked(r) {
                self.proj_filter = i as u8;
                self.scroll_m = 0.0;
            }
        }

        // --- сетка карточек ---
        let gap = 14.0 * u;
        let cw = (bw - gap) / 2.0;
        let th = cw * 0.68;
        let ch = th + 56.0 * u;
        let vgap = 10.0 * u;
        let top_y = 210.0 * u;
        let area = Rect::new(x - 4.0 * u, top_y, bw + 8.0 * u, (h - top_y).max(1.0));
        if !modal {
            let rows = (shown.len() + 1) / 2;
            self.ui.scroll(
                area,
                &mut self.scroll_m,
                rows as f32 * (ch + vgap) + 110.0 * u,
            );
        }
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        if shown.is_empty() {
            let (t1, t2) = if total == 0 {
                ("Пока нет проектов", "Нажмите «Создать», чтобы начать")
            } else {
                ("Ничего не найдено", "Измените запрос или фильтр")
            };
            let cyy = area.y + 90.0 * u;
            self.cv.fill_circle(w / 2.0, cyy, 38.0 * u, THEME.high);
            self.ui.icon_search(&mut self.cv, w / 2.0, cyy, THEME.dim);
            self.cv.text(t1, w / 2.0, cyy + 66.0 * u, 17.0 * u, THEME.text, 1);
            self.cv.text(t2, w / 2.0, cyy + 92.0 * u, 13.0 * u, THEME.dim, 1);
        }
        let mut open = None;
        let mut sheet_pick: Option<String> = None;
        for (n, path) in shown.iter().enumerate() {
            let (name, info, icon, py) = {
                let c = &self.proj_cache[path];
                (c.name.clone(), c.info.clone(), c.icon.clone(), c.py)
            };
            let r = Rect::new(
                x + (n % 2) as f32 * (cw + gap),
                top_y + 4.0 * u - self.scroll_m + (n / 2) as f32 * (ch + vgap),
                cw,
                ch,
            );
            if r.y > h || r.y + r.h < top_y {
                continue;
            }
            // появление: снизу вверх с задержкой по порядку
            let ti = ((elapsed - 0.05 * n.min(8) as f32) / 0.38).clamp(0.0, 1.0);
            let e = ui::ease_out(ti);
            let held = !modal && self.ui.pressed_tap(Rect::new(r.x, r.y, r.w, th));
            let sc = if held { 0.96 } else { 1.0 };
            self.cv.set_transform(
                sc,
                r.cx() * (1.0 - sc),
                r.cy() * (1.0 - sc) + (1.0 - e) * 30.0 * u,
            );
            let fd = |c: Color| c.mix(THEME.bg, 1.0 - e);
            let (c1, c2) = cover_colors(&name);
            self.cv.fill_gradient(r.x, r.y, r.w, th, fd(c1), fd(c2), 20.0 * u);
            let s = th * 0.52;
            let (ix, iy) = (r.cx() - s / 2.0, r.y + (th - s) / 2.0);
            let img = (!icon.is_empty())
                .then(|| self.images.get(&icon))
                .filter(|i| i.w > 0 && i.h > 0);
            match img {
                Some(im) => self.cv.blit_alpha(&im, ix, iy, s, s, e),
                None => {
                    let letter: String = name
                        .chars()
                        .take(1)
                        .flat_map(char::to_uppercase)
                        .collect();
                    self.cv.text(&letter, r.cx(), r.y + th / 2.0, 46.0 * u, fd(Color::WHITE.alpha(0.92)), 1);
                }
            }
            if py {
                let bt = "Python";
                let bwid = self.cv.text_width(bt, 11.0 * u) + 18.0 * u;
                self.cv.fill_rect(r.x + 10.0 * u, r.y + 10.0 * u, bwid, 22.0 * u, fd(Color::rgba(0x000000, 110)), 11.0 * u);
                self.cv.text(bt, r.x + 19.0 * u, r.y + 21.0 * u, 11.0 * u, fd(Color::WHITE), 0);
            }
            let ty = r.y + th;
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 4.0 * u, ty + 8.0 * u, r.w - 44.0 * u, 22.0 * u),
                &name,
                15.0 * u,
                fd(THEME.text),
                0,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 4.0 * u, ty + 31.0 * u, r.w - 44.0 * u, 18.0 * u),
                &info,
                11.5 * u,
                fd(THEME.dim),
                0,
            );
            let dots = Rect::new(r.x + r.w - 40.0 * u, ty + 2.0 * u, 40.0 * u, 52.0 * u);
            if !modal && self.ui.pressed_tap(dots) {
                self.cv.fill_circle(dots.cx(), dots.y + 26.0 * u, 18.0 * u, THEME.text.alpha(0.12));
            }
            for k in -1..=1 {
                self.cv.fill_circle(
                    dots.cx(),
                    dots.y + 26.0 * u + k as f32 * 5.5 * u,
                    1.9 * u,
                    fd(THEME.dim),
                );
            }
            self.cv.identity();
            self.cv.set_clip(area.x, area.y, area.w, area.h);
            if !modal && area.contains(self.ui.p.sx, self.ui.p.sy) {
                let key = path.to_string_lossy().to_string();
                if self.ui.clicked(dots) {
                    sheet_pick = Some(key);
                } else if self.ui.clicked(Rect::new(r.x, r.y, r.w, ch)) {
                    open = Some(key);
                }
            }
        }
        self.cv.reset_clip();
        if let Some(k) = sheet_pick {
            self.proj_sel = k;
            self.doomed.clear();
        }

        // --- кнопка «Создать» (extended FAB) ---
        let fab_in = ui::ease_out_back(((elapsed - 0.35) / 0.4).clamp(0.0, 1.0));
        let fab_s = fab_in * (1.0 - self.sheet_t.max(self.dlg_t));
        let fab = Rect::new(x + bw - 156.0 * u, h - 24.0 * u - 56.0 * u, 156.0 * u, 56.0 * u);
        let mut new_project = false;
        if fab_s > 0.02 {
            let held = !modal && self.ui.held(fab);
            self.cv.set_transform(fab_s, fab.cx() * (1.0 - fab_s), fab.cy() * (1.0 - fab_s));
            self.cv.shadow(fab.x, fab.y + 4.0 * u, fab.w, fab.h, 18.0 * u, 16.0 * u, Color::rgba(0, 130));
            let bg = if held { THEME.acc.mix(ui::ON_ACC, 0.12) } else { THEME.acc };
            self.cv.fill_rect(fab.x, fab.y, fab.w, fab.h, bg, 18.0 * u);
            self.ui.icon_plus(&mut self.cv, fab.x + 34.0 * u, fab.cy(), ui::ON_ACC);
            self.cv.text("Создать", fab.x + 58.0 * u, fab.cy(), 16.0 * u, ui::ON_ACC, 0);
            self.cv.identity();
            new_project = !modal && fab_s > 0.9 && self.ui.clicked(fab);
        }

        // --- нижний лист действий ---
        let confirm = selected.is_some() && self.doomed == self.proj_sel;
        let mut hit = None;
        if self.sheet_t > 0.0 {
            let e = ui::ease_out(self.sheet_t);
            self.cv.overlay(Color::rgba(0, (170.0 * e) as u8));
            let key = std::path::PathBuf::from(&self.sheet_key);
            let (name, info, icon) = self
                .proj_cache
                .get(&key)
                .map(|c| (c.name.clone(), c.info.clone(), c.icon.clone()))
                .unwrap_or_default();
            let sh_h = 340.0 * u;
            let top = h - sh_h * e;
            self.cv.fill_rect_corners(0.0, top, w, sh_h + 40.0 * u, THEME.high, [28.0 * u, 28.0 * u, 0.0, 0.0]);
            self.cv.fill_rect(w / 2.0 - 16.0 * u, top + 10.0 * u, 32.0 * u, 4.0 * u, THEME.outline.alpha(0.6), 2.0 * u);
            // шапка: обложка + имя
            let (c1, c2) = cover_colors(&name);
            let ic = Rect::new(x, top + 30.0 * u, 48.0 * u, 48.0 * u);
            self.cv.fill_gradient(ic.x, ic.y, ic.w, ic.h, c1, c2, 14.0 * u);
            let img = (!icon.is_empty())
                .then(|| self.images.get(&icon))
                .filter(|i| i.w > 0 && i.h > 0);
            match img {
                Some(im) => self.cv.blit(&im, ic.x + 8.0 * u, ic.y + 8.0 * u, 32.0 * u, 32.0 * u),
                None => {
                    let l: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
                    self.cv.text(&l, ic.cx(), ic.cy(), 22.0 * u, Color::WHITE, 1);
                }
            }
            self.ui.label(
                &mut self.cv,
                Rect::new(x + 64.0 * u, top + 30.0 * u, bw - 64.0 * u, 26.0 * u),
                &name,
                18.0 * u,
                THEME.text,
                0,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(x + 64.0 * u, top + 56.0 * u, bw - 64.0 * u, 22.0 * u),
                &info,
                12.0 * u,
                THEME.dim,
                0,
            );
            self.cv.fill_rect(x, top + 90.0 * u, bw, u, THEME.line, 0.0);
            let rows: [(&str, &str, bool); 4] = [
                ("▶", "Запустить", false),
                ("✎", "Сменить иконку", false),
                ("❐", "Дублировать", false),
                ("✕", if confirm { "Точно удалить? Нажмите ещё раз" } else { "Удалить" }, true),
            ];
            for (i, (glyph, label, danger)) in rows.iter().enumerate() {
                let r = Rect::new(x - 8.0 * u, top + (98.0 + i as f32 * 58.0) * u, bw + 16.0 * u, 54.0 * u);
                if *danger && confirm {
                    self.cv.fill_rect(r.x, r.y, r.w, r.h, ui::DANGER_FILL.alpha(0.45), 16.0 * u);
                } else if self.ui.pressed_tap(r) && selected.is_some() {
                    self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.text.alpha(0.08), 16.0 * u);
                }
                let (bg, fg) = if *danger {
                    (ui::DANGER_FILL, ui::ON_ERR_CONT)
                } else {
                    (ui::SEC_CONT, ui::ON_SEC_CONT)
                };
                self.cv.fill_circle(r.x + 36.0 * u, r.cy(), 20.0 * u, bg);
                self.cv.text(glyph, r.x + 36.0 * u, r.cy(), 17.0 * u, fg, 1);
                self.ui.label(
                    &mut self.cv,
                    Rect::new(r.x + 70.0 * u, r.y, r.w - 86.0 * u, r.h),
                    label,
                    15.5 * u,
                    if *danger { THEME.danger } else { THEME.text },
                    0,
                );
                if selected.is_some() && self.sheet_t > 0.9 && self.ui.clicked(r) {
                    hit = Some(i);
                }
            }
            if selected.is_some() && self.ui.clicked(Rect::new(0.0, 0.0, w, top)) {
                self.proj_sel.clear();
                self.doomed.clear();
            }
        }

        if let (Some(i), Some(p)) = (hit, selected) {
            let key = self.proj_sel.clone();
            if i == 2 {
                match duplicate(&p) {
                    Ok(_) => {
                        self.proj_sel.clear();
                        self.note("Проект скопирован");
                    }
                    Err(e) => self.message = format!("Не удалось скопировать: {e}"),
                }
            } else if i == 3 {
                if confirm {
                    self.remove_project_dir(&p);
                    self.proj_cache.remove(&p);
                    self.proj_sel.clear();
                    self.doomed.clear();
                    self.note("Проект удалён");
                } else {
                    self.doomed = key;
                }
            } else {
                self.proj_sel.clear();
                self.open(&key);
                // open() мог не справиться: тогда остаёмся в менеджере
                if self.dir == key {
                    if i == 0 {
                        if self.is_py_project() {
                            self.start_bot();
                        } else {
                            self.playing = true;
                            let pr = self.pr.clone();
                            let start = pr.start.clone();
                            self.play.start(&pr, &start);
                        }
                    } else {
                        self.ask_pick("ps_app_icon");
                    }
                }
            }
        }
        if let Some(p) = open {
            self.open(&p);
        }
        if new_project {
            self.new_proj_open = true;
            self.ui.consume_click();
            self.pending.push(Request::Python {
                action: "status".into(),
                arg: String::new(),
                dir: self.root.clone(),
            });
        }

        // --- диалог «Новый проект» ---
        if self.dlg_t > 0.0 {
            let e = ui::ease_out(self.dlg_t);
            let live = self.new_proj_open && self.dlg_t > 0.9;
            let mut action = 0u8;
            let pw = (w - 40.0 * u).min(380.0 * u);
            let ph = 352.0 * u;
            let bx = Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
            self.cv.overlay(Color::rgba(0, (185.0 * e) as u8));
            let s = 0.88 + 0.12 * ui::ease_out_back(self.dlg_t).min(1.04);
            self.cv.set_transform(s, bx.cx() * (1.0 - s), bx.cy() * (1.0 - s) + (1.0 - e) * 20.0 * u);
            self.ui.enabled = live;
            self.cv.shadow(bx.x, bx.y + 6.0 * u, bx.w, bx.h, 28.0 * u, 24.0 * u, Color::rgba(0, 120));
            self.cv.fill_rect(bx.x, bx.y, bx.w, bx.h, THEME.high, 28.0 * u);
            let m = 24.0 * u;
            self.cv.text("Новый проект", bx.x + m, bx.y + 40.0 * u, 22.0 * u, THEME.text, 0);
            let st_txt = if self.py_status.is_empty() {
                "Python скачается сам при первом запуске скрипта"
            } else {
                self.py_status.as_str()
            };
            self.ui.label(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 62.0 * u, bx.w - 2.0 * m, 20.0 * u),
                st_txt,
                11.5 * u,
                THEME.dim,
                0,
            );
            let opts: [(&str, &str, &str, u8); 3] = [
                ("▣", "Приложение / игра", "Редактор нод и Lua", 1),
                ("✈", "Telegram-бот", "Python", 2),
                ("≡", "Открыть .py по пути", "Скрипт из памяти устройства", 4),
            ];
            for (i, (glyph, t, sup, act)) in opts.iter().enumerate() {
                let r = Rect::new(bx.x + 12.0 * u, bx.y + (96.0 + i as f32 * 64.0) * u, bx.w - 24.0 * u, 60.0 * u);
                if self.ui.pressed_tap(r) && live {
                    self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.text.alpha(0.08), 16.0 * u);
                }
                self.cv.fill_circle(r.x + 28.0 * u, r.cy(), 20.0 * u, ui::ACC_FILL);
                self.cv.text(glyph, r.x + 28.0 * u, r.cy(), 17.0 * u, Color::rgb(0xeaddff), 1);
                self.ui.label(
                    &mut self.cv,
                    Rect::new(r.x + 62.0 * u, r.y + 8.0 * u, r.w - 70.0 * u, 24.0 * u),
                    t,
                    15.5 * u,
                    THEME.text,
                    0,
                );
                self.ui.label(
                    &mut self.cv,
                    Rect::new(r.x + 62.0 * u, r.y + 32.0 * u, r.w - 70.0 * u, 20.0 * u),
                    sup,
                    12.0 * u,
                    THEME.dim,
                    0,
                );
                if self.ui.clicked(r) {
                    action = *act;
                }
            }
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + bx.w - m - 100.0 * u, bx.y + bx.h - 60.0 * u, 100.0 * u, 40.0 * u),
                "Отмена",
                3,
                true,
                14.5 * u,
            ) {
                action = 3;
            }
            self.cv.identity();
            self.ui.enabled = true;
            if live && self.ui.clicked(Rect::new(0.0, 0.0, w, h)) && !bx.contains(self.ui.p.x, self.ui.p.y) {
                action = 3;
            }
            if action != 0 {
                self.ui.consume_click();
                self.new_proj_open = false;
            }
            match action {
                1 => {
                    self.new_proj_type = 0;
                    self.ask("newproject", "Название проекта", &Self::blank_name(), false);
                }
                2 => {
                    self.new_proj_type = 1;
                    self.ask("newproject", "Название бота", &Self::blank_name(), false);
                }
                4 => {
                    // список папок и .py файлов; в диалоге есть кнопка «Путь...» для ввода вручную
                    self.editing = "py_open".to_string();
                    self.pending.push(Request::Pick {
                        dir: "/storage/emulated/0/Download".into(),
                        images_dir: ":pyfile".into(),
                    });
                }
                _ => {}
            }
        }
        self.ui.enabled = true;
        self.draw_toast();
    }
}

fn plural_projects(n: usize) -> &'static str {
    match (n % 10, n % 100) {
        (_, 11..=14) => "проектов",
        (1, _) => "проект",
        (2..=4, _) => "проекта",
        _ => "проектов",
    }
}

/// Цвета обложки проекта: зависят от имени, чтобы у каждого проекта был свой.
fn cover_colors(name: &str) -> (Color, Color) {
    const P: [(u32, u32); 6] = [
        (0x7e67c8, 0x4f378b),
        (0x1f8a8a, 0x0b5557),
        (0xc25a63, 0x8a2f39),
        (0x4d8b3a, 0x2a5a1a),
        (0x2f7fc4, 0x14518a),
        (0xc7822f, 0x8a5311),
    ];
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (a, b) = P[h as usize % P.len()];
    (Color::rgb(a), Color::rgb(b))
}

#[cfg(test)]
mod tests {
    #[test]
    fn duplicate_keeps_files_and_picks_free_name() {
        let root = std::env::temp_dir().join(format!("pn_dup_{}", std::process::id()));
        let src = root.join("game");
        std::fs::create_dir_all(src.join("images")).unwrap();
        std::fs::write(src.join("images/a.png"), b"x").unwrap();
        let a = super::duplicate(&src).unwrap();
        let b = super::duplicate(&src).unwrap();
        assert_eq!(a, root.join("game_copy"));
        assert_eq!(b, root.join("game_copy2"));
        assert_eq!(std::fs::read(b.join("images/a.png")).unwrap(), b"x");
        std::fs::remove_dir_all(root).unwrap();
    }
}
