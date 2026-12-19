//! An EQ relationship is ordered by reference, independent of the direction
//! each individual dimension was drawn. The anchor is an index in that row.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Equality {
    pub spans: Vec<u64>,
    pub anchor: usize,
    #[serde(default)]
    pub display: DimensionLabel,
    #[serde(default)]
    pub witnesses: Witness,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Witness {
    #[default]
    Line,
    Tick,
    Hidden,
}
impl Level {
    /// Only shared references are interior. Match the actual anchor even
    /// when a span was drawn in reverse or the chain was picked out of order.
    pub fn witnesses(&self, d: Dimension) -> [Witness; 2] {
        let mut result = [Witness::Line; 2];
        let Some(group) = self.equality(d.id) else {
            return result;
        };
        for pair in group.spans.windows(2).filter(|pair| pair.contains(&d.id)) {
            let previous = pair[1] == d.id;
            let neighbour = pair[usize::from(!previous)];
            if let Some(other) = self.dimensions.iter().find(|o| o.id == neighbour) {
                for (i, anchor) in d.anchors.iter().enumerate() {
                    if other.anchors.contains(anchor) {
                        // Paint a coincident join just once. Offset dimensions
                        // still need their own marks on each dimension line.
                        let same_direction = other.anchors[1 - i] == *anchor;
                        let aligned = if same_direction {
                            other.offset == d.offset
                        } else {
                            other.offset == -d.offset
                        };
                        result[i] = if previous && aligned {
                            Witness::Hidden
                        } else {
                            group.witnesses
                        };
                    }
                }
            }
        }
        result
    }
}
const CONFLICT: &str = "EQ needs equal grid steps · Check the anchor or release EQ";

impl Equality {
    pub const DEFAULT_FORMULA: &'static str = "{n} x {gap} = {total} m";
    pub fn format(&self, pattern: &str, gap: f64) -> Result<String, &'static str> {
        if pattern.len() > 64 || !pattern.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
            return Err("Use up to 64 printable ASCII characters");
        }
        let n = self.spans.len();
        let total = gap * n as f64;
        let text = pattern
            .replace("{n}", &n.to_string())
            .replace("{gap}", &format!("{gap:.3}"))
            .replace("{total}", &format!("{total:.3}"))
            .replace("{gap_mm}", &format!("{:.0}", gap * 1000.))
            .replace("{total_mm}", &format!("{:.0}", total * 1000.));
        if text == pattern || text.contains(['{', '}']) {
            return Err("Use {n}, {gap}, {total}, {gap_mm} or {total_mm}");
        }
        Ok(text)
    }

    pub fn references(&self, l: &Level) -> Option<Vec<Anchor>> {
        if self.spans.len() < 2 || self.anchor > self.spans.len() {
            return None;
        }
        let endpoints = |id: &u64| {
            l.dimensions
                .iter()
                .find(|d| d.id == *id && d.locked_squared.is_none())
                .map(|d| d.anchors)
        };
        let mut first = endpoints(&self.spans[0])?;
        if endpoints(&self.spans[1])?.contains(&first[0]) {
            first.reverse();
        }
        let mut refs = first.to_vec();
        for id in &self.spans[1..] {
            let pair = endpoints(id)?;
            let i = pair.iter().position(|a| Some(a) == refs.last())?;
            refs.push(pair[1 - i]);
        }
        let mut hosts = HashSet::new();
        refs.iter()
            .all(|a| a.host().is_none_or(|id| hosts.insert(id)))
            .then_some(refs)
    }
    fn points(&self, l: &Level) -> Option<Vec<XY>> {
        self.references(l)?
            .iter()
            .map(|a| a.resolve(&l.walls))
            .collect()
    }
    pub(super) fn satisfied(&self, l: &Level) -> bool {
        let Some(points) = self.points(l) else {
            return false;
        };
        points[0] != points[1]
            && points
                .windows(3)
                .all(|w| (0..2).all(|k| w[0][k] + w[2][k] == 2 * w[1][k]))
    }
    fn solve(
        &self,
        l: &mut Level,
        old: &Level,
        moved: &mut HashSet<u64>,
    ) -> Result<(), &'static str> {
        let refs = self.references(l).ok_or(CONFLICT)?;
        let points = self.points(l).ok_or(CONFLICT)?;
        let original = self.points(old).ok_or(CONFLICT)?;
        let fixed = self.anchor;
        let driver = (0..points.len()).find(|&i| i != fixed && points[i] != original[i]);
        // Dragging the anchor translates the row. Dragging any other
        // reference changes the common step while the anchor stays put.
        let step = if let Some(i) = driver {
            let count = i as i64 - fixed as i64;
            let delta = [0, 1].map(|k| i64::from(points[i][k] - points[fixed][k]));
            if delta.iter().any(|v| v % count != 0) {
                return Err(CONFLICT);
            }
            delta.map(|v| v / count)
        } else {
            [0, 1].map(|k| i64::from(original[1][k] - original[0][k]))
        };
        if step == [0, 0] {
            return Err(CONFLICT);
        }
        for (i, a) in refs.iter().enumerate() {
            let target =
                [0, 1].map(|k| i64::from(points[fixed][k]) + step[k] * (i as i64 - fixed as i64));
            if target.iter().any(|v| v.abs() > 10_000_000) {
                return Err(CONFLICT);
            }
            let target = target.map(|v| v as i32);
            if target == points[i] {
                continue;
            }
            let id = a.host().ok_or(CONFLICT)?;
            if points[i] != original[i] || !moved.insert(id) {
                return Err(CONFLICT);
            }
            let w = l.walls.iter_mut().find(|w| w.id == id).ok_or(CONFLICT)?;
            *w = w
                .relocated([0, 1].map(|k| w.a[k] + target[k] - points[i][k]))
                .ok_or(CONFLICT)?;
        }
        if !self.satisfied(l) {
            return Err(CONFLICT);
        }
        Ok(())
    }
}

