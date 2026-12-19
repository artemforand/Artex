//! Режим «Запуск»: проигрывает проект, выполняя Lua-скрипты нод и элементов.
//!
//! Всё состояние лежит в `RefCell`, а Lua-функции получают `&Play` через upvalue,
//! поэтому обратные вызовы из Lua безопасно меняют сцену, пока Rust ждёт `pcall`.
use super::interp::Interp;
use crate::core::types::{Color, Orientation};
use crate::lua::ffi::*;
use crate::lua::pp::preprocess;
use crate::lua::{Lua, L};
use crate::scene::res;
use crate::scene::{ElemType, Element, Node, Project, Var, VarValue};
use std::cell::{Ref, RefCell};
use std::collections::HashMap;
use std::os::raw::{c_int, c_void};
use std::panic::{catch_unwind, AssertUnwindSafe};

const PRELUDE: &str = include_str!("prelude.lua");
/// Лимит инструкций Lua за один вызов скрипта (защита от вечных циклов без wait()).
const SCRIPT_LIMIT: c_int = 50_000_000;

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub gravity: f32,
    pub drag: f32,
    pub size: f32,
    pub end_size: f32,
    pub life: f32,
    pub max_life: f32,
    pub color: Color,
    pub shape: u8,
}

#[derive(Default)]
pub struct State {
    pub pr: Project,
    pub cur: String,
    pub next: String,
    pub error: String,
    pub effect: String,
    pub prev: Node,
    pub anim: f32,
    pub history: Vec<String>,
    /// канонический путь -> текущий масштаб нажатого элемента
    pub pv: HashMap<String, f32>,
    pub held: String,
    /// Только что вошли в ноду с анимацией: первый кадр после загрузки не должен «съедать» анимацию.
    pub fresh: bool,
    pub cam_x: f32,
    pub cam_y: f32,
    pub cam_zoom: f32,
    /// Камера ещё не трогалась скриптом: держится в центре вида (0..vw, 0..vh), как в редакторе.
    pub cam_auto: bool,
    pub cam_smooth: f32,
    pub cam_target: Option<(usize, usize)>,
    /// индекс элемента-джойстика -> (pointer_id, dx, dy)
    pub joy: HashMap<usize, (Option<i32>, f32, f32)>,
    pub touch_down: HashMap<i32, (f32, f32)>,
    pub touch_last: HashMap<i32, (f32, f32)>,
    pub touch_pressed: HashMap<i32, Vec<String>>,
    pub custom_props: HashMap<(usize, usize, String), VarValue>,
    pub pending_sounds: Vec<String>,
    pub pending_music: Vec<(String, String, f32)>,
    pub view_w: f32,
    pub view_h: f32,
    pub cam_shake_power: f32,
    pub cam_shake_time: f32,
    pub cam_shake_x: f32,
    pub cam_shake_y: f32,
    pub particles: Vec<Particle>,
    pub rng: u32,
    pub fps_accum: f32,
    pub fps_frames: u32,
    pub fps_value: i32,
    pub elapsed: f32,
    /// Картинки (пути относительно папки проекта), которые нужно прочитать заранее.
    pub preload: Vec<String>,
    pub init_global_elems: std::collections::HashSet<String>,
    /// Исходные ноды проекта (без развёрнутых экземпляров): из них при каждом входе собирается сцена заново.
    pub orig: Vec<Node>,
    pub http_seq: u32,
    pub spawn_depth: u32,
}

pub type Target = (usize, Option<usize>);

impl State {
    /// Нода по пути: `res://nodes/simulator`, `res:/nodes/simulator.tsene`, `simulator`, имя или id.
    /// Ищет и по имени ноды, и по имени файла сцены (после переименования файла в «Файлах» имя ноды может отличаться).
    pub fn by_path(&self, p: &str) -> Option<usize> {
        let full = res::rel(p);
        let full_noext = full.strip_suffix(".tsene").unwrap_or(&full).to_string();
        let mut rel = full_noext.clone();
        if let Some(r) = rel.strip_prefix("nodes/") {
            rel = r.to_string();
        } else if let Some(r) = rel.strip_prefix("node/") {
            rel = r.to_string();
        }
        let nodes = &self.pr.nodes;
        let stem = |n: &Node| -> String {
            let t = self.pr.node_tsene_rel(n);
            let t = t.strip_suffix(".tsene").unwrap_or(&t).to_string();
            t.rsplit('/').next().unwrap_or("").to_string()
        };
        let no_ext = |n: &Node| -> String {
            let t = self.pr.node_tsene_rel(n);
            t.strip_suffix(".tsene").unwrap_or(&t).to_string()
        };
        nodes
            .iter()
            .position(|n| n.name == rel || n.id == rel)
            .or_else(|| nodes.iter().position(|n| no_ext(n) == full_noext))
            .or_else(|| nodes.iter().position(|n| stem(n) == rel))
            .or_else(|| {
                let low = rel.to_lowercase();
                nodes
                    .iter()
                    .position(|n| n.name.to_lowercase() == low || stem(n).to_lowercase() == low)
            })
    }
    pub fn node_names(&self) -> String {
        self.pr
            .nodes
            .iter()
            .map(|n| n.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn canon(n: &Node, e: Option<&Element>) -> String {
        match e {
            Some(e) => format!("res/nodes/{}/{}", n.name, e.id),
            None => format!("res/nodes/{}", n.name),
        }
    }
    /// res/nodes/node1/text1 | res/nodes/node1 | node1/text1 | text1 (элемент текущей ноды)
    pub fn resolve(&self, raw: &str) -> Option<Target> {
        let (rel, had) = res::res_rel(raw);
        let mut segs = res::split(&rel);
        let mut explicit = false;
        if !segs.is_empty()
            && (segs[0] == "nodes" || segs[0] == "node")
            && (had || self.by_path(&segs[0]).is_none())
        {
            segs.remove(0);
            explicit = true;
        }
        match segs.len() {
            1 => {
                if !explicit {
                    if let Some(ci) = self.by_path(&self.cur) {
                        if let Some(ei) =
                            self.pr.nodes[ci].elems.iter().position(|e| e.id == segs[0])
                        {
                            return Some((ci, Some(ei)));
                        }
                    }
                    for (gi, gn) in self.pr.nodes.iter().enumerate() {
                        if gn.global && gn.id != self.cur {
                            if let Some(ei) = gn.elems.iter().position(|e| e.id == segs[0]) {
                                return Some((gi, Some(ei)));
                            }
                        }
                    }
                    for (gi, gn) in self.pr.nodes.iter().enumerate() {
                        if !gn.global && gn.id != self.cur {
                            if let Some(ei) =
                                gn.elems.iter().position(|e| e.global && e.id == segs[0])
                            {
                                return Some((gi, Some(ei)));
                            }
                        }
                    }
                }
                self.by_path(&segs[0]).map(|n| (n, None))
            }
            2 => {
                let ni = self.by_path(&segs[0])?;
                let ei = self.pr.nodes[ni]
                    .elems
                    .iter()
                    .position(|e| e.id == segs[1])?;
                Some((ni, Some(ei)))
            }
            _ => None,
        }
    }
    pub fn cur_node(&self) -> Option<&Node> {
        self.by_path(&self.cur).map(|i| &self.pr.nodes[i])
    }
    /// Масштаб элемента сейчас (для рисования эффекта нажатия).
    pub fn factor(&self, n: &Node, e: &Element) -> f32 {
        if self.pv.is_empty() {
            return 1.0;
        }
        self.pv
            .get(&State::canon(n, Some(e)))
            .copied()
            .unwrap_or(1.0)
    }
}

pub struct Play {
    st: RefCell<State>,
    lua: RefCell<Option<Lua>>,
    interp: RefCell<Interp>,
}

/// Файл картинки существует (как и в `Img::load`: с .png или в формате .rgba).
fn img_file_exists(dir: &str, rel: &str) -> bool {
    let base = format!("{dir}/{rel}");
    [base.clone(), format!("{base}.png"), format!("{base}.rgba")]
        .iter()
        .any(|p| std::path::Path::new(p).is_file())
}

fn raise_owned(l: L, msg: String) -> c_int {
    l.push_str(&msg);
    drop(msg);
    unsafe { lua_error(l.0) }
}

macro_rules! cb {
    ($name:ident => $inner:ident) => {
        unsafe extern "C" fn $name(raw: *mut lua_State) -> c_int {
            let l = L(raw);
            let play = &*(l.to_userdata(upvalue_index(1)) as *const Play);
            let r = catch_unwind(AssertUnwindSafe(|| $inner(l, play)));
            match r {
                Ok(Ok(n)) => n,
                Ok(Err(msg)) => raise_owned(l, msg),
                Err(_) => raise_owned(l, "внутренняя ошибка движка".to_string()),
            }
        }
    };
}

fn arg_str(l: L, i: c_int) -> Result<String, String> {
    l.to_str(i)
        .ok_or_else(|| format!("аргумент {i}: ожидалась строка"))
}
fn arg_num(l: L, i: c_int) -> Result<f32, String> {
    l.to_num(i)
        .map(|v| v as f32)
        .ok_or_else(|| format!("аргумент {i}: ожидалось число"))
}

fn do_norm(l: L, p: &Play) -> Result<c_int, String> {
    let raw = arg_str(l, 1)?;
    let st = p.st.borrow();
    match st.resolve(&raw) {
        None => {
            l.push_nil();
            Ok(1)
        }
        Some((ni, ei)) => {
            let n = &st.pr.nodes[ni];
            l.push_str(&State::canon(n, ei.map(|i| &n.elems[i])));
            l.push_str(if ei.is_some() { "elem" } else { "node" });
            let h = ((ni as i64) << 20) | ei.map_or(0xFFFFF, |e| (e as i64) & 0xFFFFF);
            l.push_int(h);
            Ok(3)
        }
    }
}

fn key_str<'a>(l: L, i: c_int) -> Result<&'a str, String> {
    if l.ty(i) != LUA_TSTRING {
        return Err(format!("аргумент {i}: ожидалась строка"));
    }
    unsafe {
        let mut n = 0usize;
        let p = lua_tolstring(l.0, i, &mut n);
        if p.is_null() {
            return Err("некорректный ключ".into());
        }
        let b = std::slice::from_raw_parts(p as *const u8, n);
        std::str::from_utf8(b).map_err(|_| "некорректный UTF-8".to_string())
    }
}

fn get_prop(
    l: L,
    st: &State,
    ni: usize,
    ei: Option<usize>,
    key: &str,
    path_idx: c_int,
) -> Result<c_int, String> {
    let n = st
        .pr
        .nodes
        .get(ni)
        .ok_or_else(|| "объект не найден".to_string())?;
    match ei {
        Some(ei) => {
            let e = n
                .elems
                .get(ei)
                .ok_or_else(|| "элемент не найден".to_string())?;
            match key {
                "x" => l.push_num(e.x as f64),
                "y" => l.push_num(e.y as f64),
                "w" | "width" => l.push_num(e.w as f64),
                "h" | "height" => l.push_num(e.h as f64),
                "text" | "image" => l.push_str(&e.text),
                "texture" => {
                    if e.ty == ElemType::Image {
                        l.push_str(&e.text)
                    } else {
                        l.push_nil()
                    }
                }
                "color" => l.push_str(&e.color.hex()),
                "visible" => l.push_bool(e.visible),
                "press" => l.push_num(e.press as f64),
                "radius_tl" => l.push_num(e.radius_tl as f64),
                "radius_tr" => l.push_num(e.radius_tr as f64),
                "radius_bl" => l.push_num(e.radius_bl as f64),
                "radius_br" => l.push_num(e.radius_br as f64),
                "radius" => l.push_num(e.radius_tl as f64),
                "font" => l.push_str(&e.font),
                "font_size" => l.push_num(e.font_size as f64),
                "text_stroke" => l.push_num(e.text_stroke as f64),
                "text_curve" => l.push_num(e.text_curve as f64),
                "text_rules" => l.push_str(&e.text_rules),
                "text_stroke_color" => l.push_str(&e.text_stroke_color.hex()),
                "shadow" => l.push_num(e.shadow as f64),
                "shadow_x" => l.push_num(e.shadow_x as f64),
                "shadow_y" => l.push_num(e.shadow_y as f64),
                "shadow_color" => l.push_str(&e.shadow_color.hex()),
                "parent" => l.push_str(&e.parent),
                "alpha" => l.push_num(e.alpha as f64),
                "z_index" => l.push_int(e.z_index as i64),
                "solid" => l.push_bool(e.solid),
                "on_floor" => l.push_bool(e.on_floor),
                "on_wall" => l.push_bool(e.on_wall),
                "on_ceiling" => l.push_bool(e.on_ceiling),
                "fixed" => l.push_bool(e.fixed),
                "flip_h" => l.push_bool(e.flip_h),
                "rotation" => l.push_num(e.rotation as f64),
                "group" => l.push_str(&e.group),
                "value" => l.push_num(e.value as f64),
                "max_value" => l.push_num(e.max_value as f64),
                "value_var" => l.push_str(&e.value_var),
                "max_var" => l.push_str(&e.max_var),
                "fill_mode" => l.push_int(e.fill_mode as i64),
                "fill_texture" | "bar_texture" => l.push_str(&e.fill_texture),
                "bg_texture" => l.push_str(&e.bg_texture),
                "style" | "joy_style" => l.push_int(e.joy_style as i64),
                "target" | "joy_target" => l.push_str(&e.joy_target),
                "speed" | "joy_speed" => l.push_num(e.joy_speed as f64),
                "dx" => l.push_num(st.joy.get(&ei).map_or(0.0, |j| j.1 as f64)),
                "dy" => l.push_num(st.joy.get(&ei).map_or(0.0, |j| j.2 as f64)),
                "power" => {
                    let (dx, dy) = st.joy.get(&ei).map_or((0.0, 0.0), |j| (j.1, j.2));
                    l.push_num(dx.hypot(dy).min(1.0) as f64);
                }
                "angle" => {
                    let (dx, dy) = st.joy.get(&ei).map_or((0.0, 0.0), |j| (j.1, j.2));
                    l.push_num((dy as f64).atan2(dx as f64));
                }
                "active" => l.push_bool(st.joy.get(&ei).map_or(false, |j| j.0.is_some())),
                "scale" | "scale_x" => l.push_num(e.scale_x as f64),
                "scale_y" => l.push_num(e.scale_y as f64),
                "id" | "name" => l.push_str(&e.id),
                "type" => l.push_str(e.ty.name()),
                "go" => l.push_str(&e.go),
                "script" => l.push_str(&e.script),
                "editor_visible" => l.push_bool(e.editor_visible),
                "source" => l.push_str(&e.source),
                "onTap" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("taps");
                    l.get_field(-1, &p);
                }
                "onRelease" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("releases");
                    l.get_field(-1, &p);
                }
                "onTouchMove" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("moves");
                    l.get_field(-1, &p);
                }
                "onBegan" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("begans");
                    l.get_field(-1, &p);
                }
                "onEnded" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("endeds");
                    l.get_field(-1, &p);
                }
                "onMoved" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("moveds");
                    l.get_field(-1, &p);
                }
                "onCancelled" => {
                    let p = arg_str(l, path_idx)?;
                    l.get_global("cancelleds");
                    l.get_field(-1, &p);
                }
                "global" => l.push_bool(e.global || (e.ty == ElemType::Sound && e.fixed)),
                "autoplay" => l.push_bool(e.solid),
                "volume" => l.push_num(e.value.clamp(0.0, 1.0) as f64),
                "file" => l.push_str(&e.text),
                _ => match st.custom_props.get(&(ni, ei, key.to_string())) {
                    Some(VarValue::Int(i)) => l.push_int(*i),
                    Some(VarValue::Float(f)) => l.push_num(*f),
                    Some(VarValue::Bool(b)) => l.push_bool(*b),
                    Some(VarValue::Str(sv)) => l.push_str(sv),
                    None => l.push_nil(),
                },
            }
        }
        None => match key {
            "name" => l.push_str(&n.name),
            "id" => l.push_str(&n.id),
            "bg" => l.push_str(&n.bg.hex()),
            "global" => l.push_bool(n.global),
            "script" => l.push_str(&n.script),
            "orientation" => l.push_str(n.orient.map_or("project", |o| o.name())),
            _ => l.push_nil(),
        },
    }
    Ok(1)
}

