//! Приложение: список проектов, редактор сцены, запуск. Экраны «Добавить», «Переменные»
//! и «Файлы» живут в соседних модулях.
mod add;
pub mod blocks_ui;
pub mod console;
pub mod devices;
pub mod docs;
pub mod files;
pub mod formula_editor;
pub mod godot_picker;
pub mod inspector;
pub mod ui;
pub mod vars_screen;

use crate::core::types::{Color, Orientation, Rect};
use crate::gfx::image::ImageCache;
use crate::gfx::{Canvas, Font};
use crate::platform::{Ev, Platform, Request};
use crate::scene::io::{load_project, save_project};
use crate::scene::res;
use crate::scene::{ElemType, Element, Node, Project, Var, VarValue};
use crate::script::editor_vm;
use crate::script::play::Play;
use ui::{Ui, THEME};

pub const FONT: &[u8] = include_bytes!("../../assets/fonts/font.ttf");

mod projects;

const SYS_FONTS: &[(&str, &str, &[&str])] = &[
    (
        "sys:sans",
        "Roboto (Обычный)",
        &[
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/DroidSans.ttf",
        ],
    ),
    (
        "sys:bold",
        "Roboto Жирный",
        &[
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/DroidSans-Bold.ttf",
        ],
    ),
    (
        "sys:serif",
        "Serif (С засечками)",
        &[
            "/system/fonts/NotoSerif-Regular.ttf",
            "/system/fonts/DroidSerif-Regular.ttf",
        ],
    ),
    (
        "sys:mono",
        "Mono (Моноширинный)",
        &[
            "/system/fonts/DroidSansMono.ttf",
            "/system/fonts/RobotoMono-Regular.ttf",
            "/system/fonts/CutiveMono.ttf",
        ],
    ),
    (
        "sys:light",
        "Roboto Тонкий",
        &[
            "/system/fonts/Roboto-Light.ttf",
            "/system/fonts/Roboto-Thin.ttf",
        ],
    ),
    (
        "sys:cond",
        "Roboto Узкий",
        &[
            "/system/fonts/RobotoCondensed-Bold.ttf",
            "/system/fonts/RobotoCondensed-Regular.ttf",
        ],
    ),
];

pub fn font_label(spec: &str) -> String {
    if spec.is_empty() {
        return "По умолчанию".into();
    }
    for &(k, label, _) in SYS_FONTS {
        if spec == k {
            return label.into();
        }
    }
    spec.rsplit('/').next().unwrap_or(spec).to_string()
}

fn load_font_spec(dir: &str, spec: &str) -> Option<Font> {
    if spec.is_empty() {
        return None;
    }
    for &(k, _, paths) in SYS_FONTS {
        if spec == k {
            for &p in paths {
                if let Ok(bytes) = std::fs::read(p) {
                    let f = Font::load(bytes);
                    if f.ok() {
                        return Some(f);
                    }
                }
            }
            return None;
        }
    }
    let rel = res::rel(spec);
    let full = format!("{dir}/{rel}");
    let bytes = std::fs::read(full).ok()?;
    let f = Font::load(bytes);
    if f.ok() {
        Some(f)
    } else {
        None
    }
}

/// Выполняет `f` с подставленным шрифтом `spec` (пусто или не найден — текущий шрифт холста).
fn with_font<R>(
    cv: &mut Canvas,
    fonts: &mut std::collections::HashMap<String, Option<Font>>,
    dir: &str,
    spec: &str,
    f: impl FnOnce(&mut Canvas) -> R,
) -> R {
    if spec.is_empty() {
        return f(cv);
    }
    if !fonts.contains_key(spec) {
        fonts.insert(spec.to_string(), load_font_spec(dir, spec));
    }
    match fonts.get_mut(spec).and_then(Option::take) {
        Some(mut ft) => {
            cv.swap_font(&mut ft);
            let r = f(cv);
            cv.swap_font(&mut ft);
            fonts.insert(spec.to_string(), Some(ft));
            r
        }
        None => f(cv),
    }
}

fn rich_width(
    cv: &mut Canvas,
    fonts: &mut std::collections::HashMap<String, Option<Font>>,
    dir: &str,
    text: &str,
    st: &crate::gfx::rich::Style,
    fs: f32,
) -> f32 {
    let sz = fs * st.mul();
    match &st.font {
        Some(spec) => with_font(cv, fonts, dir, spec, |cv| cv.text_width(text, sz)),
        None => cv.text_width(text, sz),
    }
}

