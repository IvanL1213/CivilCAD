//! Orthographic preview with continuous orbit and four isometric presets.
mod visibility;
use crate::drawing::*;
use crate::model::Project;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orientation {
    yaw: f32,
    pitch: f32,
}
impl Default for Orientation {
    fn default() -> Self {
        Self::corner(0)
    }
}
impl Orientation {
    const ISO: f32 = 35.26439;
    pub fn corner(i: usize) -> Self {
        Self {
            yaw: (i % 4) as f32 * 90.,
            pitch: Self::ISO,
        }
    }
    pub fn preset(self) -> Option<usize> {
        (0..4).find(|&i| self == Self::corner(i))
    }
    pub fn orbit(self, dx: f32, dy: f32) -> Self {
        // One full turn per 900 points. Keep the camera above the slab.
        Self {
            yaw: (self.yaw + dx * 0.4).rem_euclid(360.),
            pitch: (self.pitch + dy * 0.4).clamp(1., 89.),
        }
    }
    fn rotate(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self.yaw {
            0. => [x, y],
            90. => [-y, x],
            180. => [-x, -y],
            270. => [y, -x],
            _ => {
                let (s, c) = self.yaw.to_radians().sin_cos();
                [x * c - y * s, x * s + y * c]
            }
        }
    }
    fn project(self, [x, y, z]: [f32; 3]) -> [f32; 2] {
        // Preserve the original isometric scale at the preset pitch.
        let (depth, vertical) = if self.pitch == Self::ISO {
            (0.5, 1.)
        } else {
            let (s, c) = self.pitch.to_radians().sin_cos();
            (0.8660254 * s, 1.5_f32.sqrt() * c)
        };
        [(x + y) * 0.8660254, (x - y) * depth - z * vertical]
    }
    pub fn screen(self, [x, y, z]: [f32; 3]) -> Point {
        let [x, y] = self.rotate([x, y]);
        let [u, v] = self.project([x, y, z]);
        point(u, v)
    }
}

type Solid = (usize, u64, [[f32; 3]; 7]);

fn push_solid(
    solids: &mut Vec<Solid>,
    level: usize,
    id: u64,
    corners: [[f32; 2]; 4],
    z: f32,
    top: f32,
) {
    // Both visible sides meet at the vertex nearest the viewer.
    let depth = |[x, y]: [f32; 2]| x - y;
    let near = (0..4)
        .max_by(|&i, &j| depth(corners[i]).total_cmp(&depth(corners[j])))
        .unwrap();
    let vertex = |i: usize, h: f32| {
        let [x, y] = corners[(near + i) % 4];
        [x, y, h]
    };
    solids.push((
        level,
        id,
        [
            vertex(3, z),
            vertex(0, z),
            vertex(1, z),
            vertex(3, top),
            vertex(0, top),
            vertex(1, top),
            vertex(2, top),
        ],
    ));
}

#[derive(Default, Clone, Copy)]
pub struct View {
    pub orientation: Orientation,
    pub only: Option<usize>,
}
impl View {
    fn rotate(self, p: [f32; 2]) -> [f32; 2] {
        self.orientation.rotate(p)
    }
    fn visible(self, level: usize) -> bool {
        self.only.is_none_or(|i| i == level)
    }
}

fn solids(building: &Project, view: View) -> Vec<Solid> {
    let mut solids = Vec::new();
    for (level, floor) in building.levels.iter().enumerate() {
        if !view.visible(level) {
            continue;
        }
        for f in &floor.footings {
            push_solid(
                &mut solids,
                level,
                f.id,
                f.footprint().map(|p| view.rotate(p)),
                floor.metres() + f.bottom(),
                floor.metres(),
            );
        }
        for (beam, span) in floor.spans() {
            let [bottom, top] = span.heights();
            push_solid(
                &mut solids,
                level,
                beam.id,
                span.footprint().map(|p| view.rotate(p)),
                floor.metres() + bottom,
                floor.metres() + top,
            );
        }
        for c in &floor.columns {
            push_solid(
                &mut solids,
                level,
                c.id,
                c.footprint().map(|p| view.rotate(p)),
                floor.metres(),
                floor.metres() + c.height as f32 / 1000.,
            );
        }
        for wall in &floor.walls {
            for [a, b, base, height] in crate::rooms::render_sections(wall, &floor.walls) {
                let z = floor.metres() + base;
                let top = floor.metres() + height;
                let corners = wall.footprint(a, b).map(|p| view.rotate(p));
                push_solid(&mut solids, level, wall.id, corners, z, top);
            }
        }
    }
    solids
}

pub fn model_center(building: &Project, only: Option<usize>) -> [f32; 3] {
    let mut lo = glam::Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for (_, _, vertices) in solids(
        building,
        View {
            only,
            ..View::default()
        },
    ) {
        for v in vertices {
            lo = lo.min(v.into());
            hi = hi.max(v.into());
        }
    }
    if !lo.is_finite() {
        return [0.; 3];
    }
    for (i, l) in building.levels.iter().enumerate() {
        if only.is_none_or(|level| level == i)
            && let Some(s) = &l.slab
        {
            lo.z = lo.z.min(l.metres() - s.thickness_mm as f32 / 1000.);
        }
    }
    ((lo + hi) * 0.5).to_array()
}

