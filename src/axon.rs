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
            let mut x = wall.a[0].min(wall.b[0]) as f32 / 10.;
            let mut y = wall.a[1].min(wall.b[1]) as f32 / 10.;
            let width = wall.width as f32 / 1000.;
            let horizontal = wall.a[1] == wall.b[1];
            if horizontal {
                y -= width / 2.;
            } else {
                x -= width / 2.;
            }
            for [a, b, base, height] in wall.sections() {
                let z = floor.metres() + base;
                let top = floor.metres() + height;
                let right = x + if horizontal { b } else { width };
                let back = y + if horizontal { width } else { b };
                let x = x + if horizontal { a } else { 0. };
                let y = y + if horizontal { 0. } else { a };
                solids.push((
                    x + right - y - back + z + top,
                    level,
                    [
                        [x, y, z],
                        [right, y, z],
                        [right, back, z],
                        [x, y, top],
                        [right, y, top],
                        [right, back, top],
                        [x, back, top],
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
        .map(project);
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

pub fn paint(
    window: &mut Window,
    origin: Point<Pixels>,
    scale: f32,
    building: &Project,
    active: usize,
) {
    let mut solids = solids(building);
    solids.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, level, corners) in solids {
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
