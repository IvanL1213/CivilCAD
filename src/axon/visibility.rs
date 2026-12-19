//! Back-to-front ordering in camera-aligned coordinates. A long member
//! may pass both behind and in front of another, so sort polygon fragments.
use super::Solid;
use glam::DVec3;

// Yaw is already applied to the vertices. Only the signs of the
// facing tests matter for vertical sides and horizontal tops.
#[cfg(test)]
const EYE: DVec3 = DVec3::new(1., -1., 1.);
const EPS: f64 = 1e-6;
pub(super) struct Face {
    pub vertices: Vec<DVec3>,
    normal: DVec3,
    pub shade: usize,
    pub side: Option<usize>,
    pub source: usize,
}
impl Face {
    fn new(source: usize, vertices: Vec<DVec3>, side: Option<usize>, eye: DVec3) -> Option<Self> {
        let normal = vertices[1..]
            .windows(2)
            .map(|v| (v[0] - vertices[0]).cross(v[1] - vertices[0]))
            .sum::<DVec3>()
            .normalize_or_zero();
        let dot = normal.dot(eye);
        if dot <= 1e-10 {
            return None;
        }
        Some(Self {
            vertices,
            source,
            normal,
            side,
            shade: if normal.z < -0.0001 {
                3
            } else if normal.z > 0.0001 && normal.z < 0.99999 {
                match normal.dot(DVec3::new(-0.4, -0.65, 0.7)) {
                    n if n > 0.85 => 2,
                    n if n > 0.6 => 4,
                    n if n > 0.4 => 1,
                    _ => 3,
                }
            } else {
                side.map_or(2, |_| usize::from(normal.x + normal.y > 0.))
            },
        })
    }
    fn split(
        self,
        n: DVec3,
        at: DVec3,
        back: &mut Vec<Self>,
        same: &mut Vec<Self>,
        front: &mut Vec<Self>,
    ) {
        let dist = |v: DVec3| (v - at).dot(n);
        let behind = self.vertices.iter().any(|&v| dist(v) < -EPS);
        let ahead = self.vertices.iter().any(|&v| dist(v) > EPS);
        match (behind, ahead) {
            (false, false) => same.push(self),
            (false, true) => front.push(self),
            (true, false) => back.push(self),
            (true, true) => {
                let mut near = Vec::new();
                let mut far = Vec::new();
                let mut a = *self.vertices.last().unwrap();
                for b in self.vertices {
                    let (da, db) = (dist(a), dist(b));
                    if (da < -EPS && db > EPS) || (da > EPS && db < -EPS) {
                        let cut = a.lerp(b, da / (da - db));
                        near.push(cut);
                        far.push(cut);
                    }
                    if db >= -EPS {
                        near.push(b)
                    }
                    if db <= EPS {
                        far.push(b)
                    }
                    a = b;
                }
                back.push(Self {
                    vertices: far,
                    ..self
                });
                front.push(Self {
                    vertices: near,
                    ..self
                });
            }
        }
    }
}

