//! Текст с разными стилями у кусков: теги в `<>` и правила по классам символов.
//!
//! Теги в тексте (русские и английские имена равнозначны):
//!   `<цвет=#f00>…</цвет>`   `<color=#f00>`   `<c=#f00>`
//!   `<шрифт=res/fonts/a.ttf>…</шрифт>`   `<font=…>`
//!   `<размер=1.5>…</размер>`  — множитель к размеру текста
//!   `<число=#fc0>…</число>`  — стиль только для цифр внутри; так же `<текст>` (буквы), `<символ>` (знаки), `<язык=ru>`
//!   Дополнительные атрибуты через пробел: `<число цвет=#fc0 размер=1.3 шрифт=…>`; закрыть можно `</>`.
//! Правила элемента (`text_rules`): по одному на строку или через `;`:
//!   `число цвет=#ffcc00 размер=1.3`, `язык=ru шрифт=res/fonts/a.ttf`, `символ цвет=#ff6b9a`.
//!   Первое подходящее правило выигрывает; теги в тексте сильнее правил.
use crate::core::types::Color;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Style {
    pub color: Option<Color>,
    pub font: Option<String>,
    pub size: Option<f32>,
}

impl Style {
    pub fn mul(&self) -> f32 {
        self.size.unwrap_or(1.0)
    }
    fn apply(&mut self, o: &Style) {
        if o.color.is_some() {
            self.color = o.color;
        }
        if o.font.is_some() {
            self.font = o.font.clone();
        }
        if o.size.is_some() {
            self.size = o.size;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Any,
    Text,
    Num,
    Sym,
    Lang(String),
}

impl Kind {
    pub fn matches(&self, c: char) -> bool {
        match self {
            Kind::Any => true,
            Kind::Text => c.is_alphabetic(),
            Kind::Num => c.is_numeric(),
            Kind::Sym => !c.is_alphanumeric() && !c.is_whitespace(),
            Kind::Lang(l) => lang_matches(c, l),
        }
    }
    pub fn label(&self) -> String {
        match self {
            Kind::Any => "<все>".into(),
            Kind::Text => "<текст>".into(),
            Kind::Num => "<число>".into(),
            Kind::Sym => "<символ>".into(),
            Kind::Lang(l) => format!("<язык {l}>"),
        }
    }
}

/// Язык (письменность) символа: базовый код письменности (ru, en, el, he, ar, hi, th, zh, ja, ko, ka, hy, bn, ta, te, kn, ml, gu, pa, my, km, lo, am).
pub fn lang_of(c: char) -> Option<&'static str> {
    let u = c as u32;
    Some(match u {
        0x41..=0x5a | 0x61..=0x7a | 0xc0..=0x24f | 0x1e00..=0x1eff => "en",
        0x400..=0x52f | 0x2de0..=0x2dff | 0xa640..=0xa69f => "ru",
        0x370..=0x3ff | 0x1f00..=0x1fff => "el",
        0x530..=0x58f => "hy",
        0x590..=0x5ff => "he",
        0x600..=0x6ff | 0x750..=0x77f | 0x8a0..=0x8ff => "ar",
        0x900..=0x97f => "hi",
        0x980..=0x9ff => "bn",
        0xa00..=0xa7f => "pa",
        0xa80..=0xaff => "gu",
        0xb80..=0xbff => "ta",
        0xc00..=0xc7f => "te",
        0xc80..=0xcff => "kn",
        0xd00..=0xd7f => "ml",
        0xe00..=0xe7f => "th",
        0xe80..=0xeff => "lo",
        0x1000..=0x109f => "my",
        0x10a0..=0x10ff | 0x2d00..=0x2d2f | 0x1c90..=0x1cbf => "ka",
        0x1200..=0x137f => "am",
        0x1780..=0x17ff => "km",
        0x3040..=0x30ff | 0x31f0..=0x31ff => "ja",
        0x3400..=0x4dbf | 0x4e00..=0x9fff | 0xf900..=0xfaff => "zh",
        0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af => "ko",
        _ => return None,
    })
}

/// Нормализует любой код языка (ISO 639-1/2, регион вроде `uk-UA`, `pt_BR`, или название) к письменности.
pub fn lang_matches(c: char, raw: &str) -> bool {
    let Some(script) = lang_of(c) else {
        return false;
    };
    let code = raw.trim().to_ascii_lowercase();
    let base = code.split(['-', '_']).next().unwrap_or(code.as_str());
    if base == "any" || base == "all" || base == "*" || base == "любой" || base == "все" {
        return true;
    }
    if script == base {
        return true;
    }
    let mapped = match base {
        "uk" | "ua" | "be" | "by" | "bg" | "sr" | "mk" | "kk" | "ky" | "tg" | "mn" | "uz-cyrl"
        | "cyr" | "кириллица" => "ru",
        "de" | "fr" | "es" | "it" | "pt" | "pl" | "cs" | "sk" | "ro" | "hu" | "nl" | "sv"
        | "no" | "da" | "fi" | "tr" | "vi" | "id" | "ms" | "tl" | "uz" | "az" | "lat"
        | "латиница" => "en",
        "fa" | "ur" | "ps" | "ku" | "ug" => "ar",
        "yi" => "he",
        "mr" | "ne" | "sa" => "hi",
        "cn" | "tw" | "hk" | "hant" | "hans" => "zh",
        "jp" => "ja",
        "kr" => "ko",
        "gr" => "el",
        "ge" => "ka",
        "am" | "hy" => "hy",
        _ => base,
    };
    script == mapped
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub kind: Kind,
    pub st: Style,
}

fn kind_name(n: &str) -> Option<&'static str> {
    Some(match n {
        "цвет" | "color" | "c" | "colour" => "color",
        "шрифт" | "font" | "f" => "font",
        "размер" | "size" | "s" | "sz" => "size",
        "текст" | "text" | "t" | "буквы" => "text",
        "число" | "num" | "n" | "цифры" | "digit" => "num",
        "символ" | "sym" | "symbol" | "знак" => "sym",
        "язык" | "lang" | "l" => "lang",
        _ => return None,
    })
}