fn collect_ttf(base: &str, cur: &str, out: &mut Vec<String>) {
    let dir = if cur.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{cur}")
    };
    if let Ok(rd) = std::fs::read_dir(dir) {
        for it in rd.flatten() {
            let name = it.file_name().to_string_lossy().to_string();
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            let rel = if cur.is_empty() {
                name.clone()
            } else {
                format!("{cur}/{name}")
            };
            if it.file_type().map_or(false, |t| t.is_dir()) {
                collect_ttf(base, &rel, out);
            } else if name.to_lowercase().ends_with(".ttf") {
                out.push(rel);
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Geo {
    pub w: f32,
    pub h: f32,
    pub wide: bool,
    pub top: f32,
    pub left: Rect,
    pub right: Rect,
    pub view: Rect,
    pub vw: f32,
    pub vh: f32,
    pub s: f32,
    pub ox: f32,
    pub oy: f32,
    /// Растяжение сцены при повороте экрана в режиме «Авто» (иначе 1).
    pub sx: f32,
    pub sy: f32,
    /// Центральная колонка для списков и форм: на планшете строки не растягиваются на весь экран.
    pub cx: f32,
    pub cw: f32,
}

#[derive(Clone)]
pub struct UndoSnap {
    pub sig: String,
    pub nodes: Vec<Node>,
    pub vars: Vec<Var>,
    pub text_rules: String,
    pub cur: String,
    pub sel: Option<usize>,
}

/// Куда поставить новый узел (x, y) и какой провод к нему подключить (узел, пин, выход?).
pub type BpSpawn = (f32, f32, Option<(u32, u8, bool)>);

pub struct App {
    pub root: String,
    pub dir: String,
    pub message: String,
    pub doomed: String,
    pub proj_sel: String,
    proj_query: String,
    proj_filter: u8,
    menu_t: f32,
    menu_seen: f64,
    sheet_t: f32,
    sheet_key: String,
    dlg_t: f32,
    pub note_start: f64,
    win_scr: u8,
    win_t: f32,
    win_close: bool,
    win_snap: Vec<u32>,
    proj_cache: std::collections::HashMap<std::path::PathBuf, projects::Card>,
    pub pr: Project,
    pub menu: bool,
    pub scroll_m: f32,
    pub last: f64,
    pub cur: String,
    pub editing: String,
    pub sel: Option<usize>,
    pub corner: Option<usize>,
    pub drag: bool,
    pub num: Option<NumEdit>,
    pub docs_open: bool,
    pub console_open: bool,
    pub scroll_con: f32,
    pub con_h: f32,
    pub con_n: usize,
    pub play_con: bool,
    pub con_filter: u8,
    pub con_ptr: Option<i32>,
    pub con_err_seen: usize,
    pub con_cache: console::ConCache,
    pub con_err_at_start: usize,
    kb_open: bool,
    docs_tab: usize,
    scroll_docs: f32,
    injected: Option<String>,
    pub playing: bool,
    pub gx: f32,
    pub gy: f32,
    pub scroll_l: f32,
    pub scroll_r: f32,
    pub guide_x: f32,
    pub guide_y: f32,
    pub palette: String,
    pub g: Geo,
    pub last_auto_size: (f32, f32),
    pub note_text: String,
    pub note_until: f64,
    pub now: f64,
    pub dt: f32,
    pub ui: Ui,
    pub cv: Canvas,
    pub play: Box<Play>,
    pub images: ImageCache,
    // файлы
    pub files: bool,
    pub fdirty: bool,
    pub fdir: String,
    pub fsel: String,
    pub fdoomed: String,
    pub fpick: String,
    pub fplaying: String,
    pub scroll_f: f32,
    pub flist: Vec<files::Entry>,
    pub ffilter: u8,
    pub fhist: Vec<String>,
    pub fhist_i: usize,
    pub ffav: Vec<String>,
    pub ftarget: String,
    // «Добавить» и «Переменные»
    pub add_open: bool,
    pub add_t: f32,
    pub scroll_a: f32,
    pub vars_open: bool,
    pub scroll_v: f32,
    pub var_doomed: Option<usize>,
    pub var_edit: Option<usize>,
    pub insp_open: bool,
    pub corners_open: bool,
    pub right_h: f32,
    pub clipboard: Option<Element>,
    /// Мировые координаты скопированного элемента и id ноды, откуда он взят.
    pub clipboard_src: (f32, f32, String),
    pub blocks_open: bool,
    pub blocks_picker: bool,
    pub bp_docs_open: bool,
    pub scroll_bp_docs: f32,
    pub scroll_b: f32,
    pub blocks_h: f32,
    pub block_edit: Option<(usize, u8)>,
    pub blk_pick: Option<(usize, u8, u8)>,
    pub scroll_bp: f32,
    pub bp_h: f32,
    pub blk_drag: Option<usize>,
    pub bp_pan: (f32, f32),
    pub bp_zoom: f32,
    pub bp_drag: Option<blocks_ui::BpDrag>,
    pub bp_key: String,
    pub bp_ptrs: Vec<(i32, f32, f32)>,
    pub bp_pinch: Option<(f32, f32, f32)>,
    pub bp_multi: bool,
    pub bp_press_t: f64,
    /// Окно «информация о блоке» (удержание): (id узла на холсте, вид блока).
    pub bp_info: Option<(Option<u32>, crate::scene::blocks::BlockKind)>,
    /// Узел, у которого нажали ✕ один раз (второй тап в течение 3 с удаляет).
    pub bp_del_arm: Option<(u32, f64)>,
    /// Куда поставить новый узел и какой провод к нему подключить.
    pub bp_spawn: Option<BpSpawn>,
    pub blk_press: Option<(usize, f64)>,
    pub scroll_res: f32,
    pub res_dir: String,
    pub res_dirs: Vec<String>,
    pub res_list: Vec<String>,
    pub res_dirty: bool,
    pub res_clip: Option<String>,
    pub tree_drag: Option<usize>,
    /// Зум и сдвиг сцены в редакторе (щипок двумя пальцами).
    pub ez: f32,
    pub pan: (f32, f32),
    pub base_s: f32,
    pub ptrs: Vec<(i32, f32, f32)>,
    pub pinching: bool,
    pub pinch_prev: Option<(f32, f32, f32)>,
    pub pan_drag: Option<(f32, f32)>,
    pub hold_start: f64,
    pub hold_kind: u8,
    pub hold_idx: usize,
    pub hold_fired: bool,
    pub ctx_menu: Option<(u8, usize, f32, f32)>,
    pub scroll_i: f32,
    pub insp_h: f32,
    pub top_menu_open: bool,
    pub top_menu_just_opened: bool,
    pub proj_settings_open: bool,
    pub scroll_ps: f32,
    pub ps_h: f32,
    pub open_tabs: Vec<String>,
    pub scroll_tabs: f32,
    pub last_tab_cur: String,
    pub node_pick_mode: u8,
    pub scroll_np: f32,
    pub np_h: f32,
    pub fonts: std::collections::HashMap<String, Option<Font>>,
    pub font_pick: bool,
    /// Если задано — выбор шрифта относится к правилу стиля текста с этим номером, а не к элементу.
    pub rule_font: Option<usize>,
    pub rule_proj: bool,
    pub scroll_fp: f32,
    pub fp_h: f32,
    pub insp_sec: u32,
    pub standalone: bool,
    pub busy_until: f64,
    pub undo_stack: Vec<UndoSnap>,
    pub redo_stack: Vec<UndoSnap>,
    pub undo_cur: Option<UndoSnap>,
    pub pending: Vec<Request>,
    pub formula: Option<formula_editor::FormulaState>,
    pub godot_pick: Option<godot_picker::GodotPickerState>,
    pub new_proj_open: bool,
    pub new_proj_type: u8,
    pub py_status: String,
    pub py_busy: bool,
    pub bot_running: bool,
    pub bot_screen: bool,
    pub bot_logs: Vec<String>,
    /// Прокрутка журнала на экране бота (px от верха) и «прилипание» к последней строке.
    pub bot_scroll: f32,
    pub bot_follow: bool,
    /// В запуске игры спрятаны кнопка «⋮» и консоль (возврат — кнопкой «Назад»).
    pub hud_hidden: bool,
    /// Что сейчас запущено в фоне: папка бота или путь к .py (нужно, чтобы повторное «Запустить» не перезапускало работающий бот).
    pub bot_key: String,
    /// Предпросмотр на другом устройстве (индекс в devices::DEVICES, 0 — настоящий экран). Не сохраняется.
    pub preview_dev: usize,
    /// Повернуть устройство в альбомную ориентацию (для проектов с авто-ориентацией).
    pub preview_rot: bool,
    /// Положение кнопки «⋮» (левый верхний угол, px; NaN — по умолчанию), открыто ли меню, идёт ли перетаскивание.
    pub dev_pos: (f32, f32),
    pub dev_menu: bool,
    pub dev_drag: bool,
    pub py_ext: String,
}

impl App {
    pub fn new(root: &str) -> App {
        let font = Font::load(FONT.to_vec());
        let mut app = App {
            root: root.to_string(),
            dir: String::new(),
            message: String::new(),
            doomed: String::new(),
            proj_sel: String::new(),
            proj_query: String::new(),
            proj_filter: 0,
            menu_t: 0.0,
            menu_seen: 0.0,
            sheet_t: 0.0,
            sheet_key: String::new(),
            dlg_t: 0.0,
            note_start: 0.0,
            win_scr: 0,
            win_t: 1.0,
            win_close: false,
            win_snap: Vec::new(),
            proj_cache: Default::default(),
            pr: Project::blank("", ""),
            menu: true,
            scroll_m: 0.0,
            last: 0.0,
            cur: "node1".into(),
            editing: String::new(),
            sel: None,
            corner: None,
            drag: false,
            num: None,
            docs_open: false,
            console_open: false,
            scroll_con: 0.0,
            con_h: 0.0,
            con_n: 0,
            play_con: false,
            con_filter: 0,
            con_ptr: None,
            con_err_seen: 0,
            con_cache: Default::default(),
            con_err_at_start: 0,
            kb_open: false,
            docs_tab: 0,
            scroll_docs: 0.0,
            injected: None,
            playing: false,
            gx: 0.0,
            gy: 0.0,
            scroll_l: 0.0,
            scroll_r: 0.0,
            guide_x: -1.0,
            guide_y: -1.0,
            palette: String::new(),
            g: Geo::default(),
            last_auto_size: (0.0, 0.0),
            note_text: String::new(),
            note_until: 0.0,
            now: 0.0,
            dt: 0.0,
            ui: Ui::new(),
            cv: Canvas::new(font),
            play: Play::new(),
            images: ImageCache::default(),
            files: false,
            fdirty: true,
            fdir: String::new(),
            fsel: String::new(),
            fdoomed: String::new(),
            fpick: String::new(),
            fplaying: String::new(),
            scroll_f: 0.0,
            ffilter: 0,
            fhist: Vec::new(),
            fhist_i: 0,
            ffav: Vec::new(),
            flist: Vec::new(),
            ftarget: String::new(),
            add_open: false,
            add_t: 0.0,
            scroll_a: 0.0,
            vars_open: false,
            scroll_v: 0.0,
            var_doomed: None,
            var_edit: None,
            insp_open: false,
            corners_open: false,
            right_h: 0.0,
            clipboard: None,
            clipboard_src: (0.0, 0.0, String::new()),
            blocks_open: false,
            blocks_picker: false,
            bp_docs_open: false,
            scroll_bp_docs: 0.0,
            scroll_b: 0.0,
            blocks_h: 0.0,
            block_edit: None,
            blk_pick: None,
            scroll_bp: 0.0,
            bp_h: 0.0,
            blk_drag: None,
            bp_pan: (16.0, 90.0),
            bp_zoom: 1.0,
            bp_drag: None,
            bp_key: String::new(),
            bp_ptrs: Vec::new(),
            bp_pinch: None,
            bp_multi: false,
            bp_press_t: 0.0,
            bp_info: None,
            bp_del_arm: None,
            bp_spawn: None,
            blk_press: None,
            scroll_res: 0.0,
            res_dir: String::new(),
            res_dirs: Vec::new(),
            res_list: Vec::new(),
            res_dirty: true,
            res_clip: None,
            tree_drag: None,
            ez: 1.0,
            pan: (0.0, 0.0),
            base_s: 1.0,
            ptrs: Vec::new(),
            pinching: false,
            pinch_prev: None,
            pan_drag: None,
            hold_start: 0.0,
            hold_kind: 0,
            hold_idx: 0,
            hold_fired: false,
            ctx_menu: None,
            scroll_i: 0.0,
            insp_h: 0.0,
            top_menu_open: false,
            top_menu_just_opened: false,
            proj_settings_open: false,
            scroll_ps: 0.0,
            ps_h: 0.0,
            open_tabs: vec!["node1".into()],
            scroll_tabs: 0.0,
            last_tab_cur: String::new(),
            node_pick_mode: 0,
            scroll_np: 0.0,
            np_h: 0.0,
            fonts: std::collections::HashMap::new(),
            font_pick: false,
            rule_font: None,
            rule_proj: false,
            scroll_fp: 0.0,
            fp_h: 0.0,
            insp_sec: 0b0110_1001,
            standalone: false,
            busy_until: 0.0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_cur: None,
            pending: Vec::new(),
            formula: None,
            godot_pick: None,
            new_proj_open: false,
            new_proj_type: 0,
            py_status: String::new(),
            py_busy: false,
            bot_running: false,
            bot_screen: false,
            bot_logs: Vec::new(),
            bot_scroll: 0.0,
            bot_follow: true,
            hud_hidden: false,
            bot_key: String::new(),
            preview_dev: 0,
            preview_rot: false,
            dev_pos: (f32::NAN, f32::NAN),
            dev_menu: false,
            dev_drag: false,
            py_ext: String::new(),
        };
        let standalone_proj = format!("{root}/project");
        if std::path::Path::new(&format!("{standalone_proj}/.standalone")).exists()
            && std::path::Path::new(&format!("{standalone_proj}/project.lua")).exists()
        {
            app.open(&standalone_proj);
            if !app.menu {
                app.standalone = true;
                app.playing = true;
                let start = app.pr.start.clone();
                app.con_err_at_start = crate::core::log::error_count();
                app.play.start(&app.pr, &start);
            }
        }
        app
    }

    pub fn note(&mut self, m: &str) {
        self.note_text = m.to_string();
        self.note_until = self.now + 2.8;
        self.note_start = self.now;
    }
    pub fn at(&self, rel: &str) -> String {
        if rel.is_empty() {
            self.dir.clone()
        } else {
            format!("{}/{rel}", self.dir)
        }
    }
    fn make_snap(&self) -> UndoSnap {
        UndoSnap {
            sig: format!(
                "{:?}|{:?}|{}",
                self.pr.nodes, self.pr.vars, self.pr.text_rules
            ),
            nodes: self.pr.nodes.clone(),
            vars: self.pr.vars.clone(),
            text_rules: self.pr.text_rules.clone(),
            cur: self.cur.clone(),
            sel: self.sel,
        }
    }
    fn apply_snap(&mut self, snap: UndoSnap) {
        self.pr.nodes = snap.nodes.clone();
        self.pr.vars = snap.vars.clone();
        self.pr.text_rules = snap.text_rules.clone();
        if self.pr.find(&snap.cur).is_some() {
            self.cur = snap.cur.clone();
        }
        let max_el = self
            .pr
            .nodes
            .get(self.node_idx())
            .map_or(0, |n| n.elems.len());
        self.sel = snap.sel.filter(|&i| i < max_el);
        self.drag = false;
        self.undo_cur = Some(snap);
        self.pr.editor_cur = self.cur.clone();
        self.pr.editor_tabs = self.open_tabs.clone();
        save_project(&self.pr);
        self.sync_editor_vars();
    }
    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            if let Some(cur) = self.undo_cur.take() {
                if self.redo_stack.len() >= 50 {
                    self.redo_stack.remove(0);
                }
                self.redo_stack.push(cur);
            }
            self.apply_snap(prev);
            self.note("Отменено");
        }
    }
    pub fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            if let Some(cur) = self.undo_cur.take() {
                if self.undo_stack.len() >= 50 {
                    self.undo_stack.remove(0);
                }
                self.undo_stack.push(cur);
            }
            self.apply_snap(next);
            self.note("Возвращено");
        }
    }
    pub fn save(&mut self) {
        self.pr.editor_cur = self.cur.clone();
        self.pr.editor_tabs = self.open_tabs.clone();
        save_project(&self.pr);
        for n in &self.pr.nodes {
            self.ensure_node_dir(n);
        }
        let snap = self.make_snap();
        if let Some(prev) = self.undo_cur.take() {
            if prev.sig != snap.sig {
                if self.undo_stack.len() >= 50 {
                    self.undo_stack.remove(0);
                }
                self.undo_stack.push(prev);
                self.redo_stack.clear();
            }
        }
        self.undo_cur = Some(snap);
    }
    pub fn ask(&mut self, what: &str, title: &str, value: &str, live: bool) {
        if self.formula.is_none() && formula_editor::is_formula_field(what) {
            self.open_formula_editor(what, title, value, false);
            return;
        }
        let text = matches!(what, "text" | "id" | "parent");
        let num = matches!(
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
        ) || what.starts_with("radius_");
        if let (true, false, Some(sel)) = (num || text, self.insp_open, self.sel) {
            self.num = Some(NumEdit {
                what: what.into(),
                old: value.into(),
                buf: None,
                sel,
            });
            self.kb_open = true;
            // палец сейчас на этой строке — по нему и считаем, насколько поднять экран
            let bottom = (self.ui.p.y + 24.0 * self.ui.u) / self.g.h.max(1.0);
            let mode = if text { "text" } else { "num" };
            self.pending.push(Request::Inline {
                mode,
                value: value.into(),
                bottom,
            });
            return;
        }
        self.editing = what.to_string();
        self.pending.push(Request::Text {
            title: title.into(),
            value: value.into(),
            live,
        });
    }
    pub fn ask_code(&mut self, what: &str, title: &str, value: &str, lang: &str) {
        self.editing = what.to_string();
        let vars = self.pr.var_names();
        self.pending.push(Request::Code {
            title: title.into(),
            value: value.into(),
            lang: lang.into(),
            vars,
        });
    }
    pub fn instance_params(&self, el: &Element) -> Vec<(String, bool)> {
        let globals = self.pr.var_names();
        self.pr
            .nodes
            .iter()
            .find(|n| n.id == el.source || n.name == el.source)
            .map(|n| n.template_params(&globals))
            .unwrap_or_default()
    }
    pub fn node_exports(&self, node: &Node) -> Vec<crate::lua::pp::ExportVar> {
        let mut out = crate::scene::blocks::parse_block_exports(&node.blocks);
        if !node.script.is_empty() {
            if let Ok(code) = std::fs::read_to_string(self.at(&res::rel(&node.script))) {
                for ev in crate::lua::pp::parse_exports(&code) {
                    if let Some(ex) = out.iter_mut().find(|v| v.name == ev.name) {
                        *ex = ev;
                    } else {
                        out.push(ev);
                    }
                }
            }
        }
        out
    }
    pub fn instance_exports(&self, el: &Element) -> Vec<crate::lua::pp::ExportVar> {
        let Some(src_node) = self
            .pr
            .nodes
            .iter()
            .find(|n| n.id == el.source || n.name == el.source)
        else {
            return Vec::new();
        };
        self.node_exports(src_node)
    }
    fn set_override(&mut self, ni: usize, sel: usize, key: &str, val: &str) {
        let ovs = &mut self.pr.nodes[ni].elems[sel].overrides;
        ovs.retain(|(k, _)| k != key);
        if !val.trim().is_empty() {
            ovs.push((key.to_string(), val.to_string()));
        }
    }
    pub fn ask_pick_sys(&mut self, what: &str) {
        self.editing = what.to_string();
        self.pending.push(Request::Pick {
            dir: self.dir.clone(),
            images_dir: self.pr.paths.images.clone(),
        });
    }
    pub fn ask_pick(&mut self, what: &str) {
        self.fpick = what.to_string();
        self.fdir = if what == "script" {
            self.pr.paths.scripts.clone()
        } else {
            self.pr.paths.images.clone()
        };
        self.fsel.clear();
        self.fdirty = true;
        self.scroll_f = 0.0;
        self.fhist.clear();
        self.ffilter = match what {
            "script" => 3,
            "sound_el" => 2,
            _ => 1,
        };
        self.files = true;
    }
    pub fn ask_pick_font(&mut self) {
        self.editing = "font_import".to_string();
        self.pending.push(Request::Pick {
            dir: self.dir.clone(),
            images_dir: ":font".into(),
        });
    }
    pub fn sync_editor_vars(&self) {
        let ni = self.node_idx();
        let nvars: Vec<Var> = self
            .pr
            .nodes
            .get(ni)
            .map(|n| {
                n.collected_local_vars()
                    .into_iter()
                    .map(|(v, _)| v)
                    .collect()
            })
            .unwrap_or_default();
        editor_vm::set_all_vars(&self.pr.vars, &nvars);
        if let Some(node) = self.pr.nodes.get(ni) {
            let mut snippets: Vec<String> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(self.at(&self.pr.paths.scripts)) {
                let mut files: Vec<_> = rd
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "lua"))
                    .collect();
                files.sort();
                for f in files {
                    if let Ok(code) = std::fs::read_to_string(&f) {
                        snippets.push(code);
                    }
                }
            }
            if !node.script.is_empty() {
                if let Ok(code) = std::fs::read_to_string(self.at(&res::rel(&node.script))) {
                    snippets.push(code);
                }
            }
            if !node.blocks.is_empty() {
                snippets.push(crate::scene::blocks::compile(&node.blocks));
            }
            editor_vm::set_scene_context(&node.elems, &snippets);
        }
    }
    pub fn vars_changed(&mut self) {
        self.save();
        self.sync_editor_vars();
    }
    pub fn open_node_tab(&mut self, id: &str) {
        if !self.open_tabs.iter().any(|t| t == id) {
            self.open_tabs.push(id.to_string());
        }
        self.cur = id.to_string();
        self.sel = None;
        self.scroll_l = 0.0;
        self.scroll_r = 0.0;
        self.last_auto_size = (0.0, 0.0);
        self.sync_editor_vars();
        self.save();
    }

    pub fn ensure_node_dir(&self, n: &Node) {
        let tsene_rel = self.pr.node_tsene_rel(n);
        let full = self.at(&tsene_rel);
        if let Some(par) = std::path::Path::new(&full).parent() {
            let _ = std::fs::create_dir_all(par);
        }
        // Удаляем старую пустую папку ноды, если внутри нет файлов
        let _ = std::fs::remove_dir(self.at(&self.pr.node_dir_rel(&n.name)));
        let txt = format!(
            "-- PocketNodes scene\nreturn {{ id = {:?}, name = {:?}, elems = {} }}\n",
            n.id,
            n.name,
            n.elems.len()
        );
        let _ = std::fs::write(&full, txt);
    }
    pub fn copy_elem(&mut self, ni: usize, sel: usize) {
        let el = self.pr.nodes[ni].elems[sel].clone();
        let (wx, wy) = self.pr.nodes[ni].world_pos(sel);
        self.clipboard_src = (wx, wy, self.pr.nodes[ni].id.clone());
        self.note(&format!("Скопировано: {}", el.id));
        self.clipboard = Some(el);
    }

    pub fn paste_elem(&mut self, ni: usize) {
        let Some(mut el) = self.clipboard.clone() else {
            self.note("Буфер пуст");
            return;
        };
        let (src_wx, src_wy, src_node) = self.clipboard_src.clone();
        let n = &mut self.pr.nodes[ni];
        el.id = n.copy_id(&el.id);
        // x/y у вложенного элемента — относительно родителя. Если такого родителя в этой ноде нет,
        // иначе элемент «съедет» в левый верх: переводим в мировые координаты и снимаем родителя.
        if !el.parent.is_empty() && (src_node != n.id || n.find(&el.parent).is_none()) {
            el.parent.clear();
            el.x = src_wx;
            el.y = src_wy;
        }
        // в той же ноде сдвигаем на 12, чтобы копия не лежала точно поверх оригинала; в другой ноде — на то же место
        if src_node == n.id {
            el.x += 12.0;
            el.y += 12.0;
        }
        let name = el.id.clone();
        n.elems.push(el);
        self.sel = Some(n.elems.len() - 1);
        self.scroll_r = 0.0;
        self.save();
        self.note(&format!("Вставлено: {name}"));
    }

    pub fn delete_node(&mut self, ni: usize) {
        if self.pr.nodes.len() < 2 {
            self.note("Нельзя удалить единственную ноду");
            return;
        }
        let rem_id = self.pr.nodes[ni].id.clone();
        let rem_tsene = self.pr.node_tsene_rel(&self.pr.nodes[ni]);
        let _ = std::fs::remove_file(self.at(&rem_tsene));
        self.open_tabs.retain(|t| t != &rem_id);
        self.pr.nodes.remove(ni);
        if self.pr.find(&self.pr.start).is_none() {
            self.pr.start = self.pr.nodes[0].id.clone();
        }
        self.open_node_tab(&self.pr.start.clone());
        self.res_dirty = true;
        self.save();
    }

    pub fn move_elem_next_node(&mut self, ni: usize, sel: usize) {
        if self.pr.nodes.len() < 2 {
            return;
        }
        let target_ni = (ni + 1) % self.pr.nodes.len();
        let mut el = self.pr.nodes[ni].elems.remove(sel);
        if self.pr.nodes[target_ni].find(&el.id).is_some() {
            el.id = self.pr.nodes[target_ni].copy_id(&el.id);
        }
        let target_name = self.pr.nodes[target_ni].name.clone();
        let target_id = self.pr.nodes[target_ni].id.clone();
        self.pr.nodes[target_ni].elems.push(el);
        self.cur = target_id;
        self.sel = Some(self.pr.nodes[target_ni].elems.len() - 1);
        self.scroll_r = 0.0;
        self.save();
        self.note(&format!("Перенесено в {target_name}"));
    }

    pub fn node_idx(&self) -> usize {
        self.pr.find_idx(&self.cur).unwrap_or(0)
    }

    /// Скрипт ноды: res/scripts/<нода>.lua, скрипт элемента: res/scripts/<нода>_<id>.lua
    fn script_rel(&self, n: &Node, e: Option<&Element>) -> String {
        match e {
            None => format!("{}/{}.lua", self.pr.paths.scripts, n.name),
            Some(e) => format!("{}/{}_{}.lua", self.pr.paths.scripts, n.name, e.id),
        }
    }

    /// Файл или папка переехали (to пусто = удалены): поправить ссылки в проекте.
    pub fn fix_refs(&mut self, from: &str, to: &str) {
        let hit = |r: &str| r == from || r.starts_with(&format!("{from}/"));
        for n in self.pr.nodes.iter_mut() {
            let r = res::rel(&n.script);
            if !n.script.is_empty() && hit(&r) {
                n.script = if to.is_empty() {
                    String::new()
                } else {
                    format!("{to}{}", &r[from.len()..])
                };
            }
            for e in n.elems.iter_mut() {
                let r = res::rel(&e.script);
                if !e.script.is_empty() && hit(&r) {
                    e.script = if to.is_empty() {
                        String::new()
                    } else {
                        format!("{to}{}", &r[from.len()..])
                    };
                }
                if e.ty == ElemType::Image {
                    let r = res::rel(&e.text);
                    let r = if r.contains('/') {
                        r
                    } else {
                        res::join(&self.pr.paths.images, &r)
                    };
                    if hit(&r) && !to.is_empty() {
                        e.text = res::res_path(&format!("{to}{}", &r[from.len()..]));
                    }
                }
            }
        }
    }

    fn blank_name() -> String {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("project{}", t % 1000)
    }

    /// Читает картинки проекта заранее, чтобы не подгружать их с диска посреди анимации.
    /// Берутся картинки элементов, а также файлы, названные в блоках «Сменить текстуру» и в строках Lua-скриптов
    /// (`"res/images/hero2.png"`), чтобы смена текстуры в игре не вызывала подвисания.
    pub fn preload_images(&mut self) {
        // своя загрузка с полосой: заранее ничего не читаем, иначе полосе нечего показывать
        let own = self.pr.nodes.iter().any(|n| {
            n.blocks
                .iter()
                .chain(n.elems.iter().flat_map(|e| e.blocks.iter()))
                .any(|b| {
                    b.kind == crate::scene::blocks::BlockKind::LoadRes
                        || b.a.contains("load_resources")
                })
                || std::iter::once(&n.script)
                    .chain(n.elems.iter().map(|e| &e.script))
                    .any(|sc| {
                        !sc.is_empty()
                            && std::fs::read_to_string(self.at(&res::rel(sc)))
                                .is_ok_and(|t| t.contains("load_resources"))
                    })
        });
        if own {
            return;
        }
        let mut rels: Vec<String> = self
            .pr
            .nodes
            .iter()
            .flat_map(|n| n.elems.iter())
            .filter(|e| e.ty == ElemType::Image)
            .map(|e| self.pr.img_rel(&e.text))
            .collect();
        let mut sources: Vec<String> = Vec::new();
        for n in &self.pr.nodes {
            for b in n
                .blocks
                .iter()
                .chain(n.elems.iter().flat_map(|e| e.blocks.iter()))
            {
                if b.kind == crate::scene::blocks::BlockKind::SetTexture {
                    rels.push(self.pr.img_rel(b.a.trim()));
                }
                if b.kind == crate::scene::blocks::BlockKind::RunLua {
                    sources.push(b.a.clone());
                }
            }
            for sc in std::iter::once(&n.script).chain(n.elems.iter().map(|e| &e.script)) {
                if !sc.is_empty() {
                    if let Ok(t) = std::fs::read_to_string(self.at(&res::rel(sc))) {
                        sources.push(t);
                    }
                }
            }
        }
        for src in &sources {
            rels.extend(png_literals(src).into_iter().map(|r| self.pr.img_rel(&r)));
        }
        rels.sort();
        rels.dedup();
        for r in rels {
            if res::safe(&r) {
                let p = self.at(&r);
                self.images.get(&p);
            }
        }
    }

    pub(super) fn is_py_project(&self) -> bool {
        !self.dir.is_empty() && std::path::Path::new(&format!("{}/bot.json", self.dir)).exists()
    }

    pub(super) fn push_bot_log(&mut self, line: &str) {
        if self.bot_logs.len() >= 3000 {
            self.bot_logs.remove(0);
        }
        self.bot_logs.push(line.to_string());
    }

    /// Путь внешнего .py, к которому привязан проект (файл `pyext.txt` в папке проекта).
    pub(super) fn py_link(dir: &str) -> Option<String> {
        if dir.is_empty() {
            return None;
        }
        let raw = std::fs::read_to_string(format!("{dir}/pyext.txt")).ok()?;
        let t = raw.trim();
        if t.is_empty() {
            None
        } else {
            Some(t.to_string())
        }
    }

    /// Файл .py, выбранный в памяти устройства, становится проектом в менеджере:
    /// создаётся папка-ссылка (project.lua + bot.json + pyext.txt), сам файл остаётся на месте.
    pub(super) fn register_py_ext(&mut self, py: &str) {
        let stem = std::path::Path::new(py)
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let stem: String = stem
            .chars()
            .map(|c| if c == '/' || c == '\\' { '_' } else { c })
            .collect();
        let stem = if stem.is_empty() || stem.starts_with('.') {
            "script".to_string()
        } else {
            stem
        };
        let mut name = stem.clone();
        let mut n = 2;
        loop {
            let d = format!("{}/{name}", self.root);
            match Self::py_link(&d) {
                // уже сохранённая ссылка на этот же файл — ничего не создаём
                Some(l) if l == py => return,
                _ => {}
            }
            if !std::path::Path::new(&d).exists() {
                break;
            }
            name = format!("{stem}_{n}");
            n += 1;
        }
        let path = format!("{}/{name}", self.root);
        if std::fs::create_dir_all(&path).is_err() {
            self.note("Не удалось сохранить проект");
            return;
        }
        let mut blank = Project::blank(&path, &name);
        blank.orientation = Orientation::Portrait;
        save_project(&blank);
        let _ = std::fs::write(
            format!("{path}/bot.json"),
            "{\"type\":\"external_py\"}\n",
        );
        let _ = std::fs::write(format!("{path}/pyext.txt"), py);
        self.note("Сохранено в проектах");
    }

    pub(super) fn start_bot(&mut self) {
        self.ui.consume_click();
        // проект-ссылка на .py из памяти устройства: запускаем сам файл, а не bot.py
        if let Some(link) = Self::py_link(&self.dir) {
            self.py_ext = link;
            self.run_py_ext();
            return;
        }
        self.py_ext.clear();
        if self.bot_running && self.bot_key == self.dir {
            // бот уже работает в фоне (например, приложение закрыли и открыли снова): просто показываем экран
            self.bot_screen = true;
            self.playing = true;
            self.drag = false;
            return;
        }
        self.bot_key = self.dir.clone();
        self.bot_logs.clear();
        self.bot_follow = true;
        self.bot_logs.push("Запуск бота...".into());
        self.bot_running = true;
        self.bot_screen = true;
        self.playing = true;
        self.drag = false;
        self.pending.push(Request::Python {
            action: "bot_start".into(),
            arg: String::new(),
            dir: self.dir.clone(),
        });
    }

    pub(super) fn stop_bot(&mut self) {
        self.ui.consume_click();
        if self.bot_running {
            self.bot_logs.push("Бот остановлен".into());
        }
        self.bot_running = false;
        self.bot_screen = false;
        self.playing = false;
        self.pending.push(Request::Python {
            action: "bot_stop".into(),
            arg: String::new(),
            dir: String::new(),
        });
    }

    /// Запуск .py по системному пути: рабочая папка = папка файла (как в Pydroid 3).
    pub(super) fn run_py_ext(&mut self) {
        let path = self.py_ext.clone();
        let p = std::path::Path::new(&path);
        if !p.is_file() {
            self.note("Файл не найден");
            return;
        }
        let dir = p
            .parent()
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_default();
        let name = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        self.ui.consume_click();
        if self.bot_running && self.bot_key == path {
            self.bot_screen = true;
            self.playing = true;
            self.drag = false;
            return;
        }
        self.bot_key = path.clone();
        self.check_py_entry(&dir, &name);
        self.bot_logs.clear();
        self.bot_follow = true;
        self.bot_logs.push(format!("Запуск: {path}"));
        self.bot_logs.push(format!("Рабочая папка: {dir}"));
        self.bot_running = true;
        self.bot_screen = true;
        self.playing = true;
        self.drag = false;
        self.pending.push(Request::Python {
            action: "run".into(),
            arg: path,
            dir,
        });
    }

    fn edit_py_entry(&mut self) {
        self.cv.reset_clip();
        if !self.py_ext.is_empty() {
            let code = std::fs::read_to_string(&self.py_ext).unwrap_or_default();
            let name = std::path::Path::new(&self.py_ext)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            self.ask_code("py_ext_edit", &name, &code, "txt");
        } else if !self.dir.is_empty() {
            let code =
                std::fs::read_to_string(format!("{}/bot.py", self.dir)).unwrap_or_default();
            self.ask_code("py_bot", "bot.py", &code, "txt");
        }
    }

    fn draw_bot_screen(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.identity();
        self.cv.reset_clip();
        self.cv.clear(THEME.bg);
        let top_pad = 32.0 * u;
        let hdr_h = 50.0 * u;
        self.cv
            .fill_rect(0.0, 0.0, w, top_pad + hdr_h, THEME.panel, 0.0);
        let status = match (self.bot_running, self.py_ext.is_empty()) {
            (true, true) => "Telegram-бот: работает в фоне",
            (false, true) => "Telegram-бот: остановлен",
            (true, false) => "Python: выполняется в фоне",
            (false, false) => "Python: остановлен",
        };
        let scol = if self.bot_running {
            THEME.ok
        } else {
            THEME.danger
        };
        self.ui.label(
            &mut self.cv,
            Rect::new(16.0 * u, top_pad, w - 32.0 * u, hdr_h),
            status,
            16.0 * u,
            scol,
            0,
        );
        let code_r = Rect::new(w - 92.0 * u, top_pad + 8.0 * u, 76.0 * u, hdr_h - 16.0 * u);
        if self
            .ui
            .button(&mut self.cv, code_r, "Код", 0, true, 13.0 * u)
        {
            self.ui.consume_click();
            self.edit_py_entry();
        }
        let btn_h = 48.0 * u;
        let btn_r = Rect::new(16.0 * u, h - btn_h - 76.0 * u, w - 32.0 * u, btn_h);
        let log_top = top_pad + hdr_h + 12.0 * u;
        let log_h = (btn_r.y - log_top - 12.0 * u).max(40.0 * u);
        self.cv.fill_rect(
            12.0 * u,
            log_top,
            w - 24.0 * u,
            log_h,
            Color::rgb(0x131118),
            12.0 * u,
        );
        self.cv
            .set_clip(16.0 * u, log_top + 6.0 * u, w - 32.0 * u, log_h - 12.0 * u);
        let lh = 22.0 * u;
        // длинные строки переносим, а не сжимаем до нечитаемого размера
        let text_w = w - 40.0 * u;
        let mut rows: Vec<(String, Color)> = Vec::new();
        for line in self.bot_logs.iter() {
            let col = if line.starts_with("ERR:") || line.contains("Ошибка") {
                THEME.danger
            } else if line.starts_with(">>") {
                THEME.ok
            } else if line.starts_with("<<") {
                Color::rgb(0x9ecbff)
            } else {
                THEME.text
            };
            for piece in wrap_text(&mut self.cv, line, 12.5 * u, text_w) {
                rows.push((piece, col));
            }
        }
        // прокрутка пальцем; пока палец внизу списка — журнал сам едет за новыми строками
        let view = Rect::new(12.0 * u, log_top, w - 24.0 * u, log_h);
        let content_h = rows.len() as f32 * lh + 16.0 * u;
        let max_scroll = (content_h - log_h).max(0.0);
        if self.bot_follow {
            self.bot_scroll = max_scroll;
        }
        self.ui.scroll(view, &mut self.bot_scroll, content_h);
        self.bot_follow = self.bot_scroll >= max_scroll - 2.0 * u;
        self.cv
            .set_clip(16.0 * u, log_top + 6.0 * u, w - 32.0 * u, log_h - 12.0 * u);
        let first = ((self.bot_scroll / lh).floor().max(0.0)) as usize;
        let last = (((self.bot_scroll + log_h) / lh).ceil() as usize + 1).min(rows.len());
        for i in first..last {
            let (line, col) = &rows[i];
            let r = Rect::new(
                20.0 * u,
                log_top + 8.0 * u + i as f32 * lh - self.bot_scroll,
                text_w,
                lh,
            );
            self.ui.label(&mut self.cv, r, line, 12.5 * u, *col, 0);
        }
        // полоса прокрутки
        if max_scroll > 0.0 {
            let th = (log_h * log_h / content_h).max(24.0 * u).min(log_h);
            let ty = log_top + (log_h - th) * (self.bot_scroll / max_scroll);
            self.cv.fill_rect(
                w - 18.0 * u,
                ty,
                3.0 * u,
                th,
                Color::rgba(0xffffff, 70),
                1.5 * u,
            );
        }
        self.cv.reset_clip();
        if self.bot_running {
            let half = (btn_r.w - 10.0 * u) * 0.5;
            let bg_r = Rect::new(btn_r.x, btn_r.y, half, btn_r.h);
            let stop_r = Rect::new(btn_r.x + half + 10.0 * u, btn_r.y, half, btn_r.h);
            if self
                .ui
                .button(&mut self.cv, bg_r, "В фоне", 1, true, 14.5 * u)
            {
                self.ui.consume_click();
                self.bot_screen = false;
                self.playing = false;
            }
            if self
                .ui
                .button(&mut self.cv, stop_r, "Остановить", 2, true, 14.5 * u)
            {
                self.ui.consume_click();
                self.stop_bot();
            }
        } else {
            let half = (btn_r.w - 10.0 * u) * 0.5;
            let run_r = Rect::new(btn_r.x, btn_r.y, half, btn_r.h);
            let close_r = Rect::new(btn_r.x + half + 10.0 * u, btn_r.y, half, btn_r.h);
            if self
                .ui
                .button(&mut self.cv, run_r, "Запустить", 1, true, 14.5 * u)
            {
                self.ui.consume_click();
                if self.py_ext.is_empty() {
                    self.start_bot();
                } else {
                    self.run_py_ext();
                }
            }
            if self
                .ui
                .button(&mut self.cv, close_r, "Закрыть", 0, true, 14.5 * u)
            {
                self.ui.consume_click();
                self.bot_screen = false;
                self.playing = false;
            }
        }
    }

    fn map_py_import(name: &str) -> Option<&str> {
        match name {
            "os" | "sys" | "re" | "json" | "time" | "math" | "io" | "random" | "datetime"
            | "logging" | "asyncio" | "typing" | "pathlib" | "collections" | "functools"
            | "itertools" | "subprocess" | "threading" | "hashlib" | "base64" | "sqlite3"
            | "urllib" | "http" | "ssl" | "socket" | "csv" | "xml" | "html" | "email" | "copy"
            | "enum" | "abc" | "dataclasses" | "decimal" | "fractions" | "statistics"
            | "struct" | "zlib" | "zipfile" | "tarfile" | "shutil" | "tempfile" | "glob"
            | "argparse" | "configparser" | "traceback" | "inspect" | "warnings" | "unittest"
            | "queue" | "contextlib" | "signal" | "platform" | "uuid" | "string" => None,
            "telebot" => Some("pyTelegramBotAPI"),
            "PIL" => Some("pillow"),
            "bs4" => Some("beautifulsoup4"),
            "yaml" => Some("PyYAML"),
            "dotenv" => Some("python-dotenv"),
            "cv2" => Some("opencv-python"),
            "sklearn" => Some("scikit-learn"),
            other => Some(other),
        }
    }

    fn check_py_requirements(&mut self, path: &str) {
        if let Some(link) = Self::py_link(path) {
            let lp = std::path::Path::new(&link);
            let dir = lp
                .parent()
                .map(|d| d.to_string_lossy().to_string())
                .unwrap_or_default();
            let name = lp
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            self.check_py_entry(&dir, &name);
            return;
        }
        self.check_py_entry(path, "bot.py");
    }

    fn check_py_entry(&mut self, path: &str, entry: &str) {
        let mut deps: Vec<String> = Vec::new();
        let req_path = format!("{path}/requirements.txt");
        if let Ok(raw) = std::fs::read_to_string(req_path) {
            for line in raw.lines() {
                let t = line.trim();
                if t.is_empty() || t.starts_with('#') {
                    continue;
                }
                let name = t
                    .split(|c: char| matches!(c, '=' | '>' | '<' | '~' | '!' | '[' | ';' | ' '))
                    .next()
                    .unwrap_or("")
                    .trim();
                if !name.is_empty() && !deps.iter().any(|d| d.eq_ignore_ascii_case(name)) {
                    deps.push(name.to_string());
                }
            }
        }
        let bot_path = format!("{path}/{entry}");
        if let Ok(code) = std::fs::read_to_string(bot_path) {
            for line in code.lines() {
                let t = line.trim();
                let raw_mod = if let Some(rest) = t.strip_prefix("import ") {
                    rest.split(',').next().unwrap_or("").trim()
                } else if let Some(rest) = t.strip_prefix("from ") {
                    rest.split_whitespace().next().unwrap_or("").trim()
                } else {
                    ""
                };
                let root_mod = raw_mod.split('.').next().unwrap_or("").trim();
                if !root_mod.is_empty()
                    && root_mod
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    if let Some(pkg) = Self::map_py_import(root_mod) {
                        if !deps.iter().any(|d| d.eq_ignore_ascii_case(pkg)) {
                            deps.push(pkg.to_string());
                        }
                    }
                }
            }
        }
        if deps.is_empty() {
            return;
        }
        let key = deps.join(",");
        let stamp_path = format!("{path}/py_libs/.installed");
        if std::fs::read_to_string(stamp_path)
            .ok()
            .as_deref()
            .map(str::trim)
            == Some(key.as_str())
        {
            return;
        }
        self.py_busy = true;
        self.py_status = "Скачивание библиотек...".into();
        self.pending.push(Request::Python {
            action: "libs".into(),
            arg: key,
            dir: path.to_string(),
        });
    }

    pub fn open(&mut self, path: &str) {
        match load_project(path) {
            Err(e) => self.message = e,
            Ok(p) => {
                let _ = std::fs::create_dir_all(format!("{path}/{}", p.paths.nodes));
                let _ = std::fs::create_dir_all(format!("{path}/{}", p.paths.images));
                let _ = std::fs::create_dir_all(format!("{path}/{}", p.paths.sounds));
                let _ = std::fs::create_dir_all(format!("{path}/{}", p.paths.scripts));
                self.pr = p;
                self.dir = path.to_string();
                let mut tabs: Vec<String> = self
                    .pr
                    .editor_tabs
                    .iter()
                    .filter(|id| self.pr.find(id).is_some())
                    .cloned()
                    .collect();
                let cur = if !self.pr.editor_cur.is_empty()
                    && self.pr.find(&self.pr.editor_cur).is_some()
                {
                    self.pr.editor_cur.clone()
                } else {
                    self.pr.start.clone()
                };
                if !tabs.iter().any(|id| id == &cur) {
                    tabs.push(cur.clone());
                }
                self.cur = cur;
                self.open_tabs = tabs;
                self.node_pick_mode = 0;
                self.font_pick = false;
                self.menu = false;
                self.message.clear();
                self.files = false;
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.undo_cur = Some(self.make_snap());
                self.add_open = false;
                self.vars_open = false;
                self.insp_open = false;
                self.top_menu_open = false;
                self.top_menu_just_opened = false;
                self.proj_settings_open = false;
                self.blocks_open = false;
                self.corners_open = false;
                self.ctx_menu = None;
                self.formula = None;
                self.godot_pick = None;
                self.tree_drag = None;
                self.res_dir.clear();
                self.check_py_requirements(path);
                self.scroll_res = 0.0;
                self.res_dirty = true;
                self.sel = None;
                self.fdir.clear();
                self.fsel.clear();
                self.fdirty = true;
                self.images.forget();
                let nodes = self.pr.nodes.clone();
                nodes.iter().for_each(|n| self.ensure_node_dir(n));
                self.sync_editor_vars();
                self.preload_images();
            }
        }
    }

    /// Сетка редактора (как в Godot): тонкие линии каждые 40 единиц сцены, жирнее каждая пятая.
    fn draw_grid(&mut self) {
        let g = self.g;
        let step = 40.0 * g.s;
        if step < 6.0 {
            return;
        }
        let c1 = Color::rgb(0xffffff).alpha(0.035);
        let c2 = Color::rgb(0xffffff).alpha(0.07);
        let mut k = ((g.view.x - g.ox) / step).floor() as i32;
        loop {
            let x = g.ox + k as f32 * step;
            if x > g.view.x + g.view.w {
                break;
            }
            self.cv.fill_rect(
                x,
                g.view.y,
                1.0,
                g.view.h,
                if k % 5 == 0 { c2 } else { c1 },
                0.0,
            );
            k += 1;
        }
        let mut k = ((g.view.y - g.oy) / step).floor() as i32;
        loop {
            let y = g.oy + k as f32 * step;
            if y > g.view.y + g.view.h {
                break;
            }
            self.cv.fill_rect(
                g.view.x,
                y,
                g.view.w,
                1.0,
                if k % 5 == 0 { c2 } else { c1 },
                0.0,
            );
            k += 1;
        }
    }

    /// Ориентация сейчас: у запущенной игры или у текущей ноды (если задана), иначе у проекта.
    pub fn eff_orientation(&self) -> Orientation {
        if self.bot_screen {
            return Orientation::Portrait;
        }
        if self.playing {
            return self.play.orientation();
        }
        self.pr.nodes[self.node_idx()]
            .orient
            .unwrap_or(self.pr.orientation)
    }

    /// Соотношение сторон сцены — всегда как у экрана (или выбранного устройства предпросмотра).
    pub fn scene_ratio(&self, o: Orientation) -> f32 {
        let _ = o;
        let (dw, dh) = if self.sim_active() {
            self.dev_wh(o)
        } else {
            (self.cv.w as f32, self.cv.h as f32)
        };
        dw.max(dh) / dw.min(dh).max(1.0)
    }

    fn orient_size(&self, o: Orientation) -> (f32, f32) {
        let ratio = self.scene_ratio(o);
        let land = o == Orientation::Landscape || (o == Orientation::Auto && self.g.wide);
        if land {
            (360.0 * ratio, 360.0)
        } else {
            (360.0, 360.0 * ratio)
        }
    }

    pub fn set_project_orientation(&mut self, next: Orientation) {
        let old_proj = self.pr.orientation;
        if old_proj == next {
            return;
        }
        self.pr.orientation = next;
        let (ow, oh) = self.orient_size(old_proj);
        let (nw, nh) = self.orient_size(next);
        for n in &mut self.pr.nodes {
            if n.orient.is_none() {
                crate::scene::model::adapt_node_orientation(n, ow, oh, nw, nh);
            }
        }
        self.last_auto_size = (0.0, 0.0);
        self.save();
    }

    pub fn set_node_orientation(&mut self, ni: usize, next: Option<Orientation>) {
        let old_eff = self.pr.nodes[ni].orient.unwrap_or(self.pr.orientation);
        self.pr.nodes[ni].orient = next;
        let new_eff = self.pr.nodes[ni].orient.unwrap_or(self.pr.orientation);
        let (ow, oh) = self.orient_size(old_eff);
        let (nw, nh) = self.orient_size(new_eff);
        crate::scene::model::adapt_node_orientation(&mut self.pr.nodes[ni], ow, oh, nw, nh);
        self.last_auto_size = (0.0, 0.0);
        self.save();
    }

    fn compute_geo(&mut self) {
        let (w, h) = (self.cv.w as f32, self.cv.h as f32);
        let u = self.ui.u;
        let wide = w > h;
        let top = (if wide { 44.0 * u } else { 88.0 * u }) + 32.0 * u;
        let side = (w * 0.2).clamp(130.0 * u, 240.0 * u);
        let panel_h = (h * 0.38).clamp(220.0 * u, 420.0 * u);
        let left = if wide {
            Rect::new(0.0, top, side, h - top)
        } else {
            Rect::new(0.0, h - panel_h, w / 2.0, panel_h)
        };
        let right = if wide {
            Rect::new(w - side, top, side, h - top)
        } else {
            Rect::new(w / 2.0, left.y, w / 2.0, left.h)
        };
        let o = self.eff_orientation();
        let sim = self.sim_active();
        let view = if self.playing {
            if sim {
                self.preview_view(w, h, o)
            } else {
                Rect::new(0.0, 0.0, w, h)
            }
        } else if wide {
            Rect::new(side, top, w - 2.0 * side, h - top)
        } else {
            Rect::new(0.0, top, w, left.y - top)
        };
        let ratio = self.scene_ratio(o);
        let auto_wide = if sim {
            let (dw, dh) = self.dev_wh(o);
            dw > dh
        } else {
            wide
        };
        let land = o == Orientation::Landscape || (o == Orientation::Auto && auto_wide);
        let (vw, vh) = if land {
            (360.0 * ratio, 360.0)
        } else {
            (360.0, 360.0 * ratio)
        };
        let (sx, sy) = (1.0, 1.0);
        let base = (view.w / vw).min(view.h / vh) * if self.playing { 1.0 } else { 0.94 };
        self.base_s = base;
        let (s, ox, oy) = if self.playing {
            (
                base,
                view.x + (view.w - vw * base) / 2.0,
                view.y + (view.h - vh * base) / 2.0,
            )
        } else {
            let s = base * self.ez;
            (
                s,
                view.x + (view.w - vw * s) / 2.0 + self.pan.0,
                view.y + (view.h - vh * s) / 2.0 + self.pan.1,
            )
        };
        let cw = w.min(560.0 * u);
        self.g = Geo {
            w,
            h,
            wide,
            top,
            left,
            right,
            view,
            vw,
            vh,
            s,
            ox,
            oy,
            sx,
            sy,
            cx: (w - cw) * 0.5,
            cw,
        };
    }

    /// Не даём унести сцену за пределы экрана: хотя бы 40 px сцены остаются в окне.
    fn clamp_pan(&mut self) {
        let g = self.g;
        let s = self.base_s * self.ez;
        let m = 40.0 * self.ui.u;
        let cx = (g.view.w - g.vw * s) / 2.0;
        let cy = (g.view.h - g.vh * s) / 2.0;
        // ox = view.x + cx + pan.0 должен лежать в [view.x + m - vw*s, view.x + view.w - m]
        self.pan.0 = self.pan.0.clamp(m - g.vw * s - cx, g.view.w - m - cx);
        self.pan.1 = self.pan.1.clamp(m - g.vh * s - cy, g.view.h - m - cy);
    }

    /// Щипок двумя пальцами: масштаб по расстоянию, сдвиг по середине; точка сцены под пальцами остаётся на месте.
    fn pinch_step(&mut self) {
        if self.ptrs.len() < 2 {
            return;
        }
        let (a, b) = (self.ptrs[0], self.ptrs[1]);
        let d = (a.1 - b.1).hypot(a.2 - b.2).max(1.0);
        let (cx, cy) = ((a.1 + b.1) / 2.0, (a.2 + b.2) / 2.0);
        if let Some((pd, pcx, pcy)) = self.pinch_prev {
            let g = self.g;
            let old_s = self.base_s * self.ez;
            let old_ox = g.view.x + (g.view.w - g.vw * old_s) / 2.0 + self.pan.0;
            let old_oy = g.view.y + (g.view.h - g.vh * old_s) / 2.0 + self.pan.1;
            let new_ez = (self.ez * d / pd.max(1.0)).clamp(0.3, 8.0);
            let new_s = self.base_s * new_ez;
            let nox = cx - (pcx - old_ox) * new_s / old_s;
            let noy = cy - (pcy - old_oy) * new_s / old_s;
            self.ez = new_ez;
            self.pan = (
                nox - (g.view.x + (g.view.w - g.vw * new_s) / 2.0),
                noy - (g.view.y + (g.view.h - g.vh * new_s) / 2.0),
            );
            self.clamp_pan();
        }
        self.pinch_prev = Some((d, cx, cy));
    }

    fn zoom_btn_rect(&self) -> Rect {
        let u = self.ui.u;
        let v = self.g.view;
        Rect::new(
            v.x + v.w - 64.0 * u - 6.0 * u,
            v.y + 6.0 * u,
            64.0 * u,
            30.0 * u,
        )
    }

    /// Рисует экран-список в центральной колонке: на планшете он не растягивается на весь экран.
    fn in_column(&mut self, f: impl FnOnce(&mut App)) {
        let g = self.g;
        if g.cw >= g.w - 1.0 {
            f(self);
            return;
        }
        self.cv.reset_clip();
        self.cv
            .fill_rect(0.0, 0.0, g.w, g.h, Color::rgb(0x0c0a10), 0.0);
        let p = self.ui.p;
        self.ui.p.x = p.x - g.cx;
        self.ui.p.px = p.px - g.cx;
        self.ui.p.sx = p.sx - g.cx;
        self.g.w = g.cw;
        self.cv.set_shift(g.cx);
        f(self);
        self.cv.set_shift(0.0);
        self.cv.reset_clip();
        self.g.w = g.w;
        self.ui.p.x = p.x;
        self.ui.p.px = p.px;
        self.ui.p.sx = p.sx;
        let line = Color::rgb(0x2b2830);
        self.cv.fill_rect(g.cx - 1.0, 0.0, 1.0, g.h, line, 0.0);
        self.cv.fill_rect(g.cx + g.cw, 0.0, 1.0, g.h, line, 0.0);
    }

    fn overlay_open(&self) -> bool {
        self.docs_open
            || self.console_open
            || self.menu
            || self.playing
            || self.files
            || self.add_open
            || self.vars_open
            || self.insp_open
            || self.proj_settings_open
            || self.node_pick_mode != 0
            || self.font_pick
            || self.blocks_open
            || !self.palette.is_empty()
            || self.formula.is_some()
            || self.godot_pick.is_some()
            || self.ctx_menu.is_some()
            || self.top_menu_open
    }

    fn handle_events(&mut self, pf: &mut dyn Platform) {
        let g = self.g;
        let u = self.ui.u;
        while let Some(raw_ev) = pf.poll() {
            self.busy_until = self.now + 0.5;
            let ev = match raw_ev {
                Ev::Touch(id, act, x, y) => {
                    // экран бота — обычный интерфейс, а не игра: касания идут в кнопки
                    if self.playing && !self.menu && !self.bot_screen {
                        if self.con_route(id, act, x, y) {
                            continue;
                        }
                        self.play
                            .touch(id, act, (x - g.ox) / g.s / g.sx, (y - g.oy) / g.s / g.sy);
                        continue;
                    }
                    if self.blocks_open
                        && !self.blocks_picker
                        && self.blk_pick.is_none()
                        && self.num.is_none()
                    {
                        if self.bp_touch(id, act, x, y) {
                            continue;
                        }
                    } else {
                        self.bp_ptrs.clear();
                        self.bp_multi = false;
                    }
                    if !self.overlay_open() {
                        match act {
                            0 => {
                                if g.view.contains(x, y) || !self.ptrs.is_empty() {
                                    self.ptrs.retain(|p| p.0 != id);
                                    self.ptrs.push((id, x, y));
                                }
                            }
                            2 => {
                                if let Some(p) = self.ptrs.iter_mut().find(|p| p.0 == id) {
                                    p.1 = x;
                                    p.2 = y;
                                }
                            }
                            _ => self.ptrs.retain(|p| p.0 != id),
                        }
                        if self.ptrs.len() >= 2 {
                            if !self.pinching {
                                self.pinching = true;
                                self.hold_kind = 0;
                                self.pinch_prev = None;
                                self.pan_drag = None;
                                self.corner = None;
                                if self.drag {
                                    self.save();
                                }
                                self.drag = false;
                                self.guide_x = -1.0;
                                self.guide_y = -1.0;
                                self.ui.up(-1000.0, -1000.0);
                            }
                            self.pinch_step();
                            continue;
                        }
                        if self.pinching {
                            // после щипка оставшийся палец не двигает элементы, пока не отпустят все
                            self.pinch_prev = None;
                            if self.ptrs.is_empty() {
                                self.pinching = false;
                            }
                            continue;
                        }
                    } else {
                        self.ptrs.clear();
                        self.pinching = false;
                    }
                    if id != 0 {
                        continue;
                    }
                    match act {
                        0 => Ev::Down(x, y),
                        2 => Ev::Move(x, y),
                        _ => Ev::Up(x, y),
                    }
                }
                other => other,
            };
            match ev {
                Ev::Touch(..) => {}
                Ev::Down(x, y) => {
                    let (vx, vy) = ((x - g.ox) / g.s, (y - g.oy) / g.s);
                    self.ui.down(x, y);
                    if self.playing && !self.menu && !self.bot_screen && self.con_hit(x, y) {
                        self.con_ptr = Some(-1);
                        continue;
                    }
                    if self.num.is_some() {
                        self.commit_field();
                        if g.view.contains(x, y) {
                            continue;
                        }
                    }
                    if self.playing && !self.menu && !self.bot_screen {
                        self.play.press(vx / g.sx, vy / g.sy);
                    }
                    if self.overlay_open() || !g.view.contains(x, y) {
                        continue;
                    }
                    if (self.ez != 1.0 || self.pan != (0.0, 0.0))
                        && self.zoom_btn_rect().contains(x, y)
                    {
                        continue;
                    }
                    let ni = self.node_idx();
                    self.corner = None;
                    if let Some(sel) = self.sel {
                        let node = &self.pr.nodes[ni];
                        let (wx, wy, ew, eh) = node.vis_rect(sel);
                        let min_dim = (ew * g.s).min(eh * g.s);
                        let c_rad = (15.0 * u).min(min_dim * 0.28).max(6.0 * u);
                        let center_r =
                            Rect::new(wx + ew * 0.22, wy + eh * 0.22, ew * 0.56, eh * 0.56);
                        if !center_r.contains(vx, vy)
                            && ew * g.s >= 22.0 * u
                            && eh * g.s >= 22.0 * u
                        {
                            for c in 0..4 {
                                let (cx, cy) =
                                    (wx + (c & 1) as f32 * ew, wy + (c >> 1) as f32 * eh);
                                if (vx - cx).hypot(vy - cy) * g.s < c_rad {
                                    self.corner = Some(c);
                                }
                            }
                        }
                    }
                    if self.corner.is_some() {
                        self.drag = true;
                        continue;
                    }
                    self.sel = None;
                    for i in (0..self.pr.nodes[ni].elems.len()).rev() {
                        let node = &self.pr.nodes[ni];
                        if !node.is_visible(i, false) {
                            continue;
                        }
                        let (wx, wy, ew, eh) = node.vis_rect(i);
                        if Rect::new(wx, wy, ew, eh).contains(vx, vy) {
                            if self.sel != Some(i) {
                                self.scroll_r = 0.0;
                            }
                            self.sel = Some(i);
                            self.drag = true;
                            self.gx = vx - wx;
                            self.gy = vy - wy;
                            break;
                        }
                    }
                    if self.sel.is_none() {
                        // пустое место: тянем сцену пальцем
                        self.pan_drag = Some((x, y));
                        // удержание на пустом месте — меню «Вставить»
                        if !self.playing && self.clipboard.is_some() {
                            self.hold_kind = 3;
                            self.hold_start = self.now;
                            self.hold_fired = false;
                        }
                    }
                }
                Ev::Move(x, y) => {
                    self.ui.mv(x, y);
                    if self.con_ptr == Some(-1) {
                        continue;
                    }
                    let (vx, vy) = ((x - g.ox) / g.s, (y - g.oy) / g.s);
                    if self.playing && !self.bot_screen {
                        self.play.pointer_move(vx / g.sx, vy / g.sy);
                    }
                    if let Some((lx, ly)) = self.pan_drag {
                        self.pan.0 += x - lx;
                        self.pan.1 += y - ly;
                        self.pan_drag = Some((x, y));
                        self.clamp_pan();
                        continue;
                    }
                    let Some(sel) = self.sel else { continue };
                    if !self.drag || self.overlay_open() || self.ui.p.travel < 10.0 * u {
                        continue;
                    }
                    let ni = self.node_idx();
                    let (wx, wy) = self.pr.nodes[ni].world_pos(sel);
                    let (px, py) = (
                        wx - self.pr.nodes[ni].elems[sel].x,
                        wy - self.pr.nodes[ni].elems[sel].y,
                    );
                    match self.corner {
                        None => {
                            let node_ref = &self.pr.nodes[ni];
                            let wboxes: Vec<(f32, f32, f32, f32)> = (0..node_ref.elems.len())
                                .map(|i| node_ref.vis_rect(i))
                                .collect();
                            let mut nwx = (vx - self.gx).round();
                            let mut nwy = (vy - self.gy).round();
                            let thr = 8.0 * u / g.s;
                            let w = wboxes[sel].2;
                            let h = wboxes[sel].3;
                            self.guide_x = snap(&wboxes, sel, &mut nwx, w, g.vw, true, thr);
                            self.guide_y = snap(&wboxes, sel, &mut nwy, h, g.vh, false, thr);
                            let el = &mut self.pr.nodes[ni].elems[sel];
                            el.x = (nwx + (w - el.w) * 0.5 - px).round();
                            el.y = (nwy + (h - el.h) * 0.5 - py).round();
                        }
                        Some(c) => {
                            let (bx, by, bw, bh) = self.pr.nodes[ni].vis_rect(sel);
                            let el = &mut self.pr.nodes[ni].elems[sel];
                            let (mut x0, mut y0, mut x1, mut y1) = (bx, by, bx + bw, by + bh);
                            if c & 1 != 0 {
                                x1 = (x0 + 10.0).max(vx)
                            } else {
                                x0 = (x1 - 10.0).min(vx)
                            }
                            if c & 2 != 0 {
                                y1 = (y0 + 10.0).max(vy)
                            } else {
                                y0 = (y1 - 10.0).min(vy)
                            }
                            if el.ty == ElemType::Instance {
                                // у экземпляра угол меняет только масштаб
                                el.scale_x = ((x1 - x0) / el.w.max(1.0)).clamp(0.05, 20.0);
                                el.scale_y = ((y1 - y0) / el.h.max(1.0)).clamp(0.05, 20.0);
                            } else {
                                el.w = ((x1 - x0) / el.scale_x).round();
                                el.h = ((y1 - y0) / el.scale_y).round();
                            }
                            el.x = ((x0 + x1 - el.w) * 0.5 - px).round();
                            el.y = ((y0 + y1 - el.h) * 0.5 - py).round();
                        }
                    }
                }
                Ev::Up(x, y) => {
                    self.ui.up(x, y);
                    if self.con_ptr == Some(-1) {
                        self.con_ptr = None;
                        break;
                    }
                    if self.playing && !self.bot_screen {
                        self.play.release();
                        if self.ui.p.travel < 14.0 * u {
                            self.play
                                .tap((x - g.ox) / g.s / g.sx, (y - g.oy) / g.s / g.sy);
                        }
                    }
                    if self.drag {
                        self.save();
                    }
                    self.drag = false;
                    self.pan_drag = None;
                    self.guide_x = -1.0;
                    self.guide_y = -1.0;
                    break;
                }
            }
        }
    }

    fn handle_results(&mut self, pf: &mut dyn Platform) {
        while let Some((kind, val)) = self
            .injected
            .take()
            .map(|v| ('T', v))
            .or_else(|| pf.poll_result())
        {
            self.busy_until = self.now + 0.5;
            if kind == 'L' {
                if let Some(n) = self.num.as_mut() {
                    n.buf = Some(val);
                }
                continue;
            }
            if kind == 'D' {
                self.commit_field();
                continue;
            }
            if kind == 'Y' {
                if let Some(msg) = val.strip_prefix("BOT:") {
                    self.push_bot_log(msg);
                    continue;
                }
                // Java — источник правды о том, жив ли бот: так экран не расходится с фоновым сервисом
                if let Some(flag) = val.strip_prefix("RUN:") {
                    let on = flag == "1";
                    if on != self.bot_running {
                        self.bot_running = on;
                        if !on {
                            self.push_bot_log("Бот остановлен");
                        }
                    }
                    continue;
                }
                // полный журнал после возвращения в приложение (заменяет наш, без дублей)
                if let Some(all) = val.strip_prefix("LOGS:") {
                    self.bot_running = true;
                    self.bot_logs.clear();
                    for l in all.lines() {
                        self.push_bot_log(l);
                    }
                    continue;
                }
                if let Some(msg) = val.strip_prefix("PROG:") {
                    self.py_busy = true;
                    self.py_status = msg.to_string();
                    self.note_text = msg.to_string();
                    if self.now >= self.note_until {
                        self.note_start = self.now;
                    }
                    self.note_until = self.now + 10.0;
                    continue;
                }
                self.py_busy = false;
                if let Some(msg) = val.strip_prefix("OK:") {
                    self.py_status = msg.to_string();
                    self.note(msg);
                } else if let Some(msg) = val.strip_prefix("ERR:") {
                    self.py_status = msg.to_string();
                    if self.bot_screen {
                        self.push_bot_log(&format!("ERR: {msg}"));
                    }
                    self.note(msg);
                } else if let Some(msg) = val.strip_prefix("STATUS:") {
                    self.py_status = msg.to_string();
                } else {
                    self.py_status = val.clone();
                }
                continue;
            }
            if kind == 'B' {
                if std::mem::take(&mut self.new_proj_open)
                    || std::mem::take(&mut self.docs_open)
                    || std::mem::take(&mut self.console_open)
                    || self.num.take().is_some()
                {
                    continue;
                }
                if self.formula.is_some() {
                    self.formula = None;
                    self.block_edit = None;
                    continue;
                }
                if self.godot_pick.is_some() {
                    self.godot_pick = None;
                    continue;
                }
                if self.playing && self.hud_hidden && !self.bot_screen {
                    // «Назад» сначала возвращает спрятанные «⋮» и консоль
                    self.hud_hidden = false;
                    continue;
                }
                if self.playing {
                    if self.bot_screen {
                        self.bot_screen = false;
                        self.playing = false;
                        continue;
                    }
                    self.playing = false;
                    self.play.stop();
                    self.console_on_stop();
                    // при выходе из запуска звук не должен продолжать играть
                    self.pending.push(Request::Music {
                        cmd: "stopall".into(),
                        arg: String::new(),
                        volume: 0.0,
                    });
                } else if !self.palette.is_empty() {
                    self.palette.clear();
                } else if self.add_open {
                    self.add_open = false;
                } else if self.top_menu_open {
                    self.top_menu_open = false;
                } else if self.font_pick {
                    self.font_pick = false;
                    self.rule_font = None;
                } else if self.node_pick_mode != 0 {
                    self.node_pick_mode = 0;
                } else if self.proj_settings_open {
                    self.proj_settings_open = false;
                } else if self.ctx_menu.is_some() {
                    self.ctx_menu = None;
                } else if self.blocks_open {
                    if self.bp_info.is_some() {
                        self.bp_info = None;
                    } else if self.blk_pick.is_some() {
                        self.blk_pick = None;
                    } else if self.bp_docs_open {
                        self.bp_docs_open = false;
                    } else if self.blocks_picker {
                        self.blocks_picker = false;
                    } else {
                        self.blocks_open = false;
                    }
                } else if self.insp_open {
                    self.insp_open = false;
                } else if self.vars_open {
                    self.vars_open = false;
                } else if self.files {
                    if !self.fdir.is_empty() {
                        self.fdir = res::parent_of(&self.fdir);
                        self.fsel.clear();
                        self.fdirty = true;
                        self.scroll_f = 0.0;
                    } else {
                        self.files = false;
                    }
                } else {
                    self.menu = true;
                    self.sel = None;
                    self.doomed.clear();
                }
                continue;
            }
            // текст с системной клавиатуры, вызванной из редактора формул, возвращается в формулу
            if kind == 'T' {
                if let Some(st) = self.formula.as_mut() {
                    if st.what == self.editing {
                        st.set_expr(&val);
                        self.editing.clear();
                        continue;
                    }
                }
            }
            let what = std::mem::take(&mut self.editing);
            self.apply_result(&what, kind, &val);
        }
    }

    fn apply_result(&mut self, what: &str, kind: char, val: &str) {
        if what == "con_cmd" {
            let code = val.trim();
            if kind == 'T' && !code.is_empty() && self.playing {
                crate::core::log::log(&format!("> {code}"));
                if let Err(e) = self.play.exec(code) {
                    crate::core::log::log_err(&e);
                }
            }
            return;
        }
        if what == "godot_hex" {
            if let Some(mut st) = self.godot_pick.take() {
                let cur = st.current_color();
                let parsed = Color::parse(val.trim(), cur);
                st.set_color(parsed);
                match st.mode {
                    godot_picker::GodotMode::Gradient1D => {
                        if !st.stops.is_empty() {
                            let idx = st.sel_stop.min(st.stops.len() - 1);
                            st.stops[idx].color = parsed;
                        }
                    }
                    godot_picker::GodotMode::Gradient2D => {
                        if !st.grad2d.points.is_empty() {
                            let idx = st.sel_pt2d.min(st.grad2d.points.len() - 1);
                            st.grad2d.points[idx].color = parsed;
                        }
                    }
                    _ => {}
                }
                self.apply_godot_picker(&st, true);
                self.godot_pick = Some(st);
            }
            return;
        }
        if what == "py_open" {
            if kind == 'T' {
                let p = val.trim().to_string();
                let low = p.to_lowercase();
                if !low.ends_with(".py") {
                    self.note("Нужен путь к файлу .py");
                } else if !std::path::Path::new(&p).is_file() {
                    self.note("Файл не найден");
                } else {
                    self.register_py_ext(&p);
                    self.py_ext = p;
                    self.run_py_ext();
                }
            }
            return;
        }
        if what == "py_ext_edit" {
            if kind == 'T' && !self.py_ext.is_empty() {
                match std::fs::write(&self.py_ext, val) {
                    Ok(_) => self.note("Файл сохранён"),
                    Err(_) => self.note("Не удалось сохранить файл"),
                }
            }
            return;
        }
        if what == "py_bot" {
            if kind == 'T' && !self.dir.is_empty() {
                let _ = std::fs::write(format!("{}/bot.py", self.dir), val);
                let dir = self.dir.clone();
                self.check_py_requirements(&dir);
                self.note("bot.py сохранён");
            }
            return;
        }
        if what == "py_req" {
            if kind == 'T' && !self.dir.is_empty() {
                let _ = std::fs::write(format!("{}/requirements.txt", self.dir), val);
                let dir = self.dir.clone();
                self.check_py_requirements(&dir);
                self.note("requirements.txt сохранён");
            }
            return;
        }
        if what == "py_libs" {
            if kind == 'T' && !val.trim().is_empty() {
                let target_dir = if self.dir.is_empty() {
                    self.root.clone()
                } else {
                    self.dir.clone()
                };
                self.py_busy = true;
                self.py_status = "Скачивание библиотек...".into();
                self.pending.push(Request::Python {
                    action: "libs".into(),
                    arg: val.trim().to_string(),
                    dir: target_dir,
                });
            }
            return;
        }
        if what == "proj_search" {
            self.proj_query = val.trim().to_string();
            self.scroll_m = 0.0;
            return;
        }
        if what == "newproject" {
            let bad = val.is_empty()
                || val.starts_with('.')
                || val.contains('/')
                || std::path::Path::new(&self.root)
                    .join(val)
                    .join("project.lua")
                    .exists();
            if bad {
                self.message = "Такое имя не подходит".into();
                return;
            }
            let path = format!("{}/{val}", self.root);
            let _ = std::fs::create_dir_all(&path);
            let ptype = std::mem::take(&mut self.new_proj_type);
            let mut blank = Project::blank(&path, val);
            if ptype == 1 {
                blank.orientation = Orientation::Portrait;
            }
            save_project(&blank);
            if ptype == 1 {
                let _ = std::fs::create_dir_all(format!("{path}/py_libs"));
                let bot_py = "import os\nimport sys\n\nsys.path.insert(0, os.path.join(os.path.dirname(__file__), 'py_libs'))\n\nTOKEN = 'PUT_YOUR_TOKEN_HERE'\n\nimport telebot\n\nbot = telebot.TeleBot(TOKEN)\n\n@bot.message_handler(commands=['start', 'help'])\ndef send_welcome(message):\n    bot.reply_to(message, 'Привет! Бот работает.')\n\nif __name__ == '__main__':\n    bot.infinity_polling()\n";
                let req_txt = "pyTelegramBotAPI\nrequests\n";
                let bot_json =
                    "{\"type\":\"telegram_bot\",\"entry\":\"bot.py\",\"libs\":\"py_libs\"}\n";
                let _ = std::fs::write(format!("{path}/bot.py"), bot_py);
                let _ = std::fs::write(format!("{path}/requirements.txt"), req_txt);
                let _ = std::fs::write(format!("{path}/bot.json"), bot_json);
                self.py_busy = true;
                self.py_status = "Скачивание Python...".into();
                self.pending.push(Request::Python {
                    action: "runtime".into(),
                    arg: "auto".into(),
                    dir: path.clone(),
                });
            }
            self.open(&path);
            return;
        }
        if what == "fgoto" && kind != 'I' {
            let r = res::rel(val);
            if !res::safe(&r) && !r.is_empty() {
                self.note("Такой путь не подходит");
            } else if !r.is_empty() && !std::path::Path::new(&self.at(&r)).is_dir() {
                self.note(&format!("Нет папки: {}", res::res_path(&r)));
            } else {
                self.fgo(r);
            }
            return;
        }
        if kind != 'I' && matches!(what, "fnewdir" | "fnewfile" | "frename" | "fedit") {
            self.files_result(what, val);
            return;
        }
        if what == "blk" {
            self.blocks_result(val);
            return;
        }
        if what.starts_with("var") {
            self.vars_result(what, val);
            return;
        }
        let ni = self.node_idx();
        if kind != 'I' {
            if let Some(vname) = what.strip_prefix("node_var:") {
                let v = VarValue::parse(val);
                let n = &mut self.pr.nodes[ni];
                if let Some(ex) = n.vars.iter_mut().find(|x| x.name == vname) {
                    ex.value = v;
                } else {
                    n.vars.push(Var {
                        name: vname.to_string(),
                        value: v,
                    });
                }
                self.save();
                self.sync_editor_vars();
                return;
            }
            if what == "proj_text_rules" {
                self.pr.text_rules = val.trim().to_string();
                self.save();
                return;
            }
            if let Some(i) = what
                .strip_prefix("proj_text_rule:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let mut lines = self.proj_rule_lines();
                let nv = val.trim().replace(';', " ");
                if i < lines.len() {
                    if nv.is_empty() {
                        lines.remove(i);
                    } else {
                        lines[i] = nv;
                    }
                } else if i == lines.len() && !nv.is_empty() {
                    lines.push(nv);
                }
                self.pr.text_rules = lines.join("; ");
                self.save();
                return;
            }
            if let Some(i) = what
                .strip_prefix("proj_rule_color:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let v = val.to_string();
                self.proj_rule_edit(i, |r| {
                    r.st.color = Some(Color::parse(&v, r.st.color.unwrap_or(Color::WHITE)))
                });
                return;
            }
            if let Some(i) = what
                .strip_prefix("proj_rule_size:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let z: f32 = val.trim().replace(',', ".").parse().unwrap_or(0.0);
                self.proj_rule_edit(i, |r| {
                    r.st.size = if z > 0.0 {
                        Some(z.clamp(0.3, 4.0))
                    } else {
                        None
                    }
                });
                return;
            }
            if let Some(i) = what
                .strip_prefix("proj_rule_lang:")
                .and_then(|s| s.parse::<usize>().ok())
            {
                let lang = val.trim().to_lowercase();
                if !lang.is_empty() {
                    self.proj_rule_edit(i, |r| r.kind = crate::gfx::rich::Kind::Lang(lang));
                }
                return;
            }
            if let (Some(sel), Some(i)) = (
                self.sel,
                what.strip_prefix("rule_lang:")
                    .and_then(|s| s.parse::<usize>().ok()),
            ) {
                let lang = val.trim().to_lowercase();
                if !lang.is_empty() {
                    self.rule_edit(ni, sel, i, |r| r.kind = crate::gfx::rich::Kind::Lang(lang));
                }
                return;
            }
            if let (Some(sel), Some(i)) = (
                self.sel,
                what.strip_prefix("rule_color:")
                    .and_then(|s| s.parse::<usize>().ok()),
            ) {
                let v = val.to_string();
                self.rule_edit(ni, sel, i, |r| {
                    r.st.color = Some(Color::parse(&v, r.st.color.unwrap_or(Color::WHITE)))
                });
                return;
            }
            if let (Some(sel), Some(i)) = (
                self.sel,
                what.strip_prefix("rule_size:")
                    .and_then(|s| s.parse::<usize>().ok()),
            ) {
                let z: f32 = val.trim().replace(',', ".").parse().unwrap_or(0.0);
                self.rule_edit(ni, sel, i, |r| {
                    r.st.size = if z > 0.0 {
                        Some(z.clamp(0.3, 4.0))
                    } else {
                        None
                    }
                });
                return;
            }
        }
        if kind == 'I' {
            if what == "font_import" {
                self.font_pick = false;
                let rf = self.rule_font.take();
                let rp = self.rule_proj;
                self.rule_proj = false;
                if rp {
                    if let Some(ri) = rf {
                        let v = val.to_string();
                        self.proj_rule_edit(ri, |r| r.st.font = Some(v));
                        self.fonts.remove(val);
                    }
                } else if let (Some(sel), Some(ri)) = (self.sel, rf) {
                    let v = val.to_string();
                    self.rule_edit(ni, sel, ri, |r| r.st.font = Some(v));
                    self.fonts.remove(val);
                } else if let Some(sel) = self.sel {
                    self.pr.nodes[ni].elems[sel].font = val.to_string();
                    self.fonts.remove(val);
                    self.save();
                }
                self.res_dirty = true;
                self.note(&format!("Шрифт: {}", font_label(val)));
                return;
            }
            if what == "fphoto" {
                self.fdirty = true;
                self.note(&format!(
                    "Добавлено: {}",
                    res::res_path(&res::join(&self.pr.paths.images, val))
                ));
                return;
            }
            let img_rel = res::join(&self.pr.paths.images, val);
            let (w, h) = {
                let im = self.images.get(&format!("{}/{}", self.dir, img_rel));
                (im.w, im.h)
            };
            if w == 0 {
                return;
            }
            if let (Some(name), Some(sel)) = (what.strip_prefix("ovr_img:"), self.sel) {
                self.set_override(ni, sel, name, &res::res_path(&img_rel));
                self.save();
                return;
            }
            if what == "file" {
                if let Some(sel) = self.sel {
                    self.pr.nodes[ni].elems[sel].text = res::res_path(&img_rel);
                    self.save();
                    return;
                }
            }
            let n = &mut self.pr.nodes[ni];
            let el = Element {
                ty: ElemType::Image,
                id: n.new_elem_id("image"),
                text: res::res_path(&img_rel),
                x: 80.0,
                y: 60.0,
                w: 200.0,
                h: 200.0 * h as f32 / w as f32,
                ..Default::default()
            };
            n.elems.push(el);
            self.sel = Some(n.elems.len() - 1);
        } else if what == "script" {
            let node = self.pr.nodes[ni].clone();
            let sel = self.sel;
            let mut path = sel.map_or(node.script.clone(), |s| node.elems[s].script.clone());
            if val.trim().is_empty() {
                path.clear();
            } else {
                if path.is_empty() {
                    path = self.script_rel(&node, sel.map(|s| &node.elems[s]));
                }
                let full = self.at(&res::rel(&path));
                if let Some(p) = std::path::Path::new(&full).parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                let _ = std::fs::write(&full, val);
                self.note(&format!("Сохранено: {}", res::res_path(&res::rel(&path))));
            }
            match sel {
                Some(s) => self.pr.nodes[ni].elems[s].script = path,
                None => self.pr.nodes[ni].script = path,
            }
        } else if what == "node" {
            let used = !res::valid_name(val)
                || self
                    .pr
                    .nodes
                    .iter()
                    .enumerate()
                    .any(|(i, n)| n.name == val && i != ni);
            if used {
                self.note("Такое имя не подходит");
            } else if val != self.pr.nodes[ni].name {
                let old = self.pr.nodes[ni].name.clone();
                let (from, to) = (self.pr.node_dir_rel(&old), self.pr.node_dir_rel(val));
                if std::path::Path::new(&self.at(&from)).exists()
                    && !std::path::Path::new(&self.at(&to)).exists()
                    && std::fs::rename(self.at(&from), self.at(&to)).is_ok()
                {
                    self.fix_refs(&from, &to);
                    let (a, b) = (format!("{to}/{old}.lua"), format!("{to}/{val}.lua"));
                    if std::path::Path::new(&self.at(&a)).exists()
                        && !std::path::Path::new(&self.at(&b)).exists()
                        && std::fs::rename(self.at(&a), self.at(&b)).is_ok()
                    {
                        self.fix_refs(&a, &b);
                    }
                }
                let old_tsene = self.pr.node_tsene_rel(&self.pr.nodes[ni]);
                let _ = std::fs::remove_file(self.at(&old_tsene));
                let par = res::parent_of(&old_tsene);
                self.pr.nodes[ni].name = val.to_string();
                if !self.pr.nodes[ni].path.is_empty() {
                    self.pr.nodes[ni].path = if par.is_empty() {
                        format!("{val}.tsene")
                    } else {
                        format!("{par}/{val}.tsene")
                    };
                }
                let n = self.pr.nodes[ni].clone();
                self.ensure_node_dir(&n);
                self.res_dirty = true;
                self.fdirty = true;
            }
        } else if what == "node_path" {
            let mut clean = res::rel(val);
            if !clean.to_lowercase().ends_with(".tsene") {
                clean.push_str(".tsene");
            }
            if clean.is_empty() || !res::safe(&clean) {
                self.note("Недопустимый путь");
                return;
            }
            let old_rel = self.pr.node_tsene_rel(&self.pr.nodes[ni]);
            if clean != old_rel {
                let _ = std::fs::remove_file(self.at(&old_rel));
                self.pr.nodes[ni].path = clean.clone();
                let n = self.pr.nodes[ni].clone();
                self.ensure_node_dir(&n);
                self.res_dirty = true;
                self.fdirty = true;
                self.save();
                self.note(&format!("Путь: {}", res::res_path(&clean)));
            }
        } else if what == "res_mkdir" {
            let name = res::rel(val);
            if name.is_empty() || !res::safe(&name) {
                self.note("Недопустимое имя папки");
                return;
            }
            let rel = res::join(&self.res_dir, &name);
            let _ = std::fs::create_dir_all(self.at(&rel));
            self.res_dirty = true;
            self.fdirty = true;
            self.note(&format!("Папка: {}", res::res_path(&rel)));
        } else if let Some(rest) = what.strip_prefix("res_move:") {
            if let Ok(idx) = rest.parse::<usize>() {
                if let Some(old_rel) = self.res_list.get(idx).cloned() {
                    let mut new_rel = res::rel(val);
                    if old_rel.to_lowercase().ends_with(".tsene")
                        && !new_rel.to_lowercase().ends_with(".tsene")
                    {
                        new_rel.push_str(".tsene");
                    }
                    if new_rel.is_empty() || !res::safe(&new_rel) {
                        self.note("Недопустимый путь");
                        return;
                    }
                    if new_rel != old_rel {
                        let new_full = self.at(&new_rel);
                        if let Some(par) = std::path::Path::new(&new_full).parent() {
                            let _ = std::fs::create_dir_all(par);
                        }
                        if std::fs::rename(self.at(&old_rel), &new_full).is_ok() {
                            self.fix_refs(&old_rel, &new_rel);
                            for nd in &mut self.pr.nodes {
                                let nr = if !nd.path.is_empty() {
                                    res::rel(&nd.path)
                                } else {
                                    format!("{}/{}.tsene", self.pr.paths.nodes, nd.name)
                                };
                                if nr == old_rel {
                                    nd.path = new_rel.clone();
                                }
                            }
                            self.save();
                            self.res_dirty = true;
                            self.fdirty = true;
                            self.note(&format!("Перемещено: {}", res::res_path(&new_rel)));
                        } else {
                            self.note("Не удалось переместить");
                        }
                    }
                }
            }
        } else if what == "sound_el" {
            if let Some(sel) = self.sel {
                self.pr.nodes[ni].elems[sel].text = res::res_path(&res::rel(val));
                self.save();
                self.note(&format!("Звук: {}", val.rsplit('/').next().unwrap_or(val)));
            }
        } else if what == "ps_app_icon" {
            let p = if kind == 'I' {
                res::res_path(&res::join(&self.pr.paths.images, val))
            } else {
                res::res_path(&res::rel(val))
            };
            self.pr.app_icon = p;
            self.save();
            self.proj_settings_open = true;
            self.note(&format!(
                "Иконка APK: {}",
                self.pr
                    .app_icon
                    .rsplit('/')
                    .next()
                    .unwrap_or(&self.pr.app_icon)
            ));
        } else if what == "ps_app_name" {
            self.pr.app_name = val.trim().to_string();
            self.save();
            self.note(&format!("Имя игры: {}", self.pr.effective_app_name()));
        } else if what == "ps_pkg" {
            let p_clean = val.trim().to_ascii_lowercase();
            if p_clean.contains('.')
                && p_clean != "com.artemforand.artex"
                && p_clean
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
            {
                self.pr.package_name = p_clean;
                self.save();
                self.note(&format!("Пакет: {}", self.pr.effective_package_name()));
            } else {
                self.note("Формат: com.company.game (латиница)");
            }
        } else if what == "ps_ver" {
            let v = val.trim();
            self.pr.version = if v.is_empty() {
                "1.0".into()
            } else {
                v.to_string()
            };
            self.save();
            self.note(&format!("Версия: {}", self.pr.effective_version()));
        } else if what.starts_with("path_") {
            let clean = res::rel(val);
            if clean.is_empty() || !res::safe(&clean) {
                self.note("Недопустимый путь");
                return;
            }
            let old = match what {
                "path_nodes" => self.pr.paths.nodes.clone(),
                "path_images" => self.pr.paths.images.clone(),
                "path_sounds" => self.pr.paths.sounds.clone(),
                _ => self.pr.paths.scripts.clone(),
            };
            if clean != old {
                let old_full = self.at(&old);
                let new_full = self.at(&clean);
                if let Some(p) = std::path::Path::new(&new_full).parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                if std::path::Path::new(&old_full).exists()
                    && !std::path::Path::new(&new_full).exists()
                {
                    if std::fs::rename(&old_full, &new_full).is_ok() {
                        self.fix_refs(&old, &clean);
                    }
                } else {
                    let _ = std::fs::create_dir_all(&new_full);
                }
                match what {
                    "path_nodes" => self.pr.paths.nodes = clean.clone(),
                    "path_images" => self.pr.paths.images = clean.clone(),
                    "path_sounds" => self.pr.paths.sounds = clean.clone(),
                    _ => self.pr.paths.scripts = clean.clone(),
                }
                self.res_dirty = true;
                self.fdirty = true;
                self.save();
                self.note(&format!("Папка: res/{clean}"));
            }
        } else if what == "bg" {
            let n = &mut self.pr.nodes[ni];
            n.bg = Color::parse(val, n.bg);
        } else if let Some(sel) = self.sel {
            let self_snap = self.pr.nodes[ni].elems[sel].clone();
            let old_num = match what {
                "x" => self_snap.x,
                "y" => self_snap.y,
                "w" => self_snap.w,
                "h" => self_snap.h,
                "scale" | "scale_x" => self_snap.scale_x,
                "scale_y" => self_snap.scale_y,
                "press" => self_snap.press * 100.0,
                "font_size" => self_snap.font_size,
                "text_stroke" => self_snap.text_stroke,
                "text_curve" => self_snap.text_curve,
                "shadow" => self_snap.shadow,
                "shadow_x" => self_snap.shadow_x,
                "shadow_y" => self_snap.shadow_y,
                "alpha" => self_snap.alpha * 100.0,
                "z_index" => self_snap.z_index as f32,
                "rotation" => self_snap.rotation,
                "value" => self_snap.value,
                "max_value" => self_snap.max_value,
                "joy_speed" => self_snap.joy_speed,
                "radius_tl" => self_snap.radius_tl,
                "radius_tr" => self_snap.radius_tr,
                "radius_bl" => self_snap.radius_bl,
                "radius_br" => self_snap.radius_br,
                _ => 0.0,
            };
            let f: f32 = editor_vm::eval_number(old_num, val, Some(&self_snap)).unwrap_or(old_num);
            match what {
                "text" => self.pr.nodes[ni].elems[sel].text = val.to_string(),
                "ovr_add" => {
                    if let Some((k, v)) = val.split_once('=') {
                        let (k, v) = (k.trim().to_string(), v.trim().to_string());
                        if !k.is_empty() {
                            let ovs = &mut self.pr.nodes[ni].elems[sel].overrides;
                            if let Some(item) = ovs.iter_mut().find(|(ek, _)| *ek == k) {
                                item.1 = v;
                            } else {
                                ovs.push((k, v));
                            }
                        }
                    } else {
                        self.note("Формат: ключ=значение");
                    }
                }
                other if other.starts_with("ovr_set:") => {
                    let key = other[8..].to_string();
                    self.set_override(ni, sel, &key, val);
                }
                other if other.starts_with("ovr:") => {
                    if let Ok(oi) = other[4..].parse::<usize>() {
                        let ovs = &mut self.pr.nodes[ni].elems[sel].overrides;
                        if oi < ovs.len() {
                            if val.trim().is_empty() {
                                ovs.remove(oi);
                            } else {
                                ovs[oi].1 = val.to_string();
                            }
                        }
                    }
                }
                "parent" => {
                    let p = val.trim().to_string();
                    if p.is_empty() {
                        self.pr.nodes[ni].elems[sel].parent.clear();
                    } else if let Some(pi) = self.pr.nodes[ni].find_idx(&p) {
                        let cur_id = self.pr.nodes[ni].elems[sel].id.clone();
                        if !self.pr.nodes[ni].has_ancestor(pi, &cur_id) {
                            self.pr.nodes[ni].elems[sel].parent = p;
                        } else {
                            self.note("Нельзя сделать родителем потомка");
                        }
                    } else {
                        self.note("Такой элемент не найден");
                    }
                }
                "id" => {
                    let node = self.pr.nodes[ni].clone();
                    if !res::valid_name(val) || node.find(val).is_some() {
                        self.note("Такое имя не подходит");
                    } else {
                        let el = &node.elems[sel];
                        let old_rel = self.script_rel(&node, Some(el));
                        let own = !el.script.is_empty() && res::rel(&el.script) == old_rel;
                        self.pr.nodes[ni].elems[sel].id = val.to_string();
                        if own {
                            let nr = self.script_rel(
                                &self.pr.nodes[ni],
                                Some(&self.pr.nodes[ni].elems[sel]),
                            );
                            if std::fs::rename(self.at(&old_rel), self.at(&nr)).is_ok() {
                                self.pr.nodes[ni].elems[sel].script = nr;
                            }
                        }
                        self.fdirty = true;
                    }
                }
                other => {
                    let el = &mut self.pr.nodes[ni].elems[sel];
                    match other {
                        "press" => el.press = (f / 100.0).clamp(0.1, 1.0),
                        "scale" => {
                            el.scale_x = f.clamp(0.05, 20.0);
                            el.scale_y = f.clamp(0.05, 20.0);
                        }
                        "scale_x" => el.scale_x = f.clamp(0.05, 20.0),
                        "scale_y" => el.scale_y = f.clamp(0.05, 20.0),
                        "color" => el.color = Color::parse(val, el.color),
                        "x" => el.x = f,
                        "y" => el.y = f,
                        "w" => el.w = f.max(1.0),
                        "h" => el.h = f.max(1.0),
                        "radius_tl" => el.radius_tl = f.max(0.0).min(el.w.min(el.h) / 2.0),
                        "radius_tr" => el.radius_tr = f.max(0.0).min(el.w.min(el.h) / 2.0),
                        "radius_bl" => el.radius_bl = f.max(0.0).min(el.w.min(el.h) / 2.0),
                        "radius_br" => el.radius_br = f.max(0.0).min(el.w.min(el.h) / 2.0),
                        "font_size" => el.font_size = f.max(0.0),
                        "text_stroke" => el.text_stroke = f.max(0.0),
                        "text_curve" => el.text_curve = f.clamp(0.0, 40.0),
                        "text_rules" => el.text_rules = val.trim().to_string(),
                        r if r.starts_with("text_rule:") => {
                            let idx: usize = r["text_rule:".len()..].parse().unwrap_or(usize::MAX);
                            let mut lines: Vec<String> = el
                                .text_rules
                                .split(|c| c == ';' || c == '\n')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let nv = val.trim().replace(';', " ");
                            if idx < lines.len() {
                                if nv.is_empty() {
                                    lines.remove(idx);
                                } else {
                                    lines[idx] = nv;
                                }
                            } else if idx == lines.len() && !nv.is_empty() {
                                lines.push(nv);
                            }
                            el.text_rules = lines.join("; ");
                        }
                        "text_stroke_color" => {
                            el.text_stroke_color = Color::parse(val, el.text_stroke_color)
                        }
                        "shadow" => el.shadow = f.max(0.0),
                        "shadow_x" => el.shadow_x = f,
                        "shadow_y" => el.shadow_y = f,
                        "shadow_color" => el.shadow_color = Color::parse(val, el.shadow_color),
                        "alpha" => el.alpha = (f / 100.0).clamp(0.0, 1.0),
                        "z_index" => el.z_index = f.round() as i32,
                        "group" => el.group = val.trim().to_string(),
                        "value" => {
                            let t = val.trim().strip_prefix('=').unwrap_or(val.trim()).trim();
                            if let Ok(num_v) = t.parse::<f32>() {
                                el.value = num_v;
                                el.value_var.clear();
                            } else {
                                let clean = t.trim_matches(|c| c == '{' || c == '}').trim();
                                let is_ident = !clean.is_empty()
                                    && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                                if is_ident {
                                    el.value_var = clean.to_string();
                                    el.value =
                                        editor_vm::eval_number(el.value, clean, Some(&self_snap))
                                            .unwrap_or(el.value);
                                } else {
                                    el.value =
                                        editor_vm::eval_number(el.value, t, Some(&self_snap))
                                            .unwrap_or(el.value);
                                    el.value_var.clear();
                                }
                            }
                        }
                        "max_value" => {
                            let t = val.trim().strip_prefix('=').unwrap_or(val.trim()).trim();
                            if let Ok(num_v) = t.parse::<f32>() {
                                el.max_value = num_v.max(0.001);
                                el.max_var.clear();
                            } else {
                                let clean = t.trim_matches(|c| c == '{' || c == '}').trim();
                                let is_ident = !clean.is_empty()
                                    && clean.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                                if is_ident {
                                    el.max_var = clean.to_string();
                                    el.max_value = editor_vm::eval_number(
                                        el.max_value,
                                        clean,
                                        Some(&self_snap),
                                    )
                                    .unwrap_or(el.max_value)
                                    .max(0.001);
                                } else {
                                    el.max_value =
                                        editor_vm::eval_number(el.max_value, t, Some(&self_snap))
                                            .unwrap_or(el.max_value)
                                            .max(0.001);
                                    el.max_var.clear();
                                }
                            }
                        }
                        "joy_target" => el.joy_target = val.trim().to_string(),
                        "joy_speed" => el.joy_speed = f.max(0.0),
                        "rotation" => el.rotation = f,
                        _ => {}
                    }
                }
            }
        }
        self.save();
        self.sync_editor_vars();
    }

    /// Один кадр. Рисует в `self.cv` и отдаёт результат платформе.
    /// Рисует кадр; возвращает false, если ничего не изменилось и кадр пропущен (экономия CPU и батареи).
    /// Частота кадров, которую просим у платформы: настройка проекта действует при запуске игры, в редакторе — как у экрана.
    pub fn fps_mode(&self) -> crate::core::types::FpsMode {
        if self.playing {
            self.pr.fps
        } else {
            crate::core::types::FpsMode::Device
        }
    }

    pub fn frame(&mut self, pf: &mut dyn Platform) -> bool {
        self.now = pf.now();
        let (w, h) = pf.size();
        if self.last == 0.0 {
            self.busy_until = self.now + 1.0;
        }
        if w != self.cv.w || h != self.cv.h {
            self.cv.resize(w, h);
            self.busy_until = self.now + 0.5;
        }
        if self.pr.find(&self.cur).is_none() {
            self.cur = self.pr.nodes[0].id.clone();
        }
        let ni0 = self.node_idx();
        if self
            .sel
            .map_or(false, |s| s >= self.pr.nodes[ni0].elems.len())
        {
            self.sel = None;
        }
        self.ui.begin(&self.cv);
        self.compute_geo();
        if !self.menu && !self.playing && self.eff_orientation() == Orientation::Auto {
            let ni0 = self.node_idx();
            let (lw, lh) = self.last_auto_size;
            if lw > 1.0
                && lh > 1.0
                && ((lw - self.g.vw).abs() > 1.0 || (lh - self.g.vh).abs() > 1.0)
            {
                crate::scene::model::adapt_node_orientation(
                    &mut self.pr.nodes[ni0],
                    lw,
                    lh,
                    self.g.vw,
                    self.g.vh,
                );
                self.save();
            }
            self.last_auto_size = (self.g.vw, self.g.vh);
        }
        self.handle_events(pf);
        self.handle_results(pf);
        let holding = self.hold_kind != 0 && !self.hold_fired && self.ui.p.down;
        let idle = self.now > self.busy_until
            && !self.playing
            && !self.ui.p.down
            && !holding
            && (!self.add_open || self.add_t >= 1.0)
            && self.now > self.note_until + 0.1
            && self.pending.is_empty();
        if idle {
            self.ui.end();
            return false;
        }
        let ni = self.node_idx();
        if self
            .sel
            .map_or(false, |s| s >= self.pr.nodes[ni].elems.len())
        {
            self.sel = None;
        }
        let dt = if self.last > 0.0 {
            ((self.now - self.last) as f32).min(0.1)
        } else {
            0.0
        };
        self.last = self.now;
        self.dt = dt;
        self.cv.font.trim();
        for f in self.fonts.values_mut().flatten() {
            f.trim();
        }

        if self.menu {
            if self.playing && self.bot_screen {
                self.draw_bot_screen();
            } else {
                self.draw_menu();
            }
            pf.set_state(Orientation::Auto, false);
        } else {
            if self.playing {
                self.play.set_view(self.g.vw, self.g.vh);
                self.play.update(dt);
                for rel in self.play.drain_preload() {
                    let p = self.at(&rel);
                    self.images.get(&p);
                }
                for path in self.play.drain_sounds() {
                    self.pending.push(Request::Sound { path });
                }
                for (cmd, arg, volume) in self.play.drain_music() {
                    self.pending.push(Request::Music { cmd, arg, volume });
                }
            }
            self.images.begin_frame();
            // плавный переход при открытии/закрытии полноэкранных окон: запоминаем прошлый кадр
            let scr = self.screen_id();
            if scr != self.win_scr {
                if !self.playing && self.cv.px.len() > 0 {
                    self.win_snap = self.cv.snapshot();
                    self.win_close = scr == 0;
                    self.win_t = 0.0;
                }
                self.win_scr = scr;
            }
            self.draw_main(dt);
            // поворачиваем экран только при запуске; в редакторе ориентацию задаёт система
            let o = if self.playing {
                self.eff_orientation()
            } else {
                Orientation::Auto
            };
            pf.set_state(o, !self.standalone);
        }
        self.ui.end();
        for r in self.pending.drain(..) {
            pf.request(r);
        }
        pf.present(&self.cv.px, self.cv.w, self.cv.h);
        true
    }

    fn remove_project_dir(&mut self, dir: &std::path::Path) {
        fn wipe(dir: &std::path::Path, keep: &std::path::Path) {
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            for e in rd.flatten() {
                let p = e.path();
                if p == keep {
                    continue;
                }
                let is_dir = std::fs::symlink_metadata(&p)
                    .map(|m| m.is_dir())
                    .unwrap_or(false);
                if is_dir {
                    wipe(&p, keep);
                    let _ = std::fs::remove_dir(&p);
                } else {
                    let _ = std::fs::remove_file(&p);
                }
            }
        }
        let marker = dir.join("project.lua");
        for _ in 0..3 {
            wipe(dir, &marker);
            let others = std::fs::read_dir(dir)
                .map(|r| r.flatten().filter(|e| e.path() != marker).count())
                .unwrap_or(0);
            if others == 0 {
                let _ = std::fs::remove_file(&marker);
                let _ = std::fs::remove_dir(dir);
            }
            if !dir.exists() {
                return;
            }
        }
        let left = std::fs::read_dir(dir).map(|r| r.count()).unwrap_or(0);
        self.message = format!("Не удалось удалить папку целиком (осталось файлов: {left})");
    }

    /// Уведомление: плавно выезжает снизу с лёгким «пружинящим» эффектом и так же уходит.
    pub(super) fn draw_toast(&mut self) {
        let busy = self.py_busy;
        if !(busy || self.now < self.note_until) {
            return;
        }
        let (g, u) = (self.g, self.ui.u);
        let t_in = ((self.now - self.note_start) as f32 / 0.38).clamp(0.0, 1.0);
        let t_out = if busy {
            1.0
        } else {
            ((self.note_until - self.now) as f32 / 0.3).clamp(0.0, 1.0)
        };
        self.busy_until = self.busy_until.max(self.now + 0.05);
        let slide = (1.0 - ui::ease_out_back(t_in)) * 56.0 * u + (1.0 - ui::ease_out(t_out)) * 28.0 * u;
        let a = (t_in * 2.0).min(1.0).min(ui::ease_out(t_out));
        let note = if busy && !self.py_status.is_empty() {
            self.py_status.clone()
        } else {
            self.note_text.clone()
        };
        self.cv.identity();
        self.cv.reset_clip();
        let tw = (g.w - 32.0 * u).min(420.0 * u);
        let r = Rect::new((g.w - tw) / 2.0, g.h - 84.0 * u + slide, tw, 52.0 * u);
        self.cv
            .shadow(r.x, r.y + 3.0 * u, r.w, r.h, 16.0 * u, 14.0 * u, Color::rgba(0, (120.0 * a) as u8));
        self.cv.fill_rect(r.x, r.y, r.w, r.h, ui::SNACK_BG.alpha(a), 16.0 * u);
        let (ix, iy) = (r.x + 28.0 * u, r.cy());
        self.cv.fill_circle(ix, iy, 13.0 * u, ui::ACC_FILL.alpha(a));
        let ic = Color::WHITE.alpha(a);
        if busy {
            for k in -1..=1 {
                self.cv.fill_circle(ix + k as f32 * 6.0 * u, iy, 1.8 * u, ic);
            }
        } else {
            self.cv.line(ix - 5.0 * u, iy, ix - 1.5 * u, iy + 3.5 * u, 2.0 * u, ic);
            self.cv.line(ix - 1.5 * u, iy + 3.5 * u, ix + 5.5 * u, iy - 4.0 * u, 2.0 * u, ic);
        }
        self.ui.label(
            &mut self.cv,
            Rect::new(r.x + 52.0 * u, r.y, r.w - 66.0 * u, r.h),
            &note,
            14.0 * u,
            ui::SNACK_FG.alpha(a),
            0,
        );
    }

    /// Какое полноэкранное окно открыто (0 — основной редактор).
    fn screen_id(&self) -> u8 {
        if self.console_open {
            1
        } else if self.docs_open {
            2
        } else if self.files {
            3
        } else if self.add_open {
            4
        } else if self.blocks_open {
            5
        } else if self.font_pick {
            6
        } else if self.node_pick_mode != 0 {
            7
        } else if self.proj_settings_open {
            8
        } else if self.insp_open {
            9
        } else if self.vars_open {
            10
        } else {
            0
        }
    }

    fn draw_main(&mut self, _dt: f32) {
        let g = self.g;
        let u = self.ui.u;
        let ni = self.node_idx();
        let overlay = self.files
            || self.add_open
            || self.vars_open
            || self.insp_open
            || self.proj_settings_open
            || self.node_pick_mode != 0
            || self.font_pick
            || self.blocks_open;
        // --- сцена ---
        self.cv.identity();
        self.cv.reset_clip();
        if self.playing && self.bot_screen {
            self.draw_bot_screen();
            return;
        }
        if self.playing {
            let (shown, prev, anim, effect, pv, cam, joy, pts, globals) = {
                let st = self.play.st();
                let anim = st.anim;
                let shown = st
                    .cur_node()
                    .cloned()
                    .unwrap_or_else(|| self.pr.nodes[0].clone());
                let prev = if anim < 1.0 {
                    st.prev.clone()
                } else {
                    Node::default()
                };
                let effect = if anim < 1.0 {
                    st.effect.clone()
                } else {
                    String::new()
                };
                let pv = if st.pv.is_empty() {
                    std::collections::HashMap::new()
                } else {
                    st.pv.clone()
                };
                let cam = (
                    st.cam_x + st.cam_shake_x,
                    st.cam_y + st.cam_shake_y,
                    st.cam_zoom,
                );
                let joy = st.joy.clone();
                let pts = st.particles.clone();
                let mut globals: Vec<Node> = st
                    .pr
                    .nodes
                    .iter()
                    .filter(|n| n.global && n.id != shown.id)
                    .cloned()
                    .collect();
                for n in &st.pr.nodes {
                    if n.global || n.id == shown.id {
                        continue;
                    }
                    let mut ge: Vec<Element> = Vec::new();
                    for (ei, e) in n.elems.iter().enumerate() {
                        if e.global && n.is_visible(ei, true) {
                            let mut ec = e.clone();
                            let (wx, wy) = n.world_pos(ei);
                            ec.x = wx;
                            ec.y = wy;
                            ec.parent.clear();
                            ge.push(ec);
                        }
                    }
                    if !ge.is_empty() {
                        globals.push(Node {
                            id: n.id.clone(),
                            name: n.name.clone(),
                            elems: ge,
                            ..Node::default()
                        });
                    }
                }
                (shown, prev, anim, effect, pv, cam, joy, pts, globals)
            };
            if self.sim_active() {
                self.cv.clear(Color::rgb(0x0b0a0e));
                self.cv
                    .fill_rect(g.view.x, g.view.y, g.view.w, g.view.h, shown.bg, 0.0);
            } else {
                self.cv.clear(shown.bg);
            }
            self.cv.set_clip(g.view.x, g.view.y, g.view.w, g.view.h);
            let k = anim * anim * (3.0 - 2.0 * anim);
            let play = &*self.play;
            let dir = self.dir.clone();
            let imgs_dir = self.pr.paths.images.clone();
            let proj_rules = self.pr.text_rules.clone();
            let dn = |cv: &mut Canvas,
                      images: &mut ImageCache,
                      fonts: &mut std::collections::HashMap<String, Option<Font>>,
                      n: &Node,
                      dx: f32,
                      dy: f32| {
                draw_node_ex(
                    cv,
                    images,
                    fonts,
                    &dir,
                    &imgs_dir,
                    n,
                    dx,
                    dy,
                    &g,
                    cam,
                    &joy,
                    &pts,
                    &|e: &Element| {
                        pv.get(&format!("res/nodes/{}/{}", n.name, e.id))
                            .copied()
                            .unwrap_or(1.0)
                    },
                    &|s: &str| play.text(s),
                    true,
                    &proj_rules,
                )
            };
            if anim >= 1.0 {
                dn(
                    &mut self.cv,
                    &mut self.images,
                    &mut self.fonts,
                    &shown,
                    0.0,
                    0.0,
                );
            } else if matches!(effect.as_str(), "left" | "right" | "up" | "down") {
                let ax = match effect.as_str() {
                    "left" => -g.vw,
                    "right" => g.vw,
                    _ => 0.0,
                };
                let ay = match effect.as_str() {
                    "up" => -g.vh,
                    "down" => g.vh,
                    _ => 0.0,
                };
                dn(
                    &mut self.cv,
                    &mut self.images,
                    &mut self.fonts,
                    &prev,
                    ax * k,
                    ay * k,
                );
                dn(
                    &mut self.cv,
                    &mut self.images,
                    &mut self.fonts,
                    &shown,
                    ax * (k - 1.0),
                    ay * (k - 1.0),
                );
            } else {
                dn(
                    &mut self.cv,
                    &mut self.images,
                    &mut self.fonts,
                    if anim < 0.5 { &prev } else { &shown },
                    0.0,
                    0.0,
                );
                self.cv.identity();
                self.cv.overlay(Color::rgba(
                    0,
                    (255.0 * (1.0 - (2.0 * anim - 1.0).abs())) as u8,
                ));
            }
            for gn in &globals {
                dn(
                    &mut self.cv,
                    &mut self.images,
                    &mut self.fonts,
                    gn,
                    0.0,
                    0.0,
                );
            }
            self.cv.identity();
            self.cv.reset_clip();
            if self.sim_active() {
                self.draw_device_frame();
            }
            self.draw_play_console();
            return;
        }
        if !overlay {
            self.cv.clear(THEME.bg);
            self.cv.set_clip(g.view.x, g.view.y, g.view.w, g.view.h);
            self.draw_grid();
            let mut node = self.pr.nodes[ni].clone();
            let mut expanded = node.expand_instances(&self.pr.nodes, 0);
            for el in &node.elems {
                if el.ty != ElemType::Instance || el.overrides.is_empty() {
                    continue;
                }
                let exports = self.instance_exports(el);
                let prefix = format!("{}_", el.id);
                for (k, v) in &el.overrides {
                    if let Some(exp) = exports.iter().find(|e| &e.name == k) {
                        if !exp.default.is_empty() && exp.default != *v {
                            for ch in expanded.elems.iter_mut() {
                                if ch.id.starts_with(&prefix) && ch.text.contains(&exp.default) {
                                    ch.text = ch.text.replace(&exp.default, v);
                                    if ch.ty == ElemType::Image {
                                        let fp = self.at(&self.pr.img_rel(&ch.text));
                                        fit_image_elem(ch, &fp);
                                    }
                                }
                            }
                        }
                    }
                    if matches!(k.as_str(), "texture" | "textures" | "icon" | "image") {
                        let cand = if v.contains('/') || v.contains('.') {
                            res::res_path(&self.pr.img_rel(v))
                        } else {
                            res::res_path(&res::join(&self.pr.paths.images, &format!("{v}.png")))
                        };
                        let fp = self.at(&res::rel(&cand));
                        if std::path::Path::new(&fp).exists() {
                            if let Some(ch) = expanded
                                .elems
                                .iter_mut()
                                .rev()
                                .find(|c| c.id.starts_with(&prefix) && c.ty == ElemType::Image)
                            {
                                ch.text = cand;
                                fit_image_elem(ch, &fp);
                            }
                        }
                    }
                }
            }
            // рамка экземпляра всегда равна его реальным габаритам
            for ei in 0..node.elems.len() {
                if node.elems[ei].ty != ElemType::Instance {
                    continue;
                }
                if let Some(a) = expanded.elems.iter().find(|a| a.id == node.elems[ei].id) {
                    node.elems[ei].w = a.w;
                    node.elems[ei].h = a.h;
                    self.pr.nodes[ni].elems[ei].w = a.w;
                    self.pr.nodes[ni].elems[ei].h = a.h;
                }
            }
            let dir = self.dir.clone();
            let empty_joy = std::collections::HashMap::new();
            let proj_rules = self.pr.text_rules.clone();
            draw_node_ex(
                &mut self.cv,
                &mut self.images,
                &mut self.fonts,
                &dir,
                &self.pr.paths.images,
                &expanded,
                0.0,
                0.0,
                &g,
                (0.0, 0.0, 1.0),
                &empty_joy,
                &[],
                &|_| 1.0,
                &|s: &str| editor_vm::render(s),
                false,
                &proj_rules,
            );
            self.cv.set_transform(g.s, g.ox, g.oy);
            self.cv
                .stroke_rect(0.0, 0.0, g.vw, g.vh, 1.0, THEME.dim, 0.0);
            if let Some(sel) = self.sel {
                let el = &node.elems[sel];
                let (wx, wy) = node.world_pos(sel);
                let (bx, by, bw, bh) = if el.ty == ElemType::Instance {
                    let prefix = format!("{}_", el.id);
                    let mut min_x = f32::MAX;
                    let mut min_y = f32::MAX;
                    let mut max_x = f32::MIN;
                    let mut max_y = f32::MIN;
                    for (ci, ch) in expanded.elems.iter().enumerate() {
                        if ch.id.starts_with(&prefix) {
                            let (cx, cy) = expanded.world_pos(ci);
                            min_x = min_x.min(cx);
                            min_y = min_y.min(cy);
                            max_x = max_x.max(cx + ch.w);
                            max_y = max_y.max(cy + ch.h);
                        }
                    }
                    if min_x < max_x && min_y < max_y {
                        (min_x, min_y, max_x - min_x, max_y - min_y)
                    } else {
                        (wx, wy, el.w, el.h)
                    }
                } else {
                    node.vis_rect(sel)
                };
                self.cv
                    .stroke_rect(bx, by, bw, bh, 2.0 / g.s * u, THEME.acc, 0.0);
                for c in 0..4 {
                    let hs = 6.0 * u / g.s;
                    self.cv.fill_rect(
                        bx + (c & 1) as f32 * bw - hs,
                        by + (c >> 1) as f32 * bh - hs,
                        2.0 * hs,
                        2.0 * hs,
                        THEME.acc,
                        0.0,
                    );
                }
            }
            if self.drag {
                let pink = Color::rgb(0xff3d9a);
                let th = 1.5 * u / g.s;
                if self.guide_x >= 0.0 {
                    self.cv
                        .fill_rect(self.guide_x - th / 2.0, 0.0, th, g.vh, pink, 0.0);
                }
                if self.guide_y >= 0.0 {
                    self.cv
                        .fill_rect(0.0, self.guide_y - th / 2.0, g.vw, th, pink, 0.0);
                }
                if let Some(sel) = self.sel {
                    let el = &self.pr.nodes[ni].elems[sel];
                    let badge = if self.corner.is_some() {
                        format!("W: {}  H: {}", el.w.round() as i32, el.h.round() as i32)
                    } else {
                        format!("X: {}  Y: {}", el.x.round() as i32, el.y.round() as i32)
                    };
                    self.cv.identity();
                    let bw = (badge.len() as f32 * 7.5 + 18.0) * u;
                    let bx = g.view.x + (g.view.w - bw) * 0.5;
                    let by = g.view.y + 6.0 * u;
                    self.cv
                        .fill_rect(bx, by, bw, 22.0 * u, Color::rgba(0x0d1017, 210), 8.0 * u);
                    self.cv
                        .text(&badge, bx + bw * 0.5, by + 11.0 * u, 11.5 * u, THEME.acc, 1);
                }
            }
            self.cv.identity();
            self.cv.reset_clip();
            if self.ez != 1.0 || self.pan != (0.0, 0.0) {
                let zr = self.zoom_btn_rect();
                let label = format!("{}%", (self.ez * 100.0).round() as i32);
                if self.ui.button(&mut self.cv, zr, &label, 0, true, 12.0 * u) {
                    self.ez = 1.0;
                    self.pan = (0.0, 0.0);
                }
            }
        }
        if self.num.as_ref().is_some_and(|n| Some(n.sel) != self.sel) {
            self.num = None;
        }
        let win_anim = self.win_t < 1.0 && self.win_snap.len() == self.cv.px.len() && !self.playing;
        let win_e = if win_anim {
            self.win_t = (self.win_t + _dt / 0.30).min(1.0);
            self.busy_until = self.now + 0.1;
            ui::ease_out(self.win_t)
        } else {
            1.0
        };
        let win_dy = 0.07 * self.g.h;
        if win_anim && !self.win_close {
            self.cv.set_transform(1.0, 0.0, (1.0 - win_e) * win_dy);
        }
        if self.console_open {
            self.draw_console();
        } else if self.docs_open {
            self.draw_docs();
        } else if self.files {
            self.draw_files();
        } else if self.add_open {
            self.in_column(|a| a.draw_add());
        } else if self.blocks_open {
            self.draw_blocks();
        } else if self.font_pick {
            self.in_column(|a| a.draw_font_picker());
        } else if self.node_pick_mode != 0 {
            self.in_column(|a| a.draw_node_picker());
        } else if self.proj_settings_open {
            self.in_column(|a| a.draw_proj_settings());
        } else if self.insp_open {
            self.in_column(|a| a.draw_inspector());
        } else if self.vars_open {
            self.in_column(|a| a.draw_vars());
        } else {
            self.draw_editor_panels(ni);
        }
        if win_anim {
            self.cv.identity();
            self.cv.reset_clip();
            let dy = if self.win_close { (win_e * win_dy) as i32 } else { 0 };
            let snap = std::mem::take(&mut self.win_snap);
            self.cv.blend_snapshot(&snap, 1.0 - win_e, dy);
            self.win_snap = snap;
        } else if self.win_t >= 1.0 && !self.win_snap.is_empty() {
            self.win_snap = Vec::new();
        }
        self.ui.enabled = true;
        if self.kb_open && self.num.is_none() {
            self.kb_open = false;
            self.pending.push(Request::Inline {
                mode: "close",
                value: String::new(),
                bottom: 0.0,
            });
        }
        if !self.palette.is_empty() {
            let p = std::mem::take(&mut self.palette);
            self.open_godot_picker(&p);
        }
        if self.godot_pick.is_some() {
            self.draw_godot_picker();
        }
        if self.formula.is_some() {
            self.draw_formula_editor();
        }
        if self.ctx_menu.is_some() {
            self.draw_ctx_menu(ni);
        }
        if self.top_menu_open {
            self.draw_top_menu(ni);
        }
        self.draw_toast();
    }

    fn refresh_res_list(&mut self) {
        self.res_dirs.clear();
        self.res_list.clear();
        let cur_dir = self.res_dir.clone();
        let full = self.at(&cur_dir);
        if let Ok(rd) = std::fs::read_dir(full) {
            for e in rd.flatten() {
                let p = e.path();
                let Some(name) = p.file_name().map(|s| s.to_string_lossy().to_string()) else {
                    continue;
                };
                if name.is_empty() || name.starts_with('.') {
                    continue;
                }
                let rel = res::join(&cur_dir, &name);
                if p.is_dir() {
                    self.res_dirs.push(rel);
                } else if p.is_file() {
                    let low = name.to_lowercase();
                    if low.ends_with(".rgba") {
                        continue;
                    }
                    self.res_list.push(rel);
                }
            }
        }
        self.res_dirs.sort();
        self.res_list.sort();
        self.res_dirty = false;
    }

    fn draw_font_picker(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        self.cv.fill_rect(0.0, 0.0, g.w, g.h, THEME.bg, 0.0);
        let top_h = 52.0 * u;
        self.cv.fill_rect(0.0, 0.0, g.w, top_h, THEME.panel, 0.0);
        self.ui.label(
            &mut self.cv,
            Rect::new(12.0 * u, 0.0, g.w - 130.0 * u, top_h),
            "Выбор шрифта",
            16.0 * u,
            THEME.text,
            0,
        );
        let close_r = Rect::new(g.w - 112.0 * u, 8.0 * u, 100.0 * u, 36.0 * u);
        if self
            .ui
            .button(&mut self.cv, close_r, "Отмена", 0, true, 13.0 * u)
        {
            self.font_pick = false;
            self.rule_font = None;
            self.rule_proj = false;
            return;
        }
        let mut opts: Vec<(String, String, &str)> =
            vec![("".into(), "По умолчанию".into(), "Встроенный шрифт")];
        for &(k, label, paths) in SYS_FONTS {
            if paths.iter().any(|p| std::path::Path::new(p).exists()) {
                opts.push((k.into(), label.into(), "Системный шрифт"));
            }
        }
        let mut proj_ttfs = Vec::new();
        collect_ttf(&self.dir, "", &mut proj_ttfs);
        proj_ttfs.sort();
        for p in proj_ttfs {
            let name = p.rsplit('/').next().unwrap_or(&p).to_string();
            opts.push((p, name, "Шрифт проекта (.ttf)"));
        }
        let cur_font = if self.rule_proj {
            self.rule_font
                .and_then(|ri| {
                    self.proj_rule_lines()
                        .get(ri)
                        .and_then(|l| crate::gfx::rich::parse_rules(l).into_iter().next())
                        .and_then(|r| r.st.font)
                })
                .unwrap_or_default()
        } else {
            match (self.sel, self.rule_font) {
                (Some(s), Some(ri)) => self
                    .rule_lines(self.node_idx(), s)
                    .get(ri)
                    .and_then(|l| crate::gfx::rich::parse_rules(l).into_iter().next())
                    .and_then(|r| r.st.font)
                    .unwrap_or_default(),
                (Some(s), None) => self.pr.nodes[self.node_idx()].elems[s].font.clone(),
                _ => String::new(),
            }
        };
        let bot_h = 56.0 * u;
        let area = Rect::new(
            8.0 * u,
            top_h + 8.0 * u,
            g.w - 16.0 * u,
            (g.h - top_h - bot_h - 16.0 * u).max(1.0),
        );
        self.ui.scroll(area, &mut self.scroll_fp, self.fp_h);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 4.0 * u - self.scroll_fp;
        let mut picked: Option<String> = None;
        for (spec, title, sub) in &opts {
            let active = *spec == cur_font;
            let r = Rect::new(area.x + 4.0 * u, y, area.w - 8.0 * u, 48.0 * u);
            y += 54.0 * u;
            let bg = if active {
                THEME.acc.alpha(0.28)
            } else if self.ui.held(r) {
                THEME.acc.alpha(0.18)
            } else {
                THEME.panel2
            };
            self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
            if active {
                self.cv
                    .stroke_rect(r.x, r.y, r.w, r.h, 1.5 * u, THEME.acc, 8.0 * u);
            }
            self.cv.fill_rect(
                r.x + 10.0 * u,
                r.y + 12.0 * u,
                24.0 * u,
                24.0 * u,
                Color::rgb(0x7f67be),
                5.0 * u,
            );
            self.cv.text(
                "Aa",
                r.x + 22.0 * u,
                r.y + 24.0 * u,
                11.0 * u,
                Color::WHITE,
                1,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 42.0 * u, r.y + 4.0 * u, r.w - 52.0 * u, 20.0 * u),
                title,
                14.0 * u,
                THEME.text,
                0,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 42.0 * u, r.y + 25.0 * u, r.w - 52.0 * u, 16.0 * u),
                sub,
                11.0 * u,
                THEME.dim,
                0,
            );
            if area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r) {
                picked = Some(spec.clone());
            }
        }
        self.fp_h = y + self.scroll_fp - area.y + 16.0 * u;
        self.cv.reset_clip();
        let imp_r = Rect::new(12.0 * u, g.h - bot_h + 6.0 * u, g.w - 24.0 * u, 42.0 * u);
        if self.ui.button(
            &mut self.cv,
            imp_r,
            "+ Импорт .ttf с устройства",
            1,
            true,
            14.0 * u,
        ) {
            self.ask_pick_font();
        }
        if let Some(spec) = picked {
            let ni = self.node_idx();
            let rf = self.rule_font.take();
            let rp = self.rule_proj;
            self.rule_proj = false;
            if rp {
                if let Some(ri) = rf {
                    self.proj_rule_edit(ri, |r| {
                        r.st.font = if spec.is_empty() { None } else { Some(spec) }
                    });
                }
            } else if let (Some(sel), Some(ri)) = (self.sel, rf) {
                self.rule_edit(ni, sel, ri, |r| {
                    r.st.font = if spec.is_empty() { None } else { Some(spec) }
                });
            } else if let Some(sel) = self.sel {
                self.pr.nodes[ni].elems[sel].font = spec;
                self.save();
            }
            self.font_pick = false;
        }
    }

    fn draw_node_picker(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        self.cv.fill_rect(0.0, 0.0, g.w, g.h, THEME.bg, 0.0);
        let top_h = 52.0 * u;
        self.cv.fill_rect(0.0, 0.0, g.w, top_h, THEME.panel, 0.0);
        let title = if self.node_pick_mode == 1 {
            "Вставить сцену (.tsene)"
        } else {
            "Выбрать источник сцены"
        };
        self.ui.label(
            &mut self.cv,
            Rect::new(12.0 * u, 0.0, g.w - 130.0 * u, top_h),
            title,
            16.0 * u,
            THEME.text,
            0,
        );
        let close_r = Rect::new(g.w - 112.0 * u, 8.0 * u, 100.0 * u, 36.0 * u);
        if self
            .ui
            .button(&mut self.cv, close_r, "Отмена", 0, true, 13.0 * u)
        {
            self.node_pick_mode = 0;
            return;
        }
        let others: Vec<(String, String, String)> = self
            .pr
            .nodes
            .iter()
            .filter(|n| n.id != self.cur)
            .map(|n| {
                (
                    n.id.clone(),
                    n.name.clone(),
                    res::disp(&self.pr.node_tsene_rel(n)),
                )
            })
            .collect();
        let area = Rect::new(
            8.0 * u,
            top_h + 8.0 * u,
            g.w - 16.0 * u,
            (g.h - top_h - 16.0 * u).max(1.0),
        );
        self.ui.scroll(area, &mut self.scroll_np, self.np_h);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 4.0 * u - self.scroll_np;
        let mut picked: Option<String> = None;
        for (id, name, path) in &others {
            let r = Rect::new(area.x + 4.0 * u, y, area.w - 8.0 * u, 46.0 * u);
            y += 52.0 * u;
            self.cv.fill_rect(
                r.x,
                r.y,
                r.w,
                r.h,
                if self.ui.held(r) {
                    THEME.acc.alpha(0.25)
                } else {
                    THEME.panel2
                },
                12.0 * u,
            );
            draw_kind_icon(
                &mut self.cv,
                r.x + 10.0 * u,
                r.y + 11.0 * u,
                24.0 * u,
                "node",
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 42.0 * u, r.y + 4.0 * u, r.w - 52.0 * u, 20.0 * u),
                name,
                14.0 * u,
                THEME.text,
                0,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(r.x + 42.0 * u, r.y + 24.0 * u, r.w - 52.0 * u, 16.0 * u),
                path,
                11.0 * u,
                THEME.dim,
                0,
            );
            if area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r) {
                picked = Some(id.clone());
            }
        }
        self.np_h = y + self.scroll_np - area.y + 16.0 * u;
        self.cv.reset_clip();
        if let Some(src_id) = picked {
            let ni = self.node_idx();
            let mode = self.node_pick_mode;
            self.node_pick_mode = 0;
            if mode == 1 {
                let id = self.pr.nodes[ni].new_elem_id("instance");
                let el = Element {
                    ty: ElemType::Instance,
                    id,
                    source: src_id,
                    x: 0.0,
                    y: 0.0,
                    w: 100.0,
                    h: 60.0,
                    ..Default::default()
                };
                self.pr.nodes[ni].elems.push(el);
                self.sel = Some(self.pr.nodes[ni].elems.len() - 1);
                self.scroll_r = 0.0;
                self.save();
            } else if let Some(sel) = self.sel {
                self.pr.nodes[ni].elems[sel].source = src_id;
                self.save();
            }
        }
    }

    fn draw_top_menu(&mut self, _ni: usize) {
        let (g, u) = (self.g, self.ui.u);
        let items: [(&str, Color); 4] = [
            ("Настройки проекта", THEME.text),
            ("Собрать APK", Color::rgb(0x2fb872)),
            ("Ориентация экрана", THEME.acc),
            ("Запуск проекта", THEME.text),
        ];
        let mw = 210.0 * u;
        let row_h = 38.0 * u;
        let mh = items.len() as f32 * row_h + 10.0 * u;
        let box_r = Rect::new((g.w - mw - 6.0 * u).max(6.0 * u), 44.0 * u, mw, mh);
        if self.top_menu_just_opened {
            self.top_menu_just_opened = false;
        } else if self.ui.p.released && !box_r.contains(self.ui.p.x, self.ui.p.y) {
            self.top_menu_open = false;
            return;
        }
        self.cv.shadow(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            10.0 * u,
            16.0 * u,
            Color::rgba(0, 150),
        );
        self.cv
            .fill_rect(box_r.x, box_r.y, box_r.w, box_r.h, THEME.panel2, 10.0 * u);
        self.cv.stroke_rect(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            u,
            THEME.acc.alpha(0.5),
            10.0 * u,
        );

        let mut act: Option<usize> = None;
        for (i, (label, col)) in items.iter().enumerate() {
            let r = Rect::new(
                box_r.x + 5.0 * u,
                box_r.y + 5.0 * u + i as f32 * row_h,
                box_r.w - 10.0 * u,
                row_h - 3.0 * u,
            );
            if self.ui.held(r) {
                self.cv
                    .fill_rect(r.x, r.y, r.w, r.h, THEME.acc.alpha(0.25), 6.0 * u);
            }
            let text = if i == 2 {
                format!("Ориентация: {}", self.pr.orientation.title())
            } else {
                (*label).to_string()
            };
            self.ui
                .label(&mut self.cv, r.inset(10.0 * u), &text, 13.0 * u, *col, 0);
            if self.ui.clicked(r) {
                act = Some(i);
            }
        }
        if let Some(i) = act {
            self.top_menu_open = false;
            match i {
                0 => {
                    self.proj_settings_open = true;
                    self.scroll_ps = 0.0;
                }
                1 => {
                    self.save();
                    self.pending.push(Request::ExportApk {
                        dir: self.dir.clone(),
                        name: self.pr.effective_app_name(),
                        pkg: self.pr.effective_package_name(),
                        version: self.pr.effective_version(),
                        icon: self.pr.app_icon.clone(),
                    });
                }
                2 => {
                    let next = self.pr.orientation.next();
                    self.set_project_orientation(next);
                }
                3 => {
                    if self.is_py_project() {
                        self.start_bot();
                        return;
                    }
                    self.playing = true;
                    self.hud_hidden = false;
                    self.drag = false;
                    let (p, st) = (self.pr.clone(), self.pr.start.clone());
                    self.pending.push(Request::Music {
                        cmd: "stopall".into(),
                        arg: String::new(),
                        volume: 0.0,
                    });
                    self.con_err_at_start = crate::core::log::error_count();
                    self.play.start(&p, &st);
                    self.preload_images();
                }
                _ => {}
            }
        }
    }

    fn draw_proj_settings(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        self.cv.fill_rect(0.0, 0.0, g.w, g.h, THEME.bg, 0.0);
        let top_h = 64.0 * u;
        let lifted = self.scroll_ps > 2.0 * u;
        let area = Rect::new(
            8.0 * u,
            top_h,
            g.w - 16.0 * u,
            (g.h - top_h - 4.0 * u).max(1.0),
        );
        self.ui.scroll(area, &mut self.scroll_ps, self.ps_h);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 4.0 * u - self.scroll_ps;
        let x0 = area.x + 4.0 * u;
        let iw = area.w - 8.0 * u;

        // заголовок раздела
        let sec = |ui: &Ui, cv: &mut Canvas, y: &mut f32, title: &str| {
            ui.section_title(cv, area.x, *y, title);
            *y += 36.0 * u;
        };
        // сноска под группой
        let note = |ui: &Ui, cv: &mut Canvas, y: &mut f32, text: &str| {
            ui.label(
                cv,
                Rect::new(area.x + 16.0 * u, *y + 2.0 * u, area.w - 32.0 * u, 18.0 * u),
                text,
                11.5 * u,
                THEME.dim,
                0,
            );
            *y += 24.0 * u;
        };
        // элемент списка со значением
        let item = |ui: &Ui,
                    cv: &mut Canvas,
                    y: &mut f32,
                    pos: (usize, usize),
                    t: &str,
                    sup: &str,
                    v: &str,
                    col: Color,
                    sw: Option<Color>|
         -> bool {
            let h = ui.item_h(sup);
            let r = Rect::new(x0, *y, iw, h);
            *y += h + 2.0 * u;
            ui.list_item(cv, area, r, pos, t, sup, v, col, sw)
        };
        // элемент с переключателем
        let toggle = |ui: &Ui,
                      cv: &mut Canvas,
                      y: &mut f32,
                      pos: (usize, usize),
                      t: &str,
                      sup: &str,
                      on: bool|
         -> bool {
            let h = ui.item_h(sup);
            let r = Rect::new(x0, *y, iw, h);
            *y += h + 2.0 * u;
            ui.switch_item(cv, area, r, pos, t, sup, on)
        };
        // элемент со степпером (− / +): 1 минус, 2 плюс, 3 нажатие на строку
        let step_item = |ui: &Ui,
                         cv: &mut Canvas,
                         y: &mut f32,
                         pos: (usize, usize),
                         k: &str,
                         v: &str|
         -> u8 {
            let r = Rect::new(x0, *y, iw, 56.0 * u);
            *y += 58.0 * u;
            ui.item_bg(cv, r, pos.0, pos.1, THEME.text);
            let bw = 40.0 * u;
            let p_r = Rect::new(r.x + r.w - 16.0 * u - bw, r.cy() - bw / 2.0, bw, bw);
            let m_r = Rect::new(p_r.x - 8.0 * u - bw, p_r.y, bw, bw);
            ui.label(
                cv,
                Rect::new(r.x + 16.0 * u, r.y, (m_r.x - r.x - 80.0 * u).max(40.0 * u), r.h),
                k,
                15.0 * u,
                THEME.text,
                0,
            );
            ui.label(
                cv,
                Rect::new(m_r.x - 76.0 * u, r.y, 68.0 * u, r.h),
                v,
                14.0 * u,
                THEME.acc,
                2,
            );
            let (m, p) = (ui.icon_btn(cv, m_r, "−"), ui.icon_btn(cv, p_r, "+"));
            if area.contains(ui.p.sx, ui.p.sy) {
                if m {
                    return 1;
                }
                if p {
                    return 2;
                }
                if ui.clicked(r) {
                    return 3;
                }
            }
            0
        };

        // ---------- Основные ----------
        sec(&self.ui, &mut self.cv, &mut y, "Основные");
        let eff_name = self.pr.effective_app_name();
        if item(&self.ui, &mut self.cv, &mut y, (0, 4), "Имя игры (APK)", "", &eff_name, THEME.text, None) {
            self.ask("ps_app_name", "Имя приложения (APK)", &eff_name, false);
        }
        let start_name = self
            .pr
            .find(&self.pr.start)
            .map(|n| n.name.clone())
            .unwrap_or_else(|| self.pr.start.clone());
        if item(&self.ui, &mut self.cv, &mut y, (1, 4), "Главная сцена", "", &start_name, THEME.acc, None)
            && self.pr.nodes.len() > 1
        {
            let idx = self.pr.find_idx(&self.pr.start).unwrap_or(0);
            let next = (idx + 1) % self.pr.nodes.len();
            self.pr.start = self.pr.nodes[next].id.clone();
            self.save();
        }
        let orient_t = self.pr.orientation.title().to_string();
        if item(&self.ui, &mut self.cv, &mut y, (2, 4), "Ориентация", "", &orient_t, THEME.acc, None) {
            let next = self.pr.orientation.next();
            self.set_project_orientation(next);
        }
        let fps_t = self.pr.fps.title().to_string();
        if item(
            &self.ui,
            &mut self.cv,
            &mut y,
            (3, 4),
            "Частота кадров",
            "Действует при запуске игры",
            &fps_t,
            THEME.acc,
            None,
        ) {
            self.pr.fps = self.pr.fps.next();
            self.save();
            self.note(&format!("FPS проекта: {}", self.pr.fps.title()));
        }

        // ---------- Запуск игры ----------
        y += 12.0 * u;
        sec(&self.ui, &mut self.cv, &mut y, "Запуск игры");
        let (sc, sd) = (self.pr.show_console, self.pr.show_dots);
        if toggle(
            &self.ui,
            &mut self.cv,
            &mut y,
            (0, 2),
            "Консоль",
            "Кнопка «>_» поверх игры: print и ошибки",
            sc,
        ) {
            self.pr.show_console = !sc;
            if sc {
                self.play_con = false;
            }
            self.save();
        }
        if toggle(
            &self.ui,
            &mut self.cv,
            &mut y,
            (1, 2),
            "Кнопка «⋮»",
            "Выбор устройства для предпросмотра",
            sd,
        ) {
            self.pr.show_dots = !sd;
            if sd {
                self.dev_menu = false;
            }
            self.save();
        }
        note(
            &self.ui,
            &mut self.cv,
            &mut y,
            "Ошибки всё равно откроются в консоли после выхода из игры.",
        );

        // ---------- Android / APK ----------
        y += 8.0 * u;
        sec(&self.ui, &mut self.cv, &mut y, "Android и сборка APK");
        let has_icon = !self.pr.app_icon.is_empty();
        let n_apk = if has_icon { 4 } else { 3 };
        let eff_pkg = self.pr.effective_package_name();
        if item(&self.ui, &mut self.cv, &mut y, (0, n_apk), "Пакет (ID)", "", &eff_pkg, THEME.text, None) {
            self.ask(
                "ps_pkg",
                "Пакет Android (например com.artex.game)",
                &eff_pkg,
                false,
            );
        }
        let eff_ver = self.pr.effective_version();
        if item(&self.ui, &mut self.cv, &mut y, (1, n_apk), "Версия", "", &eff_ver, THEME.text, None) {
            self.ask("ps_ver", "Версия приложения", &eff_ver, false);
        }
        let icon_lbl = if has_icon {
            self.pr
                .app_icon
                .rsplit('/')
                .next()
                .unwrap_or(&self.pr.app_icon)
                .to_string()
        } else {
            "По умолчанию".to_string()
        };
        if item(
            &self.ui,
            &mut self.cv,
            &mut y,
            (2, n_apk),
            "Иконка (APK)",
            "",
            &icon_lbl,
            if has_icon { THEME.acc } else { THEME.dim },
            None,
        ) {
            self.proj_settings_open = false;
            self.ask_pick("ps_app_icon");
        }
        if has_icon
            && item(
                &self.ui,
                &mut self.cv,
                &mut y,
                (3, n_apk),
                "Сбросить иконку",
                "",
                "По умолчанию",
                THEME.danger,
                None,
            )
        {
            self.pr.app_icon.clear();
            self.save();
            self.note("Иконка APK сброшена");
        }
        y += 10.0 * u;
        let build_r = Rect::new(x0, y, iw, 52.0 * u);
        y += 52.0 * u + 8.0 * u;
        if self
            .ui
            .button(&mut self.cv, build_r, "Собрать APK", 1, true, 15.0 * u)
            && area.contains(self.ui.p.sx, self.ui.p.sy)
        {
            self.proj_settings_open = false;
            self.save();
            self.pending.push(Request::ExportApk {
                dir: self.dir.clone(),
                name: self.pr.effective_app_name(),
                pkg: self.pr.effective_package_name(),
                version: self.pr.effective_version(),
                icon: self.pr.app_icon.clone(),
            });
        }

        // ---------- Стили кусков текста ----------
        y += 8.0 * u;
        sec(&self.ui, &mut self.cv, &mut y, "Стили кусков текста (глобально)");
        let pr_lines = self.proj_rule_lines();
        if pr_lines.is_empty() {
            note(
                &self.ui,
                &mut self.cv,
                &mut y,
                "Правил нет. Добавьте — применится ко всем текстам проекта.",
            );
        }
        for (ri, line) in pr_lines.iter().enumerate() {
            let Some(rule) = crate::gfx::rich::parse_rules(line).into_iter().next() else {
                if item(
                    &self.ui,
                    &mut self.cv,
                    &mut y,
                    (0, 1),
                    &format!("Правило {} (?)", ri + 1),
                    "Не удалось разобрать — нажмите, чтобы исправить",
                    "",
                    THEME.danger,
                    None,
                ) {
                    self.ask(
                        &format!("proj_text_rule:{ri}"),
                        "Правило: число цвет=#ffcc00 размер=1.3 шрифт=… (пусто — удалить)",
                        line,
                        false,
                    );
                }
                y += 10.0 * u;
                continue;
            };
            let is_lang = matches!(rule.kind, crate::gfx::rich::Kind::Lang(_));
            let n_rule = if is_lang { 6 } else { 5 };
            let mut k = 0usize;
            let col = rule.st.color.unwrap_or(THEME.text);
            if item(
                &self.ui,
                &mut self.cv,
                &mut y,
                (k, n_rule),
                &format!("Правило {}", ri + 1),
                "",
                &format!("{}  ⟳", rule.kind.label()),
                col,
                None,
            ) {
                self.proj_rule_edit(ri, |x| x.kind = crate::gfx::rich::next_kind(&x.kind));
            }
            k += 1;
            if let crate::gfx::rich::Kind::Lang(ref lcode) = rule.kind {
                if item(
                    &self.ui,
                    &mut self.cv,
                    &mut y,
                    (k, n_rule),
                    "Язык (код / свой)",
                    "",
                    &format!("{lcode}  ✎"),
                    THEME.acc,
                    None,
                ) {
                    self.ask(
                        &format!("proj_rule_lang:{ri}"),
                        "Код языка (ru, en, uk, de, fr, ja, ko, zh, ar, ka, hy, any…)",
                        lcode,
                        false,
                    );
                }
                k += 1;
            }
            if item(
                &self.ui,
                &mut self.cv,
                &mut y,
                (k, n_rule),
                "Цвет",
                "",
                &rule
                    .st
                    .color
                    .map_or("как у текста".to_string(), |c| c.hex()),
                col,
                rule.st.color,
            ) {
                self.proj_settings_open = false;
                self.rule_proj = true;
                self.palette = format!("proj_rule_color:{ri}");
            }
            k += 1;
            if item(
                &self.ui,
                &mut self.cv,
                &mut y,
                (k, n_rule),
                "Шрифт",
                "",
                &rule
                    .st
                    .font
                    .as_deref()
                    .map_or("как у текста".to_string(), font_label),
                if rule.st.font.is_some() {
                    THEME.acc
                } else {
                    THEME.dim
                },
                None,
            ) {
                self.proj_settings_open = false;
                self.rule_proj = true;
                self.rule_font = Some(ri);
                self.font_pick = true;
                self.scroll_fp = 0.0;
            }
            k += 1;
            let zt = rule.st.size.map_or("×1".to_string(), |z| {
                format!("×{}", (z * 100.0).round() / 100.0)
            });
            match step_item(&self.ui, &mut self.cv, &mut y, (k, n_rule), "Размер", &zt) {
                1 => self.proj_rule_edit(ri, |x| {
                    x.st.size = Some((x.st.size.unwrap_or(1.0) - 0.1).max(0.3))
                }),
                2 => self.proj_rule_edit(ri, |x| {
                    x.st.size = Some((x.st.size.unwrap_or(1.0) + 0.1).min(4.0))
                }),
                3 => self.ask(
                    &format!("proj_rule_size:{ri}"),
                    "Размер куска (множитель, 0 = обычный)",
                    &rule.st.size.map_or(String::new(), |z| z.to_string()),
                    false,
                ),
                _ => {}
            }
            k += 1;
            if item(
                &self.ui,
                &mut self.cv,
                &mut y,
                (k, n_rule),
                "Удалить правило",
                "",
                "✕",
                THEME.danger,
                None,
            ) {
                self.proj_rule_remove(ri);
            }
            y += 10.0 * u;
        }
        let presets: [(&str, &str); 6] = [
            ("+ Текст", "текст цвет=#8ab4ff"),
            ("+ Числа", "число цвет=#ffffff"),
            ("+ Символы", "символ цвет=#ff6b9a"),
            ("+ Язык", "язык=ru цвет=#7dff9a"),
            ("+ Цифры #fc0", "число цвет=#ffcc00 размер=1.15"),
            ("Очистить все", ""),
        ];
        let cols = 3usize;
        let gap = 8.0 * u;
        let cw = (iw - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch = 36.0 * u;
        for (ci, (lbl, add)) in presets.iter().enumerate() {
            let col_i = ci % cols;
            let row_i = ci / cols;
            let cr = Rect::new(
                x0 + col_i as f32 * (cw + gap),
                y + row_i as f32 * (ch + gap),
                cw,
                ch,
            );
            let is_clear = ci == 5;
            let tc = if is_clear { THEME.danger } else { THEME.acc };
            if self.ui.pressed_tap(cr) {
                self.cv.fill_rect(cr.x, cr.y, cr.w, cr.h, tc.alpha(0.12), 10.0 * u);
            }
            self.cv
                .stroke_rect(cr.x, cr.y, cr.w, cr.h, u, THEME.line, 10.0 * u);
            self.ui.label(&mut self.cv, cr.inset(4.0 * u), lbl, 12.5 * u, tc, 1);
            if area.contains(self.ui.p.sx, self.ui.p.sy) && self.ui.clicked(cr) {
                if is_clear {
                    self.pr.text_rules.clear();
                } else {
                    let mut v = self.pr.text_rules.trim().trim_end_matches(';').to_string();
                    if !v.is_empty() {
                        v.push_str("; ");
                    }
                    v.push_str(add);
                    self.pr.text_rules = v;
                }
                self.save();
            }
        }
        y += 2.0 * (ch + gap) + 4.0 * u;
        let pr_cur = self.pr.text_rules.clone();
        if item(
            &self.ui,
            &mut self.cv,
            &mut y,
            (0, 1),
            "Правила строкой",
            "Редактировать вручную",
            if pr_cur.is_empty() { "нет" } else { "изменить" },
            THEME.dim,
            None,
        ) {
            self.ask(
                "proj_text_rules",
                "Глобальные правила через «;»: число цвет=#fc0; язык=ru шрифт=…",
                &pr_cur,
                false,
            );
        }

        // ---------- Папки ресурсов ----------
        y += 12.0 * u;
        sec(&self.ui, &mut self.cv, &mut y, "Папки ресурсов");
        let paths = self.pr.paths.clone();
        if item(&self.ui, &mut self.cv, &mut y, (0, 4), "Ноды", "", &paths.nodes, THEME.text, None) {
            self.ask("path_nodes", "Папка нод", &paths.nodes, false);
        }
        if item(&self.ui, &mut self.cv, &mut y, (1, 4), "Картинки", "", &paths.images, THEME.text, None) {
            self.ask("path_images", "Папка картинок", &paths.images, false);
        }
        if item(&self.ui, &mut self.cv, &mut y, (2, 4), "Звуки", "", &paths.sounds, THEME.text, None) {
            self.ask("path_sounds", "Папка звуков", &paths.sounds, false);
        }
        if item(&self.ui, &mut self.cv, &mut y, (3, 4), "Скрипты", "", &paths.scripts, THEME.text, None) {
            self.ask("path_scripts", "Папка скриптов", &paths.scripts, false);
        }

        self.ps_h = y + self.scroll_ps - area.y + 24.0 * u;
        self.cv.reset_clip();

        // верхняя панель рисуется поверх прокручиваемого содержимого
        if self.ui.top_app_bar(&mut self.cv, g.w, "Настройки проекта", lifted) {
            self.proj_settings_open = false;
        }
    }

    fn draw_ctx_menu(&mut self, ni: usize) {
        let Some((kind, idx, mx, my)) = self.ctx_menu else {
            return;
        };
        let (g, u) = (self.g, self.ui.u);
        let items: Vec<(&str, u8)> = if kind == 4 {
            let mut v = Vec::new();
            if self.clipboard.is_some() {
                v.push(("Вставить", 2));
            }
            v.push(("Удалить", 5));
            v
        } else if kind == 3 {
            vec![("Вставить", 2)]
        } else if kind == 1 {
            let mut v = vec![("Копировать", 0), ("Дублировать", 1)];
            if self.clipboard.is_some() {
                v.push(("Вставить", 2));
            }
            if idx < self.pr.nodes[ni].elems.len()
                && !self.pr.nodes[ni].elems[idx].parent.is_empty()
            {
                v.push(("В корень", 3));
            }
            v.push(("Удалить", 4));
            v
        } else {
            let mut v = vec![("Копировать путь", 10)];
            if self.res_clip.is_some() {
                v.push(("Вставить копию", 11));
            }
            v.push(("Переместить...", 13));
            v.push(("Удалить", 12));
            v
        };

        let mw = 168.0 * u;
        let row_h = 34.0 * u;
        let mh = items.len() as f32 * row_h + 10.0 * u;
        let bx = mx.clamp(6.0 * u, (g.w - mw - 6.0 * u).max(6.0 * u));
        let by = my.clamp(6.0 * u, (g.h - mh - 6.0 * u).max(6.0 * u));
        let box_r = Rect::new(bx, by, mw, mh);

        self.cv.overlay(Color::rgba(0, 110));
        self.cv
            .fill_rect(box_r.x, box_r.y, box_r.w, box_r.h, THEME.panel2, 12.0 * u);
        self.cv.stroke_rect(
            box_r.x,
            box_r.y,
            box_r.w,
            box_r.h,
            u,
            THEME.dim.alpha(0.45),
            12.0 * u,
        );

        let mut act: Option<u8> = None;
        for (k, (label, id)) in items.iter().enumerate() {
            let r = Rect::new(
                bx + 5.0 * u,
                by + 5.0 * u + k as f32 * row_h,
                mw - 10.0 * u,
                row_h - 3.0 * u,
            );
            let danger = *id == 4 || *id == 5 || *id == 12;
            let bg = if self.ui.held(r) {
                if danger {
                    THEME.danger.alpha(0.35)
                } else {
                    THEME.acc.alpha(0.28)
                }
            } else {
                THEME.panel
            };
            self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
            let tc = if danger { THEME.danger } else { THEME.text };
            self.ui
                .label(&mut self.cv, r.inset(8.0 * u), label, 12.0 * u, tc, 0);
            if self.ui.clicked(r) {
                act = Some(*id);
            }
        }

        if self.ui.p.released && !box_r.contains(self.ui.p.x, self.ui.p.y) {
            self.ctx_menu = None;
        }
        if let Some(a) = act {
            self.ctx_menu = None;
            match a {
                0 => {
                    if idx < self.pr.nodes[ni].elems.len() {
                        self.copy_elem(ni, idx);
                    }
                }
                1 => {
                    if idx < self.pr.nodes[ni].elems.len() {
                        let mut el = self.pr.nodes[ni].elems[idx].clone();
                        el.id = self.pr.nodes[ni].copy_id(&el.id);
                        el.x += 12.0;
                        el.y += 12.0;
                        self.pr.nodes[ni].elems.push(el);
                        self.sel = Some(self.pr.nodes[ni].elems.len() - 1);
                        self.save();
                    }
                }
                2 => self.paste_elem(ni),
                5 => self.delete_node(ni),
                3 => {
                    if idx < self.pr.nodes[ni].elems.len() {
                        self.pr.nodes[ni].elems[idx].parent.clear();
                        self.save();
                    }
                }
                4 => {
                    if idx < self.pr.nodes[ni].elems.len() {
                        let rem_id = self.pr.nodes[ni].elems[idx].id.clone();
                        self.pr.nodes[ni].elems.remove(idx);
                        for e in &mut self.pr.nodes[ni].elems {
                            if e.parent == rem_id {
                                e.parent.clear();
                            }
                        }
                        self.sel = None;
                        self.save();
                    }
                }
                10 => {
                    if let Some(p) = self.res_list.get(idx).cloned() {
                        let rp = res::res_path(&p);
                        self.res_clip = Some(p);
                        self.note(&format!("Скопировано: {rp}"));
                    }
                }
                11 => {
                    if let Some(src_rel) = self.res_clip.clone() {
                        let src_full = self.at(&src_rel);
                        let p = std::path::Path::new(&src_rel);
                        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("copy");
                        let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                        let parent = p.parent().and_then(|s| s.to_str()).unwrap_or("");
                        let mut n = 1;
                        let dst_rel = loop {
                            let cand = if ext.is_empty() {
                                format!("{stem}_copy{n}")
                            } else {
                                format!("{stem}_copy{n}.{ext}")
                            };
                            let rel = if parent.is_empty() {
                                cand
                            } else {
                                format!("{parent}/{cand}")
                            };
                            if !std::path::Path::new(&self.at(&rel)).exists() {
                                break rel;
                            }
                            n += 1;
                        };
                        if std::fs::copy(src_full, self.at(&dst_rel)).is_ok() {
                            self.res_dirty = true;
                            self.note("Файл вставлен");
                        }
                    }
                }
                13 => {
                    if let Some(rel) = self.res_list.get(idx).cloned() {
                        self.ask(
                            &format!("res_move:{idx}"),
                            "Новый путь в res/ (напр. scenes/lvl1.tsene)",
                            &rel,
                            false,
                        );
                    }
                }
                12 => {
                    if let Some(rel) = self.res_list.get(idx).cloned() {
                        let _ = std::fs::remove_file(self.at(&rel));
                        self.fix_refs(&rel, "");
                        self.res_dirty = true;
                        self.save();
                        self.note("Файл удалён");
                    }
                }
                _ => {}
            }
        }
    }

    fn draw_editor_panels(&mut self, ni: usize) {
        let (g, u) = (self.g, self.ui.u);
        let (left, right) = (g.left, g.right);
        self.cv
            .fill_rect(left.x, left.y, left.w, left.h, THEME.panel, 0.0);
        self.cv
            .fill_rect(right.x, right.y, right.w, right.h, THEME.panel, 0.0);
        self.ui.enabled = self.palette.is_empty()
            && self.godot_pick.is_none()
            && self.formula.is_none()
            && self.ctx_menu.is_none()
            && !self.top_menu_open;

        // --- верхняя панель + кнопка «⋮» ---
        let cols = if g.wide { 8 } else { 4 };
        let orient_label = format!("Проект: {}", self.pr.orientation.title());
        let ne = crate::core::log::error_count();
        let con_label = if ne > 0 {
            format!("Консоль ({ne})")
        } else {
            "Консоль".to_string()
        };
        let labels = [
            "Запуск",
            "Добавить",
            "Переменные",
            "Файлы",
            "Удалить",
            orient_label.as_str(),
            "Lua доки",
            con_label.as_str(),
        ];
        let mut hit = [false; 8];
        let dots_w = 38.0 * u;
        for (i, name) in labels.iter().enumerate() {
            let row = i / cols;
            let row_w = if row == 0 {
                g.w - dots_w - 4.0 * u
            } else {
                g.w
            };
            let bw = row_w / cols as f32;
            let r = Rect::new(
                (i % cols) as f32 * bw + 2.0 * u,
                row as f32 * 44.0 * u + 3.0 * u,
                bw - 4.0 * u,
                38.0 * u,
            );
            let style = match i {
                0 | 1 => 1,
                4 => 2,
                7 if ne > 0 => 2,
                _ => 0,
            };
            hit[i] = self.ui.button(&mut self.cv, r, name, style, true, 13.0 * u);
        }
        let dots_r = Rect::new(g.w - dots_w - 2.0 * u, 3.0 * u, dots_w, 38.0 * u);
        if self.ui.button(
            &mut self.cv,
            dots_r,
            "",
            if self.top_menu_open { 1 } else { 0 },
            true,
            14.0 * u,
        ) {
            self.top_menu_open = !self.top_menu_open;
            if self.top_menu_open {
                self.top_menu_just_opened = true;
            }
        }
        if hit[6] {
            self.docs_open = true;
            self.num = None;
        }
        if hit[7] {
            self.console_open = true;
            self.scroll_con = f32::MAX;
            self.con_h = 0.0;
            self.num = None;
        }
        for k in -1..=1 {
            self.cv.fill_ellipse(
                dots_r.cx(),
                dots_r.cy() + k as f32 * 5.5 * u,
                2.0 * u,
                2.0 * u,
                if self.top_menu_open {
                    ui::ON_ACC
                } else {
                    ui::ON_SEC_CONT
                },
            );
        }

        // --- вкладки нод сверху (как в Godot, с закрытием «×») ---
        self.open_tabs.retain(|tid| self.pr.find(tid).is_some());
        if !self.open_tabs.iter().any(|tid| tid == &self.cur) {
            self.open_tabs.push(self.cur.clone());
        }
        let tabs_y = if g.wide { 44.0 * u } else { 88.0 * u };
        let tabs_h = 30.0 * u;
        self.cv
            .fill_rect(0.0, tabs_y, g.w, tabs_h, THEME.panel, 0.0);
        self.cv
            .fill_rect(0.0, tabs_y + tabs_h - u, g.w, u, THEME.dim.alpha(0.25), 0.0);
        let tabs_meta: Vec<(String, String)> = self
            .open_tabs
            .iter()
            .filter_map(|tid| self.pr.find(tid).map(|n| (n.id.clone(), n.name.clone())))
            .collect();
        let can_close = tabs_meta.len() > 1;
        let tabs_view = Rect::new(2.0 * u, tabs_y, (g.w - 106.0 * u).max(40.0 * u), tabs_h);
        let tab_w = (tabs_view.w / tabs_meta.len().max(1) as f32).clamp(76.0 * u, 146.0 * u);
        let content_w = tabs_meta.len() as f32 * tab_w + 4.0 * u;
        if self.last_tab_cur != self.cur {
            if let Some(pos) = tabs_meta.iter().position(|(id, _)| id == &self.cur) {
                let x0 = pos as f32 * tab_w;
                let x1 = x0 + tab_w + 4.0 * u;
                if x0 < self.scroll_tabs {
                    self.scroll_tabs = x0;
                } else if x1 > self.scroll_tabs + tabs_view.w {
                    self.scroll_tabs = x1 - tabs_view.w;
                }
            }
            self.last_tab_cur = self.cur.clone();
        }
        self.ui
            .scroll_h(tabs_view, &mut self.scroll_tabs, content_w);
        let mut tx = tabs_view.x + 2.0 * u - self.scroll_tabs;
        let in_tabs_view = self.ui.p.sx >= tabs_view.x && self.ui.p.sx < tabs_view.x + tabs_view.w;
        let mut pick_node = self.cur.clone();
        let mut close_tab: Option<String> = None;
        let mut rename_node = false;
        self.cv
            .set_clip(tabs_view.x, tabs_view.y, tabs_view.w, tabs_view.h);
        for (id, name) in &tabs_meta {
            let r = Rect::new(tx, tabs_y + 3.0 * u, tab_w - 4.0 * u, tabs_h - 6.0 * u);
            if r.x + r.w > tabs_view.x && r.x < tabs_view.x + tabs_view.w {
                let is_cur = *id == self.cur;
                let bg = if is_cur {
                    THEME.acc.alpha(0.28)
                } else {
                    THEME.panel2
                };
                self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
                if is_cur {
                    self.cv.fill_rect(
                        r.x + 6.0 * u,
                        r.y + r.h - 2.0 * u,
                        r.w - 12.0 * u,
                        2.0 * u,
                        THEME.acc,
                        0.0,
                    );
                }
                let close_w = if can_close { 18.0 * u } else { 0.0 };
                let close_r = Rect::new(
                    r.x + r.w - close_w - 2.0 * u,
                    r.y + 2.0 * u,
                    close_w,
                    r.h - 4.0 * u,
                );
                let lbl_r = Rect::new(r.x + 6.0 * u, r.y, (r.w - close_w - 10.0 * u).max(8.0), r.h);
                self.ui.label(
                    &mut self.cv,
                    lbl_r,
                    name,
                    11.5 * u,
                    if is_cur { THEME.text } else { THEME.dim },
                    1,
                );
                if can_close {
                    self.cv
                        .text("x", close_r.cx(), close_r.cy(), 10.5 * u, THEME.dim, 1);
                }
                if in_tabs_view && can_close && self.ui.clicked(close_r) {
                    close_tab = Some(id.clone());
                } else if in_tabs_view && self.ui.clicked(r) {
                    if is_cur && self.sel.is_none() {
                        rename_node = true;
                    } else {
                        pick_node = id.clone();
                        self.sel = None;
                    }
                }
            }
            tx += tab_w;
        }
        self.cv.reset_clip();
        let add_tab_r = Rect::new(
            (tabs_view.x + content_w).min(g.w - 100.0 * u),
            tabs_y + 3.0 * u,
            28.0 * u,
            tabs_h - 6.0 * u,
        );
        if self
            .ui
            .button(&mut self.cv, add_tab_r, "+", 0, true, 14.0 * u)
        {
            let id = self.pr.new_node_id();
            let path = if self.res_dir.is_empty() {
                String::new()
            } else {
                format!("{}/{id}.tsene", self.res_dir)
            };
            let n = Node {
                id: id.clone(),
                name: id.clone(),
                path,
                ..Default::default()
            };
            self.ensure_node_dir(&n);
            self.pr.nodes.push(n);
            self.open_node_tab(&id);
            self.res_dirty = true;
            self.save();
        }
        let undo_r = Rect::new(g.w - 66.0 * u, tabs_y + 3.0 * u, 30.0 * u, tabs_h - 6.0 * u);
        let redo_r = Rect::new(g.w - 34.0 * u, tabs_y + 3.0 * u, 30.0 * u, tabs_h - 6.0 * u);
        let can_undo = !self.undo_stack.is_empty();
        let can_redo = !self.redo_stack.is_empty();
        self.cv.fill_rect(
            undo_r.x,
            undo_r.y,
            undo_r.w,
            undo_r.h,
            if can_undo { THEME.panel2 } else { THEME.panel },
            6.0 * u,
        );
        self.cv.text(
            "←",
            undo_r.cx(),
            undo_r.cy(),
            13.0 * u,
            if can_undo {
                THEME.text
            } else {
                THEME.dim.alpha(0.35)
            },
            1,
        );
        if can_undo && self.ui.clicked(undo_r) {
            self.undo();
        }
        self.cv.fill_rect(
            redo_r.x,
            redo_r.y,
            redo_r.w,
            redo_r.h,
            if can_redo { THEME.panel2 } else { THEME.panel },
            6.0 * u,
        );
        self.cv.text(
            "→",
            redo_r.cx(),
            redo_r.cy(),
            13.0 * u,
            if can_redo {
                THEME.text
            } else {
                THEME.dim.alpha(0.35)
            },
            1,
        );
        if can_redo && self.ui.clicked(redo_r) {
            self.redo();
        }

        if hit[1] {
            self.add_open = true;
            self.add_t = 0.0;
            self.scroll_a = 0.0;
        }
        if hit[2] {
            self.vars_open = true;
            self.scroll_v = 0.0;
            self.var_doomed = None;
        }
        if hit[3] {
            self.files = true;
            self.fdirty = true;
            self.scroll_f = 0.0;
            self.fsel.clear();
        }
        if hit[4] {
            match self.sel {
                Some(s) => {
                    let rem_id = self.pr.nodes[ni].elems[s].id.clone();
                    self.pr.nodes[ni].elems.remove(s);
                    for e in &mut self.pr.nodes[ni].elems {
                        if e.parent == rem_id {
                            e.parent.clear();
                        }
                    }
                }
                None => self.delete_node(ni),
            }
            self.sel = None;
            self.save();
        }
        if hit[5] {
            let next = self.pr.orientation.next();
            self.set_project_orientation(next);
        }

        if let Some(cid) = close_tab {
            self.open_tabs.retain(|t| t != &cid);
            if self.cur == cid {
                if let Some(next_id) = self.open_tabs.first().cloned() {
                    self.open_node_tab(&next_id);
                }
            } else {
                self.save();
            }
        } else if pick_node != self.cur {
            self.open_node_tab(&pick_node);
            self.res_dirty = true;
        }
        if rename_node {
            let nname = self.pr.nodes[self.node_idx()].name.clone();
            self.ask("node", "Имя ноды", &nname, false);
        }

        // --- левая панель: сверху дерево сцены (с drag-and-drop), снизу ресурсы ---
        let ni = self.node_idx();
        let node = self.pr.nodes[ni].clone();
        let row_h = 28.0 * u;
        let hdr_h = 22.0 * u;
        let tree_h = (left.h * 0.56).floor();
        let left_tree = Rect::new(left.x, left.y, left.w, tree_h);
        let left_res = Rect::new(left.x, left.y + tree_h, left.w, left.h - tree_h);

        // Заголовок дерева сцены
        let tree_hdr = Rect::new(left_tree.x, left_tree.y, left_tree.w, hdr_h);
        self.cv.fill_rect(
            tree_hdr.x,
            tree_hdr.y,
            tree_hdr.w,
            tree_hdr.h,
            THEME.panel2,
            0.0,
        );
        self.ui.label(
            &mut self.cv,
            tree_hdr.inset(6.0 * u),
            &format!("Сцена: {}", node.name),
            11.0 * u,
            THEME.dim,
            0,
        );
        if self.ui.clicked(tree_hdr) {
            self.sel = None;
        }

        let tree_area = Rect::new(
            left_tree.x,
            left_tree.y + hdr_h,
            left_tree.w,
            (left_tree.h - hdr_h).max(1.0),
        );
        let order = node.tree_order();
        if self.tree_drag.is_none() {
            self.ui.scroll(
                tree_area,
                &mut self.scroll_l,
                (order.len() + 1) as f32 * row_h + 8.0 * u,
            );
        }
        self.cv
            .set_clip(tree_area.x, tree_area.y, tree_area.w, tree_area.h);
        let mut y = tree_area.y + 4.0 * u - self.scroll_l;
        let mut tree_drop_target: Option<(usize, i8)> = None; // (target_ei, -1 before | 0 into | 1 after)
                                                              // корень дерева — сама нода, как в Godot
        {
            let r = Rect::new(
                tree_area.x + 3.0 * u,
                y,
                tree_area.w - 6.0 * u,
                row_h - 2.0 * u,
            );
            if self.sel.is_none() {
                self.cv
                    .fill_rect(r.x, r.y, r.w, r.h, THEME.acc.alpha(0.35), 6.0 * u);
                self.cv
                    .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.acc, 6.0 * u);
            } else if self.ui.held(r) {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 6.0 * u);
            }
            let s = r.h - 8.0 * u;
            let ix = r.x + 5.0 * u;
            draw_kind_icon(&mut self.cv, ix, r.y + 4.0 * u, s, "node");
            self.ui.label(
                &mut self.cv,
                Rect::new(
                    ix + s + 5.0 * u,
                    r.y,
                    (r.w - s - 10.0 * u).max(12.0 * u),
                    r.h,
                ),
                &node.name,
                11.5 * u,
                THEME.text,
                0,
            );
            if tree_area.contains(self.ui.p.x, self.ui.p.y) && r.contains(self.ui.p.x, self.ui.p.y)
            {
                if self.ui.p.pressed {
                    self.hold_kind = 4;
                    self.hold_start = self.now;
                    self.hold_fired = false;
                }
                if let Some(drag_ei) = self.tree_drag {
                    self.cv
                        .stroke_rect(r.x, r.y, r.w, r.h, 1.5 * u, THEME.acc, 6.0 * u);
                    if self.ui.p.released && drag_ei < self.pr.nodes[ni].elems.len() {
                        self.pr.nodes[ni].elems[drag_ei].parent.clear();
                        self.save();
                    }
                }
            }
            if tree_area.contains(self.ui.p.x, self.ui.p.y)
                && self.ui.clicked(r)
                && !self.hold_fired
                && self.tree_drag.is_none()
            {
                if self.sel.is_none() {
                    self.ask("node", "Имя ноды", &node.name, false);
                }
                self.sel = None;
            }
            y += row_h;
        }
        for &(ei, depth) in &order {
            let e = &node.elems[ei];
            let r = Rect::new(
                tree_area.x + 3.0 * u,
                y,
                tree_area.w - 6.0 * u,
                row_h - 2.0 * u,
            );
            let handle_r = Rect::new(r.x + r.w - 22.0 * u, r.y, 22.0 * u, r.h);
            let active = Some(ei) == self.sel;
            if active {
                self.cv
                    .fill_rect(r.x, r.y, r.w, r.h, THEME.acc.alpha(0.35), 6.0 * u);
                self.cv
                    .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.acc, 6.0 * u);
            } else if self.ui.held(r) {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 6.0 * u);
            }

            let indent = ((depth.min(4) + 1) as f32) * 10.0 * u;
            let s = r.h - 8.0 * u;
            let ix = r.x + 5.0 * u + indent;
            draw_kind_icon(&mut self.cv, ix, r.y + 4.0 * u, s, elem_icon_kind(e.ty));
            let text_w = (handle_r.x - (ix + s + 5.0 * u)).max(12.0 * u);
            self.ui.label(
                &mut self.cv,
                Rect::new(ix + s + 5.0 * u, r.y, text_w, r.h),
                &e.id,
                11.5 * u,
                THEME.text,
                0,
            );
            self.cv.text(
                "≡",
                handle_r.x + handle_r.w / 2.0,
                handle_r.y + handle_r.h / 2.0,
                12.0 * u,
                THEME.dim,
                1,
            );

            if tree_area.contains(self.ui.p.x, self.ui.p.y) {
                if self.ui.p.pressed && handle_r.contains(self.ui.p.x, self.ui.p.y) {
                    self.tree_drag = Some(ei);
                    self.sel = Some(ei);
                } else if self.ui.p.pressed && r.contains(self.ui.p.x, self.ui.p.y) {
                    self.hold_kind = 1;
                    self.hold_idx = ei;
                    self.hold_start = self.now;
                    self.hold_fired = false;
                }
                if self.ui.clicked(r) && !self.hold_fired && self.tree_drag.is_none() {
                    if self.sel == Some(ei) {
                        self.ask("id", "Имя элемента", &e.id, false);
                    } else {
                        self.scroll_r = 0.0;
                    }
                    self.sel = Some(ei);
                }
            }

            if let Some(drag_ei) = self.tree_drag {
                if r.contains(self.ui.p.x, self.ui.p.y) && drag_ei != ei {
                    let rel_y = (self.ui.p.y - r.y) / r.h.max(1.0);
                    let mode = if rel_y < 0.28 {
                        self.cv.fill_rect(r.x, r.y, r.w, 2.0 * u, THEME.acc, 0.0);
                        -1
                    } else if rel_y > 0.72 {
                        self.cv
                            .fill_rect(r.x, r.y + r.h - 2.0 * u, r.w, 2.0 * u, THEME.acc, 0.0);
                        1
                    } else {
                        self.cv
                            .stroke_rect(r.x, r.y, r.w, r.h, 1.5 * u, THEME.acc, 6.0 * u);
                        0
                    };
                    tree_drop_target = Some((ei, mode));
                }
            }
            y += row_h;
        }
        self.cv.reset_clip();
        if self.clipboard.is_some()
            && self.ui.p.pressed
            && tree_area.contains(self.ui.p.x, self.ui.p.y)
            && self.ui.p.y >= y
        {
            self.hold_kind = 3;
            self.hold_start = self.now;
            self.hold_fired = false;
        }

        if let Some(drag_ei) = self.tree_drag {
            if self.ui.p.released {
                if let Some((target_ei, mode)) = tree_drop_target {
                    let n_mut = &mut self.pr.nodes[ni];
                    if drag_ei < n_mut.elems.len()
                        && target_ei < n_mut.elems.len()
                        && drag_ei != target_ei
                    {
                        let drag_id = n_mut.elems[drag_ei].id.clone();
                        if mode == 0 {
                            if !n_mut.has_ancestor(target_ei, &drag_id) {
                                n_mut.elems[drag_ei].parent = n_mut.elems[target_ei].id.clone();
                                self.save();
                            } else {
                                self.note("Нельзя вложить в потомка");
                            }
                        } else {
                            let target_parent = n_mut.elems[target_ei].parent.clone();
                            let mut moved = n_mut.elems.remove(drag_ei);
                            if target_parent != moved.id {
                                moved.parent = target_parent;
                            }
                            let mut ins = if drag_ei < target_ei {
                                target_ei - 1
                            } else {
                                target_ei
                            };
                            if mode > 0 {
                                ins += 1;
                            }
                            let ins = ins.min(n_mut.elems.len());
                            n_mut.elems.insert(ins, moved);
                            self.sel = Some(ins);
                            self.save();
                        }
                    }
                }
                self.tree_drag = None;
            }
        }

        // Ресурсы проекта (нижняя часть левой панели)
        if self.res_dirty {
            self.refresh_res_list();
        }
        self.cv.fill_rect(
            left_res.x,
            left_res.y,
            left_res.w,
            u,
            THEME.dim.alpha(0.3),
            0.0,
        );
        let res_hdr = Rect::new(left_res.x, left_res.y + u, left_res.w, hdr_h);
        self.cv.fill_rect(
            res_hdr.x,
            res_hdr.y,
            res_hdr.w,
            res_hdr.h,
            THEME.panel2,
            0.0,
        );
        let hdr_title = if self.res_dir.is_empty() {
            "Ресурсы".to_string()
        } else {
            res::res_path(&self.res_dir)
        };
        let mk_w = 34.0 * u;
        self.ui.label(
            &mut self.cv,
            Rect::new(
                res_hdr.x + 6.0 * u,
                res_hdr.y,
                (res_hdr.w - mk_w - 10.0 * u).max(10.0),
                res_hdr.h,
            ),
            &hdr_title,
            11.0 * u,
            THEME.dim,
            0,
        );
        let mk_r = Rect::new(
            res_hdr.x + res_hdr.w - mk_w - 2.0 * u,
            res_hdr.y + 2.0 * u,
            mk_w,
            res_hdr.h - 4.0 * u,
        );
        if self.ui.button(&mut self.cv, mk_r, "+П", 0, true, 10.0 * u) {
            self.ask("res_mkdir", "Имя новой папки", "", false);
        }

        let res_area = Rect::new(
            left_res.x,
            left_res.y + hdr_h + u,
            left_res.w,
            (left_res.h - hdr_h - u).max(1.0),
        );
        let has_up = !self.res_dir.is_empty();
        let total_rows = (has_up as usize) + self.res_dirs.len() + self.res_list.len();
        self.ui.scroll(
            res_area,
            &mut self.scroll_res,
            total_rows as f32 * row_h + 8.0 * u,
        );
        self.cv
            .set_clip(res_area.x, res_area.y, res_area.w, res_area.h);
        let mut ry = res_area.y + 4.0 * u - self.scroll_res;
        let mut open_lua: Option<String> = None;
        let mut pick_img: Option<String> = None;
        let mut open_scene: Option<String> = None;

        if has_up {
            let r = Rect::new(
                res_area.x + 3.0 * u,
                ry,
                res_area.w - 6.0 * u,
                row_h - 2.0 * u,
            );
            if self.ui.held(r) {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 6.0 * u);
            }
            let s = r.h - 8.0 * u;
            let ix = r.x + 6.0 * u;
            self.cv
                .fill_rect(ix, r.y + 4.0 * u, s, s, Color::rgb(0x4b5563), 4.0 * u);
            self.cv
                .text("↑", ix + s / 2.0, r.y + r.h / 2.0, s * 0.7, Color::WHITE, 1);
            self.ui.label(
                &mut self.cv,
                Rect::new(ix + s + 5.0 * u, r.y, (r.x + r.w) - ix - s - 8.0 * u, r.h),
                ".. Назад",
                11.5 * u,
                THEME.acc,
                0,
            );
            if res_area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r) {
                self.res_dir = res::parent_of(&self.res_dir);
                self.scroll_res = 0.0;
                self.res_dirty = true;
            }
            ry += row_h;
        }

        let dirs_snapshot = self.res_dirs.clone();
        for dir_rel in dirs_snapshot {
            let r = Rect::new(
                res_area.x + 3.0 * u,
                ry,
                res_area.w - 6.0 * u,
                row_h - 2.0 * u,
            );
            if self.ui.held(r) {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 6.0 * u);
            }
            let s = r.h - 8.0 * u;
            let ix = r.x + 6.0 * u;
            draw_kind_icon(&mut self.cv, ix, r.y + 4.0 * u, s, "dir");
            let name = dir_rel.rsplit('/').next().unwrap_or(&dir_rel);
            self.ui.label(
                &mut self.cv,
                Rect::new(ix + s + 5.0 * u, r.y, (r.x + r.w) - ix - s - 8.0 * u, r.h),
                &format!("{name}/"),
                11.5 * u,
                THEME.text,
                0,
            );
            if res_area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r) {
                self.res_dir = dir_rel;
                self.scroll_res = 0.0;
                self.res_dirty = true;
            }
            ry += row_h;
        }

        let res_snapshot = self.res_list.clone();
        for (ri, rel) in res_snapshot.iter().enumerate() {
            let r = Rect::new(
                res_area.x + 3.0 * u,
                ry,
                res_area.w - 6.0 * u,
                row_h - 2.0 * u,
            );
            if self.ui.held(r) {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 6.0 * u);
            }
            let low = rel.to_lowercase();
            let is_scene = low.ends_with(".tsene");
            let is_lua = low.ends_with(".lua");
            let is_snd = low.ends_with(".wav") || low.ends_with(".mp3") || low.ends_with(".ogg");
            let is_img = low.ends_with(".png")
                || low.ends_with(".jpg")
                || low.ends_with(".jpeg")
                || low.ends_with(".webp")
                || low.ends_with(".bmp")
                || low.ends_with(".gif");
            let is_txt = low.ends_with(".txt")
                || low.ends_with(".json")
                || low.ends_with(".md")
                || low.ends_with(".cfg")
                || low.ends_with(".ini")
                || low.ends_with(".csv");
            let s = r.h - 8.0 * u;
            let ix = r.x + 6.0 * u;
            let kind = if is_scene {
                "node"
            } else if is_lua {
                "lua"
            } else if is_snd {
                "sound"
            } else if is_img {
                "image"
            } else {
                "file"
            };
            draw_kind_icon(&mut self.cv, ix, r.y + 4.0 * u, s, kind);
            let name = rel.rsplit('/').next().unwrap_or(rel);
            self.ui.label(
                &mut self.cv,
                Rect::new(ix + s + 5.0 * u, r.y, (r.x + r.w) - ix - s - 8.0 * u, r.h),
                name,
                11.5 * u,
                THEME.text,
                0,
            );

            if res_area.contains(self.ui.p.x, self.ui.p.y) {
                if self.ui.p.pressed && r.contains(self.ui.p.x, self.ui.p.y) {
                    self.hold_kind = 2;
                    self.hold_idx = ri;
                    self.hold_start = self.now;
                    self.hold_fired = false;
                }
                if self.ui.clicked(r) && !self.hold_fired {
                    if is_scene {
                        open_scene = Some(rel.clone());
                    } else if is_lua || is_txt {
                        open_lua = Some(rel.clone());
                    } else if is_snd {
                        self.pending.push(Request::Sound { path: self.at(rel) });
                    } else if is_img {
                        pick_img = Some(rel.clone());
                    }
                }
            }
            ry += row_h;
        }
        self.cv.reset_clip();

        // Проверка удержания (long-press)
        if self.hold_kind != 0 && !self.hold_fired {
            if !self.ui.p.down || self.ui.p.travel >= 10.0 * u {
                self.hold_kind = 0;
            } else if self.now - self.hold_start >= 0.42 {
                self.hold_fired = true;
                self.ctx_menu = Some((self.hold_kind, self.hold_idx, self.ui.p.x, self.ui.p.y));
                self.pan_drag = None;
                self.hold_kind = 0;
            }
        }
        if self.ui.p.released {
            self.hold_kind = 0;
            self.hold_fired = false;
        }

        if let Some(rel) = open_scene {
            let fname = rel.rsplit('/').next().unwrap_or(&rel);
            let stem = fname
                .strip_suffix(".tsene")
                .or_else(|| fname.strip_suffix(".TSENE"))
                .unwrap_or(fname);
            let found_id = self
                .pr
                .nodes
                .iter()
                .find(|n| self.pr.node_tsene_rel(n) == rel || n.name == stem || n.id == stem)
                .map(|n| (n.id.clone(), n.name.clone()));
            if let Some((nid, nname)) = found_id {
                self.open_node_tab(&nid);
                self.note(&format!("Сцена: {nname}"));
            } else {
                self.note("Сцена не найдена в проекте");
            }
        }
        if let Some(rel) = open_lua {
            let code = std::fs::read_to_string(self.at(&rel)).unwrap_or_default();
            self.ask_code("script", &res::res_path(&rel), &code, "lua");
        }
        if let Some(rel) = pick_img {
            let (w, h) = {
                let im = self.images.get(&self.at(&rel));
                (im.w, im.h)
            };
            if w > 0 {
                if let Some(s) = self.sel {
                    if self.pr.nodes[ni].elems[s].ty == ElemType::Image {
                        self.pr.nodes[ni].elems[s].text = res::res_path(&rel);
                        self.save();
                    } else {
                        let n = &mut self.pr.nodes[ni];
                        let el = Element {
                            ty: ElemType::Image,
                            id: n.new_elem_id("image"),
                            text: res::res_path(&rel),
                            x: 80.0,
                            y: 60.0,
                            w: 200.0,
                            h: 200.0 * h as f32 / w as f32,
                            ..Default::default()
                        };
                        n.elems.push(el);
                        self.sel = Some(n.elems.len() - 1);
                        self.save();
                    }
                } else {
                    let n = &mut self.pr.nodes[ni];
                    let el = Element {
                        ty: ElemType::Image,
                        id: n.new_elem_id("image"),
                        text: res::res_path(&rel),
                        x: 80.0,
                        y: 60.0,
                        w: 200.0,
                        h: 200.0 * h as f32 / w as f32,
                        ..Default::default()
                    };
                    n.elems.push(el);
                    self.sel = Some(n.elems.len() - 1);
                    self.save();
                }
            }
        }

        // --- правая панель: свойства ---
        let prop_row_h = 30.0 * u;
        self.ui.scroll(
            right,
            &mut self.scroll_r,
            self.right_h.max(16.0 * prop_row_h),
        );
        self.cv.set_clip(right.x, right.y, right.w, right.h);
        let mut y = right.y + 4.0 * u - self.scroll_r;
        let node = self.pr.nodes[ni].clone();
        if let Some(sel) = self.sel {
            let el = node.elems[sel].clone();
            let (aw, ah) = if !el.parent.is_empty() {
                node.elems
                    .iter()
                    .find(|p| p.id == el.parent)
                    .map_or((g.vw, g.vh), |p| (p.w, p.h))
            } else {
                (g.vw, g.vh)
            };
            let hh = if el.ty == ElemType::Sound {
                None
            } else {
                three(
                    &self.ui,
                    &mut self.cv,
                    right,
                    &mut y,
                    prop_row_h,
                    ["Лево", "Центр", "Право"],
                )
            };
            if let Some(h) = hh {
                self.pr.nodes[ni].elems[sel].x = ((aw - el.w) * h as f32 / 2.0).round();
                self.save();
            }
            let vv = if el.ty == ElemType::Sound {
                None
            } else {
                three(
                    &self.ui,
                    &mut self.cv,
                    right,
                    &mut y,
                    prop_row_h,
                    ["Верх", "Середина", "Низ"],
                )
            };
            if let Some(v) = vv {
                self.pr.nodes[ni].elems[sel].y = ((ah - el.h) * v as f32 / 2.0).round();
                self.save();
            }
            if el.ty != ElemType::Sound {
                if let Some(dir) = four(
                    &self.ui,
                    &mut self.cv,
                    right,
                    &mut y,
                    prop_row_h,
                    ["←", "↑", "↓", "→"],
                ) {
                    let e = &mut self.pr.nodes[ni].elems[sel];
                    match dir {
                        0 => e.x = (e.x - 1.0).round(),
                        1 => e.y = (e.y - 1.0).round(),
                        2 => e.y = (e.y + 1.0).round(),
                        _ => e.x = (e.x + 1.0).round(),
                    }
                    self.save();
                }
            }
            let r = |s: &mut Self, text: &str, active: bool, y: &mut f32| {
                let typed = s.num.as_ref().and_then(|n| {
                    let label = num_label(&n.what);
                    text.strip_prefix(label)?.strip_prefix(": ")?;
                    Some(format!("{label}: {}|", n.buf.as_ref().unwrap_or(&n.old)))
                });
                row(
                    &s.ui,
                    &mut s.cv,
                    right,
                    y,
                    prop_row_h,
                    typed.as_deref().unwrap_or(text),
                    active,
                    typed.is_some(),
                )
            };
            if r(self, &format!("Имя: {}  ✎", el.id), false, &mut y) {
                self.ask("id", "Имя элемента", &el.id, false);
            }
            if r(self, "Параметры ▸", true, &mut y) {
                self.insp_open = true;
                self.scroll_i = 0.0;
            }
            if r(self, "Блочный конструктор", !el.blocks.is_empty(), &mut y) {
                self.blocks_open = true;
                self.scroll_b = 0.0;
            }
            if el.ty == ElemType::Instance {
                let others: Vec<(String, String)> = self
                    .pr
                    .nodes
                    .iter()
                    .filter(|n| n.id != self.cur)
                    .map(|n| (n.id.clone(), n.name.clone()))
                    .collect();
                let src_name = self
                    .pr
                    .nodes
                    .iter()
                    .find(|n| n.id == el.source || n.name == el.source)
                    .map_or("нет", |n| n.name.as_str())
                    .to_string();

                if r(self, &format!("Источник: {src_name}"), true, &mut y) && !others.is_empty()
                {
                    self.node_pick_mode = 2;
                    self.scroll_np = 0.0;
                }
                if let Some(target_id) = self
                    .pr
                    .nodes
                    .iter()
                    .find(|n| n.id == el.source || n.name == el.source)
                    .map(|n| n.id.clone())
                {
                    if r(self, "Открыть сцену →", false, &mut y) {
                        self.open_node_tab(&target_id);
                        self.res_dirty = true;
                    }
                }
                let params = self.instance_params(&el);
                let exports = self.instance_exports(&el);
                for (name, is_img) in &params {
                    let cur = el
                        .overrides
                        .iter()
                        .find(|(k, _)| k == name)
                        .map(|(_, v)| v.clone());
                    let shown = cur.clone().unwrap_or_else(|| "—".into());
                    if r(self, &format!("{name}: {shown}"), cur.is_some(), &mut y) {
                        if *is_img {
                            self.ask_pick(&format!("ovr_img:{name}"));
                        } else {
                            self.ask(
                                &format!("ovr_set:{name}"),
                                &format!("Значение для {{{name}}} (пусто = сбросить)"),
                                &cur.unwrap_or_default(),
                                false,
                            );
                        }
                    }
                }
                for exp in &exports {
                    if params.iter().any(|(n, _)| n == &exp.name) {
                        continue;
                    }
                    let cur = el
                        .overrides
                        .iter()
                        .find(|(k, _)| k == &exp.name)
                        .map(|(_, v)| v.clone());
                    let shown = cur.clone().unwrap_or_else(|| exp.default.clone());
                    if r(
                        self,
                        &format!("{}: {shown}", exp.name),
                        cur.is_some(),
                        &mut y,
                    ) {
                        if exp.ty == crate::lua::pp::ExportType::Bool {
                            let next = if shown == "true" { "false" } else { "true" };
                            self.set_override(ni, sel, &exp.name, next);
                            self.save();
                        } else {
                            self.ask(
                                &format!("ovr_set:{}", exp.name),
                                &format!("{} ({}, пусто = по умолчанию)", exp.name, exp.ty.label()),
                                &shown,
                                false,
                            );
                        }
                    }
                }
                for (oi, (ok, ov)) in el.overrides.iter().enumerate() {
                    if params.iter().any(|(n, _)| n == ok) || exports.iter().any(|e| &e.name == ok)
                    {
                        continue;
                    }
                    if r(self, &format!("{ok}: {ov}"), false, &mut y) {
                        self.ask(
                            &format!("ovr:{oi}"),
                            &format!("Значение для {ok} (пусто = удалить)"),
                            ov,
                            false,
                        );
                    }
                }
                if r(self, "Свой параметр +", false, &mut y) {
                    self.ask(
                        "ovr_add",
                        "ключ=значение (icon=res/images/a.png, hp.value=50)",
                        "",
                        false,
                    );
                }
            }
            let n0 = |v: f32| format!("{}", v.round() as i64);
            if el.ty != ElemType::Sound {
                if let Some(act) = two(
                    &self.ui,
                    &mut self.cv,
                    right,
                    &mut y,
                    prop_row_h,
                    ["По центру", "Дубль"],
                ) {
                    if act == 0 {
                        let e = &mut self.pr.nodes[ni].elems[sel];
                        e.x = ((aw - e.w) / 2.0).round();
                        e.y = ((ah - e.h) / 2.0).round();
                        self.save();
                    } else {
                        let mut dup = self.pr.nodes[ni].elems[sel].clone();
                        dup.id = self.pr.nodes[ni].copy_id(&dup.id);
                        dup.x += 12.0;
                        dup.y += 12.0;
                        self.pr.nodes[ni].elems.push(dup);
                        self.sel = Some(self.pr.nodes[ni].elems.len() - 1);
                        self.save();
                    }
                }
                if matches!(el.ty, ElemType::Text | ElemType::Button) {
                    if r(self, &format!("Текст: {}", el.text), false, &mut y) {
                        self.ask(
                            "text",
                            "Текст ({переменная}, <шрифт=…>, <цвет=#fc0>)",
                            &el.text,
                            true,
                        );
                    }
                    if r(
                        self,
                        &format!("Шрифт: {}", font_label(&el.font)),
                        !el.font.is_empty(),
                        &mut y,
                    ) {
                        self.font_pick = true;
                        self.scroll_fp = 0.0;
                    }
                    let fs = if el.font_size > 0.0 {
                        format!("{}", el.font_size.round() as i64)
                    } else {
                        "авто".into()
                    };
                    if r(
                        self,
                        &format!("Размер текста: {fs}"),
                        el.font_size > 0.0,
                        &mut y,
                    ) {
                        self.ask(
                            "font_size",
                            "Размер текста (0 = авто)",
                            &format!("{}", el.font_size.round() as i64),
                            false,
                        );
                    }
                    if el.ty == ElemType::Text && r(self, "Рамка по тексту", false, &mut y)
                    {
                        let dir = self.dir.clone();
                        let shown = editor_vm::render(&el.text);
                        let max_w = (el.w - 8.0).max(4.0);
                        let max_h = (el.h - 6.0).max(4.0);
                        let max_fs = if el.font_size > 0.0 {
                            el.font_size
                        } else {
                            (el.h * 0.42).max(6.0)
                        };
                        let (real_fs, new_w, new_h) =
                            with_font(&mut self.cv, &mut self.fonts, &dir, &el.font, |cv| {
                                let (rfs, lines) = if el.font_size > 0.0 {
                                    cv.wrap_words(&shown, el.font_size, 6.0, max_w)
                                } else {
                                    cv.wrap_fit(&shown, max_fs, 6.0, max_w, max_h)
                                };
                                let tw = lines
                                    .iter()
                                    .map(|l| cv.text_width(l, rfs))
                                    .fold(0.0f32, f32::max);
                                let nw = (tw + 8.0 + el.text_stroke * 2.0).max(16.0).round();
                                let nh = (lines.len().max(1) as f32 * rfs * 1.2
                                    + 6.0
                                    + el.text_stroke * 2.0)
                                    .max(16.0)
                                    .round();
                                (rfs, nw, nh)
                            });
                        let e = &mut self.pr.nodes[ni].elems[sel];
                        let cx = e.x + e.w * 0.5;
                        let cy = e.y + e.h * 0.5;
                        e.x = (cx - new_w * 0.5).round();
                        e.y = (cy - new_h * 0.5).round();
                        e.w = new_w;
                        e.h = new_h;
                        if e.font_size <= 0.0 {
                            e.font_size = real_fs.round();
                        }
                        self.save();
                    }
                    if r(self, &format!("Цвет: {}", el.color.hex()), false, &mut y) {
                        self.palette = "color".into();
                    }
                }
                let par = if el.parent.is_empty() {
                    "нет".into()
                } else {
                    el.parent.clone()
                };
                if r(
                    self,
                    &format!("Родитель: {par}"),
                    !el.parent.is_empty(),
                    &mut y,
                ) {
                    self.ask("parent", "Родитель (имя или пусто)", &el.parent, false);
                }
                if r(self, &format!("X: {}", n0(el.x)), false, &mut y) {
                    self.ask("x", "X", &n0(el.x), false);
                }
                if r(self, &format!("Y: {}", n0(el.y)), false, &mut y) {
                    self.ask("y", "Y", &n0(el.y), false);
                }
                if r(self, &format!("Ширина: {}", n0(el.w)), false, &mut y) {
                    self.ask("w", "Ширина", &n0(el.w), false);
                }
                if r(self, &format!("Высота: {}", n0(el.h)), false, &mut y) {
                    self.ask("h", "Высота", &n0(el.h), false);
                }
                if r(
                    self,
                    &format!("Масштаб X: {}", (el.scale_x * 100.0).round() / 100.0),
                    (el.scale_x - 1.0).abs() > 0.001,
                    &mut y,
                ) {
                    self.ask(
                        "scale_x",
                        "Масштаб по ширине (1 = 100%)",
                        &format!("{}", (el.scale_x * 100.0).round() / 100.0),
                        false,
                    );
                }
                if r(
                    self,
                    &format!("Масштаб Y: {}", (el.scale_y * 100.0).round() / 100.0),
                    (el.scale_y - 1.0).abs() > 0.001,
                    &mut y,
                ) {
                    self.ask(
                        "scale_y",
                        "Масштаб по высоте (1 = 100%)",
                        &format!("{}", (el.scale_y * 100.0).round() / 100.0),
                        false,
                    );
                }
                let pr = if el.press < 1.0 {
                    format!("{}%", n0(el.press * 100.0))
                } else {
                    "нет".into()
                };
                if r(self, &format!("Нажатие: {pr}"), el.press < 1.0, &mut y) {
                    self.ask(
                        "press",
                        "Нажатие, % от размера",
                        &n0(el.press * 100.0),
                        false,
                    );
                }
                if el.ty == ElemType::Image {
                    if r(
                        self,
                        &format!("Файл: {}", res::res_path(&self.pr.img_rel(&el.text))),
                        false,
                        &mut y,
                    ) {
                        self.ask_pick("file");
                    }
                    if r(self, "Отразить по гориз.", el.flip_h, &mut y) {
                        self.pr.nodes[ni].elems[sel].flip_h = !el.flip_h;
                        self.save();
                    }
                } else {
                    if !matches!(el.ty, ElemType::Text | ElemType::Button) {
                        if r(self, &format!("Текст: {}", el.text), false, &mut y) {
                            self.ask(
                                "text",
                                "Текст ({таблица.поле}, {выражение}, <шрифт=…>)",
                                &el.text,
                                true,
                            );
                        }
                        if r(self, "ƒ Формула в тексте", false, &mut y) {
                            self.open_formula_editor("text", "Формула в тексте", &el.text, false);
                        }
                        let c_lbl = match el.fill_mode {
                            1 => "Градиент 1D".into(),
                            2 => "Градиент 2D".into(),
                            3 => "Текстура".into(),
                            _ => el.color.hex(),
                        };
                        if r(
                            self,
                            &format!("Цвет / Заливка: {c_lbl}"),
                            el.fill_mode != 0,
                            &mut y,
                        ) {
                            self.open_godot_picker("color");
                        }
                        if r(
                            self,
                            &format!("Шрифт: {}", font_label(&el.font)),
                            !el.font.is_empty(),
                            &mut y,
                        ) {
                            self.font_pick = true;
                            self.scroll_fp = 0.0;
                        }
                        let fs = if el.font_size > 0.0 {
                            n0(el.font_size)
                        } else {
                            "авто".into()
                        };
                        if r(
                            self,
                            &format!("Размер текста: {fs}"),
                            el.font_size > 0.0,
                            &mut y,
                        ) {
                            self.ask(
                                "font_size",
                                "Размер текста (0 = авто)",
                                &n0(el.font_size),
                                false,
                            );
                        }
                    }
                    if r(
                        self,
                        &format!("Обводка текста: {}", n0(el.text_stroke)),
                        el.text_stroke > 0.0,
                        &mut y,
                    ) {
                        self.ask("text_stroke", "Толщина обводки", &n0(el.text_stroke), false);
                    }
                    if el.text_stroke > 0.0
                        && r(
                            self,
                            &format!("Цвет обводки: {}", el.text_stroke_color.hex()),
                            false,
                            &mut y,
                        )
                    {
                        self.palette = "text_stroke_color".into();
                    }
                    if r(
                        self,
                        &format!("Обводка вниз: {}", n0(el.text_curve)),
                        el.text_curve.abs() > 0.01,
                        &mut y,
                    ) {
                        self.ask("text_curve", "Обводка вниз", &n0(el.text_curve), false);
                    }
                    // стили кусков текста (правила по символам): вид, цвет, шрифт, размер
                    let sel_i = sel;
                    let nrules = self.rule_lines(ni, sel_i).len();
                    for ri in 0..nrules {
                        let line = self.rule_lines(ni, sel_i)[ri].clone();
                        let Some(rule) = crate::gfx::rich::parse_rules(&line).into_iter().next()
                        else {
                            if r(self, &format!("<?> {line}"), true, &mut y) {
                                self.ask(&format!("text_rule:{ri}"), "Правило: число цвет=#ffcc00 размер=1.3 шрифт=… (пусто — удалить)", &line, false);
                            }
                            continue;
                        };
                        if r(
                            self,
                            &format!("Стиль: {}  (нажми — сменить вид)", rule.kind.label()),
                            true,
                            &mut y,
                        ) {
                            self.rule_edit(ni, sel_i, ri, |x| {
                                x.kind = crate::gfx::rich::next_kind(&x.kind)
                            });
                        }
                        if r(
                            self,
                            &format!(
                                "   Цвет: {}",
                                rule.st
                                    .color
                                    .map_or("как у текста".to_string(), |c| c.hex())
                            ),
                            false,
                            &mut y,
                        ) {
                            self.rule_proj = false;
                            self.palette = format!("rule_color:{ri}");
                        }
                        if r(
                            self,
                            &format!(
                                "   Шрифт: {}",
                                rule.st
                                    .font
                                    .as_deref()
                                    .map_or("как у элемента".to_string(), font_label)
                            ),
                            rule.st.font.is_some(),
                            &mut y,
                        ) {
                            self.rule_proj = false;
                            self.rule_font = Some(ri);
                            self.font_pick = true;
                            self.scroll_fp = 0.0;
                        }
                        if r(
                            self,
                            &format!(
                                "   Размер: {}",
                                rule.st.size.map_or("×1".to_string(), |z| format!(
                                    "×{}",
                                    (z * 100.0).round() / 100.0
                                ))
                            ),
                            false,
                            &mut y,
                        ) {
                            self.ask(
                                &format!("rule_size:{ri}"),
                                "Размер куска (множитель, 0 = обычный)",
                                &rule.st.size.map_or(String::new(), |z| z.to_string()),
                                false,
                            );
                        }
                        if r(self, "   Удалить стиль", false, &mut y) {
                            self.rule_remove(ni, sel_i, ri);
                        }
                    }
                    if r(self, "Стиль куска текста +", false, &mut y) {
                        self.ask(&format!("text_rule:{nrules}"), "Новое правило: текст / число / символ / язык=ru + цвет=#fc0 размер=1.3 шрифт=…", "число цвет=#ffcc00", false);
                    }
                }
                if el.ty != ElemType::Text
                    && r(
                        self,
                        &format!("Тень: {}", n0(el.shadow)),
                        el.shadow > 0.0,
                        &mut y,
                    )
                {
                    self.ask(
                        "shadow",
                        "Размытие тени (0 = чёткая/выкл)",
                        &n0(el.shadow),
                        false,
                    );
                }
                if r(
                    self,
                    &format!("Сдвиг тени X: {}", n0(el.shadow_x)),
                    el.shadow_x.abs() > 0.01,
                    &mut y,
                ) {
                    self.ask("shadow_x", "Сдвиг тени по X", &n0(el.shadow_x), false);
                }
                if r(
                    self,
                    &format!("Сдвиг тени Y: {}", n0(el.shadow_y)),
                    el.shadow_y.abs() > 0.01,
                    &mut y,
                ) {
                    self.ask("shadow_y", "Сдвиг тени по Y", &n0(el.shadow_y), false);
                }
                if (el.shadow > 0.0 || el.shadow_x.abs() > 0.01 || el.shadow_y.abs() > 0.01)
                    && r(
                        self,
                        &format!("Цвет тени: {}", el.shadow_color.hex()),
                        false,
                        &mut y,
                    )
                {
                    self.palette = "shadow_color".into();
                }
                if matches!(el.ty, ElemType::Rect | ElemType::Button | ElemType::Bar) {
                    let label = if self.corners_open {
                        "Углы ▾"
                    } else {
                        "Углы ▸"
                    };
                    if r(self, label, self.corners_open, &mut y) {
                        self.corners_open = !self.corners_open;
                    }
                    if self.corners_open {
                        let corners = [
                            ("Верхний левый", "radius_tl", el.radius_tl),
                            ("Верхний правый", "radius_tr", el.radius_tr),
                            ("Нижний левый", "radius_bl", el.radius_bl),
                            ("Нижний правый", "radius_br", el.radius_br),
                        ];
                        for (label, key, value) in corners {
                            if r(self, &format!("{label}: {}", n0(value)), false, &mut y) {
                                self.ask(key, label, &n0(value), false);
                            }
                        }
                    }
                }
                if r(
                    self,
                    &format!("Прозрачность: {}%", n0(el.alpha * 100.0)),
                    el.alpha < 0.99,
                    &mut y,
                ) {
                    self.ask(
                        "alpha",
                        "Прозрачность (0..100%)",
                        &n0(el.alpha * 100.0),
                        false,
                    );
                }
                if r(
                    self,
                    &format!("Слой (Z): {}", el.z_index),
                    el.z_index != 0,
                    &mut y,
                ) {
                    self.ask(
                        "z_index",
                        "Слой (Z-index)",
                        &format!("{}", el.z_index),
                        false,
                    );
                }
                if matches!(el.ty, ElemType::Rect | ElemType::Button | ElemType::Bar)
                    && r(
                        self,
                        &format!("Поворот: {}°", n0(el.rotation)),
                        el.rotation.abs() > 0.1,
                        &mut y,
                    )
                {
                    self.ask("rotation", "Поворот в градусах", &n0(el.rotation), false);
                }
                if el.ty != ElemType::Sound {
                    if r(self, "Твёрдый (стена)", el.solid, &mut y) {
                        self.pr.nodes[ni].elems[sel].solid = !el.solid;
                        self.save();
                    }
                    if r(self, "Фикс. HUD (экран)", el.fixed, &mut y) {
                        self.pr.nodes[ni].elems[sel].fixed = !el.fixed;
                        self.save();
                    }
                    if r(self, "Глобальный элемент", el.global, &mut y) {
                        self.pr.nodes[ni].elems[sel].global = !el.global;
                        self.save();
                    }
                    let grp = if el.group.is_empty() {
                        "нет".into()
                    } else {
                        el.group.clone()
                    };
                    if r(
                        self,
                        &format!("Группа: {grp}"),
                        !el.group.is_empty(),
                        &mut y,
                    ) {
                        self.ask("group", "Группа (wall, enemy, bullet...)", &el.group, false);
                    }
                }
            }
            if el.ty == ElemType::Bar {
                let fm_lbl = match el.fill_mode {
                    1 => "Градиент 1D",
                    2 => "Градиент 2D",
                    3 => "Изображение",
                    _ => "Цвет",
                };
                if r(
                    self,
                    &format!("Заливка шкалы: {fm_lbl}"),
                    el.fill_mode != 0,
                    &mut y,
                ) {
                    self.open_godot_picker("bar_fill");
                }
                let bg_lbl = if el.bg_texture.is_empty() {
                    "стандартный".into()
                } else {
                    res::res_path(&self.pr.img_rel(&el.bg_texture))
                };
                if r(
                    self,
                    &format!("Фон шкалы: {bg_lbl}"),
                    !el.bg_texture.is_empty(),
                    &mut y,
                ) {
                    self.open_godot_picker("bar_bg");
                }
                let vd = if el.value_var.is_empty() {
                    n0(el.value)
                } else {
                    format!("{{{}}}", el.value_var)
                };
                let ve = if el.value_var.is_empty() {
                    n0(el.value)
                } else {
                    el.value_var.clone()
                };
                if r(
                    self,
                    &format!("Значение: {vd}"),
                    !el.value_var.is_empty(),
                    &mut y,
                ) {
                    self.ask(
                        "value",
                        "Значение (число, формула или переменная)",
                        &ve,
                        false,
                    );
                }
                let md = if el.max_var.is_empty() {
                    n0(el.max_value)
                } else {
                    format!("{{{}}}", el.max_var)
                };
                let me = if el.max_var.is_empty() {
                    n0(el.max_value)
                } else {
                    el.max_var.clone()
                };
                if r(
                    self,
                    &format!("Максимум: {md}"),
                    !el.max_var.is_empty(),
                    &mut y,
                ) {
                    self.ask(
                        "max_value",
                        "Максимум (число, формула или переменная)",
                        &me,
                        false,
                    );
                }
            }
            if el.ty == ElemType::Joystick {
                if r(
                    self,
                    &format!(
                        "Стиль: {}",
                        crate::scene::model::joy_style_name(el.joy_style)
                    ),
                    el.joy_style != 0,
                    &mut y,
                ) {
                    self.pr.nodes[ni].elems[sel].joy_style = (el.joy_style + 1) % 4;
                    self.save();
                }
                let jt = if el.joy_target.is_empty() {
                    "нет".into()
                } else {
                    el.joy_target.clone()
                };
                if r(
                    self,
                    &format!("Цель: {jt}"),
                    !el.joy_target.is_empty(),
                    &mut y,
                ) {
                    self.ask(
                        "joy_target",
                        "ID объекта для движения (напр. player)",
                        &el.joy_target,
                        false,
                    );
                }
                if r(
                    self,
                    &format!("Скорость: {}", n0(el.joy_speed)),
                    false,
                    &mut y,
                ) {
                    self.ask(
                        "joy_speed",
                        "Скорость движения (px/сек)",
                        &n0(el.joy_speed),
                        false,
                    );
                }
            }
            if el.ty == ElemType::Sound {
                let fnm = if el.text.is_empty() {
                    "выбрать...".to_string()
                } else {
                    el.text.rsplit('/').next().unwrap_or(&el.text).to_string()
                };
                if r(self, &format!("Файл: {fnm}"), !el.text.is_empty(), &mut y) {
                    self.ask_pick("sound_el");
                    self.fdir = self.pr.paths.sounds.clone();
                }
                if r(
                    self,
                    if el.solid {
                        "Автозапуск: да"
                    } else {
                        "Автозапуск: нет"
                    },
                    el.solid,
                    &mut y,
                ) {
                    self.pr.nodes[ni].elems[sel].solid = !el.solid;
                    self.save();
                }
                let snd_global = el.global || el.fixed;
                if r(
                    self,
                    if snd_global {
                        "Глобальный: да"
                    } else {
                        "Глобальный: нет"
                    },
                    snd_global,
                    &mut y,
                ) {
                    let nv = !snd_global;
                    self.pr.nodes[ni].elems[sel].global = nv;
                    self.pr.nodes[ni].elems[sel].fixed = nv;
                    self.save();
                }
                let vol_pct = (el.value.clamp(0.0, 1.0) * 100.0).round() as i32;
                if let Some(b) = three(
                    &self.ui,
                    &mut self.cv,
                    right,
                    &mut y,
                    prop_row_h,
                    ["Громк. −", &format!("{vol_pct}%"), "Громк. +"],
                ) {
                    let nv = match b {
                        0 => (el.value - 0.1).clamp(0.0, 1.0),
                        2 => (el.value + 0.1).clamp(0.0, 1.0),
                        _ => 1.0,
                    };
                    self.pr.nodes[ni].elems[sel].value = (nv * 10.0).round() / 10.0;
                    self.save();
                }
                if !el.text.is_empty() && r(self, "▶ Проверить звук", false, &mut y)
                {
                    let p = self.at(&res::rel(&el.text));
                    self.pending.push(Request::Sound { path: p });
                }
            }
            if r(self, "Скрывать в редакторе", !el.editor_visible, &mut y) {
                self.pr.nodes[ni].elems[sel].editor_visible = !el.editor_visible;
                self.save();
            }
            if r(
                self,
                if el.script.is_empty() {
                    "Lua  +"
                } else {
                    "Lua: открыть"
                },
                !el.script.is_empty(),
                &mut y,
            ) {
                self.cv.reset_clip();
                self.open_script(ni, Some(sel));
            }
        } else {
            let r = |s: &mut Self, text: &str, active: bool, y: &mut f32| {
                let typed = s.num.as_ref().and_then(|n| {
                    let label = num_label(&n.what);
                    text.strip_prefix(label)?.strip_prefix(": ")?;
                    Some(format!("{label}: {}|", n.buf.as_ref().unwrap_or(&n.old)))
                });
                row(
                    &s.ui,
                    &mut s.cv,
                    right,
                    y,
                    prop_row_h,
                    typed.as_deref().unwrap_or(text),
                    active,
                    typed.is_some(),
                )
            };
            if r(self, "Параметры ▸", true, &mut y) {
                self.insp_open = true;
                self.scroll_i = 0.0;
            }
            if r(self, "Блочный конструктор", !node.blocks.is_empty(), &mut y) {
                self.blocks_open = true;
                self.scroll_b = 0.0;
            }
            let nvc = node.collected_local_vars().len();
            if r(self, &format!("Переменные <> ({nvc})"), nvc > 0, &mut y) {
                self.insp_open = true;
                self.scroll_i = 0.0;
            }
            if r(
                self,
                &format!(
                    "Ориентация: {}",
                    node.orient.map_or("как проект", |o| o.title())
                ),
                node.orient.is_some(),
                &mut y,
            ) {
                let next = next_node_orient(node.orient);
                self.set_node_orientation(ni, next);
            }
            let npath = self.pr.node_tsene_rel(&node);
            if r(
                self,
                &format!("Путь: {}", res::res_path(&npath)),
                false,
                &mut y,
            ) {
                self.ask("node_path", "Путь .tsene (внутри res/)", &npath, false);
            }
            if r(self, &format!("Нода: {}", node.name), false, &mut y) {
                self.ask("node", "Имя ноды", &node.name, false);
            }
            if r(self, &format!("Фон: {}", node.bg.hex()), false, &mut y) {
                self.palette = "bg".into();
            }
            if r(self, "Стартовая", self.pr.start == self.cur, &mut y) {
                self.pr.start = self.cur.clone();
                self.save();
            }
            if r(
                self,
                if node.global {
                    "Глобальная: да (поверх)"
                } else {
                    "Глобальная нода"
                },
                node.global,
                &mut y,
            ) {
                self.pr.nodes[ni].global = !node.global;
                self.save();
            }
            if !self.dir.is_empty()
                && std::path::Path::new(&format!("{}/bot.json", self.dir)).exists()
            {
                if let Some(link) = Self::py_link(&self.dir) {
                    let fname = std::path::Path::new(&link)
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if r(self, &format!("Python: {fname}"), true, &mut y) {
                        self.py_ext = link;
                        self.edit_py_entry();
                    }
                } else if r(self, "Python: bot.py", true, &mut y) {
                    let code =
                        std::fs::read_to_string(format!("{}/bot.py", self.dir)).unwrap_or_default();
                    self.cv.reset_clip();
                    self.ask_code("py_bot", "bot.py", &code, "txt");
                }
                if Self::py_link(&self.dir).is_none() && r(self, "requirements.txt", false, &mut y) {
                    let req = std::fs::read_to_string(format!("{}/requirements.txt", self.dir))
                        .unwrap_or_default();
                    self.cv.reset_clip();
                    self.ask_code("py_req", "requirements.txt", &req, "txt");
                }
                if self.bot_running && r(self, "Бот в фоне: логи", true, &mut y) {
                    self.bot_screen = true;
                    self.playing = true;
                }
            }
            if r(
                self,
                if node.script.is_empty() {
                    "Lua  +"
                } else {
                    "Lua: открыть"
                },
                !node.script.is_empty(),
                &mut y,
            ) {
                self.cv.reset_clip();
                self.open_script(ni, None);
            }
            if r(self, "Собрать APK", true, &mut y) {
                self.save();
                self.pending.push(Request::ExportApk {
                    dir: self.dir.clone(),
                    name: self.pr.effective_app_name(),
                    pkg: self.pr.effective_package_name(),
                    version: self.pr.effective_version(),
                    icon: self.pr.app_icon.clone(),
                });
            }
        }
        self.right_h = y + self.scroll_r - right.y + 8.0 * u;
        self.cv.reset_clip();
        if hit[0] {
            if self.is_py_project() {
                self.start_bot();
            } else {
                self.playing = true;
                self.drag = false;
                let (p, s) = (self.pr.clone(), self.pr.start.clone());
                self.pending.push(Request::Music {
                    cmd: "stopall".into(),
                    arg: String::new(),
                    volume: 0.0,
                });
                self.con_err_at_start = crate::core::log::error_count();
                self.play.start(&p, &s);
                self.preload_images();
            }
        }
    }

    /// Открыть полноэкранный Lua-редактор для скрипта ноды или элемента.
    pub fn open_script(&mut self, ni: usize, sel: Option<usize>) {
        let node = self.pr.nodes[ni].clone();
        let el = sel.map(|s| &node.elems[s]);
        let path = el.map_or(node.script.clone(), |e| e.script.clone());
        let mut use_path = path.clone();
        if use_path.is_empty() {
            let d = self.script_rel(&node, el);
            if std::path::Path::new(&self.at(&d)).exists() {
                use_path = d;
            }
        }
        let mut code = if use_path.is_empty() {
            String::new()
        } else {
            std::fs::read_to_string(self.at(&res::rel(&use_path))).unwrap_or_default()
        };
        if code.is_empty() {
            code = match el {
                Some(_) => "function onTap()\n    \nend\n".to_string(),
                None => match node.elems.first() {
                    Some(e) => format!(
                        "local {id} = ready(\"res/nodes/{n}/{id}\")\n\n{id}.onTap = function()\n    \nend\n",
                        id = e.id,
                        n = node.name
                    ),
                    None => String::new(),
                },
            };
        }
        let title = if use_path.is_empty() {
            res::res_path(&self.script_rel(&node, el))
        } else {
            res::res_path(&res::rel(&use_path))
        };
        self.ask_code("script", &title, &code, "lua");
    }
}

