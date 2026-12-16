//! World-space limits, applied before the camera transform.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl SectionBox {
    pub fn valid(self) -> bool {
        (0..3).all(|i| {
            self.min[i] >= -20000. && self.max[i] <= 20000. && self.max[i] - self.min[i] >= 0.0005
        })
    }
    pub fn center(self) -> [f32; 3] {
        std::array::from_fn(|i| (self.min[i] + self.max[i]) * 0.5)
    }
    pub fn around(project: &super::Project, ids: &std::collections::BTreeSet<u64>) -> Option<Self> {
        let (lo, hi) = super::bounds(project, None, |id| ids.contains(&id))?;
        let pad = glam::Vec3::splat(0.1);
        Some(Self {
            min: (lo - pad).to_array(),
            max: (hi + pad).to_array(),
        })
    }
    pub(super) fn ring(self, mut points: Vec<[f32; 2]>) -> Vec<[f32; 2]> {
        for k in 0..2 {
            for (edge, sign) in [(self.min[k], 1.), (self.max[k], -1.)] {
                let Some(mut a) = points.last().copied() else {
                    return points;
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
        let origin = glam::DVec2::from(points[0].map(f64::from));
        let area = points
            .windows(2)
            .map(|edge| {
                let a = glam::DVec2::from(edge[0].map(f64::from)) - origin;
                let b = glam::DVec2::from(edge[1].map(f64::from)) - origin;
                a.perp_dot(b)
            })
            .sum::<f64>();
        if area.abs() < 1e-10 {
            points.clear();
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axon::{Orientation, Projection, View};

    #[test]
    fn slab_only_cut_has_caps_and_no_hits_outside_the_box() {
        let model = crate::model::Project::load("examples/slab.json".as_ref()).unwrap();
        let section = SectionBox {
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
