use pocketnodes::app::{draw_node, Geo, FONT};
use pocketnodes::core::types::{Color, Rect};
use pocketnodes::gfx::image::ImageCache;
use pocketnodes::gfx::{Canvas, Font};
use pocketnodes::scene::*;

fn count(cv: &Canvas, f: impl Fn(u32) -> bool) -> usize {
    cv.px.iter().filter(|&&p| f(p)).count()
}

#[test]
fn colored_pieces_are_drawn() {
    let mut cv = Canvas::new(Font::load(FONT.to_vec()));
    cv.resize(360, 200);
    let mut node = Node {
        bg: Color::rgb(0x000000),
        ..Node::default()
    };
    node.elems.push(Element {
        id: "t".into(),
        ty: ElemType::Text,
        x: 10.0,
        y: 20.0,
        w: 340.0,
        h: 60.0,
        font_size: 28.0,
        color: Color::rgb(0xffffff),
        text: "Счёт: 42 <цвет=#ff0000>красный</цвет> ok".into(),
        text_rules: "число цвет=#00ff00 размер=1.4".into(),
        ..Default::default()
    });
    let g = Geo {
        w: 360.0,
        h: 200.0,
        view: Rect::new(0.0, 0.0, 360.0, 200.0),
        vw: 360.0,
        vh: 200.0,
        s: 1.0,
        sx: 1.0,
        sy: 1.0,
        ..Default::default()
    };
    let mut images = ImageCache::default();
    let mut fonts = std::collections::HashMap::new();
    let empty = std::collections::HashMap::new();
    draw_node(
        &mut cv,
        &mut images,
        &mut fonts,
        "/tmp",
        "res/images",
        &node,
        0.0,
        0.0,
        &g,
        (0.0, 0.0, 1.0),
        &empty,
        &[],
        &|_| 1.0,
        &|s: &str| s.to_string(),
        false,
    );
    cv.save_png("/tmp/pn_rich.png").unwrap();
    let red = count(&cv, |p| {
        p & 255 > 150 && (p >> 8) & 255 < 80 && (p >> 16) & 255 < 80
    });
    let green = count(&cv, |p| {
        (p >> 8) & 255 > 150 && p & 255 < 80 && (p >> 16) & 255 < 80
    });
    let white = count(&cv, |p| {
        (p >> 16) & 255 > 200 && (p >> 8) & 255 > 200 && p & 255 > 200
    });
    assert!(red > 30, "красного нет: {red}");
    assert!(green > 30, "зелёных цифр нет: {green}");
    assert!(white > 30, "обычного текста нет: {white}");
    cv.save_png("/tmp/pn_rich.png").unwrap();
}
