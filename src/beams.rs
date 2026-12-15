//! Horizontal beams reference their supports by persistent column ID.
use crate::model::{Level, Project, Wall};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beam {
    pub id: u64,
    pub supports: [u64; 2],
    pub width: u16,
    pub depth: u16,
}

pub struct Span {
    pub axis: Wall,
    pub top: u16,
    pub depth: u16,
}
impl Span {
    pub fn footprint(&self) -> [[f32; 2]; 4] {
        self.axis.footprint(0., self.axis.length())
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

impl Beam {
    pub fn new(a: u64, b: u64) -> Self {
        Self {
            id: 0,
            supports: [a, b],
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
        if !(100..=2000).contains(&self.width) || !(100..=2000.min(top)).contains(&self.depth) {
            return None;
        }
        let mut axis = Wall::between(a.center, b.center)?;
        axis.width = self.width;
        Some(Span {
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
            "BeamID,Level,StartColumnID,EndColumnID,Span_m,Width_mm,Depth_mm,Bottom_mm,Top_mm,GrossVolume_m3\n",
        );
        for (i, l, suffix) in self.schedule_levels(&mut out) {
            for (b, span) in l.spans() {
                let top = l.elevation_mm + i32::from(span.top);
                writeln!(
                    out,
                    "{},{},{},{},{:.3},{},{},{},{},{:.4}{}",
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
                    suffix
                )
                .unwrap();
            }
        }
        out
    }
}
