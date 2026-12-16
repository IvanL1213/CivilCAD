use super::*;
use crate::axon::SectionBox;
use rune::shape::Path;

impl SectionBox {
    fn corners(self) -> [[f32; 3]; 8] {
        std::array::from_fn(|i| {
            self.world(std::array::from_fn(|k| {
                if i & (1 << k) == 0 {
                    self.min[k]
                } else {
                    self.max[k]
                }
            }))
        })
    }
}

impl Viewport {
    pub(super) fn member_angle(&self) -> Option<f32> {
        let p = &self.editor.plan;
        let level = &p.project.levels[p.level];
        if let Some(i) = p.beam {
            return Some(level.beams[i].span(level)?.axis.angle());
        }
        p.selected.map(|i| level.walls[i].angle())
    }
    pub(super) fn box_selection(&mut self) {
        self.fit_box_at(self.section_box.map_or(0., |s| s.angle))
    }
    pub(super) fn fit_box_at(&mut self, angle: f32) {
        let ids = self.selected_ids();
        let Some(section) = SectionBox::around(&self.editor.plan.project, &ids, angle) else {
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
    pub(super) fn apply_box(&mut self, section: SectionBox) {
        self.section_box = Some(section);
        self.cycle = None;
        self.finish_box();
        self.fit_preview();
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
                    let mut p = section.local_center();
                    p[axis] = if i % 2 == 0 {
                        section.min[axis]
                    } else {
                        section.max[axis]
                    };
                    let direction = self.orientation.screen(
                        section.world(std::array::from_fn(|k| if k == axis { 1. } else { 0. })),
                    ) * self.camera.scale;
                    if direction.length_squared() < 1e-6 {
                        return None;
                    }
                    Some((i, self.box_point(section.world(p)), direction))
                })
            })
    }
    fn rotation_handle(&self, section: SectionBox) -> (Point, Point) {
        let mut p = section.local_center();
        p[0] = section.max[0];
        let face = self.box_point(section.world(p));
        let outward = self
            .orientation
            .screen(section.world([1., 0., 0.]))
            .normalize_or_zero();
        (face, face + outward * 30.)
    }
    pub(super) fn rotate_box(&mut self, section: SectionBox, start: Point, delta: Point) {
        // Undo the foreshortening of horizontal directions on screen. Even
        // the Bottom preset can be handled by this same inverse transform.
        let axes = glam::Mat2::from_cols(
            self.orientation.screen([1., 0., 0.]),
            self.orientation.screen([0., 1., 0.]),
        )
        .inverse();
        let a = axes * start;
        let b = axes * (start + delta);
        if b.length_squared() < 4. {
            return;
        }
        let delta_angle = a.perp_dot(b).atan2(a.dot(b)).to_degrees();
        if let Some(rotated) = section.rotated(section.angle + delta_angle) {
            self.section_box = Some(rotated);
            self.cycle = None;
        }
    }
    pub(super) fn box_handle(&self, at: Point) -> Option<Navigation> {
        let section = self.section_box.filter(|_| self.box_handles)?;
        if at.distance(self.rotation_handle(section).1) <= 10. {
            return Some(Navigation::RotateBox(
                section,
                at - self.box_point(section.center()),
            ));
        }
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
        let (face, knob) = self.rotation_handle(section);
        let stem = Path::new()
            .move_to(face.to_array())
            .line_to(knob.to_array());
        d.path(stem.clone(), Some(3.), rgb(0x101010));
        d.path(stem, Some(1.), rgb(0xffffff));
        let circle = Path::new().polygon(
            (0..24)
                .map(|i| {
                    (knob + Point::from_angle(i as f32 * std::f32::consts::TAU / 24.) * 7.)
                        .to_array()
                })
                .collect::<Vec<_>>(),
        );
        d.path(circle.clone(), None, rgb(0x101010));
        d.path(circle, Some(2.), rgb(0xffffff));
        if matches!(self.drag, Some(Navigation::RotateBox(..)))
            || self.cursor.is_some_and(|p| p.distance(knob) <= 10.)
        {
            let at = knob + point(12., -12.);
            let label = format!("Rotate  {:.1}°", section.angle);
            d.rect(
                Bounds {
                    origin: at,
                    size: size(Drawing::label_width(&label, 12.) + 14., 24.),
                },
                rgb(0xffffff),
            );
            d.label(label, at + point(7., 4.), 12., rgb(0x101010));
        }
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