#[allow(clippy::too_many_arguments)]
fn row(
    ui: &Ui,
    cv: &mut Canvas,
    area: Rect,
    y: &mut f32,
    row_h: f32,
    text: &str,
    active: bool,
    editing: bool,
) -> bool {
    let u = ui.u;
    let r = Rect::new(area.x + 3.0 * u, *y, area.w - 6.0 * u, row_h - 2.0 * u);
    *y += row_h;
    let (bg, field) = (Color::rgb(0x36343b), Color::rgb(0x141218));
    let accent = Color::rgb(0xd0bcff);
    if let Some((label, value)) = text.split_once(": ") {
        cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
        let lw = r.w * 0.5;
        let lc = match label {
            "X" | "Масштаб X" => Color::rgb(0xff7085),
            "Y" | "Масштаб Y" => Color::rgb(0x9ee86f),
            _ => THEME.dim,
        };
        ui.label(
            cv,
            Rect::new(r.x, r.y, lw, r.h).inset(3.0 * u),
            label,
            11.0 * u,
            lc,
            0,
        );
        let v = Rect::new(r.x + lw, r.y + 2.0 * u, r.w - lw - 2.0 * u, r.h - 4.0 * u);
        if editing {
            cv.fill_rect(
                v.x - u,
                v.y - u,
                v.w + 2.0 * u,
                v.h + 2.0 * u,
                accent,
                9.0 * u,
            );
        }
        cv.fill_rect(v.x, v.y, v.w, v.h, field, 8.0 * u);
        ui.label(
            cv,
            v.inset(3.0 * u),
            value,
            11.5 * u,
            if active || editing {
                accent
            } else {
                THEME.text
            },
            0,
        );
    } else {
        cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
        ui.label(
            cv,
            r.inset(4.0 * u),
            text,
            11.5 * u,
            if active { accent } else { THEME.text },
            1,
        );
    }
    area.contains(ui.p.x, ui.p.y) && ui.clicked(r)
}

