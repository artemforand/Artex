//! Экран Telegram-бота: кнопки должны нажиматься, а состояние — совпадать с Java-стороной.
use pocketnodes::app::App;
use pocketnodes::core::types::Orientation;
use pocketnodes::platform::{Ev, Platform, Request};
use std::collections::VecDeque;

struct Pf {
    ev: VecDeque<Ev>,
    res: VecDeque<(char, String)>,
    pub reqs: Vec<Request>,
    t: f64,
}

impl Platform for Pf {
    fn size(&mut self) -> (i32, i32) {
        (720, 1600)
    }
    fn poll(&mut self) -> Option<Ev> {
        self.ev.pop_front()
    }
    fn present(&mut self, _: &[u32], _: i32, _: i32) {}
    fn request(&mut self, r: Request) {
        self.reqs.push(r);
    }
    fn poll_result(&mut self) -> Option<(char, String)> {
        self.res.pop_front()
    }
    fn set_state(&mut self, _: Orientation, _: bool) {}
    fn now(&self) -> f64 {
        self.t
    }
    fn sleep_frame(&mut self) {}
    fn pace(&mut self, _: f64) {}
}

fn setup(name: &str) -> (App, Pf) {
    let root = std::env::temp_dir().join(format!("pn_bot_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let p = root.join("bot");
    std::fs::create_dir_all(&p).unwrap();
    pocketnodes::scene::io::save_project(&pocketnodes::scene::Project::blank(
        p.to_str().unwrap(),
        "bot",
    ));
    std::fs::write(p.join("bot.json"), "{}").unwrap();
    std::fs::write(p.join("bot.py"), "TOKEN = 'x'\n").unwrap();
    let mut app = App::new(root.to_str().unwrap());
    app.open(p.to_str().unwrap());
    let pf = Pf {
        ev: VecDeque::new(),
        res: VecDeque::new(),
        reqs: Vec::new(),
        t: 1.0,
    };
    (app, pf)
}

fn frames(app: &mut App, pf: &mut Pf, n: usize) {
    for _ in 0..n {
        pf.t += 0.05;
        app.frame(pf);
    }
}

fn tap(app: &mut App, pf: &mut Pf, x: f32, y: f32) {
    // как делает Android: только Ev::Touch (мультитач)
    pf.ev.push_back(Ev::Touch(0, 0, x, y));
    frames(app, pf, 2);
    pf.ev.push_back(Ev::Touch(0, 1, x, y));
    frames(app, pf, 3);
}

fn py_actions(pf: &Pf) -> Vec<String> {
    pf.reqs
        .iter()
        .filter_map(|r| match r {
            Request::Python { action, .. } => Some(action.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn stop_button_works_on_bot_screen_from_editor() {
    let (mut app, mut pf) = setup("stop");
    app.bot_running = true;
    app.bot_screen = true;
    app.playing = true;
    frames(&mut app, &mut pf, 3);
    let (w, h, u) = (720.0, 1600.0, app.ui.u);
    // правая половина нижней строки кнопок = «Остановить»
    tap(&mut app, &mut pf, w * 0.75, h - 48.0 * u - 76.0 * u + 24.0 * u);
    assert!(!app.bot_running, "кнопка «Остановить» не нажалась");
    assert!(py_actions(&pf).contains(&"bot_stop".to_string()));
}
