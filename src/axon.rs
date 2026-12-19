//! Orthographic preview with continuous orbit and four isometric presets.
mod section_box;
mod visibility;
use crate::drawing::*;
use crate::model::Project;
pub use section_box::SectionBox;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Orientation {
    yaw: f32,
    pitch: f32,
}
impl Default for Orientation {
    fn default() -> Self {
        Self::corner(0)
    }
}
impl Orientation {
    const ISO: f32 = 35.26439;
    pub fn corner(i: usize) -> Self {
        Self {
            yaw: (i % 4) as f32 * 90.,
            pitch: Self::ISO,
        }
    }
    pub const TOP: Self = Self {
        yaw: 45.,
        pitch: 90.,
    };

    pub const BOTTOM: Self = Self {
        yaw: 45.,
        pitch: -90.,
    };

    pub fn valid(self) -> bool {
        self.is_bottom()
            || self.is_top()
            || (0.0..=360.).contains(&self.yaw) && (1.0..=89.).contains(&self.pitch)
    }
    pub fn is_bottom(self) -> bool {
        self == Self::BOTTOM
    }
    pub fn is_top(self) -> bool {
        self == Self::TOP
    }
    pub fn preset(self) -> Option<usize> {
        if self.is_top() {
            Some(4)
        } else if self.is_bottom() {
            Some(5)
        } else {
            (0..4).find(|&i| self == Self::corner(i))
        }
    }
    pub fn orbit(self, dx: f32, dy: f32) -> Self {
        // One full turn per 900 points. Keep the camera above the slab.
        Self {
            yaw: (self.yaw + dx * 0.4).rem_euclid(360.),
            pitch: (self.pitch + dy * 0.4).clamp(1., 89.),
        }
    }
    fn rotate(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self.yaw {
            0. => [x, y],
            90. => [-y, x],
            180. => [-x, -y],
            270. => [y, -x],
            _ => {
                let (s, c) = self.yaw.to_radians().sin_cos();
                [x * c - y * s, x * s + y * c]
            }
        }
    }
    fn project(self, [x, y, z]: [f32; 3]) -> [f32; 2] {
        // Preserve the original isometric scale at the preset pitch.
        let (depth, vertical) = if self.is_top() {
            (0.8660254, 0.)
        } else if self.is_bottom() {
            (-0.8660254, 0.)
        } else if self.pitch == Self::ISO {
            (0.5, 1.)
        } else {
            let (s, c) = self.pitch.to_radians().sin_cos();
            (0.8660254 * s, 1.5_f32.sqrt() * c)
        };
        [(x + y) * 0.8660254, (x - y) * depth - z * vertical]
    }
    pub fn screen(self, [x, y, z]: [f32; 3]) -> Point {
        let [x, y] = self.rotate([x, y]);
        let [u, v] = self.project([x, y, z]);
        point(u, v)
    }
}

// Matching counterclockwise rings, bottom followed by top. Clipping can
// create triangle, pentagon and other non-rectangular cut surfaces.
type Solid = (usize, u64, Vec<[f32; 3]>);

fn push_solid(
    solids: &mut Vec<Solid>,
    level: usize,
    id: u64,
    view: View,
    corners: [[f32; 2]; 4],
    z: f32,
    top: f32,
) {
    let Some((z, top)) = view.vertical_range(z, top) else {
        return;
    };
    let mut ring = corners.to_vec();
    if let Some(section) = view.section {
        ring = section.ring(ring);
        if ring.is_empty() {
            return;
        }
    }
    for pt in &mut ring {
        *pt = view.rotate(*pt);
    }
    let depth = |[x, y]: [f32; 2]| x - y;
    let near = (0..ring.len())
        .max_by(|&i, &j| depth(ring[i]).total_cmp(&depth(ring[j])))
        .unwrap();
    let first = (near + ring.len() - 1) % ring.len();
    ring.rotate_left(first);
    let vertices = [z, top]
        .into_iter()
        .flat_map(|h| ring.iter().map(move |&[x, y]| [x, y, h]))
        .collect();
    solids.push((level, id, vertices));
}

#[derive(Default, Clone, Copy, PartialEq)]
pub struct View {
    pub section: Option<SectionBox>,
    pub orientation: Orientation,
    pub only: Option<usize>,
}
impl View {
    fn vertical_range(self, mut bottom: f32, mut top: f32) -> Option<(f32, f32)> {
        if let Some(section) = self.section {
            top = top.min(section.max[2]);
            bottom = bottom.max(section.min[2]);
        }
        (top > bottom).then_some((bottom, top))
    }
    fn rotate(self, p: [f32; 2]) -> [f32; 2] {
        self.orientation.rotate(p)
    }
    fn visible(self, level: usize) -> bool {
        self.only.is_none_or(|i| i == level)
    }
}

