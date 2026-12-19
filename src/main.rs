//! Запуск на компьютере без экрана: `PN_SCRIPT=сценарий pocketnodes [папка_с_проектами]`.
//! На телефоне приложение стартует из Java через JNI (см. platform/android.rs).
use pocketnodes::platform::headless::Headless;

fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| "projects".into());
    let env = |k: &str, d: i32| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    let script = std::env::var("PN_SCRIPT")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| "30 end".into());
    let out = std::env::var("PN_OUT").unwrap_or_else(|_| ".".into());
    let mut pf = Headless::new(env("PN_W", 720), env("PN_H", 1280), &script, &out);
    pocketnodes::app::run(&mut pf, &root);
    println!("END");
}