pub struct NumEdit {
    pub what: String,
    old: String,
    buf: Option<String>,
    sel: usize,
}

fn num_label(what: &str) -> &'static str {
    match what {
        "text" => "Текст",
        "id" => "Имя",
        "parent" => "Родитель",
        "x" => "X",
        "y" => "Y",
        "w" => "Ширина",
        "h" => "Высота",
        "scale_x" => "Масштаб X",
        "scale_y" => "Масштаб Y",
        "press" => "Нажатие",
        "font_size" => "Размер текста",
        "text_stroke" => "Обводка текста",
        "text_curve" => "Обводка вниз",
        _ => "Значение",
    }
}

/// «/2», «*3», «+10» считаются от старого значения; «-5» — просто отрицательное число.
pub fn eval_field(old: f32, s: &str) -> Option<f32> {
    let full = if s.starts_with(['*', '/', '+']) {
        format!("{old}{s}")
    } else {
        s.to_string()
    };
    let (mut sum, mut term, mut op, mut start) = (0.0f32, 0.0f32, '=', 0);
    let mut prev = None;
    for (i, c) in full.char_indices().chain([(full.len(), '=')]) {
        let binary = "+-*/=".contains(c)
            && (c == '=' || prev.is_some_and(|p: char| p.is_ascii_digit() || p == '.'));
        prev = Some(c);
        if !binary {
            continue;
        }
        let v: f32 = full[start..i].parse().ok()?;
        match op {
            '*' => term *= v,
            '/' => term /= v,
            '+' => {
                sum += term;
                term = v
            }
            '-' => {
                sum += term;
                term = -v
            }
            _ => term = v,
        }
        op = c;
        start = i + 1;
    }
    Some(sum + term).filter(|v| v.is_finite())
}