pub(super) fn surface(vertices: &[[f32; 3]], side: Option<usize>) -> Vec<[f32; 3]> {
    let n = vertices.len() / 2;
    if let Some(i) = side {
        if i == n {
            return vertices[..n].iter().rev().copied().collect();
        }
        let j = (i + 1) % n;
        vec![vertices[i], vertices[j], vertices[j + n], vertices[i + n]]
    } else {
        vertices[n..].to_vec()
    }
}
#[cfg(test)]
pub(super) fn ordered(solids: &[Solid]) -> Vec<Face> {
    ordered_from(solids, EYE)
}
pub(super) fn ordered_from(solids: &[Solid], eye: DVec3) -> Vec<Face> {
    let mut faces = Vec::with_capacity(3 * solids.len());
    for (source, (_, _, corners)) in solids.iter().enumerate() {
        for side in (0..=corners.len() / 2).map(Some).chain([None]) {
            let vertices = surface(corners, side)
                .into_iter()
                .map(|v| DVec3::from(v.map(f64::from)))
                .collect();
            if let Some(face) = Face::new(source, vertices, side, eye) {
                faces.push(face);
            }
        }
    }
    let mut ordered = Vec::with_capacity(faces.len());
    // Explicit stack avoids recursion limits for long rows of coplanar members.
    let mut work = vec![(faces, false)];
    while let Some((mut group, ready)) = work.pop() {
        if ready || group.len() < 2 {
            ordered.extend(group);
            continue;
        }
        // Split on horizontal planes first. Coplanar tops stay intact even
        // when many vertical planes cross them at a beam-column junction.
        let middle = group.len() / 2;
        let index = group
            .iter()
            .enumerate()
            .filter(|(_, f)| f.shade == 2)
            .min_by_key(|(i, _)| i.abs_diff(middle))
            .map_or(middle, |(i, _)| i);
        let pivot = group.swap_remove(index);
        let normal = pivot.normal;
        let at = pivot.vertices[0];
        let (mut back, mut same, mut front) = (vec![], vec![pivot], vec![]);
        for face in group {
            face.split(normal, at, &mut back, &mut same, &mut front);
        }
        if !front.is_empty() {
            work.push((front, false))
        }
        work.push((same, true));
        if !back.is_empty() {
            work.push((back, false))
        }
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axon::{View, solids};
    use crate::model::Project;
    use std::path::Path;

    // A ray through an interior point on a common top plane must see that
    // plane last, regardless of the order in which the members were created.
    #[test]
    fn oblique_ends_can_expose_three_sides_at_once() {
        let mut solids = Vec::new();
        super::super::push_solid(
            &mut solids,
            0,
            1,
            super::super::View::default(),
            [[0., 0.], [5., 0.], [7., 1.], [-2., 1.]],
            0.,
            1.,
        );
        let faces = ordered(&solids);
        assert_eq!(faces.iter().filter(|f| f.shade != 2).count(), 3);
        assert!(faces.iter().all(|f| f.normal.dot(EYE) > 0.));
    }
    #[test]
    fn end_caps_never_show_through_beam_column_joints() {
        let model = Project::load(Path::new("examples/frame.json")).unwrap();
        for turns in 0..4 {
            for (dx, dy) in [(0., 0.), (112.5, 20.), (-54., -53.), (81., 105.)] {
                let view = View {
                    orientation: crate::axon::Orientation::corner(turns).orbit(dx, dy),
                    only: None,
                    section: None,
                };
                let eye = DVec3::new(
                    1.,
                    -1.,
                    std::f64::consts::SQRT_2 * f64::from(view.orientation.pitch).to_radians().tan(),
                );
                let mut members = solids(&model, view);
                for _ in 0..2 {
                    let faces = ordered(&members);
                    for c in &model.levels[0].columns {
                        let [cx, cy] = c.center.map(|v| v as f64 / 1000.);
                        for dx in [-0.175, -0.075, 0.075, 0.175] {
                            for dy in [-0.275, -0.125, 0.125, 0.275] {
                                let [x, y] = view.rotate([(cx + dx) as f32, (cy + dy) as f32]);
                                let origin = DVec3::new(x as f64, y as f64, 3.6);
                                let visible = faces
                                    .iter()
                                    .rev()
                                    .find(|face| {
                                        let plane = face.vertices[0];
                                        let hit = origin
                                            + eye
                                                * ((plane - origin).dot(face.normal)
                                                    / eye.dot(face.normal));
                                        let mut signs = 0;
                                        for (&a, &b) in face
                                            .vertices
                                            .iter()
                                            .zip(face.vertices.iter().cycle().skip(1))
                                        {
                                            let d = (b - a).cross(hit - a).dot(face.normal);
                                            if d > EPS {
                                                signs |= 1
                                            }
                                            if d < -EPS {
                                                signs |= 2
                                            }
                                        }
                                        signs == 1 || signs == 2
                                    })
                                    .unwrap();
                                assert_eq!(visible.shade, 2, "turn {turns}, C{}, {dx} {dy}", c.id);
                            }
                        }
                    }
                    members.reverse();
                }
            }
        }
    }
}
