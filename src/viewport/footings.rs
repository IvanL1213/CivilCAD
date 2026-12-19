use super::*;
use crate::footings::Footing;

impl Viewport {
    fn pad_at(&self, center: XY) -> Footing {
        let p = &self.editor.plan;
        let [width, depth, thickness] = self.pad_size;
        Footing {
            width,
            depth,
            thickness,
            ..Footing::at(&p.project.levels[p.level], center)
        }
    }
    pub(super) fn selected_pad(&self) -> Option<Footing> {
        let p = &self.editor.plan;
        p.project.levels[p.level].footings.get(p.footing?).copied()
    }
    fn transformed_pad(&self, center: XY, copy: bool) -> Option<(Footing, bool)> {
        let p = &self.editor.plan;
        let floor = &p.project.levels[p.level];
        let mut f = self.selected_pad()?;
        if !copy && f.host.is_some() {
            return None;
        }
        f.center = center;
        f.host = Footing::at(floor, center).host;
        if copy {
            f.id = 0
        }
        let valid = floor.valid_footing(f, if copy { None } else { p.footing });
        Some((f, valid))
    }
    pub(super) fn commit_pad_transform(&mut self, center: XY, copy: bool) {
        let Some((f, true)) = self.transformed_pad(center, copy) else {
            self.message = "Cannot move a linked pad or overlap another footing".into();
            return;
        };
        self.editor.edit(|p| {
            if copy {
                if p.project.place_footing(p.level, f) {
                    p.footing = Some(p.project.levels[p.level].footings.len() - 1);
                }
            } else {
                p.project.levels[p.level].footings[p.footing.unwrap()] = f;
            }
        });
        self.message.clear();
        self.tool = Tool::Select;
    }
    pub(super) fn place_pads(&mut self, points: Vec<XY>) {
        let candidates = points
            .into_iter()
            .map(|center| self.pad_at(center))
            .collect::<Vec<_>>();
        let total = candidates.len();
        let mut count = 0;
        self.editor.edit(|p| {
            for f in candidates {
                if p.project.place_footing(p.level, f) {
                    count += 1
                }
            }
        });
        self.message = format!(
            "{count} footings added · {} occupied positions skipped",
            total - count
        );
    }
    pub(super) fn begin_pad_batch(&mut self, grids: bool) {
        self.cancel();
        self.tool = Tool::PadBatch { grids };
        self.select_pad_targets(true)
    }
    pub(super) fn select_pad_targets(&mut self, all: bool) {
        let p = &self.editor.plan;
        let n = if matches!(self.tool, Tool::PadBatch { grids: true }) {
            p.project.grids.len()
        } else {
            p.project.levels[p.level].columns.len()
        };
        self.pad_targets = vec![all; n];
    }
    pub(super) fn toggle_pad_target(&mut self, at: Point, grids: bool) {
        let pos = self.world(at);
        let p = &self.editor.plan;
        let index = if grids {
            p.project
                .grids
                .iter()
                .enumerate()
                .map(|(i, g)| {
                    (
                        i,
                        (pos[g.axis()] - g.coordinate as f32).abs() * self.camera.scale / 1000.,
                    )
                })
                .filter(|(_, d)| *d <= 8.)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        } else {
            p.project.levels[p.level]
                .columns
                .iter()
                .rposition(|c| c.contains(pos, 5000. / self.camera.scale))
        };
        if let Some(i) = index
            && let Some(marked) = self.pad_targets.get_mut(i)
        {
            *marked = !*marked
        }
    }
    pub(super) fn pad_points(&self) -> Result<Vec<XY>, &'static str> {
        let p = &self.editor.plan;
        if matches!(self.tool, Tool::PadBatch { grids: true }) {
            return crate::columns::grid_positions(
                p.project
                    .grids
                    .iter()
                    .zip(&self.pad_targets)
                    .filter(|(_, marked)| **marked)
                    .map(|(g, _)| g),
            );
        }
        let points = p.project.levels[p.level]
            .columns
            .iter()
            .zip(&self.pad_targets)
            .filter(|(_, marked)| **marked)
            .map(|(c, _)| c.center)
            .collect::<Vec<_>>();
        if points.is_empty() {
            Err("Select at least one column")
        } else {
            Ok(points)
        }
    }
    pub(super) fn finish_pads(&mut self) {
        match self.pad_points() {
            Ok(points) => {
                self.cancel();
                self.place_pads(points)
            }
            Err(e) => self.message = e.into(),
        }
    }
    pub(super) fn paint_pads(
        &self,
        drawing: &mut Drawing,
        origin: Point,
        scale: f32,
        cursor: Option<Point>,
    ) {
        let p = &self.editor.plan;
        let floor = &p.project.levels[p.level];
        let mut paint = |f: Footing, selected: bool, valid: bool| {
            let points = f
                .footprint()
                .map(|[x, y]| (origin + point(x, -y) * scale).to_array());
            drawing.path(
                rune::shape::Path::new().polygon(points.to_vec()),
                Some(if selected { 2. } else { 1. }),
                rgb(if selected { 0xffffff } else { 0xaaaaaa }),
            );
            if selected || scale >= 65. {
                let label = if !valid {
                    "Occupied".into()
                } else if f.id == 0 {
                    f.host
                        .map_or("New footing".into(), |id| format!("Under C{id}"))
                } else {
                    format!("F{}  ·  {:.3} m", f.id, floor.metres() + f.bottom())
                };
                drawing.label(
                    label,
                    Point::from_array(points[3]) + point(0., -20.),
                    12.,
                    rgb(0xffffff),
                );
            }
        };
        for (i, &f) in floor.footings.iter().enumerate() {
            paint(f, p.footing == Some(i), true)
        }
        if matches!(self.tool, Tool::PadBatch { .. })
            && let Ok(points) = self.pad_points()
        {
            let mut preview = floor.clone();
            for pt in points {
                let f = self.pad_at(pt);
                let valid = preview.valid_footing(f, None);
                paint(f, true, valid);
                if valid {
                    preview.footings.push(f)
                }
            }
        }
        if let Tool::PadTransform { copy } = self.tool
            && let Some(at) = cursor
            && let Some((f, valid)) = self.transformed_pad(self.snap(at), copy)
        {
            paint(f, true, valid)
        }
        if self.tool == Tool::Footing
            && let Some(at) = cursor
        {
            let f = self.pad_at(self.snap(at));
            paint(f, true, floor.valid_footing(f, None))
        }
    }
}