impl App {
    /// Применить набранное и закрыть поле.
    fn commit_field(&mut self) {
        let Some(n) = self.num.take() else { return };
        if Some(n.sel) != self.sel {
            return;
        }
        let Some(typed) = n.buf else { return };
        let val = if matches!(n.what.as_str(), "text" | "id" | "parent") {
            typed
        } else if typed.trim().is_empty() {
            return;
        } else if let Some(v) = eval_field(
            n.old.parse().unwrap_or(0.0),
            &typed.replace(',', ".").replace(' ', ""),
        ) {
            format!("{v}")
        } else {
            self.note("Не получилось посчитать");
            return;
        };
        self.editing = n.what;
        self.injected = Some(val);
    }
}

fn two(
    ui: &Ui,
    cv: &mut Canvas,
    area: Rect,
    y: &mut f32,
    row_h: f32,
    names: [&str; 2],
) -> Option<usize> {
    let u = ui.u;
    let bw = (area.w - 6.0 * u) / 2.0;
    let mut hit = None;
    for (i, n) in names.iter().enumerate() {
        let r = Rect::new(
            area.x + 3.0 * u + i as f32 * bw,
            *y,
            bw - 3.0 * u,
            row_h - 3.0 * u,
        );
        cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, r.h / 2.0);
        cv.stroke_rect(r.x, r.y, r.w, r.h, u, THEME.line, r.h / 2.0);
        ui.label(cv, r.inset(3.0 * u), n, 11.0 * u, THEME.text, 1);
        if area.contains(ui.p.x, ui.p.y) && ui.clicked(r) {
            hit = Some(i);
        }
    }
    *y += row_h;
    hit
}

