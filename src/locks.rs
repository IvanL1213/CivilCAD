//! Grid-driven constraints use project-wide element IDs. Grid names are stable
//! until deletion, at which point the associated constraints are removed too.
use crate::{
    grids::Grid,
    model::{Project, Wall, WallType},
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Feature {
    Axis,
    Face(bool),
    CoreFace(bool),
    CoreCentre,
    Start,
    End,
}

impl Feature {
    // Signed half-millimetres from the centreline, positive to the left.
    pub fn offset(self, w: &Wall, types: &[WallType]) -> i32 {
        let mut left = i32::from(w.width);
        let mut right = -left;
        if matches!(self, Self::CoreFace(_) | Self::CoreCentre)
            && let Some(i) = w.wall_type
        {
            for layer in &types[i].layers {
                if layer.left {
                    left -= 2 * i32::from(layer.width)
                } else {
                    right += 2 * i32::from(layer.width)
                }
            }
        }
        match self {
            Self::CoreCentre => (left + right) / 2,
            Self::CoreFace(true) | Self::Face(true) => left,
            Self::CoreFace(false) | Self::Face(false) => right,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Lock {
    pub grid: Grid,
    pub target: u64,
    pub feature: Feature,
}
impl Lock {
    pub fn satisfied(self, p: &Project) -> bool {
        let a = self.grid.axis();
        let coord = self.grid.coordinate;
        for l in &p.levels {
            if let Some(w) = l.walls.iter().find(|w| w.id == self.target) {
                return match self.feature {
                    Feature::Start => w.a[a] == coord && w.b[a] != coord,
                    Feature::End => w.b[a] == coord && w.a[a] != coord,
                    feature => {
                        let sign = (w.b[1 - a] - w.a[1 - a]).signum() * if a == 0 { -1 } else { 1 };
                        w.a[a] == w.b[a]
                            && (coord - w.a[a]) * 2 == sign * feature.offset(w, &p.wall_types)
                    }
                };
            }
            if self.feature != Feature::Axis {
                continue;
            }
            if let Some(c) = l.columns.iter().find(|c| c.id == self.target) {
                return c.center[a] == coord;
            }
            if let Some(f) = l.footings.iter().find(|f| f.id == self.target) {
                return f.host.is_none() && f.center[a] == coord;
            }
            if let Some(b) = l.beams.iter().find(|b| b.id == self.target) {
                return b
                    .span(l)
                    .is_some_and(|s| s.axis.a[a] == coord && s.axis.b[a] == coord);
            }
        }
        false
    }
}
impl Project {
    pub fn valid_locks(&self) -> bool {
        let mut seen = HashSet::new();
        self.locks.iter().all(|c| {
            self.grids.contains(&c.grid)
                && seen.insert((
                    c.target,
                    c.grid.horizontal,
                    match c.feature {
                        Feature::Start | Feature::End => c.feature,
                        _ => Feature::Axis,
                    },
                ))
                && c.satisfied(self)
        })
    }
    pub fn prune_locks(&mut self) {
        if self.locks.is_empty() {
            return;
        }
        let ids = self.element_ids();
        self.locks
            .retain(|c| self.grids.contains(&c.grid) && ids.contains(&c.target));
    }
    pub fn move_locked_grid(&mut self, old: Grid, new: Grid) -> bool {
        let mut next = self.clone();
        let a = old.axis();
        let shift = new.coordinate - old.coordinate;
        let constraints: Vec<_> = self.locks.iter().filter(|c| c.grid == old).collect();
        for (src, l) in self.levels.iter().zip(&mut next.levels) {
            let mut supports = HashSet::new();
            let mut walls = HashSet::new();
            for c in &constraints {
                if let Some(b) = src.beams.iter().find(|b| b.id == c.target) {
                    supports.extend(b.supports);
                } else if let Some(i) = src.walls.iter().position(|w| w.id == c.target) {
                    let w = &src.walls[i];
                    let moved = match c.feature {
                        Feature::Start | Feature::End => {
                            let d = [0, 1].map(|k| i64::from(w.b[k] - w.a[k]));
                            let n = i64::from(new.coordinate - w.a[a]);
                            if d[a] == 0 || n * d[1 - a] % d[a] != 0 {
                                return false;
                            }
                            let other = i64::from(w.a[1 - a]) + n * d[1 - a] / d[a];
                            if other.abs() > 10_000_000 {
                                return false;
                            }
                            let mut at = w.a;
                            at[a] = new.coordinate;
                            at[1 - a] = other as i32;
                            if c.feature == Feature::Start {
                                if (d[a] - n) * d[a] <= 0 {
                                    return false;
                                }
                                w.resized_start(at)
                            } else {
                                if n * d[a] <= 0 {
                                    return false;
                                }
                                w.resized(at)
                            }
                        }
                        _ => {
                            let mut at = w.a;
                            at[a] += shift;
                            w.relocated(at)
                        }
                    };
                    let Some(moved) = moved else { return false };
                    l.walls[i] = moved;
                    walls.insert(i);
                } else {
                    supports.insert(c.target);
                }
            }
            for col in &mut l.columns {
                if supports.contains(&col.id) {
                    col.center[a] += shift;
                }
            }
            for pad in &mut l.footings {
                if supports.contains(&pad.host.unwrap_or(pad.id)) {
                    pad.center[a] += shift;
                }
            }
            if !walls.is_empty()
                && (src.collapses_dimension(&l.walls)
                    || walls.iter().any(|&i| {
                        l.walls
                            .iter()
                            .enumerate()
                            .any(|(j, w)| i != j && w.overlaps_parallel(&l.walls[i]))
                    }))
            {
                return false;
            }
        }
        for c in &mut next.locks {
            if c.grid == old {
                c.grid = new;
            }
        }
        let Some(grid) = next.grids.iter_mut().find(|g| **g == old) else {
            return false;
        };
        *grid = new;
        if next.resolve_dimensions(self).is_err() || !next.valid() {
            return false;
        }
        *self = next;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Editor;
    #[test]
    fn grid_lock_rejects_stale_data_and_prevents_orphaning_on_label_reuse() {
        let mut e = Editor::default();
        let p = &mut e.plan.project;
        let grid = p.next_grid(false);
        p.place_grid(grid);
        p.append_wall(0, Wall::between([0, 0], [0, 3000]).unwrap());
        let lock = Lock {
            grid,
            target: 1,
            feature: Feature::Axis,
        };
        p.locks.push(lock);
        assert!(p.valid());
        p.locks.push(lock);
        assert!(!p.valid());
        p.locks.pop();
        p.locks[0].target = 50;
        assert!(!p.valid());
        p.locks[0] = lock;
        e.edit(|p| p.project.levels[0].walls[0].a[0] = 10);
        assert!(e.lock_conflict);
        assert_eq!(e.walls()[0].a, [0, 0]);
        e.edit(|p| p.project.grids.clear());
        assert!(e.plan.project.locks.is_empty());
        e.edit(|p| assert!(p.project.place_grid(grid.at([3000, 0]))));
        assert_eq!(e.walls()[0].a, [0, 0]);
        e.history(false);
        e.history(false);
        assert_eq!(e.plan.project.locks, vec![lock]);
        e.edit(|p| p.project.levels[0].walls.clear());
        assert!(e.plan.project.locks.is_empty());
    }
    #[test]
    fn grid_lock_checks_every_storey_and_rolls_back_on_collision() {
        let mut e = Editor::default();
        e.plan.project = Project::load("examples/footings.json".as_ref()).unwrap();
        let g = e.plan.project.grids[3];
        e.plan.project.locks.push(Lock {
            grid: g,
            target: 8,
            feature: Feature::Axis,
        });
        e.plan
            .project
            .append_wall(1, Wall::between([0, -3000], [5000, -3000]).unwrap());
        let target = e.plan.project.levels[1].walls[0].id;
        e.plan.project.locks.push(Lock {
            grid: g,
            target,
            feature: Feature::Axis,
        });
        let before = e.plan.project.clone();
        assert!(before.valid());
        assert!(!e.plan.project.place_grid(g.at([0, 2900])));
        assert_eq!(e.plan.project, before);
        assert!(e.plan.project.place_grid(g.at([0, 0])));
        assert_eq!(e.plan.project.levels[1].walls[0].a[1], 0);
        assert_eq!(e.plan.project.levels[0].columns[1].center[1], 0);
        assert!(e.plan.project.valid());
    }
}
