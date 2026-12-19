use super::*;
use crate::stairs::Stair;
impl Viewport {
    pub(super) fn selected_stair(&self) -> Option<(Stair, i32)> {
        let p = &self.editor.plan;
        p.project
            .flights(p.level)
            .find(|(s, _)| Some(s.id) == self.stair_id)
    }
    pub(super) fn stair_gap(&self) -> Option<i32> {
        let p = &self.editor.plan;
        p.project
            .gap(p.level)
            .filter(|gap| (300..=20000).contains(gap))
    }
    pub(super) fn change_stair(&mut self, change: impl FnOnce(&mut Stair)) {
        if self.tool == Tool::Stair {
            change(&mut self.stair_draft);
        } else if let Some((mut s, gap)) = self.selected_stair() {
            change(&mut s);
            if s.valid(gap) {
                self.editor.edit(|p| {
                    if let Some(old) = p.project.levels[p.level]
                        .stairs
                        .iter_mut()
                        .find(|f| f.id == s.id)
                    {
                        *old = s;
                    }
                });
            }
        }
    }
    fn flight_to(&self, end: XY) -> Option<Stair> {
        let start = self.start?.point;
        let direction = [0, 1].map(|i| end[i].saturating_sub(start[i]));
        let s = Stair {
            start,
            direction,
            ..self.stair_draft
        };
        s.valid(self.stair_gap()?).then_some(s)
    }
    pub(super) fn stair_click(&mut self, target: SnapTarget) {
        if self.stair_gap().is_none() {
            return;
        }
        if self.start.is_none() {
            self.start = Some(target);
            return;
        }
        if let Some(s) = self.flight_to(target.point) {
            let mut id = None;
            self.editor.edit(|p| {
                if s.id == 0 {
                    id = p.project.add_stair(p.level, s);
                } else if let Some(old) = p.project.levels[p.level]
                    .stairs
                    .iter_mut()
                    .find(|old| old.id == s.id)
                {
                    *old = s;
                    id = Some(s.id);
                }
            });
            self.cancel();
            self.stair_id = id;
        }
    }
    pub(super) fn paint_stairs(
        &self,
        d: &mut Drawing,
        origin: Point,
        scale: f32,
        cursor: Option<Point>,
    ) {
        let p = &self.editor.plan;
        let screen =
            |[x, y]: [f64; 2]| (origin + point(x as f32, -y as f32) * (scale / 1000.)).to_array();
        if p.level > 0
            && p.project.levels[p.level].slab.is_some()
            && !p.project.levels[p.level - 1].stairs.is_empty()
        {
            let cuts = p.project.slab_geometry(p.level).1;
            for (s, gap) in p
                .project
                .flights(p.level - 1)
                .filter(|(s, _)| cuts.contains(&s.id))
            {
                let ring = s.footprint(gap).map(screen);
                d.path(
                    rune::shape::Path::new().polygon(ring),
                    Some(1.5),
                    rgb(0xaaaaaa),
                );
                d.label(
                    "OPEN".into(),
                    Point::from(screen(s.footprint(gap)[0])),
                    11.,
                    rgb(0xcccccc),
                );
            }
        }
        let draft = if self.tool == Tool::Stair {
            cursor
                .and_then(|c| self.flight_to(self.snap(c)))
                .zip(self.stair_gap())
        } else {
            None
        };
        for (s, gap) in p.project.flights(p.level).chain(draft) {
            let active = s.id == 0
                || (self.tool == Tool::Stair && Some(s) == draft.map(|d| d.0))
                || self.stair_id == Some(s.id);
            let mut path = rune::shape::Path::new();
            for [a, b] in s.lines(gap) {
                path = path.move_to(screen(a)).line_to(screen(b));
            }
            let ink = rgb(if active { 0xffffff } else { 0xbcbcbc });
            d.path(path, Some(if active { 1.8 } else { 1. }), ink);
            d.label(
                "UP".into(),
                Point::from(screen(s.start.map(f64::from))) + point(3., -3.),
                11.,
                ink,
            );
        }
    }
}
