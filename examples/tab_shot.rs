use pocketnodes::app::App;
use pocketnodes::platform::headless::Headless;
use pocketnodes::platform::Platform;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let out = a.get(1).cloned().unwrap_or(".".into());
    let w: i32 = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(1280);
    let h: i32 = a.get(3).and_then(|v| v.parse().ok()).unwrap_or(800);
    let scene = a.get(4).cloned().unwrap_or("editor".into());
    let root = std::env::temp_dir().join(format!("pn_tab_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let demo = root.join("demo");
    fn cp(a: &std::path::Path, b: &std::path::Path) {
        std::fs::create_dir_all(b).unwrap();
        for e in std::fs::read_dir(a).unwrap().flatten() {
            let p = e.path();
            let t = b.join(e.file_name());
            if p.is_dir() {
                cp(&p, &t)
            } else {
                std::fs::copy(&p, &t).unwrap();
            }
        }
    }
    cp(std::path::Path::new("projects/demo"), &demo);
    if scene.starts_with("lobby") {
        std::fs::write(demo.join("project.lua"), r##"return {
  name = "demo", orientation = "landscape", start = "node1",
  nodes = { { id = "node1", name = "node1", bg = "#1e5fd0", elements = {
    { id = "bg", type = "rect", x = 0, y = 0, w = 800, h = 360, color = "#2a7fff" },
    { id = "hero", type = "circle", x = 340, y = 80, w = 112, h = 200, color = "#b44cff" },
    { id = "shop", type = "button", x = 12, y = 120, w = 80, h = 50, color = "#3a3a4a", text = "Магазин" },
    { id = "fighters", type = "button", x = 12, y = 180, w = 80, h = 50, color = "#3a3a4a", text = "Бойцы" },
    { id = "play", type = "button", x = 690, y = 290, w = 100, h = 56, color = "#ffc400", text = "Играть" },
  } } },
}"##).unwrap();
    }
    if scene.starts_with("fpick") || scene == "files" {
        let imgs = demo.join("images");
        std::fs::create_dir_all(&imgs).unwrap();
        for (n, c) in [
            ("hero.png", 0xFF3070FFu32),
            ("shelly.png", 0xFFB44CFF),
            ("bg_lobby.png", 0xFF2A7FFF),
        ] {
            let (w, h) = (96usize, 64usize);
            let px: Vec<u32> = (0..w * h)
                .map(|i| {
                    let (x, y) = (i % w, i / w);
                    if (x / 8 + y / 8) % 2 == 0 {
                        c
                    } else {
                        0xFFFFFFFF
                    }
                })
                .collect();
            pocketnodes::gfx::png::save(imgs.join(n).to_str().unwrap(), &px, w, h).unwrap();
        }
        std::fs::create_dir_all(demo.join("sounds")).unwrap();
        std::fs::write(demo.join("sounds/click.wav"), b"RIFF").unwrap();
    }
    if scene.starts_with("menu") {
        for n in ["Andbrawl", "Pixel Quest", "Space Race", "helper_bot"] {
            cp(&demo, &root.join(n));
        }
        std::fs::write(root.join("helper_bot/bot.json"), "{}").unwrap();
    }
    let script = "8 shot a.png\n20 shot b.png\n30 shot c.png\n40 shot d.png\n50 end\n";
    let mut pf = Headless::new(w, h, script, &out);
    let mut app = App::new(root.to_str().unwrap());
    app.open(demo.to_str().unwrap());
    app.sel = Some(2);
    match scene.as_str() {
        "insp" => app.insp_open = true,
        "vars" => app.vars_open = true,
        "files" => app.files = true,
        "fpick" => {
            app.ask_pick("file");
            app.fsel = "hero.png".into();
        }
        "fpick_root" => {
            app.ask_pick("file");
            app.fdir.clear();
        }
        "add" => {
            app.add_open = true;
            app.add_t = 1.0;
        }
        "console" => app.console_open = true,
        "menu" => app.menu = true,
        "menu_sheet" => {
            app.menu = true;
            app.proj_sel = root.join("Andbrawl").to_string_lossy().to_string();
        }
        "menu_dlg" => {
            app.menu = true;
            app.new_proj_open = true;
        }
        "menu_toast" => {
            app.menu = true;
            app.note("Проект скопирован");
        }
        "blocks" => app.blocks_open = true,
        "ps" => app.proj_settings_open = true,
        "ps2" => {
            app.proj_settings_open = true;
            app.pr.show_console = false;
            app.pr.text_rules = "число цвет=#ffcc00 размер=1.3; язык=ru шрифт=font.ttf".into();
            app.pr.app_icon = "res/images/shop_icon.png".into();
        }
        "lobby_play" => {
            app.playing = true;
            let s = app.pr.start.clone();
            let pr = app.pr.clone();
            app.play.start(&pr, &s);
        }
        "lobby" => {}
        "playcon" | "playcon_closed" => {
            use pocketnodes::core::log;
            log::log("Игра запущена: node1");
            log::log("hp = 100, score = 0");
            log::log_warn("картинка res/images/hero.png не найдена, взята заглушка");
            for i in 0..6 {
                log::log(&format!("tick {}", i / 3));
            }
            log::log_err(
                "nodes/node1/button1.lua:4: attempt to index a nil value (global 'player')",
            );
            log::log("Очень длинная строка для проверки переноса: Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore");
            app.playing = true;
            app.play_con = scene == "playcon";
            let s = app.pr.start.clone();
            let pr = app.pr.clone();
            app.play.start(&pr, &s);
        }
        "play" => {
            app.playing = true;
            let s = app.pr.start.clone();
            let pr = app.pr.clone();
            app.play.start(&pr, &s);
        }
        "color" => app.palette = "color".into(),
        "file" => app.palette = "file".into(),
        _ => {}
    }
    while pf.running() {
        if !app.frame(&mut pf) {
            pf.skipped();
        }
    }
}
