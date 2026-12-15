//! Isolated rectangular pads. The top face is on the level plane.
use crate::model::{Level, Project, XY};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Footing {
    pub id: u64,
    pub center: XY,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<u64>,
    pub width: u16,
    pub depth: u16,
    pub thickness: u16,
}

impl Footing {
    pub fn at(l: &Level, center: XY) -> Self {
        let column = l.columns.iter().find(|c| c.center == center);
        Self {
            id: 0,
            center,
            host: column.map(|c| c.id),
            width: 1500,
            depth: 1500,
            thickness: 450,
        }
    }
    pub fn bottom(self) -> f32 {
        -(self.thickness as f32) / 1000.
    }
    pub fn footprint(self) -> [[f32; 2]; 4] {
        let [x, y] = self.center.map(|x| x as f32 / 10.);
        let a = self.width as f32 / 2000.;
        let b = self.depth as f32 / 2000.;
        [
            [x - a, y - b],
            [x + a, y - b],
            [x + a, y + b],
            [x - a, y + b],
        ]
    }
    pub fn volume(self) -> f64 {
        self.width as f64 * self.depth as f64 * self.thickness as f64 / 1e9
    }
    pub fn contains(self, pos: [f32; 2]) -> bool {
        [self.width, self.depth]
            .into_iter()
            .enumerate()
            .all(|(i, size)| (self.center[i] as f32 - pos[i]).abs() <= size as f32 / 200.)
    }
    fn overlaps(self, other: Self) -> bool {
        self.center[0].abs_diff(other.center[0]).saturating_mul(200)
            < u32::from(self.width) + u32::from(other.width)
            && self.center[1].abs_diff(other.center[1]).saturating_mul(200)
                < u32::from(self.depth) + u32::from(other.depth)
    }
}
impl Level {
    pub fn fits_pad(&self, pad: Footing, except: Option<usize>) -> bool {
        pad.center.iter().all(|v| v.unsigned_abs() <= 100000)
            && (200..=10000).contains(&pad.width)
            && (200..=10000).contains(&pad.depth)
            && (100..=3000).contains(&pad.thickness)
            && self
                .footings
                .iter()
                .enumerate()
                .all(|(i, f)| Some(i) == except || !pad.overlaps(*f))
    }
    pub fn valid_footing(&self, pad: Footing, except: Option<usize>) -> bool {
        self.fits_pad(pad, except)
            && pad.host.is_none_or(|id| {
                self.columns
                    .iter()
                    .any(|c| c.id == id && c.center == pad.center)
            })
    }
    pub fn can_move_pad_with(&self, id: u64, center: XY) -> bool {
        self.footings
            .iter()
            .enumerate()
            .filter(|(_, f)| f.host == Some(id))
            .all(|(i, f)| self.fits_pad(Footing { center, ..*f }, Some(i)))
    }
    pub fn move_column(&mut self, index: usize, center: XY) {
        let id = self.columns[index].id;
        if self.can_move_pad_with(id, center)
            && self.fits_column(
                crate::columns::Column {
                    center,
                    ..self.columns[index]
                },
                Some(index),
            )
        {
            self.columns[index].center = center;
            for f in &mut self.footings {
                if f.host == Some(id) {
                    f.center = center;
                }
            }
        }
    }
    pub fn remove_column(&mut self, index: usize) {
        let c = self.columns.remove(index);
        self.beams.retain(|b| !b.supports.contains(&c.id));
        for f in &mut self.footings {
            if f.host == Some(c.id) {
                f.host = None;
            }
        }
    }
}
impl Project {
    pub fn footing_schedule(&self) -> String {
        let mut out = String::from(
            "FootingID,Level,ColumnID,X_mm,Y_mm,Width_mm,Depth_mm,Thickness_mm,Top_mm,Bottom_mm,Volume_m3\n",
        );
        for (i, l, suffix) in self.schedule_levels(&mut out) {
            for f in &l.footings {
                writeln!(
                    out,
                    "{},{},{},{},{},{},{},{},{},{},{:.4}{}",
                    f.id,
                    i + 1,
                    f.host.map(|v| v.to_string()).unwrap_or_default(),
                    f.center[0] * 100,
                    f.center[1] * 100,
                    f.width,
                    f.depth,
                    f.thickness,
                    l.elevation_mm,
                    l.elevation_mm - i32::from(f.thickness),
                    f.volume(),
                    suffix
                )
                .unwrap();
            }
        }
        out
    }
}
