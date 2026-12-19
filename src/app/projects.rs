//! Менеджер проектов в стиле Godot: иконка, имя, путь, панель действий.
use super::*;

pub(super) struct Card {
    stamp: Option<std::time::SystemTime>,
    name: String,
    info: String,
    icon: String,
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
            }
        }
        Err(_) => Card {
            stamp,
            name: folder,
            info: "не читается project.lua".into(),
            icon: String::new(),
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

        let (cv, ui) = (&mut self.cv, &self.ui);
        let (w, h, u) = (cv.w as f32, cv.h as f32, ui.u);
        cv.identity();
        cv.reset_clip();
        cv.clear(THEME.bg);
        let bw = (w - 16.0 * u).min(520.0 * u);
        let x = (w - bw) / 2.0;
        cv.fill_rect(0.0, 0.0, w, 52.0 * u, THEME.panel, 0.0);
        ui.label(
            cv,
            Rect::new(x, 0.0, bw - 120.0 * u, 52.0 * u),
            "Менеджер проектов",
            18.0 * u,
            THEME.text,
            0,
        );
        let new_project = ui.button(
            cv,
            Rect::new(x + bw - 112.0 * u, 8.0 * u, 112.0 * u, 36.0 * u),
            "+ Создать",
            1,
            true,
            13.0 * u,
        ) && selected.is_none()
            && !self.new_proj_open;
        if !self.message.is_empty() {
            ui.label(
                cv,
                Rect::new(x, 54.0 * u, bw, 16.0 * u),
                &self.message,
                12.0 * u,
                THEME.danger,
                0,
            );
        }

        let gap = 10.0 * u;
        let cw = (bw - gap) / 2.0;
        let ch = 156.0 * u;
        let sheet = selected.is_some();
        let area = Rect::new(x, 72.0 * u, bw, (h - 80.0 * u).max(1.0));
        if !sheet {
            ui.scroll(
                area,
                &mut self.scroll_m,
                ((list.len() + 1) / 2) as f32 * (ch + gap),
            );
        }
        cv.set_clip(area.x, area.y, area.w, area.h);
        if list.is_empty() {
            ui.label(
                cv,
                Rect::new(area.x, area.y, area.w, 60.0 * u),
                "Нет проектов. Нажмите «+ Создать».",
                13.0 * u,
                THEME.dim,
                1,
            );
        }
        let mut open = None;
        for (n, path) in list.iter().enumerate() {
            let card = &self.proj_cache[path];
            let r = Rect::new(
                x + (n % 2) as f32 * (cw + gap),
                area.y - self.scroll_m + (n / 2) as f32 * (ch + gap),
                cw,
                ch,
            );
            let key = path.to_string_lossy().to_string();
            cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel, 16.0 * u);
            let s = 80.0 * u;
            let (ix, iy) = (r.cx() - s / 2.0, r.y + 14.0 * u);
            let img = (!card.icon.is_empty())
                .then(|| self.images.get(&card.icon))
                .filter(|i| i.w > 0 && i.h > 0);
            match img {
                Some(im) => cv.blit(&im, ix, iy, s, s),
                None => {
                    cv.fill_rect(ix, iy, s, s, crate::app::ui::ACC_FILL, 16.0 * u);
                    let letter: String = card
                        .name
                        .chars()
                        .take(1)
                        .flat_map(char::to_uppercase)
                        .collect();
                    ui.label(
                        cv,
                        Rect::new(ix, iy, s, s),
                        &letter,
                        34.0 * u,
                        Color::WHITE,
                        1,
                    );
                }
            }
            ui.label(
                cv,
                Rect::new(r.x + 8.0 * u, r.y + 102.0 * u, r.w - 16.0 * u, 22.0 * u),
                &card.name,
                15.0 * u,
                THEME.text,
                1,
            );
            ui.label(
                cv,
                Rect::new(r.x + 8.0 * u, r.y + 128.0 * u, r.w - 16.0 * u, 16.0 * u),
                &card.info,
                11.0 * u,
                THEME.dim,
                1,
            );
            let dots = Rect::new(r.x + r.w - 36.0 * u, r.y, 36.0 * u, 40.0 * u);
            for k in -1..=1 {
                cv.fill_ellipse(
                    dots.cx(),
                    dots.cy() + k as f32 * 5.0 * u,
                    1.8 * u,
                    1.8 * u,
                    THEME.dim,
                );
            }
            if !sheet && area.contains(ui.p.x, ui.p.y) {
                if ui.clicked(dots) {
                    self.proj_sel = key;
                    self.doomed.clear();
                } else if ui.clicked(r) {
                    open = Some(key);
                }
            }
        }
        cv.reset_clip();

        // меню действий снизу
        let confirm = sheet && self.doomed == self.proj_sel;
        let mut hit = None;
        if let Some(p) = &selected {
            cv.overlay(Color::rgba(0, 150));
            let names = [
                "Запустить",
                "Сменить иконку",
                "Дублировать",
                if confirm {
                    "Точно удалить?"
                } else {
                    "Удалить"
                },
            ];
            let top = h - 260.0 * u;
            cv.fill_rect(0.0, top, w, 260.0 * u, THEME.panel, 28.0 * u);
            ui.label(
                cv,
                Rect::new(x, top + 8.0 * u, bw, 28.0 * u),
                &self.proj_cache[p].name,
                16.0 * u,
                THEME.text,
                1,
            );
            for (i, n) in names.iter().enumerate() {
                let r = Rect::new(x, top + (44.0 + i as f32 * 52.0) * u, bw, 44.0 * u);
                if ui.button(
                    cv,
                    r,
                    n,
                    if i == 3 && confirm { 2 } else { 0 },
                    true,
                    14.0 * u,
                ) {
                    hit = Some(i);
                }
            }
            if ui.clicked(Rect::new(0.0, 0.0, w, top)) {
                self.proj_sel.clear();
                self.doomed.clear();
            }
        }

        if let (Some(i), Some(p)) = (hit, selected) {
            let key = self.proj_sel.clone();
            if i == 2 {
                match duplicate(&p) {
                    Ok(_) => self.proj_sel.clear(),
                    Err(e) => self.message = format!("Не удалось скопировать: {e}"),
                }
            } else if i == 3 {
                if confirm {
                    self.remove_project_dir(&p);
                    self.proj_cache.remove(&p);
                    self.proj_sel.clear();
                    self.doomed.clear();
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
        if self.new_proj_open {
            let mut action = 0u8;
            let pw = (w - 28.0 * u).min(420.0 * u);
            let ph = 264.0 * u;
            let bx = Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
            self.cv.overlay(Color::rgba(0, 185));
            self.cv
                .fill_rect(bx.x, bx.y, bx.w, bx.h, THEME.panel, 16.0 * u);
            self.cv
                .stroke_rect(bx.x, bx.y, bx.w, bx.h, u, THEME.acc.alpha(0.4), 16.0 * u);
            let m = 14.0 * u;
            self.ui.label(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 10.0 * u, bx.w - 2.0 * m, 28.0 * u),
                "Новый проект",
                16.0 * u,
                THEME.text,
                1,
            );
            let st_txt = if self.py_status.is_empty() {
                "Python скачается сам при первом запуске скрипта"
            } else {
                self.py_status.as_str()
            };
            self.ui.label(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 38.0 * u, bx.w - 2.0 * m, 18.0 * u),
                st_txt,
                11.0 * u,
                THEME.dim,
                1,
            );
            let bw2 = bx.w - 2.0 * m;
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 66.0 * u, bw2, 42.0 * u),
                "Приложение / Игра (Lua)",
                1,
                true,
                13.0 * u,
            ) {
                action = 1;
            }
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 116.0 * u, bw2, 42.0 * u),
                "Telegram-бот (Python)",
                1,
                true,
                13.0 * u,
            ) {
                action = 2;
            }
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 164.0 * u, bw2, 42.0 * u),
                "Открыть .py по пути",
                1,
                true,
                13.0 * u,
            ) {
                action = 4;
            }
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 214.0 * u, bw2, 36.0 * u),
                "Отмена",
                0,
                true,
                12.5 * u,
            ) {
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
    }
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
