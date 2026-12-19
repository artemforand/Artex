//! Отдельная «виртуальная машина» редактора: хранит начальные значения глобальных
//! и локальных переменных проекта, таблиц из скриптов и свойств элементов сцены,
//! чтобы `{score}`, `{player.hp}`, `{inv[1]}` и формулы `50 + 10 + score - 103`
//! сразу вычислялись в редакторе.
use super::interp::Interp;
use super::play::apply_vars;
use crate::lua::{Lua, L};
use crate::scene::{Element, Var};
use std::sync::Mutex;

struct Vm {
    lua: Lua,
    interp: Interp,
}

static VM: Mutex<Option<Vm>> = Mutex::new(None);

fn install_helpers(lua: &Lua) {
    let _ = lua.do_string(
        r#"
        math.round = math.round or function(x)
            if x >= 0 then return math.floor(x + 0.5) else return math.ceil(x - 0.5) end
        end
        math.clamp = math.clamp or function(v, lo, hi)
            if v < lo then return lo elseif v > hi then return hi else return v end
        end
        math.lerp = math.lerp or function(a, b, t)
            return a + (b - a) * t
        end
        screen = screen or { w = 720, h = 1280 }
        _PN_ELEMS = _PN_ELEMS or {}
        function ready(id)
            local e = _PN_ELEMS[id]
            if e == nil then error("нет объекта «" .. tostring(id) .. "»", 0) end
            return e
        end
        "#,
        "=editor_helpers",
    );
}

/// Таблица `self` / объекта: те же поля, что у элемента в скрипте (прозрачность 0..1, как в запуске).
fn push_elem_table(l: L, e: &Element, alpha_percent: bool) {
    l.new_table();
    let nums: [(&str, f64); 14] = [
        ("x", e.x as f64),
        ("y", e.y as f64),
        ("w", e.w as f64),
        ("h", e.h as f64),
        ("width", e.w as f64),
        ("height", e.h as f64),
        ("scale", e.scale_x as f64),
        ("scale_x", e.scale_x as f64),
        ("scale_y", e.scale_y as f64),
        ("rotation", e.rotation as f64),
        (
            "alpha",
            if alpha_percent {
                (e.alpha * 100.0) as f64
            } else {
                e.alpha as f64
            },
        ),
        ("value", e.value as f64),
        ("max_value", e.max_value as f64),
        ("z_index", e.z_index as f64),
    ];
    for (k, v) in nums {
        l.push_num(v);
        l.set_field(-2, k);
    }
    l.push_num(e.font_size as f64);
    l.set_field(-2, "font_size");
    l.push_str(&e.text);
    l.set_field(-2, "text");
    l.push_bool(e.visible);
    l.set_field(-2, "visible");
}

fn set_self(l: L, e: Option<&Element>, alpha_percent: bool) {
    match e {
        Some(e) => push_elem_table(l, e, alpha_percent),
        None => l.push_nil(),
    }
    l.set_global("self");
}

fn build(vars: &[Var]) -> Vm {
    let lua = Lua::new();
    install_helpers(&lua);
    apply_vars(lua.l, vars);
    Vm {
        lua,
        interp: Interp::default(),
    }
}

fn with<R>(f: impl FnOnce(&mut Vm) -> R) -> R {
    let mut g = VM.lock().unwrap_or_else(|e| e.into_inner());
    let vm = g.get_or_insert_with(|| build(&[]));
    f(vm)
}

/// Задать набор переменных (после любого их изменения).
pub fn set_vars(vars: &[Var]) {
    let mut g = VM.lock().unwrap_or_else(|e| e.into_inner());
    *g = Some(build(vars));
}

/// Задать глобальные и локальные переменные текущей ноды для предпросмотра `{n_...}`.
pub fn set_all_vars(vars: &[Var], node_vars: &[Var]) {
    let mut g = VM.lock().unwrap_or_else(|e| e.into_inner());
    let vm = build(vars);
    apply_vars(vm.lua.l, node_vars);
    *g = Some(vm);
}

