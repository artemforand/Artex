//! Android: приложение живёт в потоке, запущенном из Java (MainActivity) через JNI.
//! Java рисует готовый кадр в Bitmap, передаёт касания и показывает системные диалоги
//! (текст, полноэкранный Lua-редактор, выбор картинки). Здесь — «склейка» без внешних крейтов.
use super::{Ev, Platform, Request};
use crate::core::types::Orientation;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::os::raw::c_char;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;

struct Shared {
    events: VecDeque<Ev>,
    frame: Vec<u8>,
    fresh: bool,
    w: i32,
    h: i32,
    rw: i32,
    rh: i32,
    requests: VecDeque<Vec<u8>>,
    results: VecDeque<(char, String)>,
    http_done: VecDeque<(u32, i32, String)>,
}

static SH: Mutex<Shared> = Mutex::new(Shared {
    events: VecDeque::new(),
    frame: Vec::new(),
    fresh: false,
    w: 720,
    h: 1280,
    rw: 720,
    rh: 1280,
    requests: VecDeque::new(),
    results: VecDeque::new(),
    http_done: VecDeque::new(),
});

pub fn push_http_request(id: u32, method: &str, content_type: &str, url: &str, body: &str) {
    sh().requests.push_back(encode_request(&Request::Http {
        id,
        method: method.to_string(),
        content_type: content_type.to_string(),
        url: url.to_string(),
        body: body.to_string(),
    }));
}

pub fn push_open_url(url: &str) {
    sh().requests.push_back(encode_request(&Request::OpenUrl {
        url: url.to_string(),
    }));
}

pub fn drain_http_done() -> Vec<(u32, i32, String)> {
    sh().http_done.drain(..).collect()
}
static STATE: AtomicI32 = AtomicI32::new(0);
static STARTED: AtomicBool = AtomicBool::new(false);
static FPS_CODE: AtomicI32 = AtomicI32::new(0);

/// Режим частоты для Java (биты 3 и выше в `state()`): 0 устройство, 1..4 = 30/60/90/120, 5 максимум.
fn fps_bits(code: i32) -> i32 {
    match code {
        30 => 1,
        60 => 2,
        90 => 3,
        120 => 4,
        -1 => 5,
        _ => 0,
    }
}

fn sh() -> std::sync::MutexGuard<'static, Shared> {
    SH.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct AndroidPlatform {
    t0: std::time::Instant,
}

impl Default for AndroidPlatform {
    fn default() -> Self {
        AndroidPlatform {
            t0: std::time::Instant::now(),
        }
    }
}

