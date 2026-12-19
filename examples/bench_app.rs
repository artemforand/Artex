//! Замер кадра: `python3 tools/mkbench.py /tmp/b 1 && cargo run --release --example bench_app /tmp/b 3000`.
use pocketnodes::platform::headless::Headless;
fn main() {
    let root = std::env::args().nth(1).unwrap();
    let n: u64 = std::env::args()
        .nth(2)
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let shot = std::env::args().nth(3).unwrap_or_default();
    let script = if shot.is_empty() {
        format!("{n} end")
    } else {
        format!("20 shot {shot}\n{n} end")
    };
    let mut pf = Headless::new(720, 1280, &script, ".");
    let t = std::time::Instant::now();
    pocketnodes::app::run(&mut pf, &root);
    let n = pf.frame.max(1);
    println!(
        "{} кадров, {:.2} мс/кадр",
        n,
        t.elapsed().as_secs_f64() * 1000.0 / n as f64
    );
}