fn set_attr(st: &mut Style, key: &str, val: &str) -> bool {
    match kind_name(key) {
        Some("color") => {
            let v = val.trim().trim_start_matches('#');
            if !matches!(v.len(), 3 | 6 | 8) || !v.chars().all(|c| c.is_ascii_hexdigit()) {
                return false;
            }
            st.color = Some(Color::parse(val, Color::WHITE));
            true
        }
        Some("font") => {
            if val.is_empty() {
                return false;
            }
            st.font = Some(val.to_string());
            true
        }
        Some("size") => match val.trim_end_matches('x').parse::<f32>() {
            Ok(v) => {
                st.size = Some(v.clamp(0.3, 4.0));
                true
            }
            Err(_) => false,
        },
        _ => false,
    }
}

/// Разбор «имя[=значение] [ключ=значение …]» → (вид, стиль, «главное значение»).
fn parse_head(head: &str) -> Option<(Kind, Style)> {
    let head = head.trim();
    let mut toks = head.split_whitespace();
    let first = toks.next()?;
    let (name, main) = match first.split_once('=').or_else(|| first.split_once(':')) {
        Some((n, v)) => (n.to_lowercase(), Some(v.to_string())),
        None => (first.to_lowercase(), None),
    };
    let nk = kind_name(&name)?;
    let mut st = Style::default();
    let mut kind = match nk {
        "text" => Kind::Text,
        "num" => Kind::Num,
        "sym" => Kind::Sym,
        "lang" => Kind::Lang(String::new()),
        _ => Kind::Any,
    };
    if let Some(v) = main {
        match nk {
            "color" | "font" | "size" => {
                if !set_attr(&mut st, nk, &v) {
                    return None;
                }
            }
            "lang" => kind = Kind::Lang(v.to_lowercase()),
            _ => {
                // <число=#fc0> — значение-цвет
                if !set_attr(&mut st, "color", &v) {
                    return None;
                }
            }
        }
    }
    for t in toks {
        if let Some((k, v)) = t.split_once('=') {
            if nk == "lang" && matches!(kind_name(&k.to_lowercase()), Some("lang")) {
                kind = Kind::Lang(v.to_lowercase());
            } else {
                set_attr(&mut st, &k.to_lowercase(), v);
            }
        }
    }
    if let Kind::Lang(l) = &kind {
        if l.is_empty() {
            return None;
        }
    }
    Some((kind, st))
}

