//! Rectangular column instances. Centres use plan grid units, sizes use mm.
use crate::model::{Level, Project, XY};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Column {
    pub id: u64,
    pub center: XY,
    pub width: u16,
    pub depth: u16,
    pub height: u16,
    #[serde(default)]
    pub to_next: bool,
}
impl Default for Column {
    fn default() -> Self {
        Self {
            id: 0,
            center: [0, 0],
            width: 400,
            depth: 400,
            height: 3000,
            to_next: false,
        }
    }
}
impl Column {
    pub fn footprint(self) -> [[f32; 2]; 4] {
        let [x, y] = self.center.map(|n| f64::from(n) / 10.);
        let (u, v) = (f64::from(self.width) / 2000., f64::from(self.depth) / 2000.);
        [
            [x - u, y - v],
            [x + u, y - v],
            [x + u, y + v],
            [x - u, y + v],
        ]
        .map(|p| p.map(|x| x as f32))
    }
    pub fn volume(self) -> f64 {
        self.width as f64 * self.depth as f64 * self.height as f64 / 1e9
    }
    pub fn contains(self, p: [f32; 2], pad: f32) -> bool {
        [self.width, self.depth]
            .into_iter()
            .enumerate()
            .all(|(i, w)| (p[i] - self.center[i] as f32).abs() <= w as f32 / 200. + pad)
    }
    fn overlaps(self, other: Self) -> bool {
        self.center[0].abs_diff(other.center[0]).saturating_mul(200)
            < u32::from(self.width) + u32::from(other.width)
            && self.center[1].abs_diff(other.center[1]).saturating_mul(200)
                < u32::from(self.depth) + u32::from(other.depth)
    }
    pub fn valid(self) -> bool {
        self.center.iter().all(|x| x.unsigned_abs() <= 100000)
            && (100..=2000).contains(&self.width)
            && (100..=2000).contains(&self.depth)
            && (100..=20000).contains(&self.height)
    }
}
impl Level {
    pub fn fits_column(&self, c: Column, except: Option<usize>) -> bool {
        c.valid()
            && self
                .columns
                .iter()
                .enumerate()
                .all(|(i, o)| Some(i) == except || !c.overlaps(*o))
    }
}
impl Project {
    pub fn column_schedule(&self) -> String {
        let mut csv = String::from(
            "ColumnID,Level,X_mm,Y_mm,Base_mm,Top_mm,Width_mm,Depth_mm,Height_mm,TopConstraint,Volume_m3\n",
        );
        let levels = self.schedule_levels(&mut csv);
        for (i, l, suffix) in levels {
            for c in &l.columns {
                writeln!(
                    csv,
                    "{},{},{},{},{},{},{},{},{},{},{:.4}{}",
                    c.id,
                    i + 1,
                    c.center[0] * 100,
                    c.center[1] * 100,
                    l.elevation_mm,
                    l.elevation_mm + i32::from(c.height),
                    c.width,
                    c.depth,
                    c.height,
                    if c.to_next { "Next level" } else { "Fixed" },
                    c.volume(),
                    suffix
                )
                .unwrap();
            }
        }
        csv
    }
    pub fn column_gap(&self, level: usize) -> Option<u16> {
        let gap = self
            .levels
            .get(level + 1)?
            .elevation_mm
            .checked_sub(self.levels[level].elevation_mm)?;
        (100..=20000).contains(&gap).then_some(gap as u16)
    }
    pub fn grid_positions(&self) -> Result<Vec<XY>, &'static str> {
        grid_positions(self.grids.iter())
    }
}
pub fn grid_positions<'a>(
    grids: impl Iterator<Item = &'a crate::grids::Grid>,
) -> Result<Vec<XY>, &'static str> {
    let (ys, xs): (Vec<&crate::grids::Grid>, Vec<&crate::grids::Grid>) =
        grids.partition(|g| g.horizontal);
    if xs.is_empty() || ys.is_empty() {
        return Err("Add both horizontal and vertical grids first");
    }
    if xs.len().saturating_mul(ys.len()) > 400 {
        return Err("Select a smaller grid layout · maximum 400 intersections");
    }
    Ok(xs
        .iter()
        .flat_map(|x| ys.iter().map(move |y| [x.coordinate, y.coordinate]))
        .collect())
}
