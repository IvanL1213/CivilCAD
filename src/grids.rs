//! Project-wide reference axes. Coordinates use the same millimetre lattice as walls.
use crate::drawing::*;
use crate::model::{Project, XY};

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Grid {
    pub horizontal: bool,
    pub number: u32,
    pub coordinate: i32,
}

impl Grid {
    pub fn axis(self) -> usize {
        self.horizontal as usize
    }
    pub fn label(self) -> String {
        if !self.horizontal {
            return self.number.to_string();
        }
        let mut n = self.number;
        let mut name = String::new();
        while n > 0 {
            n -= 1;
            name.insert(0, (b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        name
    }
    pub fn at(self, xy: XY) -> Self {
        Self {
            coordinate: xy[self.axis()],
            ..self
        }
    }
    pub fn paint(self, window: &mut Drawing, area: Bounds, at: Point, preview: bool) {
        let (offset, length, limit) = if self.horizontal {
            (at.y - area.origin.y, area.size.width, area.size.height)
        } else {
            (at.x - area.origin.x, area.size.height, area.size.width)
        };
        if offset < 0. || offset > limit {
            return;
        }
        let pos = |d| {
            area.origin
                + if self.horizontal {
                    point(d, offset)
                } else {
                    point(offset, d)
                }
        };
        let mut d = 0.;
        while d < length {
            let dash = (length - d).min(12.);
            let extent = if self.horizontal {
                size(dash, 1.)
            } else {
                size(1., dash)
            };
            window.rect(
                Bounds {
                    origin: pos(d),
                    size: extent,
                },
                rgb(if preview { 0xa5a5a5 } else { 0x747474 }),
            );
            d += 19.;
        }
        let text = self.label();
        let ink = rgb(0xfafafa);
        let font = 13.;
        let label_width = Drawing::label_width(&text, font);
        let w = (label_width + 10.).max(23.);
        let center = pos(length - w * 0.5 - 8.);
        window.rect(
            Bounds {
                origin: center - point(w * 0.5, 11.),
                size: size(w, 22.),
            },
            rgb(if preview { 0x525252 } else { 0x555555 }),
        );
        window.label(text, center - point(label_width * 0.5, 10.), font, ink);
    }
}

pub fn valid(grids: &[Grid]) -> bool {
    let mut names = HashSet::new();
    let mut places = HashSet::new();
    grids.iter().all(|g| {
        g.number > 0
            && g.number <= 200001
            && g.coordinate.unsigned_abs() <= 10_000_000
            && names.insert((g.horizontal, g.number))
            && places.insert((g.horizontal, g.coordinate))
    })
}

impl Project {
    pub fn next_grid(&self, horizontal: bool) -> Grid {
        let used: HashSet<_> = self
            .grids
            .iter()
            .filter(|g| g.horizontal == horizontal)
            .map(|g| g.number)
            .collect();
        let number = (1..).find(|i| !used.contains(i)).unwrap();
        Grid {
            horizontal,
            number,
            coordinate: 0,
        }
    }
    pub fn place_grid(&mut self, g: Grid) -> bool {
        if g.coordinate.unsigned_abs() > 10_000_000 {
            return false;
        }
        if self
            .grids
            .iter()
            .any(|other| other.horizontal == g.horizontal && other.coordinate == g.coordinate)
        {
            return false;
        }
        if let Some(current) = self
            .grids
            .iter_mut()
            .find(|other| other.horizontal == g.horizontal && other.number == g.number)
        {
            let old = *current;
            if self.locks.iter().any(|c| c.grid == old) {
                return self.move_locked_grid(old, g);
            }
            *current = g;
        } else {
            self.grids.push(g);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Editor;
    use std::path::Path;

    #[test]
    fn labels_continue_after_z_and_are_stable_on_delete() {
        let mut p = Project::default();
        for x in 0..28 {
            let g = p.next_grid(true).at([0, x]);
            assert!(p.place_grid(g));
        }
        assert_eq!(p.grids[25].label(), "Z");
        assert_eq!(p.grids[26].label(), "AA");
        p.grids.remove(0);
        assert_eq!(p.grids[0].label(), "B");
        assert_eq!(p.next_grid(true).label(), "A");
        assert_eq!(p.next_grid(false).label(), "1");
    }
    #[test]
    fn moves_are_undoable_and_duplicate_positions_are_rejected() {
        let mut e = Editor::default();
        e.plan.project = Project::load(Path::new("examples/grids.json")).unwrap();
        let old = e.plan.project.clone();
        let g = old.grids[1];
        e.edit(|p| {
            assert!(!p.project.place_grid(g.at([-6900, 0])));
        });
        assert_eq!(e.plan.project, old);
        e.edit(|p| {
            assert!(p.project.place_grid(g.at([-2000, 0])));
        });
        assert_eq!(e.plan.project.grids.len(), 5);
        assert_eq!(e.plan.project.grids[1].coordinate, -2000);
        assert_eq!(e.plan.project.levels, old.levels);
        e.history(false);
        assert_eq!(e.plan.project, old);
        e.history(true);
        assert_eq!(e.plan.project.grids[1].coordinate, -2000);
    }
    #[test]
    fn grids_on_all_sheets_and_old_projects_start_without_grids() {
        let p = Project::load(Path::new("examples/grids.json")).unwrap();
        let pdf = String::from_utf8(crate::sheets::pdf(&p)).unwrap();
        for g in &p.grids {
            let labels = pdf.lines().filter(|line| {
                line.contains("/B 3.2 Tf") && line.contains(&format!("({})", g.label()))
            });
            assert_eq!(labels.count(), 2);
        }
        let old = Project::load(Path::new("examples/sections.json")).unwrap();
        assert!(old.grids.is_empty());
        assert_eq!(old.sections.len(), 2);
    }
    #[test]
    fn invalid_grid_data_is_rejected_on_load() {
        let mut p = Project::load(Path::new("examples/grids.json")).unwrap();
        let g = p.grids[0];
        let bad = |p: &Project| assert!(!valid(&p.grids));
        p.grids[0].coordinate = i32::MIN;
        bad(&p);
        p.grids[0] = Grid { number: 0, ..g };
        bad(&p);
        p.grids[0] = Grid { number: 2, ..g };
        bad(&p);
        p.grids[0] = g.at([4100, 0]);
        bad(&p);
        let path =
            std::env::temp_dir().join(format!("civilcad-bad-grids-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert!(Project::load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
