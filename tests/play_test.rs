use pocketnodes::scene::io::{load_project, save_project};
use pocketnodes::scene::*;
use pocketnodes::script::play::Play;
use std::fs;

fn elem(id: &str, ty: ElemType, x: f32, y: f32) -> Element {
    Element {
        id: id.into(),
        ty,
        x,
        y,
        w: 100.0,
        h: 40.0,
        ..Default::default()
    }
}

fn setup(name: &str) -> (String, Project) {
    let d = std::env::temp_dir().join(format!("pn_play_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("nodes/node1")).unwrap();
    fs::create_dir_all(d.join("nodes/Меню")).unwrap();
    let dir = d.to_str().unwrap().to_string();
    let w = |p: &str, s: &str| fs::write(d.join(p), s).unwrap();
    w(
        "nodes/node1/node1.lua",
        r##"
local t = ready("res/nodes/node1/text1")
t.text = "тест"
ready("node1/text1").x = 33
clicks = 0
ready("res/nodes/node1/button1").onTap = function()
  clicks += 1
  score += 10
  ready("res/nodes/node1/text1").text = "tap!"
  res.write("res/data/save.txt", "hello")
end
local n = ready("res/nodes/node1")
n.bg = "#ff0000"
assert(exists("res/nodes/node1/text1") and not exists("res/nodes/node1/nope"))
assert(ready("text1").path == "res/nodes/node1/text1")
assert(n:get("text1").text == "тест")
assert(res.exists("res/nodes/node1/node1.lua"))
assert(#res.list("res/nodes") == 2)
assert(not pcall(ready, "res/nodes/node1/nope"))

local a = 5
a += 2; a -= 1; a *= 4
assert(a == 24)
a /= 8; assert(a == 3.0)
a //= 2; assert(a == 1)
local p = 2
p **= 10; assert(p == 1024)
local m = 17
m %= 5; assert(m == 2)
local bits = 1
bits <<= 3; bits |= 1; assert(bits == 9)
bits ^= 8; assert(bits == 1)
local s = "ab"
s += "cd"; assert(s == "abcd")
s ..= "!"; assert(s == "abcd!")
local rep = "-"
rep *= 3; assert(rep == "---")
local obj = { v = { 1, 2 } }
obj.v[2] += 40; assert(obj.v[2] == 42)
assert(("1" + "2") == 3)
assert((1 != 2) and not (2 != 2))
ready("text1").x += 7
assert(ready("text1").x == 40)
"##,
    );
    w(
        "nodes/node1/button2.lua",
        r#"
function onTap()
  self.text = "b2"
  assert(self.node.path == "res/nodes/node1")
  ready("res/nodes/Меню"):go("fade")
end
"#,
    );
    w(
        "nodes/Меню/Меню.lua",
        "ready('res/nodes/Меню/label').text = 'в меню'\nvisits += 1\n",
    );
    let mut n1 = Node {
        id: "node1".into(),
        name: "node1".into(),
        script: "nodes/node1/node1.lua".into(),
        ..Default::default()
    };
    n1.elems = vec![
        elem("text1", ElemType::Text, 0.0, 0.0),
        elem("button1", ElemType::Button, 10.0, 100.0),
        elem("button2", ElemType::Button, 10.0, 200.0),
    ];
    n1.elems[1].press = 0.8;
    n1.elems[2].script = "res/nodes/node1/button2.lua".into();
    let n2 = Node {
        id: "node2".into(),
        name: "Меню".into(),
        script: "nodes/Меню/Меню.lua".into(),
        elems: vec![elem("label", ElemType::Text, 0.0, 0.0)],
        ..Default::default()
    };
    let p = Project {
        dir: dir.clone(),
        start: "node1".into(),
        nodes: vec![n1, n2],
        vars: vec![
            Var {
                name: "score".into(),
                value: VarValue::Int(5),
            },
            Var {
                name: "visits".into(),
                value: VarValue::Int(0),
            },
        ],
        ..Default::default()
    };
    (dir, p)
}

#[test]
fn play_api_and_python_ops() {
    let (dir, p) = setup("api");
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "", "ошибка при запуске");
    {
        let st = pl.st();
        let a = &st.pr.nodes[0];
        assert_eq!(a.find("text1").unwrap().text, "тест");
        assert_eq!(a.find("text1").unwrap().x, 40.0);
        assert_eq!(a.bg.hex(), "#ff0000");
    }
    // глобальная переменная проекта видна и в тексте
    assert_eq!(pl.text("Счёт: {score}"), "Счёт: 5");

    // нажатие уменьшает элемент
    pl.press(20.0, 110.0);
    assert_eq!(pl.st().held, "res/nodes/node1/button1");
    for _ in 0..30 {
        pl.update(1.0 / 60.0);
    }
    {
        let st = pl.st();
        let f = st.factor(&st.pr.nodes[0], st.pr.nodes[0].find("button1").unwrap());
        assert!((f - 0.8).abs() < 0.01, "f={f}");
    }
    pl.tap(20.0, 110.0);
    assert_eq!(pl.error(), "");
    assert_eq!(pl.st().pr.nodes[0].find("text1").unwrap().text, "tap!");
    assert!(std::path::Path::new(&format!("{dir}/data/save.txt")).exists());
    // score += 10 внутри обработчика, clicks += 1
    assert_eq!(pl.text("{score} {clicks}"), "15 1");
    pl.tap(20.0, 110.0);
    assert_eq!(pl.text("{score}"), "25");
    pl.release();
    for _ in 0..60 {
        pl.update(1.0 / 60.0);
    }
    assert!(pl.st().pv.is_empty());
    pl.press(500.0, 500.0);
    assert!(pl.st().held.is_empty());

    // onTap в файле элемента + self.node:go; переменные общие для нод
    pl.tap(20.0, 210.0);
    for _ in 0..30 {
        pl.update(1.0 / 60.0);
    }
    assert_eq!(pl.error(), "");
    assert_eq!(pl.st().cur, "node2");
    assert_eq!(pl.st().pr.nodes[1].find("label").unwrap().text, "в меню");
    assert_eq!(pl.text("{visits}"), "1");
    assert_eq!(pl.text("{score}"), "25");
}

#[test]
fn script_errors_are_reported() {
    let (dir, mut p) = setup("err");
    fs::write(
        format!("{dir}/nodes/node1/node1.lua"),
        "x = 1\nlocal y = nil + 1\n",
    )
    .unwrap();
    let pl = Play::new();
    pl.start(&p, "node1");
    let e = pl.error();
    assert!(e.contains("node1.lua:2"), "ошибка без строки: {e}");

    fs::write(
        format!("{dir}/nodes/node1/node1.lua"),
        "while true do end\n",
    )
    .unwrap();
    pl.start(&p, "node1");
    assert!(pl.error().contains("завис"), "{}", pl.error());

    fs::write(format!("{dir}/nodes/node1/node1.lua"), "x = = 1\n").unwrap();
    pl.start(&p, "node1");
    assert!(pl.error().contains("node1.lua:1"), "{}", pl.error());
    p.nodes[0].script.clear();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "");
}

#[test]
fn wait_and_coroutines() {
    let (dir, p) = setup("wait");
    fs::write(
        format!("{dir}/nodes/node1/node1.lua"),
        "ticks = 0\nwhile ticks < 3 do\n  wait(0.1)\n  ticks += 1\nend\ndone = true\n",
    )
    .unwrap();
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.text("{ticks}"), "0");
    for _ in 0..60 {
        pl.update(1.0 / 60.0);
    }
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{ticks} {done}"), "3 true");
}

