//! Orthographic elevations. Depth increases toward the observer. Vertical
//! faces project to rectangles whose depth varies linearly across the page.
use crate::model::{Opening, Project};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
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
    Cut,
    Finish(usize),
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

/// Position in plan grid units, viewed from the named side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Section {
    pub side: Direction,
    pub coordinate: i32,
}

impl Direction {
    pub fn horizontal(self) -> bool {
        matches!(self, Self::North | Self::South)
    }
}

impl Section {
    pub fn paint_marker(
        self,
        window: &mut Window,
        cx: &mut App,
        area: Bounds<Pixels>,
        anchor: Point<Pixels>,
        section: &crate::model::SavedSection,
    ) {
        let horizontal = self.side.horizontal();
        let (offset, length, limit) = if horizontal {
            (anchor.y - area.origin.y, area.size.width, area.size.height)
        } else {
            (anchor.x - area.origin.x, area.size.height, area.size.width)
        };
        if offset < px(0.) || offset > limit {
            return;
        }
        let position = |along, across| {
            area.origin
                + if horizontal {
                    point(along, offset + across)
                } else {
                    point(offset + across, along)
                }
        };
        let mut along = px(0.);
        while along < length {
            let dash = (length - along).min(px(9.));
            window.paint_quad(fill(
                Bounds {
                    origin: position(along, px(0.)),
                    size: if horizontal {
                        size(dash, px(1.))
                    } else {
                        size(px(1.), dash)
                    },
                },
                rgb(0xb38c58),
            ));
            along += px(17.);
        }
        let mut text = format!("S{}  {}", section.id, &self.side.name()[..1]);
        if let Some(name) = &section.name {
            text.push_str(" · ");
            text.push_str(name);
        }
        let run = TextRun {
            len: text.len(),
            font: Default::default(),
            color: rgb(0xffcf8a).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text.into(), px(12.), &[run], None);
        let width = line.width + px(12.);
        let mut origin = if horizontal {
            position(
                if self.side == Direction::South {
                    length - width - px(8.)
                } else {
                    px(8.)
                },
                px(-10.),
            )
        } else {
            position(
                if self.side == Direction::West {
                    length - px(28.)
                } else {
                    px(8.)
                },
                width * (-0.5),
            )
        };
        origin.x = origin
            .x
            .max(area.origin.x)
            .min((area.origin.x + area.size.width - width).max(area.origin.x));
        origin.y = origin
            .y
            .max(area.origin.y)
            .min((area.origin.y + area.size.height - px(20.)).max(area.origin.y));
        window.paint_quad(fill(
            Bounds {
                origin,
                size: size(width, px(20.)),
            },
            rgb(0x463720),
        ));
        let _ = line.paint(
            origin + point(px(6.), px(0.)),
            px(20.),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
    pub fn at(side: Direction, point: crate::model::XY) -> Self {
        Self {
            side,
            coordinate: point[side.horizontal() as usize],
        }
    }
    pub fn label(self) -> String {
        format!(
            "From {} at {} = {:+.1} m",
            self.side.name(),
            if self.side.horizontal() { "Y" } else { "X" },
            self.coordinate as f32 / 10.
        )
    }
    fn faces(self, project: &Project) -> Vec<Face> {
        let side = self.side;
        let depth = side.project([self.coordinate as f32 / 10.; 2])[1];
        let mut result = Vec::new();
        // Intersect the plane with each solid separately. Pair crossings across
        // all rings of a single slab region so holes remain empty.
        let mut crossings = Vec::new();
        let intersect = |points: &[[f32; 2]], xs: &mut Vec<f32>| {
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                let [x, u] = side.project(a);
                let [y, v] = side.project(b);
                if (u < depth) != (v < depth) {
                    xs.push(x + (depth - u) / (v - u) * (y - x));
                }
            }
        };
        for (level, floor) in project.levels.iter().enumerate() {
            let mut cap = |xs: &mut Vec<f32>, bottom: f32, top: f32, material: Material| {
                xs.sort_by(f32::total_cmp);
                for pair in xs.chunks_exact(2) {
                    if pair[1] > pair[0] {
                        result.push(Face {
                            rect: Panel {
                                left: pair[0],
                                right: pair[1],
                                bottom: floor.metres() + bottom,
                                top: floor.metres() + top,
                                material,
                                level,
                            },
                            near_left: depth,
                            near_right: depth,
                        });
                    }
                }
                xs.clear();
            };
            for w in &floor.walls {
                let bands = w
                    .wall_type
                    .map(|k| &project.wall_types[k])
                    .filter(|t| !t.layers.is_empty())
                    .map(|t| t.bands());
                for [a, b, base, top] in w.sections() {
                    if let Some(layers) = &bands {
                        for &(low, high, depth) in layers {
                            intersect(
                                &w.layer_footprint(a, b, low / 1000., high / 1000.),
                                &mut crossings,
                            );
                            cap(
                                &mut crossings,
                                base,
                                top,
                                if depth == 0 {
                                    Material::Cut
                                } else {
                                    Material::Finish(depth)
                                },
                            );
                        }
                    } else {
                        intersect(&w.footprint(a, b), &mut crossings);
                        cap(&mut crossings, base, top, Material::Cut);
                    }
                }
            }
            if let Some(slab) = &floor.slab {
                for room in crate::rooms::detect(&floor.walls) {
                    for ring in room.rings {
                        let points: Vec<_> =
                            ring.iter().map(|p| p.map(|v| v as f32 / 10.)).collect();
                        intersect(&points, &mut crossings);
                    }
                    cap(
                        &mut crossings,
                        -(slab.thickness_mm as f32) / 1000.,
                        0.,
                        Material::Cut,
                    );
                }
            }
        }
        // Retain the part of each facade beyond the cut, including angled faces.
        for mut f in faces(project, side) {
            let (a, b) = (f.near_left, f.near_right);
            if a >= depth && b >= depth {
                continue;
            }
            if a > depth || b > depth {
                let x = f.rect.left + (depth - a) / (b - a) * (f.rect.right - f.rect.left);
                if a > depth {
                    f.rect.left = x;
                    f.near_left = depth;
                } else {
                    f.rect.right = x;
                    f.near_right = depth;
                }
            }
            if f.rect.right > f.rect.left {
                result.push(f);
            }
        }
        result
    }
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
    pub names: Vec<String>,
    pub min: [f32; 2],
    pub max: [f32; 2],
}
impl Elevation {
    pub fn new(project: &Project, direction: Direction) -> Self {
        Self::from_faces(project, faces(project, direction))
    }
    pub fn section(project: &Project, cut: Section) -> Self {
        Self::from_faces(project, cut.faces(project))
    }
    fn from_faces(project: &Project, geometry: Vec<Face>) -> Self {
        let panels = visible(&geometry);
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
            names: project
                .levels
                .iter()
                .enumerate()
                .map(|(i, l)| l.datum(i))
                .collect(),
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
                Material::Cut => 0xffbf69,
                Material::Finish(depth) => {
                    if depth % 2 == 1 {
                        0xcc692f
                    } else {
                        0xffe5b8
                    }
                }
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
            let text = format!("{}  {z:+.2} m", self.names[i]);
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

    #[test]
    fn section_removes_foreground_and_cuts_the_slab() {
        let mut project = Project::load(Path::new("examples/storeys.json")).unwrap();
        project.add_slab(0, 250);
        for (side, windows) in [(Direction::North, 0), (Direction::South, 2)] {
            let view = Elevation::section(&project, Section::at(side, [0, 14]));
            assert_eq!(
                view.panels
                    .iter()
                    .filter(|p| p.material == Material::Window)
                    .count(),
                windows
            );
            let cuts: Vec<_> = view
                .panels
                .iter()
                .filter(|p| p.material == Material::Cut)
                .collect();
            assert_eq!(cuts.len(), 5);
            assert!(
                cuts.iter().any(|p| (p.top - p.bottom - 0.25).abs() < 1e-5
                    && (p.right - p.left - 11.).abs() < 1e-5)
            );
            assert_eq!(
                cuts.iter()
                    .filter(|p| (p.right - p.left - 0.2).abs() < 1e-5)
                    .count(),
                4
            );
        }
    }

    #[test]
    fn cutting_through_a_window_leaves_a_sill_and_head() {
        let mut project = Project::load(Path::new("examples/storeys.json")).unwrap();
        project.levels.truncate(1);
        project.levels[0].walls.truncate(1);
        for side in [Direction::East, Direction::West] {
            let view = Elevation::section(&project, Section::at(side, [-13, 0]));
            let cuts: Vec<_> = view
                .panels
                .iter()
                .filter(|p| p.material == Material::Cut)
                .collect();
            assert_eq!(cuts.len(), 2);
            assert!((cuts[0].top - 0.7).abs() < 1e-5);
            assert!((cuts[1].bottom - 2.).abs() < 1e-5);
            assert!(
                view.panels
                    .iter()
                    .all(|p| p.bottom >= 1.999 || p.top <= 0.701 || p.material != Material::Cut)
            );
        }
    }

    #[test]
    fn angled_wall_is_clipped_and_cut_at_true_section_width() {
        let mut project = Project::load(Path::new("examples/angled.json")).unwrap();
        project.levels[0].walls.truncate(1);
        let wall = &mut project.levels[0].walls[0];
        wall.a = [-40, -40];
        wall.b = [40, 40];
        let view = Elevation::section(&project, Section::at(Direction::South, [0, 0]));
        let cut = view
            .panels
            .iter()
            .find(|p| p.material == Material::Cut)
            .unwrap();
        assert!((cut.right - cut.left - 0.2 * 2f32.sqrt()).abs() < 1e-5);
        assert!((view.min[0] - cut.left).abs() < 1e-5 && view.max[0] > 4.);
        let empty = Elevation::section(&project, Section::at(Direction::South, [0, 100]));
        assert!(empty.panels.is_empty());
        assert!(empty.min[0].is_finite() && empty.max[0] > empty.min[0]);
    }

    #[test]
    fn oblique_window_cut_keeps_finish_widths_and_opening_clear_in_both_directions() {
        let mut p = Project::load(Path::new("examples/compound-sections.json")).unwrap();
        p.levels[0].walls.retain(|w| !w.inserts.is_empty());
        let factor = 5f32.hypot(3.8) / 5.;
        for side in [Direction::East, Direction::West] {
            let view = Elevation::section(&p, Section::at(side, [-40, 0]));
            let cuts: Vec<_> = view
                .panels
                .iter()
                .filter(|r| matches!(r.material, Material::Cut | Material::Finish(_)))
                .collect();
            assert_eq!(cuts.len(), 6);
            assert!(cuts.iter().all(|r| r.top <= 0.90001 || r.bottom >= 2.09999));
            for bottom in [0., 2.1] {
                let row: Vec<_> = cuts
                    .iter()
                    .filter(|r| (r.bottom - bottom).abs() < 1e-5)
                    .collect();
                assert_eq!(row.len(), 3);
                assert_eq!(row[1].material, Material::Cut);
                let widths = if side == Direction::East {
                    [0.01, 0.25, 0.03]
                } else {
                    [0.03, 0.25, 0.01]
                };
                for (panel, width) in row.iter().zip(widths) {
                    assert!((panel.right - panel.left - factor * width).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn nested_layers_follow_their_own_side_of_the_core() {
        let mut p = Project::load(Path::new("examples/compound-sections.json")).unwrap();
        p.levels[0].walls.retain(|w| w.id == 9);
        p.change_layers(0, |layers| {
            layers.push(crate::compound::Layer {
                left: true,
                width: 20,
                material: None,
            })
        });
        let view = Elevation::section(&p, Section::at(Direction::South, [0, 15]));
        let bands: Vec<_> = view
            .panels
            .iter()
            .filter(|r| matches!(r.material, Material::Cut | Material::Finish(_)))
            .collect();
        assert_eq!(bands.len(), 4);
        for (panel, (expected, width)) in bands.iter().zip([
            (Material::Finish(1), 0.01),
            (Material::Cut, 0.25),
            (Material::Finish(1), 0.03),
            (Material::Finish(2), 0.02),
        ]) {
            assert_eq!(panel.material, expected);
            assert!((panel.right - panel.left - width).abs() < 1e-5);
        }
        assert!(bands.windows(2).all(|pair| pair[0].right == pair[1].left));
    }
}
