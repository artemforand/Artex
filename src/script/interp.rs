//! Подстановка `{выражение}` в тексты: `Счёт: {score}`, `{hp * 2}`, `{name:upper()}`.
//! Вычисляется Lua в глобальном окружении, поэтому работает с любыми глобальными
//! переменными проекта — и в редакторе, и во время игры. `{{` и `}}` — обычные скобки.
use crate::lua::ffi::LUA_TNIL;
use crate::lua::pp::preprocess;
use crate::lua::L;
use std::collections::HashMap;
use std::os::raw::c_int;

#[derive(Debug, PartialEq)]
pub enum Seg {
    Lit(String),
    Expr(String),
}

pub fn has_braces(s: &str) -> bool {
    s.contains('{') || s.contains('}')
}

pub fn segments(text: &str) -> Vec<Seg> {
    let ch: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut lit = String::new();
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i];
        if c == '{' && ch.get(i + 1) == Some(&'{') {
            lit.push('{');
            i += 2;
        } else if c == '}' && ch.get(i + 1) == Some(&'}') {
            lit.push('}');
            i += 2;
        } else if c == '{' {
            // ищем парную '}', учитывая вложенные скобки и строки
            let (mut depth, mut j, mut quote) = (1, i + 1, None::<char>);
            while j < ch.len() {
                let d = ch[j];
                match quote {
                    Some(q) => {
                        if d == '\\' {
                            j += 1;
                        } else if d == q {
                            quote = None;
                        }
                    }
                    None => match d {
                        '"' | '\'' => quote = Some(d),
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    },
                }
                j += 1;
            }
            if depth == 0 && j < ch.len() {
                let inner: String = ch[i + 1..j].iter().collect();
                if inner.trim().is_empty() {
                    lit.push_str("{}");
                } else {
                    if !lit.is_empty() {
                        out.push(Seg::Lit(std::mem::take(&mut lit)));
                    }
                    out.push(Seg::Expr(inner.trim().to_string()));
                }
                i = j + 1;
            } else {
                lit.extend(ch[i..].iter());
                i = ch.len();
            }
        } else {
            lit.push(c);
            i += 1;
        }
    }
    if !lit.is_empty() {
        out.push(Seg::Lit(lit));
    }
    out
}

#[derive(Default)]
pub struct Interp {
    /// выражение -> ссылка на скомпилированную функцию в реестре (None — не компилируется)
    cache: HashMap<String, Option<c_int>>,
}

const EXPR_LIMIT: c_int = 300_000;

impl Interp {
    /// Состояние Lua закрыто — ссылки больше не нужны.
    pub fn forget(&mut self) {
        self.cache.clear();
    }

    pub fn render(&mut self, l: L, text: &str) -> String {
        if !has_braces(text) {
            return text.to_string();
        }
        let mut out = String::new();
        for seg in segments(text) {
            match seg {
                Seg::Lit(s) => out.push_str(&s),
                Seg::Expr(e) => match self.eval(l, &e) {
                    Some(v) => out.push_str(&v),
                    None => {
                        out.push('{');
                        out.push_str(&e);
                        out.push('}');
                    }
                },
            }
        }
        out
    }

    /// Значение выражения; None — ошибка или nil (переменная не задана).
    pub fn eval(&mut self, l: L, expr: &str) -> Option<String> {
        if self.cache.len() > 300 {
            for (_, r) in self.cache.drain() {
                if let Some(r) = r {
                    l.unref(r);
                }
            }
        }
        let r = match self.cache.get(expr) {
            Some(r) => *r,
            None => {
                let code = format!("return {}", preprocess(expr));
                let r = if l.load(&code, "=выражение").is_ok() { Some(l.new_ref()) } else { None };
                self.cache.insert(expr.to_string(), r);
                r
            }
        }?;
        l.push_ref(r);
        if l.pcall_guarded(0, 1, EXPR_LIMIT).is_err() {
            return None;
        }
        let nil = l.ty(-1) == LUA_TNIL;
        let s = l.display(-1);
        l.pop(1);
        if nil { None } else { Some(s) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua::Lua;

    #[test]
    fn parse() {
        assert_eq!(segments("a {x} b"), vec![Seg::Lit("a ".into()), Seg::Expr("x".into()), Seg::Lit(" b".into())]);
        assert_eq!(segments("{{x}} {}"), vec![Seg::Lit("{x} {}".into())]);
        assert_eq!(segments("{ t[\"}\"] }"), vec![Seg::Expr("t[\"}\"]".into())]);
        assert_eq!(segments("открыта {"), vec![Seg::Lit("открыта {".into())]);
    }

    #[test]
    fn render() {
        let lua = Lua::new();
        lua.do_string("score = 5 name = 'Аня' ratio = 7 / 2 flag = true", "t").unwrap();
        let mut it = Interp::default();
        assert_eq!(it.render(*lua, "Счёт: {score}, {name}!"), "Счёт: 5, Аня!");
        assert_eq!(it.render(*lua, "{score * 2} {score += 1}"), "10 {score += 1}");
        assert_eq!(it.render(*lua, "{ratio} {flag} {math.floor(ratio)}"), "3.5 true 3");
        assert_eq!(it.render(*lua, "{nope} {1 +}"), "{nope} {1 +}");
        assert_eq!(it.render(*lua, "{name .. '!'}"), "Аня!");
        lua.do_string("score = 6", "t").unwrap();
        assert_eq!(it.render(*lua, "{score}"), "6");
        assert_eq!(it.render(*lua, "{(function() while true do end end)()}"), "{(function() while true do end end)()}");
    }
}
