pub mod ffi;
pub mod pp;
pub mod state;
pub mod syntax;
pub use state::{fmt_float, Lua, L};

/// Проверка синтаксиса скрипта (с учётом `+=` и т.п.). None — всё хорошо.
pub fn check_code(code: &str) -> Option<String> {
    let lua = Lua::bare();
    let pp = pp::preprocess(code);
    match lua.l.load(&pp, "script") {
        Ok(()) => None,
        Err(e) => {
            let e = e.strip_prefix("script:").unwrap_or(&e).to_string();
            match e.split_once(':') {
                Some((line, rest))
                    if line.chars().all(|c| c.is_ascii_digit()) && !line.is_empty() =>
                {
                    Some(format!("Строка {line}:{rest}"))
                }
                _ => Some(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn check() {
        assert_eq!(check_code("score += 1\nlocal t = {}\nt.x *= 2"), None);
        let e = check_code("local a = 1\nlocal b = = 2").unwrap();
        assert!(e.starts_with("Строка 2:"), "{e}");
        assert!(check_code("x +=").is_some());
    }
}
