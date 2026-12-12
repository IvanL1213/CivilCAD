use super::*;
use crate::columns::Column;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Placement {
    New,
    Move,
    Copy,
}

impl Viewport {
    pub(super) fn selected_column(&self) -> Option<Column> {
        let p = &self.editor.plan;
        p.project.levels[p.level].columns.get(p.column?).copied()
    }
    pub(super) fn change_column(&mut self, change: impl FnOnce(&mut Column)) {
        let Some(mut c) = self.selected_column() else {
            return;
        };
        change(&mut c);
        let p = &self.editor.plan;
        if !p.project.levels[p.level].fits_column(c, p.column) {
            self.message = "Column size invalid or overlaps another column".into();
            return;
        }
        self.editor
            .edit(|p| p.project.levels[p.level].columns[p.column.unwrap()] = c);
        self.message.clear();
    }
    fn template(&self) -> Column {
        let p = &self.editor.plan;
        let mut c = self.column_defaults;
        if let Some(h) = p.project.column_gap(p.level) {
            c.height = h;
            c.to_next = true;
        }
        c
    }
    pub(super) fn at_grids(&mut self) {
        let positions = match self.editor.plan.project.grid_positions() {
            Ok(v) => v,
            Err(e) => {
                self.message = e.into();
                return;
            }
        };
        let template = self.template();
        let mut count = 0;
        self.cancel();
        self.editor.edit(|p| {
            for &center in &positions {
                if p.project
                    .place_column(p.level, Column { center, ..template })
                {
                    count += 1
                }
            }
        });
        self.message = format!(
            "{count} columns added · {} occupied positions skipped",
            positions.len() - count
        );
    }
    pub(super) fn candidate_column(&self, at: XY) -> Option<(Column, bool)> {
        let Tool::Column(mode) = self.tool else {
            return None;
        };
        let mut c = if mode == Placement::New {
            self.template()
        } else {
            self.selected_column()?
        };
        c.center = at;
        let p = &self.editor.plan;
        let except = if mode == Placement::Move {
            p.column
        } else {
            None
        };
        Some((c, p.project.levels[p.level].fits_column(c, except)))
    }
    pub(super) fn commit_column(&mut self, end: XY, mode: Placement) {
        let Some((c, true)) = self.candidate_column(end) else {
            self.message = "Column position occupied".into();
            return;
        };
        self.editor.edit(|p| {
            if mode == Placement::Move {
                p.project.levels[p.level].columns[p.column.unwrap()] = c
            } else if p.project.place_column(p.level, c) && mode == Placement::Copy {
                p.column = Some(p.project.levels[p.level].columns.len() - 1)
            }
        });
        self.message.clear();
        if mode != Placement::New {
            self.tool = Tool::Select
        }
    }
    pub(super) fn paint_columns(
        &self,
        drawing: &mut Drawing,
        origin: Point,
        scale: f32,
        preview: Option<(Column, bool)>,
    ) {
        let p = &self.editor.plan;
        let mut draw = |c: Column, selected: bool, valid: bool| {
            let center = origin + point(c.center[0] as f32, -(c.center[1] as f32)) * scale / 10.;
            let half = point(c.width as f32, c.depth as f32) * scale / 2000.;
            let half = half.max(Point::splat(3.));
            let [a, b, d, e] = [
                center - half,
                center + point(half.x, -half.y),
                center + half,
                center + point(-half.x, half.y),
            ]
            .map(|pt| pt.to_array());
            drawing.rect(
                Bounds {
                    origin: center - half,
                    size: size(half.x * 2., half.y * 2.),
                },
                rgb(if selected && valid {
                    0xffffff
                } else {
                    0x141414
                }),
            );
            let path = rune::shape::Path::new()
                .move_to(a)
                .line_to(b)
                .line_to(d)
                .line_to(e)
                .close()
                .move_to(a)
                .line_to(d)
                .move_to(b)
                .line_to(e);
            drawing.path(
                path,
                Some(if valid { 1.3 } else { 2.8 }),
                rgb(if selected && valid {
                    0x141414
                } else {
                    0xffffff
                }),
            );
            if selected || scale >= 65. {
                let label = if !valid {
                    "Occupied".into()
                } else if c.id == 0 {
                    "New".into()
                } else {
                    format!("C{}", c.id)
                };
                drawing.label(label, center + point(half.x + 5., -9.), 12., rgb(0xffffff));
            }
        };
        for (i, &c) in p.project.levels[p.level].columns.iter().enumerate() {
            draw(c, p.column == Some(i), true)
        }
        if let Some((c, valid)) = preview {
            draw(c, true, valid)
        }
    }
}