pub fn selection_center(plan: &crate::model::Plan) -> Option<[f32; 3]> {
    let l = plan.project.levels.get(plan.level)?;
    let center = |a: crate::model::XY, b: crate::model::XY, h: f32| {
        [
            (a[0] as f32 + b[0] as f32) / 20.,
            (a[1] as f32 + b[1] as f32) / 20.,
            l.metres() + h,
        ]
    };
    if let Some(i) = plan.column {
        let c = l.columns.get(i)?;
        Some(center(c.center, c.center, c.height as f32 / 2000.))
    } else if let Some(i) = plan.beam {
        let span = l.beams.get(i)?.span(l)?;
        let [bottom, top] = span.heights();
        Some(center(span.axis.a, span.axis.b, (bottom + top) / 2.))
    } else if let Some(i) = plan.footing {
        let pad = l.footings.get(i)?;
        Some(center(pad.center, pad.center, pad.bottom() / 2.))
    } else {
        let wall = l.walls.get(plan.selected?)?;
        Some(center(wall.a, wall.b, wall.height as f32 / 2000.))
    }
}

/// Extents in projected metres, including wall thickness and actual level elevations.
pub fn extents(building: &Project, view: View) -> Option<([f32; 2], [f32; 2])> {
    let mut points = solids(building, view)
        .into_iter()
        .flat_map(|(_, _, corners)| corners)
        .map(|p| view.orientation.project(p))
        .chain(
            building
                .levels
                .iter()
                .enumerate()
                .filter(|(i, _)| view.visible(*i))
                .filter_map(|(_, floor)| {
                    floor
                        .slab
                        .as_ref()
                        .map(|s| (floor, floor.metres() - s.thickness_mm as f32 / 1000.))
                })
                .flat_map(|(floor, z)| {
                    floor.walls.iter().flat_map(move |w| {
                        [w.a, w.b].map(|[x, y]| {
                            let [x, y] = view.rotate([x as f32 / 10., y as f32 / 10.]);
                            view.orientation.project([x, y, z])
                        })
                    })
                }),
        );
    let mut min = points.next()?;
    let mut max = min;
    for point in points {
        for axis in 0..2 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    Some((min, max))
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Member(&'a Solid),
    Slab(u64),
}
impl Source<'_> {
    fn id(self) -> u64 {
        match self {
            Self::Member(s) => s.1,
            Self::Slab(id) => id,
        }
    }
}

/// Emit projected polygons in paint order. A slab blocks selection of
/// members below it, except through openings in its surface.
fn polygons(
    building: &Project,
    view: View,
    mut emit: impl FnMut(usize, Source<'_>, usize, &[Vec<Point>]),
) {
    let solids = solids(building, view);
    for group in solids.chunk_by(|a, b| a.0 == b.0) {
        let level = group[0].0;
        let floor = &building.levels[level];
        if let Some(slab) = &floor.slab {
            let z = floor.metres();
            let bottom = z - slab.thickness_mm as f32 / 1000.;
            let at =
                |[x, y]: [f64; 2], h| view.orientation.screen([x as f32 / 10., y as f32 / 10., h]);
            let mut surface = Vec::new();
            for room in crate::rooms::detect(&floor.walls) {
                for ring in room.rings {
                    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        if at(b, z).x > at(a, z).x {
                            emit(
                                level,
                                Source::Slab(slab.id),
                                3,
                                &[vec![at(a, z), at(a, bottom), at(b, bottom), at(b, z)]],
                            );
                        }
                    }
                    surface.push(ring.into_iter().map(|p| at(p, z)).collect());
                }
            }
            emit(level, Source::Slab(slab.id), 4, &surface);
        }
        for face in visibility::ordered(group) {
            let points = face
                .vertices
                .into_iter()
                .map(|v| Point::from(view.orientation.project(v.as_vec3().to_array())))
                .collect();
            emit(
                level,
                Source::Member(&group[face.source]),
                face.shade,
                &[points],
            );
        }
    }
}

pub fn pick(building: &Project, view: View, at: Point) -> Option<(usize, u64)> {
    let mut hit = None;
    polygons(building, view, |level, source, _, rings| {
        let mut winding = 0;
        for ring in rings {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let side = (b - a).perp_dot(at - a);
                if a.y <= at.y && b.y > at.y && side > 0. {
                    winding += 1
                }
                if b.y <= at.y && a.y > at.y && side < 0. {
                    winding -= 1
                }
            }
        }
        if winding != 0 {
            hit = Some((level, source.id()))
        }
    });
    hit
}

