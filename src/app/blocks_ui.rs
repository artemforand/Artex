//! Blueprints: графовый редактор логики (как в Unreal). Узлы с белыми exec-проводами
//! (порядок выполнения) и цветными проводами данных; компилируется в Lua (`scene::blocks::compile`).
use super::ui::THEME;
use super::App;
use crate::core::types::{Color, Rect};
use crate::gfx::canvas::Canvas;
use crate::scene::blocks::{self, Block, BlockCat, BlockKind, ALL_BLOCKS, FT};

fn cat_color(c: BlockCat) -> Color {
    match c {
        BlockCat::Event => Color::rgb(0x8c1d18),
        BlockCat::Control => Color::rgb(0x49454f),
        BlockCat::Look => Color::rgb(0x0842a0),
        BlockCat::Data => Color::rgb(0x0f5132),
        BlockCat::Net => Color::rgb(0x0b57d0),
        BlockCat::Lua => Color::rgb(0x4f378b),
        BlockCat::Pure => Color::rgb(0x004f58),
    }
}

fn cat_name(c: BlockCat) -> &'static str {
    match c {
        BlockCat::Event => "СОБЫТИЯ (красные «шапки»)",
        BlockCat::Control => "УПРАВЛЕНИЕ ПОТОКОМ",
        BlockCat::Look => "ОБЪЕКТ, ТЕКСТ, ТЕНЬ",
        BlockCat::Data => "ПЕРЕМЕННЫЕ И СЦЕНА",
        BlockCat::Net => "ИНТЕРНЕТ (HTTP И ССЫЛКИ)",
        BlockCat::Lua => "LUA (КОД, ФУНКЦИИ, ПЕРЕМЕННЫЕ)",
        BlockCat::Pure => "ДАННЫЕ (без exec): значения, математика, сравнение",
    }
}

const PIN_DATA: Color = Color::rgb(0xa8dab5);
const BODY: Color = Color::rgb(0x211f26);
const CHIP_BG: Color = Color::rgb(0x141218);
const CHIP_TX: Color = Color::rgb(0xe6e0e9);

// размеры в «единицах» (умножаются на u * zoom)
const HDR: f32 = 26.0;
const ROW: f32 = 24.0;
const NODE_W: f32 = 214.0;
const PURE_W: f32 = 178.0;
/// «Сравнить» шире: в нём строка с любым числом условий.
const COMPARE_W: f32 = 236.0;
const PIN_HIT: f32 = 15.0;
const MAX_W: f32 = 320.0;

/// Грубая ширина строки в единицах интерфейса (без доступа к шрифту).
fn est_w(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| if c.is_ascii() { 0.68 } else { 0.82 })
        .sum::<f32>()
        * size
}

/// Что сейчас делает палец на холсте Blueprint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BpDrag {
    Pan,
    Node {
        id: u32,
        gx: f32,
        gy: f32,
    },
    /// Тянем провод от выхода: exec (`data == false`, `slot` — номер выхода) или данных.
    Wire {
        from: u32,
        slot: u8,
        data: bool,
    },
    /// Нажали на пин: короткий тап отключает провод, движение — тянет его.
    PinPress {
        id: u32,
        slot: u8,
        data: bool,
        input: bool,
    },
    ChipPress {
        id: u32,
        field: u8,
    },
    DelPress {
        id: u32,
    },
    SeqAdd {
        id: u32,
    },
    SeqSub {
        id: u32,
    },
}

struct Lay {
    /// ширина колонки подписей полей
    lab: f32,
    w: f32,
    h: f32,
    fields: Vec<(blocks::Field, f32)>,
    exec_rows: usize,
}

fn shown_outs(b: &Block) -> Vec<String> {
    match b.kind {
        BlockKind::If | BlockKind::IfFloor | BlockKind::Branch => {
            if b.out[2] == 0 {
                vec!["True".into(), "False".into()]
            } else {
                vec!["True".into(), "False".into(), "Дальше".into()]
            }
        }
        BlockKind::Sequence => (0..b.out_count())
            .map(|i| format!("Выход {}", i + 1))
            .collect(),
        k => blocks::exec_outs(k)
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    }
}

fn lay(b: &Block) -> Lay {
    let pure = blocks::is_pure(b.kind);
    let outs = shown_outs(b).len();
    let exec_rows = if pure {
        1
    } else if blocks::has_exec_in(b.kind) {
        outs.max(1)
    } else {
        outs
    };
    let fl = blocks::fields(b.kind);
    let fields: Vec<(blocks::Field, f32)> = fl
        .into_iter()
        .enumerate()
        .map(|(i, f)| (f, HDR + (exec_rows + i) as f32 * ROW))
        .collect();
    let extra_ctrl = if b.kind == BlockKind::Sequence { 1 } else { 0 };
    let rows = exec_rows + fields.len() + extra_ctrl;
    // ширина считается по содержимому: подписи полей не обрезаются, заголовок помещается целиком
    let lab = fields
        .iter()
        .filter(|(f, _)| f.ft != FT::Param)
        .map(|(f, _)| est_w(f.label, 10.5))
        .fold(0.0f32, f32::max)
        + 24.0;
    let val_min = if b.kind == BlockKind::DCompare {
        150.0
    } else {
        104.0
    };
    let base = if b.kind == BlockKind::DCompare {
        COMPARE_W
    } else if pure {
        PURE_W
    } else {
        NODE_W
    };
    let mut w = base
        .max(lab + val_min)
        .max(est_w(b.kind.title(), 11.5) + 50.0);
    // порты с названиями («Тело», «Готово»…) справа не должны наезжать на заголовок/поля
    let out_w = shown_outs(b)
        .iter()
        .map(|s| est_w(s, 10.5))
        .fold(0.0f32, f32::max)
        + 24.0;
    if exec_rows > 0 && fields.is_empty() {
        w = w.max(out_w + 60.0);
    }
    Lay {
        lab,
        w: w.min(MAX_W),
        h: HDR + rows as f32 * ROW + 6.0,
        fields,
        exec_rows,
    }
}

