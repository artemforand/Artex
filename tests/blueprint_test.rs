//! Blueprint-граф, консоль, поиск ноды по файлу, имя при вставке, свойства инспектора из Lua.
use pocketnodes::scene::blocks::{compile, migrate, Block, BlockKind};
use pocketnodes::scene::*;
use pocketnodes::script::play::Play;

fn node(id: &str, name: &str) -> Node {
    Node {
        id: id.into(),
        name: name.into(),
        ..Default::default()
    }
}

fn ev(kind: BlockKind, id: u32) -> Block {
    Block {
        id,
        ..kind.default_block("")
    }
}

#[test]
fn go_finds_node_by_file_name_after_rename() {
    let mut n = node("node3", "node3");
    n.path = "nodes/simulator.tsene".into();
    let p = Project {
        dir: std::env::temp_dir().to_str().unwrap().into(),
        start: "menu".into(),
        nodes: vec![node("menu", "menu"), n],
        ..Default::default()
    };
    let pl = Play::new();
    pl.start(&p, "menu");
    let st = pl.st();
    assert_eq!(st.by_path("res:/nodes/simulator"), Some(1));
    assert_eq!(st.by_path("res://nodes/simulator.tsene"), Some(1));
    assert_eq!(st.by_path("simulator"), Some(1));
    assert_eq!(st.by_path("node3"), Some(1));
    assert_eq!(st.by_path("res:/nodes/nope"), None);
}

#[test]
fn pasted_element_keeps_its_name() {
    let mut n = node("n", "n");
    n.elems = vec![
        Element {
            id: "text1".into(),
            ..Default::default()
        },
        Element {
            id: "hero".into(),
            ..Default::default()
        },
    ];
    assert_eq!(n.copy_id("button7"), "button7");
    assert_eq!(n.copy_id("text1"), "text2");
    assert_eq!(n.copy_id("hero"), "hero2");
    n.elems.push(Element {
        id: "hero2".into(),
        ..Default::default()
    });
    assert_eq!(n.copy_id("hero"), "hero3");
}

#[test]
fn blueprint_exec_and_data_wires_compile() {
    // При тапе: если (score + 1 > 3) → SetText «много», иначе «мало»; потом Sequence → AddVar.
    let mut tap = ev(BlockKind::OnTap, 1);
    let mut br = ev(BlockKind::Branch, 2);
    let mut yes = ev(BlockKind::SetText, 3);
    yes.a = "много".into();
    let mut no = ev(BlockKind::SetText, 4);
    no.a = "мало".into();
    let mut add = ev(BlockKind::AddVar, 5);
    add.a = "score".into();
    let cmp = Block {
        id: 6,
        a: "score + 1".into(),
        b: "3".into(),
        c: ">".into(),
        ..BlockKind::DCompare.default_block("")
    };
    tap.out[0] = 2;
    br.out = [3, 4, 5];
    br.ins[0] = 6;
    let code = compile(&[tap, br, yes, no, add, cmp]);
    assert!(code.contains("function onTap()"), "{code}");
    assert!(code.contains("(score + 1) > (3)"), "{code}");
    assert!(code.contains("self.text = \"много\""), "{code}");
    assert!(code.contains("else"), "{code}");
    assert!(code.contains("self.text = \"мало\""), "{code}");
    // «Дальше» выполняется после if…end
    let end_pos = code.find("end\n  score").expect(&code);
    assert!(code.find("else").unwrap() < end_pos);
}

#[test]
fn unwired_nodes_do_not_run_and_forever_waits() {
    let mut st = ev(BlockKind::OnStart, 1);
    let mut f = ev(BlockKind::Forever, 2);
    let mut mv = ev(BlockKind::MoveBy, 3);
    mv.target = "self".into();
    let lonely = ev(BlockKind::RunLua, 4);
    st.out[0] = 2;
    f.out[0] = 3;
    let code = compile(&[st, f, mv, lonely]);
    assert!(code.contains("while true do"), "{code}");
    assert!(code.contains("wait()"), "{code}");
    assert!(!code.contains("print('ok')"), "{code}");
}

#[test]
fn old_flat_blocks_migrate_to_graph() {
    let flat = vec![
        BlockKind::OnTap.default_block(""),
        BlockKind::Repeat.default_block(""),
        BlockKind::AddVar.default_block(""),
        BlockKind::End.default_block(""),
        BlockKind::SetText.default_block("self"),
    ];
    let g = migrate(&flat);
    assert_eq!(g.len(), 4); // End исчезает
    assert!(g.iter().all(|b| b.id != 0));
    let code = compile(&flat);
    let (a, b) = (
        code.find("for _i").unwrap(),
        code.find("self.text").unwrap(),
    );
    assert!(a < b && code[a..b].contains("end"), "{code}");
}