fn four(
    ui: &Ui,
    cv: &mut Canvas,
    area: Rect,
    y: &mut f32,
    row_h: f32,
    names: [&str; 4],
) -> Option<usize> {
    let u = ui.u;
    let bw = (area.w - 6.0 * u) / 4.0;
    let mut hit = None;
    for (i, n) in names.iter().enumerate() {
        let r = Rect::new(
            area.x + 3.0 * u + i as f32 * bw,
            *y,
            bw - 3.0 * u,
            row_h - 3.0 * u,
        );
        cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, r.h / 2.0);
        cv.stroke_rect(r.x, r.y, r.w, r.h, u, THEME.line, r.h / 2.0);
        ui.label(cv, r.inset(2.0 * u), n, 12.0 * u, THEME.text, 1);
        if area.contains(ui.p.x, ui.p.y) && ui.clicked(r) {
            hit = Some(i);
        }
    }
    *y += row_h;
    hit
}

fn three(
    ui: &Ui,
    cv: &mut Canvas,
    area: Rect,
    y: &mut f32,
    row_h: f32,
    names: [&str; 3],
) -> Option<usize> {
    let u = ui.u;
    let bw = (area.w - 6.0 * u) / 3.0;
    let mut hit = None;
    for (i, n) in names.iter().enumerate() {
        let r = Rect::new(
            area.x + 3.0 * u + i as f32 * bw,
            *y,
            bw - 3.0 * u,
            row_h - 3.0 * u,
        );
        cv.fill_rect(r.x, r.y, r.w, r.h, THEME.panel2, 12.0 * u);
        ui.label(cv, r.inset(2.0 * u), n, 11.0 * u, THEME.text, 1);
        if area.contains(ui.p.x, ui.p.y) && ui.clicked(r) {
            hit = Some(i);
        }
    }
    *y += row_h;
    hit
}