fn set_prop(
    l: L,
    st: &mut State,
    ni: usize,
    ei: Option<usize>,
    key: &str,
) -> Result<c_int, String> {
    // смена текстуры: путь нормализуется, наличие файла проверяется, картинка читается заранее
    let mut tex_path: Option<String> = None;
    let mut tex_fs_path: Option<String> = None;
    if ei.is_some() && (key == "texture" || key == "image") {
        let is_tex_el = st
            .pr
            .nodes
            .get(ni)
            .and_then(|n| n.elems.get(ei?))
            .map_or(false, |e| matches!(e.ty, ElemType::Image | ElemType::Bar));
        if is_tex_el {
            let raw = arg_str(l, 3)?;
            let rel = st.pr.img_rel(&raw);
            tex_fs_path = Some(format!("{}/{rel}", st.pr.dir));
            if !res::safe(&rel) {
                return Err(format!("недопустимый путь: {raw}"));
            }
            if !img_file_exists(&st.pr.dir, &rel) {
                return Err(format!("нет картинки: {}", res::res_path(&rel)));
            }
            st.preload.push(rel.clone());
            tex_path = Some(res::res_path(&rel));
        }
    }
    let n = st
        .pr
        .nodes
        .get_mut(ni)
        .ok_or_else(|| "объект не найден".to_string())?;
    match ei {
        Some(ei) => {
            let e = n
                .elems
                .get_mut(ei)
                .ok_or_else(|| "элемент не найден".to_string())?;
            match key {
                "x" => e.x = arg_num(l, 3)?,
                "y" => e.y = arg_num(l, 3)?,
                "w" | "width" => e.w = arg_num(l, 3)?,
                "h" | "height" => e.h = arg_num(l, 3)?,
                "text" => e.text = l.display(3),
                "texture" | "image" => match tex_path {
                    Some(p) => {
                        if e.ty == ElemType::Bar {
                            e.fill_texture = p;
                            e.fill_mode = 3;
                        } else {
                            e.text = p;
                        }
                        if e.ty == ElemType::Image {
                            if let Some(bytes) =
                                tex_fs_path.as_deref().and_then(|fp| std::fs::read(fp).ok())
                            {
                                if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
                                    let iw = u32::from_be_bytes([
                                        bytes[16], bytes[17], bytes[18], bytes[19],
                                    ]) as f32;
                                    let ih = u32::from_be_bytes([
                                        bytes[20], bytes[21], bytes[22], bytes[23],
                                    ]) as f32;
                                    if iw > 0.0 && ih > 0.0 && e.w > 0.0 && e.h > 0.0 {
                                        let nw = e.h * (iw / ih);
                                        e.x += (e.w - nw) * 0.5;
                                        e.w = nw;
                                    }
                                }
                            }
                        }
                    }
                    None if key == "image" => e.text = arg_str(l, 3)?,
                    None => return Err(format!("у «{}» нет текстуры: это не картинка", e.id)),
                },
                "color" => e.color = Color::parse(&arg_str(l, 3)?, e.color),
                "visible" => e.visible = l.to_bool(3),
                "press" => e.press = arg_num(l, 3)?.clamp(0.1, 1.0),
                "radius_tl" => e.radius_tl = arg_num(l, 3)?.max(0.0),
                "radius_tr" => e.radius_tr = arg_num(l, 3)?.max(0.0),
                "radius_bl" => e.radius_bl = arg_num(l, 3)?.max(0.0),
                "radius_br" => e.radius_br = arg_num(l, 3)?.max(0.0),
                "radius" => {
                    let r = arg_num(l, 3)?.max(0.0);
                    e.radius_tl = r;
                    e.radius_tr = r;
                    e.radius_bl = r;
                    e.radius_br = r;
                }
                "font" => e.font = arg_str(l, 3)?,
                "font_size" => e.font_size = arg_num(l, 3)?.max(0.0),
                "text_stroke" => e.text_stroke = arg_num(l, 3)?.max(0.0),
                "text_curve" => e.text_curve = arg_num(l, 3)?,
                "text_rules" => e.text_rules = arg_str(l, 3)?,
                "text_stroke_color" => {
                    e.text_stroke_color = Color::parse(&arg_str(l, 3)?, e.text_stroke_color)
                }
                "shadow" => e.shadow = arg_num(l, 3)?.max(0.0),
                "shadow_x" => e.shadow_x = arg_num(l, 3)?,
                "shadow_y" => e.shadow_y = arg_num(l, 3)?,
                "shadow_color" => e.shadow_color = Color::parse(&arg_str(l, 3)?, e.shadow_color),
                "parent" => e.parent = arg_str(l, 3)?,
                "alpha" => e.alpha = arg_num(l, 3)?.clamp(0.0, 1.0),
                "z_index" => e.z_index = arg_num(l, 3)?.round() as i32,
                "solid" => e.solid = l.to_bool(3),
                "fixed" => e.fixed = l.to_bool(3),
                "global" => {
                    let v = l.to_bool(3);
                    e.global = v;
                    if e.ty == ElemType::Sound {
                        e.fixed = v;
                    }
                }
                "autoplay" => e.solid = l.to_bool(3),
                "volume" => e.value = arg_num(l, 3)?.clamp(0.0, 1.0),
                "file" => e.text = arg_str(l, 3)?,
                "flip_h" => e.flip_h = l.to_bool(3),
                "rotation" => e.rotation = arg_num(l, 3)?,
                "group" => e.group = arg_str(l, 3)?,
                "value" => {
                    e.value = arg_num(l, 3)?;
                    e.value_var.clear();
                }
                "max_value" => {
                    e.max_value = arg_num(l, 3)?.max(0.001);
                    e.max_var.clear();
                }
                "value_var" => e.value_var = arg_str(l, 3)?,
                "max_var" => e.max_var = arg_str(l, 3)?,
                "fill_mode" => e.fill_mode = (arg_num(l, 3)? as i32).clamp(0, 3) as u8,
                "fill_texture" | "bar_texture" => {
                    let s = arg_str(l, 3)?;
                    e.fill_texture = s.clone();
                    if !s.is_empty() {
                        e.fill_mode = 3;
                    }
                }
                "bg_texture" => e.bg_texture = arg_str(l, 3)?,
                "style" | "joy_style" => e.joy_style = (arg_num(l, 3)? as i32).clamp(0, 3) as u8,
                "target" | "joy_target" => e.joy_target = arg_str(l, 3)?,
                "speed" | "joy_speed" => e.joy_speed = arg_num(l, 3)?.max(0.0),
                "scale" => {
                    let v = arg_num(l, 3)?.clamp(0.05, 20.0);
                    e.scale_x = v;
                    e.scale_y = v;
                }
                "scale_x" => e.scale_x = arg_num(l, 3)?.clamp(0.05, 20.0),
                "scale_y" => e.scale_y = arg_num(l, 3)?.clamp(0.05, 20.0),
                "go" => e.go = arg_str(l, 3)?,
                "script" => e.script = arg_str(l, 3)?,
                "editor_visible" => e.editor_visible = l.to_bool(3),
                "source" => e.source = arg_str(l, 3)?,
                _ => {
                    let val = match l.ty(3) {
                        LUA_TNIL => {
                            st.custom_props.remove(&(ni, ei, key.to_string()));
                            return Ok(0);
                        }
                        LUA_TBOOLEAN => VarValue::Bool(l.to_bool(3)),
                        LUA_TNUMBER => {
                            if l.is_integer(3) {
                                VarValue::Int(l.to_int(3))
                            } else {
                                VarValue::Float(l.to_num(3).unwrap_or(0.0))
                            }
                        }
                        _ => VarValue::Str(l.display(3)),
                    };
                    st.custom_props.insert((ni, ei, key.to_string()), val);
                }
            }
        }
        None => match key {
            "bg" => {
                n.bg = Color::parse(&arg_str(l, 3)?, n.bg);
            }
            "global" => n.global = l.to_bool(3),
            "orientation" => {
                let v = arg_str(l, 3)?;
                n.orient = if v == "project" || v.is_empty() {
                    None
                } else {
                    Some(Orientation::parse(&v))
                };
            }
            _ => return Err(format!("нет свойства у ноды: {key}")),
        },
    }
    Ok(0)
}

fn decode_h(h: i64) -> (usize, Option<usize>) {
    let ni = (h >> 20) as usize;
    let ei_raw = (h & 0xFFFFF) as usize;
    (
        ni,
        if ei_raw == 0xFFFFF {
            None
        } else {
            Some(ei_raw)
        },
    )
}

fn do_get_h(l: L, p: &Play) -> Result<c_int, String> {
    let (ni, ei) = decode_h(l.to_int(1));
    let key = key_str(l, 2)?;
    let st = p.st.borrow();
    get_prop(l, &st, ni, ei, key, 3)
}

fn do_set_h(l: L, p: &Play) -> Result<c_int, String> {
    let (ni, ei) = decode_h(l.to_int(1));
    let key = key_str(l, 2)?;
    let mut st = p.st.borrow_mut();
    set_prop(l, &mut st, ni, ei, key)
}

fn do_get(l: L, p: &Play) -> Result<c_int, String> {
    let path = arg_str(l, 1)?;
    let key = key_str(l, 2)?;
    let st = p.st.borrow();
    let (ni, ei) = st
        .resolve(&path)
        .ok_or_else(|| format!("нет объекта: {path}"))?;
    get_prop(l, &st, ni, ei, key, 1)
}

fn do_set(l: L, p: &Play) -> Result<c_int, String> {
    let path = arg_str(l, 1)?;
    let key = key_str(l, 2)?;
    let mut st = p.st.borrow_mut();
    let (ni, ei) = st
        .resolve(&path)
        .ok_or_else(|| format!("нет объекта: {path}"))?;
    set_prop(l, &mut st, ni, ei, key)
}

