//! Полноэкранное меню «Добавить» в стиле Material 3 + Godot (без тяжёлых теней — 120 FPS).
use super::ui::THEME;
use super::App;
use crate::core::types::{Color, Rect};
use crate::gfx::Canvas;
use crate::scene::{ElemType, Element, Node};

struct Item {
    key: &'static str,
    title: &'static str,
    desc: &'static str,
    accent: u32,
}

const SECTIONS: [(&str, &[Item]); 4] = [
    (
        "ЭЛЕМЕНТЫ",
        &[
            Item {
                key: "text",
                title: "Текст",
                desc: "Надпись, понимает {переменные}",
                accent: 0x4c8df6,
            },
            Item {
                key: "button",
                title: "Кнопка",
                desc: "Нажимается и запускает логику",
                accent: 0x34c77b,
            },
            Item {
                key: "circle",
                title: "Круг",
                desc: "Круглая фигура или маркер",
                accent: 0xe67e51,
            },
            Item {
                key: "rect",
                title: "Блок",
                desc: "Прямоугольник: фон, панель, углы",
                accent: 0x9b72f2,
            },
            Item {
                key: "image",
                title: "Картинка",
                desc: "Фото из памяти телефона",
                accent: 0xf0b429,
            },
            Item {
                key: "joystick",
                title: "Джойстик",
                desc: "Мультитач-стик для движения/атаки",
                accent: 0x2fb8c4,
            },
            Item {
                key: "bar",
                title: "Шкала (HP)",
                desc: "Полоска здоровья, заряда, патронов",
                accent: 0x34c77b,
            },
            Item {
                key: "sound",
                title: "Звук",
                desc: "Играет в ноде или глобально",
                accent: 0x2fb8c4,
            },
        ],
    ),
    (
        "ЛОГИКА И СТРУКТУРА",
        &[
            Item {
                key: "blocks",
                title: "Блочный конструктор",
                desc: "Визуальные блоки: события, циклы, условия",
                accent: 0xffa726,
            },
            Item {
                key: "instance",
                title: "Нода в ноду",
                desc: "Экземпляр другой ноды (префаб)",
                accent: 0x2fb8c4,
            },
            Item {
                key: "node",
                title: "Нода",
                desc: "Новый экран проекта",
                accent: 0x2fb8c4,
            },
        ],
    ),
    (
        "КАК В GODOT",
        &[
            Item {
                key: "scroll",
                title: "ScrollContainer",
                desc: "Ряды с переносом и прокруткой",
                accent: 0x7f67be,
            },
            Item {
                key: "panel",
                title: "Panel",
                desc: "Полупрозрачная подложка",
                accent: 0x7f67be,
            },
            Item {
                key: "colorrect",
                title: "ColorRect",
                desc: "Сплошной цветной фон",
                accent: 0x7f67be,
            },
            Item {
                key: "separator",
                title: "HSeparator",
                desc: "Тонкая разделительная линия",
                accent: 0x938f99,
            },
            Item {
                key: "touch",
                title: "TouchScreenButton",
                desc: "Круглая сенсорная кнопка",
                accent: 0x34c77b,
            },
        ],
    ),
    (
        "ДАННЫЕ",
        &[Item {
            key: "var",
            title: "Переменная",
            desc: "Глобальная, например score = 0",
            accent: 0xe55d9b,
        }],
    ),
];

