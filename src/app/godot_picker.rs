//! Ресурсный пикер и редактор цветов/градиентов в стиле Godot (по референсам 246491.jpg и 246490.png):
//! 1. Режим `ResourceMenu`: выбор источника заливки / текстуры:
//!    - Быстрая загрузка с ресурсов (сетка превью из папки картинок проекта + кнопка "+ Фото" с устройства)
//!    - Градиент (GradientTexture — 1D многоточечный градиент + встроенный HSV/RGB/A/Hex пикер как на 246491.jpg)
//!    - 2D Градиент (MultipointGradient2D — 2D превью с перетаскиваемыми точками, Width/Height, Points Array, Falloff Mode/Strength, Linear Mixing как на 246490.png)
//!    - Цвет (Solid Color — полный HSV/RGB/A/Hex пикер как на 246491.jpg)
//! 2. Полный HSV / RGB / Alpha / Hex Color Picker (как на скриншоте 246491.jpg) для любых цветовых свойств.

use super::ui::ACC_FILL;
use super::App;
use crate::core::types::{
    hsv_to_rgb, rgb_to_hsv, sample_gradient_1d, Color, GradPoint2D, GradStop, Gradient2D, Rect,
};
use crate::scene::{res, ElemType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GodotMode {
    /// Меню выбора типа ресурса: Быстрая загрузка / Градиент / 2D Градиент / Цвет
    ResourceMenu,
    /// Быстрая загрузка картинки из ресурсов проекта
    QuickResources,
    /// 1D GradientTexture (фото 1: 246491.jpg)
    Gradient1D,
    /// 2D MultipointGradient2D (фото 2: 246490.png)
    Gradient2D,
    /// Чистый цвет HSV/RGB/A/Hex (фото 1: 246491.jpg)
    ColorOnly,
}

#[derive(Clone, Debug)]
pub struct GodotPickerState {
    /// Цель редактирования (`color`, `bg`, `bar_fill`, `bar_bg`, `file`, `text_stroke_color`, `shadow_color`, `rule_color:0`, `proj_rule_color:0`, `ovr_img:name`, `ps_app_icon`)
    pub target: String,
    pub mode: GodotMode,
    /// Разрешены ли режимы текстуры и градиентов (true для Image, Bar, Rect, Button; false для чистого цвета)
    pub allow_resource: bool,
    pub allow_gradient: bool,
    /// Текущий цвет в HSV + Alpha (для точного пикера без потери оттенка при S=0 или V=0)
    pub hue: f32,
    pub sat: f32,
    pub val: f32,
    pub alpha: u8,
    /// Режим слайдеров: false = RGB (0..255), true = HSV (0..360 / 0..100)
    pub hsv_mode: bool,
    /// Режим Raw (0.00..1.00 вместо 0..255)
    pub raw_mode: bool,
    /// Состояние перетаскивания в пикере: 0 = нет, 1 = SV-квадрат, 2 = Hue-полоса, 3..6 = слайдеры R/G/B/A, 7 = стоп 1D-градиента, 8 = точка 2D-градиента
    pub drag_part: u8,
    /// 1D градиент (GradientTexture)
    pub stops: Vec<GradStop>,
    pub sel_stop: usize,
    /// 2D градиент (MultipointGradient2D)
    pub grad2d: Gradient2D,
    pub sel_pt2d: usize,
    /// Редактируем ли сейчас цвет выбранной точки 2D-градиента во встроенном пикере
    pub editing_pt2d_color: bool,
    /// Прокрутка списка ресурсов или инспектора 2D градиента
    pub scroll: f32,
    /// Кэшированный список картинок проекта для быстрой загрузки
    pub res_images: Vec<String>,
}

impl GodotPickerState {
    pub fn set_color(&mut self, c: Color) {
        let (h, s, v) = rgb_to_hsv(c.r, c.g, c.b);
        if s > 0.001 {
            self.hue = h;
        }
        self.sat = s;
        self.val = v;
        self.alpha = c.a;
    }

    pub fn current_color(&self) -> Color {
        let (r, g, b) = hsv_to_rgb(self.hue, self.sat, self.val);
        Color {
            r,
            g,
            b,
            a: self.alpha,
        }
    }
}

fn collect_images_recursive(base: &str, cur: &str, out: &mut Vec<String>) {
    let dir = if cur.is_empty() {
        base.to_string()
    } else {
        format!("{base}/{cur}")
    };
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let rel = if cur.is_empty() {
            name.clone()
        } else {
            format!("{cur}/{name}")
        };
        if entry.file_type().map_or(false, |t| t.is_dir()) {
            collect_images_recursive(base, &rel, out);
        } else {
            let low = name.to_lowercase();
            if low.ends_with(".png")
                || low.ends_with(".jpg")
                || low.ends_with(".jpeg")
                || low.ends_with(".webp")
            {
                out.push(rel);
            }
        }
    }
}

impl App {
    /// Открыть меню в стиле Godot (Быстрая загрузка с ресурсов / Градиент / 2D Градиент / Цвет)
    /// или сразу пикер цвета для чисто цветовых полей.
    pub fn open_godot_picker(&mut self, target: &str) {
        self.ui.consume_click();
        let ni = self.node_idx();
        let mut initial_col = Color::rgb(0x4f8cff);
        let mut stops = vec![
            GradStop {
                pos: 0.0,
                color: Color::rgb(0x0b0b0d),
            },
            GradStop {
                pos: 0.35,
                color: Color::rgb(0xdb0f0f),
            },
            GradStop {
                pos: 0.78,
                color: Color::WHITE,
            },
            GradStop {
                pos: 1.0,
                color: Color::rgb(0xed1212),
            },
        ];
        let mut grad2d = Gradient2D::default();
        let mut allow_resource = false;
        let mut allow_gradient = false;
        let mut start_mode = GodotMode::ColorOnly;

        if target == "bg" {
            initial_col = self.pr.nodes[ni].bg;
        } else if let Some(ri) = target
            .strip_prefix("proj_rule_color:")
            .and_then(|x| x.parse::<usize>().ok())
        {
            initial_col = self
                .proj_rule_lines()
                .get(ri)
                .and_then(|l| crate::gfx::rich::parse_rules(l).into_iter().next())
                .and_then(|r| r.st.color)
                .unwrap_or(Color::WHITE);
        } else if target == "ps_app_icon" || target.starts_with("ovr_img:") {
            allow_resource = true;
            allow_gradient = false;
            start_mode = GodotMode::QuickResources;
        } else if let Some(s) = self.sel {
            let e = &self.pr.nodes[ni].elems[s];
            match target {
                "text_stroke_color" => initial_col = e.text_stroke_color,
                "shadow_color" => initial_col = e.shadow_color,
                w if w.starts_with("rule_color:") => {
                    let ri: usize = w["rule_color:".len()..].parse().unwrap_or(usize::MAX);
                    initial_col = e
                        .text_rules
                        .split(|c| c == ';' || c == '\n')
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .nth(ri)
                        .and_then(|l| crate::gfx::rich::parse_rules(l).into_iter().next())
                        .and_then(|r| r.st.color)
                        .unwrap_or(Color::WHITE);
                }
                "file" => {
                    allow_resource = true;
                    allow_gradient = false;
                    start_mode = GodotMode::ResourceMenu;
                }
                "bar_bg" => {
                    allow_resource = true;
                    allow_gradient = false;
                    start_mode = GodotMode::QuickResources;
                }
                "bar_fill" | "color" => {
                    initial_col = e.color;
                    if !e.grad_1d.is_empty() {
                        stops = e.grad_1d.clone();
                    }
                    if let Some(ref g2) = e.grad_2d {
                        grad2d = g2.clone();
                    }
                    if matches!(e.ty, ElemType::Bar | ElemType::Rect | ElemType::Button) {
                        allow_resource = e.ty == ElemType::Bar;
                        allow_gradient = true;
                        start_mode = if target == "bar_fill" {
                            GodotMode::ResourceMenu
                        } else {
                            match e.fill_mode {
                                1 => GodotMode::Gradient1D,
                                2 => GodotMode::Gradient2D,
                                3 if e.ty == ElemType::Bar => GodotMode::QuickResources,
                                _ => {
                                    if e.ty == ElemType::Bar {
                                        GodotMode::ResourceMenu
                                    } else {
                                        GodotMode::ColorOnly
                                    }
                                }
                            }
                        };
                    }
                }
                _ => initial_col = e.color,
            }
        }

        let mut res_images = Vec::new();
        let img_base = self.at(&self.pr.paths.images);
        collect_images_recursive(&img_base, "", &mut res_images);
        res_images.sort();

        let mut st = GodotPickerState {
            target: target.to_string(),
            mode: start_mode,
            allow_resource,
            allow_gradient,
            hue: 0.0,
            sat: 0.93,
            val: 0.86,
            alpha: 255,
            hsv_mode: false,
            raw_mode: false,
            drag_part: 0,
            stops,
            sel_stop: 0,
            grad2d,
            sel_pt2d: 0,
            editing_pt2d_color: false,
            scroll: 0.0,
            res_images,
        };
        st.set_color(initial_col);
        if st.mode == GodotMode::Gradient1D && !st.stops.is_empty() {
            let idx = st.sel_stop.min(st.stops.len() - 1);
            st.set_color(st.stops[idx].color);
        }
        self.godot_pick = Some(st);
    }

