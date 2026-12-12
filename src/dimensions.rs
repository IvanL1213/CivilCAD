//! Aligned dimensions reference wall endpoints or fixed grid points.
//! Values are derived from current geometry and never stored as display text.
use crate::model::{Level, Project, Wall, XY};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    Fixed(XY),
    Endpoint { wall: u64, end: bool },
}
impl Anchor {
    pub fn at(walls: &[Wall], point: XY) -> Self {
        walls
            .iter()
            .find(|w| w.a == point || w.b == point)
            .map_or(Self::Fixed(point), |w| Self::Endpoint {
                wall: w.id,
                end: w.b == point,
            })
    }
    pub fn resolve(self, walls: &[Wall]) -> Option<XY> {
        match self {
            Self::Fixed(p) => p.iter().all(|v| v.unsigned_abs() <= 100000).then_some(p),
            Self::Endpoint { wall, end } => walls
                .iter()
                .find(|w| w.id == wall)
                .map(|w| if end { w.b } else { w.a }),
        }
    }
    pub fn host(self) -> Option<u64> {
        match self {
            Self::Fixed(_) => None,
            Self::Endpoint { wall, .. } => Some(wall),
        }
    }
    fn label(self) -> String {
        match self {
            Self::Fixed(_) => "Grid".into(),
            Self::Endpoint { wall, end } => {
                format!("Wall {wall} {}", if end { "end" } else { "start" })
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub id: u64,
    pub anchors: [Anchor; 2],
    /// Signed perpendicular offset in 100 mm grid units.
    pub offset: i32,
}
impl Dimension {
    pub fn wall_index(&self, walls: &[Wall]) -> Option<usize> {
        let id = self.anchors[0].host()?;
        if self.anchors[1].host() != Some(id) {
            return None;
        }
        walls.iter().position(|w| w.id == id)
    }

    pub fn wall(w: &Wall) -> Self {
        Self {
            id: 0,
            anchors: [false, true].map(|end| Anchor::Endpoint { wall: w.id, end }),
            offset: 10,
        }
    }
    pub fn between(walls: &[Wall], a: XY, b: XY) -> Option<Self> {
        if a == b {
            return None;
        }
        // A corner may belong to two walls. Prefer the shared host if present.
        let anchors = if let Some(w) = walls
            .iter()
            .find(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
        {
            [a, b].map(|p| Anchor::Endpoint {
                wall: w.id,
                end: p == w.b,
            })
        } else {
            [a, b].map(|p| Anchor::at(walls, p))
        };
        Some(Self {
            id: 0,
            anchors,
            offset: 0,
        })
    }
    pub fn points(&self, walls: &[Wall]) -> Option<[XY; 2]> {
        Some([
            self.anchors[0].resolve(walls)?,
            self.anchors[1].resolve(walls)?,
        ])
    }
    pub fn length(&self, walls: &[Wall]) -> Option<f64> {
        let [a, b] = self.points(walls)?;
        Some(f64::from(b[0] - a[0]).hypot(f64::from(b[1] - a[1])) / 10.)
    }
    pub fn placed(mut self, walls: &[Wall], cursor: XY) -> Self {
        if let Some([a, b]) = self.points(walls) {
            let x = f64::from(b[0] - a[0]);
            let y = f64::from(b[1] - a[1]);
            let len = x.hypot(y);
            if len > 0. {
                self.offset = ((x * f64::from(cursor[1] - a[1]) - y * f64::from(cursor[0] - a[0]))
                    / len)
                    .round() as i32;
            }
        }
        self
    }
}

impl Level {
    pub fn delete_wall(&mut self, index: usize) {
        let id = self.walls.remove(index).id;
        self.dimensions
            .retain(|d| !d.anchors.iter().any(|a| a.host() == Some(id)));
    }
}
pub fn schedule(project: &Project) -> String {
    let mut text = String::from(
        "Level,DimensionID,From,To,StartX_m,StartY_m,EndX_m,EndY_m,Length_m,Offset_m\n",
    );
    for (i, l, suffix) in project.schedule_levels(&mut text) {
        for dim in &l.dimensions {
            if let Some([a, b]) = dim.points(&l.walls) {
                writeln!(
                    text,
                    "{},{},{},{},{:.1},{:.1},{:.1},{:.1},{:.3},{:.1}{suffix}",
                    i + 1,
                    dim.id,
                    dim.anchors[0].label(),
                    dim.anchors[1].label(),
                    a[0] as f64 / 10.,
                    a[1] as f64 / 10.,
                    b[0] as f64 / 10.,
                    b[1] as f64 / 10.,
                    dim.length(&l.walls).unwrap(),
                    dim.offset as f64 / 10.
                )
                .unwrap();
            }
        }
    }
    text
}

use gpui_kit::{
    App, Bounds, PathBuilder, Pixels, Point, TextAlign, TextRun, Window, fill, point, px, rgb, size,
};
pub fn paint(
    window: &mut Window,
    cx: &mut App,
    ends: [Point<Pixels>; 2],
    offset: Pixels,
    length: f64,
    live: bool,
) {
    let [a, b] = ends;
    let dx = f32::from(b.x - a.x);
    let dy = f32::from(b.y - a.y);
    let span = dx.hypot(dy);
    if span < 1. {
        return;
    }
    let normal = point(px(dy / span), px(-dx / span));
    let shift = normal * f32::from(offset);
    let u = a + shift;
    let v = b + shift;
    let color = rgb(if live { 0x54ebc7 } else { 0xeabb76 });
    let tick = (normal + point(px(dx / span), px(dy / span))) * 3.;
    let mut lines = PathBuilder::stroke(px(1.25));
    for (start, end) in [
        (a, u),
        (b, v),
        (u, v),
        (u - tick, u + tick),
        (v - tick, v + tick),
    ] {
        if start != end {
            lines.move_to(start);
            lines.line_to(end);
        }
    }
    if let Ok(path) = lines.build() {
        window.paint_path(path, color);
    }
    let text = format!("{length:.3} m");
    let run = TextRun {
        len: text.len(),
        font: Default::default(),
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let label = window
        .text_system()
        .shape_line(text.into(), px(12.), &[run], None);
    let mut center = (u + v) * 0.5;
    if span < f32::from(label.width) + 18. {
        center += normal * 16.;
    }
    let origin = center - point(label.width * 0.5, px(9.));
    window.paint_quad(fill(
        Bounds {
            origin: origin - point(px(4.), px(0.)),
            size: size(label.width + px(8.), px(18.)),
        },
        rgb(0x14181e),
    ));
    let _ = label.paint(origin, px(18.), TextAlign::Left, None, window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Editor, Plan};

    #[test]
    fn shared_corner_tracks_the_measured_wall() {
        let mut e = Editor::default();
        e.edit(|p| {
            p.project
                .append_wall(0, Wall::between([0, 0], [0, 30]).unwrap());
            p.project
                .append_wall(0, Wall::between([0, 0], [40, 0]).unwrap());
            let walls = &p.project.levels[0].walls;
            let dim = Dimension::between(walls, [40, 0], [0, 0])
                .unwrap()
                .placed(walls, [20, 15]);
            assert_eq!(dim.offset, -15);
            assert_eq!(dim.anchors.map(Anchor::host), [Some(2), Some(2)]);
            p.project.add_dimension(0, dim);
        });
        e.edit(|p| {
            let l = &mut p.project.levels[0];
            l.walls[1] = l.walls[1]
                .relocated([10, 20])
                .unwrap()
                .resized([40, 60])
                .unwrap();
        });
        let l = &e.plan.project.levels[0];
        assert_eq!(l.dimensions[0].points(&l.walls), Some([[40, 60], [10, 20]]));
        assert_eq!(l.dimensions[0].length(&l.walls), Some(5.));
        e.edit(|p| p.project.levels[0].delete_wall(1));
        assert!(e.plan.project.levels[0].dimensions.is_empty());
        e.history(false);
        assert_eq!(e.plan.project.levels[0].dimensions.len(), 1);
        e.history(false);
        assert!(schedule(&e.plan.project).contains(",4.000,-1.5"));
        e.history(true);
        assert!(schedule(&e.plan.project).contains(",5.000,-1.5"));
    }

    #[test]
    fn fixed_and_mixed_references_copy_to_new_level() {
        let mut p = Plan::default();
        p.project
            .append_wall(0, Wall::between([0, 0], [20, 0]).unwrap());
        for [a, b] in [[[0, 0], [0, 30]], [[10, 10], [40, 50]]] {
            let d = Dimension::between(&p.project.levels[0].walls, a, b).unwrap();
            p.project.add_dimension(0, d);
        }
        p.add_level(true);
        let floor = &p.project.levels[1];
        assert_eq!(
            floor.dimensions[0].anchors[0].host(),
            Some(floor.walls[0].id)
        );
        assert_eq!(floor.dimensions[0].anchors[1], Anchor::Fixed([0, 30]));
        assert_ne!(floor.dimensions[0].id, p.project.levels[0].dimensions[0].id);
        p.project.levels[1].delete_wall(0);
        assert_eq!(p.project.levels[1].dimensions.len(), 1);
        assert!(!p.project.can_remove(1));
        assert_eq!(p.project.levels[0].dimensions.len(), 2);
    }
    #[test]
    fn saved_dimensions_and_invalid_references() {
        let mut p = Project::load(std::path::Path::new("examples/dimensions.json")).unwrap();
        assert_eq!(schedule(&p).lines().count(), 4);
        assert!(schedule(&p).contains("6.280,2.1"));
        let path = std::env::temp_dir().join(format!("dimension-test-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), p);
        p.levels[0].dimensions[0].anchors[0] = Anchor::Endpoint {
            wall: 999,
            end: true,
        };
        p.save(&path).unwrap();
        assert!(Project::load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
