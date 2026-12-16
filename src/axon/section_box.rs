//! X and Y are measured along rotated axes through the project origin.
//! Z remains the project elevation. The camera is independent of these axes.
use glam::{DMat2, DVec2};
use serde::{Deserialize, Serialize};

fn basis(angle: f32) -> DMat2 {
    match angle {
        0. => DMat2::IDENTITY,
        90. => DMat2::from_cols(DVec2::Y, -DVec2::X),
        180. => -DMat2::IDENTITY,
        -90. => DMat2::from_cols(-DVec2::Y, DVec2::X),
        _ => DMat2::from_angle(f64::from(angle).to_radians()),
    }
}
pub(super) fn transform(rotation: DMat2, [x, y, z]: [f32; 3]) -> [f32; 3] {
    let p = rotation * DVec2::new(x.into(), y.into());
    [p.x as f32, p.y as f32, z]
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionBox {
    #[serde(default)]
    pub angle: f32,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl SectionBox {
    pub fn valid(self) -> bool {
        (-180.0..=180.).contains(&self.angle)
            && (0..3).all(|i| {
                self.min[i] >= -20000.
                    && self.max[i] <= 20000.
                    && self.max[i] - self.min[i] >= 0.0005
            })
    }
    pub fn local_center(self) -> [f32; 3] {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) * 0.5)
    }
    pub fn world(self, point: [f32; 3]) -> [f32; 3] {
        transform(basis(self.angle), point)
    }
    pub fn center(self) -> [f32; 3] {
        self.world(self.local_center())
    }

    /// Preserve the physical centre and spans as the local axes change.
    pub fn rotated(self, degrees: f32) -> Option<Self> {
        if !degrees.is_finite() {
            return None;
        }
        let angle = normalize(degrees);
        if angle == self.angle {
            return Some(self);
        }
        let mut next = Self { angle, ..self };
        let center = transform(
            basis(angle).transpose() * basis(self.angle),
            self.local_center(),
        );
        for (i, c) in center.into_iter().take(2).enumerate() {
            let half = (self.max[i] - self.min[i]) / 2.;
            next.min[i] = c - half;
            next.max[i] = c + half;
        }
        next.valid().then_some(next)
    }
    pub fn around(
        project: &super::Project,
        ids: &std::collections::BTreeSet<u64>,
        degrees: f32,
    ) -> Option<Self> {
        let angle = normalize(degrees);
        let (lo, hi) = super::bounds(
            project,
            None,
            |id| ids.contains(&id),
            basis(angle).transpose(),
        )?;
        let pad = glam::Vec3::splat(0.1);
        let section = Self {
            angle,
            min: (lo - pad).to_array(),
            max: (hi + pad).to_array(),
        };
        section.valid().then_some(section)
    }
    pub(super) fn ring(self, vertices: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
        let rotation = basis(self.angle);
        let inverse = rotation.transpose();
        let mut points = vertices
            .into_iter()
            .map(|p| inverse * DVec2::from(p.map(f64::from)))
            .collect::<Vec<_>>();
        for k in 0..2 {
            for (edge, sign) in [(self.min[k], 1.), (self.max[k], -1.)] {
                let edge = f64::from(edge);
                let Some(mut a) = points.last().copied() else {
                    return Vec::new();
                };
                let mut out = Vec::with_capacity(points.len() + 2);
                for b in points {
                    let ad = (a[k] - edge) * sign;
                    let bd = (b[k] - edge) * sign;
                    if ad * bd < 0. {
                        let mut cut = a;
                        cut[k] = edge;
                        cut[1 - k] = a[1 - k] + (b[1 - k] - a[1 - k]) * (ad / (ad - bd));
                        out.push(cut);
                    }
                    if bd >= 0. {
                        out.push(b);
                    }
                    a = b;
                }
                points = out;
            }
        }
        if points.len() < 3 {
            return Vec::new();
        }
        let origin = points[0];
        let area = points
            .windows(2)
            .map(|p| (p[0] - origin).perp_dot(p[1] - origin))
            .sum::<f64>();
        if area.abs() < 1e-10 {
            return Vec::new();
        }
        points
            .into_iter()
            .map(|p| (rotation * p).as_vec2().to_array())
            .collect()
    }
}
fn normalize(degrees: f32) -> f32 {
    let angle = degrees % 360.;
    if angle > 180. {
        angle - 360.
    } else if angle <= -180. {
        angle + 360.
    } else {
        angle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axon::{Orientation, Projection, View};

    #[test]
    fn rotated_slab_surface_and_picking_agree_on_the_cut_edge() {
        let model = crate::model::Project::load("examples/slab.json".as_ref()).unwrap();
        let section = SectionBox {
            angle: 0.,
            min: [1., 1.8, -0.2],
            max: [3., 2.2, -0.1],
        }
        .rotated(45.)
        .unwrap();
        for orientation in [Orientation::TOP, Orientation::BOTTOM] {
            let view = View {
                section: Some(section),
                orientation,
                only: None,
            };
            let proj = Projection::new(&model, view, |_| true);
            assert_eq!(
                proj.hits(orientation.screen([2.6, 2.6, -0.15]), 0.),
                vec![(0, 11)]
            );
            assert!(
                proj.hits(orientation.screen([2.6, 2., -0.15]), 0.)
                    .is_empty()
            );
        }
        assert!(
            !SectionBox {
                angle: 181.,
                ..section
            }
            .valid()
        );
    }

    #[test]
    fn slab_only_cut_has_caps_and_no_hits_outside_the_box() {
        let model = crate::model::Project::load("examples/slab.json".as_ref()).unwrap();
        let section = SectionBox {
            angle: 0.,
            min: [1., 1., -0.2],
            max: [2., 2., -0.1],
        };
        for orientation in [
            Orientation::TOP,
            Orientation::BOTTOM,
            Orientation::default(),
        ] {
            let view = View {
                section: Some(section),
                orientation,
                only: None,
            };
            let proj = Projection::new(&model, view, |_| true);
            assert_eq!(proj.all_ids(), std::collections::BTreeSet::from([11]));
            assert_eq!(
                proj.hits(orientation.screen(section.center()), 0.),
                vec![(0, 11)]
            );
            assert!(
                proj.hits(orientation.screen([4., 4., -0.15]), 0.)
                    .is_empty()
            );
        }
    }

    #[test]
    fn clipped_skew_member_has_eight_sides_and_two_cut_planes() {
        let mut members = Vec::new();
        let section = SectionBox {
            angle: 0.,
            min: [-1., -1., 1.],
            max: [1., 1., 2.],
        };
        super::super::push_solid(
            &mut members,
            0,
            1,
            View {
                section: Some(section),
                ..Default::default()
            },
            [[0., -1.5], [1.5, 0.], [0., 1.5], [-1.5, 0.]],
            0.,
            3.,
        );
        assert_eq!(members[0].2.len(), 16);
        for [x, y, z] in &members[0].2 {
            assert!(x.abs() <= 1. && y.abs() <= 1. && (*z == 1. || *z == 2.));
        }
        let faces = super::super::visibility::ordered(&members);
        assert!(
            faces
                .iter()
                .any(|f| f.side.is_none() && f.vertices.len() == 8)
        );
        assert!(
            section
                .ring(vec![[1., 0.], [2., 0.], [2., 1.], [1., 1.]])
                .is_empty()
        );
    }
}