pub fn parse_rules(s: &str) -> Vec<Rule> {
    s.split(|c| c == ';' || c == '\n')
        .filter_map(|l| {
            let (kind, st) = parse_head(l)?;
            Some(Rule { kind, st })
        })
        .collect()
}

pub const CYCLE_LANGS: [&str; 12] = [
    "ru", "en", "uk", "de", "fr", "es", "tr", "el", "zh", "ja", "ko", "ar",
];

/// Следующий вид правила по кругу: текст → число → символ → язык ru → en → … → текст.
pub fn next_kind(k: &Kind) -> Kind {
    match k {
        Kind::Text => Kind::Num,
        Kind::Num => Kind::Sym,
        Kind::Sym => Kind::Lang(CYCLE_LANGS[0].into()),
        Kind::Lang(l) => match CYCLE_LANGS.iter().position(|x| x == l) {
            Some(i) if i + 1 < CYCLE_LANGS.len() => Kind::Lang(CYCLE_LANGS[i + 1].into()),
            Some(_) => Kind::Text,
            None => Kind::Lang(CYCLE_LANGS[0].into()),
        },
        Kind::Any => Kind::Text,
    }
}

/// Правило обратно в строку: «число цвет=#ffcc00 шрифт=… размер=1.3».
pub fn rule_to_line(kind: &Kind, st: &Style) -> String {
    let mut o = match kind {
        Kind::Any | Kind::Text => "текст".to_string(),
        Kind::Num => "число".to_string(),
        Kind::Sym => "символ".to_string(),
        Kind::Lang(l) => format!("язык={l}"),
    };
    if let Some(c) = st.color {
        o += &format!(" цвет={}", c.hex());
    }
    if let Some(f) = &st.font {
        o += &format!(" шрифт={f}");
    }
    if let Some(z) = st.size {
        o += &format!(" размер={}", (z * 100.0).round() / 100.0);
    }
    o
}

pub fn class_name(s: &str) -> &'static str {
    match parse_head(s).map(|p| p.0) {
        Some(Kind::Text) => "text",
        Some(Kind::Num) => "num",
        Some(Kind::Sym) => "sym",
        Some(Kind::Lang(_)) => "lang",
        _ => "",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub st: Style,
}

struct Frame {
    name: &'static str,
    kind: Kind,
    st: Style,
}

/// Если на позиции `<` стоит известный тег — (закрывающий?, текст внутри, длина в символах).
fn read_tag(chars: &[char], i: usize) -> Option<(bool, String, usize)> {
    let mut j = i + 1;
    let mut inner = String::new();
    while j < chars.len() && j - i < 80 {
        match chars[j] {
            '>' => {
                let closing = inner.starts_with('/');
                let body = inner.trim_start_matches('/').to_string();
                return Some((closing, body, j - i + 1));
            }
            '<' | '\n' => return None,
            c => inner.push(c),
        }
        j += 1;
    }
    None
}

