//! Orthographic preview with four viewing directions.
use crate::drawing::*;
use crate::model::Project;

fn project([x, y, z]: [f32; 3]) -> [f32; 2] {
    [(x + y) * 0.8660254, (x - y) * 0.5 - z]
}

type Solid = (f32, usize, [[f32; 3]; 7]);

fn push_solid(solids: &mut Vec<Solid>, level: usize, corners: [[f32; 2]; 4], z: f32, top: f32) {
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
        depth(corners[0]) + depth(corners[2]) + z + top,
        level,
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
    pub turns: u8,
    pub only: Option<usize>,
}
impl View {
    fn rotate(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self.turns % 4 {
            0 => [x, y],
            1 => [-y, x],
            2 => [-x, -y],
            _ => [y, -x],
        }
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
                f.footprint().map(|p| view.rotate(p)),
                floor.metres() + f.bottom(),
                floor.metres(),
            );
        }
        for (_, span) in floor.spans() {
            let [bottom, top] = span.heights();
            push_solid(
                &mut solids,
                level,
                span.footprint().map(|p| view.rotate(p)),
                floor.metres() + bottom,
                floor.metres() + top,
            );
        }
        for c in &floor.columns {
            push_solid(
                &mut solids,
                level,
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
                push_solid(&mut solids, level, corners, z, top);
            }
        }
    }
    solids
}

/// Extents in projected metres, including wall thickness and actual level elevations.
pub fn extents(building: &Project, view: View) -> Option<([f32; 2], [f32; 2])> {
    let mut points = solids(building, view)
        .into_iter()
        .flat_map(|(_, _, corners)| corners)
        .map(project)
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
                            project([x, y, z])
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

fn paint_slab(
    window: &mut Drawing,
    floor: &crate::model::Level,
    origin: Point,
    scale: f32,
    active: bool,
    view: View,
) {
    let Some(slab) = &floor.slab else { return };
    let z = floor.metres();
    let bottom = z - slab.thickness_mm as f32 / 1000.;
    let at = |[x, y]: [f64; 2], h: f32| {
        let [x, y] = view.rotate([x as f32 / 10., y as f32 / 10.]);
        let [u, v] = project([x, y, h]);
        origin + point(u * scale, v * scale)
    };
    let rooms = crate::rooms::detect(&floor.walls);
    let mut surface = rune::shape::Path::new();
    for room in rooms {
        for ring in room.rings {
            surface = surface.move_to((at(ring[0], z)).to_array());
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                surface = surface.line_to((at(b, z)).to_array());
                if at(b, z).x <= at(a, z).x {
                    continue;
                }
                let mut edge = rune::shape::Path::new();
                edge = edge.move_to((at(a, z)).to_array());
                edge = edge.line_to((at(a, bottom)).to_array());
                edge = edge.line_to((at(b, bottom)).to_array());
                edge = edge.line_to((at(b, z)).to_array());
                edge = edge.close();
                window.path(edge, None, rgb(0x777777));
            }
            surface = surface.close();
        }
    }
    window.path(surface, None, rgb(if active { 0xc1c1c1 } else { 0x989898 }));
}

pub fn paint(
    window: &mut Drawing,
    origin: Point,
    scale: f32,
    building: &Project,
    active: usize,
    view: View,
) {
    let mut solids = solids(building, view);
    solids.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.total_cmp(&b.0)));
    let mut last = None;
    for (_, level, corners) in solids {
        if last != Some(level) {
            paint_slab(
                window,
                &building.levels[level],
                origin,
                scale,
                level == active,
                view,
            );
            last = Some(level);
        }
        let pts = corners.map(|p| {
            let [u, v] = project(p);
            origin + point(u * scale, v * scale)
        });
        let palette = if level == active {
            [0xbbbbbb, 0x888888, 0xffffff]
        } else {
            [0x707070, 0x494949, 0xaaaaaa]
        };
        for ([a, b, c, d], color) in [[0, 1, 4, 3], [1, 2, 5, 4], [3, 4, 5, 6]]
            .into_iter()
            .zip(palette)
        {
            let mut path = rune::shape::Path::new();
            path = path.move_to((pts[a]).to_array());
            for i in [b, c, d] {
                path = path.line_to((pts[i]).to_array());
            }
            path = path.close();
            window.path(path, None, rgb(color));
        }
    }
}
#[test]
fn axes() {
    assert_eq!(project([0., 0., 3.]), [0., -3.]);
    assert_eq!(project([1., -1., 0.]), [0., 1.]);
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
