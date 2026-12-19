//! Horizontal beams reference their supports by persistent column ID.
use crate::columns::Column;
use crate::model::{Level, Project, Wall};
use glam::DVec2;
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beam {
    pub id: u64,
    pub supports: [u64; 2],
    /// Signed distance along the beam from each support face in 0.1 mm.
    #[serde(default, skip_serializing_if = "flush")]
    pub cutback_tenths_mm: [i32; 2],
    pub width: u16,
    pub depth: u16,
}

fn flush(ends: &[i32; 2]) -> bool {
    *ends == [0; 2]
}

pub const MAX_CUTBACK: i32 = 200_000;

pub struct Span {
    pub axis: Wall,
    corners: [[f32; 2]; 4],
    pub cut_length: Option<f64>,
    pub top: u16,
    pub depth: u16,
}
impl Span {
    pub fn footprint(&self) -> [[f32; 2]; 4] {
        self.corners
    }
    pub fn cut_volume(&self) -> Option<f64> {
        self.cut_length
            .map(|m| m * f64::from(self.axis.width) * f64::from(self.depth) / 1e6)
    }
    pub fn contains(&self, grid: [f32; 2], pad: f32) -> bool {
        let point = glam::Vec2::from_array(grid);
        let corners = self.corners.map(|p| glam::Vec2::from_array(p) * 1000.);
        corners
            .iter()
            .zip(corners.iter().cycle().skip(1))
            .all(|(&a, &b)| (b - a).perp_dot(point - a) >= -pad * (b - a).length())
    }
    pub fn heights(&self) -> [f32; 2] {
        [
            (self.top - self.depth) as f32 / 1000.,
            self.top as f32 / 1000.,
        ]
    }
    pub fn volume(&self) -> f64 {
        f64::from(self.axis.length()) * f64::from(self.axis.width) * f64::from(self.depth) / 1e6
    }
}

// The location line remains anchored to the centres. Intersect each long
// edge with the support face crossed by that line. Work in metres in f64
// until emitting vertices, including for unequal and skew supports.
fn joined(a: Column, b: Column, width: u16, ends: [i32; 2]) -> Option<([[f32; 2]; 4], f64)> {
    let center = |c: Column| DVec2::from_array(c.center.map(f64::from)) / 1000.;
    let delta = center(b) - center(a);
    let dir = delta.normalize();
    let half = dir.perp() * (f64::from(width) / 2000.);
    let end = |c: Column, travel: DVec2, offset: i32| {
        let gap = f64::from(offset) / 10000.;
        let extent = DVec2::new(c.width.into(), c.depth.into()) / 2000.;
        let distance = extent / travel.abs();
        let k = usize::from(distance.y < distance.x);
        let face = center(c)[k] + travel[k].signum() * extent[k];
        let hit = |side: DVec2| {
            let pt = center(c) + side;
            pt + travel * ((face - pt[k]) / travel[k] + gap)
        };
        (hit(-half), hit(half), distance[k] + gap)
    };
    let (al, ar, start) = end(a, dir, ends[0]);
    let (bl, br, finish) = end(b, -dir, ends[1]);
    // Touching supports or crossed end cuts cannot form a solid. Keep the
    // original editable member and surface the conflict in model review.
    if (bl - al).dot(dir) < 0.0005 || (br - ar).dot(dir) < 0.0005 {
        return None;
    }
    Some((
        [al, bl, br, ar].map(|v| v.as_vec2().to_array()),
        delta.length() - start - finish,
    ))
}

impl Beam {
    pub fn new(a: u64, b: u64) -> Self {
        Self {
            id: 0,
            supports: [a, b],
            cutback_tenths_mm: [0; 2],
            width: 300,
            depth: 500,
        }
    }
    pub fn pair(self) -> [u64; 2] {
        let [a, b] = self.supports;
        [a.min(b), a.max(b)]
    }
    pub fn span(self, l: &Level) -> Option<Span> {
        let [a, b] = self
            .supports
            .map(|id| l.columns.iter().find(|c| c.id == id));
        let (a, b) = (a?, b?);
        let top = a.height.min(b.height);
        if self
            .cutback_tenths_mm
            .iter()
            .any(|v| !(-MAX_CUTBACK..=MAX_CUTBACK).contains(v))
            || !(100..=2000).contains(&self.width)
            || !(100..=2000.min(top)).contains(&self.depth)
        {
            return None;
        }
        let mut axis = Wall::between(a.center, b.center)?;
        axis.width = self.width;
        let (corners, cut_length) = match joined(*a, *b, self.width, self.cutback_tenths_mm) {
            Some((points, m)) => (points, Some(m)),
            None => (axis.footprint(0., axis.length()), None),
        };
        Some(Span {
            corners,
            cut_length,
            axis,
            top,
            depth: self.depth,
        })
    }
}

