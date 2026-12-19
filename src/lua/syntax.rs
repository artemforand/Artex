//! Лексер Lua (с расширениями: `+=`, `**`, `!=` ...). Используется и препроцессором,
//! и подсветкой синтаксиса в редакторе.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Space,
    Comment,
    Name,
    Keyword,
    Number,
    Str,
    Op,
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub kind: Kind,
    pub start: usize,
    pub end: usize,
}

pub const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// Имена, которые даёт сам движок (подсвечиваются как API).
pub const API_NAMES: &[&str] = &[
    "ready",
    "go",
    "back",
    "wait",
    "res",
    "orientation",
    "self",
    "exists",
    "node",
    "get_node",
    "print",
    "pairs",
    "ipairs",
    "type",
    "tostring",
    "tonumber",
    "math",
    "string",
    "table",
    "os",
    "io",
    "pcall",
    "error",
    "assert",
    "select",
    "next",
    "unpack",
    "setmetatable",
    "getmetatable",
    "rawget",
    "rawset",
    "coroutine",
    "utf8",
    "load",
    "require",
    "watch",
    "unwatch",
    "events",
    "preload",
    "connect",
    "disconnect",
    "emit",
    "bind",
    "set_texture",
    "texture",
];

pub fn is_keyword(s: &str) -> bool {
    KEYWORDS.contains(&s)
}

/// Допустимое имя глобальной переменной проекта.
pub fn is_identifier(s: &str) -> bool {
    let mut it = s.chars();
    match it.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    it.all(|c| c.is_ascii_alphanumeric() || c == '_') && !is_keyword(s)
}

/// Имя, которое переменная занимать не должна (стандартные библиотеки и API движка).
pub fn is_reserved(s: &str) -> bool {
    API_NAMES.contains(&s) || matches!(s, "taps" | "waiting" | "_G" | "_ENV" | "_VERSION")
}

const OPS3: &[&str] = &["...", "..=", "<<=", ">>=", "//=", "**="];
const OPS2: &[&str] = &[
    "..", "==", "~=", "!=", "<=", ">=", "//", "::", "<<", ">>", "**", "+=", "-=", "*=", "/=", "%=",
    "&=", "|=", "^=",
];

fn long_bracket(src: &[char], i: usize) -> Option<usize> {
    // [=*[  -> количество '=' ; i указывает на '['
    if src.get(i) != Some(&'[') {
        return None;
    }
    let mut j = i + 1;
    while src.get(j) == Some(&'=') {
        j += 1;
    }
    if src.get(j) == Some(&'[') {
        Some(j - i - 1)
    } else {
        None
    }
}

fn skip_long(src: &[char], from: usize, level: usize) -> usize {
    // from — сразу после открывающей скобки; возвращает позицию после закрывающей
    let mut i = from;
    while i < src.len() {
        if src[i] == ']' {
            let mut j = i + 1;
            let mut n = 0;
            while src.get(j) == Some(&'=') {
                n += 1;
                j += 1;
            }
            if n == level && src.get(j) == Some(&']') {
                return j + 1;
            }
        }
        i += 1;
    }
    src.len()
}

