//! Воспроизведение: экземпляры-кнопки, двойное нажатие, повторный заход в ноду, «назад».
use pocketnodes::scene::*;
use pocketnodes::script::play::Play;
use std::fs;

fn el(id: &str, ty: ElemType, x: f32, y: f32, w: f32, h: f32) -> Element {
    Element {
        id: id.into(),
        ty,
        x,
        y,
        w,
        h,
        ..Default::default()
    }
}

fn project(name: &str) -> Project {
    let d = std::env::temp_dir().join(format!("pn_repro_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    for n in ["menu", "button", "shop", "brawlers"] {
        fs::create_dir_all(d.join(format!("nodes/{n}"))).unwrap();
    }
    fs::create_dir_all(d.join("sounds")).unwrap();
    fs::write(d.join("sounds/a.wav"), b"x").unwrap();
    let dir = d.to_str().unwrap().to_string();
    fs::write(
        d.join("nodes/button/button.lua"),
        "--@export nodes: String\n_G.calls = (calls or 0) + 1\nfunction onTap()\n  _G.taps_seen = (taps_seen or 0) + 1\n  go(nodes, \"left\")\nend\n",
    )
    .unwrap();
    for n in ["shop", "brawlers"] {
        fs::write(
            d.join(format!("nodes/{n}/{n}.lua")),
            "ready(\"back\").onTap = function() back(\"right\") end\n",
        )
        .unwrap();
    }
    let mut btn = Node {
        id: "button".into(),
        name: "button".into(),
        script: "nodes/button/button.lua".into(),
        ..Default::default()
    };
    let mut i2 = el("image2", ElemType::Image, 10.0, 10.0, 40.0, 40.0);
    i2.parent = "image1".into();
    btn.elems = vec![
        el("image1", ElemType::Image, 0.0, 0.0, 100.0, 100.0),
        i2,
        el("text1", ElemType::Text, 0.0, 60.0, 100.0, 30.0),
    ];
    let inst = |id: &str, y: f32, to: &str| Element {
        id: id.into(),
        ty: ElemType::Instance,
        source: "button".into(),
        x: 10.0,
        y,
        w: 100.0,
        h: 100.0,
        scale_x: 1.0,
        scale_y: 1.0,
        overrides: vec![("nodes".into(), to.into())],
        ..Default::default()
    };
    let mut snd = el("snd", ElemType::Sound, 0.0, 0.0, 10.0, 10.0);
    snd.text = "res/sounds/a.wav".into();
    snd.solid = true;
    snd.value = 1.0;
    let menu = Node {
        id: "menu".into(),
        name: "menu".into(),
        elems: vec![
            inst("shop_i", 10.0, "shop"),
            inst("braw_i", 150.0, "brawlers"),
            snd,
        ],
        ..Default::default()
    };
    let mk = |n: &str| Node {
        id: n.into(),
        name: n.into(),
        script: format!("nodes/{n}/{n}.lua"),
        elems: vec![el("back", ElemType::Button, 0.0, 0.0, 100.0, 50.0)],
        ..Default::default()
    };
    Project {
        dir,
        start: "menu".into(),
        nodes: vec![menu, btn, mk("shop"), mk("brawlers")],
        ..Default::default()
    }
}

fn run(pl: &Play, frames: usize) {
    for _ in 0..frames {
        pl.set_view(360.0, 640.0);
        pl.update(1.0 / 60.0);
    }
}

#[test]
fn tap_once_back_returns() {
    let p = project("a");
    let pl = Play::new();
    pl.set_view(360.0, 640.0);
    pl.start(&p, "menu");
    run(&pl, 60);
    assert_eq!(pl.error(), "");
    println!("sounds at start: {:?}", pl.drain_sounds().len());
    println!(
        "calls={} err={:?} elems={:?}",
        pl.text("{calls}"),
        pl.error(),
        pl.st().pr.nodes[0]
            .elems
            .iter()
            .map(|e| (e.id.clone(), e.x, e.y, e.w, e.h))
            .collect::<Vec<_>>()
    );
    pl.exec("_G.dbg = tostring(taps['res/nodes/menu/shop_i']) .. ',' .. tostring(taps['shop_i'])")
        .unwrap();
    println!("dbg={}", pl.text("{dbg}"));
    pl.exec("local n=0 for k,v in pairs(taps) do n=n+1 print('tap key', k) end")
        .unwrap();
    for round in 0..3 {
        pl.touch(0, 0, 50.0, 50.0);
        pl.touch(0, 1, 50.0, 50.0);
        run(&pl, 60);
        println!(
            "round {round}: cur={} history={:?} taps_seen={}",
            pl.st().cur,
            pl.st().history,
            pl.text("{taps_seen}")
        );
        assert_eq!(pl.st().cur, "shop", "round {round}");
        assert_eq!(
            pl.st().history.len(),
            1,
            "history should have exactly one entry, round {round}"
        );
        pl.touch(0, 0, 50.0, 25.0);
        pl.touch(0, 1, 50.0, 25.0);
        run(&pl, 60);
        println!(
            "round {round} back: cur={} history={:?}",
            pl.st().cur,
            pl.st().history
        );
        assert_eq!(pl.st().cur, "menu", "round {round}");
        println!("sounds after re-enter: {}", pl.drain_sounds().len());
        println!(
            "menu elems: {:?}",
            pl.st().pr.nodes[0]
                .elems
                .iter()
                .map(|e| e.id.clone())
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn element_script_signal_fires_once_after_reentry() {
    let mut p = project("b");
    let d = p.dir.clone();
    fs::write(
        format!("{d}/nodes/button/img.lua"),
        "self:connect(\"pressed\", function() _G.hits = (hits or 0) + 1; go(\"shop\") end)\n",
    )
    .unwrap();
    p.nodes[1].script = String::new();
    p.nodes[1].elems[0].script = "nodes/button/img.lua".into();
    let pl = Play::new();
    pl.start(&p, "menu");
    run(&pl, 60);
    assert_eq!(pl.error(), "");
    for round in 0..3 {
        let before: i64 = pl.text("{hits}").parse().unwrap_or(0);
        pl.touch(0, 0, 50.0, 50.0);
        pl.touch(0, 1, 50.0, 50.0);
        run(&pl, 60);
        let after: i64 = pl.text("{hits}").parse().unwrap_or(0);
        println!(
            "round {round}: hits {before} -> {after}, cur={}",
            pl.st().cur
        );
        assert_eq!(after - before, 1, "one tap must fire once (round {round})");
        pl.touch(0, 0, 50.0, 25.0);
        pl.touch(0, 1, 50.0, 25.0);
        run(&pl, 60);
        assert_eq!(pl.st().cur, "menu");
    }
}
