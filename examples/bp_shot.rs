//! Скриншоты Blueprint в headless: `cargo run --release --example bp_shot <папка>`.
use pocketnodes::app::App;
use pocketnodes::platform::headless::Headless;
use pocketnodes::scene::blocks::{Block, BlockKind};
use pocketnodes::scene::{ElemType, Element, Node, Project};

fn blk(kind: BlockKind, id: u32, x: f32, y: f32) -> Block {
    Block {
        id,
        x,
        y,
        ..kind.default_block("self")
    }
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or(".".into());
    let root = std::env::temp_dir().join("pn_shot_bp");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let script = "5 shot fit.png\n6 tap 590 689\n20 shot pick.png\n21 tap 520 474\n35 shot pickvar.png\n40 end\n";
    let mut pf = Headless::new(720, 1600, script, &out);
    let mut app = App::new(root.to_str().unwrap());
    let mut node = Node {
        id: "win".into(),
        name: "win".into(),
        ..Default::default()
    };
    node.elems = vec![Element {
        id: "image2".into(),
        ty: ElemType::Image,
        w: 100.0,
        h: 40.0,
        ..Default::default()
    }];
    let mut e1 = blk(BlockKind::OnPress, 1, 0.0, 0.0);
    let mut e2 = blk(BlockKind::OnRelease, 2, 0.0, 200.0);
    let mut s1 = blk(BlockKind::SetProp, 3, 280.0, 20.0);
    s1.a = "scale".into();
    s1.b = "0.9".into();
    let mut s2 = blk(BlockKind::SetProp, 4, 280.0, 220.0);
    s2.a = "={prop}".into();
    s2.b = "1".into();
    let lit = blk(BlockKind::DVar, 5, 20.0, 330.0);
    e1.out[0] = 3;
    e2.out[0] = 4;
    s2.ins[0] = 5;
    node.elems[0].blocks = vec![e1, e2, s1, s2, lit];
    app.pr = Project {
        dir: root.to_str().unwrap().into(),
        start: "win".into(),
        nodes: vec![node],
        ..Default::default()
    };
    app.cur = "win".into();
    app.menu = false;
    app.sel = Some(0);
    app.blocks_open = true;
    while pocketnodes::platform::Platform::running(&pf) {
        if !app.frame(&mut pf) {
            pocketnodes::platform::Platform::skipped(&mut pf);
        }
    }
    println!(
        "{}",
        pocketnodes::scene::blocks::compile(&app.pr.nodes[0].elems[0].blocks)
    );
}