/// Значок внутри плитки со стороной `s` и центром (cx, cy).
fn icon(cv: &mut Canvas, key: &str, cx: f32, cy: f32, s: f32, col: Color) {
    let soft = col.alpha(0.5);
    match key {
        "text" => cv.text("Aa", cx, cy, s * 0.46, col, 1),
        "button" => {
            cv.fill_rect(
                cx - s * 0.30,
                cy - s * 0.14,
                s * 0.6,
                s * 0.28,
                col,
                s * 0.1,
            );
        }
        "scroll" | "panel" | "colorrect" => cv.fill_rect(
            cx - s * 0.28,
            cy - s * 0.20,
            s * 0.56,
            s * 0.40,
            col,
            s * 0.08,
        ),
        "separator" => cv.fill_rect(
            cx - s * 0.30,
            cy - s * 0.03,
            s * 0.6,
            s * 0.06,
            col,
            s * 0.02,
        ),
        "touch" => cv.fill_ellipse(cx, cy, s * 0.26, s * 0.26, col),
        "circle" => cv.fill_ellipse(cx, cy, s * 0.26, s * 0.26, col),
        "joystick" => {
            cv.stroke_ellipse(cx, cy, s * 0.30, s * 0.30, s * 0.05, soft);
            cv.fill_ellipse(cx + s * 0.06, cy - s * 0.05, s * 0.14, s * 0.14, col);
        }
        "bar" => {
            cv.fill_rect(
                cx - s * 0.32,
                cy - s * 0.12,
                s * 0.64,
                s * 0.24,
                soft,
                s * 0.08,
            );
            cv.fill_rect(
                cx - s * 0.32,
                cy - s * 0.12,
                s * 0.42,
                s * 0.24,
                col,
                s * 0.08,
            );
        }
        "rect" => {
            cv.fill_rect(
                cx - s * 0.28,
                cy - s * 0.20,
                s * 0.56,
                s * 0.40,
                col,
                s * 0.08,
            );
        }
        "image" => {
            cv.stroke_rect(
                cx - s * 0.28,
                cy - s * 0.22,
                s * 0.56,
                s * 0.44,
                s * 0.06,
                col,
                s * 0.08,
            );
            cv.fill_ellipse(cx + s * 0.10, cy - s * 0.08, s * 0.055, s * 0.055, col);
            cv.line(
                cx - s * 0.20,
                cy + s * 0.14,
                cx - s * 0.04,
                cy - s * 0.02,
                s * 0.055,
                col,
            );
            cv.line(
                cx - s * 0.04,
                cy - s * 0.02,
                cx + s * 0.10,
                cy + s * 0.14,
                s * 0.055,
                col,
            );
        }
        "blocks" => {
            cv.fill_rect(
                cx - s * 0.28,
                cy - s * 0.24,
                s * 0.46,
                s * 0.16,
                col,
                s * 0.05,
            );
            cv.fill_rect(
                cx - s * 0.18,
                cy - s * 0.04,
                s * 0.46,
                s * 0.16,
                soft,
                s * 0.05,
            );
            cv.fill_rect(
                cx - s * 0.28,
                cy + s * 0.16,
                s * 0.34,
                s * 0.12,
                col,
                s * 0.04,
            );
        }
        "instance" => {
            cv.stroke_rect(
                cx - s * 0.28,
                cy - s * 0.24,
                s * 0.36,
                s * 0.30,
                s * 0.05,
                soft,
                s * 0.06,
            );
            cv.fill_rect(
                cx - s * 0.08,
                cy - s * 0.06,
                s * 0.36,
                s * 0.30,
                col,
                s * 0.06,
            );
        }
        "sound" => {
            cv.fill_rect(
                cx - s * 0.28,
                cy - s * 0.12,
                s * 0.18,
                s * 0.24,
                col,
                s * 0.04,
            );
            cv.line(
                cx - s * 0.10,
                cy - s * 0.12,
                cx + s * 0.08,
                cy - s * 0.26,
                s * 0.055,
                col,
            );
            cv.line(
                cx + s * 0.08,
                cy - s * 0.26,
                cx + s * 0.08,
                cy + s * 0.26,
                s * 0.055,
                col,
            );
            cv.line(
                cx - s * 0.10,
                cy + s * 0.12,
                cx + s * 0.08,
                cy + s * 0.26,
                s * 0.055,
                col,
            );
            cv.stroke_ellipse(cx + s * 0.14, cy, s * 0.14, s * 0.18, s * 0.045, soft);
        }
        "node" => {
            cv.fill_rect(
                cx - s * 0.30,
                cy - s * 0.20,
                s * 0.24,
                s * 0.18,
                col,
                s * 0.05,
            );
            cv.fill_rect(
                cx + s * 0.06,
                cy + s * 0.02,
                s * 0.24,
                s * 0.18,
                col,
                s * 0.05,
            );
            cv.line(
                cx - s * 0.06,
                cy - s * 0.11,
                cx + s * 0.18,
                cy + s * 0.02,
                s * 0.045,
                soft,
            );
        }
        _ => cv.text("{x}", cx, cy, s * 0.4, col, 1),
    }
}