/// Разбивает текст на куски одного стиля: правила элемента, затем теги из текста.
pub fn style_runs(text: &str, rules: &[Rule]) -> Vec<Run> {
    let chars: Vec<char> = text.chars().collect();
    let mut stack: Vec<Frame> = Vec::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '<' {
            if let Some((closing, body, len)) = read_tag(&chars, i) {
                if closing {
                    let nm = body.trim().to_lowercase();
                    let want = if nm.is_empty() { None } else { kind_name(&nm) };
                    if nm.is_empty() {
                        if stack.pop().is_some() {
                            i += len;
                            continue;
                        }
                    } else if want.is_some() {
                        if let Some(p) = stack.iter().rposition(|f| Some(f.name) == want) {
                            stack.remove(p);
                            i += len;
                            continue;
                        }
                    }
                } else if let Some((kind, st)) = parse_head(&body) {
                    let name = kind_name(
                        body.split(|c: char| c == '=' || c == ':' || c.is_whitespace())
                            .next()
                            .unwrap_or("")
                            .to_lowercase()
                            .as_str(),
                    )
                    .unwrap_or("");
                    stack.push(Frame { name, kind, st });
                    i += len;
                    continue;
                }
            }
        }
        let mut st = Style::default();
        for r in rules {
            if r.kind.matches(c) {
                st.apply(&r.st);
                break;
            }
        }
        for f in &stack {
            if f.kind.matches(c) {
                st.apply(&f.st);
            }
        }
        match runs.last_mut() {
            Some(last) if last.st == st => last.text.push(c),
            _ => runs.push(Run {
                text: c.to_string(),
                st,
            }),
        }
        i += 1;
    }
    runs
}

#[derive(Clone, Debug)]
pub struct Line {
    pub runs: Vec<Run>,
    pub w: f32,
}

impl Line {
    pub fn max_mul(&self) -> f32 {
        self.runs.iter().map(|r| r.st.mul()).fold(1.0, f32::max)
    }
}

enum Piece {
    Word(Vec<Run>, f32),
    Space(Run, f32),
    Nl,
}

