use super::blocks::{Block, BlockKind};
use super::model::*;
use crate::core::types::{Color, FpsMode, GradPoint2D, GradStop, Gradient2D, Orientation};
use crate::lua::ffi::*;
use crate::lua::{Lua, L};

fn load_grad_1d(l: L) -> Vec<GradStop> {
    let mut out = Vec::new();
    each_item(l, "grad_1d", |l| {
        let pos = (l.field_num("pos").unwrap_or(0.0) as f32).clamp(0.0, 1.0);
        let color = Color::parse(&l.field_str("color").unwrap_or_default(), Color::WHITE);
        out.push(GradStop { pos, color });
    });
    out.sort_by(|a, b| {
        a.pos
            .partial_cmp(&b.pos)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out
}

fn load_grad_2d(l: L) -> Option<Gradient2D> {
    l.get_field(-1, "grad_2d");
    if l.ty(-1) != LUA_TTABLE {
        l.pop(1);
        return None;
    }
    let width = (l.field_num("width").unwrap_or(256.0) as u32).clamp(8, 2048);
    let height = (l.field_num("height").unwrap_or(256.0) as u32).clamp(8, 2048);
    let falloff_mode = (l.field_num("falloff_mode").unwrap_or(1.0) as i32).clamp(0, 3) as u8;
    let falloff_strength =
        (l.field_num("falloff_strength").unwrap_or(1.0) as f32).clamp(0.05, 10.0);
    let linear_mixing = l.field_bool("linear_mixing").unwrap_or(true);
    let mut points = Vec::new();
    each_item(l, "points", |l| {
        let x = (l.field_num("x").unwrap_or(0.5) as f32).clamp(0.0, 1.0);
        let y = (l.field_num("y").unwrap_or(0.5) as f32).clamp(0.0, 1.0);
        let color = Color::parse(&l.field_str("color").unwrap_or_default(), Color::WHITE);
        let weight = (l.field_num("weight").unwrap_or(1.0) as f32).clamp(0.0, 100.0);
        points.push(GradPoint2D {
            x,
            y,
            color,
            weight,
        });
    });
    l.pop(1);
    Some(Gradient2D {
        width,
        height,
        points,
        falloff_mode,
        falloff_strength,
        linear_mixing,
    })
}

fn load_overrides(l: L) -> Vec<(String, String)> {
    let mut out = Vec::new();
    each_item(l, "overrides", |l| {
        if let (Some(k), Some(v)) = (l.field_str("k"), l.field_str("v")) {
            out.push((k, v));
        }
    });
    out
}

fn load_elem(l: L, nd: &Node) -> Element {
    let ty = ElemType::parse(&l.field_str("type").unwrap_or_else(|| "rect".into()));
    Element {
        ty,
        id: l
            .field_str("id")
            .unwrap_or_else(|| nd.new_elem_id(ty.name())),
        x: l.field_num("x").unwrap_or(0.0) as f32,
        y: l.field_num("y").unwrap_or(0.0) as f32,
        w: l.field_num("w").unwrap_or(100.0) as f32,
        h: l.field_num("h").unwrap_or(60.0) as f32,
        color: Color::parse(
            &l.field_str("color").unwrap_or_default(),
            Color::rgb(0x4f8cff),
        ),
        text: l.field_str("text").unwrap_or_default(),
        go: l.field_str("go").unwrap_or_default(),
        script: l.field_str("script").unwrap_or_default(),
        visible: l.field_bool("visible").unwrap_or(true),
        editor_visible: l.field_bool("editor_visible").unwrap_or(true),
        radius_tl: l.field_num("radius_tl").unwrap_or(0.0) as f32,
        radius_tr: l.field_num("radius_tr").unwrap_or(0.0) as f32,
        radius_bl: l.field_num("radius_bl").unwrap_or(0.0) as f32,
        radius_br: l.field_num("radius_br").unwrap_or(0.0) as f32,
        scale_x: (l
            .field_num("scale_x")
            .or_else(|| l.field_num("scale"))
            .unwrap_or(1.0) as f32)
            .clamp(0.05, 20.0),
        scale_y: (l
            .field_num("scale_y")
            .or_else(|| l.field_num("scale"))
            .unwrap_or(1.0) as f32)
            .clamp(0.05, 20.0),
        press: (l.field_num("press").unwrap_or(1.0) as f32).clamp(0.1, 1.0),
        parent: l.field_str("parent").unwrap_or_default(),
        layout: l.field_num("layout").unwrap_or(0.0) > 0.0,
        scroll: 0.0,
        font: l.field_str("font").unwrap_or_default(),
        font_size: l.field_num("font_size").unwrap_or(0.0) as f32,
        text_stroke: l.field_num("text_stroke").unwrap_or(0.0) as f32,
        text_curve: l.field_num("text_curve").unwrap_or(0.0) as f32,
        text_rules: l.field_str("text_rules").unwrap_or_default(),
        text_stroke_color: Color::parse(
            &l.field_str("text_stroke_color").unwrap_or_default(),
            Color::BLACK,
        ),
        shadow: l.field_num("shadow").unwrap_or(0.0) as f32,
        shadow_x: l.field_num("shadow_x").unwrap_or(0.0) as f32,
        shadow_y: l.field_num("shadow_y").unwrap_or(0.0) as f32,
        shadow_color: Color::parse(
            &l.field_str("shadow_color").unwrap_or_default(),
            Color::rgba(0, 140),
        ),
        alpha: (l.field_num("alpha").unwrap_or(1.0) as f32).clamp(0.0, 1.0),
        z_index: l.field_num("z_index").unwrap_or(0.0) as i32,
        solid: l.field_bool("solid").unwrap_or(false),
        fixed: l.field_bool("fixed").unwrap_or(false),
        global: l.field_bool("global").unwrap_or(false),
        group: l.field_str("group").unwrap_or_default(),
        value: l.field_num("value").unwrap_or(100.0) as f32,
        max_value: l.field_num("max_value").unwrap_or(100.0) as f32,
        value_var: l.field_str("value_var").unwrap_or_default(),
        max_var: l.field_str("max_var").unwrap_or_default(),
        joy_style: (l.field_num("joy_style").unwrap_or(0.0) as i32).clamp(0, 3) as u8,
        joy_target: l.field_str("joy_target").unwrap_or_default(),
        joy_speed: (l.field_num("joy_speed").unwrap_or(220.0) as f32).max(0.0),
        flip_h: l.field_bool("flip_h").unwrap_or(false),
        rotation: l.field_num("rotation").unwrap_or(0.0) as f32,
        source: l.field_str("source").unwrap_or_default(),
        overrides: load_overrides(l),
        blocks: load_blocks(l),
        on_floor: false,
        on_wall: false,
        on_ceiling: false,
        fill_mode: (l.field_num("fill_mode").unwrap_or(0.0) as i32).clamp(0, 3) as u8,
        fill_texture: l.field_str("fill_texture").unwrap_or_default(),
        grad_1d: load_grad_1d(l),
        grad_2d: load_grad_2d(l),
        bg_texture: l.field_str("bg_texture").unwrap_or_default(),
    }
}

fn load_blocks(l: L) -> Vec<Block> {
    let mut out = Vec::new();
    each_item(l, "blocks", |l| {
        if let Some(kind) = l.field_str("kind").and_then(|k| BlockKind::parse(&k)) {
            out.push(Block {
                kind,
                target: l.field_str("target").unwrap_or_default(),
                a: l.field_str("a").unwrap_or_default(),
                b: l.field_str("b").unwrap_or_default(),
                c: l.field_str("c").unwrap_or_default(),
                id: l.field_num("id").unwrap_or(0.0) as u32,
                x: l.field_num("x").unwrap_or(0.0) as f32,
                y: l.field_num("y").unwrap_or(0.0) as f32,
                out: [
                    l.field_num("o0").unwrap_or(0.0) as u32,
                    l.field_num("o1").unwrap_or(0.0) as u32,
                    l.field_num("o2").unwrap_or(0.0) as u32,
                ],
                extra_outs: {
                    let mut eo = Vec::new();
                    let n_outs = l.field_num("outs_n").unwrap_or(0.0) as usize;
                    let mut k = 3usize;
                    loop {
                        let key = format!("o{k}");
                        let v = l.field_num(&key).unwrap_or(0.0) as u32;
                        if v == 0 && k >= n_outs {
                            break;
                        }
                        eo.push(v);
                        k += 1;
                        if k > 64 {
                            break;
                        }
                    }
                    eo
                },
                ins: [
                    l.field_num("i1").unwrap_or(0.0) as u32,
                    l.field_num("i2").unwrap_or(0.0) as u32,
                    l.field_num("i3").unwrap_or(0.0) as u32,
                ],
            });
        }
    });
    for b in out.iter_mut() {
        super::blocks::upgrade_if(b);
    }
    // старый плоский список блоков превращаем в граф Blueprint
    if out.iter().any(|b| b.id == 0) {
        out = super::blocks::migrate(&out);
    }
    out
}

fn block_text(b: &Block) -> String {
    let mut o = format!("{{ kind = {}", quote(b.kind.name()));
    if !b.target.is_empty() {
        o += &format!(", target = {}", quote(&b.target));
    }
    if !b.a.is_empty() {
        o += &format!(", a = {}", quote(&b.a));
    }
    if !b.b.is_empty() {
        o += &format!(", b = {}", quote(&b.b));
    }
    if !b.c.is_empty() {
        o += &format!(", c = {}", quote(&b.c));
    }
    o += &format!(
        ", id = {}, x = {}, y = {}",
        b.id,
        b.x.round() as i32,
        b.y.round() as i32
    );
    for (k, v) in b.out.iter().enumerate() {
        if *v != 0 {
            o += &format!(", o{k} = {v}");
        }
    }
    if !b.extra_outs.is_empty() {
        o += &format!(", outs_n = {}", 3 + b.extra_outs.len());
        for (k, v) in b.extra_outs.iter().enumerate() {
            if *v != 0 {
                o += &format!(", o{} = {v}", k + 3);
            }
        }
    }
    for (k, v) in b.ins.iter().enumerate() {
        if *v != 0 {
            o += &format!(", i{} = {v}", k + 1);
        }
    }
    o + " }"
}

fn load_var(l: L) -> Option<Var> {
    let name = l.field_str("name")?;
    l.get_field(-1, "value");
    let value = match l.ty(-1) {
        LUA_TNUMBER => {
            if l.is_integer(-1) {
                VarValue::Int(l.to_int(-1))
            } else {
                VarValue::Float(l.to_num(-1).unwrap_or(0.0))
            }
        }
        LUA_TBOOLEAN => VarValue::Bool(l.to_bool(-1)),
        LUA_TSTRING => VarValue::Str(l.to_str(-1).unwrap_or_default()),
        _ => {
            l.pop(1);
            return None;
        }
    };
    l.pop(1);
    Some(Var { name, value })
}

/// Перебор элементов массива-таблицы на вершине стека.
fn each_item(l: L, key: &str, mut f: impl FnMut(L)) {
    l.get_field(-1, key);
    if l.ty(-1) == LUA_TTABLE {
        let n = l.raw_len(-1) as i64;
        for i in 1..=n {
            l.raw_geti(-1, i);
            if l.ty(-1) == LUA_TTABLE {
                f(l);
            }
            l.pop(1);
        }
    }
    l.pop(1);
}

pub fn load_project(dir: &str) -> Result<Project, String> {
    let raw = std::fs::read(format!("{dir}/project.lua"))
        .map_err(|e| format!("не открыть project.lua: {e}"))?;
    let dec = crate::core::crypt::decrypt_if_needed(&raw);
    let code = String::from_utf8_lossy(&dec).into_owned();
    let lua = Lua::bare();
    let l = lua.l;
    l.load(&code, "project.lua")?;
    l.pcall(0, 1)?;
    if l.ty(-1) != LUA_TTABLE {
        return Err("project.lua должен возвращать таблицу".into());
    }
    let name = l.field_str("name").unwrap_or_else(|| "Project".into());
    let mut p = Project {
        dir: dir.into(),
        app_name: l.field_str("app_name").unwrap_or_default(),
        app_icon: l.field_str("app_icon").unwrap_or_default(),
        package_name: l.field_str("package_name").unwrap_or_default(),
        version: l.field_str("version").unwrap_or_else(|| "1.0".into()),
        name,
        orientation: Orientation::parse(
            &l.field_str("orientation")
                .unwrap_or_else(|| "landscape".into()),
        ),
        fps: FpsMode::parse(&l.field_str("fps").unwrap_or_default()),
        show_console: l.field_bool("show_console").unwrap_or(true),
        show_dots: l.field_bool("show_dots").unwrap_or(true),
        start: l.field_str("start").unwrap_or_default(),
        text_rules: l.field_str("text_rules").unwrap_or_default(),
        ..Default::default()
    };
    l.get_field(-1, "paths");
    if l.ty(-1) == LUA_TTABLE {
        let clean = |k: &str, def: &str| -> String {
            let v = l.field_str(k).unwrap_or_default();
            let r = super::res::rel(&v);
            if !r.is_empty() && super::res::safe(&r) {
                r
            } else {
                def.to_string()
            }
        };
        p.paths.nodes = clean("nodes", "nodes");
        p.paths.images = clean("images", "images");
        p.paths.sounds = clean("sounds", "sounds");
        p.paths.scripts = clean("scripts", "scripts");
    }
    l.pop(1);
    let mut nodes = Vec::new();
    each_item(l, "nodes", |l| {
        let idx = nodes.len() + 1;
        let mut nd = Node::default();
        nd.id = l.field_str("id").unwrap_or_else(|| format!("node{idx}"));
        nd.name = l.field_str("name").unwrap_or_else(|| nd.id.clone());
        nd.path = l.field_str("path").unwrap_or_default();
        nd.bg = Color::parse(&l.field_str("bg").unwrap_or_default(), Color::rgb(0x1e1f26));
        nd.script = l.field_str("script").unwrap_or_default();
        nd.orient = l.field_str("orientation").map(|s| Orientation::parse(&s));
        nd.global = l.field_bool("global").unwrap_or(false);
        let mut elems = Vec::new();
        each_item(l, "elements", |l| elems.push(load_elem(l, &nd)));
        nd.elems = elems;
        nd.blocks = load_blocks(l);
        each_item(l, "vars", |l| {
            if let Some(v) = load_var(l) {
                nd.vars.push(v);
            }
        });
        nodes.push(nd);
    });
    p.nodes = nodes;
    each_item(l, "vars", |l| {
        if let Some(v) = load_var(l) {
            p.vars.push(v);
        }
    });
    if p.nodes.is_empty() {
        return Err("в проекте нет узлов".into());
    }
    p.editor_cur = l.field_str("editor_cur").unwrap_or_default();
    if let Some(tabs_s) = l.field_str("editor_tabs") {
        p.editor_tabs = tabs_s
            .split('\n')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect();
    }
    if p.find(&p.start).is_none() {
        p.start = p.nodes[0].id.clone();
    }
    Ok(p)
}

fn num(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

pub fn project_text(p: &Project) -> String {
    let mut o = String::new();
    o += &format!(
        "return {{\n  name = {},\n  orientation = {},\n  start = {},\n",
        quote(&p.name),
        quote(p.orientation.name()),
        quote(&p.start)
    );
    if p.fps != FpsMode::Device {
        o += &format!("  fps = {},\n", quote(p.fps.name()));
    }
    if !p.show_console {
        o += "  show_console = false,\n";
    }
    if !p.show_dots {
        o += "  show_dots = false,\n";
    }
    if !p.app_name.is_empty() {
        o += &format!("  app_name = {},\n", quote(&p.app_name));
    }
    if !p.app_icon.is_empty() {
        o += &format!("  app_icon = {},\n", quote(&p.app_icon));
    }
    if !p.package_name.is_empty() {
        o += &format!("  package_name = {},\n", quote(&p.package_name));
    }
    if !p.version.is_empty() && p.version != "1.0" {
        o += &format!("  version = {},\n", quote(&p.version));
    }
    if !p.text_rules.is_empty() {
        o += &format!("  text_rules = {},\n", quote(&p.text_rules));
    }
    if !p.editor_cur.is_empty() {
        o += &format!("  editor_cur = {},\n", quote(&p.editor_cur));
    }
    if !p.editor_tabs.is_empty() {
        o += &format!("  editor_tabs = {},\n", quote(&p.editor_tabs.join("\n")));
    }
    if p.paths != ProjectPaths::default() {
        o += &format!(
            "  paths = {{ nodes = {}, images = {}, sounds = {}, scripts = {} }},\n",
            quote(&p.paths.nodes),
            quote(&p.paths.images),
            quote(&p.paths.sounds),
            quote(&p.paths.scripts)
        );
    }
    if !p.vars.is_empty() {
        o += "  vars = {\n";
        for v in &p.vars {
            o += &format!(
                "    {{ name = {}, value = {} }},\n",
                quote(&v.name),
                v.value.literal()
            );
        }
        o += "  },\n";
    }
    o += "  nodes = {\n";
    for n in &p.nodes {
        o += &format!(
            "    {{\n      id = {}, name = {}, bg = {}",
            quote(&n.id),
            quote(&n.name),
            quote(&n.bg.hex())
        );
        if !n.path.is_empty() {
            o += &format!(", path = {}", quote(&n.path));
        }
        if !n.script.is_empty() {
            o += &format!(", script = {}", quote(&n.script));
        }
        if n.global {
            o += ", global = true";
        }
        if let Some(or) = n.orient {
            o += &format!(", orientation = {}", quote(or.name()));
        }
        if !n.vars.is_empty() {
            o += ",\n      vars = {\n";
            for v in &n.vars {
                o += &format!(
                    "        {{ name = {}, value = {} }},\n",
                    quote(&v.name),
                    v.value.literal()
                );
            }
            o += "      }";
        }
        o += ",\n      elements = {\n";
        for e in &n.elems {
            o += &format!(
                "        {{ id = {}, type = {}, x = {}, y = {}, w = {}, h = {}, color = {}",
                quote(&e.id),
                quote(e.ty.name()),
                num(e.x),
                num(e.y),
                num(e.w),
                num(e.h),
                quote(&e.color.hex())
            );
            if !e.text.is_empty() {
                o += &format!(", text = {}", quote(&e.text));
            }
            if !e.go.is_empty() {
                o += &format!(", go = {}", quote(&e.go));
            }
            if !e.script.is_empty() {
                o += &format!(", script = {}", quote(&e.script));
            }
            if !e.visible {
                o += ", visible = false";
            }
            if !e.editor_visible {
                o += ", editor_visible = false";
            }
            for (key, value) in [
                ("radius_tl", e.radius_tl),
                ("radius_tr", e.radius_tr),
                ("radius_bl", e.radius_bl),
                ("radius_br", e.radius_br),
            ] {
                if value > 0.0 {
                    o += &format!(", {key} = {}", num(value));
                }
            }
            if (e.scale_x - 1.0).abs() > 0.001 {
                o += &format!(", scale_x = {}", (e.scale_x * 1000.0).round() / 1000.0);
            }
            if (e.scale_y - 1.0).abs() > 0.001 {
                o += &format!(", scale_y = {}", (e.scale_y * 1000.0).round() / 1000.0);
            }
            if (e.press - 1.0).abs() > 0.001 {
                o += &format!(", press = {}", (e.press * 100.0).round() / 100.0);
            }
            if e.layout {
                o += ", layout = 1";
            }
            if !e.parent.is_empty() {
                o += &format!(", parent = {}", quote(&e.parent));
            }
            if !e.font.is_empty() {
                o += &format!(", font = {}", quote(&e.font));
            }
            if e.font_size > 0.0 {
                o += &format!(", font_size = {}", num(e.font_size));
            }
            if !e.text_rules.is_empty() {
                o += &format!(", text_rules = {}", quote(&e.text_rules));
            }
            if e.text_curve.abs() > 0.01 {
                o += &format!(", text_curve = {}", num(e.text_curve));
            }
            if e.text_stroke > 0.0 {
                o += &format!(
                    ", text_stroke = {}, text_stroke_color = {}",
                    num(e.text_stroke),
                    quote(&e.text_stroke_color.hex())
                );
            }
            if e.alpha < 0.999 {
                o.push_str(&format!(", alpha = {}", num(e.alpha)));
            }
            if e.z_index != 0 {
                o.push_str(&format!(", z_index = {}", e.z_index));
            }
            if e.solid {
                o.push_str(", solid = true");
            }
            if e.fixed {
                o.push_str(", fixed = true");
            }
            if e.global {
                o.push_str(", global = true");
            }
            if e.flip_h {
                o.push_str(", flip_h = true");
            }
            if e.rotation.abs() > 0.01 {
                o.push_str(&format!(", rotation = {}", num(e.rotation)));
            }
            if !e.source.is_empty() {
                o.push_str(&format!(", source = {}", quote(&e.source)));
            }
            if !e.overrides.is_empty() {
                o.push_str(", overrides = { ");
                for (k, v) in &e.overrides {
                    o.push_str(&format!("{{ k = {}, v = {} }}, ", quote(k), quote(v)));
                }
                o.push('}');
            }
            if !e.group.is_empty() {
                o.push_str(&format!(", group = {}", quote(&e.group)));
            }
            if e.ty == ElemType::Bar || (e.value - 100.0).abs() > 0.01 {
                o.push_str(&format!(", value = {}", num(e.value)));
            }
            if e.ty == ElemType::Bar || (e.max_value - 100.0).abs() > 0.01 {
                o.push_str(&format!(", max_value = {}", num(e.max_value)));
            }
            if !e.value_var.is_empty() {
                o.push_str(&format!(", value_var = {}", quote(&e.value_var)));
            }
            if !e.max_var.is_empty() {
                o.push_str(&format!(", max_var = {}", quote(&e.max_var)));
            }
            if e.joy_style != 0 {
                o.push_str(&format!(", joy_style = {}", e.joy_style));
            }
            if !e.joy_target.is_empty() {
                o.push_str(&format!(", joy_target = {}", quote(&e.joy_target)));
            }
            if (e.joy_speed - 220.0).abs() > 0.01 {
                o.push_str(&format!(", joy_speed = {}", num(e.joy_speed)));
            }
            if e.shadow > 0.0 || e.shadow_x.abs() > 0.01 || e.shadow_y.abs() > 0.01 {
                o += &format!(
                    ", shadow = {}, shadow_x = {}, shadow_y = {}, shadow_color = {}",
                    num(e.shadow),
                    num(e.shadow_x),
                    num(e.shadow_y),
                    quote(&e.shadow_color.hex())
                );
            }
            if e.fill_mode != 0 {
                o.push_str(&format!(", fill_mode = {}", e.fill_mode));
            }
            if !e.fill_texture.is_empty() {
                o.push_str(&format!(", fill_texture = {}", quote(&e.fill_texture)));
            }
            if !e.bg_texture.is_empty() {
                o.push_str(&format!(", bg_texture = {}", quote(&e.bg_texture)));
            }
            if !e.grad_1d.is_empty() {
                o.push_str(", grad_1d = { ");
                for stp in &e.grad_1d {
                    o.push_str(&format!(
                        "{{ pos = {}, color = {} }}, ",
                        (stp.pos * 1000.0).round() / 1000.0,
                        quote(&stp.color.hex())
                    ));
                }
                o.push('}');
            }
            if let Some(ref g2) = e.grad_2d {
                o.push_str(&format!(
                    ", grad_2d = {{ width = {}, height = {}, falloff_mode = {}, falloff_strength = {}, linear_mixing = {}, points = {{ ",
                    g2.width,
                    g2.height,
                    g2.falloff_mode,
                    (g2.falloff_strength * 1000.0).round() / 1000.0,
                    g2.linear_mixing
                ));
                for pt in &g2.points {
                    o.push_str(&format!(
                        "{{ x = {}, y = {}, color = {}, weight = {} }}, ",
                        (pt.x * 1000.0).round() / 1000.0,
                        (pt.y * 1000.0).round() / 1000.0,
                        quote(&pt.color.hex()),
                        (pt.weight * 1000.0).round() / 1000.0
                    ));
                }
                o.push_str("} }");
            }
            if !e.blocks.is_empty() {
                o += ", blocks = { ";
                for b in &e.blocks {
                    o += &block_text(b);
                    o += ", ";
                }
                o += "}";
            }
            o += " },\n";
        }
        o += "      },\n";
        if !n.blocks.is_empty() {
            o += "      blocks = {\n";
            for b in &n.blocks {
                o += &format!("        {},\n", block_text(b));
            }
            o += "      },\n";
        }
        o += "    },\n";
    }
    o += "  },\n}\n";
    o
}

pub fn save_project(p: &Project) -> bool {
    match std::fs::write(format!("{}/project.lua", p.dir), project_text(p)) {
        Ok(_) => true,
        Err(e) => {
            crate::logf!("не могу записать {}/project.lua: {e}", p.dir);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let d = std::env::temp_dir().join(format!("pn_io_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut p = Project::blank(d.to_str().unwrap(), "т\"ест");
        p.nodes[0].elems.push(Element {
            id: "b".into(),
            ty: ElemType::Button,
            text: "Счёт: {score}".into(),
            press: 0.85,
            x: 10.5,
            ..Default::default()
        });
        p.nodes[0].orient = Some(Orientation::Auto);
        p.vars = vec![
            Var {
                name: "score".into(),
                value: VarValue::Int(0),
            },
            Var {
                name: "speed".into(),
                value: VarValue::Float(1.5),
            },
            Var {
                name: "who".into(),
                value: VarValue::Str("Аня \"x\"".into()),
            },
            Var {
                name: "alive".into(),
                value: VarValue::Bool(true),
            },
        ];
        assert!(save_project(&p));
        let q = load_project(d.to_str().unwrap()).unwrap();
        assert_eq!(q.name, "т\"ест");
        assert_eq!(q.vars, p.vars);
        assert_eq!(q.nodes[0].orient, Some(Orientation::Auto));
        let e = &q.nodes[0].elems[0];
        assert_eq!((e.text.as_str(), e.x), ("Счёт: {score}", 10.5));
        assert!((e.press - 0.85).abs() < 0.001);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn values() {
        assert_eq!(VarValue::parse("12"), VarValue::Int(12));
        assert_eq!(VarValue::parse("1.5"), VarValue::Float(1.5));
        assert_eq!(VarValue::parse("true"), VarValue::Bool(true));
        assert_eq!(VarValue::parse("\"a b\""), VarValue::Str("a b".into()));
        assert_eq!(VarValue::parse("привет"), VarValue::Str("привет".into()));
        assert_eq!(VarValue::Str("x".into()).literal(), "\"x\"");
    }
}
