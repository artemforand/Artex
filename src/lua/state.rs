//! Тонкая обёртка над указателем lua_State.
//!
//! Правило: Rust-функции, вызываемые из Lua, никогда не вызывают ничего, что может
//! сделать longjmp (luaL_error, luaL_check*), пока у них есть живые деструкторы:
//! ошибка возвращается как `Err(String)`, а `lua_error` вызывается в самом конце обёртки.
use super::ffi::*;
use std::ffi::CString;
use std::os::raw::{c_char, c_int};

/// Не владеющий указатель на состояние (можно копировать).
#[derive(Clone, Copy)]
pub struct L(pub *mut lua_State);

/// Владеющее состояние Lua (закрывается при drop).
pub struct Lua {
    pub l: L,
}
unsafe impl Send for Lua {}

impl Default for Lua {
    fn default() -> Self {
        Self::new()
    }
}

impl Lua {
    /// Новое состояние со стандартными библиотеками.
    pub fn new() -> Lua {
        let p = unsafe { luaL_newstate() };
        assert!(!p.is_null(), "не хватило памяти для Lua");
        unsafe { luaL_openlibs(p) };
        Lua { l: L(p) }
    }
    /// Новое состояние без библиотек (для чтения файлов данных).
    pub fn bare() -> Lua {
        let p = unsafe { luaL_newstate() };
        assert!(!p.is_null(), "не хватило памяти для Lua");
        Lua { l: L(p) }
    }
}
impl Drop for Lua {
    fn drop(&mut self) {
        unsafe { lua_close(self.l.0) }
    }
}
impl std::ops::Deref for Lua {
    type Target = L;
    fn deref(&self) -> &L {
        &self.l
    }
}

fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap()
}