impl Level {
    pub fn equality(&self, id: u64) -> Option<&Equality> {
        self.equalities.iter().find(|g| g.spans.contains(&id))
    }
    pub fn valid_equalities(&self) -> bool {
        let mut used = HashSet::new();
        self.equalities.iter().all(|g| {
            g.spans.iter().all(|id| used.insert(*id))
                && g.satisfied(self)
                && g.formula.as_ref().is_none_or(|f| g.format(f, 1.).is_ok())
        })
    }
    pub fn prune_equalities(&mut self) {
        self.equalities.retain(|g| {
            g.spans
                .iter()
                .all(|id| self.dimensions.iter().any(|d| d.id == *id))
        });
    }
    pub(super) fn resolve_equalities(
        &mut self,
        old: &Level,
        moved: &mut HashSet<u64>,
    ) -> Result<bool, &'static str> {
        let mut changed = false;
        for i in 0..self.equalities.len() {
            if !self.equalities[i].satisfied(self) {
                self.equalities[i].clone().solve(self, old, moved)?;
                changed = true;
            }
        }
        Ok(changed)
    }
}

impl Project {
    pub(super) fn resize_equality(
        &self,
        level: usize,
        group: &Equality,
        mm: u32,
    ) -> Result<Vec<Wall>, String> {
        let old = &self.levels[level];
        let refs = group.references(old).ok_or(CONFLICT)?;
        let points = group.points(old).ok_or(CONFLICT)?;
        let i = group.anchor;
        let j = if i == 0 { 1 } else { i - 1 };
        let step = Wall::between(points[i], points[j])
            .ok_or(CONFLICT)?
            .grid_vector(mm)?;
        let id = refs[j]
            .host()
            .ok_or("Choose the fixed point as EQ anchor")?;
        let mut trial = self.clone();
        let l = &mut trial.levels[level];
        let w = l.walls.iter_mut().find(|w| w.id == id).ok_or(CONFLICT)?;
        *w = w
            .relocated([0, 1].map(|k| w.a[k] + points[i][k] + step[k] - points[j][k]))
            .ok_or(CONFLICT)?;
        l.resolve_spacing(old)?;
        let next = group.points(l).ok_or(CONFLICT)?;
        let driver = l.walls.iter().find(|w| w.id == id).ok_or(CONFLICT)?;
        if next[i] != points[i]
            || next[j] != [0, 1].map(|k| points[i][k] + step[k])
            || l.walls
                .iter()
                .any(|w| w.id != id && w.overlaps_parallel(driver))
        {
            return Err(CONFLICT.into());
        }
        if !trial.valid_locks() {
            return Err("EQ conflicts with a grid lock".into());
        }
        Ok(std::mem::take(&mut trial.levels[level].walls))
    }
}

impl Level {
    /// Use the direction of the picked span, including reversed picks, to
    /// position the common dimension line on the same side of every span.
    pub fn offset_row(&self, source: Dimension, dims: &mut [Dimension]) {
        let Some(group) = self.equality(source.id).filter(|g| g.formula.is_some()) else {
            return;
        };
        let Some(refs) = group.references(self) else {
            return;
        };
        let forward = refs.windows(2).any(|pair| pair == source.anchors);
        for d in dims.iter_mut().filter(|d| group.spans.contains(&d.id)) {
            d.offset = if refs.windows(2).any(|pair| pair == d.anchors) == forward {
                source.offset
            } else {
                -source.offset
            };
        }
    }
    pub fn place_dimension(&mut self, source: Dimension) {
        if self
            .equality(source.id)
            .is_some_and(|g| g.formula.is_some())
        {
            let mut dims = self.dimensions.clone();
            self.offset_row(source, &mut dims);
            self.dimensions = dims;
        } else if let Some(d) = self.dimensions.iter_mut().find(|d| d.id == source.id) {
            d.offset = source.offset;
        }
    }
    /// One label per row. Return the two outer references in the first
    /// span's direction so its signed offset still describes the label.
    pub fn annotation(&self, d: Dimension, walls: &[Wall]) -> Option<([XY; 2], String)> {
        if let Some(g) = self.equality(d.id)
            && let Some(pattern) = &g.formula
        {
            if g.spans.first() != Some(&d.id) {
                return None;
            }
            let refs = g.references(self)?;
            let mut ends = [refs.first()?.resolve(walls)?, refs.last()?.resolve(walls)?];
            if refs[0] != d.anchors[0] {
                ends.reverse();
            }
            return Some((ends, g.format(pattern, d.length(walls)?).ok()?));
        }
        Some((
            d.points(walls)?,
            self.dimension_label(d.id).text(d.length(walls)?),
        ))
    }
}
