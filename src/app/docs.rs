//! Вкладка «Lua»: встроенная документация.
use super::App;
use crate::core::types::{Color, Rect};

use super::ui::{ACC_FILL, THEME};

/// (раздел, [(заголовок, код)])
type Section = (&'static str, &'static [(&'static str, &'static str)]);
const DOCS: [Section; 4] = [
    ("Основы", &[
        ("Старт и каждый кадр", "function _ready()\n  print(\"старт\")\nend\nfunction _process(dt)\n  self.x += 60 * dt\nend"),
        ("Нажатие", "function onTap()\n  self.text = \"нажато\"\nend"),
        ("Фазы касания", "function onBegan(e) end\nfunction onMoved(e) end\nfunction onEnded(e) end"),
        ("Операторы", "+= -= *= /= //= %=\n**  степень\n!=  не равно\ns += \"x\""),
    ]),
    ("Элементы", &[
        ("Найти элемент", "local b = ready(\"res/nodes/node1/button1\")\nif exists(\"res/nodes/node1/button1\") then\n  b.text = \"ок\"\nend"),
        ("Создать и удалить", "local e = clone(self, 10, 20)\ndestroy(e)\nspawn(tpl, x, y)\ncreate(kind, x, y, w, h)"),
        ("Переход между нодами", "go(\"res://nodes/node2\", \"left\")\n-- путь = имя ноды или имя её файла .tsene\n-- left right up down fade"),
        ("Любой параметр инспектора", "self.x = 10  self.alpha = 0.5\nself.go = \"res://nodes/shop\"\nself.editor_visible = false\nself.script = \"res/scripts/a.lua\"\nself.node.bg = \"#112233\""),
        ("Консоль", "print(\"значение\", x)\n-- print и ошибки идут в «Консоль»\n-- (кнопка сверху), а не на экран игры"),
    ]),
    ("Время", &[
        ("Таймеры", "after(2, function() print(\"2 с\") end)\nevery(1, function() print(\"тик\") end)\nwait(0.5)"),
        ("Анимация", "tween(self, \"x\", 300, 0.5)\n-- (элемент, свойство, цель,\n--  секунды, ease, onComplete)"),
        ("Слежение за значением", "watch(\"coins\", fn)\nunwatch(\"coins\", fn)"),
    ]),
    ("Разное", &[
        ("Плагины", "-- plugins/test/main.lua\nfunction start() print(\"ok\") end\n\n-- в скрипте\ntest = res:/plugins/test\ntest.start()"),
        ("Звук", "play_sound(path)\nplay_music(path, 0.8)\nmusic_volume(0.5)\nstop_music()"),
        ("Математика", "clamp(v, mn, mx)\nlerp(a, b, t)\napproach(cur, target, step)\nrand(a, b)  irand(a, b)\nchance(p)  choose(...)\ndistance(a, b)  angle(a, b)"),
        ("Частицы", "particles(x, y, col, count)\nparticles_preset(x, y, style, col)"),
        ("Интернет (HTTP)", "http.get(url, function(resp, status, err)\n  print(status, resp)\nend)\nhttp.post(url, json_body, cb)\nopen_url(\"https://example.com\")"),
    ]),
];

impl App {
    pub(super) fn draw_docs(&mut self) {
        let (g, u) = (self.g, self.ui.u);
        self.cv.fill_rect(0.0, 0.0, g.w, g.h, THEME.bg, 0.0);
        // колонка ограничена по ширине, чтобы на планшете строки не растягивались
        let cw = g.w.min(640.0 * u);
        let x = (g.w - cw) * 0.5;
        let body = Rect::new(0.0, 92.0 * u, g.w, g.h - 92.0 * u);
        let cards = DOCS[self.docs_tab].1;
        let line = 17.0 * u;
        let height = |code: &str| 42.0 * u + code.lines().count() as f32 * line;
        let total: f32 = cards.iter().map(|c| height(c.1) + 8.0 * u).sum::<f32>() + 16.0 * u;
        self.ui.scroll(body, &mut self.scroll_docs, total);
        self.cv.set_clip(body.x, body.y, body.w, body.h);
        let mut y = body.y + 8.0 * u - self.scroll_docs;
        for (title, code) in cards {
            let h = height(code);
            self.cv
                .fill_rect(x + 8.0 * u, y, cw - 16.0 * u, h, THEME.panel, 12.0 * u);
            let inner = cw - 40.0 * u;
            self.ui.label(
                &mut self.cv,
                Rect::new(x + 20.0 * u, y + 6.0 * u, inner, 22.0 * u),
                title,
                14.0 * u,
                THEME.acc,
                0,
            );
            for (i, l) in code.lines().enumerate() {
                let color = if l.trim_start().starts_with("--") {
                    THEME.dim
                } else {
                    Color::rgb(0xe6e0e9)
                };
                self.ui.label(
                    &mut self.cv,
                    Rect::new(x + 20.0 * u, y + 34.0 * u + i as f32 * line, inner, line),
                    l,
                    12.0 * u,
                    color,
                    0,
                );
            }
            y += h + 8.0 * u;
        }
        self.cv.reset_clip();

        self.cv.fill_rect(0.0, 0.0, g.w, body.y, THEME.panel, 0.0);
        if self.ui.button(
            &mut self.cv,
            Rect::new(x + 6.0 * u, 8.0 * u, 80.0 * u, 36.0 * u),
            "Назад",
            0,
            true,
            13.0 * u,
        ) {
            self.docs_open = false;
        }
        self.ui.label(
            &mut self.cv,
            Rect::new(x + 98.0 * u, 8.0 * u, cw - 208.0 * u, 36.0 * u),
            "Документация Lua",
            16.0 * u,
            THEME.text,
            0,
        );
        if self.ui.button(
            &mut self.cv,
            Rect::new(x + cw - 104.0 * u, 8.0 * u, 98.0 * u, 36.0 * u),
            "Блоки ?",
            1,
            true,
            13.0 * u,
        ) {
            self.docs_open = false;
            self.blocks_open = true;
            self.bp_docs_open = true;
            self.scroll_bp_docs = 0.0;
        }
        let tw = cw / DOCS.len() as f32;
        for (i, (name, _)) in DOCS.iter().enumerate() {
            let r = Rect::new(
                x + i as f32 * tw + 3.0 * u,
                52.0 * u,
                tw - 6.0 * u,
                32.0 * u,
            );
            if i == self.docs_tab {
                self.cv.fill_rect(r.x, r.y, r.w, r.h, ACC_FILL, r.h / 2.0);
            }
            self.ui.label(
                &mut self.cv,
                r.inset(4.0 * u),
                name,
                12.0 * u,
                THEME.text,
                1,
            );
            if self.ui.clicked(r) {
                self.docs_tab = i;
                self.scroll_docs = 0.0;
            }
        }
    }
}
