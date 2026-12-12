//! Orthographic elevations. Depth increases toward the observer. Vertical
//! faces project to rectangles whose depth varies linearly across the page.
use crate::model::{Opening, Project};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    North,
    East,
    South,
    West,
}
pub const DIRECTIONS: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];
impl Direction {
    pub fn name(self) -> &'static str {
        match self {
            Self::North => "North",
            Self::East => "East",
            Self::South => "South",
            Self::West => "West",
        }
    }
    fn project(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self {
            Self::South => [x, -y],
            Self::North => [-x, y],
            Self::East => [y, x],
            Self::West => [-y, -x],
        }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Material {
    Wall,
    Return,
    Window,
    Door,
    Slab,
}
#[derive(Clone, Copy, Debug)]
pub struct Panel {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub material: Material,
    pub level: usize,
}
#[derive(Clone, Copy)]
struct Face {
    rect: Panel,
    near_left: f32,
    near_right: f32,
}
impl Face {
    fn depth(&self, x: f32) -> f32 {
        self.near_left
            + (x - self.rect.left) / (self.rect.right - self.rect.left)
                * (self.near_right - self.near_left)
    }
}
fn faces(project: &Project, direction: Direction) -> Vec<Face> {
    let mut faces = vec![];
    for (level, floor) in project.levels.iter().enumerate() {
        let z = floor.metres();
        let mut face = |a, b, bottom: f32, top: f32, material| {
            let [left, near_left] = direction.project(a);
            let [right, near_right] = direction.project(b);
            // Footprints wind counterclockwise. Skip the rear and edge-on faces.
            if right > left {
                faces.push(Face {
                    rect: Panel {
                        left,
                        right,
                        bottom: z + bottom,
                        top: z + top,
                        material,
                        level,
                    },
                    near_left,
                    near_right,
                });
            }
        };
        for w in &floor.walls {
            for [a, b, base, top] in w.sections() {
                let p = w.footprint(a, b);
                for i in 0..4 {
                    face(
                        p[i],
                        p[(i + 1) % 4],
                        base,
                        top,
                        if i % 2 == 0 {
                            Material::Wall
                        } else {
                            Material::Return
                        },
                    );
                }
            }
            // Use flat symbols in openings on the exterior planes of the host.
            for o in &w.inserts {
                let half = o.width / 2;
                let p = w.footprint(
                    (o.offset - half) as f32 / 1000.,
                    (o.offset + half) as f32 / 1000.,
                );
                for i in [0, 2] {
                    face(
                        p[i],
                        p[i + 1],
                        o.sill as f32 / 1000.,
                        (o.sill + o.height) as f32 / 1000.,
                        if o.kind == Opening::Door {
                            Material::Door
                        } else {
                            Material::Window
                        },
                    );
                }
            }
        }
        if let Some(slab) = &floor.slab {
            for room in crate::rooms::detect(&floor.walls) {
                for ring in room.rings {
                    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        face(
                            a.map(|v| v as f32 / 10.),
                            b.map(|v| v as f32 / 10.),
                            -(slab.thickness_mm as f32) / 1000.,
                            0.,
                            Material::Slab,
                        );
                    }
                }
            }
        }
    }
    faces
}

