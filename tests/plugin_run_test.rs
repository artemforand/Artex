use pocketnodes::scene::model::*;
use pocketnodes::script::play::Play;

#[test]
fn plugin_runs_from_element_script() {
    let dir = std::env::temp_dir().join("pn_plugin_run");
    std::fs::create_dir_all(dir.join("plugins/test")).unwrap();
    std::fs::write(
        dir.join("plugins/test/util.lua"),
        "return { word = 'работает' }",
    )
    .unwrap();
    std::fs::write(
        dir.join("plugins/test/main.lua"),
        "local u = include('util')\nfunction start() ready('res/nodes/n/t').text = u.word end",
    )
    .unwrap();
    std::fs::write(dir.join("t.lua"), "test = res:/plugins/test\ntest.start()").unwrap();
    let t = Element {
        id: "t".into(),
        ty: ElemType::Text,
        script: "t.lua".into(),
        ..Default::default()
    };
    let n = Node {
        id: "n".into(),
        name: "n".into(),
        elems: vec![t],
        ..Default::default()
    };
    let p = Project {
        dir: dir.to_str().unwrap().into(),
        nodes: vec![n],
        start: "n".into(),
        ..Default::default()
    };
    let play = Play::default();
    play.start(&p, "n");
    assert_eq!(play.st().pr.nodes[0].find("t").unwrap().text, "работает");
}
