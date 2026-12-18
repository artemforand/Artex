//! Отдельная «виртуальная машина» редактора: хранит начальные значения глобальных
//! переменных проекта, чтобы `{score}` в тексте сразу показывало значение.
//! Доступна и из потока приложения, и из Java (превью в диалоге ввода).
use super::interp::Interp;
use super::play::apply_vars;
use crate::lua::Lua;
use crate::scene::Var;
use std::sync::Mutex;

struct Vm {
    lua: Lua,
    interp: Interp,
}

static VM: Mutex<Option<Vm>> = Mutex::new(None);

fn build(vars: &[Var]) -> Vm {
    let lua = Lua::new();
    apply_vars(lua.l, vars);
    Vm { lua, interp: Interp::default() }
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

/// Текст с подставленными значениями.
pub fn render(text: &str) -> String {
    with(|vm| {
        let l = vm.lua.l;
        // переменная, которой ещё нет (например `load` — встроенная функция Lua), в редакторе показывается как 0
        vm.interp.render(l, text).replace("<function>", "0")
    })
}

/// Текущее значение переменной для показа.
pub fn value_of(name: &str) -> String {
    with(|vm| {
        let l = vm.lua.l;
        vm.interp.eval(l, name).unwrap_or_else(|| "nil".into())
    })
}
