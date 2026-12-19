//! A roof is the lower envelope of its slope-defining boundary planes.
//! All consumers use the same convex panels in level-relative metres.
use crate::model::XY;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Form {
    Hip,
    GableX,
    GableY,
    ShedX,
    ShedY,
    Flat,
}
impl Form {
    pub const ALL: [Self; 6] = [
        Self::Hip,
        Self::GableX,
        Self::GableY,
        Self::ShedX,
        Self::ShedY,
        Self::Flat,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Hip => "Hip",
            Self::GableX => "Gable · ridge X",
            Self::GableY => "Gable · ridge Y",
            Self::ShedX => "Shed · rise X",
            Self::ShedY => "Shed · rise Y",
            Self::Flat => "Flat",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Roof {
    pub id: u64,
    pub min: XY,
    pub max: XY,
    pub form: Form,
    pub pitch: u16,
    pub overhang: u16,
    pub thickness: u16,
    pub base: i32,
}
impl Default for Roof {
    fn default() -> Self {
        Self {
            id: 0,
            min: [0; 2],
            max: [0; 2],
            form: Form::Hip,
            pitch: 30,
            overhang: 450,
            thickness: 200,
            base: 3000,
        }
    }
}
pub type Pt = [f64; 2];
#[derive(Clone)]
pub struct Panel {
    pub ring: Vec<Pt>,
    plane: [f64; 3],
    pub thickness: f64,
}
impl Panel {
    pub fn z(&self, [x, y]: Pt) -> f64 {
        self.plane[0] * x + self.plane[1] * y + self.plane[2]
    }
    pub fn vertices(&self) -> Vec<[f64; 3]> {
        [0., self.thickness]
            .into_iter()
            .flat_map(|h| self.ring.iter().map(move |&p| [p[0], p[1], self.z(p) + h]))
            .collect()
    }
}

pub fn clip(ring: &[Pt], distance: impl Fn(Pt) -> f64) -> Vec<Pt> {
    let Some(mut a) = ring.last().copied() else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut da = distance(a);
    for &b in ring {
        let db = distance(b);
        if (da < -1e-9 && db > 1e-9) || (da > 1e-9 && db < -1e-9) {
            let t = da / (da - db);
            out.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]);
        }
        if db >= -1e-9 {
            out.push(b);
        }
        a = b;
        da = db;
    }
    out
}
impl Roof {
    pub fn between(mut self, a: XY, b: XY) -> Self {
        self.min = [0, 1].map(|i| a[i].min(b[i]));
        self.max = [0, 1].map(|i| a[i].max(b[i]));
        self
    }
    pub fn valid(self) -> bool {
        (1..=75).contains(&self.pitch)
            && self.overhang <= 5000
            && (50..=1500).contains(&self.thickness)
            && (-20000..=100000).contains(&self.base)
            && (0..2).all(|i| {
                self.min[i] >= -10_000_000
                    && self.max[i] <= 10_000_000
                    && i64::from(self.max[i]) - i64::from(self.min[i]) >= 500
            })
    }
    pub fn bounds(self) -> [Pt; 2] {
        let extra = f64::from(self.overhang);
        [
            self.min.map(|v| (f64::from(v) - extra) / 1000.),
            self.max.map(|v| (f64::from(v) + extra) / 1000.),
        ]
    }
    pub fn panels(self) -> Vec<Panel> {
        use Form::*;
        let [[x, y], [u, v]] = self.bounds();
        let s = f64::from(self.pitch).to_radians().tan();
        let base = f64::from(self.base) / 1000.;
        let z = base - s * f64::from(self.overhang) / 1000.;
        let planes = [
            [s, 0., z - s * x],
            [-s, 0., z + s * u],
            [0., s, z - s * y],
            [0., -s, z + s * v],
            [0., 0., base],
        ];
        let indices: &[usize] = match self.form {
            Hip => &[0, 1, 2, 3],
            GableX => &[2, 3],
            GableY => &[0, 1],
            ShedX => &[0],
            ShedY => &[2],
            Flat => &[4],
        };
        let mut panels = vec![];
        for &i in indices {
            let mut p = Panel {
                ring: vec![[x, y], [u, y], [u, v], [x, v]],
                plane: planes[i],
                thickness: f64::from(self.thickness) / 1000.,
            };
            for &j in indices {
                if i != j {
                    let [a, b, c] = planes[j];
                    p.ring = clip(&p.ring, |q| a * q[0] + b * q[1] + c - p.z(q));
                }
            }
            if p.ring.len() >= 3 {
                panels.push(p);
            }
        }
        panels
    }
    pub fn area(self) -> f64 {
        let [[x, y], [u, v]] = self.bounds();
        let slope = if self.form == Form::Flat {
            0.
        } else {
            f64::from(self.pitch).to_radians()
        };
        (u - x) * (v - y) / slope.cos()
    }
    pub fn volume(self) -> f64 {
        let [[x, y], [u, v]] = self.bounds();
        (u - x) * (v - y) * f64::from(self.thickness) / 1000.
    }
    pub fn hit(self, p: [f32; 2], tolerance: f32) -> bool {
        let p = glam::DVec2::from_array(p.map(|v| f64::from(v) / 1000.));
        self.panels().iter().any(|f| {
            f.ring
                .iter()
                .zip(f.ring.iter().cycle().skip(1))
                .any(|(&a, &b)| {
                    let a = glam::DVec2::from_array(a);
                    let d = glam::DVec2::from_array(b) - a;
                    p.distance(a + d * ((p - a).dot(d) / d.length_squared()).clamp(0., 1.))
                        <= f64::from(tolerance)
                })
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roof_panels_cover_each_footprint_exactly_once() {
        for (form, count) in Form::ALL.into_iter().zip([4, 2, 2, 1, 1, 1]) {
            for max in [[8000, 8000], [11000, 8000], [8000, 12000]] {
                let r = Roof {
                    form,
                    ..Default::default()
                }
                .between([0, 0], max);
                let panels = r.panels();
                assert_eq!(panels.len(), count);
                let mut area = 0.;
                for f in panels {
                    let mut projected = 0.;
                    for (a, b) in f.ring.iter().zip(f.ring.iter().cycle().skip(1)) {
                        assert_ne!(a, b);
                        projected += (a[0] * b[1] - a[1] * b[0]) / 2.;
                    }
                    assert!(projected > 0.);
                    area += projected;
                }
                let expected = (max[0] as f64 / 1000. + 0.9) * (max[1] as f64 / 1000. + 0.9);
                assert!((area - expected).abs() < 1e-8);
                assert!((area * 0.2 - r.volume()).abs() < 1e-8);
                assert!(
                    (r.area()
                        - expected
                            / if form == Form::Flat {
                                1.
                            } else {
                                30_f64.to_radians().cos()
                            })
                    .abs()
                        < 1e-8
                );
            }
        }
    }
    #[test]
    fn rejects_invalid_roof_dimensions() {
        let mut r = Roof::default().between([0, 0], [499, 600]);
        assert!(!r.valid());
        r.max[0] = 500;
        assert!(r.valid());
        r.pitch = 90;
        assert!(!r.valid());
    }
}
