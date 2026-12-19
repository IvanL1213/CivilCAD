//! Straight flights. Coordinates in mm, solid vertices in metres.
mod railings;
use crate::model::{Project, XY};
use glam::DVec2;
pub use railings::{Railing, Sides, Style};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stair {
    pub id: u64,
    pub start: XY,
    pub direction: XY,
    pub width: u16,
    pub going: u16,
    pub max_rise: u16,
    pub opening: bool,
    #[serde(default)]
    pub railing: Railing,
}
impl Default for Stair {
    fn default() -> Self {
        Self {
            id: 0,
            start: [0, 0],
            direction: [1, 0],
            width: 1100,
            going: 280,
            max_rise: 180,
            opening: true,
            railing: Railing {
                sides: Sides::Both,
                ..Default::default()
            },
        }
    }
}
pub struct Step {
    pub ring: [[f64; 2]; 4],
    pub base: f64,
    pub top: f64,
}
impl Stair {
    pub fn valid(self, gap: i32) -> bool {
        (300..=20000).contains(&gap)
            && (500..=5000).contains(&self.width)
            && (150..=500).contains(&self.going)
            && (100..=250).contains(&self.max_rise)
            && self.railing.valid()
            && self.direction != [0, 0]
            && self.start.iter().all(|x| x.unsigned_abs() <= 10_000_000)
    }
    pub fn count(self, gap: i32) -> i32 {
        ((gap + i32::from(self.max_rise) - 1) / i32::from(self.max_rise)).max(2)
    }
    pub fn length(self, gap: i32) -> f64 {
        f64::from(self.count(gap) - 1) * f64::from(self.going)
    }
    fn unit(self) -> DVec2 {
        DVec2::from_array(self.direction.map(f64::from)).normalize()
    }
    fn at(self, x: f64, y: f64) -> [f64; 2] {
        let u = self.unit();
        (DVec2::from_array(self.start.map(f64::from)) + u * x + u.perp() * y).to_array()
    }
    fn rect(self, a: f64, b: f64) -> [[f64; 2]; 4] {
        let h = f64::from(self.width) * 0.5;
        [self.at(a, -h), self.at(b, -h), self.at(b, h), self.at(a, h)]
    }
    pub fn footprint(self, gap: i32) -> [[f64; 2]; 4] {
        self.rect(0., self.length(gap))
    }
    pub fn hit(self, p: [f32; 2], gap: i32) -> bool {
        let d = DVec2::from_array(p.map(f64::from)) - DVec2::from_array(self.start.map(f64::from));
        (0.0..=self.length(gap)).contains(&d.dot(self.unit()))
            && d.dot(self.unit().perp()).abs() <= f64::from(self.width) * 0.5
    }
    pub fn steps(self, gap: i32) -> impl Iterator<Item = Step> {
        let n = self.count(gap);
        let rise = f64::from(gap) / 1000. / f64::from(n);
        let going = f64::from(self.going);
        (0..n - 1).map(move |i| Step {
            ring: self
                .rect(f64::from(i) * going, f64::from(i + 1) * going)
                .map(|p| p.map(|x| x / 1000.)),
            base: f64::from((i - 1).max(0)) * rise,
            top: f64::from(i + 1) * rise,
        })
    }
    pub fn lines(self, gap: i32) -> Vec<[[f64; 2]; 2]> {
        let end = self.length(gap);
        let h = f64::from(self.width) * 0.5;
        let mut lines = vec![];
        for i in 0..self.count(gap) {
            let x = f64::from(i) * f64::from(self.going);
            lines.push([self.at(x, -h), self.at(x, h)]);
        }
        let tip = end * 0.92;
        for sign in [-1., 1.] {
            lines.push([self.at(0., h * sign), self.at(end, h * sign)]);
            lines.push([
                self.at(tip, 0.),
                self.at(tip - end.min(1200.) * 0.20, h * 0.38 * sign),
            ]);
        }
        lines.push([self.at(end * 0.08, 0.), self.at(tip, 0.)]);
        lines.extend(self.rail_lines(gap));
        lines
    }
}
impl Project {
    pub fn flights(&self, i: usize) -> impl Iterator<Item = (Stair, i32)> + '_ {
        self.levels[i]
            .stairs
            .iter()
            .copied()
            .zip(std::iter::repeat(self.gap(i).unwrap_or_default()))
    }
    pub fn slab_rooms(&self, i: usize) -> Vec<crate::rooms::Room> {
        self.slab_geometry(i).0
    }
    pub fn slab_geometry(&self, i: usize) -> (Vec<crate::rooms::Room>, Vec<u64>) {
        let mut cuts = vec![];
        let mut rooms = crate::rooms::detect(&self.levels[i].walls);
        if i > 0 {
            for (s, gap) in self.flights(i - 1).filter(|(s, _)| s.opening) {
                for room in &mut rooms {
                    if room.cut_stair(s.footprint(gap)) {
                        cuts.push(s.id);
                        break;
                    }
                }
            }
        }
        (rooms, cuts)
    }
    pub fn slab_area(&self, i: usize) -> f64 {
        self.slab_rooms(i).iter().map(|r| r.area).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stair_openings_exclude_overlaps_edges_and_voids() {
        let mut p = Project::load(std::path::Path::new("examples/stairs.json")).unwrap();
        let s = p.levels[0].stairs[0];
        p.add_stair(0, s).unwrap();
        p.add_stair(
            0,
            Stair {
                start: [3500, 1000],
                ..s
            },
        )
        .unwrap();
        // This larger flight encloses the existing cut.
        p.add_stair(
            0,
            Stair {
                start: [-4500, 3000],
                width: 1400,
                going: 310,
                ..s
            },
        )
        .unwrap();
        assert_eq!(p.slab_geometry(1).1, vec![21]);
        let id = p
            .add_stair(
                0,
                Stair {
                    start: [-4500, -1500],
                    direction: [4, 3],
                    ..s
                },
            )
            .unwrap();
        assert_eq!(p.slab_geometry(1).1, vec![21, id]);
        assert!((p.slab_area(1) - (85.8 - 2. * 4.48 * 1.1)).abs() < 1e-7);
    }
    #[test]
    fn stair_constraints_reject_bad_projects() {
        let mut p = Project::load(std::path::Path::new("examples/stairs.json")).unwrap();
        assert!(!p.accepts_elevation(1, 200));
        assert!(p.add_stair(1, Stair::default()).is_none());
        p.levels[0].stairs[0].max_rise = 0;
        assert!(!p.valid());
        p.levels[0].stairs[0].max_rise = 180;
        p.levels[0].stairs[0].direction = [0, 0];
        assert!(!p.valid());
    }
}