/// Перенос по словам; `measure(текст, стиль)` — ширина куска при текущем размере шрифта.
pub fn layout(runs: &[Run], max_w: f32, measure: &mut dyn FnMut(&str, &Style) -> f32) -> Vec<Line> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut word: Vec<Run> = Vec::new();
    let flush =
        |word: &mut Vec<Run>, pieces: &mut Vec<Piece>, m: &mut dyn FnMut(&str, &Style) -> f32| {
            if !word.is_empty() {
                let w = word.iter().map(|r| m(&r.text, &r.st)).sum();
                pieces.push(Piece::Word(std::mem::take(word), w));
            }
        };
    for r in runs {
        let mut buf = String::new();
        for c in r.text.chars() {
            if c == ' ' || c == '\t' || c == '\n' {
                if !buf.is_empty() {
                    word.push(Run {
                        text: std::mem::take(&mut buf),
                        st: r.st.clone(),
                    });
                }
                flush(&mut word, &mut pieces, measure);
                if c == '\n' {
                    pieces.push(Piece::Nl);
                } else {
                    let sp = Run {
                        text: " ".into(),
                        st: r.st.clone(),
                    };
                    let w = measure(" ", &sp.st);
                    pieces.push(Piece::Space(sp, w));
                }
            } else {
                buf.push(c);
            }
        }
        if !buf.is_empty() {
            word.push(Run {
                text: buf,
                st: r.st.clone(),
            });
        }
    }
    flush(&mut word, &mut pieces, measure);

    let mut lines: Vec<Line> = Vec::new();
    let mut cur: Vec<Run> = Vec::new();
    let mut cur_w = 0.0f32;
    let mut has_word = false;
    let mut trail_w = 0.0f32; // ширина хвостовых пробелов в cur_w
    let push_line = |cur: &mut Vec<Run>,
                     cur_w: &mut f32,
                     trail: &mut f32,
                     has: &mut bool,
                     lines: &mut Vec<Line>| {
        while cur.last().map_or(false, |r| r.text == " ") {
            cur.pop();
        }
        lines.push(Line {
            runs: std::mem::take(cur),
            w: (*cur_w - *trail).max(0.0),
        });
        *cur_w = 0.0;
        *trail = 0.0;
        *has = false;
    };
    for p in pieces {
        match p {
            Piece::Nl => push_line(
                &mut cur,
                &mut cur_w,
                &mut trail_w,
                &mut has_word,
                &mut lines,
            ),
            Piece::Space(r, w) => {
                if has_word {
                    cur.push(r);
                    cur_w += w;
                    trail_w += w;
                }
            }
            Piece::Word(rs, w) => {
                if has_word && cur_w + w > max_w + 0.01 {
                    push_line(
                        &mut cur,
                        &mut cur_w,
                        &mut trail_w,
                        &mut has_word,
                        &mut lines,
                    );
                }
                cur.extend(rs);
                cur_w += w;
                trail_w = 0.0;
                has_word = true;
            }
        }
    }
    if has_word || lines.is_empty() {
        push_line(
            &mut cur,
            &mut cur_w,
            &mut trail_w,
            &mut has_word,
            &mut lines,
        );
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(rs: &[Run]) -> String {
        rs.iter().map(|r| r.text.as_str()).collect()
    }

    #[test]
    fn tags_and_classes() {
        let r = style_runs("a <цвет=#ff0000>b</цвет> 12", &[]);
        assert_eq!(plain(&r), "a b 12");
        assert_eq!(r[1].st.color, Some(Color::rgb(0xff0000)));
        assert!(r[0].st.color.is_none());
        // фильтр: цвет только цифрам
        let r = style_runs("<число=#ffcc00>ab 12 c3</число>", &[]);
        assert_eq!(plain(&r), "ab 12 c3");
        assert!(
            r.iter()
                .filter(|x| x.st.color.is_some())
                .map(|x| x.text.clone())
                .collect::<Vec<_>>()
                == vec!["12", "3"]
        );
        // правила элемента + язык
        let rules = parse_rules("язык=ru цвет=#00ff00; число цвет=#ffcc00 размер=1.5");
        assert_eq!(rules.len(), 2);
        let r = style_runs("Привет hello 7", &rules);
        assert_eq!(r[0].st.color, Some(Color::rgb(0x00ff00)));
        assert!(r.iter().any(|x| x.text == "7" && x.st.size == Some(1.5)));
        // обычный «<» без тега остаётся текстом
        assert_eq!(plain(&style_runs("a < b > c <1>", &[])), "a < b > c <1>");
        // закрытие </>
        let r = style_runs("<c=#f00>x</>y", &[]);
        assert!(r[0].st.color.is_some() && r[1].st.color.is_none());
    }

    #[test]
    fn rule_roundtrip_and_cycle() {
        let r = parse_rules("число цвет=#ffcc00 шрифт=res/fonts/a.ttf размер=1.3").remove(0);
        let line = rule_to_line(&r.kind, &r.st);
        assert_eq!(line, "число цвет=#ffcc00 шрифт=res/fonts/a.ttf размер=1.3");
        assert_eq!(parse_rules(&line)[0], r);
        let mut k = Kind::Text;
        for _ in 0..(3 + CYCLE_LANGS.len()) {
            k = next_kind(&k);
        }
        assert_eq!(k, Kind::Text);
        let l = rule_to_line(&Kind::Lang("ru".into()), &Style::default());
        assert_eq!(l, "язык=ru");
        assert_eq!(parse_rules(&l)[0].kind, Kind::Lang("ru".into()));
    }

    #[test]
    fn wrap() {
        let r = style_runs("aaa bbb ccc", &[]);
        let mut m = |t: &str, _: &Style| t.chars().count() as f32 * 10.0;
        let l = layout(&r, 70.0, &mut m);
        assert_eq!(l.len(), 2);
        assert_eq!(plain(&l[0].runs), "aaa bbb");
        assert_eq!(plain(&l[1].runs), "ccc");
        assert!((l[0].w - 70.0).abs() < 0.01);
        let l = layout(&style_runs("a\n\nb", &[]), 100.0, &mut m);
        assert_eq!(l.len(), 3);
    }
}