fn do_go(l: L, p: &Play) -> Result<c_int, String> {
    let path = arg_str(l, 1)?;
    let fx = if l.is_nil(2) {
        "fade".to_string()
    } else {
        arg_str(l, 2)?
    };
    let mut st = p.st.borrow_mut();
    let ni = st
        .by_path(&path)
        .ok_or_else(|| format!("нет ноды: {path} (есть: {})", st.node_names()))?;
    // Переход уже запланирован (двойной вызов за одно нажатие): не засоряем историю, побеждает последний вызов.
    if st.next.is_empty() {
        let cur = st.cur.clone();
        if st.pr.nodes[ni].id != cur {
            st.history.push(cur);
        }
    }
    st.effect = fx;
    st.next = st.pr.nodes[ni].id.clone();
    Ok(0)
}

fn do_back(l: L, p: &Play) -> Result<c_int, String> {
    let fx = if l.is_nil(1) {
        "fade".to_string()
    } else {
        arg_str(l, 1)?
    };
    let mut st = p.st.borrow_mut();
    // уже идёт переход (двойное нажатие): второй «назад» не должен уводить ещё на шаг
    if !st.next.is_empty() {
        return Ok(0);
    }
    while let Some(h) = st.history.pop() {
        if h != st.cur {
            st.effect = fx;
            st.next = h;
            break;
        }
    }
    Ok(0)
}

fn do_orient(l: L, p: &Play) -> Result<c_int, String> {
    p.st.borrow_mut().pr.orientation = Orientation::parse(&arg_str(l, 1)?);
    Ok(0)
}

fn do_pp(l: L, _p: &Play) -> Result<c_int, String> {
    l.push_str(&preprocess(&arg_str(l, 1)?));
    Ok(1)
}

fn do_log(l: L, _p: &Play) -> Result<c_int, String> {
    crate::core::log::log(&arg_str(l, 1)?);
    Ok(0)
}

fn abs_path(p: &Play, l: L, i: c_int) -> Result<String, String> {
    let raw = arg_str(l, i)?;
    let rel = res::rel(&raw);
    if !rel.is_empty() && !res::safe(&rel) {
        return Err(format!("недопустимый путь: {raw}"));
    }
    let dir = p.st.borrow().pr.dir.clone();
    Ok(if rel.is_empty() {
        dir
    } else {
        format!("{dir}/{rel}")
    })
}

fn res_exists(l: L, p: &Play) -> Result<c_int, String> {
    l.push_bool(std::path::Path::new(&abs_path(p, l, 1)?).exists());
    Ok(1)
}
fn res_read(l: L, p: &Play) -> Result<c_int, String> {
    match std::fs::read(abs_path(p, l, 1)?) {
        Ok(d) => l.push_bytes(&crate::core::crypt::decrypt_if_needed(&d)),
        Err(_) => l.push_nil(),
    }
    Ok(1)
}
fn res_write(l: L, p: &Play) -> Result<c_int, String> {
    let path = abs_path(p, l, 1)?;
    let data = l.to_str(2).ok_or("аргумент 2: ожидалась строка")?;
    if let Some(dir) = std::path::Path::new(&path).parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    l.push_bool(std::fs::write(path, data).is_ok());
    Ok(1)
}
fn res_list(l: L, p: &Play) -> Result<c_int, String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(abs_path(p, l, 1)?) {
        for it in rd.flatten() {
            let nm = it.file_name().to_string_lossy().to_string();
            if nm.ends_with(".rgba") && nm.len() > 5 {
                continue;
            }
            let dir = it.path().is_dir();
            names.push(if dir { format!("{nm}/") } else { nm });
        }
    }
    names.sort();
    l.new_table();
    for (i, n) in names.iter().enumerate() {
        l.push_str(n);
        l.raw_seti(-2, i as i64 + 1);
    }
    Ok(1)
}

fn elem_overlaps(n: &Node, a: usize, b: usize) -> bool {
    let (ax, ay) = n.world_pos(a);
    let (bx, by) = n.world_pos(b);
    let (ea, eb) = (&n.elems[a], &n.elems[b]);
    if ea.ty == ElemType::Circle && eb.ty == ElemType::Circle {
        let ra = ea.w.min(ea.h) * 0.5;
        let rb = eb.w.min(eb.h) * 0.5;
        let dx = (ax + ea.w * 0.5) - (bx + eb.w * 0.5);
        let dy = (ay + ea.h * 0.5) - (by + eb.h * 0.5);
        return dx * dx + dy * dy < (ra + rb) * (ra + rb);
    }
    ax < bx + eb.w && ax + ea.w > bx && ay < by + eb.h && ay + ea.h > by
}

fn do_move_slide(l: L, p: &Play) -> Result<c_int, String> {
    let (ni, Some(ei)) = decode_h(l.to_int(1)) else {
        l.push_bool(false);
        return Ok(1);
    };
    let dx = arg_num(l, 2)?;
    let dy = arg_num(l, 3)?;
    let mut st = p.st.borrow_mut();
    let Some(n) = st.pr.nodes.get_mut(ni) else {
        l.push_bool(false);
        return Ok(1);
    };
    if ei >= n.elems.len() {
        l.push_bool(false);
        return Ok(1);
    }
    let hit = move_elem_slide(n, ei, dx, dy);
    l.push_bool(hit);
    Ok(1)
}

fn move_elem_slide(n: &mut crate::scene::Node, ei: usize, dx: f32, dy: f32) -> bool {
    if ei >= n.elems.len() {
        return false;
    }
    if dx.abs() > 0.0001 {
        n.elems[ei].on_wall = false;
    }
    if dy.abs() > 0.0001 {
        n.elems[ei].on_floor = false;
        n.elems[ei].on_ceiling = false;
    }
    let step_max = (n.elems[ei].w.min(n.elems[ei].h) * 0.45).max(4.0);
    let steps = ((dx.abs().max(dy.abs()) / step_max).ceil() as usize).clamp(1, 16);
    let sdx = dx / steps as f32;
    let sdy = dy / steps as f32;
    let mut hit = false;
    for _ in 0..steps {
        if sdx != 0.0 {
            n.elems[ei].x += sdx;
            for j in 0..n.elems.len() {
                if j == ei || !n.elems[j].solid || !n.is_visible(j, true) {
                    continue;
                }
                if elem_overlaps(n, ei, j) {
                    hit = true;
                    n.elems[ei].on_wall = true;
                    let (ax, _) = n.world_pos(ei);
                    let (bx, _) = n.world_pos(j);
                    let aw = n.elems[ei].w;
                    let bw = n.elems[j].w;
                    if sdx > 0.0 {
                        n.elems[ei].x -= (ax + aw) - bx;
                    } else {
                        n.elems[ei].x += (bx + bw) - ax;
                    }
                }
            }
        }
        if sdy != 0.0 {
            n.elems[ei].y += sdy;
            for j in 0..n.elems.len() {
                if j == ei || !n.elems[j].solid || !n.is_visible(j, true) {
                    continue;
                }
                if elem_overlaps(n, ei, j) {
                    hit = true;
                    if sdy > 0.0 {
                        n.elems[ei].on_floor = true;
                    } else {
                        n.elems[ei].on_ceiling = true;
                    }
                    let (_, ay) = n.world_pos(ei);
                    let (_, by) = n.world_pos(j);
                    let ah = n.elems[ei].h;
                    let bh = n.elems[j].h;
                    if sdy > 0.0 {
                        n.elems[ei].y -= (ay + ah) - by;
                    } else {
                        n.elems[ei].y += (by + bh) - ay;
                    }
                }
            }
        }
    }
    hit
}

fn do_collides(l: L, p: &Play) -> Result<c_int, String> {
    let (ni1, Some(e1)) = decode_h(l.to_int(1)) else {
        l.push_bool(false);
        return Ok(1);
    };
    let (ni2, Some(e2)) = decode_h(l.to_int(2)) else {
        l.push_bool(false);
        return Ok(1);
    };
    if ni1 != ni2 || e1 == e2 {
        l.push_bool(false);
        return Ok(1);
    }
    let st = p.st.borrow();
    let res = st.pr.nodes.get(ni1).map_or(false, |n| {
        e1 < n.elems.len()
            && e2 < n.elems.len()
            && n.is_visible(e1, true)
            && n.is_visible(e2, true)
            && elem_overlaps(n, e1, e2)
    });
    l.push_bool(res);
    Ok(1)
}

fn do_collides_grp(l: L, p: &Play) -> Result<c_int, String> {
    let (ni, Some(ei)) = decode_h(l.to_int(1)) else {
        l.push_nil();
        return Ok(1);
    };
    let grp = key_str(l, 2)?;
    let st = p.st.borrow();
    if let Some(n) = st.pr.nodes.get(ni) {
        if ei < n.elems.len() && n.is_visible(ei, true) {
            for j in 0..n.elems.len() {
                if j == ei || n.elems[j].group != grp || !n.is_visible(j, true) {
                    continue;
                }
                if elem_overlaps(n, ei, j) {
                    let h = ((ni as i64) << 20) | ((j as i64) & 0xFFFFF);
                    l.push_int(h);
                    l.push_str(&State::canon(n, Some(&n.elems[j])));
                    return Ok(2);
                }
            }
        }
    }
    l.push_nil();
    Ok(1)
}

fn do_spawn_el(l: L, p: &Play) -> Result<c_int, String> {
    let (ni, Some(ei)) = decode_h(l.to_int(1)) else {
        l.push_nil();
        return Ok(1);
    };
    let x = arg_num(l, 2)?;
    let y = arg_num(l, 3)?;
    if p.st.borrow().spawn_depth > 0 {
        l.push_nil();
        return Ok(1);
    }
    let (new_h, full, inline, script_path, name) = {
        let mut st = p.st.borrow_mut();
        let Some(n) = st.pr.nodes.get_mut(ni) else {
            l.push_nil();
            return Ok(1);
        };
        let Some(tpl) = n.elems.get(ei).cloned() else {
            l.push_nil();
            return Ok(1);
        };
        let new_idx = n.elems.len();
        let tpl_id = tpl.id.clone();
        let suffix = format!("_sp{new_idx}");
        let mut el = tpl;
        el.id = format!("{tpl_id}{suffix}");
        el.x = x;
        el.y = y;
        el.visible = true;
        let full = State::canon(n, Some(&el));
        let inline = if !el.blocks.is_empty() {
            crate::scene::blocks::compile(&el.blocks)
        } else {
            String::new()
        };
        let script = el.script.clone();
        let name = el.id.clone();
        let mut queue = vec![tpl_id.clone()];
        let mut id_map: HashMap<String, String> = HashMap::new();
        id_map.insert(tpl_id, el.id.clone());
        let mut children = Vec::new();
        let mut qi = 0;
        while qi < queue.len() {
            let pid = queue[qi].clone();
            qi += 1;
            let mapped_pid = id_map.get(&pid).cloned().unwrap_or_default();
            for existing in &n.elems {
                if existing.parent == pid && !id_map.contains_key(&existing.id) {
                    let mut ch = existing.clone();
                    let new_cid = format!("{}{suffix}", ch.id);
                    id_map.insert(ch.id.clone(), new_cid.clone());
                    queue.push(ch.id);
                    ch.id = new_cid;
                    ch.parent = mapped_pid.clone();
                    children.push(ch);
                }
            }
        }
        n.elems.push(el);
        for ch in children {
            n.elems.push(ch);
        }
        let h = ((ni as i64) << 20) | ((new_idx as i64) & 0xFFFFF);
        (h, full, inline, script, name)
    };
    let code = if !inline.is_empty() {
        inline
    } else if !script_path.is_empty() {
        p.file(&script_path)
    } else {
        String::new()
    };
    if !code.is_empty() {
        p.st.borrow_mut().spawn_depth += 1;
        l.get_global("_run");
        l.push_str(&code);
        l.push_str(&format!("={name}"));
        l.push_str(&full);
        p.check(l.pcall_guarded(3, 0, SCRIPT_LIMIT));
        let mut st = p.st.borrow_mut();
        st.spawn_depth = st.spawn_depth.saturating_sub(1);
    }
    l.push_int(new_h);
    l.push_str(&full);
    Ok(2)
}