/// Перенос по словам под ширину `maxw` (по реальным размерам шрифта).
fn wrap_text(cv: &mut Canvas, text: &str, size: f32, maxw: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_string()
        } else {
            format!("{cur} {word}")
        };
        if !cur.is_empty() && cv.text_width(&cand, size) > maxw {
            out.push(std::mem::take(&mut cur));
            cur = word.to_string();
        } else {
            cur = cand;
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn fit(cv: &mut Canvas, s: &str, size: f32, w: f32) -> String {
    if cv.text_width(s, size) <= w {
        return s.to_string();
    }
    // бинарный поиск по числу символов: O(log n) замеров вместо O(n)
    let ch: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, ch.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let t: String = ch[..mid].iter().collect();
        if cv.text_width(&format!("{t}…"), size) <= w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let t: String = ch[..lo].iter().collect();
    format!("{t}…")
}

/// Кривая Безье провода между двумя точками (экранные координаты).
fn wire(cv: &mut Canvas, a: (f32, f32), b: (f32, f32), width: f32, col: Color, k: f32) {
    let dx = ((b.0 - a.0).abs() * 0.5).max(50.0 * k);
    let (c1, c2) = ((a.0 + dx, a.1), (b.0 - dx, b.1));
    // число отрезков зависит от длины провода на экране: короткие провода рисуются 6 отрезками, длинные — до 22
    let chord = (b.0 - a.0).hypot(b.1 - a.1);
    let segs = ((chord / 22.0).ceil() as usize).clamp(6, 22);
    let mut prev = a;
    for i in 1..=segs {
        let t = i as f32 / segs as f32;
        let m = 1.0 - t;
        let x = m * m * m * a.0 + 3.0 * m * m * t * c1.0 + 3.0 * m * t * t * c2.0 + t * t * t * b.0;
        let y = m * m * m * a.1 + 3.0 * m * m * t * c1.1 + 3.0 * m * t * t * c2.1 + t * t * t * b.1;
        cv.line(prev.0, prev.1, x, y, width, col);
        prev = (x, y);
    }
}

fn exec_pin(cv: &mut Canvas, p: (f32, f32), r: f32, linked: bool) {
    cv.fill_rect_rot(
        p.0 - r,
        p.1 - r,
        r * 2.0,
        r * 2.0,
        Color::WHITE,
        [0.0; 4],
        45.0,
    );
    if !linked {
        let q = r * 0.55;
        cv.fill_rect_rot(p.0 - q, p.1 - q, q * 2.0, q * 2.0, BODY, [0.0; 4], 45.0);
    }
}

fn data_pin(cv: &mut Canvas, p: (f32, f32), r: f32, linked: bool) {
    cv.fill_ellipse(p.0, p.1, r, r, PIN_DATA);
    if !linked {
        cv.fill_ellipse(p.0, p.1, r * 0.55, r * 0.55, BODY);
    }
}

impl App {
    fn cur_blocks_mut(&mut self) -> &mut Vec<Block> {
        let ni = self.node_idx();
        match self.sel {
            Some(s) if s < self.pr.nodes[ni].elems.len() => &mut self.pr.nodes[ni].elems[s].blocks,
            _ => &mut self.pr.nodes[ni].blocks,
        }
    }

    pub fn blocks_result(&mut self, val: &str) {
        let Some((idx, field)) = self.block_edit.take() else {
            return;
        };
        let list = self.cur_blocks_mut();
        if let Some(b) = list.get_mut(idx) {
            let v = if field == 0 {
                val.trim().to_string()
            } else {
                val.to_string()
            };
            blocks::field_set(b, field, v);
            self.save();
            self.sync_editor_vars();
        }
    }

    /// Подогнать масштаб и сдвиг так, чтобы все узлы были видны (но не крупнее 1:1).
    pub fn bp_fit_view(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let bl: Vec<Block> = self.cur_blocks_mut().clone();
        if bl.is_empty() {
            self.bp_pan = (16.0 * u, 90.0 * u);
            self.bp_zoom = 1.0;
            return;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for b in &bl {
            let ly = lay(b);
            x0 = x0.min(b.x);
            y0 = y0.min(b.y);
            x1 = x1.max(b.x + ly.w);
            y1 = y1.max(b.y + ly.h);
        }
        let (bw, bh) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let pad = 14.0 * u;
        let (aw, ah) = (g.w - 2.0 * pad, g.h - 72.0 * u - 2.0 * pad - 50.0 * u);
        let zoom = (aw / (bw * u)).min(ah / (bh * u)).clamp(0.25, 1.0);
        let k = u * zoom;
        let px = if bw * k < aw {
            (g.w - bw * k) / 2.0
        } else {
            pad
        } - x0 * k;
        let py = 72.0 * u
            + if bh * k < ah {
                pad + (ah - bh * k) / 2.0
            } else {
                pad
            }
            - y0 * k;
        self.bp_zoom = zoom;
        self.bp_pan = (px, py);
    }

    /// Центр видимой области холста в координатах графа.
    fn bp_view_center(&self) -> (f32, f32) {
        let (g, u) = (self.g, self.ui.u);
        let k = u * self.bp_zoom;
        (
            (g.w / 2.0 - self.bp_pan.0) / k,
            ((72.0 * u + (g.h - 72.0 * u) / 2.0) - self.bp_pan.1) / k,
        )
    }

    /// Щипок двумя пальцами: зум к точке между пальцами и сдвиг холста.
    /// `true` — касание занято жестом и дальше не передаётся.
    pub fn bp_touch(&mut self, id: i32, act: u8, x: f32, y: f32) -> bool {
        match act {
            0 => {
                self.bp_ptrs.retain(|p| p.0 != id);
                self.bp_ptrs.push((id, x, y));
            }
            2 => {
                if let Some(p) = self.bp_ptrs.iter_mut().find(|p| p.0 == id) {
                    (p.1, p.2) = (x, y);
                }
            }
            _ => self.bp_ptrs.retain(|p| p.0 != id),
        }
        if self.bp_ptrs.len() >= 2 {
            let (a, b) = (self.bp_ptrs[0], self.bp_ptrs[1]);
            let now = (
                (a.1 - b.1).hypot(a.2 - b.2).max(1.0),
                (a.1 + b.1) / 2.0,
                (a.2 + b.2) / 2.0,
            );
            if let (Some((d, cx, cy)), 2) = (self.bp_pinch, act) {
                let old = self.bp_zoom;
                self.bp_zoom = (old * now.0 / d).clamp(0.25, 2.0);
                let f = self.bp_zoom / old;
                self.bp_pan = (
                    now.1 - (cx - self.bp_pan.0) * f,
                    now.2 - (cy - self.bp_pan.1) * f,
                );
            }
            self.bp_pinch = Some(now);
            self.bp_multi = true;
            self.bp_drag = None;
            // этот жест не должен стать тапом
            (self.ui.p.sx, self.ui.p.sy) = (-1000.0, -1000.0);
            return true;
        }
        self.bp_pinch = None;
        if self.bp_multi {
            self.bp_multi = !self.bp_ptrs.is_empty();
            return true;
        }
        false
    }

    #[allow(unused_assignments)]
    pub fn draw_blocks(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.clear(THEME.bg);

        let ni = self.node_idx();
        let owner_title = match self.sel {
            Some(s) if s < self.pr.nodes[ni].elems.len() => self.pr.nodes[ni].elems[s].id.clone(),
            _ => format!("Нода: {}", self.pr.nodes[ni].name),
        };
        // старый плоский список → граф (один раз)
        {
            let list = self.cur_blocks_mut();
            if list.iter().any(|b| b.id == 0) {
                *list = blocks::migrate(list);
                self.save();
            }
        }
        // при смене владельца холст возвращается в начало
        let key = format!("{}|{:?}", self.pr.nodes[ni].id, self.sel);
        if self.bp_key != key {
            self.bp_key = key;
            self.bp_pan = (16.0 * u, 90.0 * u);
            self.bp_zoom = 1.0;
            self.bp_drag = None;
            self.bp_info = None;
            self.bp_del_arm = None;
            self.bp_fit_view();
        }

        let m = 14.0 * u;
        let hdr_title = if self.bp_docs_open {
            "Документация блоков"
        } else if self.blocks_picker {
            "Добавить узел"
        } else {
            "Blueprint"
        };
        self.cv
            .text(hdr_title, m, 26.0 * u, 24.0 * u, THEME.text, 0);
        self.ui.label(
            &mut self.cv,
            Rect::new(m, 48.0 * u, w - 245.0 * u, 16.0 * u),
            &owner_title,
            12.0 * u,
            THEME.dim,
            0,
        );

        let doc_btn = Rect::new(w - 208.0 * u, 14.0 * u, 44.0 * u, 38.0 * u);
        if self.ui.button(
            &mut self.cv,
            doc_btn,
            if self.bp_docs_open { "←" } else { "?" },
            0,
            true,
            15.0 * u,
        ) {
            self.bp_docs_open = !self.bp_docs_open;
            self.scroll_bp_docs = 0.0;
            return;
        }
        let add_btn = Rect::new(w - 156.0 * u, 14.0 * u, 96.0 * u, 38.0 * u);
        if self.ui.button(
            &mut self.cv,
            add_btn,
            if self.blocks_picker {
                "← Назад"
            } else {
                "+ Узел"
            },
            1,
            true,
            13.0 * u,
        ) {
            self.bp_docs_open = false;
            self.blocks_picker = !self.blocks_picker;
            self.bp_spawn = None;
            self.scroll_b = 0.0;
            return;
        }
        let close = Rect::new(w - 52.0 * u, 14.0 * u, 38.0 * u, 38.0 * u);
        self.cv.fill_rect(
            close.x,
            close.y,
            close.w,
            close.h,
            if self.ui.held(close) {
                THEME.panel2.shade(1.25)
            } else {
                THEME.panel2
            },
            19.0 * u,
        );
        let (cx, cy, d) = (close.cx(), close.cy(), 6.5 * u);
        self.cv
            .line(cx - d, cy - d, cx + d, cy + d, 2.0 * u, THEME.text);
        self.cv
            .line(cx - d, cy + d, cx + d, cy - d, 2.0 * u, THEME.text);
        if self.ui.clicked(close) {
            if self.bp_docs_open {
                self.bp_docs_open = false;
            } else if self.blocks_picker {
                self.blocks_picker = false;
                self.bp_spawn = None;
                self.scroll_b = 0.0;
            } else {
                self.blocks_open = false;
            }
            return;
        }

        let area = Rect::new(0.0, 72.0 * u, w, h - 72.0 * u);
        if self.bp_docs_open {
            self.draw_blocks_docs(area);
            return;
        }
        if self.blocks_picker {
            self.draw_blocks_picker(area);
            self.draw_bp_info();
            return;
        }

        let bl: Vec<Block> = self.cur_blocks_mut().clone();
        let k = u * self.bp_zoom;
        let (pan_x, pan_y) = self.bp_pan;
        let to_scr =
            |gx: f32, gy: f32| (area.x + pan_x + gx * k, area.y - 72.0 * u + pan_y + gy * k);
        let lays: Vec<Lay> = bl.iter().map(lay).collect();
        // координаты пинов в графе
        let exec_in = |i: usize| (bl[i].x, bl[i].y + HDR + ROW / 2.0);
        let exec_out =
            |i: usize, s: usize| (bl[i].x + lays[i].w, bl[i].y + HDR + ROW * (s as f32 + 0.5));
        let data_out = |i: usize| (bl[i].x + lays[i].w, bl[i].y + HDR + ROW / 2.0);
        let field_pin = |i: usize, fi: usize| (bl[i].x, bl[i].y + lays[i].fields[fi].1 + ROW / 2.0);

        let modal = self.blk_pick.is_some()
            || self.num.is_some()
            || self.bp_info.is_some()
            || self.formula.is_some()
            || self.godot_pick.is_some();
        // при отдалении цели на экране мельчают — зона касания растёт, чтобы всё оставалось нажимаемым
        let pin_hit = PIN_HIT / self.bp_zoom.clamp(0.4, 1.0);
        let p = self.ui.p;
        let (pgx, pgy) = (
            (p.x - area.x - pan_x) / k,
            (p.y - (area.y - 72.0 * u) - pan_y) / k,
        );

        if !p.down && !p.released {
            self.bp_drag = None;
        }

        // ── нажатие: что под пальцем ──
        if p.pressed
            && !self.bp_multi
            && !modal
            && area.contains(p.sx, p.sy)
            && self.bp_drag.is_none()
        {
            let mut found: Option<BpDrag> = None;
            'nodes: for i in (0..bl.len()).rev() {
                let b = &bl[i];
                let ly = &lays[i];
                // пины
                let near = |q: (f32, f32)| (pgx - q.0).hypot(pgy - q.1) <= pin_hit;
                if blocks::is_pure(b.kind) {
                    if near(data_out(i)) {
                        found = Some(BpDrag::PinPress {
                            id: b.id,
                            slot: 0,
                            data: true,
                            input: false,
                        });
                        break 'nodes;
                    }
                } else {
                    for s in 0..shown_outs(b).len() {
                        if near(exec_out(i, s)) {
                            found = Some(BpDrag::PinPress {
                                id: b.id,
                                slot: s as u8,
                                data: false,
                                input: false,
                            });
                            break 'nodes;
                        }
                    }
                    if blocks::has_exec_in(b.kind) && near(exec_in(i)) {
                        found = Some(BpDrag::PinPress {
                            id: b.id,
                            slot: 0,
                            data: false,
                            input: true,
                        });
                        break 'nodes;
                    }
                }
                for (fi, (f, _)) in ly.fields.iter().enumerate() {
                    if f.pin && near(field_pin(i, fi)) {
                        found = Some(BpDrag::PinPress {
                            id: b.id,
                            slot: f.idx,
                            data: true,
                            input: true,
                        });
                        break 'nodes;
                    }
                }
                let inside = pgx >= b.x && pgx <= b.x + ly.w && pgy >= b.y && pgy <= b.y + ly.h;
                if !inside {
                    continue;
                }
                if pgy < b.y + HDR {
                    if pgx > b.x + ly.w - 30.0 / self.bp_zoom.clamp(0.5, 1.0) {
                        found = Some(BpDrag::DelPress { id: b.id });
                    } else {
                        found = Some(BpDrag::Node {
                            id: b.id,
                            gx: pgx - b.x,
                            gy: pgy - b.y,
                        });
                    }
                    break 'nodes;
                }
                if b.kind == BlockKind::Sequence {
                    let ctrl_y = b.y + HDR + ly.exec_rows as f32 * ROW;
                    if pgy >= ctrl_y && pgy < ctrl_y + ROW {
                        if !b.extra_outs.is_empty() && pgx >= b.x + ly.w - 44.0 {
                            found = Some(BpDrag::SeqSub { id: b.id });
                        } else {
                            found = Some(BpDrag::SeqAdd { id: b.id });
                        }
                        break 'nodes;
                    }
                }
                for (f, fy) in &ly.fields {
                    if pgy >= b.y + fy
                        && pgy < b.y + fy + ROW
                        && pgx >= b.x + ly.lab - 6.0
                        && f.ft != FT::Param
                    {
                        found = Some(BpDrag::ChipPress {
                            id: b.id,
                            field: f.idx,
                        });
                        break 'nodes;
                    }
                }
                found = Some(BpDrag::Node {
                    id: b.id,
                    gx: pgx - b.x,
                    gy: pgy - b.y,
                });
                break 'nodes;
            }
            self.bp_drag = Some(found.unwrap_or(BpDrag::Pan));
            self.bp_press_t = self.now;
            self.busy_until = self.now + 1.0;
            // нажатый узел поднимается наверх
            if let Some(BpDrag::Node { id, .. }) = self.bp_drag {
                let list = self.cur_blocks_mut();
                if let Some(i) = blocks::index_of(list, id) {
                    let n = list.remove(i);
                    list.push(n);
                }
            }
        }

        // долгое нажатие по пустому месту — меню узлов (как правый клик в UE)
        if self.bp_drag == Some(BpDrag::Pan)
            && p.down
            && p.travel <= 7.0 * u
            && self.now - self.bp_press_t > 0.45
        {
            self.bp_spawn = Some((pgx, pgy, None));
            self.blocks_picker = true;
            self.scroll_b = 0.0;
            self.bp_drag = None;
            (self.ui.p.sx, self.ui.p.sy) = (-1000.0, -1000.0);
            return;
        }

        // удержание узла или его поля — окно с описанием блока
        if let Some(BpDrag::Node { id, .. }) | Some(BpDrag::ChipPress { id, .. }) = self.bp_drag {
            if p.down && p.travel <= 7.0 * u && self.now - self.bp_press_t > 0.5 {
                if let Some(i) = blocks::index_of(&bl, id) {
                    self.bp_info = Some((Some(id), bl[i].kind));
                    self.scroll_bp = 0.0;
                    self.bp_drag = None;
                    (self.ui.p.sx, self.ui.p.sy) = (-1000.0, -1000.0);
                }
            }
        }

        // ── движение ──
        let moved = p.travel > 7.0 * u;
        let mut changed = false;
        let mut edit_req: Option<(usize, u8, &'static str, String, bool)> = None;
        let mut pick_req: Option<(usize, u8, u8)> = None;
        let mut cycle_req: Option<(usize, u8)> = None;
        match self.bp_drag {
            Some(BpDrag::Pan) if p.down => {
                self.bp_pan.0 += p.x - p.px;
                self.bp_pan.1 += p.y - p.py;
            }
            Some(BpDrag::Node { id, gx, gy }) if p.down => {
                let list = self.cur_blocks_mut();
                if let Some(i) = blocks::index_of(list, id) {
                    list[i].x = pgx - gx;
                    list[i].y = pgy - gy;
                    changed = p.released;
                }
            }
            Some(BpDrag::ChipPress { .. }) | Some(BpDrag::DelPress { .. }) if p.down && moved => {
                self.bp_drag = Some(BpDrag::Pan);
            }
            Some(BpDrag::PinPress {
                id,
                slot,
                data,
                input,
            }) if p.down && moved => {
                // потянули: для подключённого входа провод «снимается» и тянется от источника
                let list = self.cur_blocks_mut();
                let mut next = None;
                if let Some(i) = blocks::index_of(list, id) {
                    if !input {
                        next = Some(BpDrag::Wire {
                            from: id,
                            slot,
                            data,
                        });
                    } else if data {
                        let src = list[i].ins[slot as usize - 1];
                        if src != 0 {
                            list[i].ins[slot as usize - 1] = 0;
                            next = Some(BpDrag::Wire {
                                from: src,
                                slot: 0,
                                data: true,
                            });
                            changed = true;
                        }
                    } else if let Some(si) = list.iter().position(|o| o.any_out_is(id)) {
                        let s = list[si].find_out(id).unwrap();
                        list[si].set_out(s, 0);
                        next = Some(BpDrag::Wire {
                            from: list[si].id,
                            slot: s as u8,
                            data: false,
                        });
                        changed = true;
                    }
                }
                self.bp_drag = Some(next.unwrap_or(BpDrag::Pan));
            }
            _ => {}
        }

        // ── отпускание ──
        if p.released {
            match self.bp_drag.take() {
                Some(BpDrag::Wire { from, slot, data }) => {
                    // куда отпустили: ближайший подходящий пин / любая точка узла
                    let mut target: Option<(u32, u8)> = None;
                    for i in (0..bl.len()).rev() {
                        let b = &bl[i];
                        if b.id == from {
                            continue;
                        }
                        let ly = &lays[i];
                        let inside = pgx >= b.x - 8.0
                            && pgx <= b.x + ly.w + 8.0
                            && pgy >= b.y
                            && pgy <= b.y + ly.h;
                        if data {
                            let mut best: Option<(f32, u8)> = None;
                            for (fi, (f, _)) in ly.fields.iter().enumerate() {
                                if !f.pin {
                                    continue;
                                }
                                let q = field_pin(i, fi);
                                let d = (pgx - q.0).hypot(pgy - q.1);
                                if (d <= PIN_HIT * 1.6 || (inside && pgx < b.x + ly.w))
                                    && best.map_or(true, |(bd, _)| d < bd)
                                {
                                    best = Some((d, f.idx));
                                }
                            }
                            if let Some((_, idx)) = best {
                                target = Some((b.id, idx));
                                break;
                            }
                        } else if inside && blocks::has_exec_in(b.kind) {
                            target = Some((b.id, 0));
                            break;
                        }
                    }
                    if let Some((tid, idx)) = target {
                        let list = self.cur_blocks_mut();
                        if data {
                            if let Some(ti) = blocks::index_of(list, tid) {
                                list[ti].ins[idx as usize - 1] = from;
                            }
                        } else if let Some(fi) = blocks::index_of(list, from) {
                            list[fi].set_out(slot as usize, tid);
                        }
                        changed = true;
                    } else if area.contains(p.x, p.y) {
                        // провод отпущен в пустоте: выбрать узел и сразу подключить
                        self.bp_spawn = Some((pgx, pgy, Some((from, slot, data))));
                        self.blocks_picker = true;
                        self.scroll_b = 0.0;
                    }
                }
                Some(BpDrag::PinPress {
                    id,
                    slot,
                    data,
                    input,
                }) if !moved => {
                    // тап по пину: убрать провод(а)
                    let list = self.cur_blocks_mut();
                    if let Some(i) = blocks::index_of(list, id) {
                        if !input && !data {
                            if list[i].get_out(slot as usize) != 0 {
                                list[i].set_out(slot as usize, 0);
                                changed = true;
                            }
                        } else if input && data {
                            if list[i].ins[slot as usize - 1] != 0 {
                                list[i].ins[slot as usize - 1] = 0;
                                changed = true;
                            }
                        } else if input {
                            for o in list.iter_mut() {
                                for s in o.out.iter_mut() {
                                    if *s == id {
                                        *s = 0;
                                        changed = true;
                                    }
                                }
                                for s in o.extra_outs.iter_mut() {
                                    if *s == id {
                                        *s = 0;
                                        changed = true;
                                    }
                                }
                            }
                        } else if data {
                            for o in list.iter_mut() {
                                for s in o.ins.iter_mut() {
                                    if *s == id {
                                        *s = 0;
                                        changed = true;
                                    }
                                }
                            }
                        }
                    }
                }
                Some(BpDrag::DelPress { id }) if !moved => {
                    // случайное удаление: нужен второй тап по ✕ в течение 3 секунд
                    let armed =
                        matches!(self.bp_del_arm, Some((a, t)) if a == id && self.now - t < 3.0);
                    if armed {
                        self.bp_del_arm = None;
                        let list = self.cur_blocks_mut();
                        if let Some(i) = blocks::index_of(list, id) {
                            blocks::remove_node(list, i);
                            changed = true;
                        }
                    } else {
                        self.bp_del_arm = Some((id, self.now));
                        self.busy_until = self.now + 3.2;
                    }
                }
                Some(BpDrag::SeqAdd { id }) if !moved => {
                    let list = self.cur_blocks_mut();
                    if let Some(i) = blocks::index_of(list, id) {
                        list[i].add_seq_out();
                        changed = true;
                    }
                }
                Some(BpDrag::SeqSub { id }) if !moved => {
                    let list = self.cur_blocks_mut();
                    if let Some(i) = blocks::index_of(list, id) {
                        list[i].remove_seq_out();
                        changed = true;
                    }
                }
                Some(BpDrag::ChipPress { id, field }) if !moved => {
                    if let Some(i) = blocks::index_of(&bl, id) {
                        let b = &bl[i];
                        if let Some(f) = blocks::fields(b.kind).into_iter().find(|f| f.idx == field)
                        {
                            let linked = field >= 1 && b.ins[field as usize - 1] != 0;
                            if linked {
                                let list = self.cur_blocks_mut();
                                list[i].ins[field as usize - 1] = 0;
                                changed = true;
                            } else {
                                match f.ft {
                                    FT::Text => {
                                        edit_req = Some((
                                            i,
                                            field,
                                            f.hint,
                                            blocks::field_get(b, field).to_string(),
                                            false,
                                        ))
                                    }
                                    FT::Code => {
                                        edit_req = Some((
                                            i,
                                            field,
                                            f.hint,
                                            blocks::field_get(b, field).to_string(),
                                            true,
                                        ))
                                    }
                                    FT::Pick(pk) => pick_req = Some((i, field, pk)),
                                    FT::Cycle(_) => cycle_req = Some((i, field)),
                                    FT::Param => {}
                                }
                            }
                        }
                    }
                }
                Some(BpDrag::Node { .. }) => changed = true,
                _ => {}
            }
        }

        // ── рисование ──
        let moving = (p.down
            && matches!(
                self.bp_drag,
                Some(BpDrag::Pan) | Some(BpDrag::Node { .. }) | Some(BpDrag::Wire { .. })
            ))
            || self.bp_multi;
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        // сетка
        let step = 40.0 * k;
        if step > 6.0 {
            let ox = (area.x + pan_x).rem_euclid(step);
            let oy = (area.y - 72.0 * u + pan_y).rem_euclid(step);
            let gc = Color::WHITE.alpha(0.05);
            let (ay0, ay1) = (area.y as i32, (area.y + area.h) as i32);
            let (ax0, ax1) = (area.x as i32, (area.x + area.w) as i32);
            let mut x = area.x + ox;
            while x < area.x + area.w {
                self.cv.vline_px(x as i32, ay0, ay1, gc);
                x += step;
            }
            let mut y = area.y + oy;
            while y < area.y + area.h {
                self.cv.hline_px(ax0, ax1, y as i32, gc);
                y += step;
            }
        }
        if bl.is_empty() {
            self.ui.label(
                &mut self.cv,
                Rect::new(m, area.y + 40.0 * u, w - 2.0 * m, 24.0 * u),
                "Пусто. «+ Узел» → добавьте событие (красная шапка)",
                14.0 * u,
                THEME.dim,
                1,
            );
            self.ui.label(
                &mut self.cv,
                Rect::new(m, area.y + 64.0 * u, w - 2.0 * m, 24.0 * u),
                "и тяните белый провод от его ромбика к действиям",
                13.0 * u,
                THEME.dim,
                1,
            );
        }
        // провода (те, что целиком за экраном, не рисуются)
        let on_screen = |a: (f32, f32), b: (f32, f32)| {
            let pad = 60.0 * k;
            a.0.max(b.0) + pad >= area.x
                && a.0.min(b.0) - pad <= area.x + area.w
                && a.1.max(b.1) + pad >= area.y
                && a.1.min(b.1) - pad <= area.y + area.h
        };
        for (i, b) in bl.iter().enumerate() {
            for s in 0..shown_outs(b).len() {
                if let Some(t) = blocks::index_of(&bl, b.get_out(s)) {
                    let (pa, pb) = (
                        to_scr(exec_out(i, s).0, exec_out(i, s).1),
                        to_scr(exec_in(t).0, exec_in(t).1),
                    );
                    if on_screen(pa, pb) {
                        wire(&mut self.cv, pa, pb, 2.4 * k, Color::WHITE.alpha(0.92), k);
                    }
                }
            }
            for (fi, (f, _)) in lays[i].fields.iter().enumerate() {
                if f.pin && f.idx >= 1 {
                    if let Some(src) = blocks::index_of(&bl, b.ins[f.idx as usize - 1]) {
                        let a = data_out(src);
                        let q = field_pin(i, fi);
                        let (pa, pb) = (to_scr(a.0, a.1), to_scr(q.0, q.1));
                        if on_screen(pa, pb) {
                            wire(&mut self.cv, pa, pb, 2.0 * k, PIN_DATA, k);
                        }
                    }
                }
            }
        }
        // узлы
        for (i, b) in bl.iter().enumerate() {
            let ly = &lays[i];
            let (sx, sy) = to_scr(b.x, b.y);
            let (sw, sh) = (ly.w * k, ly.h * k);
            if sx > area.x + area.w || sx + sw < area.x || sy > area.y + area.h || sy + sh < area.y
            {
                continue;
            }
            let col = cat_color(b.kind.cat());
            let hat = b.kind.is_event();
            // тень: пока двигаем холст/узел — одна дешёвая плашка, в покое — мягкая; при сильном отдалении тени нет
            if k > 0.45 * u {
                if moving {
                    self.cv.fill_rect(
                        sx - 2.0 * k,
                        sy + 2.0 * k,
                        sw + 4.0 * k,
                        sh + 4.0 * k,
                        Color::BLACK.alpha(0.22),
                        14.0 * k,
                    );
                } else {
                    self.cv
                        .shadow(sx, sy, sw, sh, 12.0 * k, 10.0 * k, Color::BLACK.alpha(0.45));
                }
            }
            self.cv.fill_rect(sx, sy, sw, sh, BODY, 12.0 * k);
            self.cv
                .fill_rect_corners(sx, sy, sw, HDR * k, col, [12.0 * k, 12.0 * k, 0.0, 0.0]);
            if hat {
                self.cv.fill_rect(
                    sx,
                    sy + HDR * k - 2.0 * k,
                    sw,
                    2.0 * k,
                    Color::WHITE.alpha(0.35),
                    0.0,
                );
            }
            let dragging = matches!(self.bp_drag, Some(BpDrag::Node { id, .. }) if id == b.id);
            self.cv.stroke_rect(
                sx,
                sy,
                sw,
                sh,
                if dragging { 2.0 * u } else { 1.0 },
                if dragging {
                    Color::WHITE
                } else {
                    Color::WHITE.alpha(0.16)
                },
                12.0 * k,
            );
            let title = fit(&mut self.cv, b.kind.title(), 11.5 * k, sw - 44.0 * k);
            self.ui.label(
                &mut self.cv,
                Rect::new(sx + 9.0 * k, sy, sw - 36.0 * k, HDR * k),
                &title,
                11.5 * k,
                Color::WHITE,
                0,
            );
            // удалить
            if matches!(self.bp_del_arm, Some((a, t)) if a == b.id && self.now - t < 3.0) {
                self.cv.fill_rect(
                    sx + sw - 62.0 * k,
                    sy + 3.0 * k,
                    58.0 * k,
                    (HDR - 6.0) * k,
                    THEME.danger.alpha(0.9),
                    6.0 * k,
                );
                self.ui.label(
                    &mut self.cv,
                    Rect::new(sx + sw - 62.0 * k, sy, 58.0 * k, HDR * k),
                    "Удалить?",
                    9.5 * k,
                    Color::rgb(0x601410),
                    1,
                );
            } else {
                self.ui.label(
                    &mut self.cv,
                    Rect::new(sx + sw - 26.0 * k, sy, 22.0 * k, HDR * k),
                    "✕",
                    11.0 * k,
                    Color::WHITE.alpha(0.8),
                    1,
                );
            }
            // exec-пины
            if blocks::is_pure(b.kind) {
                let q = to_scr(data_out(i).0, data_out(i).1);
                let linked = bl.iter().any(|o| o.ins.contains(&b.id));
                data_pin(&mut self.cv, q, 6.0 * k, linked);
                self.cv
                    .text("результат", sx + sw - 14.0 * k, q.1, 10.5 * k, PIN_DATA, 2);
            } else {
                if blocks::has_exec_in(b.kind) {
                    let q = to_scr(exec_in(i).0, exec_in(i).1);
                    let linked = bl.iter().any(|o| o.any_out_is(b.id));
                    exec_pin(&mut self.cv, q, 6.0 * k, linked);
                }
                for (s, name) in shown_outs(b).iter().enumerate() {
                    let q = to_scr(exec_out(i, s).0, exec_out(i, s).1);
                    exec_pin(&mut self.cv, q, 6.0 * k, b.get_out(s) != 0);
                    if !name.is_empty() {
                        self.cv.text(
                            name,
                            sx + sw - 14.0 * k,
                            q.1,
                            10.5 * k,
                            Color::WHITE.alpha(0.85),
                            2,
                        );
                    }
                }
                if b.kind == BlockKind::Sequence {
                    let ry = sy + (HDR + ly.exec_rows as f32 * ROW) * k;
                    let has_sub = !b.extra_outs.is_empty();
                    let sub_w = if has_sub { 34.0 * k } else { 0.0 };
                    let add_r = Rect::new(
                        sx + 10.0 * k,
                        ry + 2.5 * k,
                        sw - 20.0 * k - (if has_sub { sub_w + 4.0 * k } else { 0.0 }),
                        (ROW - 5.0) * k,
                    );
                    self.cv.fill_rect(
                        add_r.x,
                        add_r.y,
                        add_r.w,
                        add_r.h,
                        THEME.acc.alpha(0.24),
                        6.0 * k,
                    );
                    self.ui
                        .label(&mut self.cv, add_r, "+ Выход", 10.5 * k, THEME.acc, 1);
                    if has_sub {
                        let sub_r = Rect::new(
                            add_r.x + add_r.w + 4.0 * k,
                            ry + 2.5 * k,
                            sub_w,
                            (ROW - 5.0) * k,
                        );
                        self.cv.fill_rect(
                            sub_r.x,
                            sub_r.y,
                            sub_r.w,
                            sub_r.h,
                            THEME.danger.alpha(0.24),
                            6.0 * k,
                        );
                        self.ui
                            .label(&mut self.cv, sub_r, "−", 12.0 * k, THEME.danger, 1);
                    }
                }
            }
            let _ = ly.exec_rows;
            // поля
            for (fi, (f, fy)) in ly.fields.iter().enumerate() {
                let ry = sy + fy * k;
                let linked = f.idx >= 1 && b.ins[f.idx as usize - 1] != 0;
                if f.pin {
                    let q = to_scr(field_pin(i, fi).0, field_pin(i, fi).1);
                    data_pin(&mut self.cv, q, 6.0 * k, linked);
                }
                let lab_w = ly.lab;
                let lt = fit(&mut self.cv, f.label, 10.5 * k, lab_w - 14.0 * k);
                self.cv.text(
                    &lt,
                    sx + 12.0 * k,
                    ry + ROW * 0.5 * k,
                    10.5 * k,
                    Color::WHITE.alpha(0.78),
                    0,
                );
                let cr = Rect::new(
                    sx + lab_w,
                    ry + 2.5 * k,
                    sw - lab_w - 12.0 * k,
                    (ROW - 5.0) * k,
                );
                if f.ft == FT::Param {
                    continue;
                }
                self.cv.fill_rect(cr.x, cr.y, cr.w, cr.h, CHIP_BG, 6.0 * k);
                self.cv.stroke_rect(
                    cr.x,
                    cr.y,
                    cr.w,
                    cr.h,
                    1.0,
                    Color::WHITE.alpha(0.10),
                    6.0 * k,
                );
                let (txt, tc) = if linked {
                    ("← провод".to_string(), PIN_DATA)
                } else {
                    let v = blocks::field_get(b, f.idx);
                    let v = if v.is_empty() {
                        if let FT::Cycle(o) = f.ft {
                            o[0]
                        } else {
                            "…"
                        }
                    } else {
                        v
                    };
                    let dynv = v.trim_start().starts_with('=') || v.contains('{');
                    (
                        v.replace('\n', " ⏎ "),
                        if dynv { THEME.acc } else { CHIP_TX },
                    )
                };
                let txt = fit(&mut self.cv, &txt, 10.5 * k, cr.w - 12.0 * k);
                self.ui
                    .label(&mut self.cv, cr.inset(4.0 * k), &txt, 10.5 * k, tc, 1);
            }
            // подпись параметров события
            for (f, fy) in &ly.fields {
                if f.ft == FT::Param {
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(sx + 12.0 * k, sy + fy * k, sw - 20.0 * k, ROW * k),
                        &format!("выдаёт: {}", f.label),
                        10.5 * k,
                        Color::WHITE.alpha(0.6),
                        0,
                    );
                }
            }
        }
        // тянущийся провод
        if let Some(BpDrag::Wire { from, slot, data }) = self.bp_drag {
            if let Some(i) = blocks::index_of(&bl, from) {
                let a = if data {
                    data_out(i)
                } else {
                    exec_out(i, slot as usize)
                };
                wire(
                    &mut self.cv,
                    to_scr(a.0, a.1),
                    (p.x, p.y),
                    2.4 * k,
                    if data { PIN_DATA } else { Color::WHITE },
                    k,
                );
            }
        }
        self.cv.reset_clip();

        // масштаб
        let bs = 38.0 * u;
        let zr = [
            (Rect::new(w - bs - 10.0 * u, h - bs - 12.0 * u, bs, bs), "+"),
            (
                Rect::new(w - 2.0 * bs - 16.0 * u, h - bs - 12.0 * u, bs, bs),
                "−",
            ),
            (
                Rect::new(w - 3.0 * bs - 22.0 * u, h - bs - 12.0 * u, bs, bs),
                "1:1",
            ),
            (
                Rect::new(w - 4.0 * bs - 28.0 * u, h - bs - 12.0 * u, bs, bs),
                "Всё",
            ),
        ];
        for (idx, (r, t)) in zr.iter().enumerate() {
            self.cv.fill_rect(
                r.x,
                r.y,
                r.w,
                r.h,
                if self.ui.held(*r) {
                    THEME.panel2.shade(1.25)
                } else {
                    THEME.panel2.alpha(0.92)
                },
                10.0 * u,
            );
            self.ui.label(
                &mut self.cv,
                *r,
                t,
                if idx >= 2 { 12.0 * u } else { 18.0 * u },
                THEME.text,
                1,
            );
            if !modal && self.ui.clicked(*r) {
                let (cx, cy) = (area.w / 2.0, area.h / 2.0 + area.y - 72.0 * u);
                let old = self.bp_zoom;
                match idx {
                    0 => self.bp_zoom = (old * 1.25).min(2.0),
                    1 => self.bp_zoom = (old / 1.25).max(0.25),
                    2 => {
                        self.bp_zoom = 1.0;
                        self.bp_pan = (16.0 * u, 90.0 * u);
                    }
                    _ => self.bp_fit_view(),
                }
                if idx < 2 {
                    let f = self.bp_zoom / old;
                    self.bp_pan.0 = cx - (cx - self.bp_pan.0) * f;
                    self.bp_pan.1 = cy - (cy - self.bp_pan.1) * f;
                }
                self.bp_drag = None;
            }
        }

        if changed {
            self.save();
            self.sync_editor_vars();
        }
        if let Some((i, field)) = cycle_req {
            let list = self.cur_blocks_mut();
            if let Some(b) = list.get_mut(i) {
                if let Some(f) = blocks::fields(b.kind).into_iter().find(|f| f.idx == field) {
                    if let FT::Cycle(opts) = f.ft {
                        let cur = blocks::field_get(b, field).to_string();
                        let pos = opts.iter().position(|o| o.eq_ignore_ascii_case(&cur));
                        let nxt = opts[pos.map_or(0, |p| (p + 1) % opts.len())].to_string();
                        blocks::field_set(b, field, nxt.clone());
                        if b.kind == BlockKind::ExportVar && field == 2 {
                            match nxt.as_str() {
                                "int" => {
                                    if b.c == "200.0" || b.c == "true" || b.c == "false" {
                                        b.c = "100".into();
                                    }
                                }
                                "bool" => b.c = "true".into(),
                                "String" => {
                                    if b.c == "true" || b.c == "false" {
                                        b.c = "Object".into();
                                    }
                                }
                                _ => {
                                    if b.c == "Object" || b.c == "true" || b.c == "false" {
                                        b.c = "200.0".into();
                                    }
                                }
                            }
                        }
                    }
                }
            }
            self.save();
            self.sync_editor_vars();
        }
        if let Some((i, field, pk)) = pick_req {
            self.blk_pick = Some((i, field, pk));
            self.scroll_bp = 0.0;
            self.ui.consume_click();
        }
        if let Some((i, field, title, val, is_code)) = edit_req {
            self.block_edit = Some((i, field));
            if is_code {
                self.ask_code("blk", title, &val, "lua");
            } else {
                self.open_formula_editor("blk", title, &val, false);
            }
        }
        if let Some((bi, field, pk)) = self.blk_pick {
            self.draw_blk_pick(bi, field, pk);
        }
        self.draw_bp_info();
    }

    /// Окно «о блоке»: что делает, пины, пример и текущие значения полей.
    fn draw_bp_info(&mut self) {
        let Some((nid, kind)) = self.bp_info else {
            return;
        };
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.overlay(Color::rgba(0, 175));
        let pw = (w - 24.0 * u).min(480.0 * u);
        let m = 14.0 * u;
        let size = 12.5 * u;
        let d = kind.doc();
        let col = cat_color(kind.cat());
        let mut lines: Vec<(String, Color, f32)> = Vec::new();
        let push =
            |cv: &mut Canvas, t: &str, c: Color, sz: f32, lines: &mut Vec<(String, Color, f32)>| {
                for l in wrap_text(cv, t, sz, pw - 2.0 * m) {
                    lines.push((l, c, sz));
                }
            };
        push(&mut self.cv, d.summary, THEME.text, size, &mut lines);
        lines.push((String::new(), THEME.text, size * 0.6));
        push(&mut self.cv, d.pins, THEME.dim, size * 0.94, &mut lines);
        if !d.example.is_empty() {
            lines.push((String::new(), THEME.text, size * 0.6));
            push(
                &mut self.cv,
                &format!("Пример: {}", d.example),
                THEME.acc,
                size * 0.94,
                &mut lines,
            );
        }
        if let Some(id) = nid {
            let cur: Vec<Block> = self.cur_blocks_mut().clone();
            if let Some(i) = blocks::index_of(&cur, id) {
                let b = &cur[i];
                let fl: Vec<_> = blocks::fields(b.kind)
                    .into_iter()
                    .filter(|f| f.ft != FT::Param)
                    .collect();
                if !fl.is_empty() {
                    lines.push((String::new(), THEME.text, size * 0.6));
                    lines.push(("Сейчас в узле:".into(), THEME.dim, size * 0.94));
                    for f in fl {
                        let linked = f.idx >= 1 && b.ins[f.idx as usize - 1] != 0;
                        let v = if linked {
                            "← провод данных".to_string()
                        } else {
                            blocks::field_get(b, f.idx).replace('\n', " ⏎ ")
                        };
                        let v = if v.is_empty() {
                            "(пусто)".to_string()
                        } else {
                            v
                        };
                        push(
                            &mut self.cv,
                            &format!("• {}: {}", f.label, v),
                            THEME.text,
                            size * 0.94,
                            &mut lines,
                        );
                    }
                }
            }
        }
        lines.push((String::new(), THEME.text, size * 0.6));
        push(&mut self.cv, "Подсказка: в любое поле можно вписать {переменную}, =выражение или подключить зелёный провод.", THEME.dim, size * 0.86, &mut lines);
        let text_h: f32 = lines.iter().map(|l| l.2 * 1.4).sum();
        let head_h = 48.0 * u;
        let foot_h = 58.0 * u;
        let ph = (head_h + text_h + foot_h + 8.0 * u).min(h - 40.0 * u);
        let bx = Rect::new((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
        self.cv
            .fill_rect(bx.x, bx.y, bx.w, bx.h, THEME.panel, 16.0 * u);
        self.cv.fill_rect_corners(
            bx.x,
            bx.y,
            bx.w,
            6.0 * u,
            col,
            [16.0 * u, 16.0 * u, 0.0, 0.0],
        );
        self.cv
            .stroke_rect(bx.x, bx.y, bx.w, bx.h, u, THEME.line, 16.0 * u);
        self.ui.label(
            &mut self.cv,
            Rect::new(bx.x + m, bx.y + 10.0 * u, bx.w - 2.0 * m, 32.0 * u),
            kind.title(),
            16.0 * u,
            Color::WHITE,
            0,
        );
        let area = Rect::new(bx.x, bx.y + head_h, bx.w, (ph - head_h - foot_h).max(1.0));
        self.ui.scroll(area, &mut self.scroll_bp, text_h);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y - self.scroll_bp;
        for (t, c, sz) in &lines {
            let lhh = sz * 1.4;
            if !t.is_empty() && y + lhh >= area.y && y <= area.y + area.h {
                self.cv.text(t, bx.x + m, y + lhh * 0.5, *sz, *c, 0);
            }
            y += lhh;
        }
        self.cv.reset_clip();
        let by = bx.y + ph - foot_h + 8.0 * u;
        let mut close = false;
        if nid.is_some() {
            let half = (bx.w - 3.0 * m) / 2.0;
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + m, by, half, 42.0 * u),
                "Удалить узел",
                2,
                true,
                13.0 * u,
            ) {
                if let Some(id) = nid {
                    let list = self.cur_blocks_mut();
                    if let Some(i) = blocks::index_of(list, id) {
                        blocks::remove_node(list, i);
                    }
                    self.save();
                    self.sync_editor_vars();
                }
                close = true;
            }
            if self.ui.button(
                &mut self.cv,
                Rect::new(bx.x + 2.0 * m + half, by, half, 42.0 * u),
                "Закрыть",
                1,
                true,
                13.0 * u,
            ) {
                close = true;
            }
        } else if self.ui.button(
            &mut self.cv,
            Rect::new(bx.x + m, by, bx.w - 2.0 * m, 42.0 * u),
            "Закрыть",
            1,
            true,
            13.0 * u,
        ) {
            close = true;
        }
        if self.ui.clicked(Rect::new(0.0, 0.0, w, h)) && !bx.contains(self.ui.p.x, self.ui.p.y) {
            close = true;
        }
        if close {
            self.bp_info = None;
        }
    }

    fn draw_blk_pick(&mut self, bi: usize, field: u8, pk: u8) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.cv.overlay(Color::rgba(0, 165));
        let pw = (w - 24.0 * u).min(420.0 * u);
        let ph = (h - 60.0 * u).min(460.0 * u);
        let bx = Rect::new((w - pw) / 2.0, (h - ph) / 2.0, pw, ph);
        self.cv
            .fill_rect(bx.x, bx.y, bx.w, bx.h, THEME.panel, 16.0 * u);
        self.cv
            .stroke_rect(bx.x, bx.y, bx.w, bx.h, u, THEME.line, 16.0 * u);

        let var_mode = pk & 0x80 != 0;
        let pk = pk & 0x7f;
        let title = if var_mode {
            "Взять значение из переменной"
        } else {
            match pk {
                0 => "Выбрать свойство",
                1 => "Выбрать объект",
                2 => "Выбрать переменную",
                3 => "Выбрать сигнал",
                4 => "Выбрать ноду",
                _ => "Эффект перехода",
            }
        };
        let m = 14.0 * u;
        self.ui.label(
            &mut self.cv,
            Rect::new(bx.x + m, bx.y + 8.0 * u, bx.w - 56.0 * u, 36.0 * u),
            title,
            16.0 * u,
            THEME.text,
            0,
        );
        let close_r = Rect::new(bx.x + bx.w - 44.0 * u, bx.y + 10.0 * u, 32.0 * u, 32.0 * u);
        self.cv.fill_rect(
            close_r.x,
            close_r.y,
            close_r.w,
            close_r.h,
            THEME.panel2,
            16.0 * u,
        );
        self.ui
            .label(&mut self.cv, close_r, "✕", 13.0 * u, THEME.text, 1);
        if self.ui.clicked(close_r) {
            self.blk_pick = None;
            return;
        }

        let can_var = !var_mode && pk != 2;
        let half = (bx.w - 3.0 * m) / 2.0;
        if can_var {
            let var_r = Rect::new(bx.x + 2.0 * m + half, bx.y + 48.0 * u, half, 38.0 * u);
            if self
                .ui
                .button(&mut self.cv, var_r, "ƒ Переменная", 0, true, 13.0 * u)
            {
                self.blk_pick = Some((bi, field, pk | 0x80));
                self.scroll_bp = 0.0;
                return;
            }
        }
        let custom_r = Rect::new(
            bx.x + m,
            bx.y + 48.0 * u,
            if can_var { half } else { bx.w - 2.0 * m },
            38.0 * u,
        );
        if !var_mode
            && self.ui.button(
                &mut self.cv,
                custom_r,
                "✎ Своё / =выражение",
                1,
                true,
                13.0 * u,
            )
        {
            let cur_val = {
                let list = self.cur_blocks_mut();
                list.get(bi)
                    .map(|b| match field {
                        0 => b.target.clone(),
                        1 => b.a.clone(),
                        2 => b.b.clone(),
                        _ => b.c.clone(),
                    })
                    .unwrap_or_default()
            };
            self.blk_pick = None;
            self.block_edit = Some((bi, field));
            let prompt = match pk {
                0 => "Имя свойства (своё или встроенное)",
                1 => "Цель (self, имя элемента или events)",
                2 => "Имя переменной (n_... для ноды или глобальная)",
                3 => "Имя сигнала",
                4 => "Имя ноды",
                _ => "Эффект (fade/left/right/up/down/none)",
            };
            self.open_formula_editor_name("blk", prompt, &cur_val);
            return;
        }

        let ni = self.node_idx();
        let mut opts: Vec<(String, String, bool)> = Vec::new();
        let pk = if var_mode { 2 } else { pk };
        match pk {
            0 => {
                for p in [
                    "x",
                    "y",
                    "w",
                    "h",
                    "text",
                    "color",
                    "alpha",
                    "visible",
                    "rotation",
                    "font_size",
                    "radius",
                    "scale",
                    "value",
                    "max_value",
                    "texture",
                    "flip_h",
                    "z_index",
                    "solid",
                    "fixed",
                    "dx",
                    "dy",
                    "power",
                    "angle",
                    "active",
                    "on_floor",
                    "on_wall",
                    "on_ceiling",
                ] {
                    opts.push((p.into(), p.into(), false));
                }
            }
            1 => {
                opts.push(("self".into(), "self (этот)".into(), true));
                opts.push(("events".into(), "events (шина)".into(), false));
                for e in &self.pr.nodes[ni].elems {
                    opts.push((e.id.clone(), e.id.clone(), false));
                }
            }
            2 => {
                for (v, _) in self.pr.nodes[ni].collected_local_vars() {
                    opts.push((v.name.clone(), format!("{} (нода)", v.name), true));
                }
                for v in &self.pr.vars {
                    opts.push((v.name.clone(), v.name.clone(), false));
                }
            }
            3 => {
                for sg in [
                    "pressed",
                    "released",
                    "touch_moved",
                    "moved",
                    "value_changed",
                    "x_changed",
                    "y_changed",
                    "text_changed",
                ] {
                    opts.push((sg.into(), sg.into(), false));
                }
            }
            4 => {
                for n in &self.pr.nodes {
                    opts.push((n.name.clone(), n.name.clone(), false));
                }
            }
            _ => {
                for fx in ["fade", "left", "right", "up", "down", "none"] {
                    opts.push((fx.into(), fx.into(), false));
                }
            }
        }

        if opts.is_empty() {
            self.ui.label(
                &mut self.cv,
                Rect::new(bx.x + m, bx.y + 110.0 * u, bx.w - 2.0 * m, 40.0 * u),
                "Переменных пока нет — создайте их на экране «Переменные»",
                12.5 * u,
                THEME.dim,
                1,
            );
        }
        let area = Rect::new(
            bx.x + m,
            bx.y + 94.0 * u,
            bx.w - 2.0 * m,
            (bx.h - 106.0 * u).max(1.0),
        );
        let cols = if pk == 2 || pk == 1 { 2 } else { 3 };
        let gap = 6.0 * u;
        let cw = (area.w - gap * (cols - 1) as f32) / cols as f32;
        let ch = 36.0 * u;
        let total = opts.len().div_ceil(cols) as f32 * (ch + gap) + 8.0 * u;
        self.ui.scroll(area, &mut self.scroll_bp, total);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 4.0 * u - self.scroll_bp;
        let inside = area.contains(self.ui.p.x, self.ui.p.y);
        let mut chosen: Option<String> = None;

        for (idx, (val, label, accent)) in opts.iter().enumerate() {
            let col_i = idx % cols;
            if idx > 0 && col_i == 0 {
                y += ch + gap;
            }
            let r = Rect::new(area.x + col_i as f32 * (cw + gap), y, cw, ch);
            if r.y + r.h >= area.y && r.y <= area.y + area.h {
                let held = inside && self.ui.held(r);
                let bg = if *accent {
                    THEME.acc.alpha(if held { 0.42 } else { 0.24 })
                } else if held {
                    THEME.panel2.shade(1.25)
                } else {
                    THEME.panel2
                };
                self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 8.0 * u);
                if *accent {
                    self.cv
                        .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.acc.alpha(0.6), 8.0 * u);
                }
                self.ui.label(
                    &mut self.cv,
                    r.inset(4.0 * u),
                    label,
                    12.0 * u,
                    THEME.text,
                    1,
                );
                if inside && self.ui.clicked(r) {
                    chosen = Some(val.clone());
                }
            }
        }
        self.bp_h = total;
        self.cv.reset_clip();

        if let Some(val) = chosen {
            let val = if var_mode { format!("={val}") } else { val };
            let list = self.cur_blocks_mut();
            if let Some(b) = list.get_mut(bi) {
                match field {
                    0 => b.target = val,
                    1 => b.a = val,
                    2 => b.b = val,
                    _ => b.c = val,
                }
            }
            self.save();
            self.sync_editor_vars();
            self.blk_pick = None;
        }
    }

    fn draw_blocks_picker(&mut self, area: Rect) {
        let (g, u) = (self.g, self.ui.u);
        let m = 14.0 * u;
        let cols = if g.wide { 3 } else { 2 };
        let gap = 8.0 * u;
        let cw = (area.w - 2.0 * m - gap * (cols - 1) as f32) / cols as f32;
        let ch = 46.0 * u;

        let cats = [
            BlockCat::Event,
            BlockCat::Control,
            BlockCat::Pure,
            BlockCat::Look,
            BlockCat::Data,
            BlockCat::Net,
            BlockCat::Lua,
        ];
        let mut total = 12.0 * u;
        for c in cats {
            let n = ALL_BLOCKS.iter().filter(|k| k.cat() == c).count();
            total += 24.0 * u + n.div_ceil(cols) as f32 * (ch + gap) + 6.0 * u;
        }

        if self.bp_info.is_none() {
            self.ui.scroll(area, &mut self.scroll_b, total);
        }
        if self.ui.p.pressed {
            self.bp_press_t = self.now;
        }
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 6.0 * u - self.scroll_b;
        let inside = area.contains(self.ui.p.x, self.ui.p.y) && self.bp_info.is_none();
        let mut picked: Option<BlockKind> = None;

        for c in cats {
            let col = cat_color(c);
            if y + 24.0 * u >= area.y && y <= area.y + area.h {
                self.cv
                    .text(cat_name(c), m + 2.0 * u, y + 9.0 * u, 11.0 * u, col, 0);
            }
            y += 24.0 * u;
            let items: Vec<BlockKind> = ALL_BLOCKS
                .iter()
                .copied()
                .filter(|k| k.cat() == c)
                .collect();
            for (idx, kind) in items.iter().enumerate() {
                let col_i = idx % cols;
                if idx > 0 && col_i == 0 {
                    y += ch + gap;
                }
                let r = Rect::new(m + col_i as f32 * (cw + gap), y, cw, ch);
                if r.y + r.h >= area.y && r.y <= area.y + area.h {
                    let held = inside && self.ui.held(r);
                    self.cv.fill_rect(r.x, r.y, r.w, r.h, BODY, 8.0 * u);
                    self.cv.fill_rect_corners(
                        r.x,
                        r.y,
                        r.w,
                        8.0 * u,
                        if held { col.shade(1.25) } else { col },
                        [12.0 * u, 12.0 * u, 0.0, 0.0],
                    );
                    self.cv.stroke_rect(
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        1.0,
                        if held { col } else { Color::WHITE.alpha(0.14) },
                        8.0 * u,
                    );
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(r.x + 10.0 * u, r.y + 8.0 * u, r.w - 16.0 * u, r.h - 8.0 * u),
                        kind.title(),
                        12.5 * u,
                        Color::WHITE,
                        0,
                    );
                    if inside
                        && held
                        && self.ui.p.travel < 7.0 * u
                        && self.now - self.bp_press_t > 0.5
                    {
                        self.bp_info = Some((None, *kind));
                        self.scroll_bp = 0.0;
                        (self.ui.p.sx, self.ui.p.sy) = (-1000.0, -1000.0);
                    }
                    if inside && self.ui.clicked(r) {
                        picked = Some(*kind);
                    }
                }
            }
            y += ch + gap + 6.0 * u;
        }
        self.cv.reset_clip();

        if let Some(kind) = picked {
            let ni = self.node_idx();
            let def_tgt = if self.sel.is_some() {
                "self".to_string()
            } else {
                self.pr.nodes[ni]
                    .elems
                    .first()
                    .map_or("self".to_string(), |e| e.id.clone())
            };
            let (cx, cy) = self.bp_view_center();
            let spawn = self.bp_spawn.take();
            let list = self.cur_blocks_mut();
            let mut nb = kind.default_block(&def_tgt);
            nb.id = blocks::next_id(list);
            let n = list.len() as f32;
            nb.x = cx - 100.0 + (n % 5.0) * 14.0;
            nb.y = cy - 40.0 + (n % 5.0) * 14.0;
            if let Some((x, y, link)) = spawn {
                (nb.x, nb.y) = (x, y - HDR - ROW / 2.0);
                if let Some((from, slot, data)) = link {
                    if data {
                        if let Some(f) = blocks::fields(nb.kind)
                            .into_iter()
                            .find(|f| f.pin && f.idx >= 1)
                        {
                            nb.ins[f.idx as usize - 1] = from;
                        }
                    } else if blocks::has_exec_in(nb.kind) {
                        if let Some(i) = blocks::index_of(list, from) {
                            list[i].set_out(slot as usize, nb.id);
                        }
                    }
                }
            }
            list.push(nb);
            self.save();
            self.blocks_picker = false;
            self.scroll_b = 0.0;
        }
    }

    fn draw_blocks_docs(&mut self, area: Rect) {
        let u = self.ui.u;
        let m = 14.0 * u;
        let cw = (area.w - 2.0 * m).min(680.0 * u);
        let x0 = (area.w - cw) * 0.5;
        let cats = [
            BlockCat::Event,
            BlockCat::Control,
            BlockCat::Pure,
            BlockCat::Look,
            BlockCat::Data,
            BlockCat::Net,
            BlockCat::Lua,
        ];

        let card_h = |kind: BlockKind| -> f32 {
            let d = kind.doc();
            let sum_lines = (d.summary.chars().count().max(1)).div_ceil(46) as f32;
            let pin_lines = (d.pins.chars().count().max(1)).div_ceil(48) as f32;
            let ex_lines = if d.example.is_empty() {
                0.0
            } else {
                (d.example.chars().count().max(1)).div_ceil(48) as f32
            };
            36.0 * u + (sum_lines + pin_lines + ex_lines) * 15.5 * u + 14.0 * u
        };

        let mut total = 12.0 * u;
        for c in cats {
            total += 28.0 * u;
            for kind in ALL_BLOCKS.iter().copied().filter(|k| k.cat() == c) {
                total += card_h(kind) + 8.0 * u;
            }
            total += 8.0 * u;
        }

        self.ui.scroll(area, &mut self.scroll_bp_docs, total);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 6.0 * u - self.scroll_bp_docs;

        let wrap_lines = |text: &str, max_chars: usize| -> Vec<String> {
            let mut out = Vec::new();
            let mut cur = String::new();
            let mut count = 0usize;
            for word in text.split_whitespace() {
                let wlen = word.chars().count();
                if count > 0 && count + 1 + wlen > max_chars {
                    out.push(std::mem::take(&mut cur));
                    count = 0;
                }
                if count > 0 {
                    cur.push(' ');
                    count += 1;
                }
                cur.push_str(word);
                count += wlen;
            }
            if !cur.is_empty() {
                out.push(cur);
            }
            out
        };

        let max_chars = ((cw - 28.0 * u) / (6.4 * u)).floor().max(26.0) as usize;

        for c in cats {
            let col = cat_color(c);
            if y + 26.0 * u >= area.y && y <= area.y + area.h {
                self.cv
                    .text(cat_name(c), x0 + 2.0 * u, y + 11.0 * u, 12.0 * u, col, 0);
            }
            y += 26.0 * u;
            for kind in ALL_BLOCKS.iter().copied().filter(|k| k.cat() == c) {
                let d = kind.doc();
                let sl = wrap_lines(d.summary, max_chars);
                let pl = wrap_lines(d.pins, max_chars);
                let el = if d.example.is_empty() {
                    Vec::new()
                } else {
                    wrap_lines(&format!("Пример: {}", d.example), max_chars)
                };
                let ch = 34.0 * u + (sl.len() + pl.len() + el.len()) as f32 * 15.5 * u + 10.0 * u;
                if y + ch >= area.y && y <= area.y + area.h {
                    self.cv.fill_rect(x0, y, cw, ch, THEME.panel, 10.0 * u);
                    self.cv.fill_rect_corners(
                        x0,
                        y,
                        cw,
                        5.0 * u,
                        col,
                        [10.0 * u, 10.0 * u, 0.0, 0.0],
                    );
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(x0 + 12.0 * u, y + 7.0 * u, cw - 24.0 * u, 20.0 * u),
                        kind.title(),
                        13.5 * u,
                        Color::WHITE,
                        0,
                    );
                    let mut ty = y + 30.0 * u;
                    for line in &sl {
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(x0 + 12.0 * u, ty, cw - 24.0 * u, 15.0 * u),
                            line,
                            11.5 * u,
                            THEME.text,
                            0,
                        );
                        ty += 15.5 * u;
                    }
                    for line in &pl {
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(x0 + 12.0 * u, ty, cw - 24.0 * u, 15.0 * u),
                            line,
                            11.0 * u,
                            THEME.dim,
                            0,
                        );
                        ty += 15.5 * u;
                    }
                    for line in &el {
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(x0 + 12.0 * u, ty, cw - 24.0 * u, 15.0 * u),
                            line,
                            11.0 * u,
                            THEME.acc,
                            0,
                        );
                        ty += 15.5 * u;
                    }
                }
                y += ch + 8.0 * u;
            }
            y += 6.0 * u;
        }
        self.cv.reset_clip();
    }
}
