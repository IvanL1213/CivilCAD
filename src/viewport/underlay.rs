//! A neighbouring floor can be traced without making it editable.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Underlay {
    Above,
    Below,
}
impl Viewport {
    pub(super) fn reference_level(&self) -> Option<usize> {
        let p = &self.editor.plan;
        match self.underlay? {
            Underlay::Below => p.level.checked_sub(1),
            Underlay::Above => (p.level + 1 < p.project.levels.len()).then_some(p.level + 1),
        }
    }
    pub(super) fn paint_underlay(&self, drawing: &mut Drawing, origin: Point, scale: f32) {
        let Some(index) = self.reference_level() else {
            return;
        };
        let floor = &self.editor.plan.project.levels[index];
        let mut outline = rune::shape::Path::new();
        let mut trace = |points: [[f32; 2]; 4]| {
            let vertices = points.map(|[x, y]| (origin + point(x, -y) * scale).to_array());
            outline = std::mem::take(&mut outline).polygon(vertices.to_vec());
        };
        for w in &floor.walls {
            let mut start = 0.;
            let mut openings = w.inserts.iter().collect::<Vec<_>>();
            openings.sort_by_key(|o| o.offset);
            for o in openings {
                let center = o.offset as f32 / 1000.;
                let half = o.width as f32 / 2000.;
                trace(w.footprint(start, center - half));
                start = center + half;
            }
            trace(w.footprint(start, w.length()));
        }
        for f in &floor.footings {
            trace(f.footprint())
        }
        for (_, span) in floor.spans() {
            trace(span.footprint())
        }
        for c in &floor.columns {
            trace(c.footprint())
        }
        drawing.path(outline, Some(1.), rgb(0x686868));
    }
}
