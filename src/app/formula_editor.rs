//! Редактор формул в стиле Pocket Code.
//!
//! - сверху формула (несколько строк, подсветка, тап по тексту ставит курсор) и живой результат;
//! - внизу всегда видна клавиатура: цифры, операторы, скобки, ◀ ▶ ⌫;
//! - между ними вкладки: «Объект» (позиция, размер, края, центр, масштаб, поворот… своего или любого
//!   другого объекта сцены, с текущими значениями), «Экран», «Переменные», «Функции», «Логика».
//! - на низком экране (альбом) клавиатура уходит во вкладку «123».
//!
//! Один и тот же редактор открывается из Blueprint-узлов (`what == "blk"`), из инспектора
//! (`x`, `y`, `w`, `h`, `scale`, …) и для вставки `{выражения}` в текст (`text_mode`).

use super::ui::{ACC_FILL, THEME};
use super::App;
use crate::core::types::{Color, Rect};
use crate::script::editor_vm;

/// Маркер «сюда поставить курсор» внутри вставляемого фрагмента.
const CARET: char = '‸';

const TAB_OBJECT: usize = 0;
const TAB_SCREEN: usize = 1;
const TAB_VARS: usize = 2;
const TAB_FUNCS: usize = 3;
const TAB_LOGIC: usize = 4;
const TAB_KEYS: usize = 5;

#[derive(Clone, Debug)]
pub struct FormulaState {
    /// Целевое поле (`x`, `y`, `w`, `h`, `value`, `blk`, `ovr_set:...`, и т.д.)
    pub what: String,
    /// Заголовок поля на русском
    pub title: String,
    /// Исходное значение до редактирования
    pub old: String,
    /// Текущая строка формулы
    pub expr: String,
    /// Позиция курсора (в символах)
    pub cursor: usize,
    /// Активная вкладка (`TAB_*`)
    pub tab: usize,
    /// Прокрутка списка плиток
    pub scroll: f32,
    /// Выбранный объект на вкладке «Объект» (0 — `self`, если он есть)
    pub obj_idx: usize,
    /// Первая видимая строка формулы
    pub line_scroll: usize,
    /// Возвращаться ли в Инспектор после закрытия
    pub return_insp: bool,
    /// Это текстовое поле (режим вставки `{выражение}` в текст)
    pub text_mode: bool,
    /// Поле-имя (свойство, переменная, сигнал…): без «=» это просто имя, с «=» — выражение
    pub name_field: bool,
    /// Исходное значение — обычный текст, а не формула: если не менять, сохраняется как было
    pub literal: bool,
}

fn is_plain_literal(s: &str) -> bool {
    let t = s.trim();
    !(t.is_empty()
        || t.starts_with('=')
        || t.parse::<f64>().is_ok()
        || t == "true"
        || t == "false"
        || (t.len() >= 2
            && ((t.starts_with('"') && t.ends_with('"'))
                || (t.starts_with('\'') && t.ends_with('\'')))))
}

impl FormulaState {
    pub fn new(what: &str, title: &str, initial: &str, return_insp: bool, text_mode: bool) -> Self {
        let blk = what == "blk";
        let literal = blk && !text_mode && is_plain_literal(initial);
        let clean = if text_mode || literal {
            initial.to_string()
        } else {
            initial
                .trim()
                .strip_prefix('=')
                .unwrap_or(initial.trim())
                .to_string()
        };
        let cursor = clean.chars().count();
        Self {
            what: what.to_string(),
            title: title.to_string(),
            old: initial.to_string(),
            expr: clean,
            cursor,
            tab: TAB_OBJECT,
            scroll: 0.0,
            obj_idx: 0,
            line_scroll: 0,
            return_insp,
            text_mode,
            name_field: false,
            literal,
        }
    }

    pub fn set_expr(&mut self, s: &str) {
        self.expr = s.to_string();
        self.cursor = self.expr.chars().count();
    }

    /// Вставить фрагмент в позицию курсора. `‸` внутри фрагмента — куда поставить курсор.
    pub fn insert_token(&mut self, tok: &str) {
        let mut chars: Vec<char> = self.expr.chars().collect();
        let pos = self.cursor.min(chars.len());
        let mut tok_chars: Vec<char> = tok.chars().collect();
        // не плодим двойные пробелы вокруг операторов
        if pos > 0 && chars[pos - 1] == ' ' && tok_chars.first() == Some(&' ') {
            tok_chars.remove(0);
        }
        let caret = tok_chars.iter().position(|&c| c == CARET);
        tok_chars.retain(|&c| c != CARET);
        let added = tok_chars.len();
        chars.splice(pos..pos, tok_chars);
        self.expr = chars.into_iter().collect();
        self.cursor = pos + caret.unwrap_or(added);
    }

    pub fn backspace(&mut self) {
        let mut chars: Vec<char> = self.expr.chars().collect();
        let pos = self.cursor.min(chars.len());
        if pos > 0 {
            chars.remove(pos - 1);
            self.expr = chars.into_iter().collect();
            self.cursor = pos - 1;
        }
    }

    pub fn clear(&mut self) {
        self.expr.clear();
        self.cursor = 0;
        self.line_scroll = 0;
    }

    pub fn move_cursor(&mut self, delta: isize) {
        let len = self.expr.chars().count() as isize;
        self.cursor = (self.cursor as isize + delta).clamp(0, len) as usize;
    }

