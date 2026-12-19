//! Перехват значений (watch / connect / bind / events), смена текстуры и новые блоки.
use pocketnodes::gfx::png;
use pocketnodes::scene::blocks::{Block, BlockKind};
use pocketnodes::scene::*;
use pocketnodes::script::play::Play;
use std::fs;

fn elem(id: &str, ty: ElemType) -> Element {
    Element {
        id: id.into(),
        ty,
        w: 100.0,
        h: 40.0,
        ..Default::default()
    }
}

fn blk(kind: BlockKind, target: &str, a: &str, b: &str) -> Block {
    Block {
        kind,
        target: target.into(),
        a: a.into(),
        b: b.into(),
        ..Default::default()
    }
}

fn setup(name: &str, script: &str, blocks: Vec<Block>) -> (String, Project) {
    let d = std::env::temp_dir().join(format!("pn_gs_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("nodes/node1")).unwrap();
    fs::create_dir_all(d.join("nodes/node2")).unwrap();
    fs::create_dir_all(d.join("images")).unwrap();
    let dir = d.to_str().unwrap().to_string();
    for (f, c) in [("a.png", 0x0000FFu32), ("b.png", 0xFF0000u32)] {
        png::save(
            &format!("{dir}/images/{f}"),
            &[0xFF00_0000 | c; 4 * 4],
            4,
            4,
        )
        .unwrap();
    }
    fs::write(d.join("nodes/node1/node1.lua"), script).unwrap();
    let mut bar = elem("bar1", ElemType::Bar);
    bar.value = 100.0;
    let mut img = elem("img", ElemType::Image);
    img.text = "res/images/a.png".into();
    let mut n1 = Node {
        id: "node1".into(),
        name: "node1".into(),
        script: "nodes/node1/node1.lua".into(),
        blocks,
        ..Default::default()
    };
    n1.elems = vec![
        elem("text1", ElemType::Text),
        elem("button1", ElemType::Button),
        bar,
        img,
        elem("joy", ElemType::Joystick),
    ];
    n1.elems[1].y = 100.0;
    let n2 = Node {
        id: "node2".into(),
        name: "node2".into(),
        elems: vec![elem("t2", ElemType::Text)],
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
                name: "hp".into(),
                value: VarValue::Int(100),
            },
        ],
        ..Default::default()
    };
    (dir, p)
}

fn run(pl: &Play, frames: usize) {
    for _ in 0..frames {
        pl.update(1.0 / 60.0);
    }
}

#[test]
fn watch_variable_like_a_setter() {
    let (_d, p) = setup(
        "watch",
        r#"
log = ""
watch("score", function(new, old) log ..= old .. ">" .. new .. ";" end)
score = 7
score += 1
score = 8          -- то же значение: сигнала нет
local n = 0
watch("score", function() wait(0.05) n += 1 end)   -- wait внутри обработчика
score = 9
later = function() return n end
"#,
        vec![],
    );
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "", "ошибка запуска");
    assert_eq!(pl.text("{log}"), "5>7;7>8;8>9;");
    assert_eq!(pl.text("{score}"), "9");
    run(&pl, 10);
    assert_eq!(pl.text("{later()}"), "1");
    // присваивание из Rust-стороны (apply_vars / sync) и из строк интерфейса тоже идёт через сеттер
    pl.exec("score = 20").unwrap();
    assert_eq!(pl.text("{log}"), "5>7;7>8;8>9;9>20;");
    assert_eq!(pl.error(), "");
}

#[test]
fn watch_does_not_recurse_and_resets_on_node_change() {
    let (_d, p) = setup(
        "reset",
        r#"
calls = 0
watch("score", function(v) calls += 1; score = v + 1 end)   -- присваивание внутри собственного обработчика
score = 1
go_next = function() ready("res/nodes/node2"):go("none") end
"#,
        vec![],
    );
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{calls} {score}"), "1 2");
    pl.exec("go_next()").unwrap();
    run(&pl, 2);
    assert_eq!(pl.st().cur, "node2");
    // на новой ноде обработчики сняты, а значение переменной осталось доступным
    pl.exec("score = 50").unwrap();
    assert_eq!(pl.text("{calls} {score}"), "1 50");
}

