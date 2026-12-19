//! Автосборка плагинов: папке с .lua без info.json он создаётся сам.

pub fn prepare(project_dir: &str) {
    let Ok(rd) = std::fs::read_dir(format!("{project_dir}/plugins")) else {
        return;
    };
    for dir in rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        let info = dir.join("info.json");
        if info.exists() {
            continue;
        }
        let mut lua: Vec<String> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".lua"))
            .collect();
        lua.sort();
        let Some(first) = lua.first() else { continue };
        let entry = if lua.iter().any(|n| n == "main.lua") {
            "main.lua"
        } else {
            first
        };
        let name = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .replace('"', "'");
        let json = format!("{{\n  \"name\": \"{name}\",\n  \"version\": \"1.0\",\n  \"type\": \"lua\",\n  \"entry\": \"{entry}\"\n}}\n");
        let _ = std::fs::write(info, json);
    }
}
