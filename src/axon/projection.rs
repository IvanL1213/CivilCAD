//! Project once per model or orientation change. Drawing and picking use
//! the same fragments, including slab openings and split beam faces.
use super::*;
use rune::shape::Path;

pub(crate) struct Face {
    pub(crate) level: usize,
    id: u64,
    pub(crate) shade: usize,
    pub(crate) rings: Vec<Vec<Point>>,
    // Original member face before visibility splitting. Slabs use their rings.
    corners: Option<Vec<Point>>,
}

impl Face {
    fn contains(&self, at: Point) -> bool {
        let mut winding = 0;
        for ring in &self.rings {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let side = (b - a).perp_dot(at - a);
                if a.y <= at.y && b.y > at.y && side > 0. {
                    winding += 1
                }
                if b.y <= at.y && a.y > at.y && side < 0. {
                    winding -= 1
                }
            }
        }
        winding != 0
    }
    fn edge_distance_squared(&self, at: Point, reach: f32) -> f32 {
        let mut best = f32::INFINITY;
        for ring in &self.rings {
            for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                if at.x < a.x.min(b.x) - reach
                    || at.x > a.x.max(b.x) + reach
                    || at.y < a.y.min(b.y) - reach
                    || at.y > a.y.max(b.y) + reach
                {
                    continue;
                }
                let edge = b - a;
                let t = ((at - a).dot(edge) / edge.length_squared().max(f32::MIN_POSITIVE))
                    .clamp(0., 1.);
                best = best.min(at.distance_squared(a + t * edge));
            }
        }
        best
    }
    fn path(&self, origin: Point, scale: f32) -> Path {
        let mut path = rune::shape::Path::new();
        for ring in &self.rings {
            let mut points = ring.iter().map(|&p| (origin + p * scale).to_array());
            if let Some(first) = points.next() {
                path = path.move_to(first);
                for p in points {
                    path = path.line_to(p);
                }
                path = path.close();
            }
        }
        path
    }
    // Skip artificial edges introduced when sorting intersecting faces.
    pub(crate) fn edges(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.segments(true)
    }
    fn segments(&self, boundary: bool) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.rings
            .iter()
            .flat_map(|ring| {
                ring.iter()
                    .copied()
                    .zip(ring.iter().copied().cycle().skip(1))
            })
            .filter(move |&(a, b)| {
                boundary
                    == self.corners.as_ref().is_none_or(|corners| {
                        corners
                            .iter()
                            .zip(corners.iter().cycle().skip(1))
                            .any(|(&c, &d)| {
                                let axis = (d - c).normalize_or_zero();
                                axis != Point::ZERO
                                    && axis.perp_dot(a - c).abs() < 1e-5
                                    && axis.perp_dot(b - c).abs() < 1e-5
                            })
                    })
            })
    }
    fn outline(&self, origin: Point, scale: f32) -> Path {
        if self.corners.is_none() {
            return self.path(origin, scale);
        }
        let mut outline = Path::new();
        for (a, b) in self.edges() {
            outline = outline
                .move_to((origin + a * scale).to_array())
                .line_to((origin + b * scale).to_array());
        }
        outline
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum VisualStyle {
    #[default]
    Shaded,
    HiddenLine,
    Xray,
}

impl VisualStyle {
    pub const CHOICES: [(Self, &'static str); 3] = [
        (Self::Shaded, "Shaded"),
        (Self::HiddenLine, "Hidden line"),
        (Self::Xray, "X-ray"),
    ];
}

pub struct Display<'a> {
    pub active: usize,
    pub selected: &'a std::collections::BTreeSet<u64>,
    pub hover: Option<u64>,
    pub style: VisualStyle,
}
pub struct Projection {
    pub(crate) faces: Vec<Face>,
}
impl Projection {
    pub fn new(building: &Project, view: View, include: impl Fn(u64) -> bool) -> Self {
        let mut faces = vec![];
        let mut horizontal = vec![];
        let bottom_view = view.orientation.is_bottom();
        let vertical_view = bottom_view || view.orientation.is_top();
        let mut solids = solids(building, view);
        solids.retain(|s| include(s.1));
        let mut remaining = solids.as_slice();
        for (level, floor) in building.levels.iter().enumerate() {
            if !view.visible(level) {
                continue;
            }
            let (group, rest) = remaining.split_at(remaining.partition_point(|s| s.0 == level));
            remaining = rest;
            if let Some(slab) = &floor.slab
                && include(slab.id)
                && let Some((bottom, z)) = view.vertical_range(
                    floor.metres() - slab.thickness_mm as f32 / 1000.,
                    floor.metres(),
                )
            {
                let face_height = if bottom_view { bottom } else { z };
                let at = |[x, y]: [f32; 2], h| view.orientation.screen([x, y, h]);
                let mut surface = Vec::new();
                for room in building.slab_rooms(level) {
                    for ring in room.rings {
                        let mut ring = ring
                            .into_iter()
                            .map(|p| p.map(|x| x as f32 / 1000.))
                            .collect::<Vec<_>>();
                        if let Some(section) = view.section {
                            ring = section.ring(ring);
                        }
                        if ring.is_empty() {
                            continue;
                        }
                        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                            if !vertical_view && at(b, z).x > at(a, z).x {
                                faces.push(Face {
                                    level,
                                    id: slab.id,
                                    shade: 3,
                                    rings: vec![vec![
                                        at(a, z),
                                        at(a, bottom),
                                        at(b, bottom),
                                        at(b, z),
                                    ]],
                                    corners: None,
                                });
                            }
                        }
                        surface.push(ring.into_iter().map(|p| at(p, face_height)).collect());
                    }
                }
                if !surface.is_empty() {
                    let slab_face = Face {
                        level,
                        id: slab.id,
                        shade: 4,
                        rings: surface,
                        corners: None,
                    };
                    if vertical_view {
                        horizontal.push((face_height, slab_face));
                    } else {
                        faces.push(slab_face);
                    }
                }
            }
            if vertical_view {
                for (_, id, solid) in group {
                    let (bottom, top) = solid.split_at(solid.len() / 2);
                    let cap = if bottom_view { bottom } else { top };
                    let ring = cap
                        .iter()
                        .map(|&p| Point::from(view.orientation.project(p)))
                        .collect();
                    horizontal.push((
                        cap[0][2],
                        Face {
                            level,
                            id: *id,
                            shade: 2,
                            rings: vec![ring],
                            corners: None,
                        },
                    ));
                }
                continue;
            }
            let eye = glam::DVec3::new(
                1.,
                -1.,
                std::f64::consts::SQRT_2 * f64::from(view.orientation.pitch).to_radians().tan(),
            );
            for face in visibility::ordered_from(group, eye) {
                let points = face
                    .vertices
                    .into_iter()
                    .map(|v| Point::from(view.orientation.project(v.as_vec3().to_array())))
                    .collect();
                let solid = &group[face.source];
                let corners = visibility::surface(&solid.2, face.side)
                    .into_iter()
                    .map(|p| Point::from(view.orientation.project(p)))
                    .collect();
                faces.push(Face {
                    level,
                    id: solid.1,
                    shade: if face.side.is_some() && floor.roofs.iter().any(|r| r.id == solid.1) {
                        3
                    } else {
                        face.shade
                    },
                    rings: vec![points],
                    corners: Some(corners),
                });
            }
        }
        // Levels can overlap vertically. Sort horizontal surfaces across the whole model.
        if vertical_view {
            horizontal.sort_by(|a, b| {
                if bottom_view {
                    b.0.total_cmp(&a.0)
                } else {
                    a.0.total_cmp(&b.0)
                }
            });
            faces.extend(horizontal.into_iter().map(|(_, face)| face));
        }
        Self { faces }
    }

    #[cfg(test)]
    pub fn element_bounds(&self, level: usize, id: u64) -> Option<(Point, Point)> {
        self.bounds_matching(|face| face.level == level && face.id == id)
    }
    pub fn bounds_for(&self, ids: &std::collections::BTreeSet<u64>) -> Option<(Point, Point)> {
        self.bounds_matching(|face| ids.contains(&face.id))
    }
    pub(crate) fn bounds_matching(
        &self,
        include: impl Fn(&Face) -> bool,
    ) -> Option<(Point, Point)> {
        let mut vertices = self
            .faces
            .iter()
            .filter(|face| include(face))
            .flat_map(|face| face.rings.iter().flatten().copied());
        let first = vertices.next()?;
        Some(vertices.fold((first, first), |(lo, hi), point| {
            (lo.min(point), hi.max(point))
        }))
    }

    /// Exact hits follow the paint order. Nearby edges come last, nearest
    /// first. An element can contribute several fragments but only one stop.
    pub fn hits(&self, at: Point, reach: f32) -> Vec<(usize, u64)> {
        let mut hits = vec![];
        let mut nearby = vec![];
        for f in self.faces.iter().rev() {
            let hit = (f.level, f.id);
            if hits.contains(&hit) {
                continue;
            }
            if f.contains(at) {
                hits.push(hit);
            } else if reach > 0. {
                let d = f.edge_distance_squared(at, reach);
                if d <= reach * reach {
                    nearby.push((d, hit));
                }
            }
        }
        nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, hit) in nearby {
            if !hits.contains(&hit) {
                hits.push(hit);
            }
        }
        hits
    }
    pub fn paint(&self, window: &mut Drawing, origin: Point, scale: f32, display: Display<'_>) {
        let Display {
            active,
            selected,
            hover,
            style,
        } = display;
        let mut overlay = Vec::new();
        for face in &self.faces {
            let palette = if selected.contains(&face.id) {
                [0x454545, 0x252525, 0x646464, 0x252525, 0x454545]
            } else if face.level == active {
                [0xbbbbbb, 0x888888, 0xffffff, 0x777777, 0xc1c1c1]
            } else {
                [0x707070, 0x494949, 0xaaaaaa, 0x777777, 0x989898]
            };
            // Hidden-line fills mask earlier edges. X-ray fills reveal them.
            let fill = match style {
                VisualStyle::HiddenLine => rgb(0x090909),
                VisualStyle::Shaded => rgb(palette[face.shade]),
                VisualStyle::Xray => rgb(palette[face.shade]).alpha(0.24),
            };
            window.path(face.path(origin, scale), None, fill);
            // Adjacent fragments are antialiased separately. Cover just the internal
            // seams so a flight's many horizontal cuts don't stripe nearby walls.
            if style == VisualStyle::Shaded && face.corners.is_some() {
                let mut seams = face.segments(false).peekable();
                if seams.peek().is_some() {
                    let mut path = Path::new();
                    for (a, b) in seams {
                        path = path
                            .move_to((origin + a * scale).to_array())
                            .line_to((origin + b * scale).to_array());
                    }
                    window.path(path, Some(1.), fill);
                }
            }
            let is_selected = selected.contains(&face.id);
            if style != VisualStyle::Shaded || is_selected {
                let ink = if is_selected {
                    rgb(0xffffff)
                } else if face.level == active {
                    rgb(0xb7b7b7)
                } else {
                    rgb(0x777777)
                };
                let ink = if style == VisualStyle::Xray && !is_selected {
                    ink.alpha(0.65)
                } else {
                    ink
                };
                let width = if is_selected { 1.5 } else { 1. };
                window.path(face.outline(origin, scale), Some(width), ink);
            }
            if Some(face.id) == hover {
                overlay.push(face.outline(origin, scale));
            }
        }
        // Keep a cycled candidate legible even when a wall covers it.
        for path in &overlay {
            window.path(path.clone(), Some(3.5), rgb(0x090909));
        }
        for path in overlay {
            window.path(path, Some(1.5), rgb(0xffffff));
        }
    }
}