#[test]
fn element_signals_watch_and_bind() {
    let (_d, p) = setup(
        "elem",
        r#"
got = ""
local bar = ready("bar1")
bar:connect("value_changed", function(v, old) got ..= old .. ">" .. v .. ";" end)
bar.value = 50
bar.value = 50       -- без изменений
bar.value = 20

hits = 0
local b = ready("button1")
b:connect("pressed", function() hits += 1 end)
b.onTap = function() hits += 10 end

evs = ""
events:connect("boom", function(a, c) evs ..= tostring(a) .. "/" .. tostring(c) .. ";" end)
events:emit("boom", 5, "x")
b:connect("custom", function(v) evs ..= "custom" .. v .. ";" end)
b:emit("custom", 1)

ready("text1"):watch("x", function(v) xs = v end)
ready("text1").x = 33
assert(not pcall(function() ready("text1"):connect("nope_changed", print) end))
"#,
        vec![],
    );
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{got}"), "100.0>50.0;50.0>20.0;");
    assert_eq!(pl.text("{evs}"), "5/x;custom1;");
    assert_eq!(pl.text("{xs}"), "33.0");
    pl.tap(5.0, 105.0);
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{hits}"), "11");
}

#[test]
fn engine_side_changes_reach_watchers_and_bind_works() {
    let (_d, mut p) = setup(
        "bind",
        r#"
local bar = ready("bar1")
bar:bind("value", "hp")            -- переменная уже есть (100) — её значение побеждает
seen = ""
bar:connect("value_changed", function(v) seen ..= v .. ";" end)
ready("joy"):bind("dx", "jx")
"#,
        vec![],
    );
    p.nodes[0].elems[2].value_var = String::new();
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "");
    assert_eq!(pl.st().pr.nodes[0].find("bar1").unwrap().value, 100.0);
    // переменная -> шкала
    pl.exec("hp = 40").unwrap();
    assert_eq!(pl.st().pr.nodes[0].find("bar1").unwrap().value, 40.0);
    // шкала -> переменная
    pl.exec("ready('bar1').value = 10").unwrap();
    assert_eq!(pl.text("{hp}"), "10.0");
    assert_eq!(pl.text("{seen}"), "40.0;10.0;");
    // чисто «выходные» значения (джойстик) пишутся в переменную
    assert_eq!(pl.text("{jx}"), "0.0");
    assert_eq!(pl.error(), "");
}

#[test]
fn value_var_changes_fire_value_changed_from_engine() {
    let (_d, mut p) = setup(
        "vv",
        "n = 0\nready('bar1'):connect('value_changed', function(v) n += 1; last = v end)\n",
        vec![],
    );
    p.nodes[0].elems[2].value_var = "hp".into();
    let pl = Play::new();
    pl.start(&p, "node1");
    run(&pl, 2);
    pl.exec("hp = 33").unwrap();
    run(&pl, 2); // sync_bars подтягивает hp в шкалу, опрос видит смену
    assert_eq!(pl.error(), "");
    assert_eq!(pl.text("{n} {last}"), "1 33.0");
}

#[test]
fn texture_change_from_lua() {
    let (dir, p) = setup(
        "tex",
        r#"
local img = ready("img")
assert(img.texture == "res/images/a.png")
img.texture = "res/images/b.png"
assert(img.texture == "res/images/b.png")
img:set_texture("a.png")                 -- голое имя = images/имя
assert(img.texture == "res/images/a.png")
img.image = "b.png"                      -- старое имя свойства работает
assert(img.texture == "res/images/b.png")
preload("res/images/a.png")
ok1 = pcall(function() img.texture = "res/images/nope.png" end)
ok2 = pcall(function() ready("text1").texture = "a.png" end)
ok3 = pcall(function() img.texture = "../secret.png" end)
tex_nil = ready("text1").texture == nil
"#,
        vec![],
    );
    let _ = dir;
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "");
    assert_eq!(
        pl.text("{ok1} {ok2} {ok3} {tex_nil}"),
        "false false false true"
    );
    assert_eq!(
        pl.st().pr.nodes[0].find("img").unwrap().text,
        "res/images/b.png"
    );
    let pre = pl.drain_preload();
    assert!(
        pre.contains(&"images/b.png".to_string()) && pre.contains(&"images/a.png".to_string()),
        "{pre:?}"
    );
    assert!(pl.drain_preload().is_empty());
}

