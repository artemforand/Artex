//! Платформа без экрана: сценарий касаний из файла и скриншоты в PNG.
//! Формат строк (PN_SCRIPT=файл):
//!   <кадр> tap X Y | down X Y | move X Y | up X Y
//!   <кадр> res <вид> <текст с \n>      (ответ системного диалога: T, I, B)
//!   <кадр> shot <имя.png> | end
use super::{Ev, Platform, Request};
use crate::core::types::Orientation;
use std::collections::VecDeque;

struct Cmd {
    frame: u64,
    name: String,
    rest: String,
}

pub struct Headless {
    pub w: i32,
    pub h: i32,
    pub frame: u64,
    cmds: Vec<Cmd>,
    events: VecDeque<Ev>,
    results: VecDeque<(char, String)>,
    later: Vec<(u64, Ev)>,
    fed: Option<u64>,
    pub requests: Vec<Request>,
    pub orientation: Orientation,
    pub out_dir: String,
    done: bool,
    last: (Vec<u32>, i32, i32),
}

impl Headless {
    pub fn new(w: i32, h: i32, script: &str, out_dir: &str) -> Headless {
        let mut cmds = Vec::new();
        for line in script.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut it = line.splitn(3, ' ');
            let (Some(f), Some(n)) = (it.next(), it.next()) else {
                continue;
            };
            if let Ok(frame) = f.parse() {
                cmds.push(Cmd {
                    frame,
                    name: n.to_string(),
                    rest: it.next().unwrap_or("").to_string(),
                });
            }
        }
        Headless {
            w,
            h,
            frame: 0,
            cmds,
            events: VecDeque::new(),
            results: VecDeque::new(),
            later: Vec::new(),
            fed: None,
            requests: Vec::new(),
            orientation: Orientation::Landscape,
            out_dir: out_dir.into(),
            done: false,
            last: (Vec::new(), 0, 0),
        }
    }

    fn feed(&mut self) {
        if self.fed == Some(self.frame) {
            return;
        }
        self.fed = Some(self.frame);
        let frame = self.frame;
        for c in self.cmds.iter().filter(|c| c.frame == frame) {
            let nums: Vec<f32> = c
                .rest
                .split_whitespace()
                .filter_map(|v| v.parse().ok())
                .collect();
            let xy = (
                nums.first().copied().unwrap_or(0.0),
                nums.get(1).copied().unwrap_or(0.0),
            );
            match c.name.as_str() {
                "tap" => {
                    self.events.push_back(Ev::Down(xy.0, xy.1));
                    self.later.push((frame + 2, Ev::Up(xy.0, xy.1)));
                }
                "down" => self.events.push_back(Ev::Down(xy.0, xy.1)),
                "move" => self.events.push_back(Ev::Move(xy.0, xy.1)),
                "up" => self.events.push_back(Ev::Up(xy.0, xy.1)),
                "res" => {
                    let kind = c.rest.chars().next().unwrap_or('T');
                    let text: String = c
                        .rest
                        .chars()
                        .skip(2)
                        .collect::<String>()
                        .replace("\\n", "\n");
                    self.results.push_back((kind, text));
                }
                _ => {}
            }
        }
        let due: Vec<Ev> = self
            .later
            .iter()
            .filter(|(f, _)| *f == frame)
            .map(|(_, e)| *e)
            .collect();
        self.later.retain(|(f, _)| *f != frame);
        self.events.extend(due);
    }
}

impl Platform for Headless {
    fn size(&mut self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn poll(&mut self) -> Option<Ev> {
        self.feed();
        self.events.pop_front()
    }
    fn skipped(&mut self) {
        let (px, w, h) = std::mem::take(&mut self.last);
        self.present(&px, w, h);
    }
    fn present(&mut self, px: &[u32], w: i32, h: i32) {
        self.last = (px.to_vec(), w, h);
        let frame = self.frame;
        for c in self.cmds.iter().filter(|c| c.frame == frame) {
            match c.name.as_str() {
                "shot" => {
                    let path = format!("{}/{}", self.out_dir, c.rest);
                    let _ = crate::gfx::png::save(&path, px, w as usize, h as usize);
                }
                "end" => self.done = true,
                _ => {}
            }
        }
        self.frame += 1;
    }
    fn request(&mut self, r: Request) {
        eprintln!("[frame {}] REQUEST {:?}", self.frame, r);
        self.requests.push(r);
    }
    fn poll_result(&mut self) -> Option<(char, String)> {
        self.feed();
        self.results.pop_front()
    }
    fn set_state(&mut self, orientation: Orientation, _back: bool) {
        self.orientation = orientation;
    }
    fn now(&self) -> f64 {
        self.frame as f64 / 60.0
    }
    fn sleep_frame(&mut self) {}
    fn pace(&mut self, _secs: f64) {}
    fn running(&self) -> bool {
        !self.done && self.frame < 100_000
    }
}
