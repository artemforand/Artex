//! Скриншоты редактора формул: `cargo run --release --example formula_shot <папка>`.
use pocketnodes::app::App;
use pocketnodes::platform::headless::Headless;
use pocketnodes::scene::blocks::{Block, BlockKind};
use pocketnodes::scene::{ElemType, Element, Node, Project, Var, VarValue};

fn main() {
    let out = std::env::args().nth(1).unwrap_or(".".into());
    let script = std::env::args()
        .nth(2)
        .unwrap_or("5 shot f1.png\n6 end\n".into());
    let root = std::env::temp_dir().join("pn_shot_f");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut pf = Headless::new(
        std::env::var("FW")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(720),
        std::env::var("FH")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1600),
        &script.replace("\\n", "\n"),
        &out,
    );
    let mut app = App::new(root.to_str().unwrap());
    let mut node = Node {
        id: "win".into(),
        name: "win".into(),
        ..Default::default()
    };
    node.elems = vec![
        Element {
            id: "hero".into(),
            ty: ElemType::Image,
            x: 120.0,
            y: 300.0,
            w: 100.0,
            h: 40.0,
            ..Default::default()
        },
        Element {
            id: "btn1".into(),
            ty: ElemType::Button,
            x: 20.0,
            y: 80.0,
            w: 200.0,
            h: 60.0,
            ..Default::default()
        },
    ];
    let e1 = Block {
        id: 1,
        x: 0.0,
        y: 0.0,
        ..BlockKind::OnPress.default_block("self")
    };
    let mut s1 = Block {
        id: 2,
        x: 280.0,
        y: 20.0,
        ..BlockKind::SetProp.default_block("self")
    };
    s1.a = "x".into();
    s1.b = "=self.x + 10".into();
    let mut e = e1;
    e.out[0] = 2;
    node.elems[0].blocks = vec![e, s1];
    app.pr = Project {
        dir: root.to_str().unwrap().into(),
        start: "win".into(),
        nodes: vec![node],
        vars: vec![Var {
            name: "score".into(),
            value: VarValue::parse("42"),
        }],
        ..Default::default()
    };
    app.cur = "win".into();
    app.menu = false;
    app.sel = Some(0);
    app.blocks_open = true;
    app.sync_editor_vars();
    app.block_edit = Some((1, 2));
    app.open_formula_editor("blk", "Значение", "=self.x + 10", false);
    while pocketnodes::platform::Platform::running(&pf) {
        if !app.frame(&mut pf) {
            pocketnodes::platform::Platform::skipped(&mut pf);
        }
    }
    let b = &app.pr.nodes[0].elems[0].blocks[1];
    println!(
        "FORMULA {:?}",
        app.formula.as_ref().map(|f| (f.expr.clone(), f.cursor))
    );
    println!("RESULT a={:?} b={:?}", b.a, b.b);
}
