use super::blocks::Block;
use crate::core::types::{Color, FpsMode, GradStop, Gradient2D, Orientation};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ElemType {
    Rect,
    Circle,
    Text,
    Button,
    Image,
    Joystick,
    Bar,
    Instance,
    Sound,
}

impl ElemType {
    pub fn name(self) -> &'static str {
        match self {
            ElemType::Rect => "rect",
            ElemType::Circle => "circle",
            ElemType::Text => "text",
            ElemType::Image => "image",
            ElemType::Button => "button",
            ElemType::Joystick => "joystick",
            ElemType::Bar => "bar",
            ElemType::Instance => "instance",
            ElemType::Sound => "sound",
        }
    }

    pub fn parse(s: &str) -> ElemType {
        match s {
            "circle" => ElemType::Circle,
            "text" => ElemType::Text,
            "button" => ElemType::Button,
            "image" => ElemType::Image,
            "joystick" => ElemType::Joystick,
            "bar" => ElemType::Bar,
            "instance" => ElemType::Instance,
            "sound" => ElemType::Sound,
            _ => ElemType::Rect,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Element {
    pub id: String,
    pub ty: ElemType,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: Color,
    pub text: String,
    pub go: String,
    pub script: String,
    pub visible: bool,
    pub editor_visible: bool,
    pub press: f32,
    pub radius_tl: f32,
    pub radius_tr: f32,
    pub radius_bl: f32,
    pub radius_br: f32,
    pub parent: String,
    /// Контейнер: дети встают рядами с переносом и прокручиваются.
    pub layout: bool,
    pub scroll: f32,
    pub font: String,
    pub font_size: f32,
    pub text_stroke: f32,
    pub text_curve: f32,
    pub text_stroke_color: Color,
    /// Правила стилей по классам символов (см. gfx::rich), через «;».
    pub text_rules: String,
    pub shadow: f32,
    pub shadow_x: f32,
    pub shadow_y: f32,
    pub shadow_color: Color,
    pub alpha: f32,
    pub z_index: i32,
    pub solid: bool,
    pub fixed: bool,
    pub global: bool,
    pub group: String,
    pub value: f32,
    pub max_value: f32,
    pub value_var: String,
    pub max_var: String,
    pub joy_style: u8,
    pub joy_target: String,
    pub joy_speed: f32,
    pub flip_h: bool,
    pub rotation: f32,
    pub source: String,
    pub scale_x: f32,
    pub scale_y: f32,
    pub overrides: Vec<(String, String)>,
    pub blocks: Vec<Block>,
    pub on_floor: bool,
    pub on_wall: bool,
    pub on_ceiling: bool,
    /// Заливка прогресс-бара / фигуры: 0 = цвет, 1 = 1D градиент, 2 = 2D градиент, 3 = текстура.
    pub fill_mode: u8,
    pub fill_texture: String,
    pub grad_1d: Vec<GradStop>,
    pub grad_2d: Option<Gradient2D>,
    /// Необязательная текстура фона прогресс-бара.
    pub bg_texture: String,
}

impl Default for Element {
    fn default() -> Self {
        Element {
            id: String::new(),
            ty: ElemType::Rect,
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 60.0,
            color: Color::rgb(0x4f8cff),
            text: String::new(),
            go: String::new(),
            script: String::new(),
            visible: true,
            editor_visible: true,
            press: 1.0,
            radius_tl: 0.0,
            radius_tr: 0.0,
            radius_bl: 0.0,
            radius_br: 0.0,
            parent: String::new(),
            layout: false,
            scroll: 0.0,
            font: String::new(),
            font_size: 0.0,
            text_stroke: 0.0,
            text_curve: 0.0,
            text_rules: String::new(),
            text_stroke_color: Color::BLACK,
            shadow: 0.0,
            shadow_x: 0.0,
            shadow_y: 0.0,
            shadow_color: Color::rgba(0, 140),
            alpha: 1.0,
            z_index: 0,
            solid: false,
            fixed: false,
            global: false,
            group: String::new(),
            value: 100.0,
            max_value: 100.0,
            value_var: String::new(),
            max_var: String::new(),
            joy_style: 0,
            joy_target: String::new(),
            joy_speed: 220.0,
            flip_h: false,
            rotation: 0.0,
            source: String::new(),
            scale_x: 1.0,
            scale_y: 1.0,
            overrides: Vec::new(),
            blocks: Vec::new(),
            on_floor: false,
            on_wall: false,
            on_ceiling: false,
            fill_mode: 0,
            fill_texture: String::new(),
            grad_1d: Vec::new(),
            grad_2d: None,
            bg_texture: String::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub path: String,
    pub bg: Color,
    pub script: String,
    pub orient: Option<crate::core::types::Orientation>,
    pub global: bool,
    pub elems: Vec<Element>,
    pub blocks: Vec<Block>,
    pub vars: Vec<Var>,
}

impl Default for Node {
    fn default() -> Self {
        Node {
            id: String::new(),
            name: String::new(),
            path: String::new(),
            bg: Color::rgb(0x1e1f26),
            script: String::new(),
            orient: None,
            global: false,
            elems: Vec::new(),
            blocks: Vec::new(),
            vars: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct InstScript {
    pub anchor_id: String,
    pub src_name: String,
    pub script: String,
    pub blocks: Vec<Block>,
    pub overrides: Vec<(String, String)>,
}

impl Node {
    pub fn find(&self, id: &str) -> Option<&Element> {
        self.elems.iter().find(|e| e.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Element> {
        self.elems.iter_mut().find(|e| e.id == id)
    }

    pub fn new_elem_id(&self, base: &str) -> String {
        (1..)
            .map(|i| format!("{base}{i}"))
            .find(|id| self.find(id).is_none())
            .unwrap()
    }

    /// Имя для копии элемента (как в Godot): исходное имя, если оно свободно, иначе `имя2`, `имя3`…
    /// Цифры в конце старого имени заменяются: `text1` → `text2`, `hero` → `hero2`.
    pub fn copy_id(&self, id: &str) -> String {
        if !id.is_empty() && self.find(id).is_none() {
            return id.to_string();
        }
        let base = id.trim_end_matches(|c: char| c.is_ascii_digit());
        let base = if base.is_empty() { id } else { base };
        let start: u64 = id[base.len()..].parse().unwrap_or(1);
        (start.max(1) + 1..)
            .map(|i| format!("{base}{i}"))
            .find(|c| self.find(c).is_none())
            .unwrap()
    }

    pub fn find_idx(&self, id: &str) -> Option<usize> {
        self.elems.iter().position(|e| e.id == id)
    }

    /// Прямоугольник, как он виден на экране: масштаб идёт от центра.
    pub fn vis_rect(&self, i: usize) -> (f32, f32, f32, f32) {
        let (x, y) = self.world_pos(i);
        let e = &self.elems[i];
        let (w, h) = (e.w * e.scale_x, e.h * e.scale_y);
        (x - (w - e.w) * 0.5, y - (h - e.h) * 0.5, w, h)
    }

    pub fn world_pos(&self, idx: usize) -> (f32, f32) {
        let mut x = 0.0f32;
        let mut y = 0.0f32;
        let mut cur = Some(idx);
        let mut depth = 0;
        while let Some(i) = cur {
            if depth >= 16 || i >= self.elems.len() {
                break;
            }
            let e = &self.elems[i];
            match self.find_idx(&e.parent).filter(|&p| self.elems[p].layout) {
                Some(p) => {
                    let ((fx, fy), _) = self.flow(p, i);
                    x += fx;
                    y += fy - self.elems[p].scroll;
                }
                None => {
                    x += e.x;
                    y += e.y;
                }
            }
            cur = if e.parent.is_empty() {
                None
            } else {
                self.find_idx(&e.parent)
            };
            depth += 1;
        }
        (x, y)
    }

    /// Место ребёнка `child` в контейнере `p` и полная высота содержимого.
    pub fn flow(&self, p: usize, child: usize) -> ((f32, f32), f32) {
        const GAP: f32 = 8.0;
        let pid = &self.elems[p].id;
        let max_x = self.elems[p].w - GAP;
        let (mut x, mut y, mut row, mut at) = (GAP, GAP, 0.0f32, (GAP, GAP));
        for (i, e) in self
            .elems
            .iter()
            .enumerate()
            .filter(|(_, e)| &e.parent == pid)
        {
            if x > GAP && x + e.w > max_x {
                x = GAP;
                y += row + GAP;
                row = 0.0;
            }
            if i == child {
                at = (x, y);
            }
            x += e.w + GAP;
            row = row.max(e.h);
        }
        (at, y + row + GAP)
    }

    pub fn is_visible(&self, idx: usize, playing: bool) -> bool {
        let mut cur = Some(idx);
        let mut depth = 0;
        while let Some(i) = cur {
            if depth >= 16 || i >= self.elems.len() {
                break;
            }
            let e = &self.elems[i];
            if playing && !e.visible {
                return false;
            }
            if !playing && !e.editor_visible {
                return false;
            }
            // ребёнок, прокрученный за край контейнера, не виден и не нажимается
            if let Some(p) = self
                .find_idx(&e.parent)
                .filter(|&p| playing && self.elems[p].layout)
            {
                let y = self.flow(p, i).0 .1 - self.elems[p].scroll;
                if y + e.h <= 0.0 || y >= self.elems[p].h {
                    return false;
                }
            }
            cur = if e.parent.is_empty() {
                None
            } else {
                self.find_idx(&e.parent)
            };
            depth += 1;
        }
        true
    }

    pub fn has_ancestor(&self, idx: usize, ancestor_id: &str) -> bool {
        let mut cur = Some(idx);
        let mut depth = 0;
        while let Some(i) = cur {
            if depth >= 16 || i >= self.elems.len() {
                break;
            }
            let e = &self.elems[i];
            if e.id == ancestor_id {
                return true;
            }
            cur = if e.parent.is_empty() {
                None
            } else {
                self.find_idx(&e.parent)
            };
            depth += 1;
        }
        false
    }

    /// Разворачивает вложенные ноды-экземпляры (`ElemType::Instance`) с учётом переопределений.
    pub fn collect_instance_scripts(
        &self,
        all_nodes: &[Node],
        depth: usize,
        prefix: &str,
        out: &mut Vec<InstScript>,
    ) {
        if depth > 4 {
            return;
        }
        for el in &self.elems {
            if el.ty != ElemType::Instance {
                continue;
            }
            let anchor_id = if prefix.is_empty() {
                el.id.clone()
            } else {
                format!("{prefix}_{}", el.id)
            };
            let Some(src_raw) = all_nodes
                .iter()
                .find(|n| n.id == el.source || n.name == el.source)
            else {
                continue;
            };
            if src_raw.id == self.id {
                continue;
            }
            if !src_raw.script.is_empty() || !src_raw.blocks.is_empty() {
                out.push(InstScript {
                    anchor_id: anchor_id.clone(),
                    src_name: src_raw.name.clone(),
                    script: src_raw.script.clone(),
                    blocks: src_raw.blocks.clone(),
                    overrides: el.overrides.clone(),
                });
            }
            src_raw.collect_instance_scripts(all_nodes, depth + 1, &anchor_id, out);
        }
    }

    pub fn expand_instances(&self, all_nodes: &[Node], depth: usize) -> Node {
        if depth > 4 || !self.elems.iter().any(|e| e.ty == ElemType::Instance) {
            return self.clone();
        }
        let mut out = self.clone();
        out.elems.clear();
        for el in &self.elems {
            if el.ty != ElemType::Instance {
                out.elems.push(el.clone());
                continue;
            }
            // Контейнер-якорь для world_pos и видимости детей
            let mut anchor = el.clone();
            anchor.alpha = 0.0;
            anchor.solid = false;
            let anchor_id = anchor.id.clone();
            out.elems.push(anchor);

            let Some(src_raw) = all_nodes
                .iter()
                .find(|n| n.id == el.source || n.name == el.source)
            else {
                continue;
            };
            if src_raw.id == self.id {
                continue;
            }
            let src = src_raw.expand_instances(all_nodes, depth + 1);
            let start_idx = out.elems.len();
            // рамка экземпляра = габариты содержимого исходной ноды (x, y экземпляра = левый верхний угол)
            let mut bbox: Option<(f32, f32, f32, f32)> = None;
            for ch in src
                .elems
                .iter()
                .filter(|c| c.parent.is_empty() && c.w > 0.0 && c.h > 0.0)
            {
                bbox = Some(match bbox {
                    None => (ch.x, ch.y, ch.x + ch.w, ch.y + ch.h),
                    Some((a, b, c, d)) => (
                        a.min(ch.x),
                        b.min(ch.y),
                        c.max(ch.x + ch.w),
                        d.max(ch.y + ch.h),
                    ),
                });
            }
            let bbox = bbox.map(|(a, b, c, d)| (a, b, c - a, d - b));
            for mut ch in src.elems {
                let orig_id = ch.id.clone();
                if ch.parent.is_empty() {
                    if let Some((mx, my, _, _)) = bbox {
                        ch.x -= mx;
                        ch.y -= my;
                    }
                }
                ch.id = format!("{}_{}", anchor_id, orig_id);
                ch.parent = if ch.parent.is_empty() {
                    anchor_id.clone()
                } else {
                    format!("{}_{}", anchor_id, ch.parent)
                };
                ch.alpha *= el.alpha;
                ch.z_index += el.z_index;
                if el.fixed {
                    ch.fixed = true;
                }
                if !el.visible {
                    ch.visible = false;
                }
                if !el.editor_visible {
                    ch.editor_visible = false;
                }
                out.elems.push(ch);
            }
            for (k, v) in &el.overrides {
                if let Some((cid, prop)) = k.split_once('.') {
                    let target_id = format!("{}_{}", anchor_id, cid);
                    if let Some(ch) = out.elems[start_idx..]
                        .iter_mut()
                        .find(|c| c.id == target_id)
                    {
                        apply_override(ch, prop, v);
                    }
                    continue;
                }
                let token = format!("{{{}}}", k);
                let mut hit = false;
                for ch in out.elems[start_idx..].iter_mut() {
                    if ch.text.contains(&token) {
                        ch.text = ch.text.replace(&token, v);
                        hit = true;
                    }
                }
                if hit {
                    continue;
                }
                match k.as_str() {
                    "text" => {
                        if let Some(ch) = out.elems[start_idx..].iter_mut().find(|c| {
                            matches!(c.ty, ElemType::Text | ElemType::Button | ElemType::Rect)
                        }) {
                            ch.text = v.clone();
                        }
                    }
                    "color" => {
                        if let Some(ch) = out.elems[start_idx..]
                            .iter_mut()
                            .find(|c| c.ty != ElemType::Image)
                        {
                            ch.color = Color::parse(v, ch.color);
                        }
                    }
                    "icon" | "texture" | "image" => {
                        if let Some(ch) = out.elems[start_idx..]
                            .iter_mut()
                            .rev()
                            .find(|c| c.ty == ElemType::Image)
                        {
                            ch.text = v.clone();
                        }
                    }
                    "value" | "max_value" => {
                        if let Some(ch) = out.elems[start_idx..]
                            .iter_mut()
                            .find(|c| c.ty == ElemType::Bar)
                        {
                            apply_override(ch, k, v);
                        }
                    }
                    _ => {}
                }
            }
            let sx = el.scale_x.clamp(0.05, 20.0);
            let sy = el.scale_y.clamp(0.05, 20.0);
            let sm = sx.min(sy);
            if (sx - 1.0).abs() > 0.0001 || (sy - 1.0).abs() > 0.0001 {
                for ch in out.elems[start_idx..].iter_mut() {
                    ch.x *= sx;
                    ch.y *= sy;
                    ch.w *= sx;
                    ch.h *= sy;
                    ch.font_size *= sm;
                    ch.text_stroke *= sm;
                    ch.text_curve *= sm;
                    ch.shadow *= sm;
                    ch.shadow_x *= sx;
                    ch.shadow_y *= sy;
                    ch.radius_tl *= sm;
                    ch.radius_tr *= sm;
                    ch.radius_bl *= sm;
                    ch.radius_br *= sm;
                }
            }
            let a = &mut out.elems[start_idx - 1];
            if let Some((_, _, bw, bh)) = bbox {
                a.w = bw * sx;
                a.h = bh * sy;
            }
            a.scale_x = 1.0;
            a.scale_y = 1.0;
        }
        out
    }

    pub fn template_params(&self, globals: &[String]) -> Vec<(String, bool)> {
        let mut out: Vec<(String, bool)> = Vec::new();
        for e in &self.elems {
            let t = e.text.as_str();
            let mut rest = t;
            while let Some(i) = rest.find('{') {
                let after = &rest[i + 1..];
                let Some(j) = after.find('}') else { break };
                let name = &after[..j];
                rest = &after[j + 1..];
                let ok = !name.is_empty()
                    && !name.starts_with('_')
                    && !name.starts_with("n_")
                    && !name.chars().next().map_or(true, |c| c.is_ascii_digit())
                    && name.chars().all(|c| c.is_alphanumeric() || c == '_');
                if !ok || globals.iter().any(|g| g == name) {
                    continue;
                }
                let img = e.ty == ElemType::Image;
                if let Some(ex) = out.iter_mut().find(|(n, _)| n == name) {
                    ex.1 |= img;
                } else {
                    out.push((name.to_string(), img));
                }
            }
        }
        out
    }

    pub fn tree_order(&self) -> Vec<(usize, usize)> {
        let n = self.elems.len();
        let mut visited = vec![false; n];
        let mut out = Vec::with_capacity(n);
        fn visit(
            elems: &[Element],
            i: usize,
            depth: usize,
            visited: &mut [bool],
            out: &mut Vec<(usize, usize)>,
        ) {
            if i >= elems.len() || visited[i] {
                return;
            }
            visited[i] = true;
            out.push((i, depth));
            let pid = &elems[i].id;
            for j in 0..elems.len() {
                if !visited[j] && elems[j].parent == *pid {
                    visit(elems, j, depth + 1, visited, out);
                }
            }
        }
        for i in 0..n {
            if !visited[i] {
                let p = &self.elems[i].parent;
                if p.is_empty() || self.find_idx(p).is_none() {
                    visit(&self.elems, i, 0, &mut visited, &mut out);
                }
            }
        }
        for i in 0..n {
            if !visited[i] {
                visit(&self.elems, i, 0, &mut visited, &mut out);
            }
        }
        out
    }

    /// Локальные переменные ноды: только из блоков «Перехватить значение» и использований `n_имя` (например `{n_score}`).
    pub fn collected_local_vars(&self) -> Vec<(Var, bool)> {
        let mut names: Vec<(String, bool)> = Vec::new();
        let mut add = |name: &str, from_intercept: bool| {
            let t = name.trim();
            if t.is_empty()
                || t.chars().next().map_or(true, |c| c.is_ascii_digit())
                || !t.chars().all(|c| c.is_alphanumeric() || c == '_')
            {
                return;
            }
            if let Some(ex) = names.iter_mut().find(|(n, _)| n == t) {
                if from_intercept {
                    ex.1 = true;
                }
            } else {
                names.push((t.to_string(), from_intercept));
            }
        };
        let scan_n = |txt: &str, add_fn: &mut dyn FnMut(&str, bool)| {
            let b = txt.as_bytes();
            let mut i = 0;
            while i + 2 < b.len() {
                if b[i] == b'n' && b[i + 1] == b'_' {
                    let prev_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
                    if prev_ok && (b[i + 2].is_ascii_alphanumeric() || b[i + 2] == b'_') {
                        let mut j = i + 2;
                        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
                            j += 1;
                        }
                        if let Ok(ident) = std::str::from_utf8(&b[i..j]) {
                            add_fn(ident, false);
                        }
                        i = j;
                        continue;
                    }
                }
                i += 1;
            }
        };
        for b in &self.blocks {
            if b.kind == super::blocks::BlockKind::Intercept {
                add(&b.b, true);
            }
            scan_n(&b.a, &mut add);
            scan_n(&b.b, &mut add);
            scan_n(&b.c, &mut add);
        }
        scan_n(&self.script, &mut add);
        for e in &self.elems {
            scan_n(&e.text, &mut add);
            scan_n(&e.value_var, &mut add);
            scan_n(&e.max_var, &mut add);
            scan_n(&e.script, &mut add);
            for b in &e.blocks {
                if b.kind == super::blocks::BlockKind::Intercept {
                    add(&b.b, true);
                }
                scan_n(&b.a, &mut add);
                scan_n(&b.b, &mut add);
                scan_n(&b.c, &mut add);
            }
        }
        names
            .into_iter()
            .map(|(name, ic)| {
                let value = self
                    .vars
                    .iter()
                    .find(|v| v.name == name)
                    .map(|v| v.value.clone())
                    .unwrap_or(VarValue::Int(0));
                (Var { name, value }, ic)
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum VarValue {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
}

impl VarValue {
    pub fn parse(s: &str) -> VarValue {
        let t = s.trim();

        match t {
            "true" => return VarValue::Bool(true),
            "false" => return VarValue::Bool(false),
            _ => {}
        }

        if let Ok(i) = t.parse::<i64>() {
            return VarValue::Int(i);
        }

        if let Ok(f) = t.parse::<f64>() {
            if f.is_finite() {
                return VarValue::Float(f);
            }
        }

        let b = t.as_bytes();

        if t.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[t.len() - 1] == b[0] {
            let inner = &t[1..t.len() - 1];
            let mut out = String::new();
            let mut it = inner.chars();

            while let Some(c) = it.next() {
                if c == '\\' {
                    match it.next() {
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some(o) => out.push(o),
                        None => {}
                    }
                } else {
                    out.push(c);
                }
            }

            return VarValue::Str(out);
        }

        VarValue::Str(t.to_string())
    }

    pub fn literal(&self) -> String {
        match self {
            VarValue::Int(i) => i.to_string(),
            VarValue::Float(f) => crate::lua::fmt_float(*f),
            VarValue::Bool(b) => b.to_string(),
            VarValue::Str(s) => quote(s),
        }
    }

    pub fn shown(&self) -> String {
        match self {
            VarValue::Str(s) => s.clone(),
            other => other.literal(),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            VarValue::Int(_) | VarValue::Float(_) => "число",
            VarValue::Str(_) => "текст",
            VarValue::Bool(_) => "да/нет",
        }
    }
}

pub fn quote(s: &str) -> String {
    let mut o = String::from("\"");

    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => {}
            c => o.push(c),
        }
    }

    o.push('"');
    o
}

#[derive(Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    pub value: VarValue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectPaths {
    pub nodes: String,
    pub images: String,
    pub sounds: String,
    pub scripts: String,
}

impl Default for ProjectPaths {
    fn default() -> Self {
        ProjectPaths {
            nodes: "nodes".into(),
            images: "images".into(),
            sounds: "sounds".into(),
            scripts: "scripts".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Project {
    pub name: String,
    pub app_name: String,
    pub app_icon: String,
    pub package_name: String,
    pub version: String,
    pub dir: String,
    pub orientation: Orientation,
    /// Частота кадров при запуске игры.
    pub fps: FpsMode,
    /// Показывать кнопку консоли «>_» поверх запущенной игры.
    pub show_console: bool,
    /// Показывать кнопку «⋮» (выбор устройства) поверх запущенной игры.
    pub show_dots: bool,
    pub start: String,
    pub editor_cur: String,
    pub editor_tabs: Vec<String>,
    pub nodes: Vec<Node>,
    pub vars: Vec<Var>,
    pub text_rules: String,
    pub paths: ProjectPaths,
}

impl Default for Project {
    fn default() -> Self {
        Project {
            name: "Project".into(),
            app_name: String::new(),
            app_icon: String::new(),
            package_name: String::new(),
            version: "1.0".into(),
            dir: String::new(),
            orientation: Orientation::Landscape,
            fps: FpsMode::Device,
            show_console: true,
            show_dots: true,
            start: String::new(),
            editor_cur: String::new(),
            editor_tabs: Vec::new(),
            nodes: Vec::new(),
            vars: Vec::new(),
            text_rules: String::new(),
            paths: ProjectPaths::default(),
        }
    }
}

impl Project {
    pub fn find(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    pub fn find_idx(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.id == id)
    }

    pub fn new_node_id(&self) -> String {
        (1..)
            .map(|i| format!("node{i}"))
            .find(|id| self.find(id).is_none())
            .unwrap()
    }

    pub fn blank(dir: &str, name: &str) -> Project {
        let n = Node {
            id: "node1".into(),
            name: "node1".into(),
            ..Default::default()
        };

        Project {
            dir: dir.into(),
            name: name.into(),
            package_name: Self::default_package_for(name),
            start: "node1".into(),
            editor_cur: String::new(),
            editor_tabs: Vec::new(),
            nodes: vec![n],
            ..Default::default()
        }
    }

    pub fn default_package_for(name: &str) -> String {
        let mut slug = String::new();
        for ch in name.chars() {
            let mapped = match ch {
                'а' | 'А' => "a",
                'б' | 'Б' => "b",
                'в' | 'В' => "v",
                'г' | 'Г' => "g",
                'д' | 'Д' => "d",
                'е' | 'Е' | 'ё' | 'Ё' | 'э' | 'Э' => "e",
                'ж' | 'Ж' => "zh",
                'з' | 'З' => "z",
                'и' | 'И' | 'і' | 'І' | 'ї' | 'Ї' => "i",
                'й' | 'Й' => "y",
                'к' | 'К' => "k",
                'л' | 'Л' => "l",
                'м' | 'М' => "m",
                'н' | 'Н' => "n",
                'о' | 'О' => "o",
                'п' | 'П' => "p",
                'р' | 'Р' => "r",
                'с' | 'С' => "s",
                'т' | 'Т' => "t",
                'у' | 'У' => "u",
                'ф' | 'Ф' => "f",
                'х' | 'Х' => "h",
                'ц' | 'Ц' => "ts",
                'ч' | 'Ч' => "ch",
                'ш' | 'Ш' => "sh",
                'щ' | 'Щ' => "sch",
                'ы' | 'Ы' => "y",
                'ю' | 'Ю' => "yu",
                'я' | 'Я' => "ya",
                'є' | 'Є' => "ye",
                'ґ' | 'Ґ' => "g",
                'a'..='z' | '0'..='9' | '_' => {
                    slug.push(ch);
                    continue;
                }
                'A'..='Z' => {
                    slug.push(ch.to_ascii_lowercase());
                    continue;
                }
                ' ' | '-' | '.' => {
                    if !slug.is_empty() && !slug.ends_with('_') {
                        slug.push('_');
                    }
                    continue;
                }
                _ => continue,
            };
            slug.push_str(mapped);
        }
        let slug = slug.trim_matches('_');
        let mut final_slug = if slug.is_empty() {
            "game".to_string()
        } else {
            slug.to_string()
        };
        if !final_slug.as_bytes()[0].is_ascii_lowercase() {
            final_slug.insert(0, 'g');
        }
        format!("com.artex.{final_slug}")
    }

    pub fn effective_app_name(&self) -> String {
        let s = self.app_name.trim();
        if s.is_empty() {
            self.name.clone()
        } else {
            s.to_string()
        }
    }

    pub fn effective_package_name(&self) -> String {
        let s = self.package_name.trim();
        if !s.is_empty() && s.contains('.') && s != "com.artemforand.artex" {
            return s.to_string();
        }
        Self::default_package_for(&self.name)
    }

    pub fn effective_version(&self) -> String {
        let s = self.version.trim();
        if s.is_empty() {
            "1.0".into()
        } else {
            s.to_string()
        }
    }

    pub fn node_tsene_rel(&self, n: &Node) -> String {
        if !n.path.is_empty() {
            super::res::rel(&n.path)
        } else {
            format!("{}/{}.tsene", self.paths.nodes, n.name)
        }
    }

    pub fn node_dir_rel(&self, node_name: &str) -> String {
        super::res::join(&self.paths.nodes, node_name)
    }

    pub fn img_rel(&self, text: &str) -> String {
        let r = super::res::rel(text);
        if r.contains('/') {
            r
        } else {
            super::res::join(&self.paths.images, &r)
        }
    }

    pub fn sound_rel(&self, text: &str) -> String {
        let r = super::res::rel(text);
        if r.contains('/') {
            r
        } else {
            super::res::join(&self.paths.sounds, &r)
        }
    }

    pub fn var_names(&self) -> Vec<String> {
        self.vars.iter().map(|v| v.name.clone()).collect()
    }
}
fn apply_override(ch: &mut Element, prop: &str, v: &str) {
    let f: f32 = v.trim().parse().unwrap_or(0.0);
    match prop {
        "text" | "texture" | "image" | "file" | "icon" => ch.text = v.to_string(),
        "color" => ch.color = Color::parse(v, ch.color),
        "font_size" => ch.font_size = f.max(0.0),
        "x" => ch.x = f,
        "y" => ch.y = f,
        "w" | "width" => ch.w = f.max(4.0),
        "h" | "height" => ch.h = f.max(4.0),
        "value" => ch.value = f,
        "max_value" => ch.max_value = f.max(0.001),
        "visible" => ch.visible = v.trim() != "false" && v.trim() != "0",
        "alpha" => ch.alpha = (f / 100.0).clamp(0.0, 1.0),
        "rotation" => ch.rotation = f,
        _ => {}
    }
}

pub fn joy_style_name(s: u8) -> &'static str {
    match s % 4 {
        1 => "Неон",
        2 => "Квадрат",
        3 => "Крестовина",
        _ => "Классика",
    }
}

fn adapt_axis(pos: f32, old_size: f32, new_size: f32, old_view: f32, new_view: f32) -> f32 {
    if pos >= -1.0 && pos + old_size <= old_view + 1.0 {
        let right_margin = old_view - (pos + old_size);
        if pos <= 24.0 && pos + new_size <= new_view {
            pos.round()
        } else if right_margin <= 24.0 && new_view - new_size - right_margin >= 0.0 {
            (new_view - new_size - right_margin).round()
        } else {
            let avail_old = (old_view - old_size).max(1.0);
            let avail_new = (new_view - new_size).max(0.0);
            let frac = (pos / avail_old).clamp(0.0, 1.0);
            (frac * avail_new).round()
        }
    } else {
        (pos * new_view / old_view).round()
    }
}

/// Адаптирует корневые элементы ноды при смене размеров/ориентации экрана без искажения пропорций.
pub fn adapt_node_orientation(n: &mut Node, old_w: f32, old_h: f32, new_w: f32, new_h: f32) {
    if old_w <= 1.0 || old_h <= 1.0 || new_w <= 1.0 || new_h <= 1.0 {
        return;
    }
    if (old_w - new_w).abs() <= 1.0 && (old_h - new_h).abs() <= 1.0 {
        return;
    }
    for el in &mut n.elems {
        if !el.parent.is_empty() {
            continue;
        }
        let old_ew = el.w;
        let old_eh = el.h;
        let new_ew = if old_ew >= old_w - 2.0 {
            new_w.round()
        } else if old_ew >= old_w * 0.9 {
            (old_ew * new_w / old_w).round().max(1.0)
        } else if old_ew <= old_w + 1.0 && old_ew > new_w {
            new_w.round().max(10.0)
        } else {
            old_ew
        };
        let new_eh = if old_eh >= old_h - 2.0 {
            new_h.round()
        } else if old_eh >= old_h * 0.9 {
            (old_eh * new_h / old_h).round().max(1.0)
        } else if old_eh <= old_h + 1.0 && old_eh > new_h {
            new_h.round().max(10.0)
        } else {
            old_eh
        };
        let new_x = adapt_axis(el.x, old_ew, new_ew, old_w, new_w);
        let new_y = adapt_axis(el.y, old_eh, new_eh, old_h, new_h);
        el.x = new_x;
        el.y = new_y;
        el.w = new_ew;
        el.h = new_eh;
    }
}