    /// Что записать в поле по кнопке «Применить». `None` — нельзя (числовое поле с ошибкой).
    /// `err` — формула не вычисляется.
    pub fn finalize(&self, err: bool) -> Option<String> {
        let s = self.expr.trim();
        if self.text_mode {
            return Some(self.expr.clone());
        }
        if self.what != "blk" {
            return if err && !s.is_empty() {
                None
            } else {
                Some(self.expr.clone())
            };
        }
        if s.is_empty() {
            return Some(String::new());
        }
        if self.literal && self.expr == self.old {
            return Some(self.old.clone());
        }
        if self.name_field {
            return Some(s.to_string());
        }
        if s.starts_with('=') || !is_plain_literal(s) {
            return Some(s.to_string());
        }
        // обычный текст: если это не формула (не вычисляется) — сохраняем как текст
        Some(if err { s.to_string() } else { format!("={s}") })
    }
}

pub fn is_formula_field(what: &str) -> bool {
    matches!(
        what,
        "x" | "y"
            | "w"
            | "h"
            | "scale"
            | "scale_x"
            | "scale_y"
            | "press"
            | "font_size"
            | "text_stroke"
            | "text_curve"
            | "shadow"
            | "shadow_x"
            | "shadow_y"
            | "alpha"
            | "z_index"
            | "rotation"
            | "value"
            | "max_value"
            | "joy_speed"
            | "blk"
    ) || what.starts_with("radius_")
        || what.starts_with("ovr_set:")
        || what.starts_with("ovr:")
        || what.starts_with("rule_size:")
        || what.starts_with("proj_rule_size:")
}

/// Подсветка: класс каждого символа формулы.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Cls {
    Plain,
    Num,
    Str,
    Kw,
    Var,
    Obj,
    Prop,
    Op,
}

fn cls_color(c: Cls) -> Color {
    match c {
        Cls::Plain => THEME.text,
        Cls::Num => Color::rgb(0xffb86b),
        Cls::Str => Color::rgb(0xf0d98c),
        Cls::Kw => Color::rgb(0xef9fbc),
        Cls::Var => THEME.ok,
        Cls::Obj => Color::rgb(0x9ecbff),
        Cls::Prop => Color::rgb(0xc9b8ff),
        Cls::Op => THEME.dim,
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn classify(chars: &[char], vars: &[String]) -> Vec<Cls> {
    let mut out = vec![Cls::Plain; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != c {
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            out[i..end].fill(Cls::Str);
            i = end;
        } else if c.is_ascii_digit()
            || (c == '.'
                && i + 1 < chars.len()
                && chars[i + 1].is_ascii_digit()
                && (i == 0 || !is_word(chars[i - 1])))
        {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                j += 1;
            }
            out[i..j].fill(Cls::Num);
            i = j;
        } else if is_word(c) {
            let mut j = i;
            while j < chars.len() && is_word(chars[j]) {
                j += 1;
            }
            let w: String = chars[i..j].iter().collect();
            let after_dot = i > 0 && chars[i - 1] == '.';
            let cl = match w.as_str() {
                "and" | "or" | "not" | "true" | "false" | "nil" => Cls::Kw,
                "self" | "ready" | "screen" | "math" | "string" | "events" => Cls::Obj,
                _ if after_dot => Cls::Prop,
                _ if vars.iter().any(|v| *v == w) => Cls::Var,
                _ => Cls::Plain,
            };
            out[i..j].fill(cl);
            i = j;
        } else if c.is_whitespace() {
            i += 1;
        } else {
            out[i] = Cls::Op;
            i += 1;
        }
    }
    out
}

/// Разбить формулу на строки по ширине (по возможности после пробела). Возвращает диапазоны символов.
fn wrap_chars(
    cv: &mut crate::gfx::canvas::Canvas,
    chars: &[char],
    size: f32,
    maxw: f32,
) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut last_space: Option<usize> = None;
    let mut i = 0;
    while i < chars.len() {
        let seg: String = chars[start..=i].iter().collect();
        if cv.text_width(&seg, size) > maxw && i > start {
            let cut = match last_space {
                Some(sp) if sp > start => sp,
                _ => i,
            };
            lines.push((start, cut));
            start = cut;
            last_space = None;
            i = start;
            continue;
        }
        if chars[i] == ' ' {
            last_space = Some(i + 1);
        }
        i += 1;
    }
    lines.push((start, chars.len()));
    lines
}

/// Число без лишнего «.0» и с разумным округлением.
pub fn fmt_res(s: &str) -> String {
    match s.trim().parse::<f64>() {
        Ok(v) if v.is_finite() => {
            if (v - v.round()).abs() < 1e-4 {
                format!("{}", v.round() as i64)
            } else {
                format!("{}", (v * 1000.0).round() / 1000.0)
            }
        }
        _ => s.to_string(),
    }
}

enum Item {
    Head(String),
    Note(String),
    /// выбор объекта: индекс, подпись, выбран ли
    Obj(usize, String, bool),
    /// плитка: подпись, вставляемый текст, акцент, показывать значение/подпись-токен
    Tile {
        label: String,
        tok: String,
        acc: bool,
        info: bool,
    },
}