#[test]
fn new_blocks_compile_and_run() {
    let blocks = vec![
        blk(BlockKind::OnVarChanged, "", "hp", ""),
        blk(BlockKind::SetVar, "", "double", "=value * 2"),
        blk(BlockKind::SetText, "text1", "hp: {hp}", ""),
        blk(BlockKind::SetTexture, "img", "res/images/b.png", ""),
        blk(BlockKind::OnSignal, "events", "ping", ""),
        blk(BlockKind::AddVar, "", "pings", "1"),
        blk(BlockKind::OnSignal, "button1", "pressed", ""),
        blk(BlockKind::SetProp, "text1", "alpha", "0.5"),
        blk(BlockKind::GetProp, "bar1", "bv", "value"),
        blk(BlockKind::OnPropChanged, "bar1", "value", ""),
        blk(BlockKind::Emit, "events", "ping", ""),
        blk(BlockKind::Bind, "joy", "dx", "jx"),
    ];
    let code = pocketnodes::scene::blocks::compile(&blocks);
    assert!(
        pocketnodes::lua::check_code(&code).is_none(),
        "{code}\n{:?}",
        pocketnodes::lua::check_code(&code)
    );
    assert!(
        code.contains("watch(\"hp\", function(value, old)"),
        "{code}"
    );
    assert!(code.contains("double = (value * 2)"), "{code}");
    assert!(code.contains("events:connect(\"ping\""), "{code}");
    assert!(code.contains("ready(\"bar1\"):watch(\"value\""), "{code}");

    let (_d, p) = setup("blocks", "pings = 0\nbv = -1\n", blocks);
    let pl = Play::new();
    pl.start(&p, "node1");
    assert_eq!(pl.error(), "", "{code}");
    pl.exec("hp = 21").unwrap();
    assert_eq!(pl.error(), "", "{code}");
    assert_eq!(pl.text("{double}"), "42");
    assert_eq!(pl.st().pr.nodes[0].find("text1").unwrap().text, "hp: {hp}");
    assert_eq!(
        pl.st().pr.nodes[0].find("img").unwrap().text,
        "res/images/b.png"
    );
    pl.exec("ready('bar1').value = 5").unwrap();
    assert_eq!(pl.text("{pings}"), "1"); // OnPropChanged -> Emit -> OnSignal
    pl.tap(5.0, 105.0);
    assert_eq!(pl.st().pr.nodes[0].find("text1").unwrap().alpha, 0.5);
}

#[test]
fn block_expressions_with_equals_prefix() {
    let b = |kind, a: &str, bb: &str| Block {
        kind,
        target: "self".into(),
        a: a.into(),
        b: bb.into(),
        ..Default::default()
    };
    let code = pocketnodes::scene::blocks::compile(&[
        b(BlockKind::SetVar, "x", "=score + 1"),
        b(BlockKind::SetVar, "s", "привет"),
        b(BlockKind::SetText, "=hp .. '%'", ""),
    ]);
    assert!(code.contains("x = (score + 1)"), "{code}");
    assert!(code.contains("s = \"привет\""), "{code}");
    assert!(code.contains("self.text = tostring(hp .. '%')"), "{code}");
    // старые проекты: числа, bool и обычный текст компилируются как раньше
    let old = pocketnodes::scene::blocks::compile(&[
        b(BlockKind::SetVar, "n", "10"),
        b(BlockKind::SetVar, "f", "true"),
    ]);
    assert!(old.contains("n = 10") && old.contains("f = true"), "{old}");
}

#[test]
fn blocks_roundtrip_through_save() {
    let (dir, p) = setup(
        "io",
        "",
        vec![
            blk(BlockKind::OnSignal, "events", "ping", ""),
            blk(BlockKind::SetTexture, "img", "res/images/b.png", ""),
        ],
    );
    assert!(pocketnodes::scene::io::save_project(&p));
    let q = pocketnodes::scene::io::load_project(&dir).unwrap();
    assert_eq!(q.nodes[0].blocks.len(), 2);
    assert_eq!(q.nodes[0].blocks[0].kind, BlockKind::OnSignal);
    assert_eq!(q.nodes[0].blocks[1].kind, BlockKind::SetTexture);
}