impl App {
    pub fn draw_add(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);
        self.add_t = 1.0;
        self.cv.clear(THEME.bg);
        let head = 72.0 * u;
        let m = 14.0 * u;
        let node_name = self.pr.nodes[self.node_idx()].name.clone();
        self.cv
            .text("Добавить", m, 26.0 * u, 24.0 * u, THEME.text, 0);
        self.ui.label(
            &mut self.cv,
            Rect::new(m, 48.0 * u, w - 90.0 * u, 16.0 * u),
            &format!("узел или ресурс в «{node_name}»"),
            12.0 * u,
            THEME.dim,
            0,
        );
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
            self.add_open = false;
            return;
        }

        let cols = if g.wide { 3 } else { 2 };
        let gap = 10.0 * u;
        let cw = (w - 2.0 * m - gap * (cols - 1) as f32) / cols as f32;
        let ch = 76.0 * u;
        let area = Rect::new(0.0, head, w, h - head);
        let mut total = 8.0 * u;
        for (_, items) in SECTIONS.iter() {
            total += 26.0 * u + items.len().div_ceil(cols) as f32 * (ch + gap) + 6.0 * u;
        }
        self.ui.scroll(area, &mut self.scroll_a, total);
        self.cv.set_clip(area.x, area.y, area.w, area.h);
        let mut y = area.y + 6.0 * u - self.scroll_a;
        let mut chosen: Option<&'static str> = None;
        for (title, items) in SECTIONS.iter() {
            self.cv
                .text(title, m + 2.0 * u, y + 9.0 * u, 11.0 * u, THEME.dim, 0);
            y += 24.0 * u;
            for (k, it) in items.iter().enumerate() {
                let col = k % cols;
                if k > 0 && col == 0 {
                    y += ch + gap;
                }
                let x = m + col as f32 * (cw + gap);
                let r = Rect::new(x, y, cw, ch);
                if r.y + r.h < area.y || r.y > area.y + area.h {
                    continue;
                }
                let held = self.ui.held(r) && area.contains(self.ui.p.x, self.ui.p.y);
                let bg = if held {
                    THEME.panel2.shade(1.2)
                } else {
                    THEME.panel
                };
                let ac = Color::rgb(it.accent);
                self.cv.fill_rect(r.x, r.y, r.w, r.h, bg, 14.0 * u);
                self.cv
                    .stroke_rect(r.x, r.y, r.w, r.h, u, THEME.line, 14.0 * u);
                let tile = 44.0 * u;
                let tx = r.x + 12.0 * u;
                let ty = r.y + (ch - tile) / 2.0;
                self.cv
                    .fill_rect(tx, ty, tile, tile, ac.alpha(0.18), 12.0 * u);
                icon(
                    &mut self.cv,
                    it.key,
                    tx + tile / 2.0,
                    ty + tile / 2.0,
                    tile,
                    ac,
                );
                let text_x = tx + tile + 10.0 * u;
                let text_w = (r.x + r.w - text_x - 8.0 * u).max(20.0);
                self.ui.label(
                    &mut self.cv,
                    Rect::new(text_x, r.y + 12.0 * u, text_w, 22.0 * u),
                    it.title,
                    15.0 * u,
                    THEME.text,
                    0,
                );
                self.ui.label(
                    &mut self.cv,
                    Rect::new(text_x, r.y + 36.0 * u, text_w, 26.0 * u),
                    it.desc,
                    11.0 * u,
                    THEME.dim,
                    0,
                );
                if area.contains(self.ui.p.x, self.ui.p.y) && self.ui.clicked(r) {
                    chosen = Some(it.key);
                }
            }
            y += ch + gap + 6.0 * u;
        }
        self.cv.reset_clip();
        if let Some(k) = chosen {
            self.add_action(k);
        }
    }

    fn add_action(&mut self, key: &str) {
        let ni = self.node_idx();
        let push = |s: &mut Self, mut el: Element, base: &str| {
            let n = &mut s.pr.nodes[ni];
            el.id = n.new_elem_id(base);
            // выбран контейнер (или его ребёнок) — новый элемент кладём внутрь
            let boxed = s.sel.and_then(|i| n.elems.get(i)).and_then(|e| {
                if e.layout {
                    Some(e.id.clone())
                } else {
                    n.find_idx(&e.parent)
                        .filter(|&p| n.elems[p].layout)
                        .map(|_| e.parent.clone())
                }
            });
            let keep = boxed.is_some() && !el.layout;
            if let Some(id) = boxed.filter(|_| !el.layout) {
                el.parent = id;
            }
            n.elems.push(el);
            if !keep {
                s.sel = Some(n.elems.len() - 1);
            }
            s.add_open = false;
            s.save();
        };
        let base = Element {
            x: 60.0,
            y: 60.0,
            w: 160.0,
            h: 50.0,
            ..Default::default()
        };
        match key {
            "text" => push(
                self,
                Element {
                    ty: ElemType::Text,
                    text: "Текст".into(),
                    color: Color::WHITE,
                    ..base
                },
                "text",
            ),
            "button" => push(
                self,
                Element {
                    ty: ElemType::Button,
                    text: "Кнопка".into(),
                    press: 0.92,
                    radius_tl: 10.0,
                    radius_tr: 10.0,
                    radius_bl: 10.0,
                    radius_br: 10.0,
                    ..base
                },
                "button",
            ),
            "circle" => push(
                self,
                Element {
                    ty: ElemType::Circle,
                    w: 100.0,
                    h: 100.0,
                    color: Color::rgb(0xe67e51),
                    ..base
                },
                "circle",
            ),
            "rect" => push(
                self,
                Element {
                    ty: ElemType::Rect,
                    w: 180.0,
                    h: 100.0,
                    color: Color::rgb(0x9b72f2),
                    ..base
                },
                "rect",
            ),
            "scroll" => push(
                self,
                Element {
                    ty: ElemType::Rect,
                    layout: true,
                    w: 300.0,
                    h: 260.0,
                    color: Color::rgb(0x211f26),
                    radius_tl: 16.0,
                    radius_tr: 16.0,
                    radius_bl: 16.0,
                    radius_br: 16.0,
                    ..base
                },
                "scroll",
            ),
            "panel" => push(
                self,
                Element {
                    ty: ElemType::Rect,
                    w: 240.0,
                    h: 160.0,
                    color: Color::rgb(0x2b2930),
                    alpha: 0.85,
                    radius_tl: 16.0,
                    radius_tr: 16.0,
                    radius_bl: 16.0,
                    radius_br: 16.0,
                    ..base
                },
                "panel",
            ),
            "colorrect" => push(
                self,
                Element {
                    ty: ElemType::Rect,
                    w: 160.0,
                    h: 160.0,
                    color: Color::WHITE,
                    ..base
                },
                "colorrect",
            ),
            "separator" => push(
                self,
                Element {
                    ty: ElemType::Rect,
                    w: 240.0,
                    h: 2.0,
                    color: Color::rgb(0x938f99),
                    ..base
                },
                "separator",
            ),
            "touch" => push(
                self,
                Element {
                    ty: ElemType::Button,
                    w: 88.0,
                    h: 88.0,
                    text: "A".into(),
                    press: 0.9,
                    radius_tl: 44.0,
                    radius_tr: 44.0,
                    radius_bl: 44.0,
                    radius_br: 44.0,
                    ..base
                },
                "touch",
            ),
            "image" => {
                self.add_open = false;
                self.ask_pick("photo");
            }
            "blocks" => {
                self.add_open = false;
                self.blocks_open = true;
                self.blocks_picker = false;
                self.scroll_b = 0.0;
            }
            "joystick" => push(
                self,
                Element {
                    ty: ElemType::Joystick,
                    w: 120.0,
                    h: 120.0,
                    fixed: true,
                    ..base
                },
                "joystick",
            ),
            "bar" => push(
                self,
                Element {
                    ty: ElemType::Bar,
                    w: 200.0,
                    h: 22.0,
                    color: Color::rgb(0x34c77b),
                    ..base
                },
                "bar",
            ),
            "sound" => {
                push(
                    self,
                    Element {
                        ty: ElemType::Sound,
                        w: 64.0,
                        h: 64.0,
                        solid: true,
                        value: 1.0,
                        max_value: 1.0,
                        color: Color::rgb(0x2fb8c4),
                        ..base
                    },
                    "sound",
                );
                self.ask_pick("sound_el");
                self.fdir = self.pr.paths.sounds.clone();
            }
            "instance" => {
                let cur = self.pr.nodes[ni].id.clone();
                if self.pr.nodes.iter().any(|n| n.id != cur) {
                    self.add_open = false;
                    self.node_pick_mode = 1;
                    self.scroll_np = 0.0;
                } else {
                    self.add_open = false;
                    self.note("Сначала создайте вторую ноду");
                }
            }
            "node" => {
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
                self.add_open = false;
                self.res_dirty = true;
                self.save();
            }
            _ => {
                self.add_open = false;
                self.vars_open = true;
                self.scroll_v = 0.0;
                self.var_doomed = None;
                self.begin_new_var();
            }
        }
    }
}