struct Placed {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Раскладка плиток потоком на сетке из 6 колонок.
fn layout(
    items: &[Item],
    width: f32,
    pad: f32,
    gap: f32,
    tile_span: usize,
    tile_h: f32,
    u: f32,
) -> (Vec<Placed>, f32) {
    let unit = (width - 2.0 * pad - gap * 5.0) / 6.0;
    let span_w = |span: usize| unit * span as f32 + gap * (span as f32 - 1.0);
    let mut out = Vec::with_capacity(items.len());
    let (mut col, mut y, mut row_h) = (0usize, pad, 0.0f32);
    for it in items {
        let (span, h) = match it {
            Item::Head(_) => (6, 22.0 * u),
            Item::Note(_) => (6, 40.0 * u),
            Item::Obj(..) => (2, 30.0 * u),
            Item::Tile { info, .. } => (tile_span, if *info { tile_h + 6.0 * u } else { tile_h }),
        };
        if col + span > 6 || matches!(it, Item::Head(_)) && col > 0 {
            y += row_h + gap;
            col = 0;
            row_h = 0.0;
        }
        let x = pad + col as f32 * (unit + gap);
        out.push(Placed {
            x,
            y,
            w: span_w(span),
            h,
        });
        row_h = row_h.max(h);
        col += span;
        if col >= 6 {
            y += row_h + gap;
            col = 0;
            row_h = 0.0;
        }
    }
    if col > 0 {
        y += row_h + gap;
    }
    (out, y + pad)
}

fn tile(label: &str, tok: &str, acc: bool, info: bool) -> Item {
    Item::Tile {
        label: label.into(),
        tok: tok.into(),
        acc,
        info,
    }
}

/// Клавиши: (подпись, вставка, акцент). `@L`, `@R`, `@B` — влево, вправо, стереть.
const KEYS: [(&str, &str, bool); 24] = [
    ("7", "7", false),
    ("8", "8", false),
    ("9", "9", false),
    ("÷", " / ", true),
    ("(", "(", true),
    (")", ")", true),
    ("4", "4", false),
    ("5", "5", false),
    ("6", "6", false),
    ("×", " * ", true),
    ("%", " % ", true),
    ("◀", "@L", true),
    ("1", "1", false),
    ("2", "2", false),
    ("3", "3", false),
    ("−", " - ", true),
    (",", ", ", true),
    ("▶", "@R", true),
    ("0", "0", false),
    (".", ".", false),
    ("xʸ", " ^ ", true),
    ("+", " + ", true),
    ("..", " .. ", true),
    ("⌫", "@B", true),
];

impl App {
    pub fn open_formula_editor(&mut self, what: &str, title: &str, initial: &str, text_mode: bool) {
        self.sync_editor_vars();
        let ret_insp = self.insp_open;
        self.formula = Some(FormulaState::new(what, title, initial, ret_insp, text_mode));
        self.ui.consume_click();
    }

    /// То же для поля-имени (свойство, переменная…): без «=» значение — просто имя.
    pub fn open_formula_editor_name(&mut self, what: &str, title: &str, initial: &str) {
        self.open_formula_editor(what, title, initial, false);
        if let Some(st) = self.formula.as_mut() {
            st.name_field = true;
            st.literal = false;
            st.set_expr(initial.trim());
        }
    }

    /// Вставить плитку (в текстовом режиме — в `{}`; в поле-имени — переключить в режим формулы).
    fn formula_pick(st: &mut FormulaState, tok: &str) {
        if st.name_field && !st.expr.trim_start().starts_with('=') {
            st.expr = "=".into();
            st.cursor = 1;
        }
        if st.text_mode {
            st.insert_token(&format!("{{{}}}", tok.replace(CARET, "")));
        } else {
            st.insert_token(tok);
        }
    }

    pub fn draw_formula_editor(&mut self) {
        let Some(mut st) = self.formula.take() else {
            return;
        };
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);

        self.cv.overlay(Color::rgba(0, 195));
        let pw = (w - 16.0 * u).min(560.0 * u);
        let ph = (h - 24.0 * u).min(720.0 * u);
        let bx = Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
        let m = 12.0 * u;
        let compact = ph < 520.0 * u;

        self.cv
            .fill_rect(bx.x, bx.y, bx.w, bx.h, THEME.panel, 16.0 * u);
        self.cv
            .stroke_rect(bx.x, bx.y, bx.w, bx.h, u, THEME.acc.alpha(0.45), 16.0 * u);

        // ── шапка ─────────────────────────────────────────────────────────
        let hdr_y = bx.y + 8.0 * u;
        self.ui.label(
            &mut self.cv,
            Rect::new(bx.x + m, hdr_y, bx.w - 132.0 * u, 30.0 * u),
            &format!("ƒ {}", st.title),
            14.0 * u,
            THEME.text,
            0,
        );

        let kb_r = Rect::new(bx.x + bx.w - 116.0 * u, hdr_y, 72.0 * u, 30.0 * u);
        if self
            .ui
            .button(&mut self.cv, kb_r, "Клавиатура", 0, true, 11.0 * u)
        {
            self.editing = st.what.clone();
            self.pending.push(crate::platform::Request::Text {
                title: st.title.clone(),
                value: st.expr.clone(),
                live: false,
            });
            self.formula = Some(st);
            return;
        }
        let close_r = Rect::new(bx.x + bx.w - 38.0 * u, hdr_y, 28.0 * u, 30.0 * u);
        self.cv.fill_rect(
            close_r.x,
            close_r.y,
            close_r.w,
            close_r.h,
            THEME.panel2,
            10.0 * u,
        );
        self.ui
            .label(&mut self.cv, close_r, "✕", 13.0 * u, THEME.dim, 1);
        if self.ui.clicked(close_r) {
            self.ui.consume_click();
            self.block_edit = None;
            if st.return_insp {
                self.insp_open = true;
            }
            return;
        }

        // ── данные сцены ─────────────────────────────────────────────────
        let ni = self.node_idx();
        let self_el = self
            .sel
            .and_then(|s| self.pr.nodes.get(ni)?.elems.get(s))
            .cloned();
        let mut var_names: Vec<String> = self.pr.vars.iter().map(|v| v.name.clone()).collect();
        let node_vars: Vec<String> = self.pr.nodes[ni]
            .collected_local_vars()
            .into_iter()
            .map(|(v, _)| v.name)
            .collect();
        var_names.extend(node_vars.iter().cloned());

