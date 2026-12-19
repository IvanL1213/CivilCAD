//! Project rail members after removing parts occluded by walls, slabs and cuts.
use super::*;
use glam::DVec3;

// Coordinates are page x, elevation, and depth toward the observer.
fn split(poly: &[DVec3], distance: impl Fn(DVec3) -> f64) -> (Vec<DVec3>, Vec<DVec3>) {
    let mut inside = vec![];
    let mut outside = vec![];
    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
        let da = distance(a);
        let db = distance(b);
        if (da < 0.) != (db < 0.) {
            let p = a.lerp(b, da / (da - db));
            inside.push(p);
            outside.push(p);
        }
        if db < 0. {
            outside.push(b);
        } else {
            inside.push(b);
        }
    }
    (inside, outside)
}
fn visible_parts(poly: Vec<DVec3>, geometry: &[Face]) -> Vec<Vec<DVec3>> {
    let mut parts = vec![poly];
    for f in geometry {
        let r = f.rect;
        let mut next = Vec::new();
        for mut p in parts {
            if p.iter().all(|q| q.x <= r.left.into())
                || p.iter().all(|q| q.x >= r.right.into())
                || p.iter().all(|q| q.y <= r.bottom.into())
                || p.iter().all(|q| q.y >= r.top.into())
                || p.iter().all(|q| q.z >= f.depth(q.x as f32) as f64 - 1e-6)
            {
                next.push(p);
                continue;
            }
            // Outside any one boundary, this face cannot obscure the fragment.
            for edge in 0..5 {
                let (inside, outside) = split(&p, |q| match edge {
                    0 => q.x - f64::from(r.left),
                    1 => f64::from(r.right) - q.x,
                    2 => q.y - f64::from(r.bottom),
                    3 => f64::from(r.top) - q.y,
                    _ => f64::from(f.depth(q.x as f32)) - q.z - 1e-6,
                });
                if outside.len() >= 3 {
                    next.push(outside);
                }
                if inside.len() < 3 {
                    break;
                }
                p = inside;
            }
        }
        parts = next;
        if parts.is_empty() {
            break;
        }
    }
    parts
}
pub(super) fn project(
    building: &Project,
    side: Direction,
    cut: Option<Section>,
    geometry: &[Face],
) -> Vec<Vec<[f32; 2]>> {
    let mut paths = vec![];
    let limit = cut.map(|c| side.project([c.coordinate as f32 / 1000.; 2])[1]);
    for (level, floor) in building.levels.iter().enumerate() {
        for (s, gap) in building.flights(level) {
            for hand in s.railing.sides.active() {
                for panel in s.rail_panels(gap, hand) {
                    let xy = |p: [f64; 2]| side.project(p.map(|v| v as f32));
                    let ring = if let Some(depth) = limit {
                        crate::roofs::clip(&panel.ring, |p| f64::from(depth - xy(p)[1]))
                    } else {
                        panel.ring.clone()
                    };
                    if ring.len() < 3 {
                        continue;
                    }
                    let vertex = |p, upper: bool| {
                        let [x, d] = xy(p);
                        let z = if upper { panel.top(p) } else { panel.bottom(p) };
                        DVec3::new(x.into(), z + f64::from(floor.metres()), d.into())
                    };
                    let mut add = |poly: Vec<DVec3>| {
                        let area = poly
                            .iter()
                            .zip(poly.iter().cycle().skip(1))
                            .map(|(a, b)| a.x * b.y - a.y * b.x)
                            .sum::<f64>();
                        if area <= 1e-10 {
                            return;
                        }
                        for piece in visible_parts(poly, geometry) {
                            paths.push(
                                piece
                                    .into_iter()
                                    .map(|p| [p.x as f32, p.y as f32])
                                    .collect(),
                            );
                        }
                    };
                    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        add(vec![
                            vertex(a, false),
                            vertex(b, false),
                            vertex(b, true),
                            vertex(a, true),
                        ]);
                    }
                    add(ring.iter().map(|&p| vertex(p, true)).collect());
                    add(ring.iter().rev().map(|&p| vertex(p, false)).collect());
                }
            }
        }
    }
    paths
}
