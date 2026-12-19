//! Предпросмотр проекта на разных устройствах (телефон, планшет, ТВ...).
//! Только для просмотра: в проект ничего не сохраняется и элементы не двигаются.
use super::*;

pub struct Dev {
    pub name: &'static str,
    /// Пропорции экрана. Для устройств, которые поворачиваются (телефон, планшет), это портрет (w < h),
    /// для остальных (ТВ, монитор) — как есть, всегда альбомная ориентация.
    pub w: f32,
    pub h: f32,
    pub rotates: bool,
}

pub const DEVICES: &[Dev] = &[
    Dev { name: "Моё устройство", w: 0.0, h: 0.0, rotates: true },
    Dev { name: "Телефон 20:9", w: 9.0, h: 20.0, rotates: true },
    Dev { name: "Телефон 16:9", w: 9.0, h: 16.0, rotates: true },
    Dev { name: "Планшет 16:10", w: 10.0, h: 16.0, rotates: true },
    Dev { name: "Планшет 4:3", w: 3.0, h: 4.0, rotates: true },
    Dev { name: "Складной раскрытый 6:5", w: 5.0, h: 6.0, rotates: true },
    Dev { name: "Монитор 16:10", w: 16.0, h: 10.0, rotates: false },
    Dev { name: "Телевизор 16:9", w: 16.0, h: 9.0, rotates: false },
    Dev { name: "Ультраширокий 21:9", w: 21.0, h: 9.0, rotates: false },
];

impl App {
    pub fn preview_on(&self) -> bool {
        self.preview_dev > 0 && self.preview_dev < DEVICES.len()
    }