    /// Применить выбранный цвет / градиент / текстуру к целевому объекту в реальном времени.
    pub fn apply_godot_picker(&mut self, st: &GodotPickerState, save_now: bool) {
        let ni = self.node_idx();
        let col = st.current_color();
        match st.target.as_str() {
            "bg" => {
                self.pr.nodes[ni].bg = col;
            }
            w if w.starts_with("proj_rule_color:") => {
                if let Ok(ri) = w["proj_rule_color:".len()..].parse::<usize>() {
                    self.proj_rule_edit(ri, |r| r.st.color = Some(col));
                    return;
                }
            }
            w if w.starts_with("rule_color:") => {
                if let (Some(s), Ok(ri)) = (self.sel, w["rule_color:".len()..].parse::<usize>()) {
                    self.rule_edit(ni, s, ri, |r| r.st.color = Some(col));
                    return;
                }
            }
            _ => {
                if let Some(s) = self.sel {
                    let e = &mut self.pr.nodes[ni].elems[s];
                    match st.target.as_str() {
                        "text_stroke_color" => e.text_stroke_color = col,
                        "shadow_color" => e.shadow_color = col,
                        _ => match st.mode {
                            GodotMode::Gradient1D => {
                                e.fill_mode = 1;
                                e.grad_1d = st.stops.clone();
                            }
                            GodotMode::Gradient2D => {
                                e.fill_mode = 2;
                                e.grad_2d = Some(st.grad2d.clone());
                            }
                            GodotMode::ColorOnly => {
                                e.color = col;
                                if matches!(e.ty, ElemType::Bar | ElemType::Rect | ElemType::Button)
                                {
                                    e.fill_mode = 0;
                                }
                            }
                            _ => {}
                        },
                    }
                }
            }
        }
        if save_now {
            self.save();
        }
    }

