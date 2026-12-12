//! Project-wide reference axes. Coordinates use the same 100 mm lattice as walls.
use crate::model::{Project, XY};
use gpui_kit::{
    App, Bounds, Pixels, Point, TextAlign, TextRun, Window, fill, point, px, rgb, size,
};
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
    pub fn paint(
        self,
        window: &mut Window,
        cx: &mut App,
        area: Bounds<Pixels>,
        at: Point<Pixels>,
        preview: bool,
    ) {
        let (offset, length, limit) = if self.horizontal {
            (at.y - area.origin.y, area.size.width, area.size.height)
        } else {
            (at.x - area.origin.x, area.size.height, area.size.width)
        };
        if offset < px(0.) || offset > limit {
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
        let mut d = px(0.);
        while d < length {
            let dash = (length - d).min(px(12.));
            let extent = if self.horizontal {
                size(dash, px(1.))
            } else {
                size(px(1.), dash)
            };
            window.paint_quad(fill(
                Bounds {
                    origin: pos(d),
                    size: extent,
                },
                rgb(if preview { 0x4de4be } else { 0x547297 }),
            ));
            d += px(19.);
        }
        let text = self.label();
        let run = TextRun {
            len: text.len(),
            font: Default::default(),
            color: rgb(0xf5faff).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(text.into(), px(13.), &[run], None);
        let w = (line.width + px(10.)).max(px(23.));
        let center = pos(length - w * 0.5 - px(8.));
        window.paint_quad(fill(
            Bounds {
                origin: center - point(w * 0.5, px(11.)),
                size: size(w, px(22.)),
            },
            rgb(if preview { 0x187867 } else { 0x34517a }),
        ));
        let _ = line.paint(
            center - point(line.width * 0.5, px(10.)),
            px(20.),
            TextAlign::Left,
            None,
            window,
            cx,
        );
    }
}

pub fn valid(grids: &[Grid]) -> bool {
    let mut names = HashSet::new();
    let mut places = HashSet::new();
    grids.iter().all(|g| {
        g.number > 0
            && g.number <= 200001
            && g.coordinate.unsigned_abs() <= 100000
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
            assert!(!p.project.place_grid(g.at([-69, 0])));
        });
        assert_eq!(e.plan.project, old);
        e.edit(|p| {
            assert!(p.project.place_grid(g.at([-20, 0])));
        });
        assert_eq!(e.plan.project.grids.len(), 5);
        assert_eq!(e.plan.project.grids[1].coordinate, -20);
        assert_eq!(e.plan.project.levels, old.levels);
        e.history(false);
        assert_eq!(e.plan.project, old);
        e.history(true);
        assert_eq!(e.plan.project.grids[1].coordinate, -20);
    }
    #[test]
    fn grids_on_all_sheets_and_old_projects_start_without_grids() {
        let p = Project::load(Path::new("examples/grids.json")).unwrap();
        let pdf = String::from_utf8(crate::sheets::pdf(&p)).unwrap();
        for g in &p.grids {
            assert_eq!(pdf.matches(&format!("({})", g.label())).count(), 2);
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
        p.grids[0] = g.at([41, 0]);
        bad(&p);
        let path =
            std::env::temp_dir().join(format!("civilcad-bad-grids-{}.json", std::process::id()));
        p.save(&path).unwrap();
        assert!(Project::load(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