/// Загрузить элементы текущей сцены (как таблицы `id = { x = ..., y = ..., w = ..., h = ... }`)
/// и безопасные табличные объявления из Lua-скриптов сцены для предпросмотра `{t.k}` и формул.
pub fn set_scene_context(elems: &[Element], lua_snippets: &[String]) {
    with(|vm| {
        let l = vm.lua.l;
        let mut reg = String::from("_PN_ELEMS = {}\n");
        for e in elems {
            if e.id.is_empty() {
                continue;
            }
            push_elem_table(l, e, false);
            l.set_global(&e.id);
            reg.push_str(&format!("_PN_ELEMS[{:?}] = rawget(_G, {:?})\n", e.id, e.id));
        }
        let _ = l.do_string(&reg, "=elems");
        // Выполняем только верхнеуровневые присваивания таблиц/чисел/строк из скриптов, не вызывая API движка
        for code in lua_snippets {
            let mut filtered = String::new();
            for line in code.lines() {
                let t = line.trim();
                if t.starts_with("--") || t.is_empty() {
                    continue;
                }
                if t.starts_with("local ") || t.contains("ready(") || t.contains("function") {
                    continue;
                }
                if t.contains('=')
                    && (t.contains('{')
                        || t.chars()
                            .next()
                            .is_some_and(|c| c.is_alphabetic() || c == '_'))
                {
                    filtered.push_str(line);
                    filtered.push('\n');
                }
            }
            if !filtered.is_empty() {
                let pre = crate::lua::pp::preprocess(&filtered);
                if l.load(&pre, "=scene_tables").is_ok() {
                    let _ = l.pcall_guarded(0, 0, 50_000);
                }
            }
        }
    });
}

/// Текст с подставленными значениями.
pub fn render(text: &str) -> String {
    with(|vm| {
        let l = vm.lua.l;
        // переменная, которой ещё нет (например `load` — встроенная функция Lua), в редакторе показывается как 0
        vm.interp.render(l, text).replace("<function>", "0")
    })
}

/// Текущее значение переменной или выражения для показа.
pub fn value_of(name: &str) -> String {
    with(|vm| {
        let l = vm.lua.l;
        vm.interp.eval(l, name).unwrap_or_else(|| "nil".into())
    })
}

/// Вычислить числовую формулу в контексте редактора (поддерживает переменные, таблицы, функции math.*,
/// а также короткие префиксы `*2`, `/2`, `+10` от `old`).
pub fn eval_number(old: f32, expr: &str, self_el: Option<&Element>) -> Result<f32, String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err("Пустая формула".into());
    }
    let normalized = trimmed.replace(',', ".");
    let full = if normalized.starts_with(['*', '/', '+']) {
        format!("({old}){normalized}")
    } else {
        normalized
    };
    with(|vm| {
        let l = vm.lua.l;
        set_self(l, self_el, true);
        let code = format!("return ({})", crate::lua::pp::preprocess(&full));
        l.load(&code, "=formula")?;
        l.pcall_guarded(0, 1, 100_000)?;
        let res = if let Some(n) = l.to_num(-1) {
            if n.is_finite() {
                Ok(n as f32)
            } else {
                Err("Некорректное число (NaN/Inf)".into())
            }
        } else if l.ty(-1) == crate::lua::ffi::LUA_TBOOLEAN {
            Ok(if l.to_bool(-1) { 1.0 } else { 0.0 })
        } else {
            let got = l.display(-1);
            Err(format!("Ожидалось число, получено: {got}"))
        };
        l.pop(1);
        res
    })
}

/// Вычислить произвольное Lua-выражение в редакторе (возвращает текст или ошибку).
pub fn eval_preview(expr: &str, self_el: Option<&Element>) -> Result<String, String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err("Пустая формула".into());
    }
    let clean = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    with(|vm| {
        let l = vm.lua.l;
        set_self(l, self_el, false);
        let code = format!("return {}", crate::lua::pp::preprocess(clean));
        l.load(&code, "=formula")?;
        l.pcall_guarded(0, 1, 100_000)?;
        let out = super::interp::format_lua_value(l, -1, 0);
        l.pop(1);
        Ok(out)
    })
}