#[test]
fn save_and_load_press_and_vars() {
    let (dir, mut p) = setup("save");
    p.nodes[0].elems[1].press = 0.85;
    assert!(save_project(&p));
    let q = load_project(&dir).unwrap();
    assert!((q.nodes[0].elems[1].press - 0.85).abs() < 0.001);
    assert_eq!(q.nodes[0].elems[0].press, 1.0);
    assert_eq!(q.vars.len(), 2);
}

#[test]
fn process_and_corners_work() {
    let (dir, mut p) = setup("proc");
    fs::write(
        format!("{dir}/nodes/node1/node1.lua"),
        "frames = 0\nfunction _process(dt)\n  frames += 1\nend\n",
    )
    .unwrap();
    fs::write(
        format!("{dir}/nodes/node1/button1.lua"),
        "b_frames = 0\nfunction _progess(dt)\n  b_frames += 1\n  self.radius_tl = 12\nend\n",
    )
    .unwrap();
    p.nodes[0].elems[1].script = "res/nodes/node1/button1.lua".into();
    let pl = Play::new();
    pl.start(&p, "node1");
    for _ in 0..5 {
        pl.update(1.0 / 60.0);
    }
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{frames} {b_frames}"), "5 5");
    assert_eq!(pl.st().pr.nodes[0].elems[1].radius_tl, 12.0);
}

