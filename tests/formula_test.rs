//! Формулы из редактора (`=выражение`) в Blueprint-узлах работают при запуске игры.
use pocketnodes::scene::blocks::{Block, BlockKind};
use pocketnodes::scene::{ElemType, Element, Node, Project, Var, VarValue};
use pocketnodes::script::editor_vm;
use pocketnodes::script::play::Play;

fn ev(kind: BlockKind, id: u32) -> Block {
    Block {
        id,
        ..kind.default_block("self")
    }
}

fn project(formulas: &[(&str, &str)]) -> Project {
    let mut start = ev(BlockKind::OnStart, 1);
    let mut blocks = vec![];
    let mut chain = vec![];
    for (i, (name, f)) in formulas.iter().enumerate() {
        let mut b = ev(BlockKind::SetVar, 10 + i as u32);
        (b.a, b.b) = (name.to_string(), f.to_string());
        chain.push(b);
    }
    start.out[0] = chain.first().map_or(0, |b| b.id);
    for i in 0..chain.len().saturating_sub(1) {
        chain[i].out[0] = chain[i + 1].id;
    }
    blocks.push(start);
    blocks.extend(chain);
    let mut node = Node {
        id: "n".into(),
        name: "n".into(),
        ..Default::default()
    };
    node.elems = vec![
        Element {
            id: "hero".into(),
            ty: ElemType::Button,
            x: 100.0,
            y: 50.0,
            w: 40.0,
            h: 30.0,
            blocks,
            ..Default::default()
        },
        Element {
            id: "btn".into(),
            ty: ElemType::Button,
            x: 10.0,
            y: 10.0,
            w: 200.0,
            h: 60.0,
            ..Default::default()
        },
    ];
    Project {
        dir: std::env::temp_dir().to_str().unwrap().into(),
        start: "n".into(),
        nodes: vec![node],
        vars: ["a", "b", "c", "d", "e"]
            .iter()
            .map(|n| Var {
                name: n.to_string(),
                value: VarValue::Int(0),
            })
            .collect(),
        ..Default::default()
    }
}

fn run(formulas: &[(&str, &str)]) -> Box<Play> {
    let pl = Play::new();
    pl.start(&project(formulas), "n");
    for _ in 0..10 {
        pl.update(1.0 / 60.0);
    }
    assert_eq!(pl.error(), "");
    pl
}

#[test]
fn object_parameters_and_functions_work_at_runtime() {
    let pl = run(&[
        ("a", "=math.round(self.x * 1.5 + ready(\"btn\").w / 3)"), // 150 + 66.67 → 217
        ("b", "=math.clamp(self.x + self.w, 0, 100)"),             // 140 → 100
        ("c", "=(self.x + self.w / 2) * 2"),                       // 240
        ("d", "=(self.y + self.h / 2) > 60 and 1 or 0"),           // 65 > 60 → 1
        ("e", "=screen.w / 2 + ready(\"btn\").h"),
    ]);
    assert_eq!(pl.text("{a} {b} {c} {d}"), "217 100 240.0 1");
    // screen.w — ширина экрана игры (360 + высота кнопки 60)
    assert_eq!(pl.text("{e}").parse::<f64>().unwrap(), 420.0);
}

#[test]
fn editor_preview_matches_runtime_semantics() {
    let node = project(&[]).nodes.remove(0);
    editor_vm::set_all_vars(&[], &[]);
    editor_vm::set_scene_context(&node.elems, &[]);
    let me = node.elems[0].clone();
    let ev = |e: &str| editor_vm::eval_preview(e, Some(&me)).unwrap();
    let f = pocketnodes::app::formula_editor::fmt_res;
    assert_eq!(f(&ev("self.x + 10")), "110");
    assert_eq!(f(&ev("ready(\"btn\").w")), "200");
    assert_eq!(f(&ev("math.round(self.x / 3)")), "33");
    assert_eq!(f(&ev("self.alpha")), "1");
    assert!(editor_vm::eval_preview("ready(\"нет\").x", Some(&me)).is_err());
    // без выбранного объекта `self` не определён
    assert!(editor_vm::eval_preview("self.x", None).is_err());
}