impl Projection {
    pub fn all_ids(&self) -> std::collections::BTreeSet<u64> {
        self.faces
            .iter()
            .filter(|f| !f.rings.is_empty())
            .map(|f| f.id)
            .collect()
    }
    /// Left-to-right requires the complete projected element. A right-to-left
    /// crossing also includes outlines intersecting the box and faces covering it.
    pub fn boxed(&self, start: Point, end: Point) -> std::collections::BTreeSet<u64> {
        let lo = start.min(end);
        let hi = start.max(end);
        let inside = |p: Point| p.cmpge(lo).all() && p.cmple(hi).all();
        let mut ids = std::collections::BTreeSet::new();
        let mut outside = std::collections::BTreeSet::new();
        for f in &self.faces {
            if f.rings.is_empty() {
                continue;
            }
            if start.x <= end.x {
                if f.rings.iter().flatten().all(|&p| inside(p)) {
                    ids.insert(f.id);
                } else {
                    outside.insert(f.id);
                }
            } else if f.contains(lo)
                || f.rings.iter().any(|ring| {
                    ring.iter()
                        .zip(ring.iter().cycle().skip(1))
                        .any(|(&a, &b)| {
                            if inside(a) {
                                return true;
                            }
                            // Clip the segment parameter to the two axis intervals.
                            let (mut first, mut last) = (0_f32, 1_f32);
                            for axis in 0..2 {
                                let d = b[axis] - a[axis];
                                if d == 0. {
                                    if a[axis] < lo[axis] || a[axis] > hi[axis] {
                                        return false;
                                    }
                                } else {
                                    let t = (lo[axis] - a[axis]) / d;
                                    let u = (hi[axis] - a[axis]) / d;
                                    first = first.max(t.min(u));
                                    last = last.min(t.max(u));
                                }
                            }
                            first <= last
                        })
                })
            {
                ids.insert(f.id);
            }
        }
        ids.retain(|id| !outside.contains(id));
        ids
    }
}
#[test]
fn overlapping_faces_cycle_once_per_element_before_nearby_edges() {
    let face = |id, x| Face {
        level: 0,
        id,
        shade: 2,
        rings: vec![vec![
            point(x, 0.),
            point(x + 1., 0.),
            point(x + 1., 1.),
            point(x, 1.),
        ]],
        corners: None,
    };
    let scene = Projection {
        faces: vec![
            face(1, 0.),
            face(2, 0.),
            face(3, 0.),
            face(2, 0.),
            face(4, 1.05),
            face(5, 1.1),
        ],
    };
    let at = point(0.99, 0.5);
    assert_eq!(scene.hits(at, 0.), [(0, 2), (0, 3), (0, 1)]);
    assert_eq!(
        scene.hits(at, 0.12),
        [(0, 2), (0, 3), (0, 1), (0, 4), (0, 5)]
    );
    assert_eq!(scene.hits(at, 0.08).last(), Some(&(0, 4)));
}