#[test]
fn touch_began_moved_ended_and_add_listener() {
    let (dir, mut p) = setup("touch_ev");
    fs::write(
        format!("{dir}/nodes/node1/node1.lua"),
        r#"
log = ""
glog = ""
local btn = ready("button1")
btn.onBegan = function(e) log ..= "B(" .. e.phase .. "," .. math.floor(e.xStart) .. ")" end
btn.onMoved = function(e) log ..= "M(" .. e.phase .. ")" end
btn.onEnded = function(e) log ..= "E(" .. e.phase .. ")" end
local obj = {}
function obj:touch(e)
  log ..= ":" .. e.phase .. ":" .. e.target.id
  if e.phase == "began" then
    display.getCurrentStage():setFocus(e.target, e.id)
  elseif e.phase == "ended" then
    display.getCurrentStage():setFocus(nil, e.id)
  end
  return true
end
btn:addListener("touch", obj)
function onBegan(e) glog ..= "GB(" .. e.phase .. ")" end
function onMoved(e) glog ..= "GM(" .. e.phase .. ")" end
function onEnded(e) glog ..= "GE(" .. e.phase .. ")" end
function fun(event)
  if event.phase == "began" then
    glog ..= "[AL]"
  end
end
AddListener("touch", fun)
"#,
    )
    .unwrap();
    let pl = Play::new();
    pl.start(&p, "node1");
    pl.set_view(720.0, 1280.0);
    // Tap inside button1 (x=10..110, y=100..140)
    pl.touch(0, 0, 50.0, 120.0);
    pl.touch(0, 2, 60.0, 125.0);
    pl.touch(0, 1, 60.0, 125.0);
    assert_eq!(pl.error(), "");
    assert_eq!(
        pl.text("{log}"),
        "B(began,50):began:button1M(moved):moved:button1E(ended):ended:button1"
    );
    assert_eq!(pl.text("{glog}"), "");

    // Touch outside button1 -> global node handlers
    pl.touch(0, 0, 500.0, 500.0);
    pl.touch(0, 2, 510.0, 500.0);
    pl.touch(0, 1, 510.0, 500.0);
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{glog}"), "[AL]GB(began)GM(moved)GE(ended)");

    p.app_icon = "res/images/icon.png".into();
    assert!(save_project(&p));
    let q = load_project(&dir).unwrap();
    assert_eq!(q.app_icon, "res/images/icon.png");
}

#[test]
fn transition_easing_and_cancel() {
    let (dir, p) = setup("trans");
    fs::write(
        format!("{dir}/nodes/node1/node1.lua"),
        r#"
done_cnt = 0
local btn = ready("button1")
transition.to(btn, {
  x = 220,
  alpha = 0.5,
  time = 0.5,
  easing = "outCubic",
  onComplete = function(t) done_cnt += 1 end,
})
"#,
    )
    .unwrap();
    let pl = Play::new();
    pl.start(&p, "node1");
    for _ in 0..35 {
        pl.update(1.0 / 60.0);
    }
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{done_cnt}"), "1");
    let b = &pl.st().pr.nodes[0].elems[1];
    assert!((b.x - 220.0).abs() < 0.01);
    assert!((b.alpha - 0.5).abs() < 0.01);
}

#[test]
fn picking_sound_and_icon_is_saved() {
    let dir = std::env::temp_dir().join(format!("pn_pick_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("project.lua"), "return { name = \"p\", nodes = { { id = \"node1\", name = \"node1\", elements = { { id = \"sound1\", type = \"sound\" } } } } }").unwrap();
    let mut app = pocketnodes::app::App::new(dir.parent().unwrap().to_str().unwrap());
    app.open(dir.to_str().unwrap());
    app.sel = Some(0);
    app.result("sound_el", "res/sounds/a.mp3");
    app.result("ps_app_icon", "res/images/i.png");
    assert_eq!(app.pr.nodes[0].elems[0].text, "res/sounds/a.mp3");
    assert_eq!(app.pr.app_icon, "res/images/i.png");
    std::fs::remove_dir_all(dir).unwrap();
}
