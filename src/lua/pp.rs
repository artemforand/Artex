//! Препроцессор Lua: добавляет к языку то, что привычно по Python.
//!
//!   x += 1   -= *= /= //= %= **= &= |= ^= <<= >>= ..=     (составные присваивания)
//!   a ** b                                                  (степень, как `^`)
//!   a != b                                                  (как `~=`)
//!
//! `x += expr` превращается в `x = x + (expr)`. Номера строк сохраняются, поэтому
//! ошибки Lua указывают на правильную строку исходного скрипта.
//! Замечание: `^=` — это XOR (как в Python), степень — `**=`.
use super::syntax::{lex, Kind, Token};

fn text(src: &[char], t: &Token) -> String {
    src[t.start..t.end].iter().collect()
}

fn binop(compound: &str) -> Option<&'static str> {
    Some(match compound {
        "+=" => "+",
        "-=" => "-",
        "*=" => "*",
        "/=" => "/",
        "//=" => "//",
        "%=" => "%",
        "**=" => "^",
        "^=" => "~",
        "&=" => "&",
        "|=" => "|",
        "<<=" => "<<",
        ">>=" => ">>",
        "..=" => "..",
        _ => return None,
    })
}

struct Sig<'a> {
    src: &'a [char],
    toks: Vec<Token>,
}
impl<'a> Sig<'a> {
    fn t(&self, i: usize) -> String {
        text(self.src, &self.toks[i])
    }
    fn is(&self, i: usize, s: &str) -> bool {
        let t = &self.toks[i];
        t.end - t.start == s.chars().count()
            && self.src[t.start..t.end].iter().copied().eq(s.chars())
    }
    fn kind(&self, i: usize) -> Kind {
        self.toks[i].kind
    }
    /// индекс открывающей скобки для закрывающей в позиции k
    fn match_open(&self, k: usize, open: &str, close: &str) -> Option<usize> {
        let mut depth = 0i32;
        let mut i = k as isize;
        while i >= 0 {
            let u = i as usize;
            if self.kind(u) == Kind::Op {
                if self.is(u, close) {
                    depth += 1;
                } else if self.is(u, open) {
                    depth -= 1;
                    if depth == 0 {
                        return Some(u);
                    }
                }
            }
            i -= 1;
        }
        None
    }
    /// Начало цели присваивания, заканчивающейся на токене `end`.
    fn target_start(&self, end: usize) -> Option<usize> {
        let mut k = end;
        let mut first = true;
        loop {
            match self.kind(k) {
                Kind::Name => {
                    if k >= 1 && self.is(k - 1, ".") {
                        if k < 2 {
                            return None;
                        }
                        k -= 2;
                        first = false;
                        continue;
                    }
                    if k >= 1 && self.is(k - 1, ":") {
                        return None;
                    }
                    return Some(k);
                }
                Kind::Op if self.is(k, "]") => {
                    let o = self.match_open(k, "[", "]")?;
                    if o == 0 {
                        return None;
                    }
                    k = o - 1;
                    first = false;
                }
                Kind::Op if self.is(k, ")") && !first => {
                    let o = self.match_open(k, "(", ")")?;
                    let callee = o >= 1
                        && (self.kind(o - 1) == Kind::Name
                            || self.is(o - 1, "]")
                            || self.is(o - 1, ")"));
                    if callee {
                        k = o - 1;
                    } else {
                        return Some(o);
                    }
                }
                _ => return None,
            }
        }
    }
    /// Можно ли здесь начинать оператор (а не выражение)?
    fn statement_start(&self, start: usize) -> bool {
        if start == 0 {
            return true;
        }
        let p = start - 1;
        match self.kind(p) {
            Kind::Name | Kind::Number | Kind::Str => true,
            Kind::Keyword => matches!(
                self.t(p).as_str(),
                "then" | "do" | "else" | "repeat" | "end" | "true" | "false" | "nil"
            ),
            Kind::Op => {
                self.is(p, ";")
                    || self.is(p, ")")
                    || self.is(p, "]")
                    || self.is(p, "}")
                    || self.is(p, "...")
            }
            _ => false,
        }
    }
    /// Конец выражения, начинающегося с токена `from`: индекс последнего токена.
    fn expr_end(&self, from: usize) -> Option<usize> {
        let n = self.toks.len();
        let mut nest = 0i32;
        let mut need = true;
        let mut last = None;
        let mut i = from;
        while i < n {
            let k = self.kind(i);
            let tx = self.t(i);
            if nest > 0 {
                match (k, tx.as_str()) {
                    (Kind::Op, "(") | (Kind::Op, "[") | (Kind::Op, "{") => nest += 1,
                    (Kind::Op, ")") | (Kind::Op, "]") | (Kind::Op, "}") => nest -= 1,
                    (Kind::Keyword, "function")
                    | (Kind::Keyword, "if")
                    | (Kind::Keyword, "do")
                    | (Kind::Keyword, "repeat") => nest += 1,
                    (Kind::Keyword, "end") | (Kind::Keyword, "until") => nest -= 1,
                    _ => {}
                }
                last = Some(i);
                if nest == 0 {
                    need = false;
                }
                i += 1;
                continue;
            }
            if need {
                match (k, tx.as_str()) {
                    (Kind::Name, _) | (Kind::Number, _) | (Kind::Str, _) => {
                        need = false;
                    }
                    (Kind::Keyword, "true") | (Kind::Keyword, "false") | (Kind::Keyword, "nil") => {
                        need = false
                    }
                    (Kind::Op, "...") => need = false,
                    (Kind::Op, "(") | (Kind::Op, "{") => nest = 1,
                    (Kind::Keyword, "function") => nest = 1,
                    (Kind::Keyword, "not")
                    | (Kind::Op, "-")
                    | (Kind::Op, "#")
                    | (Kind::Op, "~") => {}
                    _ => break,
                }
            } else {
                match (k, tx.as_str()) {
                    (Kind::Op, "(") | (Kind::Op, "[") | (Kind::Op, "{") => nest = 1,
                    (Kind::Str, _) => {}
                    (Kind::Op, ".") | (Kind::Op, ":") => need = true,
                    (Kind::Op, o) if is_binary(o) => need = true,
                    (Kind::Keyword, "and") | (Kind::Keyword, "or") => need = true,
                    _ => break,
                }
            }
            last = Some(i);
            i += 1;
        }
        if nest > 0 {
            None
        } else {
            last
        }
    }
}