impl L {
    pub fn top(self) -> c_int {
        unsafe { lua_gettop(self.0) }
    }
    pub fn set_top(self, n: c_int) {
        unsafe { lua_settop(self.0, n) }
    }
    pub fn pop(self, n: c_int) {
        unsafe { lua_settop(self.0, -n - 1) }
    }
    pub fn ty(self, i: c_int) -> c_int {
        unsafe { lua_type(self.0, i) }
    }
    pub fn is_nil(self, i: c_int) -> bool {
        self.ty(i) <= LUA_TNIL
    }
    pub fn push_nil(self) {
        unsafe { lua_pushnil(self.0) }
    }
    pub fn push_bool(self, b: bool) {
        unsafe { lua_pushboolean(self.0, b as c_int) }
    }
    pub fn push_int(self, n: i64) {
        unsafe { lua_pushinteger(self.0, n) }
    }
    pub fn push_num(self, n: f64) {
        unsafe { lua_pushnumber(self.0, n) }
    }
    pub fn push_str(self, s: &str) {
        unsafe { lua_pushlstring(self.0, s.as_ptr() as *const c_char, s.len()) };
    }
    pub fn push_bytes(self, s: &[u8]) {
        unsafe { lua_pushlstring(self.0, s.as_ptr() as *const c_char, s.len()) };
    }
    pub fn push_value(self, i: c_int) {
        unsafe { lua_pushvalue(self.0, i) }
    }
    pub fn push_fn(self, f: lua_CFunction) {
        unsafe { lua_pushcclosure(self.0, f, 0) }
    }
    /// Функция с одним upvalue — указателем на состояние приложения.
    ///
    /// # Safety
    /// `data` должен оставаться валидным, пока Lua-функция может быть вызвана.
    pub unsafe fn push_fn_with(self, f: lua_CFunction, data: *mut std::ffi::c_void) {
        unsafe {
            lua_pushlightuserdata(self.0, data);
            lua_pushcclosure(self.0, f, 1);
        }
    }
    pub fn new_table(self) {
        unsafe { lua_createtable(self.0, 0, 0) }
    }
    pub fn get_field(self, i: c_int, k: &str) -> c_int {
        unsafe { lua_getfield(self.0, i, cs(k).as_ptr()) }
    }
    pub fn set_field(self, i: c_int, k: &str) {
        unsafe { lua_setfield(self.0, i, cs(k).as_ptr()) }
    }
    pub fn get_global(self, k: &str) -> c_int {
        unsafe { lua_getglobal(self.0, cs(k).as_ptr()) }
    }
    pub fn set_global(self, k: &str) {
        unsafe { lua_setglobal(self.0, cs(k).as_ptr()) }
    }
    pub fn raw_geti(self, i: c_int, n: i64) -> c_int {
        unsafe { lua_rawgeti(self.0, i, n) }
    }
    pub fn raw_seti(self, i: c_int, n: i64) {
        unsafe { lua_rawseti(self.0, i, n) }
    }
    pub fn raw_len(self, i: c_int) -> usize {
        unsafe { lua_rawlen(self.0, i) as usize }
    }
    pub fn register(self, name: &str, f: lua_CFunction) {
        self.push_fn(f);
        self.set_global(name);
    }
    /// # Safety
    /// См. [`Self::push_fn_with`].
    pub unsafe fn register_with(self, name: &str, f: lua_CFunction, data: *mut std::ffi::c_void) {
        self.push_fn_with(f, data);
        self.set_global(name);
    }
    pub fn to_bool(self, i: c_int) -> bool {
        unsafe { lua_toboolean(self.0, i) != 0 }
    }
    /// Строка (или число, превращённое в строку на месте). Для остальных типов — None.
    pub fn to_str(self, i: c_int) -> Option<String> {
        let t = self.ty(i);
        if t != LUA_TSTRING && t != LUA_TNUMBER {
            return None;
        }
        unsafe {
            let mut n = 0usize;
            let p = lua_tolstring(self.0, i, &mut n);
            if p.is_null() {
                return None;
            }
            Some(
                String::from_utf8_lossy(std::slice::from_raw_parts(p as *const u8, n)).into_owned(),
            )
        }
    }
    pub fn to_num(self, i: c_int) -> Option<f64> {
        unsafe {
            if lua_isnumber(self.0, i) == 0 {
                return None;
            }
            let mut ok = 0;
            let v = lua_tonumberx(self.0, i, &mut ok);
            if ok != 0 {
                Some(v)
            } else {
                None
            }
        }
    }
    pub fn is_integer(self, i: c_int) -> bool {
        unsafe { lua_isinteger(self.0, i) != 0 }
    }
    pub fn to_int(self, i: c_int) -> i64 {
        unsafe { lua_tointegerx(self.0, i, std::ptr::null_mut()) }
    }
    pub fn to_userdata(self, i: c_int) -> *mut std::ffi::c_void {
        unsafe { lua_touserdata(self.0, i) }
    }
    /// Только загрузка (без запуска). Режим "t" — только текст.
    pub fn load(self, code: &str, chunk: &str) -> Result<(), String> {
        let name = cs(&format!("={chunk}"));
        let r = unsafe {
            luaL_loadbufferx(
                self.0,
                code.as_ptr() as *const c_char,
                code.len(),
                name.as_ptr(),
                b"t\0".as_ptr() as *const c_char,
            )
        };
        if r == LUA_OK {
            Ok(())
        } else {
            let m = self.to_str(-1).unwrap_or_else(|| "ошибка".into());
            self.pop(1);
            Err(m)
        }
    }
    /// Вызов функции со стека: nargs аргументов, nres результатов.
    pub fn pcall(self, nargs: c_int, nres: c_int) -> Result<(), String> {
        let r = unsafe { lua_pcallk(self.0, nargs, nres, 0, 0, std::ptr::null()) };
        if r == LUA_OK {
            Ok(())
        } else {
            let m = self.to_str(-1).unwrap_or_else(|| "ошибка".into());
            self.pop(1);
            Err(m)
        }
    }
    /// pcall с ограничением числа инструкций (защита от `while true do end`).
    pub fn pcall_guarded(self, nargs: c_int, nres: c_int, limit: c_int) -> Result<(), String> {
        unsafe { lua_sethook(self.0, Some(guard_hook), LUA_MASKCOUNT, limit) };
        let r = self.pcall(nargs, nres);
        unsafe { lua_sethook(self.0, None, 0, 0) };
        r
    }
    pub fn do_string(self, code: &str, chunk: &str) -> Result<(), String> {
        self.load(code, chunk)?;
        self.pcall(0, 0)
    }
    pub fn raise(self, msg: &str) -> c_int {
        self.push_str(msg);
        unsafe { lua_error(self.0) }
    }
    pub fn new_ref(self) -> c_int {
        unsafe { luaL_ref(self.0, LUA_REGISTRYINDEX) }
    }
    pub fn unref(self, r: c_int) {
        unsafe { luaL_unref(self.0, LUA_REGISTRYINDEX, r) }
    }
    pub fn push_ref(self, r: c_int) {
        self.raw_geti(LUA_REGISTRYINDEX, r as i64);
    }
    /// Читаем строковое поле таблицы на вершине стека.
    pub fn field_str(self, k: &str) -> Option<String> {
        self.get_field(-1, k);
        let r = if self.ty(-1) == LUA_TSTRING {
            self.to_str(-1)
        } else {
            None
        };
        self.pop(1);
        r
    }
    pub fn field_num(self, k: &str) -> Option<f64> {
        self.get_field(-1, k);
        let r = if self.ty(-1) == LUA_TNUMBER {
            self.to_num(-1)
        } else {
            None
        };
        self.pop(1);
        r
    }
    pub fn field_bool(self, k: &str) -> Option<bool> {
        self.get_field(-1, k);
        let r = if self.ty(-1) == LUA_TBOOLEAN {
            Some(self.to_bool(-1))
        } else {
            None
        };
        self.pop(1);
        r
    }
    /// Значение для показа пользователю (не вызывает метаметоды, ошибок не бросает).
    pub fn display(self, i: c_int) -> String {
        match self.ty(i) {
            LUA_TNIL | LUA_TNONE => "nil".into(),
            LUA_TBOOLEAN => if self.to_bool(i) { "true" } else { "false" }.into(),
            LUA_TNUMBER => {
                if self.is_integer(i) {
                    self.to_int(i).to_string()
                } else {
                    fmt_float(self.to_num(i).unwrap_or(0.0))
                }
            }
            LUA_TSTRING => self.to_str(i).unwrap_or_default(),
            LUA_TTABLE => "<table>".into(),
            LUA_TFUNCTION => "<function>".into(),
            _ => "<?>".into(),
        }
    }
}

unsafe extern "C" fn guard_hook(l: *mut lua_State, _ar: *mut lua_Debug) {
    // Сообщение кладётся на стек, затем lua_error: живых деструкторов здесь нет.
    let msg = "скрипт завис: слишком долго без wait()";
    lua_pushlstring(l, msg.as_ptr() as *const c_char, msg.len());
    lua_error(l);
}

extern "C" {
    fn snprintf(buf: *mut c_char, n: usize, fmt: *const c_char, ...) -> c_int;
}

/// Как tostring() для чисел с плавающей точкой в Lua ("%.14g", плюс ".0" у целых).
pub fn fmt_float(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let mut buf = [0 as c_char; 64];
    let n = unsafe {
        snprintf(
            buf.as_mut_ptr(),
            buf.len(),
            b"%.14g\0".as_ptr() as *const c_char,
            f,
        )
    };
    let s: String = buf[..n.max(0) as usize]
        .iter()
        .map(|&c| c as u8 as char)
        .collect();
    if s.bytes().all(|b| b.is_ascii_digit() || b == b'-') {
        format!("{s}.0")
    } else {
        s
    }
}