pub fn lex(src: &[char]) -> Vec<Token> {
    let mut out = Vec::new();
    let n = src.len();
    let mut i = 0;
    while i < n {
        let c = src[i];
        let start = i;
        let kind;
        if c.is_whitespace() {
            while i < n && src[i].is_whitespace() {
                i += 1;
            }
            kind = Kind::Space;
        } else if c == '-' && src.get(i + 1) == Some(&'-') {
            i += 2;
            if let Some(level) = long_bracket(src, i) {
                i = skip_long(src, i + level + 2, level);
            } else {
                while i < n && src[i] != '\n' {
                    i += 1;
                }
            }
            kind = Kind::Comment;
        } else if c == '@'
            && src
                .get(i + 1)
                .map_or(false, |d| d.is_ascii_alphabetic() || *d == '_')
        {
            i += 1;
            while i < n && (src[i].is_ascii_alphanumeric() || src[i] == '_') {
                i += 1;
            }
            kind = Kind::Keyword;
        } else if c.is_ascii_alphabetic() || c == '_' {
            while i < n && (src[i].is_ascii_alphanumeric() || src[i] == '_') {
                i += 1;
            }
            let w: String = src[start..i].iter().collect();
            kind = if is_keyword(&w) {
                Kind::Keyword
            } else {
                Kind::Name
            };
        } else if c.is_ascii_digit()
            || (c == '.' && src.get(i + 1).map_or(false, |d| d.is_ascii_digit()))
        {
            let hex = c == '0' && matches!(src.get(i + 1), Some('x') | Some('X'));
            i += if hex { 2 } else { 0 };
            while i < n {
                let d = src[i];
                let exp = if hex {
                    matches!(d, 'p' | 'P')
                } else {
                    matches!(d, 'e' | 'E')
                };
                if d.is_ascii_alphanumeric() || d == '.' || d == '_' {
                    i += 1;
                    if exp && matches!(src.get(i), Some('+') | Some('-')) {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            kind = Kind::Number;
        } else if c == '"' || c == '\'' {
            i += 1;
            while i < n && src[i] != c && src[i] != '\n' {
                if src[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            if i < n && src[i] == c {
                i += 1;
            }
            i = i.min(n);
            kind = Kind::Str;
        } else if let Some(level) = long_bracket(src, i) {
            i = skip_long(src, i + level + 2, level);
            kind = Kind::Str;
        } else {
            let rest = |k: usize| -> String { src[i..(i + k).min(n)].iter().collect() };
            let w3 = rest(3);
            let w2 = rest(2);
            if OPS3.contains(&w3.as_str()) {
                i += 3;
            } else if OPS2.contains(&w2.as_str()) {
                i += 2;
            } else {
                i += 1;
            }
            kind = Kind::Op;
        }
        out.push(Token {
            kind,
            start,
            end: i,
        });
    }
    out
}

// ---------------------------------------------------------------------------------
// Подсветка: классы для Java-стороны (индексы палитры).
pub const C_TEXT: i32 = 0;
pub const C_KEYWORD: i32 = 1;
pub const C_STRING: i32 = 2;
pub const C_NUMBER: i32 = 3;
pub const C_COMMENT: i32 = 4;
pub const C_OP: i32 = 5;
pub const C_FUNC: i32 = 6;
pub const C_API: i32 = 7;
pub const C_VAR: i32 = 8;
pub const C_ASSIGN: i32 = 9;

pub fn is_compound(op: &str) -> bool {
    matches!(
        op,
        "+=" | "-="
            | "*="
            | "/="
            | "//="
            | "%="
            | "**="
            | "^="
            | "&="
            | "|="
            | "<<="
            | ">>="
            | "..="
    )
}

/// Классы для текста (индексы в символах).
pub fn classify(chars: &[char], vars: &[String]) -> Vec<(usize, usize, i32)> {
    let toks = lex(chars);
    let sig: Vec<usize> = (0..toks.len())
        .filter(|&i| !matches!(toks[i].kind, Kind::Space | Kind::Comment))
        .collect();
    let mut class = vec![C_TEXT; toks.len()];
    for (si, &ti) in sig.iter().enumerate() {
        let t = toks[ti];
        let text: String = chars[t.start..t.end].iter().collect();
        let prev_dot = si > 0 && {
            let p = toks[sig[si - 1]];
            p.end - p.start == 1 && matches!(chars[p.start], '.' | ':')
        };
        let next_paren = si + 1 < sig.len() && {
            let nx = toks[sig[si + 1]];
            (nx.end - nx.start == 1 && chars[nx.start] == '(') || nx.kind == Kind::Str
        };
        class[ti] = match t.kind {
            Kind::Keyword => C_KEYWORD,
            Kind::Str => C_STRING,
            Kind::Number => C_NUMBER,
            Kind::Op => {
                if is_compound(&text) {
                    C_ASSIGN
                } else {
                    C_OP
                }
            }
            Kind::Name => {
                if prev_dot {
                    if next_paren {
                        C_FUNC
                    } else {
                        C_TEXT
                    }
                } else if vars.iter().any(|v| *v == text) {
                    C_VAR
                } else if API_NAMES.contains(&text.as_str()) {
                    C_API
                } else if next_paren {
                    C_FUNC
                } else {
                    C_TEXT
                }
            }
            _ => C_TEXT,
        };
    }
    for (i, t) in toks.iter().enumerate() {
        if t.kind == Kind::Comment {
            class[i] = C_COMMENT;
        }
    }
    toks.iter()
        .enumerate()
        .filter(|(i, _)| class[*i] != C_TEXT)
        .map(|(i, t)| (t.start, t.end, class[i]))
        .collect()
}

/// (начало, конец, класс) в позициях UTF-16 — так их ждёт Android.
/// `vars` — имена глобальных переменных проекта.
pub fn highlight(code: &str, vars: &[String]) -> Vec<(usize, usize, i32)> {
    let chars: Vec<char> = code.chars().collect();
    let mut u16pos = Vec::with_capacity(chars.len() + 1);
    let mut acc = 0;
    for c in &chars {
        u16pos.push(acc);
        acc += c.len_utf16();
    }
    u16pos.push(acc);
    classify(&chars, vars)
        .into_iter()
        .map(|(a, b, c)| (u16pos[a], u16pos[b], c))
        .collect()
}

/// Весь текст кусками (текст, класс) — для рисования примеров кода в самом приложении.
pub fn segments(code: &str, vars: &[String]) -> Vec<(String, i32)> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0;
    for (a, b, c) in classify(&chars, vars) {
        if a > pos {
            out.push((chars[pos..a].iter().collect(), C_TEXT));
        }
        out.push((chars[a..b].iter().collect(), c));
        pos = b;
    }
    if pos < chars.len() {
        out.push((chars[pos..].iter().collect(), C_TEXT));
    }
    out
}

/// Палитра подсветки (та же, что в Java-редакторе).
pub const PALETTE: [u32; 10] = [
    0xabb2bf, 0xc678dd, 0x98c379, 0xd19a66, 0x5c6370, 0x56b6c2, 0x61afef, 0xe5c07b, 0xf78c6c,
    0xff79c6,
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highlight_basic() {
        let code = "score += 1 -- hi\nlocal s = \"ж\"";
        let h = highlight(code, &["score".to_string()]);
        assert!(h.contains(&(0, 5, C_VAR)));
        assert!(h.contains(&(6, 8, C_ASSIGN)));
        assert!(h.iter().any(|x| x.2 == C_COMMENT));
        assert!(h.iter().any(|x| x.2 == C_KEYWORD));
        let seg = segments("go(\"a\")", &[]);
        assert_eq!(
            seg.iter().map(|s| s.0.as_str()).collect::<String>(),
            "go(\"a\")"
        );
    }
}
