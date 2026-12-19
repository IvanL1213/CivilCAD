//! Aligned dimensions reference wall endpoints, midpoints or fixed grid points.
//! Values are derived from current geometry and never stored as display text.
mod equality;
mod openings;
use crate::drawing::*;
use crate::model::{Level, Project, Wall, XY};
pub use equality::{Equality, Witness};
pub use openings::{OpeningReference, WallReferences};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Anchor {
    Fixed(XY),
    Opening {
        wall: u64,
        insert: u64,
        reference: OpeningReference,
    },
    Midpoint {
        wall: u64,
    },
    Endpoint {
        wall: u64,
        end: bool,
    },
}
impl Anchor {
    pub fn at(walls: &[Wall], point: XY) -> Self {
        walls
            .iter()
            .find(|w| w.a == point || w.b == point)
            .map_or(Self::Fixed(point), |w| Self::Endpoint {
                wall: w.id,
                end: w.b == point,
            })
    }
    pub fn resolve(self, walls: &[Wall]) -> Option<XY> {
        match self {
            Self::Opening { .. } => self.opening_point(walls),
            Self::Fixed(p) => p
                .iter()
                .all(|v| v.unsigned_abs() <= 10_000_000)
                .then_some(p),
            Self::Midpoint { wall } => walls.iter().find(|w| w.id == wall)?.midpoint(),
            Self::Endpoint { wall, end } => walls
                .iter()
                .find(|w| w.id == wall)
                .map(|w| if end { w.b } else { w.a }),
        }
    }
    pub fn host(self) -> Option<u64> {
        match self {
            Self::Fixed(_) => None,
            Self::Opening { wall, .. } | Self::Endpoint { wall, .. } | Self::Midpoint { wall } => {
                Some(wall)
            }
        }
    }
    pub fn label(self) -> String {
        match self {
            Self::Fixed(_) => "Grid".into(),
            Self::Opening {
                insert, reference, ..
            } => format!("Opening {insert} {reference:?}"),
            Self::Midpoint { wall } => format!("Wall {wall} midpoint"),
            Self::Endpoint { wall, end } => {
                format!("Wall {wall} {}", if end { "end" } else { "start" })
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub id: u64,
    pub anchors: [Anchor; 2],
    /// Signed perpendicular offset in millimetres.
    pub offset: i32,
    /// Squared lattice units preserve diagonal distances without display rounding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked_squared: Option<u64>,
}
impl Dimension {
    pub fn squared(self, walls: &[Wall]) -> Option<u64> {
        let [a, b] = self.points(walls)?;
        Some((0..2).map(|k| u64::from(a[k].abs_diff(b[k])).pow(2)).sum())
    }
    pub fn lockable(self, walls: &[Wall]) -> bool {
        !self.has_opening()
            && self.anchors.iter().any(|a| a.host().is_some())
            && self.squared(walls).is_some_and(|x| x > 0)
    }
    pub fn lock_valid(self, walls: &[Wall]) -> bool {
        self.locked_squared
            .is_none_or(|n| self.lockable(walls) && self.squared(walls) == Some(n))
    }
    pub fn has_midpoint(&self) -> bool {
        self.anchors
            .iter()
            .any(|a| matches!(a, Anchor::Midpoint { .. }))
    }
    pub fn half_wall(&self) -> bool {
        self.has_midpoint() && self.anchors[0].host() == self.anchors[1].host()
    }
    pub fn wall_index(&self, walls: &[Wall]) -> Option<usize> {
        if self.has_midpoint() || self.has_opening() {
            return None;
        }
        let id = self.anchors[0].host()?;
        if self.anchors[1].host() != Some(id) {
            return None;
        }
        walls.iter().position(|w| w.id == id)
    }

    pub fn wall(w: &Wall) -> Self {
        Self {
            id: 0,
            anchors: [false, true].map(|end| Anchor::Endpoint { wall: w.id, end }),
            offset: 1000,
            locked_squared: None,
        }
    }
    pub fn between(walls: &[Wall], a: XY, b: XY) -> Option<Self> {
        if a == b {
            return None;
        }
        // A corner may belong to two walls. Prefer the shared host if present.
        let anchors = if let Some(w) = walls
            .iter()
            .find(|w| (w.a == a && w.b == b) || (w.a == b && w.b == a))
        {
            [a, b].map(|p| Anchor::Endpoint {
                wall: w.id,
                end: p == w.b,
            })
        } else {
            [a, b].map(|p| Anchor::at(walls, p))
        };
        Some(Self {
            id: 0,
            anchors,
            offset: 0,
            locked_squared: None,
        })
    }
    pub fn measured(walls: &[Wall], picks: [SnapTarget; 2]) -> Option<Self> {
        let points = picks.map(|p| p.point);
        let midpoints = picks.map(|p| p.midpoint);
        let mut d = Self::between(walls, points[0], points[1])?;
        for (i, id) in midpoints.into_iter().enumerate() {
            if let Some(wall) = id {
                let anchor = Anchor::Midpoint { wall };
                // Underlays are read-only and cannot host references on this level.
                if anchor.resolve(walls) == Some(points[i]) {
                    d.anchors[i] = anchor;
                    let other = points[1 - i];
                    if midpoints[1 - i].is_none()
                        && let Some(w) = walls
                            .iter()
                            .find(|w| w.id == wall && (other == w.a || other == w.b))
                    {
                        d.anchors[1 - i] = Anchor::Endpoint {
                            wall,
                            end: other == w.b,
                        };
                    }
                }
            }
        }
        Some(d)
    }
    pub fn points(&self, walls: &[Wall]) -> Option<[XY; 2]> {
        Some([
            self.anchors[0].resolve(walls)?,
            self.anchors[1].resolve(walls)?,
        ])
    }
    pub fn length(&self, walls: &[Wall]) -> Option<f64> {
        if let Some(mm) = self.opening_length(walls) {
            return Some(f64::from(mm) / 1000.);
        }
        let [a, b] = self.points(walls)?;
        Some(f64::from(b[0] - a[0]).hypot(f64::from(b[1] - a[1])) / 1000.)
    }
    pub fn placed(mut self, walls: &[Wall], cursor: XY) -> Self {
        if let Some([a, b]) = self.points(walls) {
            let x = f64::from(b[0] - a[0]);
            let y = f64::from(b[1] - a[1]);
            let len = x.hypot(y);
            if len > 0. {
                self.offset = ((x * f64::from(cursor[1] - a[1]) - y * f64::from(cursor[0] - a[0]))
                    / len)
                    .round() as i32;
            }
        }
        self
    }
}

/// Preserve which midpoints were actually snapped, including during chain sorting.
#[derive(Clone, Copy)]
pub struct SnapTarget {
    pub point: XY,
    pub midpoint: Option<u64>,
}
impl SnapTarget {
    pub fn new(point: XY) -> Self {
        Self {
            point,
            midpoint: None,
        }
    }
    pub fn midpoint(wall: &Wall) -> Option<Self> {
        Some(Self {
            point: wall.midpoint()?,
            midpoint: Some(wall.id),
        })
    }
}

/// Pick order is preserved for Backspace. Only the output is sorted along
/// the bearing of the first two references, including on reversed diagonals.
#[derive(Default)]
pub struct Chain(Vec<SnapTarget>);
impl Chain {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn pop(&mut self) {
        self.0.pop();
    }
    pub fn anchor(&self) -> Option<XY> {
        match self.0.as_slice() {
            [a] => Some(a.point),
            _ => None,
        }
    }
    pub fn accepts(&self, p: XY) -> bool {
        if self.0.iter().any(|t| t.point == p) {
            return false;
        }
        let [a, b, ..] = self.0.as_slice() else {
            return true;
        };
        let (a, b) = (a.point, b.point);
        i64::from(b[0] - a[0]) * i64::from(p[1] - a[1])
            == i64::from(b[1] - a[1]) * i64::from(p[0] - a[0])
    }
    pub fn push(&mut self, p: SnapTarget) {
        if self.accepts(p.point) {
            self.0.push(p);
        }
    }
    pub fn segments(
        &self,
        walls: &[Wall],
        candidate: Option<SnapTarget>,
        placement: Option<XY>,
    ) -> Vec<Dimension> {
        let mut points = self.0.clone();
        if let Some(p) = candidate.filter(|&p| self.accepts(p.point)) {
            points.push(p);
        }
        if points.len() < 2 {
            return vec![];
        }
        let a = points[0].point;
        let b = points[1].point;
        let k = usize::from(a[0] == b[0]);
        points.sort_unstable_by_key(|p| if a[k] < b[k] { p.point[k] } else { -p.point[k] });
        let mut segments = points
            .windows(2)
            .map(|pair| Dimension::measured(walls, [pair[0], pair[1]]).unwrap())
            .collect::<Vec<_>>();
        let offset = placement.map_or(1000, |p| segments[0].placed(walls, p).offset);
        for d in &mut segments {
            d.offset = offset;
        }
        segments
    }
}

impl Level {
    pub fn delete_wall(&mut self, index: usize) {
        let id = self.walls.remove(index).id;
        self.dimensions
            .retain(|d| !d.anchors.iter().any(|a| a.host() == Some(id)));
        self.prune_equalities();
    }
}
pub fn schedule(project: &Project) -> String {
    let mut text = String::from(
        "Level,DimensionID,From,To,StartX_m,StartY_m,EndX_m,EndY_m,Length_m,Offset_m\n",
    );
    for (i, l, suffix) in project.schedule_levels(&mut text) {
        for dim in &l.dimensions {
            if let Some([a, b]) = dim.points(&l.walls) {
                writeln!(
                    text,
                    "{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3}{suffix}",
                    i + 1,
                    dim.id,
                    dim.anchors[0].label(),
                    dim.anchors[1].label(),
                    a[0] as f64 / 1000.,
                    a[1] as f64 / 1000.,
                    b[0] as f64 / 1000.,
                    b[1] as f64 / 1000.,
                    dim.length(&l.walls).unwrap(),
                    dim.offset as f64 / 1000.
                )
                .unwrap();
            }
        }
    }
    text
}

pub fn paint(
    window: &mut Drawing,
    ends: [Point; 2],
    offset: f32,
    live: bool,
    witnesses: [Witness; 2],
) {
    let [a, b] = ends;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let span = dx.hypot(dy);
    if span < 1. {
        return;
    }
    let normal = point(dy / span, -dx / span);
    let shift = normal * offset;
    let u = a + shift;
    let v = b + shift;
    let color = rgb(if live { 0xacacac } else { 0xb3b3b3 });
    let tick = (normal + point(dx / span, dy / span)) * 3.;
    let mut lines = rune::shape::Path::new()
        .move_to(u.to_array())
        .line_to(v.to_array());
    for ((base, p), style) in [(a, u), (b, v)].into_iter().zip(witnesses) {
        let (start, end) = match style {
            Witness::Line => (base, p),
            Witness::Tick => (p - normal * 4., p + normal * 4.),
            Witness::Hidden => continue,
        };
        if start != end {
            lines = lines.move_to(start.to_array()).line_to(end.to_array());
        }
        lines = lines
            .move_to((p - tick).to_array())
            .line_to((p + tick).to_array());
    }
    window.path(lines, Some(1.25), color);
}

pub fn paint_label(window: &mut Drawing, ends: [Point; 2], offset: f32, text: String, live: bool) {
    let Some(bounds) = label_bounds(ends, offset, &text) else {
        return;
    };
    window.rect(bounds, rgb(0x090909));
    window.label(
        text,
        bounds.origin + point(4., 0.),
        12.,
        rgb(if live { 0xacacac } else { 0xb3b3b3 }),
    );
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum DimensionLabel {
    #[default]
    Both,
    Equality,
    Value,
}
impl DimensionLabel {
    pub fn text(self, length: f64) -> String {
        match self {
            Self::Both => format!("EQ {length:.3} m"),
            Self::Equality => "EQ".into(),
            Self::Value => format!("{length:.3} m"),
        }
    }
}
impl Level {
    pub fn dimension_label(&self, id: u64) -> DimensionLabel {
        self.equality(id)
            .map_or(DimensionLabel::Value, |g| g.display)
    }
}
pub fn label_bounds([a, b]: [Point; 2], offset: f32, text: &str) -> Option<Bounds> {
    let span = a.distance(b);
    if span < 1. {
        return None;
    }
    let normal = point(b.y - a.y, a.x - b.x) / span;
    let width = Drawing::label_width(text, 12.);
    let shift = offset + if span < width + 18. { 16. } else { 0. };
    let center = (a + b) * 0.5 + normal * shift;
    Some(Bounds {
        origin: center - point(width * 0.5 + 4., 9.),
        size: size(width + 8., 18.),
    })
}

pub struct EqualGaps {
    pub walls: Vec<Wall>,
    pub ids: Vec<u64>,
    pub mm: u32,
}

impl Project {
    /// Walk both ways from the selected span. A shared endpoint alone is
    /// insufficient: a perpendicular branch belongs to another dimension line.
    pub fn equal_gaps(&self, level: usize, dim: Dimension) -> Option<EqualGaps> {
        let l = &self.levels[level];
        if !l.dimensions.contains(&dim) || dim.locked_squared.is_some() || dim.half_wall() {
            return None;
        }
        let [a, b] = dim.points(&l.walls)?;
        if a == b {
            return None;
        }
        let delta = |x: XY, y: XY| [0, 1].map(|k| i64::from(y[k] - x[k]));
        let [dx, dy] = delta(a, b);
        let mut ids = vec![dim.id];
        let mut anchors = dim.anchors.to_vec();
        for _ in 0..2 {
            let mut previous = dim.id;
            loop {
                let here = *anchors.last()?;
                let at = here.resolve(&l.walls)?;
                let before = anchors[anchors.len() - 2].resolve(&l.walls)?;
                let [tx, ty] = delta(before, at);
                let mut adjacent = l.dimensions.iter().filter_map(|d| {
                    if d.id == previous {
                        return None;
                    }
                    let i = d.anchors.iter().position(|&x| x == here)?;
                    let next = d.anchors[1 - i];
                    let [u, v] = delta(at, next.resolve(&l.walls)?);
                    (dx * v == dy * u).then_some((d, next, tx * u + ty * v))
                });
                let Some((d, next, dot)) = adjacent.next() else {
                    break;
                };
                if adjacent.next().is_some() || dot <= 0 || d.locked_squared.is_some() {
                    return None;
                }
                previous = d.id;
                ids.push(d.id);
                anchors.push(next);
            }
            anchors.reverse();
            ids.reverse();
        }
        if ids.len() < 2 || ids.iter().any(|&id| l.equality(id).is_some()) {
            return None;
        }
        let start = anchors.first()?.resolve(&l.walls)?;
        let end = anchors.last()?.resolve(&l.walls)?;
        let n = i32::try_from(ids.len()).ok()?;
        if (0..2).any(|k| (end[k] - start[k]) % n != 0) {
            return None;
        }
        let step = [0, 1].map(|k| (end[k] - start[k]) / n);
        let target = |i: usize| [0, 1].map(|k| start[k] + step[k] * i as i32);
        let mut trial = self.clone();
        let floor = &mut trial.levels[level];
        let mut hosts = std::collections::HashSet::new();
        for (i, &anchor) in anchors.iter().enumerate() {
            let Some(id) = anchor.host() else {
                continue;
            };
            if !hosts.insert(id) {
                return None;
            }
            let old = anchor.resolve(&l.walls)?;
            let new = target(i);
            if old == new {
                continue;
            }
            let wall = floor.walls.iter_mut().find(|w| w.id == id)?;
            *wall = wall.relocated([0, 1].map(|k| wall.a[k] + new[k] - old[k]))?;
        }
        floor.resolve_spacing(l).ok()?;
        if anchors
            .iter()
            .enumerate()
            .any(|(i, a)| a.resolve(&floor.walls) != Some(target(i)))
            || floor.walls.iter().zip(&l.walls).any(|(w, old)| {
                w != old
                    && floor
                        .walls
                        .iter()
                        .any(|other| other.id != w.id && w.overlaps_parallel(other))
            })
            || !trial.valid_locks()
        {
            return None;
        }
        let mm = (f64::from(step[0]).hypot(f64::from(step[1]))).round() as u32;
        Some(EqualGaps {
            walls: std::mem::take(&mut trial.levels[level].walls),
            ids,
            mm,
        })
    }

    /// Move one host along the measured bearing. The other reference is fixed,
    /// even if it is also reachable through a chain of locked dimensions.
    pub fn spacing_preview(
        &self,
        level: usize,
        dim: Dimension,
        moving: usize,
        mm: u32,
    ) -> Result<Vec<Wall>, String> {
        let l = &self.levels[level];
        if moving > 1
            || !l.dimensions.contains(&dim)
            || dim.locked_squared.is_some()
            || dim.wall_index(&l.walls).is_some()
        {
            return Err("Choose an unlocked spacing dimension".into());
        }
        if let Some(group) = l.equality(dim.id) {
            return self.resize_equality(level, group, mm);
        }
        let id = dim.anchors[moving]
            .host()
            .ok_or("Fixed points cannot move")?;
        let points = dim.points(&l.walls).ok_or("Missing dimension reference")?;
        let fixed = points[1 - moving];
        let start = points[moving];
        let vector = Wall::between(fixed, start)
            .ok_or("References coincide")?
            .grid_vector(mm)?;
        let end = [0, 1].map(|i| fixed[i] + vector[i]);
        let mut trial = self.clone();
        let floor = &mut trial.levels[level];
        let w = floor
            .walls
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("Missing wall")?;
        let at = [0, 1].map(|i| w.a[i] + end[i] - start[i]);
        *w = w.relocated(at).ok_or("Outside model limits")?;
        floor.resolve_spacing(l)?;
        let next = dim
            .points(&floor.walls)
            .ok_or("Missing dimension reference")?;
        if next[1 - moving] != fixed || next[moving] != end {
            return Err("A locked dimension controls this spacing".into());
        }
        let wall = floor.walls.iter().find(|w| w.id == id).unwrap();
        if floor
            .walls
            .iter()
            .any(|other| other.id != id && wall.overlaps_parallel(other))
        {
            return Err("Walls would overlap".into());
        }
        if !trial.valid_locks() {
            return Err("Unlock the grid or choose the other wall".into());
        }
        Ok(std::mem::take(&mut trial.levels[level].walls))
    }
    /// Resolve on the pending transaction. Never mutate the original project.
    pub fn resolve_dimensions(&mut self, before: &Project) -> Result<(), &'static str> {
        for level in &mut self.levels {
            if level
                .dimensions
                .iter()
                .any(|d| d.has_midpoint() && d.points(&level.walls).is_none_or(|[a, b]| a == b))
            {
                return Err("Midpoint dimension needs distinct whole-mm points");
            }
            if level
                .dimensions
                .iter()
                .any(|d| d.has_opening() && d.points(&level.walls).is_none_or(|[a, b]| a == b))
            {
                return Err("Opening dimension needs distinct references");
            }
            level.prune_equalities();
            let Some(id) = level
                .dimensions
                .iter()
                .find(|d| !d.lock_valid(&level.walls))
                .map(|d| d.id)
                .or_else(|| {
                    level
                        .equalities
                        .iter()
                        .find(|g| !g.satisfied(level))
                        .and_then(|g| g.spans.first().copied())
                })
            else {
                if !level.valid_equalities() {
                    return Err("Invalid equality group");
                }
                continue;
            };
            let old = before
                .levels
                .iter()
                .find(|l| l.dimensions.iter().any(|d| d.id == id))
                .ok_or("Invalid dimension lock")?;
            level.resolve_spacing(old)?;
            if !level.valid_equalities() {
                return Err("Invalid equality group");
            }
        }
        Ok(())
    }
}

impl Level {
    /// A moved endpoint drives a translation of the free wall at the other end.
    /// Each wall can be driven only once, so cycles terminate even on conflicts.
    pub fn resolve_spacing(&mut self, old: &Level) -> Result<(), &'static str> {
        const CONFLICT: &str = "Locked dimension · Unlock in Annotate first";
        let mut moved = std::collections::HashSet::new();
        loop {
            let mut changed = self.resolve_equalities(old, &mut moved)?;
            for d in self
                .dimensions
                .iter()
                .filter(|d| d.locked_squared.is_some())
            {
                if d.lock_valid(&self.walls) {
                    continue;
                }
                let prior = old
                    .dimensions
                    .iter()
                    .find(|prev| prev.id == d.id)
                    .ok_or(CONFLICT)?;
                let a = prior.points(&old.walls).ok_or(CONFLICT)?;
                let b = d.points(&self.walls).ok_or(CONFLICT)?;
                let driver = match (a[0] != b[0], a[1] != b[1]) {
                    (true, false) => 0,
                    (false, true) => 1,
                    _ => return Err(CONFLICT),
                };
                let id = d.anchors[1 - driver].host().ok_or(CONFLICT)?;
                let wall = self.walls.iter_mut().find(|w| w.id == id).ok_or(CONFLICT)?;
                let base = old.walls.iter().find(|w| w.id == id).ok_or(CONFLICT)?;
                if wall.a != base.a || wall.b != base.b || !moved.insert(id) {
                    return Err(CONFLICT);
                }
                let at = [0, 1].map(|k| wall.a[k] + b[driver][k] - a[driver][k]);
                *wall = wall.relocated(at).ok_or(CONFLICT)?;
                changed = true;
            }
            if !changed {
                break;
            }
        }
        if old.collapses_dimension(&self.walls)
            || self.walls.iter().any(|w| {
                moved.contains(&w.id)
                    && self
                        .walls
                        .iter()
                        .any(|other| w.id != other.id && w.overlaps_parallel(other))
            })
        {
            return Err("Locked spacing would overlap walls or collapse a dimension");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Editor, Plan};

    #[test]
    fn shared_corner_tracks_the_measured_wall() {
        let mut e = Editor::default();
        e.edit(|p| {
            p.project
                .append_wall(0, Wall::between([0, 0], [0, 3000]).unwrap());
            p.project
                .append_wall(0, Wall::between([0, 0], [4000, 0]).unwrap());
            let walls = &p.project.levels[0].walls;
            let dim = Dimension::between(walls, [4000, 0], [0, 0])
                .unwrap()
                .placed(walls, [2000, 1500]);
            assert_eq!(dim.offset, -1500);
            assert_eq!(dim.anchors.map(Anchor::host), [Some(2), Some(2)]);
            p.project.add_dimension(0, dim);
        });
        e.edit(|p| {
            let l = &mut p.project.levels[0];
            l.walls[1] = l.walls[1]
                .relocated([1000, 2000])
                .unwrap()
                .resized([4000, 6000])
                .unwrap();
        });
        let l = &e.plan.project.levels[0];
        assert_eq!(
            l.dimensions[0].points(&l.walls),
            Some([[4000, 6000], [1000, 2000]])
        );
        assert_eq!(l.dimensions[0].length(&l.walls), Some(5.));
        e.edit(|p| p.project.levels[0].delete_wall(1));
        assert!(e.plan.project.levels[0].dimensions.is_empty());
        e.history(false);
        assert_eq!(e.plan.project.levels[0].dimensions.len(), 1);
        e.history(false);
        assert!(schedule(&e.plan.project).contains(",4.000,-1.5"));
        e.history(true);
        assert!(schedule(&e.plan.project).contains(",5.000,-1.5"));
    }

    #[test]
    fn fixed_and_mixed_references_copy_to_new_level() {
        let mut p = Plan::default();
        p.project
            .append_wall(0, Wall::between([0, 0], [2000, 0]).unwrap());
        for [a, b] in [[[0, 0], [0, 3000]], [[1000, 1000], [4000, 5000]]] {
            let d = Dimension::between(&p.project.levels[0].walls, a, b).unwrap();
            p.project.add_dimension(0, d);
        }
        p.add_level(true);
        let floor = &p.project.levels[1];
        assert_eq!(
            floor.dimensions[0].anchors[0].host(),
            Some(floor.walls[0].id)
        );
        assert_eq!(floor.dimensions[0].anchors[1], Anchor::Fixed([0, 3000]));
        assert_ne!(floor.dimensions[0].id, p.project.levels[0].dimensions[0].id);
        p.project.levels[1].delete_wall(0);
        assert_eq!(p.project.levels[1].dimensions.len(), 1);
        assert!(!p.project.can_remove(1));
        assert_eq!(p.project.levels[0].dimensions.len(), 2);
    }
    #[test]
    fn saved_dimensions_and_invalid_references() {
        let mut p = Project::load(std::path::Path::new("examples/dimensions.json")).unwrap();
        assert_eq!(schedule(&p).lines().count(), 4);
        assert!(schedule(&p).contains("6.280,2.1"));
        let path = std::env::temp_dir().join(format!("dimension-test-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), p);
        p.levels[0].dimensions[0].anchors[0] = Anchor::Endpoint {
            wall: 999,
            end: true,
        };
        p.save(&path).unwrap();
        assert!(Project::load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;
    use crate::locks::{Feature, Lock};
    use crate::model::Editor;
    fn chain() -> Editor {
        let mut e = Editor::default();
        let p = &mut e.plan.project;
        for x in [0, 4000, 8000] {
            p.append_wall(0, Wall::between([x, 0], [x, 5000]).unwrap());
        }
        for x in [4000, 0] {
            let mut d = Dimension::between(&p.levels[0].walls, [x, 0], [x + 4000, 0]).unwrap();
            d.locked_squared = Some(16000000);
            p.add_dimension(0, d);
        }
        assert!(p.valid());
        e
    }
    #[test]
    fn dimension_lock_propagates_in_both_directions_and_rolls_back_on_conflict() {
        let mut e = chain();
        e.edit(|p| {
            let w = &mut p.project.levels[0].walls[0];
            *w = w.relocated([1000, 500]).unwrap();
        });
        assert_eq!(e.walls()[2].a, [9000, 500]);
        assert_eq!(e.walls()[1].a, [5000, 500]);
        assert!(e.plan.project.valid());
        e.history(false);
        assert_eq!(e.walls()[1].a, [4000, 0]);
        let g = e.plan.project.next_grid(false);
        e.plan.project.place_grid(g);
        e.plan.project.locks.push(Lock {
            grid: g,
            target: 1,
            feature: Feature::Axis,
        });
        let prior = e.plan.project.clone();
        e.edit(|p| {
            let w = &mut p.project.levels[0].walls[2];
            *w = w.relocated([9000, 0]).unwrap();
        });
        assert!(e.lock_conflict);
        assert_eq!(e.plan.project, prior);
        e.edit(|p| assert!(p.project.place_grid(g.at([1000, 0]))));
        assert_eq!(e.walls()[2].a, [9000, 0]);
        assert!(e.plan.project.valid());
    }
    #[test]
    fn dimension_lock_fixed_point_preserves_radius_and_rejects_stretch() {
        let mut e = Editor::default();
        let p = &mut e.plan.project;
        p.append_wall(0, Wall::between([3000, 4000], [5000, 4000]).unwrap());
        let mut d = Dimension::between(&p.levels[0].walls, [0, 0], [3000, 4000]).unwrap();
        d.locked_squared = Some(25000000);
        p.add_dimension(0, d);
        e.edit(|p| p.project.levels[0].walls[0].a = [4000, 3000]);
        assert_eq!(e.walls()[0].a, [4000, 3000]);
        e.edit(|p| p.project.levels[0].walls[0].a = [4100, 3000]);
        assert!(e.dimension_error.is_some());
        assert_eq!(e.walls()[0].a, [4000, 3000]);
        e.history(false);
        assert_eq!(e.walls()[0].a, [3000, 4000]);
    }
    #[test]
    fn dimension_lock_rejects_bad_lengths_and_follows_copy_and_split() {
        let mut e = chain();
        e.plan.project.levels[0].dimensions[1].locked_squared = Some(16010000);
        assert!(!e.plan.project.valid());
        e.plan.project.levels[0].dimensions[1].locked_squared = Some(16000000);
        let mut d = Dimension::wall(&e.walls()[0]);
        d.locked_squared = d.squared(e.walls());
        e.plan.project.add_dimension(0, d);
        e.plan.selected = Some(0);
        e.edit(|p| p.split_selected([0, 2500]));
        assert_eq!(e.walls().len(), 4);
        e.edit(|p| p.add_level(true));
        assert_eq!(e.plan.project.levels[1].dimensions.len(), 3);
        assert!(e.plan.project.valid());
        assert!(
            e.plan.project.levels[1]
                .dimensions
                .iter()
                .all(|d| d.locked_squared.is_some())
        );
    }

    #[test]
    fn spacing_uses_exact_diagonal_steps_and_keeps_fixed_anchor() {
        let mut p = Project::default();
        p.append_wall(0, Wall::between([3000, 4000], [3000, 7000]).unwrap());
        let d = Dimension::between(&p.levels[0].walls, [3000, 4000], [0, 0]).unwrap();
        p.add_dimension(0, d);
        let d = p.levels[0].dimensions[0];
        assert!(p.spacing_preview(0, d, 1, 6000).is_err());
        assert!(p.spacing_preview(0, d, 0, 6101).is_err());
        let walls = p.spacing_preview(0, d, 0, 6000).unwrap();
        assert_eq!(walls[0].a, [3600, 4800]);
        assert_eq!(walls[0].b, [3600, 7800]);
    }
}

#[test]
fn midpoint_prefers_matching_wall_at_shared_corner_and_ignores_underlay_hosts() {
    let mut p = Project::default();
    p.append_wall(0, Wall::between([0, 0], [0, 2000]).unwrap());
    p.append_wall(0, Wall::between([0, 0], [4000, 0]).unwrap());
    let walls = &p.levels[0].walls;
    let picks = |midpoint| {
        [
            SnapTarget::new([0, 0]),
            SnapTarget {
                point: [2000, 0],
                midpoint,
            },
        ]
    };
    let d = Dimension::measured(walls, picks(Some(2))).unwrap();
    assert!(d.half_wall());
    assert_eq!(d.anchors.map(Anchor::host), [Some(2), Some(2)]);
    for other in [Some(3), None] {
        let d = Dimension::measured(walls, picks(other)).unwrap();
        assert_eq!(d.anchors[1], Anchor::Fixed([2000, 0]));
    }
}
