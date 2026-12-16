use super::*;
use crate::axon::SectionBox;
use rune::shape::Path;

impl SectionBox {
    fn corners(self) -> [[f32; 3]; 8] {
        std::array::from_fn(|i| {
            std::array::from_fn(|k| {
                if i & (1 << k) == 0 {
                    self.min[k]
                } else {
                    self.max[k]
                }
            })
        })
    }
}

impl Viewport {
    pub(super) fn box_selection(&mut self) {
        let ids = self.selected_ids();
        let Some(section) = SectionBox::around(&self.editor.plan.project, &ids) else {
            return;
        };
        if self.tool != Tool::Preview {
            self.command("3");
            self.set_selection(ids);
        }
        self.section_box = Some(section);
        self.box_handles = true;
        self.cycle = None;
        self.fit_preview();
        self.message.clear();
    }
    pub(super) fn clear_box(&mut self) {
        self.section_box = None;
        self.box_handles = false;
        self.message.clear();
        self.cycle = None;
        self.fit_preview();
    }
    pub(super) fn box_bounds(&self, section: SectionBox) -> ([f32; 2], [f32; 2]) {
        let points = section.corners().map(|p| self.orientation.screen(p));
        let (lo, hi) = points
            .into_iter()
            .fold((points[0], points[0]), |(lo, hi), p| (lo.min(p), hi.max(p)));
        (lo.to_array(), hi.to_array())
    }
    fn box_point(&self, p: [f32; 3]) -> Point {
        self.camera.origin(self.bounds.get()) + self.orientation.screen(p) * self.camera.scale
    }
    fn handles(&self) -> impl Iterator<Item = (usize, Point, Point)> + '_ {
        self.section_box
            .filter(|_| self.box_handles)
            .into_iter()
            .flat_map(move |section| {
                (0..6).filter_map(move |i| {
                    let axis = i / 2;
                    let mut p = section.center();
                    p[axis] = if i % 2 == 0 {
                        section.min[axis]
                    } else {
                        section.max[axis]
                    };
                    let direction = self
                        .orientation
                        .screen(std::array::from_fn(|k| if k == axis { 1. } else { 0. }))
                        * self.camera.scale;
                    if direction.length_squared() < 1e-6 {
                        return None;
                    }
                    Some((i, self.box_point(p), direction))
                })
            })
    }
    pub(super) fn box_handle(&self, at: Point) -> Option<Navigation> {
        let section = self.section_box?;
        self.handles()
            .filter(|(_, p, _)| at.distance(*p) <= 9.)
            .min_by(|a, b| at.distance(a.1).total_cmp(&at.distance(b.1)))
            .map(|(i, _, axis)| Navigation::ResizeBox(section, i, axis))
    }
    pub(super) fn resize_box(
        &mut self,
        mut section: SectionBox,
        i: usize,
        axis: Point,
        delta: Point,
    ) {
        let k = i / 2;
        if delta == Point::ZERO {
            self.section_box = Some(section);
            return;
        }
        let distance = delta.dot(axis) / axis.length_squared();
        let min = i.is_multiple_of(2);
        let start = if min { section.min[k] } else { section.max[k] };
        let pos = ((start + distance) * 1000.).round() / 1000.;
        if min {
            section.min[k] = pos.clamp(-20000., section.max[k] - 0.001);
        } else {
            section.max[k] = pos.clamp(section.min[k] + 0.001, 20000.);
        }
        if section.valid() {
            self.section_box = Some(section);
        }
        self.cycle = None;
    }
    pub(super) fn finish_box(&mut self) {
        let ids = self.selected_ids();
        let visible = self.projection().all_ids();
        if visible.is_empty() {
            self.message = "Section box is empty · drag a face or clear the box".into();
        } else {
            self.message.clear();
        }
        if !ids.is_subset(&visible) {
            self.set_selection(ids.intersection(&visible).copied().collect());
        }
    }
    pub(super) fn paint_box(&self, d: &mut Drawing) {
        let Some(section) = self.section_box.filter(|_| self.box_handles) else {
            return;
        };
        let corners = section.corners().map(|p| self.box_point(p));
        let mut path = Path::new();
        for i in 0..8 {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    path = path
                        .move_to(corners[i].to_array())
                        .line_to(corners[i | bit].to_array());
                }
            }
        }
        d.path(path.clone(), Some(2.5), rgb(0x101010).alpha(0.5));
        d.path(path, Some(1.), rgb(0xffffff).alpha(0.7));
        for (i, p, _) in self.handles() {
            let active = matches!(self.drag,Some(Navigation::ResizeBox(_,j,_)) if i==j);
            let hover = self.cursor.is_some_and(|at| p.distance(at) <= 9.);
            for (r, color) in [(6., 0x111111), (4., 0xffffff)] {
                d.rect(
                    Bounds {
                        origin: p - Point::splat(r),
                        size: size(2. * r, 2. * r),
                    },
                    rgb(color),
                );
            }
            if active || (hover && self.drag.is_none()) {
                let value = if i % 2 == 0 {
                    section.min[i / 2]
                } else {
                    section.max[i / 2]
                };
                let label = format!(
                    "{}  {:.3} m",
                    ["−X", "+X", "−Y", "+Y", "−Z", "+Z"][i],
                    value
                );
                let at = p + point(10., -12.);
                d.rect(
                    Bounds {
                        origin: at,
                        size: size(Drawing::label_width(&label, 12.) + 14., 24.),
                    },
                    rgb(0xffffff),
                );
                d.label(label, at + point(7., 4.), 12., rgb(0x101010));
            }
        }
    }
}