#[test]
fn isolated_slab_uses_room_boundaries_without_showing_the_walls() {
    let project = Project::load(std::path::Path::new("examples/slab.json")).unwrap();
    let floor = &project.levels[0];
    let slab = floor.slab.as_ref().unwrap();
    let view = View::default();
    let projection = Projection::new(&project, view, |id| id == slab.id);
    assert!(projection.element_bounds(0, slab.id).is_some());
    assert!(projection.faces.iter().all(|face| face.id == slab.id));
    let slab_point = view.orientation.screen([-2.5, 2., floor.metres()]);
    assert_eq!(projection.hits(slab_point, 0.), vec![(0, slab.id)]);
}

#[test]
fn top_view_picks_the_highest_surface_even_across_levels() {
    let mut plan = crate::model::Plan::default();
    let mut wall = crate::model::Wall::between([0, 0], [4000, 0]).unwrap();
    wall.height = 7000;
    plan.project.append_wall(0, wall);
    plan.add_level(true);
    plan.project.levels[1].walls[0].height = 3000;
    let first = plan.project.levels[0].walls[0].id;
    let second = plan.project.levels[1].walls[0].id;
    let view = View {
        orientation: Orientation::TOP,
        only: None,
        section: None,
    };
    let point = view.orientation.screen([2., 0., 0.]);
    let projection = Projection::new(&plan.project, view, |_| true);
    assert_eq!(projection.hits(point, 0.), vec![(0, first), (1, second)]);
    let projection = Projection::new(
        &plan.project,
        View {
            only: Some(1),
            ..view
        },
        |_| true,
    );
    assert_eq!(projection.hits(point, 0.), vec![(1, second)]);
}