        // ── поле формулы ──────────────────────────────────────────────────
        let fs = 13.5 * u;
        let lh = 20.0 * u;
        let vis_lines = if compact { 1usize } else { 2 };
        let expr_y = hdr_y + 36.0 * u;
        let expr_h = vis_lines as f32 * lh + 8.0 * u + 24.0 * u;
        let expr_r = Rect::new(bx.x + m, expr_y, bx.w - 2.0 * m, expr_h);
        self.cv.fill_rect(
            expr_r.x,
            expr_r.y,
            expr_r.w,
            expr_r.h,
            Color::rgb(0x131118),
            10.0 * u,
        );
        self.cv.stroke_rect(
            expr_r.x,
            expr_r.y,
            expr_r.w,
            expr_r.h,
            u,
            THEME.acc.alpha(0.6),
            10.0 * u,
        );

        let clr_w = 30.0 * u;
        let text_x = expr_r.x + 10.0 * u;
        let text_w = expr_r.w - 20.0 * u - clr_w;
        let chars: Vec<char> = st.expr.chars().collect();
        let cpos = st.cursor.min(chars.len());
        let lines = wrap_chars(&mut self.cv, &chars, fs, text_w);
        let caret_line = lines
            .iter()
            .position(|&(a, b)| cpos >= a && (cpos < b || b == chars.len()))
            .unwrap_or(lines.len() - 1);
        if caret_line < st.line_scroll {
            st.line_scroll = caret_line;
        } else if caret_line >= st.line_scroll + vis_lines {
            st.line_scroll = caret_line + 1 - vis_lines;
        }
        st.line_scroll = st.line_scroll.min(lines.len().saturating_sub(1));
        let classes = classify(&chars, &var_names);
        let text_top = expr_r.y + 4.0 * u;

        if chars.is_empty() {
            let hint = if st.name_field {
                "Имя или =формула"
            } else {
                "Нажмите на параметры ниже, например: self.x + 10"
            };
            self.ui.label(
                &mut self.cv,
                Rect::new(text_x, text_top, text_w, lh),
                hint,
                12.5 * u,
                THEME.dim,
                0,
            );
        }
        for (li, &(a, b)) in lines
            .iter()
            .enumerate()
            .skip(st.line_scroll)
            .take(vis_lines)
        {
            let ly = text_top + (li - st.line_scroll) as f32 * lh;
            let mut i = a;
            while i < b {
                let cl = classes[i];
                let mut j = i;
                while j < b && classes[j] == cl {
                    j += 1;
                }
                let pre: String = chars[a..i].iter().collect();
                let run: String = chars[i..j].iter().collect();
                let rx = text_x + self.cv.text_width(&pre, fs);
                self.cv.text(&run, rx, ly + lh * 0.5, fs, cls_color(cl), 0);
                i = j;
            }
        }
        if ((self.now * 2.0) as i64) % 2 == 0
            && caret_line >= st.line_scroll
            && caret_line < st.line_scroll + vis_lines
        {
            let (a, _) = lines[caret_line];
            let pre: String = chars[a..cpos.max(a)].iter().collect();
            let cx = text_x + self.cv.text_width(&pre, fs);
            let cy = text_top + (caret_line - st.line_scroll) as f32 * lh;
            self.cv
                .fill_rect(cx, cy + 2.0 * u, 1.6 * u, lh - 4.0 * u, THEME.acc, 0.0);
        }
        if lines.len() > vis_lines {
            let n = format!("{}/{}", caret_line + 1, lines.len());
            self.ui.label(
                &mut self.cv,
                Rect::new(
                    expr_r.x + expr_r.w - clr_w - 40.0 * u,
                    expr_r.y + expr_r.h - 22.0 * u,
                    36.0 * u,
                    18.0 * u,
                ),
                &n,
                9.0 * u,
                THEME.dim,
                2,
            );
        }

        // очистка
        let clr_r = Rect::new(
            expr_r.x + expr_r.w - clr_w - 4.0 * u,
            expr_r.y + 6.0 * u,
            clr_w,
            26.0 * u,
        );
        self.cv
            .fill_rect(clr_r.x, clr_r.y, clr_r.w, clr_r.h, THEME.panel2, 8.0 * u);
        self.ui
            .label(&mut self.cv, clr_r, "С", 12.0 * u, THEME.danger, 1);
        if self.ui.clicked(clr_r) {
            st.clear();
        }
        // тап по тексту — курсор
        let text_area = Rect::new(
            expr_r.x,
            expr_r.y,
            expr_r.w - clr_w - 8.0 * u,
            vis_lines as f32 * lh + 8.0 * u,
        );
        if self.ui.clicked(text_area) && !chars.is_empty() {
            let li = (((self.ui.p.y - text_top) / lh).floor().max(0.0) as usize + st.line_scroll)
                .min(lines.len() - 1);
            let (a, b) = lines[li];
            let dx = self.ui.p.x - text_x;
            let (mut best, mut best_d) = (a, f32::MAX);
            for k in a..=b {
                let pre: String = chars[a..k].iter().collect();
                let d = (self.cv.text_width(&pre, fs) - dx).abs();
                if d < best_d {
                    best_d = d;
                    best = k;
                }
            }
            st.cursor = best;
        }