    pub fn preview_name(&self) -> &'static str {
        DEVICES[self.preview_dev.min(DEVICES.len() - 1)].name
    }

    /// Идёт запуск проекта в «рамке» выбранного устройства.
    pub fn sim_active(&self) -> bool {
        self.playing && !self.bot_screen && self.preview_on()
    }

    /// Размеры (пропорции) экрана выбранного устройства для ориентации `o`.
    pub fn dev_wh(&self, o: Orientation) -> (f32, f32) {
        if !self.preview_on() {
            return (self.cv.w as f32, self.cv.h as f32);
        }
        let d = &DEVICES[self.preview_dev];
        if !d.rotates {
            return (d.w, d.h);
        }
        let land = match o {
            Orientation::Landscape => true,
            Orientation::Portrait => false,
            Orientation::Auto => self.preview_rot,
        };
        if land {
            (d.h, d.w)
        } else {
            (d.w, d.h)
        }
    }

    /// Прямоугольник «экрана устройства» внутри настоящего экрана на время запуска.
    pub(super) fn preview_view(&self, w: f32, h: f32, o: Orientation) -> Rect {
        let u = self.ui.u;
        let (dw, dh) = self.dev_wh(o);
        let avail = Rect::new(22.0 * u, 58.0 * u, w - 44.0 * u, h - 84.0 * u);
        let k = (avail.w / dw).min(avail.h / dh);
        let (vw, vh) = (dw * k, dh * k);
        Rect::new(
            avail.x + (avail.w - vw) / 2.0,
            avail.y + (avail.h - vh) / 2.0,
            vw,
            vh,
        )
    }

    pub fn dev_rot_visible(&self) -> bool {
        self.preview_on()
            && DEVICES[self.preview_dev].rotates
            && self.eff_orientation() == Orientation::Auto
    }

    /// Кнопка «⋮» (её можно перетаскивать). По умолчанию — слева вверху, справа у консоли свой угол.
    pub fn dev_dots_rect(&self) -> Rect {
        let u = self.ui.u;
        let s = 44.0 * u;
        let (x, y) = if self.dev_pos.0.is_nan() {
            (8.0 * u, 8.0 * u)
        } else {
            self.dev_pos
        };
        Rect::new(
            x.clamp(0.0, (self.g.w - s).max(0.0)),
            y.clamp(0.0, (self.g.h - s).max(0.0)),
            s,
            s,
        )
    }

    fn dev_menu_rect(&self) -> Rect {
        let u = self.ui.u;
        let rows = DEVICES.len() + 2 + self.dev_rot_visible() as usize;
        let h = (rows as f32 * 40.0 + 56.0) * u;
        let w = (self.g.w - 32.0 * u).min(380.0 * u);
        let h = h.min(self.g.h - 24.0 * u);
        Rect::new((self.g.w - w) / 2.0, (self.g.h - h) / 2.0, w, h)
    }

    /// Касание относится к кнопке «⋮» или её меню (пока меню открыто — ко всему экрану).
    pub fn dev_hit(&self, x: f32, y: f32) -> bool {
        self.dev_menu || self.dev_dots_rect().contains(x, y)
    }

    /// Рамка устройства вокруг запущенной игры: корпус, вырез камеры у телефонов, подставка у ТВ.
    pub(super) fn draw_device_frame(&mut self) {
        let (v, u) = (self.g.view, self.ui.u);
        let d = &DEVICES[self.preview_dev.min(DEVICES.len() - 1)];
        let tv = !d.rotates;
        let phone = d.rotates && d.w.min(d.h) / d.w.max(d.h) < 0.6;
        let body = Color::rgb(0x2b2833);
        let edge = Color::rgb(0x4a4558);
        let b = if tv { 7.0 } else if phone { 9.0 } else { 14.0 } * u;
        let r = if tv { 6.0 } else if phone { 26.0 } else { 18.0 } * u;
        self.cv.identity();
        self.cv.reset_clip();
        self.cv
            .stroke_rect(v.x - b, v.y - b, v.w + 2.0 * b, v.h + 2.0 * b, b, body, r);
        self.cv.stroke_rect(
            v.x - b,
            v.y - b,
            v.w + 2.0 * b,
            v.h + 2.0 * b,
            1.5 * u,
            edge,
            r,
        );
        if phone {
            // вырез под камеру
            self.cv.fill_circle(v.x + v.w / 2.0, v.y + 12.0 * u, 5.0 * u, Color::rgb(0x0b0a0e));
        }
        if tv {
            let (cx, by) = (v.x + v.w / 2.0, v.y + v.h + b);
            self.cv
                .fill_rect(cx - 28.0 * u, by, 56.0 * u, 8.0 * u, body, 2.0 * u);
            self.cv
                .fill_rect(cx - 44.0 * u, by + 8.0 * u, 88.0 * u, 4.0 * u, edge, 2.0 * u);
        }
    }

    /// Кнопка «⋮» поверх игры + меню выбора устройства.
    pub(super) fn draw_device_dots(&mut self) {
        let u = self.ui.u;
        let r = self.dev_dots_rect();
        // перетаскивание: палец, начавший на кнопке и ушедший дальше порога
        let p = self.ui.p;
        if !self.dev_menu && !self.dev_drag && p.down && r.contains(p.sx, p.sy) && p.travel > 8.0 * u {
            self.dev_drag = true;
        }
        if self.dev_drag && p.down {
            let s = r.w;
            self.dev_pos = (
                (p.x - s / 2.0).clamp(0.0, (self.g.w - s).max(0.0)),
                (p.y - s / 2.0).clamp(0.0, (self.g.h - s).max(0.0)),
            );
        }
        let r = self.dev_dots_rect();
        let was_drag = self.dev_drag;
        let on = self.preview_on() || self.dev_menu;
        let base = if on { ui::ACC_FILL } else { Color::rgba(0x141218, 170) };
        let held = self.ui.held(r) || was_drag;
        self.cv.fill_rect(
            r.x,
            r.y,
            r.w,
            r.h,
            if held { base.shade(1.3) } else { base },
            r.h / 2.0,
        );
        self.cv
            .stroke_rect(r.x, r.y, r.w, r.h, u, Color::rgba(0xffffff, 60), r.h / 2.0);
        for k in -1..=1 {
            self.cv
                .fill_circle(r.cx(), r.y + r.h / 2.0 + k as f32 * 9.0 * u, 2.6 * u, THEME.text);
        }
        if !self.dev_menu && !was_drag && self.ui.clicked(r) {
            self.dev_menu = true;
            self.ui.consume_click();
        }
        if !p.down {
            self.dev_drag = false;
        }
        if self.dev_menu {
            self.draw_device_menu();
        }
    }

    fn draw_device_menu(&mut self) {
        let u = self.ui.u;
        let (w, h) = (self.g.w, self.g.h);
        self.cv.fill_rect(0.0, 0.0, w, h, Color::rgba(0x000000, 150), 0.0);
        let m = self.dev_menu_rect();
        self.cv.fill_rect(m.x, m.y, m.w, m.h, THEME.panel, 16.0 * u);
        self.cv
            .stroke_rect(m.x, m.y, m.w, m.h, u, Color::rgba(0xffffff, 40), 16.0 * u);
        self.ui.label(
            &mut self.cv,
            Rect::new(m.x + 16.0 * u, m.y + 8.0 * u, m.w - 32.0 * u, 36.0 * u),
            "Устройство для просмотра",
            15.0 * u,
            THEME.text,
            0,
        );
        let mut y = m.y + 48.0 * u;
        let mut pick: Option<usize> = None;
        for (i, d) in DEVICES.iter().enumerate() {
            let rr = Rect::new(m.x + 8.0 * u, y, m.w - 16.0 * u, 36.0 * u);
            let sel = i == self.preview_dev;
            if sel {
                self.cv.fill_rect(rr.x, rr.y, rr.w, rr.h, ui::ACC_FILL, 10.0 * u);
            } else if self.ui.held(rr) {
                self.cv.fill_rect(rr.x, rr.y, rr.w, rr.h, THEME.panel2, 10.0 * u);
            }
            self.ui.label(
                &mut self.cv,
                Rect::new(rr.x + 12.0 * u, rr.y, rr.w - 24.0 * u, rr.h),
                d.name,
                14.0 * u,
                THEME.text,
                0,
            );
            if self.ui.clicked(rr) {
                pick = Some(i);
            }
            y += 40.0 * u;
        }
        if self.dev_rot_visible() {
            let rr = Rect::new(m.x + 8.0 * u, y, m.w - 16.0 * u, 36.0 * u);
            let t = if self.preview_rot { "Поворот: альбомная" } else { "Поворот: портретная" };
            if self.ui.held(rr) {
                self.cv.fill_rect(rr.x, rr.y, rr.w, rr.h, THEME.panel2, 10.0 * u);
            }
            self.ui.label(
                &mut self.cv,
                Rect::new(rr.x + 12.0 * u, rr.y, rr.w - 24.0 * u, rr.h),
                t,
                14.0 * u,
                THEME.acc,
                0,
            );
            if self.ui.clicked(rr) {
                self.preview_rot = !self.preview_rot;
                self.ui.consume_click();
            }
            y += 40.0 * u;
        }
        // спрятать «⋮» и консоль, чтобы они не мешали играть (вернуть — «Назад»)
        {
            let rr = Rect::new(m.x + 8.0 * u, y, m.w - 16.0 * u, 36.0 * u);
            if self.ui.held(rr) {
                self.cv.fill_rect(rr.x, rr.y, rr.w, rr.h, THEME.panel2, 10.0 * u);
            }
            self.ui.label(
                &mut self.cv,
                Rect::new(rr.x + 12.0 * u, rr.y, rr.w - 24.0 * u, rr.h),
                "Скрыть «⋮» и консоль (вернуть: Назад)",
                14.0 * u,
                THEME.acc,
                0,
            );
            if self.ui.clicked(rr) {
                self.hud_hidden = true;
                self.play_con = false;
                self.dev_menu = false;
                self.ui.consume_click();
                return;
            }
        }
        if let Some(i) = pick {
            self.preview_dev = i;
            self.dev_menu = false;
            self.ui.consume_click();
        } else if self.ui.clicked(Rect::new(0.0, 0.0, w, h)) && !m.contains(self.ui.p.x, self.ui.p.y) {
            self.dev_menu = false; // тап мимо меню
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Pf;
    impl Platform for Pf {
        fn size(&mut self) -> (i32, i32) {
            (720, 1600)
        }
        fn poll(&mut self) -> Option<Ev> {
            None
        }
        fn present(&mut self, _: &[u32], _: i32, _: i32) {}
        fn request(&mut self, _: Request) {}
        fn poll_result(&mut self) -> Option<(char, String)> {
            None
        }
        fn set_state(&mut self, _: Orientation, _: bool) {}
        fn now(&self) -> f64 {
            1.0
        }
        fn sleep_frame(&mut self) {}
    }

    fn app(name: &str) -> App {
        let root = std::env::temp_dir().join(format!("pn_dev_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = root.join("g");
        std::fs::create_dir_all(&p).unwrap();
        save_project(&Project::blank(p.to_str().unwrap(), "g"));
        let mut a = App::new(root.to_str().unwrap());
        a.open(p.to_str().unwrap());
        a
    }

    fn aspect(r: Rect) -> f32 {
        r.w / r.h
    }

    #[test]
    fn editor_scene_does_not_depend_on_preview_device() {
        let mut a = app("editor");
        a.pr.orientation = Orientation::Auto;
        a.frame(&mut Pf);
        let before = (a.g.vw, a.g.vh);
        let file = std::fs::read_to_string(format!("{}/project.lua", a.dir)).unwrap();
        a.preview_dev = 4; // планшет 4:3
        a.frame(&mut Pf);
        a.frame(&mut Pf);
        assert_eq!((a.g.vw, a.g.vh), before, "сцена в редакторе не должна менять форму");
        let after = std::fs::read_to_string(format!("{}/project.lua", a.dir)).unwrap();
        assert_eq!(file, after, "предпросмотр не должен менять проект");
    }

    #[test]
    fn play_uses_device_shaped_view() {
        for (idx, want) in [(4usize, 3.0 / 4.0), (7, 16.0 / 9.0), (8, 21.0 / 9.0), (1, 9.0 / 20.0)] {
            let mut a = app("play");
            a.pr.orientation = Orientation::Portrait;
            a.preview_dev = idx;
            let id = a.pr.nodes[0].id.clone();
            a.play.start(&a.pr, &id);
            a.playing = true;
            a.frame(&mut Pf);
            let v = a.g.view;
            // телефон 20:9 в портретном проекте — портрет, а ТВ всегда альбомный
            let expect = if DEVICES[idx].rotates { DEVICES[idx].w / DEVICES[idx].h } else { want };
            assert!((aspect(v) - expect).abs() < 0.01, "{}: {} vs {}", DEVICES[idx].name, aspect(v), expect);
            assert!(v.x >= 0.0 && v.y >= 0.0 && v.x + v.w <= 720.0 && v.y + v.h <= 1600.0);
        }
    }

    #[test]
    fn rotating_device_follows_landscape_project() {
        let mut a = app("rot");
        a.pr.orientation = Orientation::Landscape;
        a.preview_dev = 4;
        let id = a.pr.nodes[0].id.clone();
        a.play.start(&a.pr, &id);
        a.playing = true;
        a.frame(&mut Pf);
        assert!(aspect(a.g.view) > 1.0, "планшет должен повернуться в альбом");
    }

    #[test]
    fn real_device_by_default() {
        let mut a = app("real");
        a.playing = true;
        a.frame(&mut Pf);
        assert_eq!((a.g.view.w, a.g.view.h), (720.0, 1600.0));
        assert!(!a.sim_active());
    }

    struct PfE(std::collections::VecDeque<Ev>);
    impl Platform for PfE {
        fn size(&mut self) -> (i32, i32) {
            (720, 1600)
        }
        fn poll(&mut self) -> Option<Ev> {
            self.0.pop_front()
        }
        fn present(&mut self, _: &[u32], _: i32, _: i32) {}
        fn request(&mut self, _: Request) {}
        fn poll_result(&mut self) -> Option<(char, String)> {
            None
        }
        fn set_state(&mut self, _: Orientation, _: bool) {}
        fn now(&self) -> f64 {
            1.0
        }
        fn sleep_frame(&mut self) {}
    }

    fn playing_app(name: &str) -> (App, PfE) {
        let mut a = app(name);
        let id = a.pr.nodes[0].id.clone();
        a.play.start(&a.pr, &id);
        a.playing = true;
        let mut pf = PfE(Default::default());
        for _ in 0..3 {
            a.frame(&mut pf);
        }
        (a, pf)
    }

    fn touch(a: &mut App, pf: &mut PfE, act: u8, x: f32, y: f32) {
        pf.0.push_back(Ev::Touch(0, act, x, y));
        a.frame(pf);
        a.frame(pf);
    }

    #[test]
    fn dots_open_menu_and_pick_device() {
        let (mut a, mut pf) = playing_app("menu");
        let r = a.dev_dots_rect();
        touch(&mut a, &mut pf, 0, r.cx(), r.y + r.h / 2.0);
        touch(&mut a, &mut pf, 1, r.cx(), r.y + r.h / 2.0);
        assert!(a.dev_menu, "тап по «⋮» должен открыть меню");
        let m = a.dev_menu_rect();
        let u = a.ui.u;
        let (x, y) = (m.cx(), m.y + 48.0 * u + 4.0 * 40.0 * u + 18.0 * u);
        touch(&mut a, &mut pf, 0, x, y);
        touch(&mut a, &mut pf, 1, x, y);
        assert_eq!(a.preview_dev, 4);
        assert!(!a.dev_menu);
        a.frame(&mut pf);
        assert!(a.sim_active());
    }

    #[test]
    fn dots_can_be_dragged_without_opening_menu() {
        let (mut a, mut pf) = playing_app("drag");
        let r = a.dev_dots_rect();
        let (x0, y0) = (r.cx(), r.y + r.h / 2.0);
        touch(&mut a, &mut pf, 0, x0, y0);
        for k in 1..=10 {
            touch(&mut a, &mut pf, 2, x0 + 30.0 * k as f32, y0 + 60.0 * k as f32);
        }
        touch(&mut a, &mut pf, 1, x0 + 300.0, y0 + 600.0);
        assert!(!a.dev_menu, "перетаскивание не должно открывать меню");
        let r2 = a.dev_dots_rect();
        assert!((r2.cx() - (x0 + 300.0)).abs() < 2.0 && (r2.y + r2.h / 2.0 - (y0 + 600.0)).abs() < 2.0);
    }

    #[test]
    fn hide_menu_row_hides_dots_and_console() {
        let mut a = app("hide");
        a.playing = true;
        a.dev_menu = true;
        a.hud_hidden = false;
        assert!(a.con_hit(a.dev_dots_rect().cx(), a.dev_dots_rect().cy()));
        a.hud_hidden = true;
        assert!(!a.con_hit(a.dev_dots_rect().cx(), a.dev_dots_rect().cy()));
        let b = a.con_button_rect();
        assert!(!a.con_hit(b.cx(), b.cy()));
    }

    #[test]
    fn external_py_becomes_project_once() {
        let mut a = app("pyext");
        let f = std::path::Path::new(&a.root).join("ext_dir");
        std::fs::create_dir_all(&f).unwrap();
        let py = f.join("tool.py");
        std::fs::write(&py, "print(1)\n").unwrap();
        let py = py.to_string_lossy().to_string();
        a.register_py_ext(&py);
        a.register_py_ext(&py);
        let d = format!("{}/tool", a.root);
        assert_eq!(App::py_link(&d).as_deref(), Some(py.as_str()));
        assert!(std::path::Path::new(&format!("{d}/project.lua")).exists());
        assert!(std::path::Path::new(&format!("{d}/bot.json")).exists());
        assert!(!std::path::Path::new(&format!("{}/tool_2", a.root)).exists());
    }
}
