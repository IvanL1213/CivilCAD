//! Orthographic preview looking toward the north-west from above.
use crate::model::Project;
use gpui_kit::{PathBuilder, Pixels, Point, Window, point, px, rgb};

fn project([x, y, z]: [f32; 3]) -> [f32; 2] {
    [(x + y) * 0.8660254, (x - y) * 0.5 - z]
}

type Solid = (f32, usize, [[f32; 3]; 7]);

fn solids(building: &Project) -> Vec<Solid> {
    let mut solids = Vec::new();
    for (level, floor) in building.levels.iter().enumerate() {
        for wall in &floor.walls {
            for [a, b, base, height] in crate::rooms::render_sections(wall, &floor.walls) {
                let z = floor.metres() + base;
                let top = floor.metres() + height;
                let corners = wall.footprint(a, b);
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
        }
    }
    solids
}

/// Extents in projected metres, including wall thickness and actual level elevations.
pub fn extents(building: &Project) -> Option<([f32; 2], [f32; 2])> {
    let mut points = solids(building)
        .into_iter()
        .flat_map(|(_, _, corners)| corners)
        .map(project)
        .chain(
            building
                .levels
                .iter()
                .filter_map(|floor| {
                    floor
                        .slab
                        .as_ref()
                        .map(|s| (floor, floor.metres() - s.thickness_mm as f32 / 1000.))
                })
                .flat_map(|(floor, z)| {
                    floor.walls.iter().flat_map(move |w| {
                        [w.a, w.b].map(|[x, y]| project([x as f32 / 10., y as f32 / 10., z]))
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
    window: &mut Window,
    floor: &crate::model::Level,
    origin: Point<Pixels>,
    scale: f32,
    active: bool,
) {
    let Some(slab) = &floor.slab else { return };
    let z = floor.metres();
    let bottom = z - slab.thickness_mm as f32 / 1000.;
    let at = |[x, y]: [f64; 2], h: f32| {
        let [u, v] = project([x as f32 / 10., y as f32 / 10., h]);
        origin + point(px(u * scale), px(v * scale))
    };
    let rooms = crate::rooms::detect(&floor.walls);
    let mut surface = PathBuilder::fill();
    for room in rooms {
        for ring in room.rings {
            surface.move_to(at(ring[0], z));
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                surface.line_to(at(b, z));
                if b[0] - a[0] + b[1] - a[1] <= 0. {
                    continue;
                }
                let mut edge = PathBuilder::fill();
                edge.move_to(at(a, z));
                edge.line_to(at(a, bottom));
                edge.line_to(at(b, bottom));
                edge.line_to(at(b, z));
                edge.close();
                if let Ok(path) = edge.build() {
                    window.paint_path(path, rgb(0x677787));
                }
            }
            surface.close();
        }
    }
    if let Ok(path) = surface.build() {
        window.paint_path(path, rgb(if active { 0xb6c3ca } else { 0x8798a9 }));
    }
}

pub fn paint(
    window: &mut Window,
    origin: Point<Pixels>,
    scale: f32,
    building: &Project,
    active: usize,
) {
    let mut solids = solids(building);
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
            );
            last = Some(level);
        }
        let pts = corners.map(|p| {
            let [u, v] = project(p);
            origin + point(px(u * scale), px(v * scale))
        });
        let palette = if level == active {
            [0x478b92, 0x30636f, 0x8ee8d4]
        } else {
            [0x73879e, 0x48596d, 0xb4c6da]
        };
        for ([a, b, c, d], color) in [[0, 1, 4, 3], [1, 2, 5, 4], [3, 4, 5, 6]]
            .into_iter()
            .zip(palette)
        {
            let mut path = PathBuilder::fill();
            path.move_to(pts[a]);
            for i in [b, c, d] {
                path.line_to(pts[i]);
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(color));
            }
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
    assert!(extents(&plan.project).is_none());
    plan.project
        .append_wall(0, Wall::between([0, 0], [40, 0]).unwrap());
    let (min, max) = extents(&plan.project).unwrap();
    plan.project.shift(0, -1200);
    plan.add_level(true);
    plan.project.shift(1, 500);
    let (bottom, top) = extents(&plan.project).unwrap();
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
    assert_eq!(solids(&project).len(), 11);
    let (min, max) = extents(&project).unwrap();
    assert!(min[0] < -9. && max[0] > 8.);
    let total = project.levels[0]
        .walls
        .iter()
        .map(|w| w.net_volume())
        .sum::<f32>();
    assert!((total - 27.030).abs() < 0.001);
}
