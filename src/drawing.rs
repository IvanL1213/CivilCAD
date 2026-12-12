//! CAD coordinates are local to the Rune canvas, in logical points.
pub use glam::{Vec2 as Point, vec2 as point};
use rune::{Color, El, LineCap, Shape, TextStyle, canvas, shape::Path, text};
pub fn rgb(value: u32) -> Color {
    Color::srgb(value)
}
#[derive(Default, Copy, Clone, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}
pub fn size(width: f32, height: f32) -> Size {
    Size { width, height }
}
#[derive(Default, Copy, Clone, PartialEq)]
pub struct Bounds {
    pub origin: Point,
    pub size: Size,
}
impl Bounds {
    pub fn center(self) -> Point {
        self.origin + point(self.size.width, self.size.height) * 0.5
    }
    pub fn left(self) -> f32 {
        self.origin.x
    }
    pub fn top(self) -> f32 {
        self.origin.y
    }
    pub fn right(self) -> f32 {
        self.left() + self.size.width
    }
    pub fn bottom(self) -> f32 {
        self.top() + self.size.height
    }
    pub fn contains(self, p: &Point) -> bool {
        (self.left()..self.right()).contains(&p.x) && (self.top()..self.bottom()).contains(&p.y)
    }
}
#[derive(Default)]
pub struct Drawing {
    shape: Shape,
    labels: Vec<El>,
}
impl Drawing {
    pub fn label_width(value: &str, font: f32) -> f32 {
        rune::text::measure(value, &[], TextStyle::new(font, 500.), None).0
    }
    pub fn rect(&mut self, b: Bounds, c: Color) {
        self.shape = std::mem::take(&mut self.shape)
            .rect([b.left(), b.top(), b.size.width, b.size.height], c);
    }
    pub fn path(&mut self, path: Path, width: Option<f32>, color: Color) {
        let shape = std::mem::take(&mut self.shape);
        self.shape = match width {
            Some(w) => shape.stroke_path(&path, w, LineCap::Butt, color),
            None => shape.fill_path(&path, color),
        };
    }
    pub fn label(&mut self, value: String, at: Point, font: f32, color: Color) {
        self.labels.push(
            text(value)
                .font(TextStyle::new(font, 500.))
                .color(color)
                .absolute(at.x, at.y),
        );
    }
    pub fn element(self) -> El {
        self.labels.into_iter().fold(
            canvas(self.shape).w_full().h_full().clip_rounded(0.),
            El::child,
        )
    }
}