/// Прилипание к краям, центру и другим элементам. Возвращает позицию направляющей или -1.
fn snap(
    boxes: &[(f32, f32, f32, f32)],
    sel: usize,
    pos: &mut f32,
    size: f32,
    full: f32,
    horizontal: bool,
    thr: f32,
) -> f32 {
    let (mut best, mut delta, mut guide) = (thr, 0.0f32, -1.0f32);
    let mut test = |target: f32, pos: f32| {
        for part in [0.0, 0.5, 1.0] {
            let d = target - (pos + size * part);
            if d.abs() < best {
                best = d.abs();
                delta = d;
                guide = target;
            }
        }
    };
    let p0 = *pos;
    test(full / 2.0, p0);
    test(0.0, p0);
    test(full, p0);
    for (i, &(ox, oy, ow, oh)) in boxes.iter().enumerate() {
        if i == sel {
            continue;
        }
        let (a, len) = if horizontal { (ox, ow) } else { (oy, oh) };
        test(a + len / 2.0, p0);
        test(a, p0);
        test(a + len, p0);
    }
    *pos += delta;
    guide
}

#[allow(clippy::too_many_arguments)]
pub fn draw_node(
    cv: &mut Canvas,
    images: &mut ImageCache,
    fonts: &mut std::collections::HashMap<String, Option<Font>>,
    dir: &str,
    images_dir: &str,
    n: &Node,
    dx: f32,
    dy: f32,
    g: &Geo,
    cam: (f32, f32, f32),
    joy: &std::collections::HashMap<usize, (Option<i32>, f32, f32)>,
    particles: &[crate::script::play::Particle],
    factor: &dyn Fn(&Element) -> f32,
    text_of: &dyn Fn(&str) -> String,
    playing: bool,
) {
    draw_node_ex(
        cv, images, fonts, dir, images_dir, n, dx, dy, g, cam, joy, particles, factor, text_of,
        playing, "",
    );
}