fn do_create_el(l: L, p: &Play) -> Result<c_int, String> {
    let kind_str = arg_str(l, 1)?;
    let ty = ElemType::parse(&kind_str);
    let x = if l.is_nil(2) { 100.0 } else { arg_num(l, 2)? };
    let y = if l.is_nil(3) { 100.0 } else { arg_num(l, 3)? };
    let (def_w, def_h) = match ty {
        ElemType::Circle => (80.0, 80.0),
        ElemType::Bar => (160.0, 22.0),
        ElemType::Joystick => (120.0, 120.0),
        _ => (120.0, 60.0),
    };
    let w = if l.is_nil(4) {
        def_w
    } else {
        arg_num(l, 4)?.max(1.0)
    };
    let h = if l.is_nil(5) {
        def_h
    } else {
        arg_num(l, 5)?.max(1.0)
    };
    let extra = if l.is_nil(6) {
        None
    } else {
        Some(arg_str(l, 6)?)
    };
    let mut st = p.st.borrow_mut();
    let Some(ni) = st.by_path(&st.cur) else {
        l.push_nil();
        return Ok(1);
    };
    let n = &mut st.pr.nodes[ni];
    let new_idx = n.elems.len();
    let mut el = Element {
        ty,
        id: n.new_elem_id(ty.name()),
        x,
        y,
        w,
        h,
        ..Default::default()
    };
    if ty == ElemType::Text && extra.is_none() {
        el.text = "Текст".into();
        el.color = Color::WHITE;
    } else if ty == ElemType::Button && extra.is_none() {
        el.text = "Кнопка".into();
        el.press = 0.92;
    } else if ty == ElemType::Joystick {
        el.fixed = true;
    }
    if let Some(ex) = extra {
        let t = ex.trim();
        if t.starts_with('#') {
            el.color = Color::parse(t, el.color);
        } else if !t.is_empty() {
            el.text = ex;
        }
    }
    let full = State::canon(n, Some(&el));
    n.elems.push(el);
    let handle = ((ni as i64) << 20) | ((new_idx as i64) & 0xFFFFF);
    l.push_int(handle);
    l.push_str(&full);
    Ok(2)
}

fn do_destroy(l: L, p: &Play) -> Result<c_int, String> {
    let (ni, Some(ei)) = decode_h(l.to_int(1)) else {
        return Ok(0);
    };
    let mut st = p.st.borrow_mut();
    if let Some(n) = st.pr.nodes.get_mut(ni) {
        if let Some(e) = n.elems.get_mut(ei) {
            e.visible = false;
            e.solid = false;
            e.group.clear();
        }
    }
    Ok(0)
}

fn do_group(l: L, p: &Play) -> Result<c_int, String> {
    let grp = key_str(l, 1)?;
    let st = p.st.borrow();
    l.new_table();
    let mut out_idx = 1i64;
    if let Some(ni) = st.by_path(&st.cur) {
        let n = &st.pr.nodes[ni];
        for (i, e) in n.elems.iter().enumerate() {
            if e.group == grp && n.is_visible(i, true) {
                let h = ((ni as i64) << 20) | ((i as i64) & 0xFFFFF);
                l.push_int(h);
                l.raw_seti(-2, out_idx);
                l.push_str(&State::canon(n, Some(e)));
                l.raw_seti(-2, out_idx + 1);
                out_idx += 2;
            }
        }
    }
    Ok(1)
}

fn do_cam_get(l: L, p: &Play) -> Result<c_int, String> {
    let key = key_str(l, 1)?;
    let st = p.st.borrow();
    match key {
        "x" => {
            l.push_num(st.cam_x as f64);
            Ok(1)
        }
        "y" => {
            l.push_num(st.cam_y as f64);
            Ok(1)
        }
        "zoom" => {
            l.push_num(st.cam_zoom as f64);
            Ok(1)
        }
        "smooth" => {
            l.push_num(st.cam_smooth as f64);
            Ok(1)
        }
        "target" => {
            if let Some((ni, ei)) = st.cam_target {
                if let Some(n) = st.pr.nodes.get(ni) {
                    if let Some(e) = n.elems.get(ei) {
                        l.push_int(((ni as i64) << 20) | ((ei as i64) & 0xFFFFF));
                        l.push_str(&State::canon(n, Some(e)));
                        return Ok(2);
                    }
                }
            }
            l.push_nil();
            Ok(1)
        }
        _ => {
            l.push_nil();
            Ok(1)
        }
    }
}

fn do_cam_set(l: L, p: &Play) -> Result<c_int, String> {
    let key = key_str(l, 1)?;
    let mut st = p.st.borrow_mut();
    match key {
        "x" => {
            st.cam_x = arg_num(l, 2)?;
            st.cam_auto = false;
        }
        "y" => {
            st.cam_y = arg_num(l, 2)?;
            st.cam_auto = false;
        }
        "zoom" => st.cam_zoom = arg_num(l, 2)?.clamp(0.1, 10.0),
        "smooth" => st.cam_smooth = arg_num(l, 2)?.clamp(0.1, 60.0),
        "target" => {
            if l.is_nil(2) {
                st.cam_target = None;
            } else {
                let (ni, ei) = decode_h(l.to_int(2));
                st.cam_target = ei.map(|e| (ni, e));
                st.cam_auto = false;
            }
        }
        _ => {}
    }
    Ok(0)
}

fn trigger_sound_elem(st: &mut State, ni: usize, ei: usize, cmd: &str) {
    let Some(n) = st.pr.nodes.get(ni) else { return };
    let Some(e) = n.elems.get(ei) else { return };
    if e.ty != ElemType::Sound || e.text.is_empty() {
        return;
    }
    let rel = st.pr.sound_rel(&e.text);
    if rel.is_empty() || !res::safe(&rel) {
        return;
    }
    let full = format!("{}/{}", st.pr.dir, rel);
    let vol = e.value.clamp(0.0, 1.0);
    let is_global = e.global || e.fixed;
    if cmd == "stop" {
        if is_global {
            st.pending_music.push(("stop".into(), String::new(), 0.0));
        }
    } else if is_global {
        st.pending_music.push(("play".into(), full, vol));
    } else {
        st.pending_sounds.push(full);
    }
}

fn do_sound_el(l: L, p: &Play) -> Result<c_int, String> {
    let h = l.to_int(1) as usize;
    let ni = h >> 20;
    let ei = h & 0xFFFFF;
    let cmd = arg_str(l, 2)?;
    let mut st = p.st.borrow_mut();
    trigger_sound_elem(&mut st, ni, ei, &cmd);
    Ok(0)
}

fn do_sound(l: L, p: &Play) -> Result<c_int, String> {
    let raw = arg_str(l, 1)?;
    let mut st = p.st.borrow_mut();
    let rel = st.pr.sound_rel(&raw);
    if !rel.is_empty() && res::safe(&rel) {
        let full = format!("{}/{}", st.pr.dir, rel);
        st.pending_sounds.push(full);
    }
    Ok(0)
}

fn do_music(l: L, p: &Play) -> Result<c_int, String> {
    let cmd = arg_str(l, 1)?;
    let raw = if l.is_nil(2) {
        String::new()
    } else {
        arg_str(l, 2)?
    };
    let vol = if l.is_nil(3) {
        1.0
    } else {
        arg_num(l, 3)?.clamp(0.0, 1.0)
    };
    let mut st = p.st.borrow_mut();
    let arg = if cmd == "play" {
        let rel = st.pr.sound_rel(&raw);
        if rel.is_empty() || !res::safe(&rel) {
            return Ok(0);
        }
        format!("{}/{}", st.pr.dir, rel)
    } else {
        String::new()
    };
    st.pending_music.push((cmd, arg, vol));
    Ok(0)
}

fn next_rand(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0x9e37_79b9;
    }
    let mut x = *rng;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *rng = x;
    (x & 0xFFFF) as f32 / 65535.0
}

fn do_cam_shake(l: L, p: &Play) -> Result<c_int, String> {
    let power = arg_num(l, 1)?.clamp(0.0, 100.0);
    let time = arg_num(l, 2)?.clamp(0.01, 10.0);
    let mut st = p.st.borrow_mut();
    st.cam_shake_power = st.cam_shake_power.max(power);
    st.cam_shake_time = st.cam_shake_time.max(time);
    Ok(0)
}

fn do_particles(l: L, p: &Play) -> Result<c_int, String> {
    let x = arg_num(l, 1)?;
    let y = arg_num(l, 2)?;
    let col = if l.is_nil(3) {
        Color::rgb(0xffcc33)
    } else {
        Color::parse(&arg_str(l, 3)?, Color::rgb(0xffcc33))
    };
    let count = if l.is_nil(4) {
        12
    } else {
        l.to_int(4).clamp(1, 80) as usize
    };
    let mut st = p.st.borrow_mut();
    for _ in 0..count {
        if st.particles.len() >= 512 {
            st.particles.remove(0);
        }
        let ang = next_rand(&mut st.rng) * std::f32::consts::TAU;
        let spd = 60.0 + next_rand(&mut st.rng) * 180.0;
        let life = 0.25 + next_rand(&mut st.rng) * 0.35;
        let size = 4.0 + next_rand(&mut st.rng) * 6.0;
        st.particles.push(Particle {
            x,
            y,
            vx: ang.cos() * spd,
            vy: ang.sin() * spd,
            gravity: 0.0,
            drag: 4.0,
            size,
            end_size: 0.0,
            life,
            max_life: life,
            color: col,
            shape: 0,
        });
    }
    Ok(0)
}

fn do_particles_ex(l: L, p: &Play) -> Result<c_int, String> {
    if l.ty(1) != LUA_TTABLE {
        return Ok(0);
    }
    l.push_value(1);
    let x = l.field_num("x").unwrap_or(0.0) as f32;
    let y = l.field_num("y").unwrap_or(0.0) as f32;
    let col = l
        .field_str("color")
        .map(|s| Color::parse(&s, Color::rgb(0xffcc33)))
        .unwrap_or(Color::rgb(0xffcc33));
    let count = (l.field_num("count").unwrap_or(16.0) as i32).clamp(1, 120) as usize;
    let speed = l.field_num("speed").unwrap_or(140.0) as f32;
    let smin = l
        .field_num("speed_min")
        .map(|v| v as f32)
        .unwrap_or(speed * 0.5);
    let smax = l
        .field_num("speed_max")
        .map(|v| v as f32)
        .unwrap_or(speed * 1.3);
    let angle = l
        .field_num("angle")
        .map(|v| v as f32)
        .or_else(|| l.field_num("angle_deg").map(|d| (d as f32).to_radians()))
        .unwrap_or(0.0);
    let spread = l
        .field_num("spread")
        .map(|v| v as f32)
        .unwrap_or(std::f32::consts::TAU);
    let gravity = l.field_num("gravity").unwrap_or(0.0) as f32;
    let drag = l.field_num("drag").unwrap_or(3.0).max(0.0) as f32;
    let size = (l.field_num("size").unwrap_or(6.0) as f32).clamp(1.0, 64.0);
    let end_size = (l.field_num("end_size").unwrap_or(0.0) as f32).clamp(0.0, 64.0);
    let life_base = (l.field_num("life").unwrap_or(0.5) as f32).clamp(0.05, 10.0);
    let shape = match l.field_str("shape").as_deref() {
        Some("square") => 1,
        Some("ring") => 2,
        _ => 0,
    };
    l.pop(1);

    let mut st = p.st.borrow_mut();
    for _ in 0..count {
        if st.particles.len() >= 512 {
            st.particles.remove(0);
        }
        let ang = angle + (next_rand(&mut st.rng) - 0.5) * spread;
        let spd = smin + next_rand(&mut st.rng) * (smax - smin).max(0.0);
        let life = life_base * (0.75 + next_rand(&mut st.rng) * 0.5);
        st.particles.push(Particle {
            x,
            y,
            vx: ang.cos() * spd,
            vy: ang.sin() * spd,
            gravity,
            drag,
            size,
            end_size,
            life,
            max_life: life,
            color: col,
            shape,
        });
    }
    Ok(0)
}

cb!(cb_norm => do_norm);
cb!(cb_get => do_get);
cb!(cb_set => do_set);
cb!(cb_get_h => do_get_h);
cb!(cb_set_h => do_set_h);
cb!(cb_go => do_go);
cb!(cb_back => do_back);
cb!(cb_orient => do_orient);
cb!(cb_pp => do_pp);
cb!(cb_log => do_log);
cb!(cb_res_exists => res_exists);
cb!(cb_res_read => res_read);
cb!(cb_res_write => res_write);
cb!(cb_res_list => res_list);
cb!(cb_move_slide => do_move_slide);
cb!(cb_collides => do_collides);
cb!(cb_collides_grp => do_collides_grp);
cb!(cb_create_el => do_create_el);
cb!(cb_spawn_el => do_spawn_el);
cb!(cb_destroy => do_destroy);
cb!(cb_group => do_group);
cb!(cb_cam_get => do_cam_get);
cb!(cb_cam_set => do_cam_set);
cb!(cb_sound => do_sound);
cb!(cb_sound_el => do_sound_el);
cb!(cb_music => do_music);
cb!(cb_cam_shake => do_cam_shake);
cb!(cb_particles => do_particles);
cb!(cb_particles_ex => do_particles_ex);
cb!(cb_preload => do_preload);
cb!(cb_images => do_images);

/// Картинки всех нод проекта, файлы которых существуют.
fn do_images(l: L, p: &Play) -> Result<c_int, String> {
    let st = p.st.borrow();
    let mut rels: Vec<String> = st
        .pr
        .nodes
        .iter()
        .flat_map(|n| n.elems.iter())
        .filter(|e| e.ty == ElemType::Image)
        .map(|e| st.pr.img_rel(&e.text))
        .filter(|r| res::safe(r) && img_file_exists(&st.pr.dir, r))
        .collect();
    rels.sort();
    rels.dedup();
    l.new_table();
    for (i, r) in rels.iter().enumerate() {
        l.push_str(&res::res_path(r));
        l.raw_seti(-2, i as i64 + 1);
    }
    Ok(1)
}