        // ── вычисление результата ─────────────────────────────────────────
        let expr_trim = st.expr.trim();
        let name_literal = st.name_field && !expr_trim.starts_with('=');
        let eval_res: Result<String, String> = if st.text_mode {
            Ok(editor_vm::render(&st.expr))
        } else if name_literal {
            Ok(st.expr.trim().to_string())
        } else if st.what == "blk" {
            if st.literal && st.expr == st.old {
                Ok(st.expr.clone())
            } else {
                editor_vm::eval_preview(&st.expr, self_el.as_ref()).map(|v| fmt_res(&v))
            }
        } else {
            let old_num = st.old.trim().parse::<f32>().unwrap_or(0.0);
            editor_vm::eval_number(old_num, &st.expr, self_el.as_ref())
                .map(|v| fmt_res(&v.to_string()))
        };
        let empty = st.expr.trim().is_empty();
        let (res_label, res_col, is_err) = match &eval_res {
            _ if empty => ("= —".to_string(), THEME.dim, false),
            Ok(v) if name_literal => (format!("имя: {v}"), THEME.dim, false),
            Ok(v) if v == "nil" => (
                "= nil (нет значения)".to_string(),
                Color::rgb(0xffb86b),
                false,
            ),
            Ok(v) => (format!("= {v}"), THEME.ok, false),
            Err(e) => (
                format!("! {}", e.rsplit(':').next().unwrap_or(e).trim()),
                THEME.danger,
                true,
            ),
        };
        self.ui.label(
            &mut self.cv,
            Rect::new(
                expr_r.x + 10.0 * u,
                expr_r.y + expr_r.h - 24.0 * u,
                expr_r.w - 80.0 * u,
                20.0 * u,
            ),
            &res_label,
            12.0 * u,
            res_col,
            0,
        );

        // ── вкладки ───────────────────────────────────────────────────────
        let tabs_y = expr_y + expr_h + 8.0 * u;
        let tabs_h = 30.0 * u;
        let mut tab_list: Vec<(usize, &str)> = Vec::new();
        if compact {
            tab_list.push((TAB_KEYS, "123"));
        }
        tab_list.extend([
            (TAB_OBJECT, "Объект"),
            (TAB_SCREEN, "Экран"),
            (TAB_VARS, "Перем."),
            (TAB_FUNCS, "Функции"),
            (TAB_LOGIC, "Логика"),
        ]);
        if !compact && st.tab == TAB_KEYS {
            st.tab = TAB_OBJECT;
        }
        let n_tabs = tab_list.len();
        let tgap = 4.0 * u;
        let tw = (bx.w - 2.0 * m - tgap * (n_tabs as f32 - 1.0)) / n_tabs as f32;
        for (ti, (tid, tname)) in tab_list.iter().enumerate() {
            let r = Rect::new(bx.x + m + ti as f32 * (tw + tgap), tabs_y, tw, tabs_h);
            let active = st.tab == *tid;
            self.cv.fill_rect(
                r.x,
                r.y,
                r.w,
                r.h,
                if active { ACC_FILL } else { THEME.panel2 },
                8.0 * u,
            );
            self.ui.label(
                &mut self.cv,
                r.inset(2.0 * u),
                tname,
                11.0 * u,
                if active { Color::WHITE } else { THEME.dim },
                1,
            );
            if self.ui.clicked(r) {
                st.tab = *tid;
                st.scroll = 0.0;
            }
        }

        // ── низ: кнопки и клавиатура ──────────────────────────────────────
        let foot_h = 42.0 * u;
        let foot_y = bx.y + ph - foot_h - 6.0 * u;
        let key_gap = 4.0 * u;
        let key_h = 34.0 * u;
        let keys_h = if compact {
            0.0
        } else {
            4.0 * key_h + 3.0 * key_gap
        };
        let keys_y = foot_y - 8.0 * u - keys_h;
        let body_y = tabs_y + tabs_h + 8.0 * u;
        let body_bottom = if compact {
            foot_y - 8.0 * u
        } else {
            keys_y - 8.0 * u
        };
        let body = Rect::new(
            bx.x + m,
            body_y,
            bx.w - 2.0 * m,
            (body_bottom - body_y).max(60.0 * u),
        );
        self.cv.fill_rect(
            body.x,
            body.y,
            body.w,
            body.h,
            Color::rgb(0x18161f),
            10.0 * u,
        );