pub fn paint(
    window: &mut Drawing,
    origin: Point,
    scale: f32,
    building: &Project,
    active: usize,
    view: View,
    selected: Option<u64>,
) {
    polygons(building, view, |level, source, shade, rings| {
        let palette = if level == active {
            [0xbbbbbb, 0x888888, 0xffffff, 0x777777, 0xc1c1c1]
        } else {
            [0x707070, 0x494949, 0xaaaaaa, 0x777777, 0x989898]
        };

        let mut path = rune::shape::Path::new();
        for ring in rings {
            let mut points = ring.iter().map(|&p| (origin + p * scale).to_array());
            if let Some(first) = points.next() {
                path = path.move_to(first);
                for p in points {
                    path = path.line_to(p);
                }
                path = path.close();
            }
        }
        if Some(source.id()) != selected {
            window.path(path, None, rgb(palette[shade]));
        } else if let Source::Member(solid) = source {
            window.path(path, None, rgb([0x454545, 0x252525, 0x646464][shade]));
            // Only stroke edges on the original face, never a BSP split.
            let corners =
                visibility::FACES[shade].map(|i| Point::from(view.orientation.project(solid.2[i])));
            let mut outline = rune::shape::Path::new();
            let ring = &rings[0];
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if corners
                    .iter()
                    .zip(corners.iter().cycle().skip(1))
                    .any(|(&c, &d)| {
                        let axis = (d - c).normalize_or_zero();
                        axis != Point::ZERO
                            && axis.perp_dot(a - c).abs() < 1e-5
                            && axis.perp_dot(b - c).abs() < 1e-5
                    })
                {
                    outline = outline
                        .move_to((origin + a * scale).to_array())
                        .line_to((origin + b * scale).to_array());
                }
            }
            window.path(outline, Some(1.5), rgb(0xffffff));
        } else {
            window.path(
                path.clone(),
                None,
                rgb(if shade == 3 { 0x252525 } else { 0x454545 }),
            );
            window.path(path, Some(1.5), rgb(0xffffff));
        }
    });
}
#[test]
fn axes() {
    assert_eq!(Orientation::default().project([0., 0., 3.]), [0., -3.]);
    assert_eq!(Orientation::default().project([1., -1., 0.]), [0., 1.]);
}

#[test]
fn projected_elevation_and_height() {
    use crate::model::{Plan, Wall};
    let mut plan = Plan::default();
    assert!(extents(&plan.project, View::default()).is_none());
    plan.project
        .append_wall(0, Wall::between([0, 0], [40, 0]).unwrap());
    let (min, max) = extents(&plan.project, View::default()).unwrap();
    plan.project.shift(0, -1200);
    plan.add_level(true);
    plan.project.shift(1, 500);
    let (bottom, top) = extents(&plan.project, View::default()).unwrap();
    assert!((bottom[1] - min[1] + 2.3).abs() < 0.0001);
    assert!((top[1] - max[1] - 1.2).abs() < 0.0001);
    assert_eq!(min[0], bottom[0]);
}

#[test]
fn angled_model_extents_and_openings() {
    let project = Project::load(std::path::Path::new("examples/angled.json")).unwrap();
    let w = &project.levels[0].walls[1];
    assert_eq!(w.inserts.len(), 2);
    assert!((w.angle() - 37.235).abs() < 0.01);
    assert_eq!(solids(&project, View::default()).len(), 11);
    let (min, max) = extents(&project, View::default()).unwrap();
    assert!(min[0] < -9. && max[0] > 8.);
    let total = project.levels[0]
        .walls
        .iter()
        .map(|w| w.net_volume())
        .sum::<f32>();
    assert!((total - 27.030).abs() < 0.001);
}

#[test]
fn orbit_bounds_contain_all_frame_vertices_at_extreme_pitches() {
    let project = Project::load(std::path::Path::new("examples/frame.json")).unwrap();
    let center = model_center(&project, None);
    assert_eq!(center, [0., 0., 1.8]);
    for dx in [-970., -112.5, 0., 67., 112.5, 870.] {
        for dy in [-500., 0., 500.] {
            let orientation = Orientation::default().orbit(dx, dy);
            let view = View {
                orientation,
                only: None,
            };
            let (lo, hi) = extents(&project, view).unwrap();
            for (_, _, points) in solids(&project, View::default()) {
                for p in points {
                    let projected = orientation.screen(p).to_array();
                    for k in 0..2 {
                        assert!(projected[k] >= lo[k] - 0.001 && projected[k] <= hi[k] + 0.001);
                    }
                }
            }
        }
    }
}

#[test]
fn select_in_3d_respects_wall_cutouts_and_floor_isolation() {
    let mut plan = crate::model::Plan {
        project: Project::load(std::path::Path::new("examples/openings.json")).unwrap(),
        ..Default::default()
    };
    plan.project.levels[0].walls.truncate(1);
    let mut view = View::default();
    let window = view.orientation.screen([-1.3, 5.3, 1.65]);
    assert_eq!(pick(&plan.project, view, window), None);
    let sill = view.orientation.screen([-1.3, 5.3, 0.5]);
    assert_eq!(pick(&plan.project, view, sill), Some((0, 1)));
    plan.add_level(true);
    let upper = view.orientation.screen([-1.3, 5.3, 3.5]);
    assert_eq!(
        pick(&plan.project, view, upper),
        Some((1, plan.project.levels[1].walls[0].id))
    );
    view.only = Some(0);
    assert_eq!(pick(&plan.project, view, upper), None);
}
