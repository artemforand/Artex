//! Замер кадра редактора Blueprint: `cargo run --release --example bench_blueprint [копий графа] [кадров] [shot.png]`.
//! Граф из скриншота (Повторить → Если → две ветки → «Перейти на ноду») размножается и панорамируется пальцем.
use pocketnodes::app::App;
use pocketnodes::platform::headless::Headless;
use pocketnodes::scene::blocks::{Block, BlockKind};
use pocketnodes::scene::{Node, Project};

fn blk(kind: BlockKind, id: u32, x: f32, y: f32) -> Block {
    Block {
        id,
        x,
        y,
        ..kind.default_block("self")
    }
}

fn graph(copies: usize) -> Vec<Block> {
    let mut v = Vec::new();
    for c in 0..copies {
        let (ox, oy) = ((c % 3) as f32 * 760.0, (c / 3) as f32 * 420.0);
        let b = (c * 10) as u32;
        let mut st = blk(BlockKind::OnStart, b + 1, ox, oy);
        let mut rep = blk(BlockKind::Repeat, b + 2, ox + 240.0, oy);
        rep.a = "5".into();
        let mut add = blk(BlockKind::AddVar, b + 3, ox + 480.0, oy);
        add.a = "timer".into();
        let mut iff = blk(BlockKind::If, b + 4, ox + 240.0, oy + 150.0);
        iff.a = "{x} > 1 && {y} < 5".into();
        let mut yes = blk(BlockKind::SetVar, b + 5, ox + 480.0, oy + 120.0);
        let mut no = blk(BlockKind::SetVar, b + 6, ox + 480.0, oy + 220.0);
        let mut go = blk(BlockKind::GoNode, b + 7, ox + 700.0, oy + 160.0);
        go.a = "win".into();
        let cmp = blk(BlockKind::DCompare, b + 8, ox, oy + 250.0);
        let rnd = blk(BlockKind::DRand, b + 9, ox - 10.0, oy + 330.0);
        st.out[0] = b + 2;
        rep.out = [b + 3, b + 4, 0];
        iff.out = [b + 5, b + 6, 0];
        yes.out[0] = b + 7;
        no.out[0] = b + 7;
        iff.ins[0] = b + 8;
        let mut cmp = cmp;
        cmp.ins[0] = b + 9;
        cmp.target = "&& {hp} > 3 || {x} == 2".into();
        v.extend([st, rep, add, iff, yes, no, go, cmp, rnd]);
    }
    v
}

fn main() {
    let copies: usize = std::env::args()
        .nth(1)
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let n: u64 = std::env::args()
        .nth(2)
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let shot = std::env::args().nth(3).unwrap_or_default();
    let root = std::env::temp_dir().join("pn_bench_bp");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut script = String::from("1 down 300 600\n");
    for f in 2..n {
        let t = f as f32 * 0.07;
        script += &format!(
            "{f} move {} {}\n",
            300.0 + 200.0 * t.sin(),
            600.0 + 150.0 * (t * 0.7).cos()
        );
    }
    if !shot.is_empty() {
        script += &format!("{} shot {shot}\n", n - 1);
    }
    script += &format!("{n} end\n");
    let mut pf = Headless::new(720, 1280, &script, ".");
    let mut app = App::new(root.to_str().unwrap());
    let mut node = Node {
        id: "simulator".into(),
        name: "simulator".into(),
        ..Default::default()
    };
    node.blocks = graph(copies);
    app.pr = Project {
        dir: root.to_str().unwrap().into(),
        start: "simulator".into(),
        nodes: vec![node],
        ..Default::default()
    };
    app.cur = "simulator".into();
    app.menu = false;
    app.blocks_open = true;
    let t = std::time::Instant::now();
    let mut drawn = 0u64;
    while pocketnodes::platform::Platform::running(&pf) {
        if app.frame(&mut pf) {
            drawn += 1;
        } else {
            pocketnodes::platform::Platform::skipped(&mut pf);
        }
    }
    println!(
        "{} узлов, {} кадров нарисовано, {:.2} мс/кадр",
        copies * 9,
        drawn,
        t.elapsed().as_secs_f64() * 1000.0 / drawn.max(1) as f64
    );
}