#[test]
fn lua_sets_more_inspector_props_and_errors_go_to_console() {
    let dir = std::env::temp_dir().join(format!("pn_bp_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("nodes/menu")).unwrap();
    std::fs::write(
        dir.join("nodes/menu/menu.lua"),
        "local b = ready('res/nodes/menu/b')\nb.go = 'res/nodes/x'\nb.editor_visible = false\nb.script = 'a.lua'\nprint('привет консоль')\nlocal x = nil + 1\n",
    )
    .unwrap();
    let mut n = node("menu", "menu");
    n.script = "nodes/menu/menu.lua".into();
    n.elems = vec![Element {
        id: "b".into(),
        ty: ElemType::Button,
        ..Default::default()
    }];
    let p = Project {
        dir: dir.to_str().unwrap().into(),
        start: "menu".into(),
        nodes: vec![n],
        ..Default::default()
    };
    pocketnodes::core::log::clear();
    let pl = Play::new();
    pl.start(&p, "menu");
    let e = &pl.st().pr.nodes[0].elems[0];
    assert_eq!(e.go, "res/nodes/x");
    assert!(!e.editor_visible);
    assert_eq!(e.script, "a.lua");
    let lines = pocketnodes::core::log::entries();
    assert!(
        lines.iter().any(|l| l.text.contains("привет консоль")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.level == pocketnodes::core::log::Level::Error),
        "{lines:?}"
    );
}

#[test]
fn graph_survives_save_and_load() {
    let dir = std::env::temp_dir().join(format!("pn_bp_io_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut a = ev(BlockKind::OnTap, 1);
    a.x = 30.0;
    a.y = 40.0;
    a.out[0] = 2;
    let mut b = ev(BlockKind::SetPos, 2);
    b.ins[0] = 3;
    b.x = 270.0;
    let c = ev(BlockKind::DRand, 3);
    let mut n = node("menu", "menu");
    n.blocks = vec![a, b, c];
    let p = Project {
        dir: dir.to_str().unwrap().into(),
        start: "menu".into(),
        nodes: vec![n],
        ..Default::default()
    };
    assert!(pocketnodes::scene::io::save_project(&p));
    let q = pocketnodes::scene::io::load_project(dir.to_str().unwrap()).unwrap();
    let bl = &q.nodes[0].blocks;
    assert_eq!(bl.len(), 3);
    assert_eq!(bl[0].out[0], 2);
    assert_eq!(bl[1].ins[0], 3);
    assert_eq!((bl[1].x, bl[0].y), (270.0, 40.0));
    assert_eq!(bl[2].kind, BlockKind::DRand);
}

#[test]
fn one_line_conditions_like_rust() {
    use pocketnodes::scene::blocks::lua_cond;
    assert_eq!(lua_cond("{var} > 0"), "var > 0");
    assert_eq!(lua_cond("{score} < 10"), "score < 10");
    assert_eq!(lua_cond("{hp} <= 10 && {alive}"), "hp <= 10 and alive");
    assert_eq!(lua_cond("{a} != {b} || !{dead}"), "a ~= b or not dead");
    assert_eq!(lua_cond("{p.x + 1} >= 5"), "(p.x + 1) >= 5");
    assert_eq!(lua_cond("{name} == \"a&&b!{x}\""), "name == \"a&&b!{x}\"");
    assert_eq!(lua_cond("score > 0 and hp < 5"), "score > 0 and hp < 5");
    assert_eq!(lua_cond(""), "true");
    let mut t = ev(BlockKind::OnTap, 1);
    let mut f = ev(BlockKind::If, 2);
    f.a = "{var} > 0".into();
    let mut s = ev(BlockKind::SetText, 3);
    s.a = "ок".into();
    t.out[0] = 2;
    f.out[0] = 3;
    let code = compile(&[t, f, s]);
    assert!(code.contains("if var > 0 then"), "{code}");
}

#[test]
fn old_if_fields_become_one_line() {
    let mut b = Block {
        kind: BlockKind::If,
        a: "score".into(),
        b: ">".into(),
        c: "3".into(),
        id: 1,
        ..Default::default()
    };
    pocketnodes::scene::blocks::upgrade_if(&mut b);
    assert_eq!(b.a, "{score} > 3");
    assert!(b.b.is_empty() && b.c.is_empty());
}

#[test]
fn kismet_style_blocks_compile() {
    let mut start = ev(BlockKind::OnStart, 1);
    start.out[0] = 2;
    let mut once = ev(BlockKind::DoOnce, 2);
    once.out[0] = 3;
    let mut log = ev(BlockKind::Log, 3);
    log.ins[0] = 4;
    let mut clamp = ev(BlockKind::DClamp, 4);
    (clamp.a, clamp.b, clamp.c) = ("15".into(), "0".into(), "10".into());
    let lua = compile(&[start, once, log, clamp]);
    assert!(lua.starts_with("local _pn_once2"), "{lua}");
    assert!(lua.contains("print(") && lua.contains("math.min("), "{lua}");
}

#[test]
fn container_wraps_rows_and_scrolls() {
    let mut n = node("n", "n");
    let el = |id: &str, w: f32, h: f32, parent: &str| Element {
        id: id.into(),
        w,
        h,
        parent: parent.into(),
        ..Default::default()
    };
    n.elems = vec![
        el("box", 220.0, 60.0, ""),
        el("a", 90.0, 40.0, "box"),
        el("b", 90.0, 40.0, "box"),
        el("c", 90.0, 40.0, "box"),
    ];
    n.elems[0].layout = true;
    assert_eq!(n.world_pos(2), (106.0, 8.0));
    assert_eq!(n.world_pos(3), (8.0, 56.0));
    n.elems[0].scroll = 48.0;
    assert_eq!(n.world_pos(3), (8.0, 8.0));
    assert!(!n.is_visible(1, true));
}

#[test]
fn shared_node_after_both_branches_is_emitted_twice() {
    // Старт → Повторить 5 (Готово) → Если → (Да: задать var=win | Нет: задать var=defeat) → оба ведут в ОДИН «Перейти на ноду».
    let mut st = ev(BlockKind::OnStart, 1);
    let mut rep = ev(BlockKind::Repeat, 2);
    rep.a = "5".into();
    let mut iff = ev(BlockKind::If, 3);
    iff.a = "{x} > 1".into();
    let mut yes = ev(BlockKind::SetVar, 4);
    (yes.a, yes.b) = ("res".into(), "win".into());
    let mut no = ev(BlockKind::SetVar, 5);
    (no.a, no.b) = ("res".into(), "defeat".into());
    let mut go = ev(BlockKind::GoNode, 6);
    (go.a, go.b) = ("win".into(), "up".into());
    st.out[0] = 2;
    rep.out = [0, 3, 0];
    iff.out = [4, 5, 0];
    yes.out[0] = 6;
    no.out[0] = 6;
    let code = compile(&[st, rep, iff, yes, no, go]);
    assert_eq!(code.matches("go(\"win\"").count(), 2, "{code}");
}

#[test]
fn compare_takes_any_number_of_conditions_in_one_line() {
    use pocketnodes::scene::blocks::compare_tail;
    assert_eq!(compare_tail(""), None);
    assert_eq!(
        compare_tail("&& {hp} > 3 || {x} == 2").unwrap(),
        "and hp > 3 or x == 2"
    );
    // без ведущего знака — соединяем через «и»
    assert_eq!(
        compare_tail("{hp} > 3 && !{dead}").unwrap(),
        "and hp > 3 and not dead"
    );
    assert_eq!(compare_tail("or {a} != {b}").unwrap(), "or a ~= b");

    let mut t = ev(BlockKind::OnTap, 1);
    let mut f = ev(BlockKind::If, 2);
    let mut s = ev(BlockKind::SetText, 3);
    s.a = "ок".into();
    let mut cmp = Block {
        id: 4,
        a: "score".into(),
        b: "3".into(),
        c: ">".into(),
        target: "&& {hp} <= 10 || {a} == {b} && {c} != 0".into(),
        ..BlockKind::DCompare.default_block("")
    };
    t.out[0] = 2;
    f.out[0] = 3;
    f.ins[0] = 4;
    cmp.target = cmp.target.clone();
    let code = compile(&[t, f, s, cmp]);
    assert!(
        code.contains("((score) > (3)) and hp <= 10 or a == b and c ~= 0"),
        "{code}"
    );
    // собранный скрипт — корректный Lua
    let l = pocketnodes::lua::Lua::new();
    let src = format!(
        "score, hp, a, b, c = 5, 99, 1, 1, 7\nlocal r = {}\nreturn r",
        code.split("if ")
            .nth(1)
            .unwrap()
            .split(" then")
            .next()
            .unwrap()
    );
    assert!(l.load(&src, "t").is_ok(), "{src}");
}

#[test]
fn fps_mode_roundtrip_and_caps() {
    use pocketnodes::core::types::FpsMode;
    for m in FpsMode::ALL {
        assert_eq!(FpsMode::parse(m.name()), m);
    }
    assert_eq!(FpsMode::Device.cap(), None);
    assert_eq!(FpsMode::Max.cap(), None);
    assert_eq!(FpsMode::F90.cap(), Some(90.0));
    assert_eq!(FpsMode::Max.code(), -1);
    // по кругу: устройство → 30 → 60 → 90 → 120 → максимум → устройство
    let mut m = FpsMode::Device;
    let mut seen = vec![];
    for _ in 0..6 {
        seen.push(m.code());
        m = m.next();
    }
    assert_eq!(seen, vec![0, 30, 60, 90, 120, -1]);
    assert_eq!(m, FpsMode::Device);

    let dir = std::env::temp_dir().join(format!("pn_fps_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for m in FpsMode::ALL {
        let p = Project {
            dir: dir.to_str().unwrap().into(),
            start: "menu".into(),
            nodes: vec![node("menu", "menu")],
            fps: m,
            ..Default::default()
        };
        assert!(pocketnodes::scene::io::save_project(&p));
        let q = pocketnodes::scene::io::load_project(dir.to_str().unwrap()).unwrap();
        assert_eq!(q.fps, m);
    }
}

/// Граф со скриншота: Повторить → (Готово) → Если → обе ветки задают переменную и ведут в ОДИН «Перейти на ноду».
fn simulator_project(x: i64) -> Project {
    let mut st = ev(BlockKind::OnStart, 1);
    let mut rep = ev(BlockKind::Repeat, 2);
    rep.a = "3".into();
    let mut add = ev(BlockKind::AddVar, 3);
    (add.a, add.b) = ("ticks".into(), "1".into());
    let mut wait = ev(BlockKind::Wait, 4);
    wait.a = "0.05".into();
    let mut iff = ev(BlockKind::If, 5);
    iff.a = "{x} > 1".into();
    let mut yes = ev(BlockKind::SetVar, 6);
    (yes.a, yes.b) = ("result".into(), "win".into());
    let mut no = ev(BlockKind::SetVar, 7);
    (no.a, no.b) = ("result".into(), "defeat".into());
    let mut go = ev(BlockKind::GoNode, 8);
    (go.a, go.b) = ("win".into(), "up".into());
    st.out[0] = 2;
    rep.out = [3, 5, 0];
    add.out[0] = 4;
    iff.out = [6, 7, 0];
    yes.out[0] = 8;
    no.out[0] = 8;
    let mut sim = node("simulator", "simulator");
    sim.blocks = vec![st, rep, add, wait, iff, yes, no, go];
    Project {
        dir: std::env::temp_dir().to_str().unwrap().into(),
        start: "simulator".into(),
        nodes: vec![sim, node("win", "win")],
        vars: vec![
            Var {
                name: "x".into(),
                value: VarValue::Int(x),
            },
            Var {
                name: "ticks".into(),
                value: VarValue::Int(0),
            },
            Var {
                name: "result".into(),
                value: VarValue::Str(String::new()),
            },
        ],
        ..Default::default()
    }
}

#[test]
fn go_node_runs_after_repeat_done_on_both_branches() {
    for (x, want) in [(5, "win"), (0, "defeat")] {
        let p = simulator_project(x);
        let pl = Play::new();
        pl.start(&p, "simulator");
        for _ in 0..90 {
            pl.update(1.0 / 60.0);
        }
        assert_eq!(pl.error(), "", "x={x}");
        assert_eq!(pl.text("{ticks} {result}"), format!("3 {want}"), "x={x}");
        assert_eq!(pl.st().cur, "win", "x={x}: переход на ноду не сработал");
    }
}

#[test]
fn sequence_splits_many_outputs() {
    let mut seq = BlockKind::Sequence.default_block("");
    seq.id = 2;
    seq.add_seq_out(); // slot 3 (Выход 4)
    seq.add_seq_out(); // slot 4 (Выход 5)
    seq.set_out(0, 3);
    seq.set_out(1, 4);
    seq.set_out(2, 5);
    seq.set_out(3, 6);
    seq.set_out(4, 7);
    let mut start = BlockKind::OnStart.default_block("");
    start.id = 1;
    start.out[0] = 2;
    let mut blocks = vec![start, seq];
    for (idx, val) in [(3u32, "1"), (4, "2"), (5, "3"), (6, "4"), (7, "5")] {
        let mut sv = BlockKind::SetVar.default_block("");
        sv.id = idx;
        sv.a = "seq_res".into();
        sv.b = val.into();
        blocks.push(sv);
    }
    let code = compile(&blocks);
    assert!(code.contains("seq_res = 1"));
    assert!(code.contains("seq_res = 5"));
}

#[test]
fn http_and_lua_blocks_compile() {
    let mut start = BlockKind::OnStart.default_block("");
    start.id = 1;
    start.out[0] = 2;
    let mut get = BlockKind::HttpGet.default_block("");
    get.id = 2;
    get.a = "https://example.com/api".into();
    get.b = "srv_data".into();
    get.out[1] = 3;
    let mut call = BlockKind::LuaCall.default_block("");
    call.id = 3;
    call.a = "on_loaded".into();
    call.b = "srv_data".into();
    let code = compile(&[start, get, call]);
    assert!(code.contains(r#"http.get("https://example.com/api""#));
    assert!(code.contains("srv_data = _resp"));
    assert!(code.contains("on_loaded(srv_data)"));
}

#[test]
fn press_event_compiles_to_began() {
    let mut e = BlockKind::OnPress.default_block("");
    e.id = 1;
    e.out[0] = 2;
    let mut sp = BlockKind::SetProp.default_block("self");
    sp.id = 2;
    sp.a = "scale".into();
    sp.b = "0.9".into();
    let code = compile(&[e, sp]);
    assert!(code.contains("function onBegan(ev)"), "{code}");
    assert!(code.contains("self[\"scale\"] = 0.9"), "{code}");
}

#[test]
fn tap_plus_release_pair_acts_as_press_release() {
    let mut t = BlockKind::OnTap.default_block("");
    t.id = 1;
    let mut r = BlockKind::OnRelease.default_block("");
    r.id = 2;
    let code = compile(&[t, r]);
    assert!(code.contains("function onBegan(ev)"), "{code}");
    assert!(code.contains("function onRelease"), "{code}");
    let mut t = BlockKind::OnTap.default_block("");
    t.id = 1;
    assert!(compile(&[t]).contains("function onTap()"));
}

#[test]
fn any_parameter_accepts_variable_or_expression() {
    let mut s = BlockKind::OnStart.default_block("");
    s.id = 1;
    s.out[0] = 2;
    let mut sp = BlockKind::SetProp.default_block("");
    sp.id = 2;
    sp.target = "=who".into();
    sp.a = "={prop}".into();
    sp.b = "=val".into();
    sp.out[0] = 3;
    let mut sv = BlockKind::SetVar.default_block("");
    sv.id = 3;
    sv.a = "slot_{n}".into();
    sv.b = "5".into();
    sv.out[0] = 4;
    let mut vis = BlockKind::SetVisible.default_block("self");
    vis.id = 4;
    vis.a = "=flag".into();
    vis.out[0] = 5;
    let mut go = BlockKind::GoNode.default_block("");
    go.id = 5;
    go.a = "={target_node}".into();
    go.b = "={fx}".into();
    let code = compile(&[s, sp, sv, vis, go]);
    assert!(
        code.contains("_pn_tg(who)[tostring(prop)] = (val)"),
        "{code}"
    );
    assert!(code.contains("_G[\"slot_\" .. tostring(n)] = 5"), "{code}");
    assert!(code.contains("self.visible = _pn_bool(flag)"), "{code}");
    assert!(
        code.contains("go(tostring(target_node), tostring(fx))"),
        "{code}"
    );
}

#[test]
fn touch_events_can_target_another_object() {
    let mut e = BlockKind::OnPress.default_block("");
    e.id = 1;
    e.target = "btn2".into();
    let mut r = BlockKind::OnRelease.default_block("");
    r.id = 2;
    r.target = "=who".into();
    let code = compile(&[e, r]);
    assert!(
        code.contains("ready(\"btn2\").onBegan = function(ev)"),
        "{code}"
    );
    assert!(
        code.contains("_pn_tg(who).onRelease = function(x, y)"),
        "{code}"
    );
}