        // ── содержимое вкладки ────────────────────────────────────────────
        let mut items: Vec<Item> = Vec::new();
        let mut tile_span = 3usize;
        let mut tile_h = 36.0 * u;
        let mut objs: Vec<(String, String)> = Vec::new(); // (префикс в выражении, подпись)
        match st.tab {
            TAB_KEYS => {
                tile_span = 1;
                tile_h = 40.0 * u;
                for (l, t, a) in KEYS {
                    items.push(tile(l, t, a, false));
                }
                for (l, t) in [("\"текст\"", "\"‸\""), ("[ ]", "[‸]"), (".поле", ".")]
                {
                    items.push(tile(l, t, false, false));
                }
            }
            TAB_OBJECT => {
                tile_span = 3;
                tile_h = 36.0 * u;
                if let Some(se) = self_el.as_ref() {
                    objs.push(("self".into(), format!("self · {}", se.id)));
                }
                for (i, e) in self.pr.nodes[ni].elems.iter().enumerate() {
                    if self.sel == Some(i) {
                        continue;
                    }
                    objs.push((format!("ready(\"{}\")", e.id), e.id.clone()));
                }
                if objs.is_empty() {
                    items.push(Item::Note(
                        "На сцене пока нет объектов — добавьте элемент".into(),
                    ));
                } else {
                    if st.obj_idx >= objs.len() {
                        st.obj_idx = 0;
                    }
                    items.push(Item::Head("Объект".into()));
                    for (i, (_, label)) in objs.iter().enumerate() {
                        items.push(Item::Obj(i, label.clone(), i == st.obj_idx));
                    }
                    let o = objs[st.obj_idx].0.clone();
                    let t = |s: &str| s.replace("{o}", &o);
                    items.push(Item::Head("Позиция и размер".into()));
                    for (l, e) in [
                        ("Позиция X", "{o}.x"),
                        ("Позиция Y", "{o}.y"),
                        ("Ширина", "{o}.w"),
                        ("Высота", "{o}.h"),
                        ("Правый край", "({o}.x + {o}.w)"),
                        ("Нижний край", "({o}.y + {o}.h)"),
                        ("Центр X", "({o}.x + {o}.w / 2)"),
                        ("Центр Y", "({o}.y + {o}.h / 2)"),
                    ] {
                        items.push(tile(l, &t(e), true, true));
                    }
                    items.push(Item::Head("Вид".into()));
                    for (l, e) in [
                        ("Масштаб X", "{o}.scale_x"),
                        ("Масштаб Y", "{o}.scale_y"),
                        ("Поворот", "{o}.rotation"),
                        ("Прозрачность 0–1", "{o}.alpha"),
                        ("Слой", "{o}.z_index"),
                        ("Видимость", "{o}.visible"),
                        ("Размер шрифта", "{o}.font_size"),
                    ] {
                        items.push(tile(l, &t(e), false, true));
                    }
                    items.push(Item::Head("Данные".into()));
                    for (l, e) in [
                        ("Значение шкалы", "{o}.value"),
                        ("Максимум шкалы", "{o}.max_value"),
                        ("Текст", "{o}.text"),
                    ] {
                        items.push(tile(l, &t(e), false, true));
                    }
                }
            }
            TAB_SCREEN => {
                tile_h = 36.0 * u;
                items.push(Item::Head("Экран игры".into()));
                for (l, e) in [
                    ("Ширина экрана", "screen.w"),
                    ("Высота экрана", "screen.h"),
                    ("Центр X", "(screen.w / 2)"),
                    ("Центр Y", "(screen.h / 2)"),
                ] {
                    items.push(tile(l, e, true, true));
                }
                items.push(Item::Head("Время".into()));
                for (l, e) in [
                    ("Кадров в секунду", "_fps"),
                    ("Время игры, с", "_time"),
                    ("Время кадра", "_dt"),
                ] {
                    items.push(tile(l, e, false, true));
                }
            }
            TAB_VARS => {
                if !node_vars.is_empty() {
                    items.push(Item::Head("Переменные ноды".into()));
                    for n in &node_vars {
                        items.push(tile(n, n, true, true));
                    }
                }
                if !self.pr.vars.is_empty() {
                    items.push(Item::Head("Глобальные переменные".into()));
                    for v in &self.pr.vars {
                        items.push(tile(&v.name, &v.name, false, true));
                    }
                }
                if items.is_empty() {
                    items.push(Item::Note(
                        "Переменных пока нет — создайте их на экране «Переменные»".into(),
                    ));
                }
            }
            TAB_FUNCS => {
                tile_span = 2;
                items.push(Item::Head("Числа".into()));
                for (l, e, a) in [
                    ("округлить", "math.round(‸)", true),
                    ("вниз", "math.floor(‸)", false),
                    ("вверх", "math.ceil(‸)", false),
                    ("модуль", "math.abs(‸)", false),
                    ("минимум", "math.min(‸, 0)", false),
                    ("максимум", "math.max(‸, 0)", false),
                    ("ограничить", "math.clamp(‸, 0, 100)", true),
                    ("lerp", "math.lerp(‸, 0, 0.5)", false),
                    ("случайное", "math.random(1, ‸100)", true),
                    ("корень", "math.sqrt(‸)", false),
                    ("синус", "math.sin(math.rad(‸))", false),
                    ("косинус", "math.cos(math.rad(‸))", false),
                    ("π", "math.pi", false),
                    ("градусы→рад", "math.rad(‸)", false),
                ] {
                    items.push(tile(l, e, a, false));
                }
                items.push(Item::Head("Текст и типы".into()));
                for (l, e) in [
                    ("в текст", "tostring(‸)"),
                    ("в число", "tonumber(‸)"),
                    ("длина текста", "#‸"),
                    ("ЗАГЛАВНЫЕ", "string.upper(‸)"),
                    ("формат", "string.format(\"%d\", ‸)"),
                ] {
                    items.push(tile(l, e, false, false));
                }
            }
            _ => {
                items.push(Item::Head("Сравнение".into()));
                for (l, e) in [
                    ("= равно", " == "),
                    ("≠ не равно", " ~= "),
                    ("< меньше", " < "),
                    ("> больше", " > "),
                    ("≤", " <= "),
                    ("≥", " >= "),
                ] {
                    items.push(tile(l, e, true, false));
                }
                items.push(Item::Head("Логика".into()));
                for (l, e) in [
                    ("и (and)", " and "),
                    ("или (or)", " or "),
                    ("не (not)", "not "),
                    ("true", "true"),
                    ("false", "false"),
                    ("nil", "nil"),
                ] {
                    items.push(tile(l, e, false, false));
                }
                items.push(Item::Head("Условие".into()));
                tile_span = 2;
                items.push(tile("если → 1 иначе 0", "(‸ and 1 or 0)", true, false));
            }
        }