/// preload("res/images/hero2.png"): прочитать картинку заранее, чтобы смена текстуры не давала подвисания.
fn do_preload(l: L, p: &Play) -> Result<c_int, String> {
    let raw = arg_str(l, 1)?;
    let mut st = p.st.borrow_mut();
    let rel = st.pr.img_rel(&raw);
    if !res::safe(&rel) || !img_file_exists(&st.pr.dir, &rel) {
        return Err(format!("нет картинки: {}", res::res_path(&rel)));
    }
    st.preload.push(rel);
    Ok(0)
}

/// Положить значения глобальных переменных проекта в `_G`.
pub fn apply_vars(l: L, vars: &[Var]) {
    for v in vars {
        match &v.value {
            VarValue::Int(i) => l.push_int(*i),
            VarValue::Float(f) => l.push_num(*f),
            VarValue::Bool(b) => l.push_bool(*b),
            VarValue::Str(s) => l.push_str(s),
        }
        l.set_global(&v.name);
    }
}

pub fn apply_node_vars(l: L, vars: &[Var]) {
    l.get_global("_node_vars");
    if l.ty(-1) == LUA_TTABLE {
        for v in vars {
            match &v.value {
                VarValue::Int(i) => l.push_int(*i),
                VarValue::Float(f) => l.push_num(*f),
                VarValue::Bool(b) => l.push_bool(*b),
                VarValue::Str(s) => l.push_str(s),
            }
            l.set_field(-2, &v.name);
        }
    }
    l.pop(1);
}

cb!(cb_http_req => do_http_req);
cb!(cb_open_url => do_open_url);

fn do_open_url(l: L, _p: &Play) -> Result<c_int, String> {
    let url = arg_str(l, 1)?;
    #[cfg(target_os = "android")]
    crate::platform::android::push_open_url(&url);
    #[cfg(not(target_os = "android"))]
    let _ = url;
    Ok(0)
}

fn do_http_req(l: L, p: &Play) -> Result<c_int, String> {
    let method = arg_str(l, 1)?;
    let url = arg_str(l, 2)?;
    let body = if l.is_nil(3) {
        String::new()
    } else {
        arg_str(l, 3)?
    };
    let ctype = if l.is_nil(4) {
        "application/json; charset=utf-8".to_string()
    } else {
        arg_str(l, 4)?
    };
    let id = {
        let mut st = p.st.borrow_mut();
        st.http_seq = st.http_seq.wrapping_add(1).max(1);
        st.http_seq
    };
    #[cfg(target_os = "android")]
    crate::platform::android::push_http_request(id, &method, &ctype, &url, &body);
    #[cfg(not(target_os = "android"))]
    {
        let _ = (method, url, body, ctype);
    }
    l.push_int(id as i64);
    Ok(1)
}

impl Default for Play {
    fn default() -> Self {
        Play {
            st: RefCell::new(State {
                anim: 1.0,
                ..Default::default()
            }),
            lua: RefCell::new(None),
            interp: RefCell::new(Interp::default()),
        }
    }
}