fn sorted(values: &mut Vec<f32>) {
    values.sort_by(f32::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
}

/// At each interval between endpoints and depth crossings the front-to-back
/// order is constant. Keep only the nearest face in each height band.
fn visible(faces: &[Face]) -> Vec<Panel> {
    let mut xs: Vec<_> = faces
        .iter()
        .flat_map(|f| [f.rect.left, f.rect.right])
        .collect();
    for (i, a) in faces.iter().enumerate() {
        for b in &faces[..i] {
            let l = a.rect.left.max(b.rect.left);
            let r = a.rect.right.min(b.rect.right);
            if r <= l || a.rect.top <= b.rect.bottom || b.rect.top <= a.rect.bottom {
                continue;
            }
            let dl = a.depth(l) - b.depth(l);
            let dr = a.depth(r) - b.depth(r);
            if dl * dr < 0. {
                xs.push(l + (r - l) * dl / (dl - dr));
            }
        }
    }
    sorted(&mut xs);
    let mut result: Vec<Panel> = vec![];
    let mut previous = std::collections::HashMap::new();
    for pair in xs.windows(2) {
        let (left, right) = (pair[0], pair[1]);
        let mid = (left + right) * 0.5;
        let mut active: Vec<_> = faces
            .iter()
            .enumerate()
            .filter(|(_, f)| f.rect.left <= mid && f.rect.right >= mid)
            .collect();
        active.sort_by(|(_, a), (_, b)| b.depth(mid).total_cmp(&a.depth(mid)));
        let mut heights: Vec<_> = active
            .iter()
            .flat_map(|(_, f)| [f.rect.bottom, f.rect.top])
            .collect();
        sorted(&mut heights);
        let mut runs: Vec<(usize, f32, f32)> = vec![];
        for band in heights.windows(2) {
            let [bottom, top] = [band[0], band[1]];
            let z = (bottom + top) * 0.5;
            if let Some(&(idx, _)) = active
                .iter()
                .find(|(_, f)| f.rect.bottom <= z && f.rect.top >= z)
            {
                if let Some(last) = runs.last_mut()
                    && last.0 == idx
                    && last.2 == bottom
                {
                    last.2 = top;
                } else {
                    runs.push((idx, bottom, top));
                }
            }
        }
        let mut next = std::collections::HashMap::new();
        for (idx, bottom, top) in runs {
            let key = (idx, bottom.to_bits(), top.to_bits());
            let n = if let Some(&n) = previous.get(&key) {
                let p: &mut Panel = &mut result[n];
                p.right = right;
                n
            } else {
                result.push(Panel {
                    left,
                    right,
                    bottom,
                    top,
                    ..faces[idx].rect
                });
                result.len() - 1
            };
            next.insert(key, n);
        }
        previous = next;
    }
    result
}

pub struct Elevation {
    pub panels: Vec<Panel>,
    pub levels: Vec<f32>,
    pub min: [f32; 2],
    pub max: [f32; 2],
}
impl Elevation {
    pub fn new(project: &Project, direction: Direction) -> Self {
        let panels = visible(&faces(project, direction));
        let levels: Vec<_> = project.levels.iter().map(|l| l.metres()).collect();
        let mut min = [f32::INFINITY, levels[0]];
        let mut max = [f32::NEG_INFINITY, *levels.last().unwrap()];
        for p in &panels {
            min[0] = min[0].min(p.left);
            max[0] = max[0].max(p.right);
            min[1] = min[1].min(p.bottom);
            max[1] = max[1].max(p.top);
        }
        if panels.is_empty() {
            min[0] = -5.;
            max[0] = 5.;
            max[1] += 3.;
        }
        Self {
            panels,
            levels,
            min,
            max,
        }
    }
}

use gpui_kit::{
    App, Bounds, Pixels, Point, TextAlign, TextRun, Window, fill, point, px, rgb, size,
};

impl Elevation {
    pub fn paint(
        &self,
        window: &mut Window,
        cx: &mut App,
        origin: Point<Pixels>,
        scale: f32,
        active: usize,
    ) {
        let screen = |x: f32, z: f32| origin + point(px(x * scale), px(-z * scale));
        let mut rect = |p: Point<Pixels>, w: f32, h: f32, c| {
            window.paint_quad(fill(
                Bounds {
                    origin: p,
                    size: size(px(w), px(h)),
                },
                rgb(c),
            ));
        };
        for p in &self.panels {
            let upper = screen(p.left, p.top);
            let w = (p.right - p.left) * scale;
            let h = (p.top - p.bottom) * scale;
            let color = match p.material {
                Material::Wall => {
                    if p.level == active {
                        0x559993
                    } else {
                        0x657b91
                    }
                }
                Material::Return => {
                    if p.level == active {
                        0x387573
                    } else {
                        0x48596d
                    }
                }
                Material::Window => 0x96d5e8,
                Material::Door => 0x293a48,
                Material::Slab => 0xbac4cc,
            };
            rect(upper, w, h, color);
            if matches!(p.material, Material::Window | Material::Door) && w > 4. && h > 4. {
                rect(upper, w, 1.5, 0xc4e3ed);
                rect(upper, 1.5, h, 0xc4e3ed);
                rect(upper + point(px(w - 1.5), px(0.)), 1.5, h, 0xc4e3ed);
                if p.material == Material::Window {
                    rect(upper + point(px(0.), px(h - 1.5)), w, 1.5, 0xc4e3ed);
                    if w > 20. {
                        rect(upper + point(px(w * 0.5), px(0.)), 1.5, h, 0x4a8594);
                    }
                }
            }
        }
        let mut previous = f32::NEG_INFINITY;
        for (i, &z) in self.levels.iter().enumerate() {
            let color = if i == active { 0x8ceed9 } else { 0xc1ceda };
            let at = screen(self.max[0], z);
            let start = screen(self.min[0], z);
            window.paint_quad(fill(
                Bounds {
                    origin: start - point(px(10.), px(0.)),
                    size: size(at.x - start.x + px(26.), px(1.)),
                },
                rgb(color),
            ));
            if i != active
                && ((z - previous) * scale < 18. || (z - self.levels[active]).abs() * scale < 18.)
            {
                continue;
            }
            previous = z;
            let text = format!("L{}  {z:+.2} m", i + 1);
            let run = TextRun {
                len: text.len(),
                font: Default::default(),
                color: rgb(color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window
                .text_system()
                .shape_line(text.into(), px(12.), &[run], None);
            let _ = line.paint(
                at + point(px(22.), px(-9.)),
                px(18.),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn only_exposed_openings_are_visible() {
        let project = Project::load(Path::new("examples/storeys.json")).unwrap();
        for (direction, (doors, windows)) in
            DIRECTIONS.into_iter().zip([(4, 2), (0, 0), (2, 0), (0, 0)])
        {
            let view = Elevation::new(&project, direction);
            let count = |material| {
                view.panels
                    .iter()
                    .filter(|p| p.material == material)
                    .count()
            };
            assert_eq!(
                (count(Material::Door), count(Material::Window)),
                (doors, windows),
                "{direction:?}"
            );
        }
    }

    #[test]
    fn moving_a_level_updates_linked_faces_and_absolute_sills() {
        let mut project = Project::load(Path::new("examples/storeys.json")).unwrap();
        let north = Elevation::new(&project, Direction::North);
        assert!((north.min[1] + 0.3).abs() < 1e-5 && (north.max[1] - 6.3).abs() < 1e-5);
        project.shift(1, 100);
        let north = Elevation::new(&project, Direction::North);
        assert!((north.max[1] - 6.4).abs() < 1e-5);
        assert!(
            north.panels.iter().any(|p| p.level == 0
                && p.material == Material::Wall
                && (p.top - 3.4).abs() < 1e-5)
        );
        for (level, sill) in [0.7, 4.4].into_iter().enumerate() {
            assert!(north.panels.iter().any(|p| p.level == level
                && p.material == Material::Window
                && (p.bottom - sill).abs() < 1e-5));
        }
    }

    #[test]
    fn slab_extends_below_its_level() {
        let project = Project::load(Path::new("examples/slab.json")).unwrap();
        for direction in DIRECTIONS {
            let view = Elevation::new(&project, direction);
            assert_eq!(view.min[1], -0.25);
            assert!(
                view.panels
                    .iter()
                    .any(|p| p.material == Material::Slab && p.bottom == -0.25 && p.top == 0.)
            );
        }
    }

    #[test]
    fn crossing_faces_switch_visibility_at_their_intersection() {
        let face = |near_left, near_right, level| Face {
            near_left,
            near_right,
            rect: Panel {
                left: 0.,
                right: 4.,
                bottom: 0.,
                top: 3.,
                material: Material::Wall,
                level,
            },
        };
        let panels = visible(&[face(0., 4., 0), face(4., 0., 1), face(-1., -1., 2)]);
        assert_eq!(
            panels
                .iter()
                .map(|p| (p.left, p.right, p.level))
                .collect::<Vec<_>>(),
            [(0., 2., 1), (2., 4., 0)]
        );
    }
}
