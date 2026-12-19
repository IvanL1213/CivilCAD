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
        if c.height < p.project.levels[p.level].min_column_height(c.id) {
            self.message = "Column must support the full beam depth".into();
            return;
        }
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
        Some((
            c,
            p.project.levels[p.level].fits_column(c, except)
                && (mode != Placement::Move
                    || p.project.levels[p.level].can_move_pad_with(c.id, at)),
        ))
    }
    pub(super) fn commit_column(&mut self, end: XY, mode: Placement) {
        let Some((c, true)) = self.candidate_column(end) else {
            self.message = "Column position occupied".into();
            return;
        };
        self.editor.edit(|p| {
            if mode == Placement::Move {
                p.project.levels[p.level].move_column(p.column.unwrap(), c.center)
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
            let center = origin + point(c.center[0] as f32, -(c.center[1] as f32)) * scale / 1000.;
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

use crate::beams::Beam;
impl Viewport {
    fn beam_support(&self, at: Point) -> Option<Column> {
        let p = &self.editor.plan;
        let pos = self.world(at);
        p.project.levels[p.level]
            .columns
            .iter()
            .copied()
            .filter(|c| c.contains(pos, 5000. / self.camera.scale))
            .min_by(|a, b| {
                let distance =
                    |c: &Column| (pos[0] - c.center[0] as f32).hypot(pos[1] - c.center[1] as f32);
                distance(a).total_cmp(&distance(b))
            })
    }
    pub(super) fn beam_click(&mut self, at: Point, start: Option<u64>) {
        let Some(c) = self.beam_support(at) else {
            self.message = "Pick a supporting column".into();
            return;
        };
        if let Some(id) = start {
            let mut placed = false;
            let beam = Beam {
                cutback_tenths_mm: self.beam_cutbacks,
                ..Beam::new(id, c.id)
            };
            if beam
                .span(&self.editor.plan.project.levels[self.editor.plan.level])
                .is_some_and(|s| s.cut_length.is_none())
            {
                self.message = "No clear span · check beam cutbacks or supports".into();
                return;
            }
            self.editor
                .edit(|p| placed = p.project.place_beam(p.level, beam));
            if !placed {
                self.message = "Use distinct, unconnected columns at least 500 mm high".into();
                return;
            }
        }
        self.tool = Tool::Beam(Some(c.id));
        self.message = format!("Start C{} · Pick next support", c.id);
    }
    pub(super) fn frame_columns(&mut self) {
        self.cancel();
        let p = &self.editor.plan;
        let pairs = p.project.levels[p.level].adjacent_pairs();
        if pairs.is_empty() {
            self.message = "Add at least two aligned columns".into();
            return;
        }
        let mut added = 0;
        self.editor.edit(|p| {
            for &[a, b] in &pairs {
                let beam = Beam {
                    cutback_tenths_mm: self.beam_cutbacks,
                    ..Beam::new(a, b)
                };
                if beam
                    .span(&p.project.levels[p.level])
                    .is_some_and(|s| s.cut_length.is_some())
                    && p.project.place_beam(p.level, beam)
                {
                    added += 1
                }
            }
        });
        self.message = format!(
            "{added} beams added · {} existing or invalid spans skipped",
            pairs.len() - added
        );
    }
    pub(super) fn paint_beams(
        &self,
        drawing: &mut Drawing,
        origin: Point,
        scale: f32,
        cursor: Option<Point>,
    ) {
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        let screen = |[x, y]: [f32; 2]| origin + point(x, -y) * scale;
        for (i, (beam, span)) in l.spans().enumerate() {
            let pts = span.footprint().map(|pt| screen(pt).to_array());
            let selected = p.beam == Some(i);
            drawing.path(
                rune::shape::Path::new().polygon(pts.to_vec()),
                Some(if selected { 2.5 } else { 1. }),
                rgb(if selected { 0xffffff } else { 0xbcbcbc }),
            );
            if selected || scale >= 65. {
                let at = (Point::from_array(pts[0]) + Point::from_array(pts[2])) * 0.5;
                drawing.label(
                    format!("B{}", beam.id),
                    at + point(5., -22.),
                    12.,
                    rgb(0xffffff),
                );
            }
        }
        if let Tool::Beam(Some(id)) = self.tool
            && let Some(c) = l.columns.iter().find(|c| c.id == id)
            && let Some(at) = cursor
        {
            let center = |c: Column| screen(c.center.map(|v| v as f32 / 1000.));
            let end = self.beam_support(at).map_or(at, center);
            drawing.path(
                rune::shape::Path::new()
                    .move_to(center(*c).to_array())
                    .line_to(end.to_array()),
                Some(2.),
                rgb(0xffffff),
            );
        }
    }
}