impl AndroidPlatform {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Запрос -> байты для Java: `вид \x1f заголовок \x1f доп \x1f значение`.
pub fn encode_request(r: &Request) -> Vec<u8> {
    let s = match r {
        Request::Text { title, value, live } => format!(
            "E\x1f{title}\x1f{}\x1f{value}",
            if *live { "live" } else { "" }
        ),
        Request::Inline {
            mode,
            value,
            bottom,
        } => format!("N\x1f{mode}\x1f{bottom}\x1f{value}"),
        Request::Code {
            title,
            value,
            lang,
            vars,
        } => format!("S\x1f{title}\x1f{lang};{}\x1f{value}", vars.join(",")),
        Request::Pick { dir, images_dir } => format!("P\x1f{images_dir}\x1f\x1f{dir}"),
        Request::Sound { path } => format!("A\x1f\x1f\x1f{path}"),
        Request::Music { cmd, arg, volume } => format!("M\x1f{cmd}\x1f{volume}\x1f{arg}"),
        Request::ExportApk {
            dir,
            name,
            pkg,
            version,
            icon,
        } => format!("K\x1f{name}\x1f{pkg}|{version}|{icon}\x1f{dir}"),
        Request::Http {
            id,
            method,
            content_type,
            url,
            body,
        } => format!("H\x1f{id}:{method}\x1f{content_type}\x1f{url}\n{body}"),
        Request::OpenUrl { url } => format!("U\x1f\x1f\x1f{url}"),
        Request::Python { action, arg, dir } => format!("Y\x1f{action}\x1f{arg}\x1f{dir}"),
    };
    s.into_bytes()
}

impl Platform for AndroidPlatform {
    fn size(&mut self) -> (i32, i32) {
        let mut s = sh();
        s.rw = s.w;
        s.rh = s.h;
        (s.w, s.h)
    }
    fn poll(&mut self) -> Option<Ev> {
        sh().events.pop_front()
    }
    fn present(&mut self, px: &[u32], w: i32, h: i32) {
        let mut s = sh();
        if s.w == w && s.h == h {
            let bytes =
                unsafe { std::slice::from_raw_parts(px.as_ptr() as *const u8, px.len() * 4) };
            s.frame.clear();
            s.frame.extend_from_slice(bytes);
            s.fresh = true;
        }
    }
    fn request(&mut self, r: Request) {
        sh().requests.push_back(encode_request(&r));
    }
    fn poll_result(&mut self) -> Option<(char, String)> {
        sh().results.pop_front()
    }
    fn set_state(&mut self, o: Orientation, back: bool) {
        let fps = FPS_CODE.load(Ordering::Relaxed);
        STATE.store(
            o.index() | ((back as i32) << 2) | (fps_bits(fps) << 3),
            Ordering::Relaxed,
        );
    }
    fn set_fps(&mut self, code: i32) {
        // обновляем и сразу в STATE, чтобы Java увидела смену без ожидания следующего set_state
        let old = FPS_CODE.swap(code, Ordering::Relaxed);
        if old != code {
            let keep = STATE.load(Ordering::Relaxed) & 7;
            STATE.store(keep | (fps_bits(code) << 3), Ordering::Relaxed);
        }
    }
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }
    fn sleep_frame(&mut self) {
        // ждём, пока экран заберёт кадр: один кадр на одно обновление дисплея.
        // Таймаут нужен, чтобы цикл не зависал, когда окно свёрнуто.
        let t = std::time::Instant::now();
        while sh().fresh && t.elapsed().as_millis() < 50 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}

// ------------------------------ JNI ------------------------------------------------
type Env = *mut *const *const c_void;
type JObj = *mut c_void;

macro_rules! jni {
    ($env:expr, $idx:expr, fn($($a:ty),*) -> $r:ty) => {
        std::mem::transmute::<*const c_void, unsafe extern "C" fn(Env, $($a),*) -> $r>(*(*$env).add($idx))
    };
}

unsafe fn jstr_utf16(env: Env, s: JObj) -> String {
    if s.is_null() {
        return String::new();
    }
    let len = jni!(env, 164, fn(JObj) -> i32)(env, s) as usize;
    let p = jni!(env, 165, fn(JObj, *mut u8) -> *const u16)(env, s, std::ptr::null_mut());
    if p.is_null() {
        return String::new();
    }
    let out = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
    jni!(env, 166, fn(JObj, *const u16) -> ())(env, s, p);
    out
}

unsafe fn new_jstr(env: Env, s: &str) -> JObj {
    let u: Vec<u16> = s.encode_utf16().collect();
    jni!(env, 163, fn(*const u16, i32) -> JObj)(env, u.as_ptr(), u.len() as i32)
}

unsafe fn jstr_path(env: Env, s: JObj) -> String {
    let p = jni!(env, 169, fn(JObj, *mut u8) -> *const c_char)(env, s, std::ptr::null_mut());
    if p.is_null() {
        return String::new();
    }
    let out = std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned();
    jni!(env, 170, fn(JObj, *const c_char) -> ())(env, s, p);
    out
}

fn guard<R>(default: R, f: impl FnOnce() -> R) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| {
        crate::logf!("паника в JNI-вызове");
        default
    })
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_start(
    env: Env,
    _c: JObj,
    files: JObj,
    project: JObj,
) {
    let (_files, project) = (jstr_path(env, files), jstr_path(env, project));
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let root = std::path::Path::new(&project)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or(project.clone());
        let r = std::panic::catch_unwind(|| {
            let mut pf = AndroidPlatform::new();
            crate::app::run(&mut pf, &root);
        });
        if r.is_err() {
            crate::logf!("приложение упало с паникой");
        }
    });
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_tablet(_e: Env, _c: JObj, dp: i32) {
    crate::app::ui::SMALLEST_DP.store(dp, std::sync::atomic::Ordering::Relaxed);
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_size(
    _e: Env,
    _c: JObj,
    w: i32,
    h: i32,
) {
    let mut s = sh();
    s.w = w;
    s.h = h;
    s.frame.clear();
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_touch(
    _e: Env,
    _c: JObj,
    action: i32,
    x: f32,
    y: f32,
) {
    let ev = match action {
        0 => Ev::Down(x, y),
        2 => Ev::Move(x, y),
        _ => Ev::Up(x, y),
    };
    sh().events.push_back(ev);
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_touchId(
    _e: Env,
    _c: JObj,
    id: i32,
    action: i32,
    x: f32,
    y: f32,
) {
    sh().events.push_back(Ev::Touch(id, action as u8, x, y));
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_result(
    env: Env,
    _c: JObj,
    kind: u16,
    bytes: JObj,
) {
    let n = jni!(env, 171, fn(JObj) -> i32)(env, bytes).max(0) as usize;
    let mut v = vec![0u8; n];
    jni!(env, 200, fn(JObj, i32, i32, *mut u8) -> ())(env, bytes, 0, n as i32, v.as_mut_ptr());
    let k = char::from_u32(kind as u32).unwrap_or('T');
    sh().results
        .push_back((k, String::from_utf8_lossy(&v).into_owned()));
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_request(
    env: Env,
    _c: JObj,
) -> JObj {
    let Some(r) = sh().requests.pop_front() else {
        return std::ptr::null_mut();
    };
    let a = jni!(env, 176, fn(i32) -> JObj)(env, r.len() as i32);
    jni!(env, 208, fn(JObj, i32, i32, *const u8) -> ())(env, a, 0, r.len() as i32, r.as_ptr());
    a
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_state(_e: Env, _c: JObj) -> i32 {
    STATE.load(Ordering::Relaxed)
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_copy(
    env: Env,
    _c: JObj,
    buf: JObj,
) -> u8 {
    let mut s = sh();
    let cap = jni!(env, 231, fn(JObj) -> i64)(env, buf);
    if s.frame.is_empty() || !s.fresh || cap != s.frame.len() as i64 {
        return 0;
    }
    let dst = jni!(env, 230, fn(JObj) -> *mut u8)(env, buf);
    if dst.is_null() {
        return 0;
    }
    std::ptr::copy_nonoverlapping(s.frame.as_ptr(), dst, s.frame.len());
    s.fresh = false;
    1
}

/// Подсветка Lua: плоский массив троек (начало, конец, класс) в позициях UTF-16.
/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_highlight(
    env: Env,
    _c: JObj,
    code: JObj,
    vars: JObj,
) -> JObj {
    let (code, vars) = (jstr_utf16(env, code), jstr_utf16(env, vars));
    let flat: Vec<i32> = guard(Vec::new(), || {
        let names: Vec<String> = vars
            .split(',')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect();
        crate::lua::syntax::highlight(&code, &names)
            .into_iter()
            .flat_map(|(a, b, c)| [a as i32, b as i32, c])
            .collect()
    });
    let a = jni!(env, 179, fn(i32) -> JObj)(env, flat.len() as i32);
    jni!(env, 211, fn(JObj, i32, i32, *const i32) -> ())(
        env,
        a,
        0,
        flat.len() as i32,
        flat.as_ptr(),
    );
    a
}

/// Проверка синтаксиса: null — всё хорошо, иначе текст ошибки.
/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_check(
    env: Env,
    _c: JObj,
    code: JObj,
) -> JObj {
    let code = jstr_utf16(env, code);
    match guard(None, || crate::lua::check_code(&code)) {
        Some(e) => new_jstr(env, &e),
        None => std::ptr::null_mut(),
    }
}

/// Значение текста с `{переменными}` для превью в диалоге ввода.
/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_preview(
    env: Env,
    _c: JObj,
    text: JObj,
) -> JObj {
    let text = jstr_utf16(env, text);
    let out = guard(text.clone(), || crate::script::editor_vm::render(&text));
    new_jstr(env, &out)
}

/// # Safety
/// Вызывается только из JVM: `env` и объекты `JObj` валидны на время вызова.
#[no_mangle]
pub unsafe extern "system" fn Java_com_pocketnodes_MainActivity_httpDone(
    env: Env,
    _c: JObj,
    req_id: i32,
    status: i32,
    body: JObj,
) {
    let text = jstr_utf16(env, body);
    sh().http_done.push_back((req_id as u32, status, text));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn request_wire() {
        let b = encode_request(&Request::Code {
            title: "t".into(),
            value: "x = 1".into(),
            lang: "lua".into(),
            vars: vec!["a".into(), "b".into()],
        });
        assert_eq!(String::from_utf8(b).unwrap(), "S\x1ft\x1flua;a,b\x1fx = 1");
        let b = encode_request(&Request::Text {
            title: "T".into(),
            value: "v".into(),
            live: true,
        });
        assert_eq!(String::from_utf8(b).unwrap(), "E\x1fT\x1flive\x1fv");
    }
}