    pub fn draw_godot_picker(&mut self) {
        let Some(mut st) = self.godot_pick.take() else {
            return;
        };
        let (g, u) = (self.g, self.ui.u);
        let (w, h) = (g.w, g.h);

        // Сбрасываем drag при отпускании пальца
        if !self.ui.p.down && st.drag_part != 0 {
            st.drag_part = 0;
            self.apply_godot_picker(&st, true);
        }

        self.cv.overlay(Color::rgba(0, 175));
        let pw = (w - 20.0 * u).min(430.0 * u);
        let ph = match st.mode {
            GodotMode::ResourceMenu => (270.0 * u).min(h - 32.0 * u),
            GodotMode::QuickResources => (h - 36.0 * u).min(560.0 * u),
            GodotMode::Gradient1D => (h - 24.0 * u).min(610.0 * u),
            GodotMode::Gradient2D => (h - 24.0 * u).min(650.0 * u),
            GodotMode::ColorOnly => (h - 28.0 * u).min(484.0 * u),
        };
        let bx = Rect::new((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
        let m = 12.0 * u;

        // Палитра в точности в стиле Godot Inspector (тёмно-синий сланец как на 246491.jpg / 246490.png)
        let godot_bg = Color::rgb(0x262c3b);
        let godot_hdr = Color::rgb(0x323b4f);
        let godot_field = Color::rgb(0x1b202c);
        let godot_blue = Color::rgb(0x639bff);

        self.cv
            .fill_rect(bx.x, bx.y, bx.w, bx.h, godot_bg, 12.0 * u);
        self.cv
            .stroke_rect(bx.x, bx.y, bx.w, bx.h, u, Color::rgb(0x47536e), 12.0 * u);

        // Верхний заголовок в стиле Godot
        let hdr_h = 38.0 * u;
        self.cv.fill_rect_corners(
            bx.x,
            bx.y,
            bx.w,
            hdr_h,
            godot_hdr,
            [12.0 * u, 12.0 * u, 0.0, 0.0],
        );
        let title_txt = match st.mode {
            GodotMode::ResourceMenu => "Ресурс / Заливка (Godot)",
            GodotMode::QuickResources => "Быстрая загрузка с ресурсов",
            GodotMode::Gradient1D => "GradientTexture",
            GodotMode::Gradient2D => "MultipointGradient2D",
            GodotMode::ColorOnly => "ColorPicker",
        };
        self.ui.label(
            &mut self.cv,
            Rect::new(bx.x + m, bx.y, bx.w - 86.0 * u, hdr_h),
            title_txt,
            14.5 * u,
            Color::WHITE,
            1,
        );

        // Кнопка "Назад" к меню ресурсов (если открыто из ResourceMenu) и кнопка "✕"
        if st.mode != GodotMode::ResourceMenu && (st.allow_resource || st.allow_gradient) {
            let back_r = Rect::new(
                bx.x + bx.w - 78.0 * u,
                bx.y + 5.0 * u,
                36.0 * u,
                hdr_h - 10.0 * u,
            );
            self.cv
                .fill_rect(back_r.x, back_r.y, back_r.w, back_r.h, godot_field, 7.0 * u);
            self.ui
                .label(&mut self.cv, back_r, "↩", 13.5 * u, godot_blue, 1);
            if self.ui.clicked(back_r) {
                st.mode = GodotMode::ResourceMenu;
                st.editing_pt2d_color = false;
                st.scroll = 0.0;
                self.godot_pick = Some(st);
                return;
            }
        }
        let close_r = Rect::new(
            bx.x + bx.w - 38.0 * u,
            bx.y + 5.0 * u,
            30.0 * u,
            hdr_h - 10.0 * u,
        );
        self.cv.fill_rect(
            close_r.x,
            close_r.y,
            close_r.w,
            close_r.h,
            godot_field,
            7.0 * u,
        );
        self.ui.label(
            &mut self.cv,
            close_r,
            "✕",
            13.0 * u,
            Color::rgb(0xc8d0e0),
            1,
        );
        if self.ui.clicked(close_r) {
            self.apply_godot_picker(&st, true);
            return;
        }

        let content = Rect::new(
            bx.x + m,
            bx.y + hdr_h + 8.0 * u,
            bx.w - 2.0 * m,
            bx.h - hdr_h - 16.0 * u,
        );

        match st.mode {
            GodotMode::ResourceMenu => {
                // Меню в стиле Godot:
                // 1) Быстрая загрузка с ресурсов
                // 2) Загрузить с устройства (+ Фото)
                // 3) Новый GradientTexture (1D градиент)
                // 4) Новый MultipointGradient2D (2D градиент)
                // 5) Цвет (Solid Color)
                let mut items: Vec<(&str, &str, Color, u8)> = Vec::new();
                if st.allow_resource {
                    items.push((
                        "Быстрая загрузка с ресурсов",
                        "Выбрать картинку из папки проекта",
                        Color::rgb(0x52c48a),
                        1,
                    ));
                    items.push((
                        "Загрузить с устройства (+ Фото)",
                        "Импортировать PNG/JPG в проект",
                        Color::rgb(0x639bff),
                        2,
                    ));
                }
                if st.allow_gradient {
                    items.push((
                        "Новый GradientTexture",
                        "1D градиент с точками и HSV/RGB пикером",
                        Color::rgb(0xff7b54),
                        3,
                    ));
                    items.push((
                        "Новый MultipointGradient2D",
                        "2D многоточечный градиент (Points, Falloff)",
                        Color::rgb(0xb47cff),
                        4,
                    ));
                    items.push((
                        "Цвет (Solid Color)",
                        "Однотонная заливка + HSV/RGB/Hex пикер",
                        Color::rgb(0xf5c84c),
                        5,
                    ));
                }
                let row_h = 44.0 * u;
                let mut ry = content.y;
                for (title, sub, badge_col, action_id) in items {
                    let r = Rect::new(content.x, ry, content.w, row_h - 4.0 * u);
                    let held = self.ui.held(r);
                    self.cv.fill_rect(
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        if held { godot_hdr } else { godot_field },
                        8.0 * u,
                    );
                    self.cv
                        .stroke_rect(r.x, r.y, r.w, r.h, u, badge_col.alpha(0.45), 8.0 * u);
                    // Цветная иконка ресурса слева как в Godot
                    let ic =
                        Rect::new(r.x + 8.0 * u, r.y + 7.0 * u, r.h - 14.0 * u, r.h - 14.0 * u);
                    self.cv
                        .fill_rect(ic.x, ic.y, ic.w, ic.h, badge_col.alpha(0.25), 6.0 * u);
                    self.cv
                        .stroke_rect(ic.x, ic.y, ic.w, ic.h, 1.5, badge_col, 6.0 * u);
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(
                            ic.x + ic.w + 10.0 * u,
                            r.y + 3.0 * u,
                            r.w - ic.w - 24.0 * u,
                            19.0 * u,
                        ),
                        title,
                        12.5 * u,
                        Color::WHITE,
                        0,
                    );
                    self.ui.label(
                        &mut self.cv,
                        Rect::new(
                            ic.x + ic.w + 10.0 * u,
                            r.y + 21.0 * u,
                            r.w - ic.w - 24.0 * u,
                            15.0 * u,
                        ),
                        sub,
                        10.0 * u,
                        Color::rgb(0x9aa6c0),
                        0,
                    );
                    if self.ui.clicked(r) {
                        match action_id {
                            1 => {
                                st.mode = GodotMode::QuickResources;
                                st.scroll = 0.0;
                            }
                            2 => {
                                let tgt = st.target.clone();
                                self.ask_pick_sys(&tgt);
                                return;
                            }
                            3 => {
                                st.mode = GodotMode::Gradient1D;
                                if let Some(first) = st.stops.first() {
                                    st.set_color(first.color);
                                }
                                self.apply_godot_picker(&st, true);
                            }
                            4 => {
                                st.mode = GodotMode::Gradient2D;
                                st.editing_pt2d_color = false;
                                self.apply_godot_picker(&st, true);
                            }
                            _ => {
                                st.mode = GodotMode::ColorOnly;
                                self.apply_godot_picker(&st, true);
                            }
                        }
                    }
                    ry += row_h;
                }
            }
            GodotMode::QuickResources => {
                // Быстрая загрузка из ресурсов проекта: верхняя панель [+ Фото] + сетка картинок с миниатюрами
                let top_h = 34.0 * u;
                let add_r = Rect::new(content.x, content.y, content.w * 0.58, top_h);
                let all_r = Rect::new(
                    content.x + content.w * 0.60,
                    content.y,
                    content.w * 0.40,
                    top_h,
                );
                if self.ui.button(
                    &mut self.cv,
                    add_r,
                    "+ Загрузить с устройства",
                    1,
                    true,
                    11.5 * u,
                ) {
                    let tgt = st.target.clone();
                    self.ask_pick_sys(&tgt);
                    return;
                }
                if self
                    .ui
                    .button(&mut self.cv, all_r, "Все файлы…", 0, true, 11.5 * u)
                {
                    let tgt = st.target.clone();
                    self.ask_pick(&tgt);
                    return;
                }

                let grid_area = Rect::new(
                    content.x,
                    content.y + top_h + 8.0 * u,
                    content.w,
                    (content.h - top_h - 8.0 * u).max(40.0 * u),
                );
                let cols = 3usize;
                let gap = 6.0 * u;
                let cw = (grid_area.w - gap * (cols as f32 - 1.0)) / cols as f32;
                let ch = cw + 22.0 * u;
                let total_h = st.res_images.len().div_ceil(cols) as f32 * (ch + gap) + 8.0 * u;
                self.ui.scroll(grid_area, &mut st.scroll, total_h);
                self.cv
                    .set_clip(grid_area.x, grid_area.y, grid_area.w, grid_area.h);

                if st.res_images.is_empty() {
                    self.ui.label(
                        &mut self.cv,
                        grid_area.inset(12.0 * u),
                        "В папке ресурсов пока нет картинок.\nНажмите «+ Загрузить с устройства».",
                        12.0 * u,
                        Color::rgb(0x9aa6c0),
                        1,
                    );
                } else {
                    let inside = grid_area.contains(self.ui.p.x, self.ui.p.y);
                    let mut chosen_rel: Option<String> = None;
                    for (idx, rel_in_img) in st.res_images.iter().enumerate() {
                        let r_i = idx / cols;
                        let c_i = idx % cols;
                        let cr = Rect::new(
                            grid_area.x + c_i as f32 * (cw + gap),
                            grid_area.y + r_i as f32 * (ch + gap) - st.scroll,
                            cw,
                            ch,
                        );
                        if cr.y + cr.h < grid_area.y || cr.y > grid_area.y + grid_area.h {
                            continue;
                        }
                        let held = inside && self.ui.held(cr);
                        self.cv.fill_rect(
                            cr.x,
                            cr.y,
                            cr.w,
                            cr.h,
                            if held { godot_hdr } else { godot_field },
                            8.0 * u,
                        );
                        self.cv.stroke_rect(
                            cr.x,
                            cr.y,
                            cr.w,
                            cr.h,
                            u,
                            Color::rgb(0x47536e),
                            8.0 * u,
                        );

                        let full_rel = res::join(&self.pr.paths.images, rel_in_img);
                        let full_path = self.at(&full_rel);
                        let im = self.images.get(&full_path);
                        let thumb = Rect::new(
                            cr.x + 6.0 * u,
                            cr.y + 6.0 * u,
                            cr.w - 12.0 * u,
                            cw - 12.0 * u,
                        );
                        if im.w > 0 && im.h > 0 {
                            let k = (thumb.w / im.w as f32).min(thumb.h / im.h as f32);
                            let dw = im.w as f32 * k;
                            let dh = im.h as f32 * k;
                            self.cv.blit(
                                &im,
                                thumb.x + (thumb.w - dw) * 0.5,
                                thumb.y + (thumb.h - dh) * 0.5,
                                dw,
                                dh,
                            );
                        }
                        let fname = rel_in_img.rsplit('/').next().unwrap_or(rel_in_img);
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(
                                cr.x + 4.0 * u,
                                cr.y + cw - 2.0 * u,
                                cr.w - 8.0 * u,
                                20.0 * u,
                            ),
                            fname,
                            10.0 * u,
                            Color::WHITE,
                            1,
                        );
                        if inside && self.ui.clicked(cr) {
                            chosen_rel = Some(full_rel);
                        }
                    }
                    if let Some(full_rel) = chosen_rel {
                        self.cv.reset_clip();
                        let res_p = res::res_path(&full_rel);
                        let ni = self.node_idx();
                        if st.target == "ps_app_icon" {
                            self.pr.app_icon = res_p;
                            self.save();
                        } else if let (Some(name), Some(s)) =
                            (st.target.strip_prefix("ovr_img:"), self.sel)
                        {
                            self.set_override(ni, s, name, &res_p);
                            self.save();
                        } else if let Some(s) = self.sel {
                            let e = &mut self.pr.nodes[ni].elems[s];
                            if st.target == "bar_bg" {
                                e.bg_texture = res_p;
                            } else if e.ty == ElemType::Bar {
                                e.fill_texture = res_p;
                                e.fill_mode = 3;
                            } else {
                                e.text = res_p;
                            }
                            self.save();
                        }
                        return;
                    }
                }
                self.cv.reset_clip();
            }
            GodotMode::Gradient1D => {
                // Повторяем экран GradientTexture из фото 1 (246491.jpg):
                // - Верхняя панель Gradient + [+ Стоп] [- Стоп]
                // - Полоса градиента с маркерными ползунками остановок
                // - Встроенный полный HSV/RGB/A/Hex пикер для выбранной остановки
                let mut y = content.y;
                let top_h = 28.0 * u;
                self.cv
                    .fill_rect(content.x, y, content.w, top_h, godot_hdr, 6.0 * u);
                self.ui.label(
                    &mut self.cv,
                    Rect::new(content.x + 8.0 * u, y, 100.0 * u, top_h),
                    "Gradient",
                    12.0 * u,
                    Color::rgb(0xc8d0e0),
                    0,
                );

                let add_stp = Rect::new(
                    content.x + content.w - 118.0 * u,
                    y + 3.0 * u,
                    54.0 * u,
                    top_h - 6.0 * u,
                );
                let del_stp = Rect::new(
                    content.x + content.w - 58.0 * u,
                    y + 3.0 * u,
                    52.0 * u,
                    top_h - 6.0 * u,
                );
                if self
                    .ui
                    .button(&mut self.cv, add_stp, "+ Точка", 1, true, 10.5 * u)
                {
                    let cur_pos = st.stops.get(st.sel_stop).map_or(0.5, |s| s.pos);
                    let new_pos = if cur_pos < 0.85 {
                        (cur_pos + 0.15).min(1.0)
                    } else {
                        (cur_pos - 0.15).max(0.0)
                    };
                    let new_col = sample_gradient_1d(&st.stops, new_pos, st.current_color());
                    st.stops.push(GradStop {
                        pos: new_pos,
                        color: new_col,
                    });
                    st.stops.sort_by(|a, b| {
                        a.pos
                            .partial_cmp(&b.pos)
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                    st.sel_stop = st
                        .stops
                        .iter()
                        .position(|s| (s.pos - new_pos).abs() < 1e-4)
                        .unwrap_or(0);
                    st.set_color(st.stops[st.sel_stop].color);
                    self.apply_godot_picker(&st, true);
                }
                if st.stops.len() > 2
                    && self
                        .ui
                        .button(&mut self.cv, del_stp, "− Удал.", 2, true, 10.5 * u)
                    && st.sel_stop < st.stops.len()
                {
                    st.stops.remove(st.sel_stop);
                    st.sel_stop = st.sel_stop.min(st.stops.len() - 1);
                    st.set_color(st.stops[st.sel_stop].color);
                    self.apply_godot_picker(&st, true);
                }
                y += top_h + 6.0 * u;

                // Полоса 1D градиента с вертикальными прямоугольными ползунками как на 246491.jpg
                let bar_h = 34.0 * u;
                let bar_r = Rect::new(content.x, y, content.w, bar_h);
                self.cv.fill_gradient_1d_rot(
                    bar_r.x,
                    bar_r.y,
                    bar_r.w,
                    bar_r.h,
                    &st.stops,
                    Color::WHITE,
                    1.0,
                    [4.0 * u; 4],
                    0.0,
                );
                self.cv.stroke_rect(
                    bar_r.x,
                    bar_r.y,
                    bar_r.w,
                    bar_r.h,
                    u,
                    Color::rgb(0x556280),
                    4.0 * u,
                );

                // Выбор / перетаскивание стопа
                if self.ui.p.pressed && bar_r.contains(self.ui.p.x, self.ui.p.y) {
                    let t = ((self.ui.p.x - bar_r.x) / bar_r.w.max(1.0)).clamp(0.0, 1.0);
                    // Проверяем попадание в существующий ползунок
                    let mut hit_idx = None;
                    for (si, stp) in st.stops.iter().enumerate() {
                        let sx = bar_r.x + stp.pos * bar_r.w;
                        if (self.ui.p.x - sx).abs() <= 14.0 * u {
                            hit_idx = Some(si);
                            break;
                        }
                    }
                    if let Some(si) = hit_idx {
                        st.sel_stop = si;
                        st.set_color(st.stops[si].color);
                        st.drag_part = 7;
                    } else {
                        // Тап по пустому месту полосы добавляет точку (как в Godot!)
                        let new_col = sample_gradient_1d(&st.stops, t, st.current_color());
                        st.stops.push(GradStop {
                            pos: t,
                            color: new_col,
                        });
                        st.stops.sort_by(|a, b| {
                            a.pos
                                .partial_cmp(&b.pos)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });
                        st.sel_stop = st
                            .stops
                            .iter()
                            .position(|s| (s.pos - t).abs() < 1e-4)
                            .unwrap_or(0);
                        st.set_color(st.stops[st.sel_stop].color);
                        st.drag_part = 7;
                        self.apply_godot_picker(&st, true);
                    }
                }
                if st.drag_part == 7 && self.ui.p.down {
                    let t = ((self.ui.p.x - bar_r.x) / bar_r.w.max(1.0)).clamp(0.0, 1.0);
                    if st.sel_stop < st.stops.len() {
                        st.stops[st.sel_stop].pos = t;
                        let active_col = st.stops[st.sel_stop].color;
                        st.stops.sort_by(|a, b| {
                            a.pos
                                .partial_cmp(&b.pos)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });
                        st.sel_stop = st
                            .stops
                            .iter()
                            .position(|s| (s.pos - t).abs() < 1e-5 && s.color == active_col)
                            .unwrap_or(st.sel_stop.min(st.stops.len() - 1));
                        self.apply_godot_picker(&st, false);
                    }
                }

                // Рисуем прямоугольные ползунки на полосе градиента (как на 246491.jpg)
                for (si, stp) in st.stops.iter().enumerate() {
                    let sx = bar_r.x + stp.pos * bar_r.w;
                    let selected = si == st.sel_stop;
                    let hw = if selected { 5.0 * u } else { 3.5 * u };
                    let hh = bar_r.h * 0.56;
                    let hy = bar_r.y + bar_r.h - hh;
                    self.cv
                        .fill_rect(sx - hw, hy, hw * 2.0, hh, stp.color, 2.0 * u);
                    self.cv.stroke_rect(
                        sx - hw,
                        hy,
                        hw * 2.0,
                        hh,
                        if selected { 1.8 * u } else { 1.0 * u },
                        if selected {
                            Color::WHITE
                        } else {
                            Color::rgb(0x909ab0)
                        },
                        2.0 * u,
                    );
                }
                y += bar_h + 8.0 * u;

                // Встроенный Godot ColorPicker (SV-квадрат + Hue + R/G/B/A + HSV/Raw + #Hex)
                let picker_area = Rect::new(
                    content.x,
                    y,
                    content.w,
                    (content.y + content.h - y).max(120.0 * u),
                );
                let changed = self.draw_godot_hsv_block(&mut st, picker_area);
                if changed {
                    if st.sel_stop < st.stops.len() {
                        st.stops[st.sel_stop].color = st.current_color();
                    }
                    self.apply_godot_picker(&st, false);
                }
            }
            GodotMode::Gradient2D => {
                // Повторяем экран MultipointGradient2D из фото 2 (246490.png):
                // - Если открыт под-пикер цвета точки (`st.editing_pt2d_color`), показываем его с кнопкой "← К точкам"
                if st.editing_pt2d_color {
                    let top_r = Rect::new(content.x, content.y, content.w, 30.0 * u);
                    if self.ui.button(
                        &mut self.cv,
                        top_r,
                        "← Вернуться к точкам MultipointGradient2D",
                        1,
                        true,
                        12.0 * u,
                    ) {
                        st.editing_pt2d_color = false;
                        self.apply_godot_picker(&st, true);
                        self.godot_pick = Some(st);
                        return;
                    }
                    let picker_area = Rect::new(
                        content.x,
                        content.y + 38.0 * u,
                        content.w,
                        (content.h - 38.0 * u).max(120.0 * u),
                    );
                    if self.draw_godot_hsv_block(&mut st, picker_area) {
                        if st.sel_pt2d < st.grad2d.points.len() {
                            st.grad2d.points[st.sel_pt2d].color = st.current_color();
                        }
                        self.apply_godot_picker(&st, false);
                    }
                    self.godot_pick = Some(st);
                    return;
                }

                // 1) Интерактивный 2D предпросмотр градиента с перетаскиваемыми точками-кольцами (как на 246490.png)
                let prev_h = (content.h * 0.28).clamp(86.0 * u, 132.0 * u);
                let prev_r = Rect::new(content.x, content.y, content.w, prev_h);
                self.cv.fill_gradient_2d_rot(
                    prev_r.x,
                    prev_r.y,
                    prev_r.w,
                    prev_r.h,
                    &st.grad2d,
                    Color::WHITE,
                    1.0,
                    [8.0 * u; 4],
                    0.0,
                );
                self.cv.stroke_rect(
                    prev_r.x,
                    prev_r.y,
                    prev_r.w,
                    prev_r.h,
                    u,
                    Color::rgb(0x556280),
                    8.0 * u,
                );

                if self.ui.p.pressed && prev_r.contains(self.ui.p.x, self.ui.p.y) {
                    let mut best = None;
                    let mut best_d = 26.0 * u;
                    for (pi, pt) in st.grad2d.points.iter().enumerate() {
                        let px = prev_r.x + pt.x * prev_r.w;
                        let py = prev_r.y + pt.y * prev_r.h;
                        let d = (self.ui.p.x - px).hypot(self.ui.p.y - py);
                        if d < best_d {
                            best_d = d;
                            best = Some(pi);
                        }
                    }
                    if let Some(pi) = best {
                        st.sel_pt2d = pi;
                        st.drag_part = 8;
                    }
                }
                if st.drag_part == 8 && self.ui.p.down && st.sel_pt2d < st.grad2d.points.len() {
                    st.grad2d.points[st.sel_pt2d].x =
                        ((self.ui.p.x - prev_r.x) / prev_r.w.max(1.0)).clamp(0.0, 1.0);
                    st.grad2d.points[st.sel_pt2d].y =
                        ((self.ui.p.y - prev_r.y) / prev_r.h.max(1.0)).clamp(0.0, 1.0);
                    self.apply_godot_picker(&st, false);
                }

                // Рисуем кольца точек на 2D превью как на 246490.png
                for (pi, pt) in st.grad2d.points.iter().enumerate() {
                    let px = prev_r.x + pt.x * prev_r.w;
                    let py = prev_r.y + pt.y * prev_r.h;
                    let sel = pi == st.sel_pt2d;
                    let ring_r = if sel { 14.0 * u } else { 11.0 * u };
                    self.cv.stroke_ellipse(
                        px,
                        py,
                        ring_r,
                        ring_r,
                        if sel { 1.8 * u } else { 1.1 * u },
                        pt.color.shade(1.25),
                    );
                    self.cv.fill_ellipse(px, py, 3.8 * u, 3.8 * u, Color::BLACK);
                    self.cv.fill_ellipse(px, py, 2.5 * u, 2.5 * u, pt.color);
                }

                // 2) Прокручиваемый инспектор параметров MultipointGradient2D (Width, Height, Points, + Add Element, Falloff Mode, Falloff Strength, Use Linear Mixing)
                let insp_area = Rect::new(
                    content.x,
                    prev_r.y + prev_r.h + 6.0 * u,
                    content.w,
                    (content.y + content.h - (prev_r.y + prev_r.h + 6.0 * u)).max(60.0 * u),
                );
                let row_h = 28.0 * u;
                let total_h = (11 + st.grad2d.points.len() * 4) as f32 * row_h;
                if st.drag_part == 0 {
                    self.ui.scroll(insp_area, &mut st.scroll, total_h);
                }
                self.cv
                    .set_clip(insp_area.x, insp_area.y, insp_area.w, insp_area.h);
                let mut iy = insp_area.y - st.scroll;
                let inside = insp_area.contains(self.ui.p.x, self.ui.p.y);
                let mut changed = false;

                // Width / Height
                for (dim_idx, (lbl, val)) in
                    [("Width", st.grad2d.width), ("Height", st.grad2d.height)]
                        .iter()
                        .enumerate()
                {
                    let r = Rect::new(insp_area.x, iy, insp_area.w, row_h - 3.0 * u);
                    iy += row_h;
                    if r.y + r.h >= insp_area.y && r.y <= insp_area.y + insp_area.h {
                        self.cv.fill_rect(r.x, r.y, r.w, r.h, godot_field, 6.0 * u);
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + 8.0 * u, r.y, r.w * 0.45, r.h),
                            lbl,
                            11.5 * u,
                            Color::rgb(0xb8c2d8),
                            0,
                        );
                        let m_r =
                            Rect::new(r.x + r.w - 64.0 * u, r.y + 2.0 * u, 28.0 * u, r.h - 4.0 * u);
                        let p_r =
                            Rect::new(r.x + r.w - 32.0 * u, r.y + 2.0 * u, 28.0 * u, r.h - 4.0 * u);
                        let v_r = Rect::new(r.x + r.w * 0.46, r.y, m_r.x - (r.x + r.w * 0.48), r.h);
                        self.ui.label(
                            &mut self.cv,
                            v_r,
                            &format!("{val}"),
                            12.0 * u,
                            Color::WHITE,
                            2,
                        );
                        self.cv
                            .fill_rect(m_r.x, m_r.y, m_r.w, m_r.h, godot_hdr, 5.0 * u);
                        self.ui
                            .label(&mut self.cv, m_r, "−", 13.0 * u, Color::WHITE, 1);
                        self.cv
                            .fill_rect(p_r.x, p_r.y, p_r.w, p_r.h, godot_hdr, 5.0 * u);
                        self.ui
                            .label(&mut self.cv, p_r, "+", 13.0 * u, Color::WHITE, 1);
                        if inside && self.ui.clicked(m_r) {
                            if dim_idx == 0 {
                                st.grad2d.width = (st.grad2d.width / 2).max(16);
                            } else {
                                st.grad2d.height = (st.grad2d.height / 2).max(16);
                            }
                            changed = true;
                        } else if inside && self.ui.clicked(p_r) {
                            if dim_idx == 0 {
                                st.grad2d.width = (st.grad2d.width * 2).min(1024);
                            } else {
                                st.grad2d.height = (st.grad2d.height * 2).min(1024);
                            }
                            changed = true;
                        }
                    }
                }

                // Points Header: `Points | Array[GradientPoint] (size N)`
                {
                    let r = Rect::new(insp_area.x, iy, insp_area.w, row_h - 3.0 * u);
                    iy += row_h;
                    if r.y + r.h >= insp_area.y && r.y <= insp_area.y + insp_area.h {
                        self.cv
                            .fill_rect(r.x, r.y, r.w, r.h, Color::rgb(0x3a3759), 6.0 * u);
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + 8.0 * u, r.y, r.w * 0.35, r.h),
                            "Points",
                            11.5 * u,
                            Color::WHITE,
                            0,
                        );
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + r.w * 0.36, r.y, r.w * 0.62, r.h),
                            &format!("Array[GradientPoint] (size {})", st.grad2d.points.len()),
                            11.0 * u,
                            godot_blue,
                            2,
                        );
                    }
                }

                // Список точек GradientPoint
                let mut del_pt: Option<usize> = None;
                let mut pick_col_pt: Option<usize> = None;
                for pi in 0..st.grad2d.points.len() {
                    let is_sel = pi == st.sel_pt2d;
                    let hdr_r = Rect::new(
                        insp_area.x + 4.0 * u,
                        iy,
                        insp_area.w - 8.0 * u,
                        row_h - 3.0 * u,
                    );
                    iy += row_h;
                    if hdr_r.y + hdr_r.h >= insp_area.y && hdr_r.y <= insp_area.y + insp_area.h {
                        self.cv.fill_rect(
                            hdr_r.x,
                            hdr_r.y,
                            hdr_r.w,
                            hdr_r.h,
                            if is_sel {
                                Color::rgb(0x5b4478)
                            } else {
                                godot_hdr
                            },
                            6.0 * u,
                        );
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(hdr_r.x + 8.0 * u, hdr_r.y, 40.0 * u, hdr_r.h),
                            &format!("{pi}"),
                            11.5 * u,
                            Color::WHITE,
                            0,
                        );
                        let sw_r = Rect::new(
                            hdr_r.x + 46.0 * u,
                            hdr_r.y + 4.0 * u,
                            26.0 * u,
                            hdr_r.h - 8.0 * u,
                        );
                        self.cv.fill_rect(
                            sw_r.x,
                            sw_r.y,
                            sw_r.w,
                            sw_r.h,
                            st.grad2d.points[pi].color,
                            4.0 * u,
                        );
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(
                                sw_r.x + sw_r.w + 8.0 * u,
                                hdr_r.y,
                                hdr_r.w - 116.0 * u,
                                hdr_r.h,
                            ),
                            "GradientPoint",
                            11.5 * u,
                            godot_blue,
                            0,
                        );
                        let trash_r = Rect::new(
                            hdr_r.x + hdr_r.w - 30.0 * u,
                            hdr_r.y + 2.0 * u,
                            26.0 * u,
                            hdr_r.h - 4.0 * u,
                        );
                        if st.grad2d.points.len() > 1 {
                            self.ui.label(
                                &mut self.cv,
                                trash_r,
                                "🗑",
                                11.5 * u,
                                Color::rgb(0xf28b82),
                                1,
                            );
                        }
                        if inside && st.grad2d.points.len() > 1 && self.ui.clicked(trash_r) {
                            del_pt = Some(pi);
                        } else if inside && self.ui.clicked(hdr_r) {
                            st.sel_pt2d = pi;
                        }
                    }

                    if is_sel {
                        // Position X / Y
                        let pos_r = Rect::new(
                            insp_area.x + 12.0 * u,
                            iy,
                            insp_area.w - 16.0 * u,
                            row_h - 3.0 * u,
                        );
                        iy += row_h;
                        if pos_r.y + pos_r.h >= insp_area.y && pos_r.y <= insp_area.y + insp_area.h
                        {
                            self.cv.fill_rect(
                                pos_r.x,
                                pos_r.y,
                                pos_r.w,
                                pos_r.h,
                                godot_field,
                                6.0 * u,
                            );
                            let pt = st.grad2d.points[pi];
                            self.ui.label(
                                &mut self.cv,
                                Rect::new(pos_r.x + 8.0 * u, pos_r.y, pos_r.w - 16.0 * u, pos_r.h),
                                &format!("Position    x: {:.2}   y: {:.2}", pt.x, pt.y),
                                11.0 * u,
                                Color::rgb(0xc8d0e0),
                                0,
                            );
                        }
                        // Color swatch (нажатие открывает HSV/RGB/Hex пикер для этой точки)
                        let col_r = Rect::new(
                            insp_area.x + 12.0 * u,
                            iy,
                            insp_area.w - 16.0 * u,
                            row_h - 3.0 * u,
                        );
                        iy += row_h;
                        if col_r.y + col_r.h >= insp_area.y && col_r.y <= insp_area.y + insp_area.h
                        {
                            self.cv.fill_rect(
                                col_r.x,
                                col_r.y,
                                col_r.w,
                                col_r.h,
                                godot_field,
                                6.0 * u,
                            );
                            self.ui.label(
                                &mut self.cv,
                                Rect::new(col_r.x + 8.0 * u, col_r.y, 70.0 * u, col_r.h),
                                "Color",
                                11.0 * u,
                                Color::rgb(0xc8d0e0),
                                0,
                            );
                            let bar = Rect::new(
                                col_r.x + 82.0 * u,
                                col_r.y + 4.0 * u,
                                col_r.w - 90.0 * u,
                                col_r.h - 8.0 * u,
                            );
                            self.cv.fill_rect(
                                bar.x,
                                bar.y,
                                bar.w,
                                bar.h,
                                st.grad2d.points[pi].color,
                                4.0 * u,
                            );
                            if inside && self.ui.clicked(col_r) {
                                pick_col_pt = Some(pi);
                            }
                        }
                        // Weight - / +
                        let wt_r = Rect::new(
                            insp_area.x + 12.0 * u,
                            iy,
                            insp_area.w - 16.0 * u,
                            row_h - 3.0 * u,
                        );
                        iy += row_h;
                        if wt_r.y + wt_r.h >= insp_area.y && wt_r.y <= insp_area.y + insp_area.h {
                            self.cv
                                .fill_rect(wt_r.x, wt_r.y, wt_r.w, wt_r.h, godot_field, 6.0 * u);
                            let wv = st.grad2d.points[pi].weight;
                            self.ui.label(
                                &mut self.cv,
                                Rect::new(wt_r.x + 8.0 * u, wt_r.y, 90.0 * u, wt_r.h),
                                &format!("Weight: {:.2}", wv),
                                11.0 * u,
                                Color::rgb(0xc8d0e0),
                                0,
                            );
                            let m_r = Rect::new(
                                wt_r.x + wt_r.w - 64.0 * u,
                                wt_r.y + 2.0 * u,
                                28.0 * u,
                                wt_r.h - 4.0 * u,
                            );
                            let p_r = Rect::new(
                                wt_r.x + wt_r.w - 32.0 * u,
                                wt_r.y + 2.0 * u,
                                28.0 * u,
                                wt_r.h - 4.0 * u,
                            );
                            self.cv
                                .fill_rect(m_r.x, m_r.y, m_r.w, m_r.h, godot_hdr, 5.0 * u);
                            self.ui
                                .label(&mut self.cv, m_r, "−", 12.5 * u, Color::WHITE, 1);
                            self.cv
                                .fill_rect(p_r.x, p_r.y, p_r.w, p_r.h, godot_hdr, 5.0 * u);
                            self.ui
                                .label(&mut self.cv, p_r, "+", 12.5 * u, Color::WHITE, 1);
                            if inside && self.ui.clicked(m_r) {
                                st.grad2d.points[pi].weight = (wv - 0.25).max(0.1);
                                changed = true;
                            } else if inside && self.ui.clicked(p_r) {
                                st.grad2d.points[pi].weight = (wv + 0.25).min(10.0);
                                changed = true;
                            }
                        }
                    }
                }

                if let Some(di) = del_pt {
                    st.grad2d.points.remove(di);
                    st.sel_pt2d = st.sel_pt2d.min(st.grad2d.points.len().saturating_sub(1));
                    changed = true;
                }
                if let Some(pi) = pick_col_pt {
                    st.sel_pt2d = pi;
                    st.set_color(st.grad2d.points[pi].color);
                    st.editing_pt2d_color = true;
                    self.cv.reset_clip();
                    self.godot_pick = Some(st);
                    return;
                }

                // `+ Add Element` (как на 246490.png)
                {
                    let add_r = Rect::new(
                        insp_area.x + 16.0 * u,
                        iy + 2.0 * u,
                        insp_area.w - 32.0 * u,
                        row_h - 4.0 * u,
                    );
                    iy += row_h + 2.0 * u;
                    if add_r.y + add_r.h >= insp_area.y && add_r.y <= insp_area.y + insp_area.h {
                        self.cv
                            .fill_rect(add_r.x, add_r.y, add_r.w, add_r.h, godot_hdr, 6.0 * u);
                        self.ui.label(
                            &mut self.cv,
                            add_r,
                            "+ Add Element",
                            11.5 * u,
                            Color::WHITE,
                            1,
                        );
                        if inside && self.ui.clicked(add_r) && st.grad2d.points.len() < 12 {
                            let idx = st.grad2d.points.len();
                            let palette =
                                [0xff4d6d, 0x4cc9f0, 0x80ed99, 0xffbe0b, 0xb5179e, 0x4895ef];
                            let col = Color::rgb(palette[idx % palette.len()]);
                            st.grad2d.points.push(GradPoint2D {
                                x: ((0.2 + 0.17 * idx as f32) % 0.85).max(0.1),
                                y: ((0.3 + 0.23 * idx as f32) % 0.85).max(0.1),
                                color: col,
                                weight: 1.0,
                            });
                            st.sel_pt2d = st.grad2d.points.len() - 1;
                            changed = true;
                        }
                    }
                }

                // Falloff Mode (Linear / Quadratic / Cubic / Inverse)
                {
                    let r = Rect::new(insp_area.x, iy, insp_area.w, row_h - 3.0 * u);
                    iy += row_h;
                    if r.y + r.h >= insp_area.y && r.y <= insp_area.y + insp_area.h {
                        self.cv.fill_rect(r.x, r.y, r.w, r.h, godot_field, 6.0 * u);
                        let mode_name = match st.grad2d.falloff_mode {
                            0 => "Linear",
                            1 => "Quadratic",
                            2 => "Cubic",
                            _ => "Inverse",
                        };
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + 8.0 * u, r.y, r.w * 0.5, r.h),
                            "Falloff Mode",
                            11.5 * u,
                            Color::rgb(0xb8c2d8),
                            0,
                        );
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + r.w * 0.5, r.y, r.w * 0.46, r.h),
                            &format!("{mode_name}  ▾"),
                            11.5 * u,
                            Color::WHITE,
                            2,
                        );
                        if inside && self.ui.clicked(r) {
                            st.grad2d.falloff_mode = (st.grad2d.falloff_mode + 1) % 4;
                            changed = true;
                        }
                    }
                }

                // Falloff Strength
                {
                    let r = Rect::new(insp_area.x, iy, insp_area.w, row_h - 3.0 * u);
                    iy += row_h;
                    if r.y + r.h >= insp_area.y && r.y <= insp_area.y + insp_area.h {
                        self.cv.fill_rect(r.x, r.y, r.w, r.h, godot_field, 6.0 * u);
                        let fs_v = st.grad2d.falloff_strength;
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + 8.0 * u, r.y, r.w * 0.52, r.h),
                            &format!("Falloff Strength: {:.2}", fs_v),
                            11.5 * u,
                            Color::rgb(0xb8c2d8),
                            0,
                        );
                        let m_r =
                            Rect::new(r.x + r.w - 64.0 * u, r.y + 2.0 * u, 28.0 * u, r.h - 4.0 * u);
                        let p_r =
                            Rect::new(r.x + r.w - 32.0 * u, r.y + 2.0 * u, 28.0 * u, r.h - 4.0 * u);
                        self.cv
                            .fill_rect(m_r.x, m_r.y, m_r.w, m_r.h, godot_hdr, 5.0 * u);
                        self.ui
                            .label(&mut self.cv, m_r, "−", 12.5 * u, Color::WHITE, 1);
                        self.cv
                            .fill_rect(p_r.x, p_r.y, p_r.w, p_r.h, godot_hdr, 5.0 * u);
                        self.ui
                            .label(&mut self.cv, p_r, "+", 12.5 * u, Color::WHITE, 1);
                        if inside && self.ui.clicked(m_r) {
                            st.grad2d.falloff_strength = (fs_v - 0.25).max(0.25);
                            changed = true;
                        } else if inside && self.ui.clicked(p_r) {
                            st.grad2d.falloff_strength = (fs_v + 0.25).min(5.0);
                            changed = true;
                        }
                    }
                }

                // Use Linear Mixing [✓ On / Off]
                {
                    let r = Rect::new(insp_area.x, iy, insp_area.w, row_h - 3.0 * u);
                    if r.y + r.h >= insp_area.y && r.y <= insp_area.y + insp_area.h {
                        self.cv.fill_rect(r.x, r.y, r.w, r.h, godot_field, 6.0 * u);
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + 8.0 * u, r.y, r.w * 0.6, r.h),
                            "Use Linear Mixing",
                            11.5 * u,
                            Color::rgb(0xb8c2d8),
                            0,
                        );
                        let chk_lbl = if st.grad2d.linear_mixing {
                            "☑ On"
                        } else {
                            "☐ Off"
                        };
                        self.ui.label(
                            &mut self.cv,
                            Rect::new(r.x + r.w * 0.6, r.y, r.w * 0.36, r.h),
                            chk_lbl,
                            11.5 * u,
                            if st.grad2d.linear_mixing {
                                godot_blue
                            } else {
                                Color::rgb(0x9aa6c0)
                            },
                            2,
                        );
                        if inside && self.ui.clicked(r) {
                            st.grad2d.linear_mixing = !st.grad2d.linear_mixing;
                            changed = true;
                        }
                    }
                }

                self.cv.reset_clip();
                if changed {
                    self.apply_godot_picker(&st, true);
                }
            }
            GodotMode::ColorOnly => {
                if self.draw_godot_hsv_block(&mut st, content) {
                    self.apply_godot_picker(&st, false);
                }
            }
        }

        self.godot_pick = Some(st);
    }

    /// Отрисовка блока пикера цвета Godot (SV квадрат + радуга Hue + предпросмотр + R/G/B/A слайдеры + HSV/Raw + #Hex)
    /// по референсу 246491.jpg. Возвращает `true`, если цвет изменился.
    fn draw_godot_hsv_block(&mut self, st: &mut GodotPickerState, area: Rect) -> bool {
        let u = self.ui.u;
        let mut changed = false;
        let godot_field = Color::rgb(0x1b202c);
        let godot_hdr = Color::rgb(0x323b4f);
        let godot_blue = Color::rgb(0x639bff);

        let hue_w = 24.0 * u;
        let gap = 8.0 * u;
        let sliders_h = 148.0 * u;
        let preview_h = 22.0 * u;
        let sv_h = (area.h - preview_h - sliders_h - 14.0 * u).clamp(96.0 * u, 210.0 * u);
        let sv_w = (area.w - hue_w - gap).max(80.0 * u);
        let sv_r = Rect::new(area.x, area.y, sv_w, sv_h);
        let hue_r = Rect::new(sv_r.x + sv_w + gap, area.y, hue_w, sv_h);

        // Взаимодействие с SV-квадратом
        if self.ui.p.pressed && sv_r.contains(self.ui.p.x, self.ui.p.y) {
            st.drag_part = 1;
        }
        if st.drag_part == 1 && self.ui.p.down {
            st.sat = ((self.ui.p.x - sv_r.x) / sv_r.w.max(1.0)).clamp(0.0, 1.0);
            st.val = (1.0 - (self.ui.p.y - sv_r.y) / sv_r.h.max(1.0)).clamp(0.0, 1.0);
            changed = true;
        }

        // Взаимодействие с вертикальной радугой Hue
        if self.ui.p.pressed && hue_r.contains(self.ui.p.x, self.ui.p.y) {
            st.drag_part = 2;
        }
        if st.drag_part == 2 && self.ui.p.down {
            st.hue = (((self.ui.p.y - hue_r.y) / hue_r.h.max(1.0)).clamp(0.0, 1.0)) * 360.0;
            changed = true;
        }

        // Отрисовка SV-квадрата сеткой 24x24 для плавного градиента при 60-120 FPS
        let nx = 24usize;
        let ny = 24usize;
        let cw = sv_r.w / nx as f32;
        let ch = sv_r.h / ny as f32;
        for iy in 0..ny {
            let v = 1.0 - (iy as f32 + 0.5) / ny as f32;
            for ix in 0..nx {
                let s = (ix as f32 + 0.5) / nx as f32;
                let (r, g, b) = hsv_to_rgb(st.hue, s, v);
                self.cv.fill_rect(
                    sv_r.x + ix as f32 * cw,
                    sv_r.y + iy as f32 * ch,
                    cw + 0.6,
                    ch + 0.6,
                    Color { r, g, b, a: 255 },
                    0.0,
                );
            }
        }
        self.cv.stroke_rect(
            sv_r.x,
            sv_r.y,
            sv_r.w,
            sv_r.h,
            u,
            Color::rgb(0x4a556e),
            2.0 * u,
        );

        // Голубое перекрестие в SV-квадрате как на 246491.jpg!
        let cx = sv_r.x + st.sat * sv_r.w;
        let cy = sv_r.y + (1.0 - st.val) * sv_r.h;
        let cross_col = Color::rgb(0x4ef2ff);
        self.cv
            .fill_rect(sv_r.x, cy - 0.75 * u, sv_r.w, 1.5 * u, cross_col, 0.0);
        self.cv
            .fill_rect(cx - 0.75 * u, sv_r.y, 1.5 * u, sv_r.h, cross_col, 0.0);

        // Вертикальная радуга Hue
        let h_steps = 36usize;
        let hh = hue_r.h / h_steps as f32;
        for ih in 0..h_steps {
            let h_deg = (ih as f32 + 0.5) / h_steps as f32 * 360.0;
            let (r, g, b) = hsv_to_rgb(h_deg, 1.0, 1.0);
            self.cv.fill_rect(
                hue_r.x,
                hue_r.y + ih as f32 * hh,
                hue_r.w,
                hh + 0.6,
                Color { r, g, b, a: 255 },
                0.0,
            );
        }
        self.cv.stroke_rect(
            hue_r.x,
            hue_r.y,
            hue_r.w,
            hue_r.h,
            u,
            Color::rgb(0x4a556e),
            2.0 * u,
        );
        let hy = hue_r.y + (st.hue / 360.0).clamp(0.0, 1.0) * hue_r.h;
        self.cv.fill_rect(
            hue_r.x - 2.0 * u,
            hy - 1.5 * u,
            hue_r.w + 4.0 * u,
            3.0 * u,
            Color::WHITE,
            1.0 * u,
        );

        // Полоса предпросмотра текущего цвета под SV-квадратом
        let cur_col = st.current_color();
        let prev_y = sv_r.y + sv_r.h + 6.0 * u;
        let prev_r = Rect::new(sv_r.x, prev_y, sv_r.w, preview_h);
        // Шахматный фон для альфа-канала
        self.cv.fill_rect(
            prev_r.x,
            prev_r.y,
            prev_r.w,
            prev_r.h,
            Color::rgb(0x3a404f),
            3.0 * u,
        );
        self.cv
            .fill_rect(prev_r.x, prev_r.y, prev_r.w, prev_r.h, cur_col, 3.0 * u);

        // Кнопка быстрого сброса / белого цвета справа под Hue
        let white_r = Rect::new(hue_r.x, prev_y, hue_r.w, preview_h);
        self.cv.fill_rect(
            white_r.x,
            white_r.y,
            white_r.w,
            white_r.h,
            godot_field,
            4.0 * u,
        );
        self.ui
            .label(&mut self.cv, white_r, "●", 12.0 * u, cur_col, 1);
        if self.ui.clicked(white_r) {
            st.set_color(Color::WHITE);
            changed = true;
        }

        // 4 слайдера: R / G / B / A (или H / S / V / A в режиме HSV) + числовые поля как на 246491.jpg
        let mut sy = prev_y + preview_h + 6.0 * u;
        let s_row_h = 27.0 * u;
        let (r0, g0, b0) = (cur_col.r, cur_col.g, cur_col.b);
        let labels = if st.hsv_mode {
            ["H", "S", "V", "A"]
        } else {
            ["R", "G", "B", "A"]
        };
        let norms = if st.hsv_mode {
            [st.hue / 360.0, st.sat, st.val, st.alpha as f32 / 255.0]
        } else {
            [
                r0 as f32 / 255.0,
                g0 as f32 / 255.0,
                b0 as f32 / 255.0,
                st.alpha as f32 / 255.0,
            ]
        };

        for ch_i in 0..4 {
            let row_r = Rect::new(area.x, sy, area.w, s_row_h - 3.0 * u);
            sy += s_row_h;
            self.ui.label(
                &mut self.cv,
                Rect::new(row_r.x, row_r.y, 18.0 * u, row_r.h),
                labels[ch_i],
                12.0 * u,
                Color::rgb(0xc8d0e0),
                0,
            );

            let num_w = 56.0 * u;
            let track_x = row_r.x + 22.0 * u;
            let track_w = (row_r.w - 22.0 * u - num_w - 8.0 * u).max(50.0 * u);
            let track_r = Rect::new(track_x, row_r.y, track_w, row_r.h);

            if self.ui.p.pressed && track_r.contains(self.ui.p.x, self.ui.p.y) {
                st.drag_part = 3 + ch_i as u8;
            }
            if st.drag_part == 3 + ch_i as u8 && self.ui.p.down {
                let t = ((self.ui.p.x - track_r.x) / track_r.w.max(1.0)).clamp(0.0, 1.0);
                if st.hsv_mode {
                    match ch_i {
                        0 => st.hue = t * 360.0,
                        1 => st.sat = t,
                        2 => st.val = t,
                        _ => st.alpha = (t * 255.0).round() as u8,
                    }
                } else {
                    let mut rgb = [r0, g0, b0];
                    if ch_i < 3 {
                        rgb[ch_i] = (t * 255.0).round() as u8;
                        st.set_color(Color {
                            r: rgb[0],
                            g: rgb[1],
                            b: rgb[2],
                            a: st.alpha,
                        });
                    } else {
                        st.alpha = (t * 255.0).round() as u8;
                    }
                }
                changed = true;
            }

            // Полоса трека + круглый бегунок с белой обводкой (как на 246491.jpg)
            let cy_tr = track_r.cy();
            self.cv.fill_rect(
                track_r.x,
                cy_tr - 2.0 * u,
                track_r.w,
                4.0 * u,
                Color::rgb(0x141822),
                2.0 * u,
            );
            let fill_col = match (st.hsv_mode, ch_i) {
                (false, 0) => Color::rgb(0xe85a5a),
                (false, 1) => Color::rgb(0x52c48a),
                (false, 2) => Color::rgb(0x639bff),
                _ => Color::rgb(0xa8b4cc),
            };
            self.cv.fill_rect(
                track_r.x,
                cy_tr - 2.0 * u,
                track_r.w * norms[ch_i],
                4.0 * u,
                fill_col,
                2.0 * u,
            );
            let kx = track_r.x + norms[ch_i] * track_r.w;
            self.cv
                .fill_ellipse(kx, cy_tr, 6.0 * u, 6.0 * u, Color::WHITE);
            self.cv
                .fill_ellipse(kx, cy_tr, 3.0 * u, 3.0 * u, Color::rgb(0x262c3b));

            // Числовой бокс справа как на 246491.jpg
            let nb_r = Rect::new(
                row_r.x + row_r.w - num_w,
                row_r.y + 1.0 * u,
                num_w,
                row_r.h - 2.0 * u,
            );
            self.cv
                .fill_rect(nb_r.x, nb_r.y, nb_r.w, nb_r.h, godot_field, 4.0 * u);
            let val_txt = if st.raw_mode {
                format!("{:.2}", norms[ch_i])
            } else if st.hsv_mode {
                match ch_i {
                    0 => format!("{}", st.hue.round() as i32),
                    1 => format!("{}", (st.sat * 100.0).round() as i32),
                    2 => format!("{}", (st.val * 100.0).round() as i32),
                    _ => format!("{}", st.alpha),
                }
            } else {
                match ch_i {
                    0 => format!("{}", cur_col.r),
                    1 => format!("{}", cur_col.g),
                    2 => format!("{}", cur_col.b),
                    _ => format!("{}", st.alpha),
                }
            };
            self.ui.label(
                &mut self.cv,
                nb_r.inset(4.0 * u),
                &val_txt,
                11.5 * u,
                Color::WHITE,
                0,
            );
        }

        // Нижняя панель как на 246491.jpg: `HSV [toggle]   Raw [toggle]   # [db0f0f]`
        let bot_r = Rect::new(area.x, sy + 2.0 * u, area.w, 28.0 * u);
        let hsv_r = Rect::new(bot_r.x, bot_r.y, 76.0 * u, bot_r.h);
        let raw_r = Rect::new(bot_r.x + 82.0 * u, bot_r.y, 76.0 * u, bot_r.h);
        let hex_r = Rect::new(
            bot_r.x + 166.0 * u,
            bot_r.y,
            (bot_r.w - 166.0 * u).max(74.0 * u),
            bot_r.h,
        );

        self.cv.fill_rect(
            hsv_r.x,
            hsv_r.y,
            hsv_r.w,
            hsv_r.h,
            if st.hsv_mode { ACC_FILL } else { godot_hdr },
            6.0 * u,
        );
        self.ui.label(
            &mut self.cv,
            hsv_r,
            if st.hsv_mode { "HSV ●" } else { "HSV ○" },
            11.0 * u,
            Color::WHITE,
            1,
        );
        if self.ui.clicked(hsv_r) {
            st.hsv_mode = !st.hsv_mode;
        }

        self.cv.fill_rect(
            raw_r.x,
            raw_r.y,
            raw_r.w,
            raw_r.h,
            if st.raw_mode { ACC_FILL } else { godot_hdr },
            6.0 * u,
        );
        self.ui.label(
            &mut self.cv,
            raw_r,
            if st.raw_mode { "Raw ●" } else { "Raw ○" },
            11.0 * u,
            Color::WHITE,
            1,
        );
        if self.ui.clicked(raw_r) {
            st.raw_mode = !st.raw_mode;
        }

        self.cv
            .fill_rect(hex_r.x, hex_r.y, hex_r.w, hex_r.h, godot_field, 6.0 * u);
        let hex_str = cur_col.hex();
        self.ui.label(
            &mut self.cv,
            hex_r.inset(4.0 * u),
            &format!("# {}", hex_str.trim_start_matches('#')),
            11.5 * u,
            godot_blue,
            1,
        );
        if self.ui.clicked(hex_r) {
            self.ask(
                "godot_hex",
                "Цвет в формате HEX (#RRGGBB или #RRGGBBAA)",
                &hex_str,
                false,
            );
        }

        changed
    }
}