impl Play {
    pub fn new() -> Box<Play> {
        Box::default()
    }
    pub fn st(&self) -> Ref<'_, State> {
        self.st.borrow()
    }
    fn l(&self) -> Option<L> {
        self.lua.borrow().as_ref().map(|x| x.l)
    }
    pub fn running(&self) -> bool {
        self.lua.borrow().is_some()
    }
    fn check(&self, r: Result<(), String>) {
        if let Err(e) = r {
            crate::core::log::log_err(&e);
            self.st.borrow_mut().error = e;
        }
    }
    pub fn error(&self) -> String {
        self.st.borrow().error.clone()
    }
    pub fn orientation(&self) -> Orientation {
        let st = self.st.borrow();
        st.cur_node()
            .and_then(|n| n.orient)
            .unwrap_or(st.pr.orientation)
    }

    /// Текст элемента с подставленными `{переменными}`.
    pub fn text(&self, s: &str) -> String {
        match self.l() {
            Some(l) if super::interp::has_braces(s) => self.interp.borrow_mut().render(l, s),
            _ => s.to_string(),
        }
    }

    pub fn start(&self, p: &Project, id: &str) {
        self.stop();
        *self.st.borrow_mut() = State {
            pr: p.clone(),
            orig: p.nodes.clone(),
            next: id.to_string(),
            effect: "none".into(),
            anim: 1.0,
            cam_zoom: 1.0,
            cam_auto: true,
            cam_smooth: 8.0,
            ..Default::default()
        };
        self.interp.borrow_mut().forget();
        crate::script::plugins::prepare(&p.dir);
        let lua = Lua::new();
        let l = lua.l;
        let ud = self as *const Play as *mut c_void;
        // SAFETY: `ud` указывает на `self`, который живёт дольше Lua-состояния (оно хранится внутри `Play`).
        unsafe {
            l.register_with("_get", cb_get, ud);
            l.register_with("_set", cb_set, ud);
            l.register_with("_get_h", cb_get_h, ud);
            l.register_with("_set_h", cb_set_h, ud);
            l.register_with("go", cb_go, ud);
            l.register_with("back", cb_back, ud);
            l.register_with("_orient", cb_orient, ud);
            l.register_with("_norm", cb_norm, ud);
            l.register_with("_pp", cb_pp, ud);
            l.register_with("_log", cb_log, ud);
            l.register_with("_move_slide", cb_move_slide, ud);
            l.register_with("_collides", cb_collides, ud);
            l.register_with("_collides_grp", cb_collides_grp, ud);
            l.register_with("_create_el", cb_create_el, ud);
            l.register_with("_spawn_el", cb_spawn_el, ud);
            l.register_with("_destroy", cb_destroy, ud);
            l.register_with("_group", cb_group, ud);
            l.register_with("_cam_get", cb_cam_get, ud);
            l.register_with("_cam_set", cb_cam_set, ud);
            l.register_with("_sound", cb_sound, ud);
            l.register_with("_sound_el", cb_sound_el, ud);
            l.register_with("_music", cb_music, ud);
            l.register_with("_cam_shake", cb_cam_shake, ud);
            l.register_with("_particles", cb_particles, ud);
            l.register_with("_particles_ex", cb_particles_ex, ud);
            l.register_with("_preload", cb_preload, ud);
            l.register_with("_images", cb_images, ud);
            l.register_with("_http_req", cb_http_req, ud);
            l.register_with("open_url", cb_open_url, ud);
            l.new_table();
            for (name, f) in [
                ("exists", cb_res_exists as lua_CFunction),
                ("read", cb_res_read),
                ("write", cb_res_write),
                ("list", cb_res_list),
            ] {
                l.push_fn_with(f, ud);
                l.set_field(-2, name);
            }
            l.set_global("res");
        }
        let r = l.do_string(PRELUDE, "prelude");
        let plugins = l.do_string(include_str!("plugins.lua"), "plugins");
        apply_vars(l, &p.vars);
        *self.lua.borrow_mut() = Some(lua);
        self.check(r);
        self.check(plugins);
        self.init_global_nodes();
        self.enter();
    }

    pub fn stop(&self) {
        let old = self.lua.borrow_mut().take();
        drop(old);
        self.interp.borrow_mut().forget();
    }

    fn file(&self, path: &str) -> String {
        let dir = self.st.borrow().pr.dir.clone();
        match std::fs::read(format!("{dir}/{}", res::rel(path))) {
            Ok(raw) => {
                String::from_utf8_lossy(&crate::core::crypt::decrypt_if_needed(&raw)).into_owned()
            }
            Err(_) => String::new(),
        }
    }

    fn init_global_nodes(&self) {
        let Some(l) = self.l() else { return };
        let mut jobs: Vec<(&'static str, String, String, String, String)> = Vec::new();
        let mut mark_paths: Vec<String> = Vec::new();
        {
            let mut st = self.st.borrow_mut();
            let all_nodes = st.orig.clone();
            let cur_id = st.next.clone();
            for ni in 0..st.pr.nodes.len() {
                if st.pr.nodes[ni].id == cur_id {
                    continue;
                }
                if st.pr.nodes[ni].global {
                    let expanded = all_nodes[ni].expand_instances(&all_nodes, 0);
                    st.pr.nodes[ni].elems = expanded.elems.clone();
                    let n = st.pr.nodes[ni].clone();
                    mark_paths.push(State::canon(&n, None));
                    if !n.blocks.is_empty() {
                        let code = crate::scene::blocks::compile(&n.blocks);
                        jobs.push((
                            "_node",
                            String::new(),
                            code,
                            format!("{}.blocks", n.name),
                            String::new(),
                        ));
                    }
                    if !n.script.is_empty() {
                        jobs.push((
                            "_node",
                            n.script.clone(),
                            String::new(),
                            res::res_path(&res::rel(&n.script)),
                            String::new(),
                        ));
                    }
                    for (ei, e) in n.elems.iter().enumerate() {
                        let full = State::canon(&n, Some(e));
                        mark_paths.push(full.clone());
                        if e.ty == ElemType::Sound && e.solid {
                            trigger_sound_elem(&mut st, ni, ei, "play");
                        }
                        if !e.blocks.is_empty() {
                            let code = crate::scene::blocks::compile(&e.blocks);
                            jobs.push((
                                "_run",
                                String::new(),
                                code,
                                format!("{}.blocks", e.id),
                                full.clone(),
                            ));
                        }
                        if !e.script.is_empty() {
                            jobs.push((
                                "_run",
                                e.script.clone(),
                                String::new(),
                                res::res_path(&res::rel(&e.script)),
                                full,
                            ));
                        }
                    }
                } else if st.pr.nodes[ni].elems.iter().any(|e| e.global) {
                    let expanded = all_nodes[ni].expand_instances(&all_nodes, 0);
                    st.pr.nodes[ni].elems = expanded.elems.clone();
                    let n = st.pr.nodes[ni].clone();
                    for (ei, e) in n.elems.iter().enumerate() {
                        if !e.global || e.ty == ElemType::Sound {
                            continue;
                        }
                        let full = State::canon(&n, Some(e));
                        mark_paths.push(full.clone());
                        st.init_global_elems.insert(full.clone());
                        if e.ty == ElemType::Sound && e.solid {
                            trigger_sound_elem(&mut st, ni, ei, "play");
                        }
                        if !e.blocks.is_empty() {
                            let code = crate::scene::blocks::compile(&e.blocks);
                            jobs.push((
                                "_run",
                                String::new(),
                                code,
                                format!("{}.blocks", e.id),
                                full.clone(),
                            ));
                        }
                        if !e.script.is_empty() {
                            jobs.push((
                                "_run",
                                e.script.clone(),
                                String::new(),
                                res::res_path(&res::rel(&e.script)),
                                full,
                            ));
                        }
                    }
                }
            }
        }
        for p in mark_paths {
            l.get_global("_mark_global");
            l.push_str(&p);
            self.check(l.pcall_guarded(1, 0, SCRIPT_LIMIT));
        }
        for (func, script, inline, name, full) in jobs {
            let code = if inline.is_empty() {
                self.file(&script)
            } else {
                inline
            };
            l.get_global(func);
            l.push_str(&code);
            l.push_str(&format!("={name}"));
            let mut n = 2;
            if func == "_run" {
                l.push_str(&full);
                n = 3;
            }
            self.check(l.pcall_guarded(n, 0, SCRIPT_LIMIT));
        }
    }

    fn enter(&self) {
        for _ in 0..8 {
            let Some(l) = self.l() else { return };
            // (функция, скрипт-путь, инлайн-код, имя для сообщений, полный путь)
            let mut jobs: Vec<(&'static str, String, String, String, String)> = Vec::new();
            let mut inst_jobs: Vec<crate::scene::model::InstScript> = Vec::new();
            let mut mark_paths: Vec<String> = Vec::new();
            {
                let mut st = self.st.borrow_mut();
                if st.next.is_empty() {
                    return;
                }
                if st.effect != "none" {
                    if let Some(old) = st.cur_node().cloned() {
                        st.prev = old;
                        st.anim = 0.0;
                        st.fresh = true;
                    }
                }
                st.cur = std::mem::take(&mut st.next);
                st.pv.clear();
                st.held.clear();
                st.joy.clear();
                st.touch_down.clear();
                st.touch_last.clear();
                st.touch_pressed.clear();
                st.custom_props.clear();
                st.cam_target = None;
                st.cam_auto = true;
                st.cam_x = st.view_w * 0.5;
                st.cam_y = st.view_h * 0.5;
                st.cam_zoom = 1.0;
                st.particles.clear();
                st.cam_shake_time = 0.0;
                st.cam_shake_x = 0.0;
                st.cam_shake_y = 0.0;
                if let Some(ni) = st.by_path(&st.cur.clone()) {
                    // Сцена каждый раз собирается из исходной ноды: иначе при возврате («назад») экземпляры
                    // разворачиваются повторно и элементы/скрипты/звуки дублируются.
                    let orig = std::mem::take(&mut st.orig);
                    orig[ni].collect_instance_scripts(&orig, 0, "", &mut inst_jobs);
                    let mut fresh_elems = orig[ni].expand_instances(&orig, 0).elems;
                    st.orig = orig;
                    // глобальные элементы, уже запущенные раньше, сохраняют своё живое состояние
                    let old_elems = std::mem::take(&mut st.pr.nodes[ni].elems);
                    for oe in old_elems {
                        if oe.global
                            && st
                                .init_global_elems
                                .contains(&State::canon(&st.pr.nodes[ni], Some(&oe)))
                        {
                            if let Some(slot) = fresh_elems.iter_mut().find(|x| x.id == oe.id) {
                                *slot = oe;
                            }
                        }
                    }
                    st.pr.nodes[ni].elems = fresh_elems;
                    let n = st.pr.nodes[ni].clone();
                    if !n.blocks.is_empty() {
                        let code = crate::scene::blocks::compile(&n.blocks);
                        jobs.push((
                            "_node",
                            String::new(),
                            code,
                            format!("{}.blocks", n.name),
                            String::new(),
                        ));
                    }
                    if !n.script.is_empty() {
                        jobs.push((
                            "_node",
                            n.script.clone(),
                            String::new(),
                            res::res_path(&res::rel(&n.script)),
                            String::new(),
                        ));
                    }
                    for (ei, e) in n.elems.iter().enumerate() {
                        let full = State::canon(&n, Some(e));
                        if e.global {
                            mark_paths.push(full.clone());
                            if !st.init_global_elems.insert(full.clone()) {
                                continue;
                            }
                        }
                        if e.ty == ElemType::Sound && e.solid {
                            trigger_sound_elem(&mut st, ni, ei, "play");
                        }
                        if !e.blocks.is_empty() {
                            let code = crate::scene::blocks::compile(&e.blocks);
                            jobs.push((
                                "_run",
                                String::new(),
                                code,
                                format!("{}.blocks", e.id),
                                full.clone(),
                            ));
                        }
                        if !e.script.is_empty() {
                            jobs.push((
                                "_run",
                                e.script.clone(),
                                String::new(),
                                res::res_path(&res::rel(&e.script)),
                                full,
                            ));
                        }
                    }
                }
            }
            self.check(l.do_string(
                "waiting = {}; _process, _progess = nil, nil; _reset_watch()",
                "reset",
            ));
            for p in mark_paths {
                l.get_global("_mark_global");
                l.push_str(&p);
                self.check(l.pcall_guarded(1, 0, SCRIPT_LIMIT));
            }
            let node_vars: Vec<Var> = {
                let st = self.st.borrow();
                st.cur_node()
                    .map(|n| {
                        n.collected_local_vars()
                            .into_iter()
                            .map(|(v, _)| v)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            apply_node_vars(l, &node_vars);
            for (func, script, inline, name, full) in jobs {
                let code = if inline.is_empty() {
                    self.file(&script)
                } else {
                    inline
                };
                l.get_global(func);
                l.push_str(&code);
                l.push_str(&format!("={name}"));
                let mut n = 2;
                if func == "_run" {
                    l.push_str(&full);
                    n = 3;
                }
                self.check(l.pcall_guarded(n, 0, SCRIPT_LIMIT));
            }
            for inst in inst_jobs {
                let script_code = if inst.script.is_empty() {
                    String::new()
                } else {
                    self.file(&inst.script)
                };
                let mut exports = crate::scene::blocks::parse_block_exports(&inst.blocks);
                if !script_code.is_empty() {
                    for ev in crate::lua::pp::parse_exports(&script_code) {
                        if let Some(ex) = exports.iter_mut().find(|v| v.name == ev.name) {
                            *ex = ev;
                        } else {
                            exports.push(ev);
                        }
                    }
                }
                let push_ovr =
                    |l: L, ovr: &[(String, String)], exports: &[crate::lua::pp::ExportVar]| {
                        l.new_table();
                        for (k, v) in ovr {
                            let ty = exports
                                .iter()
                                .find(|e| &e.name == k)
                                .map(|e| e.ty)
                                .unwrap_or(crate::lua::pp::ExportType::Auto);
                            match ty {
                                crate::lua::pp::ExportType::Bool => {
                                    l.push_bool(v == "true" || v == "1" || v == "да")
                                }
                                crate::lua::pp::ExportType::Int => {
                                    if let Ok(n) = v.parse::<i64>() {
                                        l.push_int(n);
                                    } else {
                                        l.push_str(v);
                                    }
                                }
                                crate::lua::pp::ExportType::Float => {
                                    if let Ok(f) = v.parse::<f64>() {
                                        l.push_num(f);
                                    } else {
                                        l.push_str(v);
                                    }
                                }
                                crate::lua::pp::ExportType::Str => l.push_str(v),
                                crate::lua::pp::ExportType::Auto => {
                                    if v == "true" {
                                        l.push_bool(true);
                                    } else if v == "false" {
                                        l.push_bool(false);
                                    } else if let Ok(n) = v.parse::<i64>() {
                                        l.push_int(n);
                                    } else if let Ok(f) = v.parse::<f64>() {
                                        l.push_num(f);
                                    } else {
                                        l.push_str(v);
                                    }
                                }
                            }
                            l.set_field(-2, k);
                        }
                    };
                if !inst.blocks.is_empty() {
                    let bcode = crate::scene::blocks::compile(&inst.blocks);
                    l.get_global("_run_inst");
                    l.push_str(&bcode);
                    l.push_str(&format!("={}.blocks", inst.anchor_id));
                    l.push_str(&inst.anchor_id);
                    push_ovr(l, &inst.overrides, &exports);
                    l.push_str(&inst.src_name);
                    self.check(l.pcall_guarded(5, 0, SCRIPT_LIMIT));
                }
                if !script_code.is_empty() {
                    let sname = res::res_path(&res::rel(&inst.script));
                    l.get_global("_run_inst");
                    l.push_str(&script_code);
                    l.push_str(&format!("={sname}"));
                    l.push_str(&inst.anchor_id);
                    push_ovr(l, &inst.overrides, &exports);
                    l.push_str(&inst.src_name);
                    self.check(l.pcall_guarded(5, 0, SCRIPT_LIMIT));
                }
            }
            self.sync_bars(l);
        }
    }

    pub fn drain_preload(&self) -> Vec<String> {
        std::mem::take(&mut self.st.borrow_mut().preload)
    }

    pub fn drain_sounds(&self) -> Vec<String> {
        let mut st = self.st.borrow_mut();
        std::mem::take(&mut st.pending_sounds)
    }

    pub fn drain_music(&self) -> Vec<(String, String, f32)> {
        let mut st = self.st.borrow_mut();
        std::mem::take(&mut st.pending_music)
    }

    pub fn set_view(&self, vw: f32, vh: f32) {
        let mut st = self.st.borrow_mut();
        let old_w = st.view_w;
        let old_h = st.view_h;
        if old_w > 1.0 && old_h > 1.0 && ((old_w > old_h) != (vw > vh)) {
            if let Some(ni) = st.by_path(&st.cur) {
                crate::scene::model::adapt_node_orientation(
                    &mut st.pr.nodes[ni],
                    old_w,
                    old_h,
                    vw,
                    vh,
                );
            }
        } else if old_w == 0.0 && vw > 1.0 && vh > 1.0 {
            if let Some(ni) = st.by_path(&st.cur) {
                let n = &st.pr.nodes[ni];
                let o = n.orient.unwrap_or(st.pr.orientation);
                if o == Orientation::Auto {
                    let overflow = n.elems.iter().enumerate().any(|(i, e)| {
                        e.parent.is_empty()
                            && n.is_visible(i, true)
                            && ((vw < vh && e.x + e.w > vw + 2.0)
                                || (vw > vh && e.y + e.h > vh + 2.0))
                    });
                    if overflow {
                        crate::scene::model::adapt_node_orientation(
                            &mut st.pr.nodes[ni],
                            vh,
                            vw,
                            vw,
                            vh,
                        );
                    }
                }
            }
        }
        st.view_w = vw;
        st.view_h = vh;
        if st.cam_auto {
            st.cam_x = vw * 0.5;
            st.cam_y = vh * 0.5;
        }
    }

    /// Мультитач в экранных координатах сцены (0..vw, 0..vh).
    pub fn touch(&self, id: i32, act: u8, sx: f32, sy: f32) {
        if !self.running() {
            return;
        }
        match act {
            0 => {
                let mut bound_joy = false;
                {
                    let mut st = self.st.borrow_mut();
                    if st.anim < 1.0 {
                        return;
                    }
                    let (vw, vh, cam_x, cam_y, zoom) = (
                        st.view_w,
                        st.view_h,
                        st.cam_x,
                        st.cam_y,
                        st.cam_zoom.max(0.05),
                    );
                    if let Some(ni) = st.by_path(&st.cur) {
                        let n = &st.pr.nodes[ni];
                        for (i, e) in n.elems.iter().enumerate().rev() {
                            if e.ty != ElemType::Joystick || !n.is_visible(i, true) {
                                continue;
                            }
                            let joy_hud = e.fixed || !e.parent.is_empty();
                            let (wx, wy) = if joy_hud { (e.x, e.y) } else { n.world_pos(i) };
                            let (px, py) = if joy_hud {
                                (sx, sy)
                            } else {
                                (
                                    cam_x + (sx - vw * 0.5) / zoom,
                                    cam_y + (sy - vh * 0.5) / zoom,
                                )
                            };
                            if px >= wx && px < wx + e.w && py >= wy && py < wy + e.h {
                                let r = (e.w.min(e.h) * 0.5).max(1.0);
                                let mut dx = (px - (wx + e.w * 0.5)) / r;
                                let mut dy = (py - (wy + e.h * 0.5)) / r;
                                let len = dx.hypot(dy);
                                if len > 1.0 {
                                    dx /= len;
                                    dy /= len;
                                }
                                st.joy.insert(i, (Some(id), dx, dy));
                                bound_joy = true;
                                break;
                            }
                        }
                    }
                    if !bound_joy {
                        st.touch_down.insert(id, (sx, sy));
                        st.touch_last.insert(id, (sx, sy));
                        if st.anim >= 1.0 {
                            let (wx, wy) = (
                                cam_x + (sx - vw * 0.5) / zoom,
                                cam_y + (sy - vh * 0.5) / zoom,
                            );
                            let mut hits: Vec<String> = Vec::new();
                            for gn in st
                                .pr
                                .nodes
                                .iter()
                                .rev()
                                .filter(|n| n.global && n.id != st.cur)
                            {
                                for (i, e) in gn.elems.iter().enumerate().rev() {
                                    if !gn.is_visible(i, true) {
                                        continue;
                                    }
                                    let (ex, ey) = gn.world_pos(i);
                                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                                        hits.push(State::canon(gn, Some(e)));
                                    }
                                }
                            }
                            for gn in st
                                .pr
                                .nodes
                                .iter()
                                .rev()
                                .filter(|n| !n.global && n.id != st.cur)
                            {
                                for (i, e) in gn.elems.iter().enumerate().rev() {
                                    if !e.global || !gn.is_visible(i, true) {
                                        continue;
                                    }
                                    let (ex, ey) = gn.world_pos(i);
                                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                                        hits.push(State::canon(gn, Some(e)));
                                    }
                                }
                            }
                            if let Some(n) = st.cur_node() {
                                for (i, e) in n.elems.iter().enumerate().rev() {
                                    if !n.is_visible(i, true) {
                                        continue;
                                    }
                                    let (ex, ey) = n.world_pos(i);
                                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                                        hits.push(State::canon(n, Some(e)));
                                    }
                                }
                            }
                            if !hits.is_empty() {
                                st.touch_pressed.insert(id, hits);
                            }
                        }
                    }
                }
                if !bound_joy {
                    if id == 0 {
                        let (wx, wy) = self.to_world_primary(sx, sy);
                        self.press_view(sx, sy, wx, wy);
                    }
                    self.began_view(id, sx, sy);
                }
            }
            2 => {
                let mut was_joy = false;
                let mut delta = (0.0f32, 0.0f32);
                {
                    let mut st = self.st.borrow_mut();
                    let (vw, vh, cam_x, cam_y, zoom) = (
                        st.view_w,
                        st.view_h,
                        st.cam_x,
                        st.cam_y,
                        st.cam_zoom.max(0.05),
                    );
                    let bound: Option<usize> = st
                        .joy
                        .iter()
                        .find(|(_, v)| v.0 == Some(id))
                        .map(|(k, _)| *k);
                    if let Some(ji) = bound {
                        was_joy = true;
                        if let Some(ni) = st.by_path(&st.cur) {
                            let n = &st.pr.nodes[ni];
                            if let Some(e) = n.elems.get(ji) {
                                let joy_hud = e.fixed || !e.parent.is_empty();
                                let (wx, wy) = if joy_hud { (e.x, e.y) } else { n.world_pos(ji) };
                                let (px, py) = if joy_hud {
                                    (sx, sy)
                                } else {
                                    (
                                        cam_x + (sx - vw * 0.5) / zoom,
                                        cam_y + (sy - vh * 0.5) / zoom,
                                    )
                                };
                                let r = (e.w.min(e.h) * 0.5).max(1.0);
                                let mut dx = (px - (wx + e.w * 0.5)) / r;
                                let mut dy = (py - (wy + e.h * 0.5)) / r;
                                let len = dx.hypot(dy);
                                if len > 1.0 {
                                    dx /= len;
                                    dy /= len;
                                }
                                st.joy.insert(ji, (Some(id), dx, dy));
                            }
                        }
                    } else if let Some((lx, ly)) = st.touch_last.insert(id, (sx, sy)) {
                        delta = ((sx - lx) / zoom, (sy - ly) / zoom);
                    }
                }
                if !was_joy {
                    let (wx, wy) = self.to_world_primary(sx, sy);
                    if id == 0 {
                        self.pointer_move_view(sx, sy, wx, wy);
                    }
                    self.touch_move_view(id, sx, sy, wx, wy, delta.0, delta.1);
                    self.scroll_at(wx, wy, delta.1);
                }
            }
            _ => {
                let mut was_joy = false;
                let (down_pos, pressed_hits) = {
                    let mut st = self.st.borrow_mut();
                    let bound: Option<usize> = st
                        .joy
                        .iter()
                        .find(|(_, v)| v.0 == Some(id))
                        .map(|(k, _)| *k);
                    if let Some(ji) = bound {
                        st.joy.insert(ji, (None, 0.0, 0.0));
                        was_joy = true;
                    }
                    st.touch_last.remove(&id);
                    (
                        st.touch_down.remove(&id),
                        st.touch_pressed.remove(&id).unwrap_or_default(),
                    )
                };
                if !was_joy {
                    if id == 0 {
                        self.release();
                    }
                    self.release_view(id, pressed_hits, sx, sy);
                    if let Some((dx0, dy0)) = down_pos {
                        if (sx - dx0).hypot(sy - dy0) < 16.0 {
                            self.tap_view(sx, sy);
                        }
                    }
                }
            }
        }
    }

    fn to_world_primary(&self, sx: f32, sy: f32) -> (f32, f32) {
        let st = self.st.borrow();
        let z = st.cam_zoom.max(0.05);
        (
            st.cam_x + (sx - st.view_w * 0.5) / z,
            st.cam_y + (sy - st.view_h * 0.5) / z,
        )
    }

    fn press_view(&self, sx: f32, sy: f32, wx: f32, wy: f32) {
        self.st.borrow_mut().held.clear();
        let st = self.st.borrow();
        if st.anim < 1.0 {
            return;
        }
        let mut hit = None;
        'outer: for gn in st
            .pr
            .nodes
            .iter()
            .rev()
            .filter(|n| n.global && n.id != st.cur)
        {
            for (i, e) in gn.elems.iter().enumerate().rev() {
                if !gn.is_visible(i, true) {
                    continue;
                }
                let (ex, ey) = gn.world_pos(i);
                let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                    hit = Some((State::canon(gn, Some(e)), e.press));
                    break 'outer;
                }
            }
        }
        if hit.is_none() {
            'outer_ge: for gn in st
                .pr
                .nodes
                .iter()
                .rev()
                .filter(|n| !n.global && n.id != st.cur)
            {
                for (i, e) in gn.elems.iter().enumerate().rev() {
                    if !e.global || !gn.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = gn.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        hit = Some((State::canon(gn, Some(e)), e.press));
                        break 'outer_ge;
                    }
                }
            }
        }
        if hit.is_none() {
            if let Some(n) = st.cur_node() {
                for (i, e) in n.elems.iter().enumerate().rev() {
                    if !n.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = n.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        hit = Some((State::canon(n, Some(e)), e.press));
                        break;
                    }
                }
            }
        }
        drop(st);
        if let Some((path, press)) = hit {
            if press < 1.0 {
                let mut st = self.st.borrow_mut();
                st.pv.entry(path.clone()).or_insert(1.0);
                st.held = path;
            }
        }
    }

    fn pointer_move_view(&self, sx: f32, sy: f32, wx: f32, wy: f32) {
        let held = self.st.borrow().held.clone();
        if held.is_empty() {
            return;
        }
        let inside = {
            let st = self.st.borrow();
            st.resolve(&held)
                .and_then(|(ni, ei)| ei.map(|ei| (ni, ei)))
                .map_or(false, |(ni, ei)| {
                    let n = &st.pr.nodes[ni];
                    let e = &n.elems[ei];
                    let (ex, ey) = n.world_pos(ei);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    px >= ex && px < ex + e.w && py >= ey && py < ey + e.h
                })
        };
        if !inside {
            self.st.borrow_mut().held.clear();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn call_touch_global(
        &self,
        l: L,
        phase: &str,
        node_path: &str,
        wx: f32,
        wy: f32,
        dx: f32,
        dy: f32,
        id: i32,
        sx: f32,
        sy: f32,
    ) {
        l.get_global("_touch_global");
        l.push_str(phase);
        l.push_str(node_path);
        l.push_num(wx as f64);
        l.push_num(wy as f64);
        l.push_num(dx as f64);
        l.push_num(dy as f64);
        l.push_int(id as i64);
        l.push_num(sx as f64);
        l.push_num(sy as f64);
        if let Err(e) = l.pcall_guarded(9, 1, SCRIPT_LIMIT) {
            crate::core::log::log_err(&e);
            self.st.borrow_mut().error = e;
            return;
        }
        l.pop(1);
    }

    fn began_view(&self, id: i32, sx: f32, sy: f32) {
        let Some(l) = self.l() else { return };
        let (wx, wy) = self.to_world_primary(sx, sy);
        let (hits, node_path) = {
            let st = self.st.borrow();
            if st.anim < 1.0 {
                return;
            }
            let np = st
                .cur_node()
                .map(|n| State::canon(n, None))
                .unwrap_or_default();
            let h = st.touch_pressed.get(&id).cloned().unwrap_or_default();
            (h, np)
        };
        let mut any_used = false;
        for full in hits {
            l.get_global("_touch_began");
            l.push_str(&full);
            l.push_num(wx as f64);
            l.push_num(wy as f64);
            l.push_int(id as i64);
            l.push_num(sx as f64);
            l.push_num(sy as f64);
            if let Err(e) = l.pcall_guarded(6, 1, SCRIPT_LIMIT) {
                crate::core::log::log_err(&e);
                self.st.borrow_mut().error = e;
                any_used = true;
                break;
            }
            let used = l.to_bool(-1);
            l.pop(1);
            if used {
                any_used = true;
                break;
            }
        }
        if !any_used && self.st.borrow().error.is_empty() {
            self.call_touch_global(l, "began", &node_path, wx, wy, 0.0, 0.0, id, sx, sy);
        }
        self.enter();
    }

    fn touch_focus_path(&self, l: L, id: i32) -> Option<String> {
        l.get_global("_touch_focus_get");
        l.push_int(id as i64);
        if l.pcall_guarded(1, 1, SCRIPT_LIMIT).is_err() {
            return None;
        }
        let res = if l.ty(-1) == LUA_TSTRING {
            l.to_str(-1)
        } else {
            None
        };
        l.pop(1);
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn touch_move_view(&self, id: i32, sx: f32, sy: f32, wx: f32, wy: f32, dx: f32, dy: f32) {
        let Some(l) = self.l() else { return };
        let focus = self.touch_focus_path(l, id);
        let (mut hits, cancelled_hits, node_path): (Vec<String>, Vec<String>, String) = {
            let mut st = self.st.borrow_mut();
            if st.anim < 1.0 {
                return;
            }
            let Some(np) = st.cur_node().map(|n| State::canon(n, None)) else {
                return;
            };
            let mut inside_list: Vec<String> = Vec::new();
            for gn in st
                .pr
                .nodes
                .iter()
                .rev()
                .filter(|n| n.global && n.id != st.cur)
            {
                for (i, e) in gn.elems.iter().enumerate().rev() {
                    if !gn.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = gn.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        inside_list.push(State::canon(gn, Some(e)));
                    }
                }
            }
            for gn in st
                .pr
                .nodes
                .iter()
                .rev()
                .filter(|n| !n.global && n.id != st.cur)
            {
                for (i, e) in gn.elems.iter().enumerate().rev() {
                    if !e.global || !gn.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = gn.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        inside_list.push(State::canon(gn, Some(e)));
                    }
                }
            }
            if let Some(n) = st.cur_node() {
                for (i, e) in n.elems.iter().enumerate().rev() {
                    if !n.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = n.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        inside_list.push(State::canon(n, Some(e)));
                    }
                }
            }
            let mut cancelled: Vec<String> = Vec::new();
            let list = if let Some(ref fp) = focus {
                vec![fp.clone()]
            } else {
                if let Some(pressed) = st.touch_pressed.get_mut(&id) {
                    let mut kept = Vec::new();
                    for p in pressed.drain(..) {
                        if inside_list.contains(&p) {
                            kept.push(p);
                        } else {
                            cancelled.push(p);
                        }
                    }
                    *pressed = kept;
                }
                inside_list
            };
            (list, cancelled, np)
        };
        for full in cancelled_hits {
            l.get_global("_touch_cancelled");
            l.push_str(&full);
            l.push_num(wx as f64);
            l.push_num(wy as f64);
            l.push_num(dx as f64);
            l.push_num(dy as f64);
            l.push_int(id as i64);
            l.push_num(sx as f64);
            l.push_num(sy as f64);
            if let Err(e) = l.pcall_guarded(8, 1, SCRIPT_LIMIT) {
                crate::core::log::log_err(&e);
                self.st.borrow_mut().error = e;
                break;
            }
            l.pop(1);
        }
        let mut any_used = false;
        for full in hits.drain(..) {
            l.get_global("_touch_move");
            l.push_str(&full);
            l.push_num(wx as f64);
            l.push_num(wy as f64);
            l.push_num(dx as f64);
            l.push_num(dy as f64);
            l.push_int(id as i64);
            l.push_num(sx as f64);
            l.push_num(sy as f64);
            if let Err(e) = l.pcall_guarded(8, 1, SCRIPT_LIMIT) {
                crate::core::log::log_err(&e);
                self.st.borrow_mut().error = e;
                any_used = true;
                break;
            }
            let used = l.to_bool(-1);
            l.pop(1);
            if used {
                any_used = true;
                break;
            }
        }
        if !any_used && self.st.borrow().error.is_empty() {
            self.call_touch_global(l, "moved", &node_path, wx, wy, dx, dy, id, sx, sy);
        }
        self.enter();
    }

    fn release_view(&self, id: i32, pressed_hits: Vec<String>, sx: f32, sy: f32) {
        let Some(l) = self.l() else { return };
        let focus = self.touch_focus_path(l, id);
        let (wx, wy) = self.to_world_primary(sx, sy);
        let (mut hits, node_path) = {
            let st = self.st.borrow();
            if st.anim < 1.0 {
                return;
            }
            let np = st
                .cur_node()
                .map(|n| State::canon(n, None))
                .unwrap_or_default();
            let mut h = if let Some(ref fp) = focus {
                vec![fp.clone()]
            } else {
                pressed_hits
            };
            if h.is_empty() {
                if let Some(n) = st.cur_node() {
                    h = n
                        .elems
                        .iter()
                        .enumerate()
                        .rev()
                        .filter(|&(i, e)| {
                            if !n.is_visible(i, true) {
                                return false;
                            }
                            let (ex, ey) = n.world_pos(i);
                            let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                            px >= ex && px < ex + e.w && py >= ey && py < ey + e.h
                        })
                        .map(|(_, e)| State::canon(n, Some(e)))
                        .collect();
                }
            }
            (h, np)
        };
        let mut any_used = false;
        for full in hits.drain(..) {
            l.get_global("_release");
            l.push_str(&full);
            l.push_num(wx as f64);
            l.push_num(wy as f64);
            l.push_int(id as i64);
            l.push_num(sx as f64);
            l.push_num(sy as f64);
            if let Err(e) = l.pcall_guarded(6, 1, SCRIPT_LIMIT) {
                crate::core::log::log_err(&e);
                self.st.borrow_mut().error = e;
                any_used = true;
                break;
            }
            let used = l.to_bool(-1);
            l.pop(1);
            if used {
                any_used = true;
                break;
            }
        }
        if !any_used && self.st.borrow().error.is_empty() {
            self.call_touch_global(l, "ended", &node_path, wx, wy, 0.0, 0.0, id, sx, sy);
        }
        l.get_global("_touch_end_id");
        l.push_int(id as i64);
        let _ = l.pcall_guarded(1, 0, SCRIPT_LIMIT);
        self.enter();
    }

    fn tap_view(&self, sx: f32, sy: f32) {
        let Some(l) = self.l() else { return };
        let (wx, wy) = self.to_world_primary(sx, sy);
        let hits: Vec<String> = {
            let st = self.st.borrow();
            if st.anim < 1.0 {
                return;
            }
            let mut list: Vec<String> = Vec::new();
            for gn in st
                .pr
                .nodes
                .iter()
                .rev()
                .filter(|n| n.global && n.id != st.cur)
            {
                for (i, e) in gn.elems.iter().enumerate().rev() {
                    if !gn.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = gn.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        list.push(State::canon(gn, Some(e)));
                    }
                }
            }
            for gn in st
                .pr
                .nodes
                .iter()
                .rev()
                .filter(|n| !n.global && n.id != st.cur)
            {
                for (i, e) in gn.elems.iter().enumerate().rev() {
                    if !e.global || !gn.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = gn.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        list.push(State::canon(gn, Some(e)));
                    }
                }
            }
            if let Some(n) = st.cur_node() {
                for (i, e) in n.elems.iter().enumerate().rev() {
                    if !n.is_visible(i, true) {
                        continue;
                    }
                    let (ex, ey) = n.world_pos(i);
                    let (px, py) = if e.fixed { (sx, sy) } else { (wx, wy) };
                    if px >= ex && px < ex + e.w && py >= ey && py < ey + e.h {
                        list.push(State::canon(n, Some(e)));
                    }
                }
            }
            list
        };
        for full in hits {
            l.get_global("_tap");
            l.push_str(&full);
            l.push_num(wx as f64);
            l.push_num(wy as f64);
            l.push_num(sx as f64);
            l.push_num(sy as f64);
            if let Err(e) = l.pcall_guarded(5, 1, SCRIPT_LIMIT) {
                crate::core::log::log_err(&e);
                self.st.borrow_mut().error = e;
                break;
            }
            let used = l.to_bool(-1);
            l.pop(1);
            if used {
                break;
            }
        }
        self.enter();
    }

    fn top_hit(&self, x: f32, y: f32) -> Option<(String, f32)> {
        let st = self.st.borrow();
        let n = st.cur_node()?;
        for (i, e) in n.elems.iter().enumerate().rev() {
            if !n.is_visible(i, true) {
                continue;
            }
            let (wx, wy) = n.world_pos(i);
            if x >= wx && x < wx + e.w && y >= wy && y < wy + e.h {
                return Some((State::canon(n, Some(e)), e.press));
            }
        }
        None
    }

    pub fn press(&self, x: f32, y: f32) {
        self.st.borrow_mut().held.clear();
        if !self.running() || self.st.borrow().anim < 1.0 {
            return;
        }
        if let Some((path, press)) = self.top_hit(x, y) {
            if press < 1.0 {
                let mut st = self.st.borrow_mut();
                st.pv.entry(path.clone()).or_insert(1.0);
                st.held = path;
            }
        }
    }

    pub fn pointer_move(&self, x: f32, y: f32) {
        let held = self.st.borrow().held.clone();
        if held.is_empty() {
            return;
        }
        let inside = {
            let st = self.st.borrow();
            st.resolve(&held)
                .and_then(|(ni, ei)| ei.map(|ei| (ni, ei)))
                .map_or(false, |(ni, ei)| {
                    let n = &st.pr.nodes[ni];
                    let e = &n.elems[ei];
                    let (wx, wy) = n.world_pos(ei);
                    x >= wx && x < wx + e.w && y >= wy && y < wy + e.h
                })
        };
        if !inside {
            self.st.borrow_mut().held.clear();
        }
    }

    /// Прокрутка контейнера под пальцем.
    pub fn scroll_at(&self, x: f32, y: f32, dy: f32) {
        let mut st = self.st.borrow_mut();
        let cur = st.cur.clone();
        let Some(ni) = st.by_path(&cur) else { return };
        let n = &mut st.pr.nodes[ni];
        let hit = (0..n.elems.len()).rev().find(|&i| {
            let (wx, wy) = n.world_pos(i);
            let e = &n.elems[i];
            e.layout && n.is_visible(i, true) && x >= wx && x < wx + e.w && y >= wy && y < wy + e.h
        });
        if let Some(i) = hit {
            let max = (n.flow(i, usize::MAX).1 - n.elems[i].h).max(0.0);
            n.elems[i].scroll = (n.elems[i].scroll - dy).clamp(0.0, max);
        }
    }

    pub fn release(&self) {
        self.st.borrow_mut().held.clear();
    }

    pub fn tap(&self, x: f32, y: f32) {
        let Some(l) = self.l() else { return };
        // элементы под пальцем сверху вниз
        let hits: Vec<String> = {
            let st = self.st.borrow();
            if st.anim < 1.0 {
                return;
            }
            let Some(n) = st.cur_node() else { return };
            n.elems
                .iter()
                .enumerate()
                .rev()
                .filter(|&(i, e)| {
                    if !n.is_visible(i, true) {
                        return false;
                    }
                    let (wx, wy) = n.world_pos(i);
                    x >= wx && x < wx + e.w && y >= wy && y < wy + e.h
                })
                .map(|(_, e)| State::canon(n, Some(e)))
                .collect()
        };
        for full in hits {
            l.get_global("_tap");
            l.push_str(&full);
            if let Err(e) = l.pcall_guarded(1, 1, SCRIPT_LIMIT) {
                crate::core::log::log_err(&e);
                self.st.borrow_mut().error = e;
                break;
            }
            let used = l.to_bool(-1);
            l.pop(1);
            if used {
                break;
            }
        }
        self.enter();
    }

    pub fn update(&self, dt: f32) {
        let Some(l) = self.l() else { return };
        {
            let mut st = self.st.borrow_mut();
            let adt = if st.fresh {
                dt.min(1.0 / 60.0)
            } else {
                dt.min(1.0 / 30.0)
            };
            st.fresh = false;
            st.anim = (st.anim + adt / 0.35).min(1.0);
            if let Some((tni, tei)) = st.cam_target {
                if let Some(n) = st.pr.nodes.get(tni) {
                    if tei < n.elems.len() {
                        let (wx, wy) = n.world_pos(tei);
                        let tx = wx + n.elems[tei].w * 0.5;
                        let ty = wy + n.elems[tei].h * 0.5;
                        let k = (dt * st.cam_smooth).min(1.0);
                        st.cam_x += (tx - st.cam_x) * k;
                        st.cam_y += (ty - st.cam_y) * k;
                    }
                }
            }
            if st.cam_shake_time > 0.0 {
                st.cam_shake_time = (st.cam_shake_time - dt).max(0.0);
                let pwr = st.cam_shake_power * (st.cam_shake_time / 0.25).min(1.0);
                st.cam_shake_x = (next_rand(&mut st.rng) * 2.0 - 1.0) * pwr;
                st.cam_shake_y = (next_rand(&mut st.rng) * 2.0 - 1.0) * pwr;
                if st.cam_shake_time <= 0.0 {
                    st.cam_shake_power = 0.0;
                    st.cam_shake_x = 0.0;
                    st.cam_shake_y = 0.0;
                }
            }
            st.elapsed += dt;
            st.fps_frames += 1;
            st.fps_accum += dt;
            if st.fps_accum >= 1.0 {
                st.fps_value = ((st.fps_frames as f32) / st.fps_accum).round() as i32;
                st.fps_frames = 0;
                st.fps_accum = 0.0;
            }
            if !st.particles.is_empty() {
                for pt in &mut st.particles {
                    pt.vy += pt.gravity * dt;
                    pt.x += pt.vx * dt;
                    pt.y += pt.vy * dt;
                    let damp = 1.0 - (pt.drag * dt).min(0.8);
                    pt.vx *= damp;
                    pt.vy *= damp;
                    pt.life -= dt;
                }
                st.particles.retain(|pt| pt.life > 0.0);
            }
            // привязка джойстика к объекту: плавное перемещение со столкновениями
            if !st.joy.is_empty() {
                if let Some(ni) = st.by_path(&st.cur) {
                    let moves: Vec<(String, f32, f32)> = st
                        .joy
                        .iter()
                        .filter_map(|(&ji, &(_, jdx, jdy))| {
                            if jdx.abs() < 0.001 && jdy.abs() < 0.001 {
                                return None;
                            }
                            let e = st.pr.nodes[ni].elems.get(ji)?;
                            let target = if !e.joy_target.is_empty() {
                                &e.joy_target
                            } else if !e.parent.is_empty() {
                                &e.parent
                            } else {
                                return None;
                            };
                            if e.joy_speed <= 0.0 {
                                return None;
                            }
                            Some((
                                target.clone(),
                                jdx * e.joy_speed * dt,
                                jdy * e.joy_speed * dt,
                            ))
                        })
                        .collect();
                    for (t_id, mx, my) in moves {
                        if let Some(ti) = st.pr.nodes[ni].find_idx(&t_id) {
                            move_elem_slide(&mut st.pr.nodes[ni], ti, mx, my);
                        }
                    }
                }
            }
            // эффект нажатия: масштаб тянется к целевому
            if !st.pv.is_empty() {
                let held = st.held.clone();
                let target_press = if held.is_empty() {
                    None
                } else {
                    st.resolve(&held)
                        .and_then(|(ni, ei)| ei.map(|ei| st.pr.nodes[ni].elems[ei].press))
                };
                let keys: Vec<String> = st.pv.keys().cloned().collect();
                for k in keys {
                    let target = if k == held {
                        target_press.unwrap_or(1.0)
                    } else {
                        1.0
                    };
                    let v = st.pv.get_mut(&k).unwrap();
                    *v += (target - *v) * (dt * 24.0).min(1.0);
                    if k != held && (*v - 1.0).abs() < 0.004 {
                        st.pv.remove(&k);
                    }
                }
            }
        }
        let (fps_val, elapsed, vw, vh) = {
            let st = self.st.borrow();
            (st.fps_value, st.elapsed, st.view_w, st.view_h)
        };
        l.push_int(fps_val as i64);
        l.set_global("_fps");
        l.push_num(dt as f64);
        l.set_global("_dt");
        l.push_num(elapsed as f64);
        l.set_global("_time");
        l.get_global("screen");
        if l.ty(-1) == LUA_TTABLE {
            l.push_num(vw as f64);
            l.set_field(-2, "w");
            l.push_num(vh as f64);
            l.set_field(-2, "h");
        }
        l.pop(1);
        #[cfg(target_os = "android")]
        for (req_id, status, body) in crate::platform::android::drain_http_done() {
            l.get_global("_http_done");
            if l.ty(-1) == LUA_TFUNCTION {
                l.push_int(req_id as i64);
                l.push_int(status as i64);
                l.push_str(&body);
                self.check(l.pcall_guarded(3, 0, SCRIPT_LIMIT));
            } else {
                l.pop(1);
            }
        }
        l.get_global("_update");
        l.push_num(dt as f64);
        self.check(l.pcall_guarded(1, 0, SCRIPT_LIMIT));
        self.sync_bars(l);
        self.enter();
    }

    fn sync_bars(&self, l: L) {
        let bindings: Vec<(usize, String, String)> = {
            let st = self.st.borrow();
            let Some(ni) = st.by_path(&st.cur) else {
                return;
            };
            st.pr.nodes[ni]
                .elems
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    e.ty == ElemType::Bar && (!e.value_var.is_empty() || !e.max_var.is_empty())
                })
                .map(|(i, e)| (i, e.value_var.clone(), e.max_var.clone()))
                .collect()
        };
        if bindings.is_empty() {
            return;
        }
        let mut updates: Vec<(usize, Option<f32>, Option<f32>)> =
            Vec::with_capacity(bindings.len());
        for (i, vv, mv) in bindings {
            let nv = if vv.is_empty() {
                None
            } else {
                self.eval_num_var(l, &vv)
            };
            let nm = if mv.is_empty() {
                None
            } else {
                self.eval_num_var(l, &mv)
            };
            updates.push((i, nv, nm));
        }
        let mut st = self.st.borrow_mut();
        if let Some(ni) = st.by_path(&st.cur) {
            for (i, nv, nm) in updates {
                if let Some(e) = st.pr.nodes[ni].elems.get_mut(i) {
                    if let Some(v) = nv {
                        e.value = v;
                    }
                    if let Some(m) = nm {
                        e.max_value = m.max(0.001);
                    }
                }
            }
        }
    }

    fn eval_num_var(&self, l: L, expr: &str) -> Option<f32> {
        let t = expr.trim();
        if t.is_empty() {
            return None;
        }
        if t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            l.get_global(t);
            let v = l.to_num(-1).map(|n| n as f32);
            l.pop(1);
            return v;
        }
        self.interp
            .borrow_mut()
            .eval(l, t)
            .and_then(|s| s.trim().parse::<f32>().ok())
    }

    /// Выполнить кусок кода в окружении запущенного проекта (для тестов и отладки).
    pub fn exec(&self, code: &str) -> Result<(), String> {
        let l = self.l().ok_or("не запущено")?;
        l.do_string(code, "exec")
    }
}

impl Drop for Play {
    fn drop(&mut self) {
        self.stop();
    }
}