fn is_binary(o: &str) -> bool {
    matches!(
        o,
        "+" | "-"
            | "*"
            | "/"
            | "//"
            | "%"
            | "^"
            | ".."
            | "=="
            | "~="
            | "<"
            | "<="
            | ">"
            | ">="
            | "&"
            | "|"
            | "~"
            | "<<"
            | ">>"
    )
}

/// Первый проход: `!=` -> `~=`, `**` -> `^` (токены вне строк и комментариев).
fn simple_pass(src: &[char]) -> Vec<char> {
    let toks = lex(src);
    let mut out = String::new();
    for t in &toks {
        let s = text(src, t);
        if t.kind == Kind::Op && s == "!=" {
            out.push_str("~=");
        } else if t.kind == Kind::Op && s == "**" {
            out.push('^');
        } else {
            out.push_str(&s);
        }
    }
    out.chars().collect()
}

/// Один составной оператор за раз; возвращает None, когда больше нечего менять.
fn rewrite_one(src: &[char]) -> Option<Vec<char>> {
    let all = lex(src);
    let toks: Vec<Token> = all
        .iter()
        .copied()
        .filter(|t| !matches!(t.kind, Kind::Space | Kind::Comment))
        .collect();
    let sig = Sig { src, toks };
    for oi in 1..sig.toks.len() {
        if sig.kind(oi) != Kind::Op {
            continue;
        }
        let op = sig.t(oi);
        let Some(bin) = binop(&op) else { continue };
        let Some(start) = sig.target_start(oi - 1) else {
            continue;
        };
        if !sig.statement_start(start) {
            continue;
        }
        let Some(end) = sig.expr_end(oi + 1) else {
            continue;
        };
        if end <= oi {
            continue;
        }
        // цель без пробелов и комментариев — копия не сдвигает строки
        let target: String = (start..oi).map(|k| sig.t(k)).collect();
        let mut out: String = src[..sig.toks[oi].start].iter().collect();
        out.push_str(&format!("= {target} {bin} ("));
        let body: String = src[sig.toks[oi].end..sig.toks[end].end].iter().collect();
        out.push_str(body.trim_start_matches([' ', '\t']));
        out.push(')');
        out.extend(src[sig.toks[end].end..].iter());
        return Some(out.chars().collect());
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExportType {
    Float,
    Int,
    Bool,
    Str,
    Auto,
}

impl ExportType {
    pub fn label(self) -> &'static str {
        match self {
            ExportType::Float => "float",
            ExportType::Int => "int",
            ExportType::Bool => "bool",
            ExportType::Str => "String",
            ExportType::Auto => "var",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportVar {
    pub name: String,
    pub ty: ExportType,
    pub default: String,
}

fn split_trailing_comment(s: &str) -> (&str, &str) {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            return (&s[..i], &s[i..]);
        }
        i += 1;
    }
    (s, "")
}

fn is_valid_ident(s: &str) -> bool {
    let mut ch = s.chars();
    match ch.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    ch.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn unquote_str(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn infer_export_type(ty_hint: Option<&str>, expr: &str) -> ExportType {
    if let Some(h) = ty_hint {
        match h.trim().to_ascii_lowercase().as_str() {
            "float" | "f32" | "f64" | "number" => return ExportType::Float,
            "int" | "i32" | "i64" | "integer" => return ExportType::Int,
            "bool" | "boolean" => return ExportType::Bool,
            "string" | "str" => return ExportType::Str,
            _ => {}
        }
    }
    let e = expr.trim();
    if (e.starts_with('"') && e.ends_with('"')) || (e.starts_with('\'') && e.ends_with('\'')) {
        ExportType::Str
    } else if e == "true" || e == "false" {
        ExportType::Bool
    } else if e.parse::<i64>().is_ok() {
        ExportType::Int
    } else if e.parse::<f64>().is_ok() {
        ExportType::Float
    } else {
        ExportType::Auto
    }
}

struct ParsedExport<'a> {
    name: &'a str,
    ty: ExportType,
    expr: &'a str,
    comment: &'a str,
}

fn parse_export_line(trim: &str) -> Option<ParsedExport<'_>> {
    let rest = if let Some(r) = trim.strip_prefix("@export") {
        r
    } else if let Some(r) = trim.strip_prefix("--@export") {
        r
    } else if let Some(r) = trim.strip_prefix("-- @export") {
        r
    } else {
        return None;
    };
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let mut r = rest.trim_start();
    if let Some(after_var) = r.strip_prefix("var") {
        if after_var.starts_with(char::is_whitespace) {
            r = after_var.trim_start();
        }
    }
    let (body, comment) = split_trailing_comment(r);
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let (lhs, expr) = match body.find('=') {
        Some(idx) => (body[..idx].trim(), body[idx + 1..].trim()),
        None => (body, ""),
    };
    let (name, ty_hint) = match lhs.find(':') {
        Some(idx) => (lhs[..idx].trim(), Some(lhs[idx + 1..].trim())),
        None => (lhs, None),
    };
    if !is_valid_ident(name) {
        return None;
    }
    let ty = infer_export_type(ty_hint, expr);
    Some(ParsedExport {
        name,
        ty,
        expr,
        comment,
    })
}

/// Извлекает все `@export`-переменные из Lua-скрипта (для инспектора и инстансов).
pub fn parse_exports(code: &str) -> Vec<ExportVar> {
    let mut out: Vec<ExportVar> = Vec::new();
    for line in code.lines() {
        let trim = line.trim();
        let Some(p) = parse_export_line(trim) else {
            continue;
        };
        let default = if p.expr.is_empty() {
            match p.ty {
                ExportType::Float => "0.0".into(),
                ExportType::Int => "0".into(),
                ExportType::Bool => "false".into(),
                ExportType::Str | ExportType::Auto => String::new(),
            }
        } else if p.ty == ExportType::Str {
            unquote_str(p.expr)
        } else {
            p.expr.to_string()
        };
        if let Some(ex) = out.iter_mut().find(|v| v.name == p.name) {
            ex.ty = p.ty;
            ex.default = default;
        } else {
            out.push(ExportVar {
                name: p.name.to_string(),
                ty: p.ty,
                default,
            });
        }
    }
    out
}

fn godot_pass(code: &str) -> String {
    if !code.contains("@export") && !code.contains("extends") {
        return code.to_string();
    }
    let mut out = String::with_capacity(code.len() + 64);
    for chunk in code.split_inclusive('\n') {
        let (line, nl) = if let Some(l) = chunk.strip_suffix('\n') {
            (l, "\n")
        } else {
            (chunk, "")
        };
        let (line, cr) = if let Some(l) = line.strip_suffix('\r') {
            (l, "\r")
        } else {
            (line, "")
        };
        let indent_len = line.len() - line.trim_start().len();
        let indent = &line[..indent_len];
        let trim = &line[indent_len..];
        if trim == "extends" || trim.starts_with("extends ") {
            out.push_str(indent);
            out.push_str("-- ");
            out.push_str(trim);
        } else if let Some(p) = parse_export_line(trim) {
            let val = if p.expr.is_empty() { "nil" } else { p.expr };
            out.push_str(indent);
            out.push_str("if ");
            out.push_str(p.name);
            out.push_str(" == nil then ");
            out.push_str(p.name);
            out.push_str(" = ");
            out.push_str(val);
            out.push_str(" end");
            if !p.comment.is_empty() {
                out.push(' ');
                out.push_str(p.comment);
            }
        } else {
            out.push_str(line);
        }
        out.push_str(cr);
        out.push_str(nl);
    }
    out
}

/// Преобразует исходный текст Lua (+ Python-подобные операторы) в обычный Lua.
/// `test = res:/plugins/имя` -> `test = plugin("res:/plugins/имя")`
fn plugin_pass(code: &str) -> String {
    if !code.contains("res:/") {
        return code.to_string();
    }
    let lines: Vec<String> = code
        .split('\n')
        .map(|line| {
            let Some((left, right)) = line.split_once('=') else {
                return line.to_string();
            };
            let name = left
                .trim()
                .strip_prefix("local ")
                .unwrap_or(left.trim())
                .trim();
            let path = right
                .split("--")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(';');
            let ident = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
            let is_plugin = ["res:/plugins/", "res://plugins/"]
                .iter()
                .any(|p| path.starts_with(p));
            if ident && is_plugin && !path.contains([' ', '"', '\'', '(', ')']) {
                format!("{left}= plugin(\"{path}\")")
            } else {
                line.to_string()
            }
        })
        .collect();
    lines.join("\n")
}

pub fn preprocess(code: &str) -> String {
    let g = godot_pass(&plugin_pass(code));
    if !g.contains('=') && !g.contains("**") {
        return g;
    }
    let mut src = simple_pass(&g.chars().collect::<Vec<_>>());
    for _ in 0..5000 {
        match rewrite_one(&src) {
            Some(next) => src = next,
            None => break,
        }
    }
    src.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::preprocess as pp;

    #[test]
    fn basic() {
        assert_eq!(pp("x += 1"), "x = x + (1)");
        assert_eq!(pp("x -= 2"), "x = x - (2)");
        assert_eq!(pp("x *= 3"), "x = x * (3)");
        assert_eq!(pp("x /= 4"), "x = x / (4)");
        assert_eq!(pp("x //= 4"), "x = x // (4)");
        assert_eq!(pp("x %= 4"), "x = x % (4)");
        assert_eq!(pp("x **= 2"), "x = x ^ (2)");
        assert_eq!(pp("x ^= 2"), "x = x ~ (2)");
        assert_eq!(pp("x <<= 1"), "x = x << (1)");
        assert_eq!(pp("x |= 1"), "x = x | (1)");
        assert_eq!(pp("s ..= 'a'"), "s = s .. ('a')");
    }

    #[test]
    fn fields_and_calls() {
        assert_eq!(pp("a.b[i].c += 1"), "a.b[i].c = a.b[i].c + (1)");
        assert_eq!(
            pp("ready(\"t\").x += 5"),
            "ready(\"t\").x = ready(\"t\").x + (5)"
        );
        assert_eq!(pp("t[#t] -= 1"), "t[#t] = t[#t] - (1)");
    }

    #[test]
    fn expression_extent() {
        assert_eq!(
            pp("x += a * 2 + f(1, 2)\ny = 3"),
            "x = x + (a * 2 + f(1, 2))\ny = 3"
        );
        assert_eq!(pp("x += 1\nx += 2"), "x = x + (1)\nx = x + (2)");
        assert_eq!(pp("x += -y"), "x = x + (-y)");
        assert_eq!(pp("x -= y - 1 -- note"), "x = x - (y - 1) -- note");
        assert_eq!(pp("x += not y and 1 or 2"), "x = x + (not y and 1 or 2)");
        assert_eq!(
            pp("x += (function() return 1 end)()"),
            "x = x + ((function() return 1 end)())"
        );
        assert_eq!(pp("x += #t; y = 2"), "x = x + (#t); y = 2");
        assert_eq!(pp("if a then x += 1 end"), "if a then x = x + (1) end");
        assert_eq!(pp("x += t.a.b"), "x = x + (t.a.b)");
        assert_eq!(pp("x += s:len()"), "x = x + (s:len())");
        assert_eq!(pp("x += {1,2}[1]"), "x = x + ({1,2}[1])");
    }

    #[test]
    fn lines_preserved() {
        let src = "a += 1\nb.c[\n 1 ] *= f(\n 2)\nlocal q = 3";
        let out = pp(src);
        assert_eq!(
            out.matches('\n').count(),
            src.matches('\n').count(),
            "{out}"
        );
    }

    #[test]
    fn untouched() {
        assert_eq!(
            pp("local s = 'x += 1' -- y += 1"),
            "local s = 'x += 1' -- y += 1"
        );
        assert_eq!(pp("if a ~= b then end"), "if a ~= b then end");
        assert_eq!(pp("local t = {a = 1}"), "local t = {a = 1}");
        assert_eq!(pp("return x += 1"), "return x += 1");
        assert_eq!(pp("f(x += 1)"), "f(x += 1)");
    }

    #[test]
    fn pythonisms() {
        assert_eq!(
            pp("if a != b then x = a ** 2 end"),
            "if a ~= b then x = a ^ 2 end"
        );
        assert_eq!(pp("local s = 'a != b ** c'"), "local s = 'a != b ** c'");
    }
}