fn solids(building: &Project, view: View) -> Vec<Solid> {
    let mut solids = Vec::new();
    for (level, floor) in building.levels.iter().enumerate() {
        if !view.visible(level) {
            continue;
        }
        for (s, gap) in building.flights(level) {
            for side in s.railing.sides.active() {
                panel_solids(
                    &mut solids,
                    level,
                    floor.metres(),
                    view,
                    s.id,
                    s.rail_panels(gap, side),
                );
            }
            for step in s.steps(gap) {
                push_solid(
                    &mut solids,
                    level,
                    s.id,
                    view,
                    step.ring.map(|p| p.map(|x| x as f32)),
                    floor.metres() + step.base as f32,
                    floor.metres() + step.top as f32,
                );
            }
        }
        for roof in &floor.roofs {
            panel_solids(
                &mut solids,
                level,
                floor.metres(),
                view,
                roof.id,
                roof.panels(),
            );
        }
        for f in &floor.footings {
            push_solid(
                &mut solids,
                level,
                f.id,
                view,
                f.footprint(),
                floor.metres() + f.bottom(),
                floor.metres(),
            );
        }
        for (beam, span) in floor.spans() {
            let [bottom, top] = span.heights();
            push_solid(
                &mut solids,
                level,
                beam.id,
                view,
                span.footprint(),
                floor.metres() + bottom,
                floor.metres() + top,
            );
        }
        for c in &floor.columns {
            push_solid(
                &mut solids,
                level,
                c.id,
                view,
                c.footprint(),
                floor.metres(),
                floor.metres() + c.height as f32 / 1000.,
            );
        }
        for wall in &floor.walls {
            for [a, b, base, height] in crate::rooms::render_sections(wall, &floor.walls) {
                let z = floor.metres() + base;
                let top = floor.metres() + height;
                let corners = wall.footprint(a, b);
                if let Some(roof) = floor.attached(wall)
                    && height == f32::from(wall.height) / 1000.
                {
                    panel_solids(
                        &mut solids,
                        level,
                        floor.metres(),
                        view,
                        wall.id,
                        roof.wall_panels(corners, base.into()),
                    );
                } else {
                    push_solid(&mut solids, level, wall.id, view, corners, z, top);
                }
            }
        }
    }
    solids
}

pub fn model_center(building: &Project, only: Option<usize>) -> [f32; 3] {
    center(building, only, |_| true)
}
pub fn set_center(building: &Project, ids: &std::collections::BTreeSet<u64>) -> [f32; 3] {
    center(building, None, |id| ids.contains(&id))
}
fn center(building: &Project, only: Option<usize>, include: impl Fn(u64) -> bool) -> [f32; 3] {
    bounds(building, only, include, glam::DMat2::IDENTITY)
        .map_or([0.; 3], |(lo, hi)| ((lo + hi) * 0.5).to_array())
}
fn bounds(
    building: &Project,
    only: Option<usize>,
    include: impl Fn(u64) -> bool,
    axes: glam::DMat2,
) -> Option<(glam::Vec3, glam::Vec3)> {
    let mut lo = glam::Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for (_, id, vertices) in solids(
        building,
        View {
            only,
            ..View::default()
        },
    ) {
        if !include(id) {
            continue;
        }
        for v in vertices {
            let p = glam::Vec3::from(section_box::transform(axes, v));
            lo = lo.min(p);
            hi = hi.max(p);
        }
    }
    for (i, l) in building.levels.iter().enumerate() {
        if only.is_none_or(|level| level == i)
            && let Some(s) = &l.slab
            && include(s.id)
        {
            for room in crate::rooms::detect(&l.walls) {
                for [x, y] in room.rings.into_iter().flatten() {
                    let p = glam::Vec3::from(section_box::transform(
                        axes,
                        [x as f32 / 1000., y as f32 / 1000., l.metres()],
                    ));
                    lo = lo.min(p);
                    hi = hi.max(p);
                }
            }
            lo.z = lo.z.min(l.metres() - s.thickness_mm as f32 / 1000.);
        }
    }
    hi.is_finite().then_some((lo, hi))
}