#[allow(clippy::too_many_arguments)]
pub fn draw_node_ex(
    cv: &mut Canvas,
    images: &mut ImageCache,
    fonts: &mut std::collections::HashMap<String, Option<Font>>,
    dir: &str,
    images_dir: &str,
    n: &Node,
    dx: f32,
    dy: f32,
    g: &Geo,
    cam: (f32, f32, f32),
    joy: &std::collections::HashMap<usize, (Option<i32>, f32, f32)>,
    particles: &[crate::script::play::Particle],
    factor: &dyn Fn(&Element) -> f32,
    text_of: &dyn Fn(&str) -> String,
    playing: bool,
    proj_rules: &str,
) {
    cv.set_transform(g.s, g.ox + dx * g.s, g.oy + dy * g.s);
    if !playing || dx != 0.0 || dy != 0.0 {
        cv.fill_rect(0.0, 0.0, g.vw, g.vh, n.bg, 0.0);
    }
    let mut order: Vec<usize> = (0..n.elems.len()).collect();
    order.sort_by_key(|&i| (n.elems[i].z_index, i));
    let (cam_x, cam_y, cam_zoom) = cam;
    let zoom = cam_zoom.max(0.05);

    let base = cv.clip_rect();
    let restore = |cv: &mut Canvas| {
        cv.set_clip(
            base.0 as f32,
            base.1 as f32,
            (base.2 - base.0) as f32,
            (base.3 - base.1) as f32,
        )
    };
    for idx in order {
        restore(cv);
        let el = &n.elems[idx];
        if !n.is_visible(idx, playing) || el.alpha <= 0.001 || (playing && el.ty == ElemType::Sound)
        {
            continue;
        }
        let f = if playing { factor(el) } else { 1.0 };
        let joy_hud = playing && el.ty == ElemType::Joystick && (el.fixed || !el.parent.is_empty());
        let (mut wx, mut wy) = if joy_hud {
            (el.x, el.y)
        } else {
            n.world_pos(idx)
        };
        let (mut sw, mut sh) = (el.w * el.scale_x, el.h * el.scale_y);
        wx -= (sw - el.w) * 0.5;
        wy -= (sh - el.h) * 0.5;
        let (mut rsx, mut rsy) = (el.scale_x, el.scale_y);
        if playing && !el.parent.is_empty() {
            let mut cur_p = el.parent.as_str();
            let mut hops = 0u8;
            while !cur_p.is_empty() && hops < 8 {
                hops += 1;
                if let Some(pi) = n.elems.iter().position(|e| e.id == cur_p) {
                    let p = &n.elems[pi];
                    if (p.scale_x - 1.0).abs() > 0.0001 || (p.scale_y - 1.0).abs() > 0.0001 {
                        let (pwx, pwy) = n.world_pos(pi);
                        let (pcx, pcy) = (pwx + p.w * 0.5, pwy + p.h * 0.5);
                        let (ecx, ecy) = (wx + sw * 0.5, wy + sh * 0.5);
                        sw *= p.scale_x;
                        sh *= p.scale_y;
                        rsx *= p.scale_x;
                        rsy *= p.scale_y;
                        wx = pcx + (ecx - pcx) * p.scale_x - sw * 0.5;
                        wy = pcy + (ecy - pcy) * p.scale_y - sh * 0.5;
                    }
                    cur_p = p.parent.as_str();
                } else {
                    break;
                }
            }
        }
        let rsm = rsx.min(rsy);
        let (rx, ry, rw, rh) = if playing && !el.fixed && !joy_hud {
            let cx = g.vw * 0.5 + (wx - cam_x) * zoom;
            let cy = g.vh * 0.5 + (wy - cam_y) * zoom;
            (cx * g.sx, cy * g.sy, sw * zoom * g.sx, sh * zoom * g.sy)
        } else {
            (wx * g.sx, wy * g.sy, sw * g.sx, sh * g.sy)
        };
        let (ex, ey, ew, eh) = (
            rx + rw * (1.0 - f) / 2.0,
            ry + rh * (1.0 - f) / 2.0,
            rw * f,
            rh * f,
        );
        if let Some(p) = n
            .find_idx(&el.parent)
            .filter(|&p| playing && n.elems[p].layout)
        {
            let (k, (px, py)) = (rw / sw.max(1.0), n.world_pos(p));
            let (x0, y0) = (rx + (px - wx) * k, ry + (py - wy) * k);
            let (x1, y1) = (x0 + n.elems[p].w * k, y0 + n.elems[p].h * k);
            let (cx0, cy0) = (x0.max(base.0 as f32), y0.max(base.1 as f32));
            cv.set_clip(
                cx0,
                cy0,
                (x1.min(base.2 as f32) - cx0).max(0.0),
                (y1.min(base.3 as f32) - cy0).max(0.0),
            );
        }
        let col = el.color.alpha(el.alpha);

        if (el.shadow > 0.0 || el.shadow_x.abs() > 0.01 || el.shadow_y.abs() > 0.01)
            && el.ty != ElemType::Text
        {
            let sc = el.shadow_color.alpha(el.alpha);
            let sox = el.shadow_x;
            let soy = if el.shadow_x.abs() < 0.01 && el.shadow_y.abs() < 0.01 {
                el.shadow * 0.3
            } else {
                el.shadow_y
            };
            match el.ty {
                ElemType::Circle | ElemType::Joystick => {
                    cv.shadow(ex + sox, ey + soy, ew, eh, ew.min(eh) / 2.0, el.shadow, sc)
                }
                _ => {
                    let radii = [el.radius_tl, el.radius_tr, el.radius_bl, el.radius_br];
                    cv.shadow_corners(
                        ex + sox,
                        ey + soy,
                        ew,
                        eh,
                        radii,
                        el.shadow,
                        sc,
                        el.rotation,
                    );
                }
            }
        }
        match el.ty {
            ElemType::Image => {
                let r = res::rel(&el.text);
                let rel_img = if r.contains('/') {
                    r
                } else {
                    res::join(images_dir, &r)
                };
                let path = format!("{dir}/{rel_img}");
                let (px, py, pw, ph) = (
                    g.ox + (ex + dx) * g.s,
                    g.oy + (ey + dy) * g.s,
                    ew * g.s,
                    eh * g.s,
                );
                // обычный случай: копия нужного размера лежит в кэше и рисуется простым копированием пикселей
                if let Some(sc) = images.get_scaled(&path, pw.round() as i32, ph.round() as i32) {
                    cv.blit_1to1(
                        &sc,
                        px.round() as i32,
                        py.round() as i32,
                        el.alpha,
                        el.flip_h,
                    );
                } else {
                    let im = images.get(&path);
                    cv.blit_ex(&im, px, py, pw, ph, el.alpha, el.flip_h);
                }
            }
            ElemType::Circle => {
                cv.fill_ellipse(ex + ew / 2.0, ey + eh / 2.0, ew / 2.0, eh / 2.0, col)
            }
            ElemType::Joystick => {
                let (cx, cy) = (ex + ew / 2.0, ey + eh / 2.0);
                let r = (ew.min(eh) / 2.0).max(4.0);
                let (jdx, jdy) = if playing {
                    joy.get(&idx).map_or((0.0, 0.0), |j| (j.1, j.2))
                } else {
                    (0.0, 0.0)
                };
                let kr = (r * 0.42).max(4.0);
                let kx = cx + jdx * (r - kr * 0.5);
                let ky = cy + jdy * (r - kr * 0.5);
                match el.joy_style % 4 {
                    1 => {
                        cv.fill_ellipse(
                            cx,
                            cy,
                            r,
                            r,
                            Color::rgba(0x0b0f19, (195.0 * el.alpha) as u8),
                        );
                        cv.stroke_ellipse(cx, cy, r, r, 2.5, col.alpha(0.9 * el.alpha));
                        cv.stroke_ellipse(
                            cx,
                            cy,
                            r * 0.72,
                            r * 0.72,
                            1.2,
                            col.alpha(0.45 * el.alpha),
                        );
                        cv.fill_ellipse(kx, ky, kr * 1.05, kr * 1.05, col.alpha(0.35 * el.alpha));
                        cv.fill_ellipse(kx, ky, kr * 0.82, kr * 0.82, col.alpha(0.95 * el.alpha));
                        cv.fill_ellipse(
                            kx,
                            ky,
                            (kr * 0.28).max(2.0),
                            (kr * 0.28).max(2.0),
                            Color::WHITE.alpha(0.85 * el.alpha),
                        );
                    }
                    2 => {
                        let rr = r * 0.38;
                        cv.fill_rect(
                            cx - r,
                            cy - r,
                            r * 2.0,
                            r * 2.0,
                            col.alpha(0.2 * el.alpha),
                            rr,
                        );
                        cv.stroke_rect(
                            cx - r,
                            cy - r,
                            r * 2.0,
                            r * 2.0,
                            2.0,
                            col.alpha(0.7 * el.alpha),
                            rr,
                        );
                        cv.fill_rect(
                            cx - r * 0.6,
                            cy - 1.0,
                            r * 1.2,
                            2.0,
                            col.alpha(0.22 * el.alpha),
                            0.0,
                        );
                        cv.fill_rect(
                            cx - 1.0,
                            cy - r * 0.6,
                            2.0,
                            r * 1.2,
                            col.alpha(0.22 * el.alpha),
                            0.0,
                        );
                        cv.fill_rect(
                            kx - kr,
                            ky - kr,
                            kr * 2.0,
                            kr * 2.0,
                            col.alpha(0.9 * el.alpha),
                            kr * 0.45,
                        );
                    }
                    3 => {
                        cv.fill_ellipse(
                            cx,
                            cy,
                            r,
                            r,
                            Color::rgba(0x141824, (190.0 * el.alpha) as u8),
                        );
                        cv.stroke_ellipse(cx, cy, r, r, 2.0, col.alpha(0.65 * el.alpha));
                        let arm = r * 0.68;
                        let th = (r * 0.24).max(4.0);
                        cv.fill_rect(
                            cx - arm,
                            cy - th * 0.5,
                            arm * 2.0,
                            th,
                            col.alpha(0.3 * el.alpha),
                            th * 0.4,
                        );
                        cv.fill_rect(
                            cx - th * 0.5,
                            cy - arm,
                            th,
                            arm * 2.0,
                            col.alpha(0.3 * el.alpha),
                            th * 0.4,
                        );
                        cv.fill_ellipse(kx, ky, kr * 0.9, kr * 0.9, col.alpha(0.9 * el.alpha));
                    }
                    _ => {
                        cv.fill_ellipse(cx, cy, r, r, col.alpha(0.22 * el.alpha));
                        cv.stroke_ellipse(cx, cy, r, r, 2.0, col.alpha(0.65 * el.alpha));
                        cv.fill_ellipse(kx, ky, kr, kr, col.alpha(0.85 * el.alpha));
                    }
                }
            }
            ElemType::Bar => {
                let radii = [el.radius_tl, el.radius_tr, el.radius_bl, el.radius_br];
                let mut drew_bg = false;
                if !el.bg_texture.is_empty() {
                    let bg_rel = res::img_rel(&el.bg_texture);
                    let bg_path = format!("{dir}/{bg_rel}");
                    let bg_im = images.get(&bg_path);
                    if bg_im.w > 0 {
                        cv.blit_bar_rot(&bg_im, ex, ey, ew, eh, 1.0, el.alpha, radii, el.rotation);
                        drew_bg = true;
                    }
                }
                if !drew_bg {
                    cv.fill_rect_rot(
                        ex,
                        ey,
                        ew,
                        eh,
                        Color::rgba(0x0d1017, (190.0 * el.alpha) as u8),
                        radii,
                        el.rotation,
                    );
                }
                let frac = (el.value / el.max_value.max(0.001)).clamp(0.0, 1.0);
                if frac > 0.001 {
                    match el.fill_mode {
                        1 if !el.grad_1d.is_empty() => {
                            cv.fill_gradient_1d_rot(
                                ex,
                                ey,
                                ew * frac,
                                eh,
                                &el.grad_1d,
                                col,
                                el.alpha,
                                radii,
                                el.rotation,
                            );
                        }
                        2 if el.grad_2d.is_some() => {
                            if let Some(ref g2) = el.grad_2d {
                                cv.fill_gradient_2d_rot(
                                    ex,
                                    ey,
                                    ew * frac,
                                    eh,
                                    g2,
                                    col,
                                    el.alpha,
                                    radii,
                                    el.rotation,
                                );
                            }
                        }
                        3 if !el.fill_texture.is_empty() => {
                            let f_rel = res::img_rel(&el.fill_texture);
                            let f_path = format!("{dir}/{f_rel}");
                            let fim = images.get(&f_path);
                            if fim.w > 0 {
                                cv.blit_bar_rot(
                                    &fim,
                                    ex,
                                    ey,
                                    ew,
                                    eh,
                                    frac,
                                    el.alpha,
                                    radii,
                                    el.rotation,
                                );
                            } else {
                                cv.fill_rect_rot(ex, ey, ew * frac, eh, col, radii, el.rotation);
                            }
                        }
                        _ => {
                            cv.fill_rect_rot(ex, ey, ew * frac, eh, col, radii, el.rotation);
                        }
                    }
                }
            }
            ElemType::Sound => {
                if !playing {
                    let radii = [10.0; 4];
                    cv.fill_rect_rot(ex, ey, ew, eh, Color::rgba(0x1f2838, 220), radii, 0.0);
                    cv.stroke_rect(ex, ey, ew, eh, 1.5, col.alpha(0.85), 10.0);
                    draw_kind_icon(
                        cv,
                        ex + ew * 0.5 - 12.0,
                        ey + eh * 0.5 - 12.0,
                        24.0,
                        "sound",
                    );
                }
            }
            ElemType::Text => {}
            _ => {
                let radii = [el.radius_tl, el.radius_tr, el.radius_bl, el.radius_br];
                match el.fill_mode {
                    1 if !el.grad_1d.is_empty() => {
                        cv.fill_gradient_1d_rot(
                            ex,
                            ey,
                            ew,
                            eh,
                            &el.grad_1d,
                            col,
                            el.alpha,
                            radii,
                            el.rotation,
                        );
                    }
                    2 if el.grad_2d.is_some() => {
                        if let Some(ref g2) = el.grad_2d {
                            cv.fill_gradient_2d_rot(
                                ex,
                                ey,
                                ew,
                                eh,
                                g2,
                                col,
                                el.alpha,
                                radii,
                                el.rotation,
                            );
                        }
                    }
                    _ => {
                        cv.fill_rect_rot(ex, ey, ew, eh, col, radii, el.rotation);
                    }
                }
            }
        }
        if !matches!(
            el.ty,
            ElemType::Image | ElemType::Joystick | ElemType::Sound
        ) && !el.text.is_empty()
        {
            let mut swapped_font: Option<Font> = None;
            if !el.font.is_empty() {
                if !fonts.contains_key(&el.font) {
                    fonts.insert(el.font.clone(), load_font_spec(dir, &el.font));
                }
                if let Some(Some(mut f)) = fonts.get_mut(&el.font).map(Option::take) {
                    cv.swap_font(&mut f);
                    swapped_font = Some(f);
                }
            }
            let shown = text_of(&el.text);
            let tcol = if el.ty == ElemType::Text {
                col
            } else {
                Color::WHITE.alpha(el.alpha)
            };
            let max_width = (ew - 8.0).max(4.0);
            let max_height = (eh - 6.0).max(4.0);
            let max_fs = if el.font_size > 0.0 {
                el.font_size * rsm
            } else {
                (eh * 0.42).max(6.0)
            };
            let eff_rules = if el.text_rules.trim().is_empty() {
                proj_rules
            } else {
                el.text_rules.as_str()
            };
            let rich = !eff_rules.is_empty() || shown.contains('<');
            let rich_runs = if rich {
                let rules = crate::gfx::rich::parse_rules(eff_rules);
                let rr = crate::gfx::rich::style_runs(&shown, &rules);
                if rr
                    .iter()
                    .any(|r| r.st != crate::gfx::rich::Style::default())
                    || shown.contains('<')
                {
                    Some(rr)
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(runs) = rich_runs {
                // текст с разными стилями кусков: свой перенос и своя отрисовка
                let base_font = el.font.clone();
                let fixed_h = el.ty == ElemType::Text && el.font_size > 0.0;
                let min_fs = 6.0f32;
                let mut fs = max_fs.max(min_fs);
                let lines = loop {
                    let lines = crate::gfx::rich::layout(&runs, max_width, &mut |t, st| {
                        rich_width(cv, fonts, dir, t, st, fs)
                    });
                    let wide_ok = lines.iter().all(|l| l.w <= max_width + 0.5);
                    let total_h: f32 = lines.iter().map(|l| fs * 1.2 * l.max_mul()).sum();
                    if (wide_ok && (fixed_h || total_h <= max_height)) || fs <= min_fs {
                        break lines;
                    }
                    fs = (fs * 0.92).max(min_fs);
                };
                let heights: Vec<f32> = lines.iter().map(|l| fs * 1.2 * l.max_mul()).collect();
                let total_h: f32 = heights.iter().sum();
                let prev_clip = if el.ty != ElemType::Text {
                    let c = cv.clip_rect();
                    cv.clip_intersect(
                        g.ox + (ex + dx) * g.s,
                        g.oy + (ey + dy) * g.s,
                        ew * g.s,
                        eh * g.s,
                    );
                    Some(c)
                } else {
                    None
                };
                let mut y = ey + (eh - total_h) / 2.0;
                for (line, h) in lines.iter().zip(heights.iter()) {
                    let yc = y + h / 2.0;
                    let mut x = ex + ew / 2.0 - line.w / 2.0;
                    let curve = (el.text_curve * rsm).clamp(0.0, 40.0);
                    for run in &line.runs {
                        let spec = run.st.font.clone().unwrap_or_else(|| base_font.clone());
                        let sz = fs * run.st.mul();
                        let rw = rich_width(cv, fonts, dir, &run.text, &run.st, fs);
                        if !run.text.trim().is_empty() {
                            let rc = run.st.color.map(|c| c.alpha(el.alpha)).unwrap_or(tcol);
                            let skip_swap = spec == base_font;
                            let (stroke, stroke_c, sx_, sy_, sh_c) = (
                                el.text_stroke,
                                el.text_stroke_color.alpha(el.alpha),
                                el.shadow_x,
                                el.shadow_y,
                                el.shadow_color.alpha(el.alpha),
                            );
                            let t = run.text.as_str();
                            let draw = |cv: &mut Canvas| {
                                for k in (1..=curve.round() as i32).rev() {
                                    cv.text_godot(
                                        t,
                                        x,
                                        yc + k as f32,
                                        sz,
                                        stroke_c,
                                        stroke,
                                        stroke_c,
                                        0.0,
                                        0.0,
                                        sh_c.alpha(0.0),
                                        0,
                                    );
                                }
                                cv.text_godot(
                                    t, x, yc, sz, rc, stroke, stroke_c, sx_, sy_, sh_c, 0,
                                );
                            };
                            if skip_swap {
                                draw(cv);
                            } else {
                                with_font(cv, fonts, dir, &spec, draw);
                            }
                        }
                        x += rw;
                    }
                    y += h;
                }
                if let Some(c) = prev_clip {
                    cv.restore_clip(c);
                }
                if let Some(mut f) = swapped_font {
                    cv.swap_font(&mut f);
                    fonts.insert(el.font.clone(), Some(f));
                }
                continue;
            }
            let (font_size, lines) = if el.ty == ElemType::Text && el.font_size > 0.0 {
                cv.wrap_words(&shown, el.font_size, 6.0, max_width)
            } else {
                cv.wrap_fit(&shown, max_fs, 6.0, max_width, max_height)
            };
            let line_h = font_size * 1.2;
            let total_h = lines.len() as f32 * line_h;
            let prev_clip = if el.ty != ElemType::Text {
                let c = cv.clip_rect();
                cv.clip_intersect(
                    g.ox + (ex + dx) * g.s,
                    g.oy + (ey + dy) * g.s,
                    ew * g.s,
                    eh * g.s,
                );
                Some(c)
            } else {
                None
            };
            for (i, line) in lines.iter().enumerate() {
                let baseline = ey + (eh - total_h) / 2.0 + line_h * (i as f32 + 0.5);
                let sc = el.text_stroke_color.alpha(el.alpha);
                for k in (1..=(el.text_curve * rsm).clamp(0.0, 40.0).round() as i32).rev() {
                    cv.text_godot(
                        line,
                        ex + ew / 2.0,
                        baseline + k as f32,
                        font_size,
                        sc,
                        el.text_stroke,
                        sc,
                        0.0,
                        0.0,
                        sc.alpha(0.0),
                        1,
                    );
                }
                cv.text_godot(
                    line,
                    ex + ew / 2.0,
                    baseline,
                    font_size,
                    tcol,
                    el.text_stroke,
                    sc,
                    el.shadow_x,
                    el.shadow_y,
                    el.shadow_color.alpha(el.alpha),
                    1,
                );
            }
            if let Some(c) = prev_clip {
                cv.restore_clip(c);
            }
            if let Some(mut f) = swapped_font {
                cv.swap_font(&mut f);
                fonts.insert(el.font.clone(), Some(f));
            }
        }
    }
    if playing && !particles.is_empty() {
        for pt in particles {
            let t = 1.0 - (pt.life / pt.max_life.max(0.01)).clamp(0.0, 1.0);
            let a = (1.0 - t).clamp(0.0, 1.0);
            let sz = pt.size + (pt.end_size - pt.size) * t;
            let px = (g.vw * 0.5 + (pt.x - cam_x) * zoom) * g.sx;
            let py = (g.vh * 0.5 + (pt.y - cam_y) * zoom) * g.sy;
            let r = (sz * zoom).max(1.0);
            let col = pt.color.alpha(a);
            match pt.shape {
                1 => cv.fill_rect(px - r, py - r, r * 2.0, r * 2.0, col, 0.0),
                2 => cv.stroke_ellipse(px, py, r, r, (1.5 * zoom).max(1.0), col),
                _ => cv.fill_ellipse(px, py, r, r, col),
            }
        }
    }
    restore(cv);
}

/// Основной цикл: платформа сама решает, как долго жить.
pub fn run(pf: &mut dyn Platform, root: &str) {
    let mut app = App::new(root);
    let prof = std::env::var("PN_PROF").is_ok();
    let mut pacer = crate::platform::Pacer::default();
    while pf.running() {
        let t0 = std::time::Instant::now();
        let drawn = app.frame(pf);
        let fps = app.fps_mode();
        pf.set_fps(fps.code());
        if prof {
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            if ms > 4.0 {
                eprintln!("[prof] кадр {ms:.1} мс");
            }
        }
        if drawn {
            pf.sleep_frame();
            // потолок FPS проекта (30/60/90/120); «от устройства» и «максимально» задаёт сам экран
            let wait = pacer.wait(pf.now(), fps.cap());
            pf.pace(wait);
        } else {
            pf.skipped();
            pacer.wait(pf.now(), None);
        }
    }
}

/// Перенос строки по словам под ширину `max_w` (слишком длинное слово режется по символам).
fn wrap_text(cv: &mut Canvas, line: &str, size: f32, max_w: f32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in line.split(' ') {
        let cand = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if cv.text_width(&cand, size) <= max_w {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        let mut chunk = String::new();
        for ch in word.chars() {
            chunk.push(ch);
            if cv.text_width(&chunk, size) > max_w && chunk.chars().count() > 1 {
                chunk.pop();
                out.push(std::mem::take(&mut chunk));
                chunk.push(ch);
            }
        }
        cur = chunk;
    }
    if !cur.is_empty() || out.is_empty() {
        out.push(cur);
    }
    out
}

pub fn next_node_orient(o: Option<Orientation>) -> Option<Orientation> {
    match o {
        None => Some(Orientation::Portrait),
        Some(Orientation::Portrait) => Some(Orientation::Landscape),
        Some(Orientation::Landscape) => Some(Orientation::Auto),
        Some(Orientation::Auto) => None,
    }
}

/// Строки в кавычках, оканчивающиеся на `.png`, из текста Lua-скрипта.
fn png_literals(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in src.lines() {
        let ch: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < ch.len() {
            let q = ch[i];
            if q == '"' || q == '\'' {
                let mut j = i + 1;
                let mut lit = String::new();
                while j < ch.len() && ch[j] != q {
                    if ch[j] == '\\' && j + 1 < ch.len() {
                        j += 1;
                    }
                    lit.push(ch[j]);
                    j += 1;
                }
                if j < ch.len() && lit.len() < 200 && lit.to_ascii_lowercase().ends_with(".png") {
                    out.push(lit);
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
    }
    out
}

fn fit_image_elem(e: &mut Element, path: &str) {
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" {
        return;
    }
    let iw = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as f32;
    let ih = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as f32;
    if iw > 0.0 && ih > 0.0 && e.w > 0.0 && e.h > 0.0 {
        let nw = e.h * (iw / ih);
        e.x += (e.w - nw) * 0.5;
        e.w = nw;
    }
}

pub fn elem_icon_kind(t: ElemType) -> &'static str {
    match t {
        ElemType::Text => "text",
        ElemType::Button => "button",
        ElemType::Circle => "circle",
        ElemType::Image => "image",
        ElemType::Joystick => "joystick",
        ElemType::Bar => "bar",
        ElemType::Sound => "sound",
        ElemType::Instance => "instance",
        _ => "rect",
    }
}

pub fn draw_kind_icon(cv: &mut Canvas, x: f32, y: f32, s: f32, kind: &str) {
    let col = match kind {
        "dir" => Color::rgb(0x7f67be),
        "node" => Color::rgb(0x8b5cf6),
        "lua" => Color::rgb(0x7f67be),
        "sound" => Color::rgb(0x06b6d4),
        "image" => Color::rgb(0xe0a82e),
        "text" => Color::rgb(0x7f67be),
        "button" => Color::rgb(0x3cb371),
        "circle" => Color::rgb(0xe8743b),
        "joystick" => Color::rgb(0x2fb8c4),
        "bar" => Color::rgb(0x34c77b),
        "instance" => Color::rgb(0x14b8a6),
        "font" => Color::rgb(0xec4899),
        "rect" => Color::rgb(0x8a63d2),
        _ => Color::rgb(0x6b7280),
    };
    let r = (s * 0.22).max(2.0);
    cv.fill_rect(x, y, s, s, col, r);
    let w = Color::WHITE;
    let p = s * 0.20;
    let iw = s - 2.0 * p;
    let lw = (s * 0.09).max(1.2);
    match kind {
        "dir" => {
            cv.fill_rect(x + p, y + p + s * 0.04, iw * 0.45, s * 0.14, w, lw);
            cv.fill_rect(x + p, y + p + s * 0.15, iw, iw * 0.68, w, lw);
        }
        "node" => {
            let d = iw * 0.34;
            cv.fill_rect(x + s * 0.5 - d * 0.5, y + p, d, d, w, lw);
            cv.fill_rect(x + p, y + s - p - d, d, d, w, lw);
            cv.fill_rect(x + s - p - d, y + s - p - d, d, d, w, lw);
            cv.line(
                x + s * 0.5,
                y + p + d,
                x + p + d * 0.5,
                y + s - p - d,
                lw,
                w,
            );
            cv.line(
                x + s * 0.5,
                y + p + d,
                x + s - p - d * 0.5,
                y + s - p - d,
                lw,
                w,
            );
        }
        "image" => {
            cv.stroke_rect(x + p, y + p + s * 0.05, iw, iw * 0.85, lw, w, lw);
            cv.fill_circle(x + p + iw * 0.30, y + p + iw * 0.32, s * 0.08, w);
            cv.line(
                x + p + iw * 0.18,
                y + s - p - s * 0.12,
                x + p + iw * 0.48,
                y + p + iw * 0.45,
                lw,
                w,
            );
            cv.line(
                x + p + iw * 0.48,
                y + p + iw * 0.45,
                x + p + iw * 0.82,
                y + s - p - s * 0.12,
                lw,
                w,
            );
        }
        "text" => {
            cv.fill_rect(x + p, y + p + s * 0.06, iw, lw * 1.4, w, 0.0);
            cv.fill_rect(
                x + s * 0.5 - lw * 0.7,
                y + p + s * 0.06,
                lw * 1.4,
                iw * 0.88,
                w,
                0.0,
            );
        }
        "button" => {
            cv.stroke_rect(
                x + p,
                y + s * 0.5 - iw * 0.32,
                iw,
                iw * 0.64,
                lw,
                w,
                lw * 1.5,
            );
            cv.fill_rect(
                x + p + iw * 0.2,
                y + s * 0.5 - lw * 0.6,
                iw * 0.6,
                lw * 1.2,
                w,
                lw,
            );
        }
        "circle" => {
            cv.fill_circle(x + s * 0.5, y + s * 0.5, iw * 0.42, w);
        }
        "joystick" => {
            cv.stroke_rect(x + p, y + p, iw, iw, lw, w, iw * 0.5);
            cv.fill_circle(x + s * 0.5, y + s * 0.5, iw * 0.22, w);
        }
        "bar" => {
            cv.stroke_rect(x + p, y + s * 0.5 - iw * 0.26, iw, iw * 0.52, lw, w, lw);
            cv.fill_rect(
                x + p + lw,
                y + s * 0.5 - iw * 0.26 + lw,
                iw * 0.55,
                iw * 0.52 - 2.0 * lw,
                w,
                0.0,
            );
        }
        "instance" => {
            let b = iw * 0.64;
            cv.stroke_rect(x + p, y + p, b, b, lw, w, lw);
            cv.fill_rect(x + s - p - b, y + s - p - b, b, b, w, lw);
        }
        "lua" => {
            cv.line(
                x + p + iw * 0.32,
                y + p + iw * 0.18,
                x + p + iw * 0.08,
                y + s * 0.5,
                lw,
                w,
            );
            cv.line(
                x + p + iw * 0.08,
                y + s * 0.5,
                x + p + iw * 0.32,
                y + s - p - iw * 0.18,
                lw,
                w,
            );
            cv.line(
                x + s - p - iw * 0.32,
                y + p + iw * 0.18,
                x + s - p - iw * 0.08,
                y + s * 0.5,
                lw,
                w,
            );
            cv.line(
                x + s - p - iw * 0.08,
                y + s * 0.5,
                x + s - p - iw * 0.32,
                y + s - p - iw * 0.18,
                lw,
                w,
            );
        }
        "sound" => {
            cv.fill_circle(x + p + iw * 0.26, y + s - p - iw * 0.20, s * 0.10, w);
            cv.fill_circle(x + s - p - iw * 0.20, y + s - p - iw * 0.26, s * 0.10, w);
            cv.line(
                x + p + iw * 0.34,
                y + s - p - iw * 0.20,
                x + p + iw * 0.34,
                y + p + iw * 0.14,
                lw,
                w,
            );
            cv.line(
                x + s - p - iw * 0.12,
                y + s - p - iw * 0.26,
                x + s - p - iw * 0.12,
                y + p + iw * 0.08,
                lw,
                w,
            );
            cv.line(
                x + p + iw * 0.34,
                y + p + iw * 0.14,
                x + s - p - iw * 0.12,
                y + p + iw * 0.08,
                lw * 1.4,
                w,
            );
        }
        "font" => {
            cv.text("Aa", x + s * 0.5, y + s * 0.5, s * 0.52, w, 1);
        }
        "rect" => {
            cv.stroke_rect(x + p, y + p, iw, iw, lw, w, lw);
        }
        _ => {
            cv.stroke_rect(x + p + iw * 0.08, y + p, iw * 0.84, iw, lw, w, lw);
            cv.line(
                x + p + iw * 0.24,
                y + p + iw * 0.36,
                x + s - p - iw * 0.24,
                y + p + iw * 0.36,
                lw,
                w,
            );
            cv.line(
                x + p + iw * 0.24,
                y + p + iw * 0.62,
                x + s - p - iw * 0.24,
                y + p + iw * 0.62,
                lw,
                w,
            );
        }
    }
}

#[cfg(test)]
mod delete_tests {
    use super::*;

    #[test]
    fn removes_whole_project_folder() {
        let root = std::env::temp_dir().join("pn_del_test");
        let _ = std::fs::remove_dir_all(&root);
        let proj = root.join("Проект");
        std::fs::create_dir_all(proj.join("images")).unwrap();
        std::fs::create_dir_all(proj.join("nodes/a b")).unwrap();
        std::fs::write(proj.join("project.lua"), "return {}").unwrap();
        std::fs::write(proj.join("images/x.png.rgba"), "1").unwrap();
        std::fs::write(proj.join("nodes/a b/n .tsene"), "1").unwrap();
        let mut app = App::new(root.to_str().unwrap());
        app.remove_project_dir(&proj);
        assert!(!proj.exists());
        assert!(app.message.is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod bot_tests {
    use super::*;

    fn app_with_bot(name: &str) -> App {
        let root = std::env::temp_dir().join(format!("pn_bt_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = root.join("bot");
        std::fs::create_dir_all(&p).unwrap();
        save_project(&Project::blank(p.to_str().unwrap(), "bot"));
        std::fs::write(p.join("bot.json"), "{}").unwrap();
        std::fs::write(p.join("bot.py"), "TOKEN = 'x'\n").unwrap();
        let mut app = App::new(root.to_str().unwrap());
        app.open(p.to_str().unwrap());
        app.pending.clear();
        app
    }

    fn python_actions(app: &App) -> Vec<String> {
        app.pending
            .iter()
            .filter_map(|r| match r {
                Request::Python { action, .. } => Some(action.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn running_bot_is_not_restarted_on_reentry() {
        let mut app = app_with_bot("reentry");
        app.start_bot();
        assert_eq!(python_actions(&app), vec!["bot_start"]);
        app.pending.clear();
        // вышли на экран редактора (бот остаётся жить в сервисе) и снова нажали «Запуск»
        app.bot_screen = false;
        app.playing = false;
        app.start_bot();
        assert!(python_actions(&app).is_empty(), "работающий бот перезапущен");
        assert!(app.bot_screen && app.playing && app.bot_running);
    }

    #[test]
    fn stopped_bot_starts_again() {
        let mut app = app_with_bot("restart");
        app.start_bot();
        app.stop_bot();
        app.pending.clear();
        app.start_bot();
        assert_eq!(python_actions(&app), vec!["bot_start"]);
        assert!(app.bot_running);
    }

    struct Res(std::collections::VecDeque<(char, String)>);
    impl Platform for Res {
        fn size(&mut self) -> (i32, i32) {
            (720, 1600)
        }
        fn poll(&mut self) -> Option<Ev> {
            None
        }
        fn present(&mut self, _: &[u32], _: i32, _: i32) {}
        fn request(&mut self, _: Request) {}
        fn poll_result(&mut self) -> Option<(char, String)> {
            self.0.pop_front()
        }
        fn set_state(&mut self, _: Orientation, _: bool) {}
        fn now(&self) -> f64 {
            1.0
        }
        fn sleep_frame(&mut self) {}
    }

    fn feed(app: &mut App, msgs: &[&str]) {
        let mut pf = Res(msgs.iter().map(|m| ('Y', m.to_string())).collect());
        app.handle_results(&mut pf);
    }

    #[test]
    fn java_state_is_the_source_of_truth() {
        let mut app = app_with_bot("sync");
        // приложение пересоздали, пока бот жив: Java присылает признак и весь журнал
        app.bot_logs.push("старое".into());
        feed(&mut app, &["LOGS:Подключено: @x\n<< hi\n>> hello"]);
        assert!(app.bot_running);
        assert_eq!(app.bot_logs, vec!["Подключено: @x", "<< hi", ">> hello"]);
        // «Бот остановлен» как обычная строка журнала больше не гасит состояние
        feed(&mut app, &["BOT:Бот остановлен"]);
        assert!(app.bot_running, "строка журнала не должна менять состояние");
        // состояние меняет только явный RUN:
        feed(&mut app, &["RUN:0"]);
        assert!(!app.bot_running);
        assert_eq!(app.bot_logs.last().unwrap(), "Бот остановлен");
        feed(&mut app, &["RUN:1"]);
        assert!(app.bot_running);
    }

    #[test]
    fn unrelated_error_does_not_mark_running_bot_stopped() {
        let mut app = app_with_bot("err");
        app.bot_running = true;
        app.bot_screen = true;
        feed(&mut app, &["ERR:Нет сети для библиотек"]);
        assert!(app.bot_running);
    }
}

#[cfg(test)]
mod wrap_tests {
    use super::*;

    #[test]
    fn long_log_lines_wrap_instead_of_shrinking() {
        let root = std::env::temp_dir().join(format!("pn_wrap_{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let mut app = App::new(root.to_str().unwrap());
        let cv = &mut app.cv;
        let line = "ERR: Этот скрипт нельзя выполнить: Python для Android не установлен и ещё очень длинная строка без конца";
        let rows = wrap_text(cv, line, 14.0, 200.0);
        assert!(rows.len() >= 3, "{rows:?}");
        for r in &rows {
            assert!(cv.text_width(r, 14.0) <= 200.5, "{r}");
        }
        assert_eq!(rows.join(" "), line);
        let long = "a".repeat(300);
        assert!(wrap_text(cv, &long, 14.0, 200.0).len() > 1);
    }
}
