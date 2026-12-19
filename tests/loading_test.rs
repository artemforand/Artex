use pocketnodes::scene::blocks::{compile, BlockKind};
use pocketnodes::scene::model::*;
use pocketnodes::script::play::Play;

#[test]
fn load_block_reaches_100() {
    let block = BlockKind::LoadRes;
    let start = BlockKind::OnStart;
    let code = compile(&[start.default_block(""), block.default_block("")]);
    assert!(code.contains("load_resources(\"load\")"), "{code}");
    let t = Element {
        id: "t".into(),
        ty: ElemType::Text,
        ..Default::default()
    };
    let mut say = BlockKind::RunLua.default_block("");
    say.a = "ready('res/nodes/n/t').text = tostring(load)".into();
    let n = Node {
        id: "n".into(),
        name: "n".into(),
        elems: vec![t],
        blocks: vec![start.default_block(""), block.default_block(""), say],
        ..Default::default()
    };
    let p = Project {
        nodes: vec![n],
        start: "n".into(),
        ..Default::default()
    };
    let play = Play::default();
    play.start(&p, "n");
    for _ in 0..10 {
        play.update(0.016);
    }
    assert_eq!(play.st().pr.nodes[0].find("t").unwrap().text, "100");
}