pub fn selection_center(plan: &crate::model::Plan) -> Option<[f32; 3]> {
    let l = plan.project.levels.get(plan.level)?;
    let center = |a: crate::model::XY, b: crate::model::XY, h: f32| {
        [
            (a[0] as f32 + b[0] as f32) / 2000.,
            (a[1] as f32 + b[1] as f32) / 2000.,
            l.metres() + h,
        ]
    };
    if let Some(i) = plan.column {
        let c = l.columns.get(i)?;
        Some(center(c.center, c.center, c.height as f32 / 2000.))
    } else if let Some(i) = plan.beam {
        let span = l.beams.get(i)?.span(l)?;
        let [bottom, top] = span.heights();
        let [x, y] = span
            .footprint()
            .map(glam::Vec2::from_array)
            .into_iter()
            .sum::<glam::Vec2>()
            .to_array();
        Some([x / 4., y / 4., l.metres() + (bottom + top) / 2.])
    } else if let Some(i) = plan.footing {
        let pad = l.footings.get(i)?;
        Some(center(pad.center, pad.center, pad.bottom() / 2.))
    } else {
        let wall = l.walls.get(plan.selected?)?;
        Some(center(wall.a, wall.b, wall.height as f32 / 2000.))
    }
}

/// Extents in projected metres, including wall thickness and actual level elevations.
pub fn extents(building: &Project, view: View) -> Option<([f32; 2], [f32; 2])> {
    let mut points = solids(building, view)
        .into_iter()
        .flat_map(|(_, _, corners)| corners)
        .map(|p| view.orientation.project(p))
        .chain(
            building
                .levels
                .iter()
                .enumerate()
                .filter(|(i, _)| view.visible(*i))
                .filter_map(|(_, floor)| {
                    floor
                        .slab
                        .as_ref()
                        .map(|s| (floor, floor.metres() - s.thickness_mm as f32 / 1000.))
                })
                .flat_map(|(floor, z)| {
                    floor.walls.iter().flat_map(move |w| {
                        [w.a, w.b].map(|[x, y]| {
                            let [x, y] = view.rotate([x as f32 / 1000., y as f32 / 1000.]);
                            view.orientation.project([x, y, z])
                        })
                    })
                }),
        );
    let mut min = points.next()?;
    let mut max = min;
    for point in points {
        for axis in 0..2 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    Some((min, max))
}

mod projection;
pub use projection::{Display, Projection, VisualStyle};

#[cfg(test)]
fn pick(building: &Project, view: View, at: Point) -> Option<(usize, u64)> {
    Projection::new(building, view, |_| true)
        .hits(at, 0.)
        .first()
        .copied()
}
#[test]
fn axes() {
    assert_eq!(Orientation::default().project([0., 0., 3.]), [0., -3.]);
    assert_eq!(Orientation::default().project([1., -1., 0.]), [0., 1.]);
}

#[test]
fn projected_elevation_and_height() {
    use crate::model::{Plan, Wall};
    let mut plan = Plan::default();
    assert!(extents(&plan.project, View::default()).is_none());
    plan.project
        .append_wall(0, Wall::between([0, 0], [40, 0]).unwrap());
    let (min, max) = extents(&plan.project, View::default()).unwrap();
    plan.project.shift(0, -1200);
    plan.add_level(true);
    plan.project.shift(1, 500);
    let (bottom, top) = extents(&plan.project, View::default()).unwrap();
    assert!((bottom[1] - min[1] + 2.3).abs() < 0.0001);
    assert!((top[1] - max[1] - 1.2).abs() < 0.0001);
    assert_eq!(min[0], bottom[0]);
}

#[test]
fn angled_model_extents_and_openings() {
    let project = Project::load(std::path::Path::new("examples/angled.json")).unwrap();
    let w = &project.levels[0].walls[1];
    assert_eq!(w.inserts.len(), 2);
    assert!((w.angle() - 37.235).abs() < 0.01);
    assert_eq!(solids(&project, View::default()).len(), 11);
    let (min, max) = extents(&project, View::default()).unwrap();
    assert!(min[0] < -9. && max[0] > 8.);
    let total = project.levels[0]
        .walls
        .iter()
        .map(|w| w.net_volume())
        .sum::<f32>();
    assert!((total - 27.030).abs() < 0.001);
}

#[test]
fn orbit_bounds_contain_all_frame_vertices_at_extreme_pitches() {
    let project = Project::load(std::path::Path::new("examples/frame.json")).unwrap();
    let center = model_center(&project, None);
    assert_eq!(center, [0., 0., 1.8]);
    for dx in [-970., -112.5, 0., 67., 112.5, 870.] {
        for dy in [-500., 0., 500.] {
            let orientation = Orientation::default().orbit(dx, dy);
            let view = View {
                orientation,
                only: None,
                section: None,
            };
            let (lo, hi) = extents(&project, view).unwrap();
            for (_, _, points) in solids(&project, View::default()) {
                for p in points {
                    let projected = orientation.screen(p).to_array();
                    for k in 0..2 {
                        assert!(projected[k] >= lo[k] - 0.001 && projected[k] <= hi[k] + 0.001);
                    }
                }
            }
        }
    }
}

#[test]
fn select_in_3d_respects_wall_cutouts_and_floor_isolation() {
    let mut plan = crate::model::Plan {
        project: Project::load(std::path::Path::new("examples/openings.json")).unwrap(),
        ..Default::default()
    };
    plan.project.levels[0].walls.truncate(1);
    let mut view = View::default();
    let window = view.orientation.screen([-1.3, 5.3, 1.65]);
    assert_eq!(pick(&plan.project, view, window), None);
    let sill = view.orientation.screen([-1.3, 5.3, 0.5]);
    assert_eq!(pick(&plan.project, view, sill), Some((0, 1)));
    plan.add_level(true);
    let upper = view.orientation.screen([-1.3, 5.3, 3.5]);
    assert_eq!(
        pick(&plan.project, view, upper),
        Some((1, plan.project.levels[1].walls[0].id))
    );
    view.only = Some(0);
    assert_eq!(pick(&plan.project, view, upper), None);
}

fn panel_solids(
    solids: &mut Vec<Solid>,
    level: usize,
    elevation: f32,
    view: View,
    id: u64,
    panels: Vec<crate::roofs::Panel>,
) {
    use crate::roofs::clip;
    for panel in panels {
        let bottom = |p| panel.bottom(p) + f64::from(elevation);
        let top = |p| panel.top(p) + f64::from(elevation);
        let mut rings = vec![panel.ring.clone()];
        let mut lo = f64::NEG_INFINITY;
        let mut hi = f64::INFINITY;
        if let Some(b) = view.section {
            lo = b.min[2].into();
            hi = b.max[2].into();
            let ring = b.ring(panel.ring.iter().map(|p| p.map(|v| v as f32)).collect());
            let ring = ring
                .into_iter()
                .map(|p| p.map(f64::from))
                .collect::<Vec<_>>();
            rings = vec![clip(&clip(&ring, |q| top(q) - lo), |q| hi - bottom(q))];
            // Subdivide where either sloping face transitions into a horizontal cut.
            for (z, cut) in [(&bottom as &dyn Fn([f64; 2]) -> f64, lo), (&top, hi)] {
                let mut next = vec![];
                for ring in rings {
                    if ring.iter().any(|&p| z(p) > cut + 1e-8)
                        && ring.iter().any(|&p| z(p) < cut - 1e-8)
                    {
                        next.push(clip(&ring, |q| z(q) - cut));
                        next.push(clip(&ring, |q| cut - z(q)));
                    } else {
                        next.push(ring);
                    }
                }
                rings = next;
            }
        }
        for ring in rings {
            if ring.len() < 3
                || !ring
                    .iter()
                    .any(|&q| bottom(q) < hi - 1e-7 && top(q) > lo + 1e-7)
            {
                continue;
            }
            let mut vertices = Vec::new();
            for upper in [false, true] {
                for &p in &ring {
                    let [x, y] = view.rotate(p.map(|v| v as f32));
                    vertices.push([
                        x,
                        y,
                        (if upper { top(p) } else { bottom(p) }).clamp(lo, hi) as f32,
                    ]);
                }
            }
            solids.push((level, id, vertices));
        }
    }
}

#[test]
fn gable_is_clipped_at_both_section_planes() {
    let project = Project::load(std::path::Path::new("examples/gable.json")).unwrap();
    let section = SectionBox {
        angle: 0.,
        min: [-10., -10., 4.],
        max: [10., 10., 5.],
    };
    let view = View {
        section: Some(section),
        ..Default::default()
    };
    let walls = solids(&project, view)
        .into_iter()
        .filter(|(_, id, _)| *id == 3)
        .collect::<Vec<_>>();
    // Each half contains a slope and a horizontal cap.
    assert_eq!(walls.len(), 4);
    for (_, _, points) in walls {
        assert!(points.iter().all(|p| (4.0..=5.0).contains(&p[2])));
        assert!(points.iter().any(|p| p[2] == 5.));
        assert!(points.iter().any(|p| p[2] == 4.));
    }
}
