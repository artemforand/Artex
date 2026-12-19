use std::sync::Mutex;

/// Уровень строки консоли (как в панели «Вывод» Godot).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub level: Level,
    pub text: String,
    /// Секунды с начала работы программы.
    pub t: f32,
    /// Сколько раз подряд повторилась такая же строка.
    pub count: u32,
}

static LINES: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static START: Mutex<Option<std::time::Instant>> = Mutex::new(None);
const MAX_LINES: usize = 500;

fn now() -> f32 {
    let mut s = START.lock().unwrap();
    s.get_or_insert_with(std::time::Instant::now)
        .elapsed()
        .as_secs_f32()
}

fn write_native(prio: i32, msg: &str) {
    #[cfg(target_os = "android")]
    {
        extern "C" {
            fn __android_log_write(
                prio: i32,
                tag: *const std::os::raw::c_char,
                text: *const std::os::raw::c_char,
            ) -> i32;
        }
        let t = std::ffi::CString::new(msg.replace('\0', "")).unwrap();
        unsafe { __android_log_write(prio, b"PocketNodes\0".as_ptr() as *const _, t.as_ptr()) };
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = prio;
        eprintln!("[pn] {msg}");
    }
}

fn bump(level: Level, msg: &str) {
    if let Ok(mut l) = LINES.lock() {
        if let Some(last) = l.last_mut() {
            if last.level == level && last.text == msg {
                last.count += 1;
            }
        }
    }
}

fn push(level: Level, msg: &str) {
    if level != Level::Info {
        if let Ok(l) = LINES.lock() {
            if l.last()
                .map_or(false, |e| e.level == level && e.text == msg)
            {
                drop(l);
                bump(level, msg);
                return;
            }
        }
    }
    write_native(
        match level {
            Level::Info => 4,
            Level::Warn => 5,
            Level::Error => 6,
        },
        msg,
    );
    let t = now();
    if let Ok(mut l) = LINES.lock() {
        l.push(Entry {
            level,
            text: msg.to_string(),
            t,
            count: 1,
        });
        let n = l.len();
        if n > MAX_LINES {
            l.drain(0..n - MAX_LINES);
        }
    }
}

/// Обычный вывод (`print` из Lua): в logcat/stderr и в консоль редактора.
pub fn log(msg: &str) {
    push(Level::Info, msg);
}
pub fn log_warn(msg: &str) {
    push(Level::Warn, msg);
}
/// Ошибка: в консоль (красным), а не на экран игры.
pub fn log_err(msg: &str) {
    push(Level::Error, msg);
}

pub fn entries() -> Vec<Entry> {
    LINES.lock().map(|l| l.clone()).unwrap_or_default()
}
pub fn count() -> usize {
    LINES.lock().map(|l| l.len()).unwrap_or(0)
}
pub fn error_count() -> usize {
    LINES
        .lock()
        .map(|l| {
            l.iter()
                .filter(|e| e.level == Level::Error)
                .map(|e| e.count as usize)
                .sum()
        })
        .unwrap_or(0)
}
pub fn clear() {
    if let Ok(mut l) = LINES.lock() {
        l.clear();
    }
}

#[macro_export]
macro_rules! logf {
    ($($a:tt)*) => { $crate::core::log::log(&format!($($a)*)) };
}
