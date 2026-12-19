//! Пути вида res/... (как res:// в Godot): res/ — это папка проекта.
//!   res/images/cat.png          картинка
//!   res/nodes/node1/            папка ноды (скрипты)
//!   res/nodes/node1/text1       элемент text1 ноды node1 (в Lua)

/// "res://a/b", "res:/a/b", "res/a/b" -> "a/b". Второе значение — был ли префикс res.
pub fn res_rel(p: &str) -> (String, bool) {
    let mut p = p.to_string();
    let mut had = false;
    for pre in ["res://", "res:/", "res/"] {
        if let Some(rest) = p.strip_prefix(pre) {
            p = rest.to_string();
            had = true;
            break;
        }
    }
    if p == "res" {
        p.clear();
        had = true;
    }
    (p.trim_matches('/').to_string(), had)
}

pub fn rel(p: &str) -> String {
    res_rel(p).0
}

pub fn split(rel: &str) -> Vec<String> {
    if rel.is_empty() {
        Vec::new()
    } else {
        rel.split('/').map(|s| s.to_string()).collect()
    }
}

/// Путь не должен выходить из папки проекта.
pub fn safe(rel: &str) -> bool {
    if rel.contains('\\') || rel.contains('\0') {
        return false;
    }
    split(rel)
        .iter()
        .all(|s| !s.is_empty() && s != ".." && s != ".")
}

pub fn res_path(rel: &str) -> String {
    if rel.is_empty() {
        "res/".into()
    } else {
        format!("res/{rel}")
    }
}

/// Путь для показа человеку, как в Godot: res://images/a.png.
pub fn disp(p: &str) -> String {
    format!("res://{}", rel(p))
}

pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// Допустимое имя файла / папки / ноды.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.chars().count() <= 64
        && !n.starts_with('.')
        && !n
            .chars()
            .any(|c| (c as u32) < 32 || "/\\:*?\"<>|".contains(c))
}

/// Путь картинки относительно папки проекта. Голое имя = images/имя (старые проекты).
pub fn img_rel(text: &str) -> String {
    let r = rel(text);
    if r.contains('/') {
        r
    } else {
        format!("images/{r}")
    }
}

pub fn node_dir_rel(node_name: &str) -> String {
    format!("nodes/{node_name}")
}

pub fn parent_of(r: &str) -> String {
    r.rfind('/').map(|k| r[..k].to_string()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        assert_eq!(rel("res://a/b"), "a/b");
        assert_eq!(rel("res/nodes/node1/"), "nodes/node1");
        assert_eq!(res_rel("res"), (String::new(), true));
        assert_eq!(rel("text1"), "text1");
        assert!(!safe("../x"));
        assert!(safe("a/b.lua"));
        assert!(valid_name("Меню") && !valid_name("a/b") && !valid_name(".x"));
        assert_eq!(img_rel("cat.png"), "images/cat.png");
        assert_eq!(img_rel("res/images/cat.png"), "images/cat.png");
    }
}
