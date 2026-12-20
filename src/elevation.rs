//! Orthographic elevations. Depth increases toward the observer. Vertical
//! faces project to rectangles whose depth varies linearly across the page.
mod railings;
use crate::drawing::*;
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
    pub(crate) fn project(self, [x, y]: [f32; 2]) -> [f32; 2] {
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
    frame: Option<[f32; 4]>,
}
impl Panel {
    // A stair can hide several strips of the same window. Draw only original
    // jambs and mullions that fall inside this visible fragment.
    pub fn frame_lines(&self) -> Vec<[[f32; 2]; 2]> {
        if matches!(self.material, Material::Door | Material::Window) {
            self.visible_edges()
        } else {
            vec![]
        }
    }

    // Ignore seams introduced when nearer faces split this face into strips.
    pub fn visible_edges(&self) -> Vec<[[f32; 2]; 2]> {
        let mut lines = vec![];
        if let Some([left, right, bottom, top]) = self.frame {
            for x in [left, right, (left + right) * 0.5] {
                if x > self.left - 1e-5
                    && x < self.right + 1e-5
                    && (x == left || x == right || self.material == Material::Window)
                {
                    lines.push([[x, self.bottom], [x, self.top]]);
                }
            }
            for y in [bottom, top] {
                if y >= self.bottom - 1e-5 && y <= self.top + 1e-5 {
                    lines.push([[self.left, y], [self.right, y]]);
                }
            }
        }
        lines
    }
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
                        frame: None,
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
        for (s, gap) in project.flights(level) {
            for step in s.steps(gap) {
                let points = step.ring.map(|p| p.map(|x| x as f32));
                for i in 0..4 {
                    face(
                        points[i],
                        points[(i + 1) % 4],
                        step.base as f32,
                        step.top as f32,
                        Material::Return,
                    );
                }
            }
        }
        for f in &floor.footings {
            let points = f.footprint();
            for i in 0..4 {
                face(
                    points[i],
                    points[(i + 1) % 4],
                    f.bottom(),
                    0.,
                    Material::Return,
                );
            }
        }
        for (_, span) in floor.spans() {
            let [bottom, top] = span.heights();
            let points = span.footprint();
            for i in 0..4 {
                face(
                    points[i],
                    points[(i + 1) % 4],
                    bottom,
                    top,
                    Material::Return,
                );
            }
        }
        for c in &floor.columns {
            let points = c.footprint();
            for i in 0..4 {
                face(
                    points[i],
                    points[(i + 1) % 4],
                    0.,
                    c.height as f32 / 1000.,
                    Material::Return,
                );
            }
        }
        for w in &floor.walls {
            let limit = floor.attached(w).map(|r| r.low_point(w) as f32);
            for [a, b, base, top] in w.sections() {
                let top = if top == f32::from(w.height) / 1000. {
                    limit.unwrap_or(top)
                } else {
                    top
                };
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
            for room in project.slab_rooms(level) {
                for ring in room.rings {
                    for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        face(
                            a.map(|v| v as f32 / 1000.),
                            b.map(|v| v as f32 / 1000.),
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
    pub fn paint_marker(self, window: &mut Drawing, area: Bounds, anchor: Point, id: u64) {
        let horizontal = self.side.horizontal();
        let (offset, length, limit) = if horizontal {
            (anchor.y - area.origin.y, area.size.width, area.size.height)
        } else {
            (anchor.x - area.origin.x, area.size.height, area.size.width)
        };
        if offset < 0. || offset > limit {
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
        let mut along = 0.;
        while along < length {
            let dash = (length - along).min(9.);
            window.rect(
                Bounds {
                    origin: position(along, 0.),
                    size: if horizontal {
                        size(dash, 1.)
                    } else {
                        size(1., dash)
                    },
                },
                rgb(0x878787),
            );
            along += 17.;
        }
        let text = format!("S{id}  {}", &self.side.name()[..1]);
        let ink = rgb(0xc8c8c8);
        let font = 12.;
        let label_width = Drawing::label_width(&text, font);
        let width = label_width + 12.;
        let origin = if horizontal {
            position(
                if self.side == Direction::South {
                    length - width - 76.
                } else {
                    8.
                },
                -10.,
            )
        } else {
            position(
                if self.side == Direction::West {
                    length - 76.
                } else {
                    8.
                },
                width * (-0.5),
            )
        };
        window.rect(
            Bounds {
                origin,
                size: size(width, 20.),
            },
            rgb(0x343434),
        );
        window.label(text, origin + point(6., 0.), font, ink);
    }
    pub fn at(side: Direction, point: crate::model::XY) -> Self {
        Self {
            side,
            coordinate: point[side.horizontal() as usize],
        }
    }
    pub fn label(self) -> String {
        format!(
            "From {} at {} = {:+.3} m",
            self.side.name(),
            if self.side.horizontal() { "Y" } else { "X" },
            self.coordinate as f32 / 1000.
        )
    }
    fn faces(self, project: &Project) -> Vec<Face> {
        let side = self.side;
        let depth = side.project([self.coordinate as f32 / 1000.; 2])[1];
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
                for pair in xs.as_chunks::<2>().0 {
                    if pair[1] > pair[0] {
                        result.push(Face {
                            rect: Panel {
                                frame: None,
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
            for (s, gap) in project.flights(level) {
                for step in s.steps(gap) {
                    intersect(&step.ring.map(|p| p.map(|x| x as f32)), &mut crossings);
                    cap(
                        &mut crossings,
                        step.base as f32,
                        step.top as f32,
                        Material::Cut,
                    );
                }
            }
            for f in &floor.footings {
                intersect(&f.footprint(), &mut crossings);
                cap(&mut crossings, f.bottom(), 0., Material::Cut);
            }
            for (_, span) in floor.spans() {
                let [bottom, top] = span.heights();
                intersect(&span.footprint(), &mut crossings);
                cap(&mut crossings, bottom, top, Material::Cut);
            }
            for c in &floor.columns {
                intersect(&c.footprint(), &mut crossings);
                cap(&mut crossings, 0., c.height as f32 / 1000., Material::Cut);
            }
            for w in &floor.walls {
                let bands = w
                    .wall_type
                    .map(|k| &project.wall_types[k])
                    .filter(|t| !t.layers.is_empty())
                    .map(|t| t.bands());
                let limit = floor.attached(w).map(|r| r.low_point(w) as f32);
                for [a, b, base, top] in w.sections() {
                    let top = if top == f32::from(w.height) / 1000. {
                        limit.unwrap_or(top)
                    } else {
                        top
                    };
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
                for room in project.slab_rooms(level) {
                    for ring in room.rings {
                        let points: Vec<_> =
                            ring.iter().map(|p| p.map(|v| v as f32 / 1000.)).collect();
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
                let src = faces[idx].rect;
                result.push(Panel {
                    frame: Some([src.left, src.right, src.bottom, src.top]),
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

pub struct RoofFace {
    pub wall_level: Option<usize>,
    pub points: Vec<[f32; 2]>,
    pub cut: bool,
    pub edge: bool,
    depth: f32,
}
fn roof_faces(project: &Project, side: Direction, cut: Option<Section>) -> Vec<RoofFace> {
    let depth = cut.map(|c| side.project([c.coordinate as f32 / 1000.; 2])[1]);
    let mut faces = vec![];
    for (level, floor) in project.levels.iter().enumerate() {
        let caps = floor
            .walls
            .iter()
            .filter_map(|w| floor.attached(w).map(|r| (w, r)))
            .flat_map(|(w, r)| r.wall_panels(w.footprint(0., w.length()), r.low_point(w)));
        for (wall_level, panel) in caps.map(|p| (Some(level), p)).chain(
            floor
                .roofs
                .iter()
                .flat_map(|r| r.panels())
                .map(|p| (None, p)),
        ) {
            if !panel
                .ring
                .iter()
                .any(|&p| panel.top(p) > panel.bottom(p) + 1e-7)
            {
                continue;
            }
            let project = |p: [f64; 2]| side.project(p.map(|v| v as f32));
            let ring = if let Some(z) = depth {
                crate::roofs::clip(&panel.ring, |p| f64::from(z - project(p)[1]))
            } else {
                panel.ring.clone()
            };
            if ring.len() < 3 {
                continue;
            }
            let vertex = |p, upper: bool| {
                [
                    project(p)[0],
                    floor.metres() + (if upper { panel.top(p) } else { panel.bottom(p) }) as f32,
                ]
            };
            let top: Vec<_> = ring.iter().map(|&p| vertex(p, true)).collect();
            let area = top
                .iter()
                .zip(top.iter().cycle().skip(1))
                .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
                .sum::<f32>();
            if area.abs() > 1e-5 {
                let points = if area > 0. {
                    top
                } else {
                    ring.iter().map(|&p| vertex(p, false)).collect()
                };
                faces.push(RoofFace {
                    wall_level,
                    points,
                    depth: ring.iter().map(|&p| project(p)[1]).sum::<f32>() / ring.len() as f32,
                    cut: false,
                    edge: false,
                });
            }
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let [x, d] = project(a);
                let [y, e] = project(b);
                if y <= x + 1e-6 {
                    continue;
                }
                let is_cut = depth.is_some_and(|z| (z - d).abs() < 1e-5 && (z - e).abs() < 1e-5);
                faces.push(RoofFace {
                    wall_level,
                    points: vec![
                        vertex(a, false),
                        vertex(b, false),
                        vertex(b, true),
                        vertex(a, true),
                    ],
                    depth: (d + e) * 0.5,
                    cut: is_cut,
                    edge: true,
                });
            }
        }
    }
    faces.sort_by(|a, b| a.cut.cmp(&b.cut).then(a.depth.total_cmp(&b.depth)));
    faces
}

pub struct Elevation {
    pub rails: Vec<Vec<[f32; 2]>>,
    pub roofs: Vec<RoofFace>,
    pub panels: Vec<Panel>,
    pub levels: Vec<f32>,
    pub names: Vec<String>,
    pub min: [f32; 2],
    pub max: [f32; 2],
}
impl Elevation {
    pub fn new(project: &Project, direction: Direction) -> Self {
        Self::from_faces(
            project,
            direction,
            None,
            faces(project, direction),
            roof_faces(project, direction, None),
        )
    }
    pub fn section(project: &Project, cut: Section) -> Self {
        Self::from_faces(
            project,
            cut.side,
            Some(cut),
            cut.faces(project),
            roof_faces(project, cut.side, Some(cut)),
        )
    }
    fn from_faces(
        project: &Project,
        side: Direction,
        cut: Option<Section>,
        geometry: Vec<Face>,
        roofs: Vec<RoofFace>,
    ) -> Self {
        let rails = railings::project(project, side, cut, &geometry);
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
        for pt in roofs
            .iter()
            .flat_map(|r| &r.points)
            .chain(rails.iter().flatten())
        {
            for i in 0..2 {
                min[i] = min[i].min(pt[i]);
                max[i] = max[i].max(pt[i]);
            }
        }
        if panels.is_empty() && roofs.is_empty() && rails.is_empty() {
            min[0] = -5.;
            max[0] = 5.;
            max[1] += 3.;
        }
        Self {
            rails,
            panels,
            roofs,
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

impl Elevation {
    pub fn paint(&self, window: &mut Drawing, origin: Point, scale: f32, active: usize) {
        let screen = |x: f32, z: f32| origin + point(x * scale, -z * scale);
        let mut rect = |p: Point, w: f32, h: f32, c| {
            window.rect(
                Bounds {
                    origin: p,
                    size: size(w, h),
                },
                rgb(c),
            );
        };
        for p in &self.panels {
            let upper = screen(p.left, p.top);
            let w = (p.right - p.left) * scale;
            let h = (p.top - p.bottom) * scale;
            let color = match p.material {
                Material::Wall => {
                    if p.level == active {
                        0xbbbbbb
                    } else {
                        0x747474
                    }
                }
                Material::Return => {
                    if p.level == active {
                        0x949494
                    } else {
                        0x494949
                    }
                }
                Material::Window => 0xc6c6c6,
                Material::Door => 0x393939,
                Material::Slab => 0xc3c3c3,
                Material::Cut => 0xffffff,
                Material::Finish(depth) => {
                    if depth % 2 == 1 {
                        0x444444
                    } else {
                        0xdedede
                    }
                }
            };
            rect(upper, w, h, color);
        }
        for p in &self.panels {
            for [[x, y], [u, v]] in p.frame_lines() {
                rect(
                    screen(x, v),
                    ((u - x) * scale).max(1.5),
                    ((v - y) * scale).max(1.5),
                    0xdcdcdc,
                );
            }
        }
        for rail in &self.rails {
            let path = rune::shape::Path::new().polygon(
                rail.iter()
                    .map(|&[x, z]| screen(x, z).to_array())
                    .collect::<Vec<_>>(),
            );
            window.path(path, None, rgb(0xeeeeee));
        }
        for face in &self.roofs {
            let path = rune::shape::Path::new().polygon(
                face.points
                    .iter()
                    .map(|&[x, z]| screen(x, z).to_array())
                    .collect::<Vec<_>>(),
            );
            window.path(
                path.clone(),
                None,
                rgb(if face.cut {
                    0xffffff
                } else if let Some(level) = face.wall_level {
                    if level == active { 0xbbbbbb } else { 0x747474 }
                } else if face.edge {
                    0xaaaaaa
                } else {
                    0x666666
                }),
            );
            if face.wall_level.is_none() {
                window.path(path, Some(1.), rgb(0x252525));
            }
        }
        let mut previous = f32::NEG_INFINITY;
        for (i, &z) in self.levels.iter().enumerate() {
            let color = if i == active { 0xc6c6c6 } else { 0xcdcdcd };
            let at = screen(self.max[0], z);
            let start = screen(self.min[0], z);
            window.rect(
                Bounds {
                    origin: start - point(10., 0.),
                    size: size(at.x - start.x + 26., 1.),
                },
                rgb(color),
            );
            if i != active
                && ((z - previous) * scale < 18. || (z - self.levels[active]).abs() * scale < 18.)
            {
                continue;
            }
            previous = z;
            let text = format!("{}  {z:+.2} m", self.names[i]);
            let ink = rgb(color);
            let font = 12.;
            window.label(text, at + point(22., -9.), font, ink);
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
                frame: None,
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
            let view = Elevation::section(&project, Section::at(side, [0, 1400]));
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
            let view = Elevation::section(&project, Section::at(side, [-1300, 0]));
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
        wall.a = [-4000, -4000];
        wall.b = [4000, 4000];
        let view = Elevation::section(&project, Section::at(Direction::South, [0, 0]));
        let cut = view
            .panels
            .iter()
            .find(|p| p.material == Material::Cut)
            .unwrap();
        assert!((cut.right - cut.left - 0.2 * 2f32.sqrt()).abs() < 1e-5);
        assert!((view.min[0] - cut.left).abs() < 1e-5 && view.max[0] > 4.);
        let empty = Elevation::section(&project, Section::at(Direction::South, [0, 10000]));
        assert!(empty.panels.is_empty());
        assert!(empty.min[0].is_finite() && empty.max[0] > empty.min[0]);
    }

    #[test]
    fn oblique_window_cut_keeps_finish_widths_and_opening_clear_in_both_directions() {
        let mut p = Project::load(Path::new("examples/compound-sections.json")).unwrap();
        p.levels[0].walls.retain(|w| !w.inserts.is_empty());
        let factor = 5f32.hypot(3.8) / 5.;
        for side in [Direction::East, Direction::West] {
            let view = Elevation::section(&p, Section::at(side, [-4000, 0]));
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
        let view = Elevation::section(&p, Section::at(Direction::South, [0, 1500]));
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
