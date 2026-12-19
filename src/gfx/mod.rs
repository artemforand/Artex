pub mod canvas;
pub mod font;
pub mod image;
pub mod png;
pub mod rich;
pub use canvas::Canvas;
pub use font::Font;
pub use image::Img;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::types::Color;

    fn font() -> Font {
        Font::load(include_bytes!("../../assets/fonts/font.ttf").to_vec())
    }

    #[test]
    fn font_loads_and_covers_cyrillic() {
        let mut f = font();
        assert!(f.ok());
        for c in "AЖйёЁщ✕→▸•".chars() {
            let g = f.glyph(c, 24).clone();
            assert!(g.w > 0 && g.h > 0, "нет глифа {c}");
            assert!(g.adv > 0.0);
        }
        // пробел — без контуров, но с шириной
        assert!(f.glyph(' ', 24).adv > 0.0);
        // «й» — составной глиф: должен быть выше и шире «и»
        let i = f.glyph('и', 40).clone();
        let j = f.glyph('й', 40).clone();
        assert!(j.h > i.h);
    }

    #[test]
    fn render_text_png() {
        let mut cv = Canvas::new(font());
        cv.resize(420, 120);
        cv.clear(Color::rgb(0x14151a));
        cv.text("Привет, мир! Счёт: 42", 10.0, 30.0, 26.0, Color::WHITE, 0);
        cv.text(
            "score += 1   {score}",
            10.0,
            80.0,
            22.0,
            Color::rgb(0xe5c07b),
            0,
        );
        let lit = cv.px.iter().filter(|&&p| p != cv.px[0]).count();
        assert!(lit > 800, "текст не нарисован: {lit}");
        cv.save_png("/tmp/pn_text.png").unwrap();
    }
}
