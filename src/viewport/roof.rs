use super::*;
use crate::roofs::Roof;
impl Viewport {
    pub(super) fn selected_roof(&self) -> Option<Roof> {
        let p = &self.editor.plan;
        p.project.levels[p.level]
            .roofs
            .iter()
            .find(|r| Some(r.id) == self.roof_id)
            .copied()
    }
    pub(super) fn start_roof(&mut self) {
        self.cancel();
        self.tool = Tool::Roof;
        self.roof_draft.base = self
            .editor
            .walls()
            .iter()
            .map(|w| i32::from(w.height))
            .max()
            .unwrap_or(3000);
    }
    pub(super) fn roof_from_walls(&self) -> Option<Roof> {
        let mut lo = [i32::MAX; 2];
        let mut hi = [i32::MIN; 2];
        for wall in self.editor.walls() {
            for p in wall.footprint(0., wall.length()) {
                for i in 0..2 {
                    let n = (p[i] * 1000.).round() as i32;
                    lo[i] = lo[i].min(n);
                    hi[i] = hi[i].max(n);
                }
            }
        }
        let roof = self.roof_draft.between(lo, hi);
        (!self.editor.walls().is_empty() && roof.valid()).then_some(roof)
    }
    pub(super) fn finish_roof(&mut self, r: Roof) {
        if !r.valid() {
            self.message = "Roof needs at least 500 mm on each side".into();
            return;
        }
        let mut id = None;
        self.editor.edit(|p| id = p.project.add_roof(p.level, r));
        self.cancel();
        self.roof_id = id;
        self.message = "Roof placed · Edit shape and slope in Properties".into();
    }
    pub(super) fn change_roof(&mut self, change: impl FnOnce(&mut Roof)) {
        if self.tool == Tool::Roof {
            change(&mut self.roof_draft);
        } else if let Some(mut r) = self.selected_roof() {
            change(&mut r);
            if r.valid() {
                if self
                    .editor
                    .walls()
                    .iter()
                    .any(|w| w.top_roof == Some(r.id) && !r.covers(w))
                {
                    self.message =
                        "Roof would miss an attached wall or cut an opening · Detach first".into();
                    return;
                }
                self.editor.edit(|p| {
                    if let Some(old) = p.project.levels[p.level]
                        .roofs
                        .iter_mut()
                        .find(|old| old.id == r.id)
                    {
                        *old = r;
                    }
                });
            }
        }
    }
    pub(super) fn paint_roofs(
        &self,
        d: &mut Drawing,
        origin: Point,
        scale: f32,
        cursor: Option<Point>,
    ) {
        let p = &self.editor.plan;
        let draft = if self.tool == Tool::Roof {
            self.start
                .zip(cursor)
                .map(|(a, b)| self.roof_draft.between(a.point, self.snap(b)))
        } else {
            None
        };
        for r in p.project.levels[p.level].roofs.iter().chain(draft.iter()) {
            let active = r.id == 0 || Some(r.id) == self.roof_id;
            for f in r.panels() {
                let path = rune::shape::Path::new().polygon(
                    f.ring
                        .iter()
                        .map(|&[x, y]| (origin + point(x as f32, -y as f32) * scale).to_array())
                        .collect::<Vec<_>>(),
                );
                d.path(
                    path,
                    Some(if active { 2. } else { 1. }),
                    rgb(if active { 0xffffff } else { 0x858585 }),
                );
            }
        }
    }
}