impl Level {
    pub fn spans(&self) -> impl Iterator<Item = (Beam, Span)> + '_ {
        self.beams.iter().filter_map(|b| Some((*b, b.span(self)?)))
    }
    pub fn min_column_height(&self, id: u64) -> u16 {
        self.beams
            .iter()
            .filter(|b| b.supports.contains(&id))
            .map(|b| b.depth)
            .max()
            .unwrap_or(100)
    }
    pub fn adjacent_pairs(&self) -> Vec<[u64; 2]> {
        let mut cols = self.columns.iter().collect::<Vec<_>>();
        let mut pairs = vec![];
        for axis in 0..2 {
            cols.sort_by_key(|c| (c.center[axis], c.center[1 - axis]));
            for pair in cols.windows(2) {
                if pair[0].center[axis] == pair[1].center[axis] {
                    pairs.push([pair[0].id, pair[1].id]);
                }
            }
        }
        pairs
    }
}
impl Project {
    pub fn beam_schedule(&self) -> String {
        let mut out = String::from(
            "BeamID,Level,StartColumnID,EndColumnID,Span_m,Width_mm,Depth_mm,Bottom_mm,Top_mm,GrossVolume_m3,CutLength_m,CutVolume_m3,StartCutback_mm,EndCutback_mm\n",
        );
        for (i, l, suffix) in self.schedule_levels(&mut out) {
            for (b, span) in l.spans() {
                let top = l.elevation_mm + i32::from(span.top);
                writeln!(
                    out,
                    "{},{},{},{},{:.3},{},{},{},{},{:.4},{},{},{:.1},{:.1}{}",
                    b.id,
                    i + 1,
                    b.supports[0],
                    b.supports[1],
                    span.axis.length(),
                    b.width,
                    b.depth,
                    top - i32::from(b.depth),
                    top,
                    span.volume(),
                    span.cut_length
                        .map(|m| format!("{m:.4}"))
                        .unwrap_or_default(),
                    span.cut_volume()
                        .map(|v| format!("{v:.4}"))
                        .unwrap_or_default(),
                    f64::from(b.cutback_tenths_mm[0]) / 10.,
                    f64::from(b.cutback_tenths_mm[1]) / 10.,
                    suffix
                )
                .unwrap();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skew_cuts_follow_different_faces_and_reversed_supports() {
        let mut project = Project::load("examples/frame.json".as_ref()).unwrap();
        let l = &mut project.levels[0];
        l.columns[0].center = [-4000, -4000];
        l.columns[1].center = [0, 0];
        l.columns[1].width = 600;
        l.columns[1].depth = 400;
        let s = Beam::new(1, 2).span(l).unwrap();
        let reversed = Beam::new(2, 1).span(l).unwrap();
        let [a, b, c, d] = s.footprint();
        assert_eq!(reversed.footprint(), [c, d, a, b]);
        assert_eq!([a[0], d[0]], [-3.8; 2]);
        assert_eq!([b[1], c[1]], [-0.2; 2]);
        assert!(s.contains([-2000., -2000.], 0.));
        assert!(!s.contains([-3900., -3900.], 0.));
        assert!(!s.contains([0., 0.], 0.));
        let area: f64 = s
            .footprint()
            .windows(2)
            .map(|p| {
                let u = DVec2::from(p[0].map(f64::from)) - DVec2::from(a.map(f64::from));
                let v = DVec2::from(p[1].map(f64::from)) - DVec2::from(a.map(f64::from));
                u.perp_dot(v) / 2.
            })
            .sum();
        assert!((area * 0.5 - s.cut_volume().unwrap()).abs() < 1e-6);
        assert!((s.cut_length.unwrap() - 3.6 * std::f64::consts::SQRT_2).abs() < 1e-10);
    }

    #[test]
    fn copied_beams_preserve_signed_offsets_and_invalid_values_are_rejected() {
        let mut plan = crate::model::Plan {
            project: Project::load("examples/beam-ends.json".as_ref()).unwrap(),
            ..Default::default()
        };
        plan.add_level(true);
        let base = &plan.project.levels[0];
        let copy = &plan.project.levels[1];
        assert_eq!(copy.beams.len(), 2);
        for (a, b) in base.beams.iter().zip(&copy.beams) {
            assert_ne!(a.supports, b.supports);
            assert_eq!(a.cutback_tenths_mm, b.cutback_tenths_mm);
            assert_eq!(
                a.span(base).unwrap().footprint(),
                b.span(copy).unwrap().footprint()
            );
        }
        assert!(plan.project.valid());
        plan.project.levels[1].beams[0].cutback_tenths_mm[1] = i32::MIN;
        assert!(!plan.project.valid());
    }

    #[test]
    fn touching_supports_report_conflict_until_moved() {
        let mut p = Project::load("examples/frame.json".as_ref()).unwrap();
        p.levels[0].columns[0].center = [-400, -3000];
        assert!(p.valid());
        assert!(p.review_csv().contains("B8 has no clear span"));
        assert!(
            p.beam_schedule()
                .contains("8,1,1,2,0.400,300,500,3100,3600,0.0600,,")
        );
        p.levels[0].columns[0].center = [-500, -3000];
        assert!(!p.review_csv().contains("B8 has no clear span"));
        assert!(
            p.beam_schedule()
                .contains("8,1,1,2,0.500,300,500,3100,3600,0.0750,0.1000,0.0150")
        );
    }
}
