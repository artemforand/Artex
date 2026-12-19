use pocketnodes::app::App;
use pocketnodes::platform::headless::Headless;
use pocketnodes::platform::Platform;

#[test]
fn console_button_takes_touches_from_game() {
    let root = std::env::temp_dir().join(format!("pn_con_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut pf = Headless::new(1280, 800, "3 end\n", root.to_str().unwrap());
    let mut app = App::new(root.to_str().unwrap());
    let demo = root.join("p");
    std::fs::create_dir_all(&demo).unwrap();
    pocketnodes::scene::io::save_project(&pocketnodes::scene::Project::blank(
        demo.to_str().unwrap(),
        "p",
    ));
    app.open(demo.to_str().unwrap());
    app.playing = true;
    while pf.running() {
        app.frame(&mut pf);
    }
    let b = app.con_button_rect();
    assert!(app.con_route(0, 0, b.cx(), b.cy()));
    assert!(app.con_route(0, 1, b.cx(), b.cy()));
    assert!(!app.con_route(1, 0, 5.0, 400.0));
    assert!(app.con_hit(b.cx(), b.cy()));
    assert!(!app.con_hit(5.0, 400.0));
}
