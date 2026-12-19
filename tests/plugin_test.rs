use pocketnodes::lua::pp::preprocess;
use pocketnodes::script::plugins::prepare;

#[test]
fn syntax_is_rewritten() {
    assert!(preprocess("test = res:/plugins/test\ntest.start()")
        .starts_with("test = plugin(\"res:/plugins/test\")"));
    assert!(!preprocess("s = \"res:/plugins/test\"").contains("plugin(\""));
}

#[test]
fn info_json_is_generated() {
    let dir = std::env::temp_dir().join("pn_plugin_test");
    std::fs::create_dir_all(dir.join("plugins/test")).unwrap();
    std::fs::write(dir.join("plugins/test/main.lua"), "function start() end").unwrap();
    prepare(dir.to_str().unwrap());
    let info = std::fs::read_to_string(dir.join("plugins/test/info.json")).unwrap();
    assert!(info.contains("\"entry\": \"main.lua\""));
}