        let gap = 5.0 * u;
        let pad = 6.0 * u;
        let (placed, total_h) = layout(&items, body.w, pad, gap, tile_span, tile_h, u);
        self.ui.scroll(body, &mut st.scroll, total_h);
        st.scroll = st.scroll.clamp(0.0, (total_h - body.h).max(0.0));
        self.cv.set_clip(body.x, body.y, body.w, body.h);
        let inside = body.contains(self.ui.p.x, self.ui.p.y);

        let mut picked: Option<String> = None;
        let mut picked_obj: Option<usize> = None;
        for (it, pl) in items.iter().zip(placed.iter()) {
            let r = Rect::new(body.x + pl.x, body.y + pl.y - st.scroll, pl.w, pl.h);
            if r.y + r.h < body.y || r.y > body.y + body.h {
                continue;
            }
            match it {
                Item::Head(t) => {
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(r.x + 2.0 * u, r.y, r.w, r.h),
                        t,
                        10.5 * u,
                        THEME.dim,
                        0,
                    );
                }
                Item::Note(t) => {
                    self.ui
                        .label(&mut self.cv, r.inset(6.0 * u), t, 12.0 * u, THEME.dim, 1);
                }
                Item::Obj(i, label, sel) => {
                    self.cv.fill_rect(
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        if *sel { ACC_FILL } else { THEME.panel2 },
                        r.h / 2.0,
                    );
                    self.ui.label(
                        &mut self.cv,
                        r.inset(4.0 * u),
                        label,
                        11.0 * u,
                        if *sel { Color::WHITE } else { THEME.text },
                        1,
                    );
                    if inside && self.ui.clicked(r) {
                        picked_obj = Some(*i);
                    }
                }
                Item::Tile {
                    label,
                    tok,
                    acc,
                    info,
                } => {
                    let held = inside && self.ui.held(r);
                    let bg = if *acc {
                        THEME.acc.alpha(if held { 0.42 } else { 0.24 })
                    } else if held {
                        THEME.panel2.shade(1.25)
                    } else {
                        THEME.panel2
                    };
                    self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
                    if *acc {
                        self.cv
                            .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.acc.alpha(0.55), 8.0 * u);
                    }
                    if *info {
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + 7.0 * u, r.y + 2.0 * u, r.w - 14.0 * u, 20.0 * u),
                            label,
                            11.5 * u,
                            THEME.text,
                            0,
                        );
                        let sub = tok.replace(CARET, "");
                        let val = editor_vm::eval_preview(&sub, self_el.as_ref())
                            .map(|v| fmt_res(&v))
                            .ok()
                            .filter(|v| v != "nil");
                        let vw = val.as_ref().map_or(0.0, |v| {
                            self.cv.text_width(v, 10.5 * u).min(r.w * 0.45) + 8.0 * u
                        });
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(
                                r.x + 7.0 * u,
                                r.y + r.h - 17.0 * u,
                                r.w - 14.0 * u - vw,
                                14.0 * u,
                            ),
                            &sub,
                            8.5 * u,
                            THEME.dim,
                            0,
                        );
                        if let Some(v) = val {
                            self.ui.label(
                                &mut self.cv,
                                Rect::new(
                                    r.x + r.w - 7.0 * u - vw,
                                    r.y + r.h - 17.0 * u,
                                    vw,
                                    14.0 * u,
                                ),
                                &v,
                                10.5 * u,
                                Color::rgb(0xffb86b),
                                2,
                            );
                        }
                    } else {
                        self.ui.label(
                            &mut self.cv,
                            r.inset(4.0 * u),
                            label,
                            if st.tab == TAB_KEYS {
                                15.0 * u
                            } else {
                                11.5 * u
                            },
                            THEME.text,
                            1,
                        );
                    }
                    if inside && self.ui.clicked(r) {
                        picked = Some(tok.clone());
                    }
                }
            }
        }
        self.cv.reset_clip();
        if let Some(i) = picked_obj {
            st.obj_idx = i;
        }
        if let Some(t) = picked {
            Self::formula_apply_key(&mut st, &t);
        }

        // ── постоянная клавиатура ─────────────────────────────────────────
        if !compact {
            let kw = (bx.w - 2.0 * m - 5.0 * key_gap) / 6.0;
            let mut key_pick: Option<&str> = None;
            for (idx, (lbl, tok, acc)) in KEYS.iter().enumerate() {
                let r = Rect::new(
                    bx.x + m + (idx % 6) as f32 * (kw + key_gap),
                    keys_y + (idx / 6) as f32 * (key_h + key_gap),
                    kw,
                    key_h,
                );
                let held = self.ui.held(r);
                let bg = if *acc {
                    THEME.acc.alpha(if held { 0.42 } else { 0.24 })
                } else if held {
                    THEME.panel2.shade(1.25)
                } else {
                    THEME.panel2
                };
                self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
                if *acc {
                    self.cv
                        .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.acc.alpha(0.5), 8.0 * u);
                }
                self.ui
                    .label(&mut self.cv, r.inset(3.0 * u), lbl, 15.0 * u, THEME.text, 1);
                if self.ui.clicked(r) {
                    key_pick = Some(tok);
                }
            }
            if let Some(t) = key_pick {
                Self::formula_apply_key(&mut st, t);
            }
        }

        // ── кнопки ────────────────────────────────────────────────────────
        let half_w = (bx.w - 2.0 * m - 8.0 * u) * 0.5;
        let cancel_r = Rect::new(bx.x + m, foot_y, half_w, 38.0 * u);
        let ok_r = Rect::new(bx.x + m + half_w + 8.0 * u, foot_y, half_w, 38.0 * u);
        if self
            .ui
            .button(&mut self.cv, cancel_r, "Отмена", 0, true, 13.0 * u)
        {
            self.ui.consume_click();
            self.block_edit = None;
            if st.return_insp {
                self.insp_open = true;
            }
            return;
        }
        let fin = st.finalize(is_err);
        let as_text = st.what == "blk"
            && is_err
            && !st.text_mode
            && !st.name_field
            && !empty
            && fin.as_deref().is_some_and(|s| !s.starts_with('='));
        let ok_label = if as_text {
            "Как текст"
        } else {
            "Применить"
        };
        if self
            .ui
            .button(&mut self.cv, ok_r, ok_label, 1, fin.is_some(), 13.0 * u)
        {
            self.ui.consume_click();
            if let Some(final_val) = fin {
                let what = st.what.clone();
                let ret_insp = st.return_insp;
                self.apply_result(&what, 'T', &final_val);
                if ret_insp {
                    self.insp_open = true;
                }
                return;
            }
        }

        self.formula = Some(st);
    }

    /// Нажатие клавиши/плитки: служебные `@L @R @B` или вставка текста.
    fn formula_apply_key(st: &mut FormulaState, tok: &str) {
        match tok {
            "@L" => st.move_cursor(-1),
            "@R" => st.move_cursor(1),
            "@B" => st.backspace(),
            _ => Self::formula_pick(st, tok),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(init: &str) -> FormulaState {
        FormulaState::new("blk", "t", init, false, false)
    }

    #[test]
    fn insert_puts_cursor_at_marker() {
        let mut s = st("");
        s.insert_token("math.clamp(‸, 0, 100)");
        assert_eq!(s.expr, "math.clamp(, 0, 100)");
        assert_eq!(s.cursor, 11);
        s.insert_token("self.x");
        assert_eq!(s.expr, "math.clamp(self.x, 0, 100)");
    }

    #[test]
    fn operators_do_not_double_spaces() {
        let mut s = st("");
        s.insert_token("self.x");
        s.insert_token(" + ");
        s.insert_token(" * ");
        assert_eq!(s.expr, "self.x + * ");
        s.insert_token("2");
        assert_eq!(s.expr, "self.x + * 2");
    }

    #[test]
    fn backspace_and_cursor() {
        let mut s = st("abc");
        s.move_cursor(-1);
        s.backspace();
        assert_eq!(s.expr, "ac");
        assert_eq!(s.cursor, 1);
        s.backspace();
        s.backspace();
        assert_eq!(s.expr, "c");
        assert_eq!(s.cursor, 0);
    }

    #[test]
    fn initial_value_is_split_into_formula_or_text() {
        assert_eq!(st("=self.x + 1").expr, "self.x + 1");
        assert!(!st("=self.x + 1").literal);
        assert!(st("Привет").literal);
        assert!(!st("0.9").literal);
        assert!(!st("\"hi\"").literal);
    }

    #[test]
    fn finalize_blueprint_values() {
        // формула получает «=»
        let mut s = st("");
        s.set_expr("self.x + 10");
        assert_eq!(s.finalize(false).as_deref(), Some("=self.x + 10"));
        // число остаётся числом
        s.set_expr("12.5");
        assert_eq!(s.finalize(false).as_deref(), Some("12.5"));
        // кавычки — строка
        s.set_expr("\"hi\"");
        assert_eq!(s.finalize(false).as_deref(), Some("\"hi\""));
        // не менял обычный текст — как было
        let s = st("Привет");
        assert_eq!(s.finalize(true).as_deref(), Some("Привет"));
        // с ошибкой — как текст
        let mut s = st("");
        s.set_expr("hello world");
        assert_eq!(s.finalize(true).as_deref(), Some("hello world"));
        // пусто — пустое поле
        s.clear();
        assert_eq!(s.finalize(true).as_deref(), Some(""));
    }

    #[test]
    fn finalize_name_field_and_inspector() {
        let mut s = st("x");
        s.name_field = true;
        s.literal = false;
        s.set_expr("x");
        assert_eq!(s.finalize(false).as_deref(), Some("x"));
        s.set_expr("=prop");
        assert_eq!(s.finalize(false).as_deref(), Some("=prop"));
        // инспектор: ошибка запрещает применить
        let mut i = FormulaState::new("x", "X", "10", false, false);
        i.set_expr("1 +");
        assert_eq!(i.finalize(true), None);
        i.set_expr("1 + 2");
        assert_eq!(i.finalize(false).as_deref(), Some("1 + 2"));
    }

    #[test]
    fn name_field_tile_switches_to_formula() {
        let mut s = st("x");
        s.name_field = true;
        s.literal = false;
        App::formula_pick(&mut s, "self.y");
        assert_eq!(s.expr, "=self.y");
    }

    #[test]
    fn text_mode_wraps_tiles_in_braces() {
        let mut s = FormulaState::new("text", "t", "Счёт: ", false, true);
        App::formula_pick(&mut s, "score");
        assert_eq!(s.expr, "Счёт: {score}");
    }

    #[test]
    fn highlight_classes() {
        let c: Vec<char> = "self.x + 10".chars().collect();
        let cl = classify(&c, &[]);
        assert_eq!(cl[0], Cls::Obj);
        assert_eq!(cl[5], Cls::Prop);
        assert_eq!(cl[7], Cls::Op);
        assert_eq!(cl[9], Cls::Num);
        let c: Vec<char> = "score * 2".chars().collect();
        assert_eq!(classify(&c, &["score".into()])[0], Cls::Var);
    }

    #[test]
    fn result_format() {
        assert_eq!(fmt_res("130.0"), "130");
        assert_eq!(fmt_res("0.12345"), "0.123");
        assert_eq!(fmt_res("abc"), "abc");
    }
}
