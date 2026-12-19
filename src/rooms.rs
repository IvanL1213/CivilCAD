//! Planar faces bounded by wall centrelines. Splits are local to the analysis,
//! so a partition crossing a host does not change host or opening IDs.
use crate::model::{Project, Wall, XY};
use std::collections::{BTreeMap, BTreeSet};

type Node = [i64; 2];
type Point = [f64; 2];
// Quantise intersections far below the model grid to coalesce concurrent edges.
const SCALE: f64 = 10_000.;
fn node([x, y]: XY) -> Node {
    [x as i64 * SCALE as i64, y as i64 * SCALE as i64]
}
fn point([x, y]: Node) -> Point {
    [x as f64 / SCALE, y as f64 / SCALE]
}
fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}
fn signed_area(ring: &[Point]) -> f64 {
    let origin = ring[0];
    edges(ring)
        .map(|(a, b)| cross(sub(a, origin), sub(b, origin)))
        .sum::<f64>()
        / 2_000_000.
}
fn contains(ring: &[Point], [x, y]: Point) -> bool {
    edges(ring)
        .filter(|(a, b)| {
            (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        })
        .count()
        % 2
        == 1
}
pub struct Room {
    pub rings: Vec<Vec<Point>>,
    pub area: f64,
    pub label: (Point, f64),
}
impl Room {
    pub fn includes(&self, p: [f32; 2]) -> bool {
        self.rings
            .iter()
            .filter(|ring| contains(ring, p.map(f64::from)))
            .count()
            % 2
            == 1
    }
    // Sample a small grid once per boundary change and retain the point
    // with most space for a tag, including inside concave rooms.
    fn label_position(&self) -> (Point, f64) {
        let mut lo = self.rings[0][0];
        let mut hi = lo;
        for &p in &self.rings[0] {
            for i in 0..2 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
        let mut best = ([0., 0.], 0.);
        for x in [5, 4, 6, 3, 7, 2, 8, 1, 9] {
            for y in [5, 4, 6, 3, 7, 2, 8, 1, 9] {
                let p = [
                    lo[0] + (hi[0] - lo[0]) * x as f64 / 10.,
                    lo[1] + (hi[1] - lo[1]) * y as f64 / 10.,
                ];
                if !self.includes(p.map(|v| v as f32)) {
                    continue;
                }
                let radius = self
                    .rings
                    .iter()
                    .flat_map(|r| edges(r))
                    .map(|(a, b)| {
                        let [u, v] = sub(b, a);
                        let [dx, dy] = sub(p, a);
                        let t = ((dx * u + dy * v) / (u * u + v * v)).clamp(0., 1.);
                        (dx - u * t).hypot(dy - v * t)
                    })
                    .fold(f64::INFINITY, f64::min);
                if radius > best.1 {
                    best = (p, radius);
                }
            }
        }
        best
    }
    pub fn perimeter(&self) -> f64 {
        self.rings
            .iter()
            .flat_map(|r| edges(r))
            .map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]))
            .sum::<f64>()
            / 1000.
    }
}

fn split_points(w: &Wall, walls: &[Wall]) -> BTreeSet<Node> {
    let mut cuts = BTreeSet::from([node(w.a), node(w.b)]);
    let a = w.a.map(f64::from);
    let u = sub(w.b.map(f64::from), a);
    for other in walls {
        if (0..2).any(|k| {
            w.a[k].max(w.b[k]) < other.a[k].min(other.b[k])
                || other.a[k].max(other.b[k]) < w.a[k].min(w.b[k])
        }) {
            continue;
        }
        let c = other.a.map(f64::from);
        let v = sub(other.b.map(f64::from), c);
        let den = cross(u, v);
        let diff = sub(c, a);
        if den == 0. {
            if cross(diff, u) == 0. {
                for p in [other.a, other.b] {
                    if (0..2).all(|k| (w.a[k].min(w.b[k])..=w.a[k].max(w.b[k])).contains(&p[k])) {
                        cuts.insert(node(p));
                    }
                }
            }
        } else {
            let t = cross(diff, v) / den;
            let s = cross(diff, u) / den;
            if (0. ..=1.).contains(&t) && (0. ..=1.).contains(&s) {
                cuts.insert([0, 1].map(|k| ((a[k] + t * u[k]) * SCALE).round() as i64));
            }
        }
    }
    cuts
}

/// Divide only rendered faces at junctions to keep near spans in front of far spans.
pub fn render_sections(w: &Wall, walls: &[Wall]) -> Vec<[f32; 4]> {
    let mut stations = split_points(w, walls)
        .into_iter()
        .filter(|&p| p != node(w.a) && p != node(w.b))
        .map(|p| {
            let [x, y] = sub(point(p), w.a.map(f64::from));
            (x.hypot(y) / 1000.) as f32
        })
        .collect::<Vec<_>>();
    stations.sort_by(f32::total_cmp);
    let mut result = vec![];
    for [mut a, b, z, top] in w.sections() {
        for &s in &stations {
            if s > a && s < b {
                result.push([a, s, z, top]);
                a = s;
            }
        }
        result.push([a, b, z, top]);
    }
    result
}

fn graph(walls: &[Wall]) -> BTreeMap<Node, Vec<Node>> {
    let mut graph: BTreeMap<Node, Vec<Node>> = BTreeMap::new();
    for w in walls {
        let cuts = split_points(w, walls);
        for (&a, &b) in cuts.iter().zip(cuts.iter().skip(1)) {
            graph.entry(a).or_default().push(b);
            graph.entry(b).or_default().push(a);
        }
    }
    for (&v, neighbours) in &mut graph {
        let bearing = |p: Node| ((p[1] - v[1]) as f64).atan2((p[0] - v[0]) as f64);
        neighbours.sort_by(|&a, &b| bearing(a).total_cmp(&bearing(b)).then(a.cmp(&b)));
        neighbours.dedup();
    }
    graph
}

pub fn detect(walls: &[Wall]) -> Vec<Room> {
    let graph = graph(walls);
    let mut seen = BTreeSet::new();
    let mut rooms = vec![];
    let mut outside = vec![];
    for (&start, neighbours) in &graph {
        for &next in neighbours {
            let (mut a, mut b) = (start, next);
            let mut path = vec![a];
            let mut positions = BTreeMap::from([(a, 0)]);
            while seen.insert((a, b)) {
                // Split a walk at repeated vertices. A dangling edge gives a
                // two-vertex walk and contributes no perimeter.
                if let Some(&i) = positions.get(&b) {
                    let ring = path[i..].iter().copied().map(point).collect::<Vec<_>>();
                    for v in path.drain(i + 1..) {
                        positions.remove(&v);
                    }
                    if ring.len() >= 3 {
                        let area = signed_area(&ring);
                        if area > 0. {
                            rooms.push(Room {
                                rings: vec![ring],
                                area,
                                label: ([0., 0.], 0.),
                            });
                        } else if area < 0. {
                            outside.push(ring);
                        }
                    }
                } else {
                    positions.insert(b, path.len());
                    path.push(b);
                }
                // Clockwise neighbour of the incoming reverse edge keeps the
                // face on the left of the walk.
                let fan = &graph[&b];
                let i = fan.iter().position(|&v| v == a).unwrap();
                (a, b) = (b, fan[(i + fan.len() - 1) % fan.len()]);
            }
        }
    }
    // A disconnected inner loop cuts a hole in its smallest enclosing face.
    for ring in outside {
        let [dx, dy] = sub(ring[1], ring[0]);
        let epsilon = 1e-8 / dx.hypot(dy);
        let sample = [
            ring[0][0] + dx * 0.5 - dy * epsilon,
            ring[0][1] + dy * 0.5 + dx * epsilon,
        ];
        if let Some(parent) = rooms
            .iter_mut()
            .filter(|r| contains(&r.rings[0], sample))
            .min_by(|a, b| signed_area(&a.rings[0]).total_cmp(&signed_area(&b.rings[0])))
        {
            parent.area += signed_area(&ring);
            parent.rings.push(ring);
        }
    }
    for room in &mut rooms {
        room.label = room.label_position();
    }
    rooms
}
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    pub number: String,
    pub name: String,
    pub point: Point,
}

impl Tag {
    pub fn title(&self) -> String {
        format!("{} {}", self.number, self.name)
    }
    pub fn check(&self) -> Result<(), &'static str> {
        if self.number.is_empty()
            || self.number.len() > 10
            || !self.number.as_bytes()[0].is_ascii_alphanumeric()
            || !self
                .number
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-._".contains(&c))
        {
            return Err("Use 1–10 letters or digits with optional . - _");
        }
        if self.name.is_empty()
            || self.name.len() > 24
            || self.name.trim() != self.name
            || self.name.starts_with(['=', '+', '-', '@'])
            || !self.name.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        {
            return Err("Use a name of 1–24 printable ASCII characters");
        }
        if self
            .point
            .iter()
            .any(|x| !x.is_finite() || x.abs() > 10_000_000.)
        {
            return Err("Invalid room point");
        }
        Ok(())
    }
}

pub fn valid_tags(tags: &[Tag]) -> bool {
    let mut numbers = BTreeSet::new();
    tags.iter()
        .all(|t| t.check().is_ok() && numbers.insert(t.number.to_ascii_lowercase()))
}

/// Resolve by an interior model point, never by polygon iteration order.
/// On a boundary or after two rooms merge, retain the displaced tags for review.
pub struct Assignments {
    pub slots: Vec<Option<usize>>,
    pub conflict: Vec<bool>,
    pub unresolved: Vec<usize>,
}
impl Assignments {
    pub fn new(rooms: &[Room], tags: &[Tag]) -> Self {
        let mut slots = vec![None; rooms.len()];
        let mut conflict = vec![false; rooms.len()];
        for (index, tag) in tags.iter().enumerate() {
            let p = tag.point;
            let Some(i) = rooms.iter().position(|r| {
                r.rings.iter().filter(|ring| contains(ring, p)).count() % 2 == 1
                    && !r.rings.iter().flat_map(|ring| edges(ring)).any(|(a, b)| {
                        let [x, y] = sub(b, a);
                        let [u, v] = sub(p, a);
                        let length = x.hypot(y);
                        (x * v - y * u).abs() <= 1e-6 * length
                            && (0. ..=length * length).contains(&(u * x + v * y))
                    })
            }) else {
                continue;
            };
            if slots[i].is_some() {
                conflict[i] = true;
            }
            slots[i] = Some(index);
        }
        for (slot, bad) in slots.iter_mut().zip(&conflict) {
            if *bad {
                *slot = None;
            }
        }
        let assigned: BTreeSet<_> = slots.iter().flatten().copied().collect();
        let unresolved = (0..tags.len()).filter(|i| !assigned.contains(i)).collect();
        Self {
            slots,
            unresolved,
            conflict,
        }
    }
    pub fn title(&self, tags: &[Tag], index: usize) -> String {
        if self.conflict[index] {
            return "Review labels".into();
        }
        self.slots[index].map_or_else(|| format!("Room {}", index + 1), |i| tags[i].title())
    }
}

pub fn schedule(project: &Project) -> String {
    crate::schedule::csv(
        project,
        &crate::schedule::Options::default().rows(project, 0),
    )
}

#[derive(Default)]
pub struct Cache {
    segments: Vec<(XY, XY)>,
    rooms: std::rc::Rc<Vec<Room>>,
}
impl Cache {
    pub fn get(&mut self, walls: &[Wall]) -> std::rc::Rc<Vec<Room>> {
        if !self
            .segments
            .iter()
            .copied()
            .eq(walls.iter().map(|w| (w.a, w.b)))
        {
            self.segments = walls.iter().map(|w| (w.a, w.b)).collect();
            self.rooms = std::rc::Rc::new(detect(walls));
        }
        self.rooms.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(lo: i32, hi: i32) -> Vec<Wall> {
        let corners = [[lo, lo], [lo, hi], [hi, hi], [hi, lo]];
        (0..4)
            .map(|i| Wall::between(corners[i], corners[(i + 1) % 4]).unwrap())
            .collect()
    }
    #[test]
    fn partition_and_crossing() {
        let mut walls = rect(0, 10000);
        walls.push(Wall::between([5000, 0], [5000, 10000]).unwrap());
        walls.push(Wall::between([-1000, 5000], [10000, 5000]).unwrap());
        walls.push(Wall::between([1000, 0], [2000, 0]).unwrap());
        let rooms = detect(&walls);
        assert_eq!(rooms.len(), 4);
        assert!(rooms.iter().all(|r| r.area == 25. && r.perimeter() == 20.));
    }
    #[test]
    fn nested_and_dangling() {
        let mut walls = rect(0, 10000);
        walls.extend(rect(2500, 7500));
        walls.push(Wall::between([500, 0], [500, 1000]).unwrap());
        let rooms = detect(&walls);
        assert_eq!(rooms.len(), 2);
        let outer = rooms.iter().find(|r| r.includes([1000., 1000.])).unwrap();
        assert!(!outer.includes([5000., 5000.]));
        assert!(outer.includes(outer.label.0.map(|v| v as f32)));
        assert_eq!((outer.area, outer.perimeter()), (75., 60.));
        walls.pop();
        walls.pop();
        assert_eq!(detect(&walls).len(), 1);
    }
    #[test]
    fn diagonal_and_gap() {
        let mut walls = rect(0, 4000);
        walls.pop();
        assert!(detect(&walls).is_empty());
        walls.push(Wall::between([0, 0], [4000, 4000]).unwrap());
        assert_eq!(detect(&walls)[0].area, 8.);
    }
}

#[test]
fn example_schedule_and_cache_follow_boundary_edits() {
    let mut project = Project::load(std::path::Path::new("examples/rooms.json")).unwrap();
    let mut cache = Cache::default();
    let rooms = cache.get(&project.levels[0].walls);
    assert_eq!(rooms.len(), 4);
    assert_eq!(rooms.iter().map(|room| room.area).sum::<f64>(), 140.);
    assert_eq!(schedule(&project).lines().count(), 5);
    project.levels[0].walls.pop();
    assert_eq!(cache.get(&project.levels[0].walls).len(), 2);
    assert_eq!(schedule(&project).lines().count(), 3);
}

#[test]
fn crossed_walls_are_split_for_display_only() {
    let project = Project::load(std::path::Path::new("examples/rooms.json")).unwrap();
    let walls = &project.levels[0].walls;
    assert_eq!(
        render_sections(&walls[7], walls),
        vec![[0., 7.5, 0., 3.], [7.5, 15., 0., 3.]]
    );
    assert_eq!(walls[7].length(), 15.);
}

#[cfg(test)]
mod tag_tests {
    use super::*;
    use crate::model::Editor;
    use std::path::Path;

    fn sample() -> Project {
        Project::load(Path::new("examples/named-rooms.json")).unwrap()
    }

    #[test]
    fn names_follow_interior_points_not_room_order() {
        let mut p = sample();
        let floor = &mut p.levels[0];
        let mut spaces = detect(&floor.walls);
        spaces.reverse();
        let labels = Assignments::new(&spaces, &floor.tags);
        assert!(labels.unresolved.is_empty());
        for (i, room) in spaces.iter().enumerate() {
            if let Some(j) = labels.slots[i] {
                assert!(room.includes(floor.tags[j].point.map(|v| v as f32)));
            }
        }
        let doc = String::from_utf8(crate::sheets::pdf(&p)).unwrap();
        for name in ["101 Studio", "102 Meeting"] {
            assert!(doc.contains(name));
        }
        let csv = schedule(&p);
        assert_eq!(csv.matches(",Placed").count(), 2);
        assert_eq!(csv.matches(",Unnamed").count(), 2);
    }

    #[test]
    fn merged_labels_are_recoverable_and_do_not_duplicate_quantities() {
        let mut e = Editor::default();
        e.plan.project = sample();
        let before = e.plan.project.clone();
        e.edit(|p| p.project.levels[0].walls.retain(|w| w.id != 9));
        let rooms = detect(e.walls());
        let labels = Assignments::new(&rooms, &e.plan.project.levels[0].tags);
        assert_eq!(labels.unresolved, [0, 1]);
        assert_eq!(labels.conflict.iter().filter(|&&c| c).count(), 1);
        let csv = schedule(&e.plan.project);
        assert_eq!(csv.matches(",Review").count(), 3);
        assert_eq!(
            csv.lines()
                .skip(1)
                .filter_map(|row| row.split(',').nth(3)?.parse::<f64>().ok())
                .sum::<f64>(),
            140.
        );
        let dest = rooms.iter().find(|r| r.area == 60.).unwrap().label.0;
        e.edit(|p| p.project.levels[0].tags[0].point = dest);
        assert_eq!(schedule(&e.plan.project).matches(",Placed").count(), 2);
        e.history(false);
        e.history(false);
        assert_eq!(before, e.plan.project);
        e.edit(|p| p.add_level(true));
        assert_eq!(e.plan.project.levels[1].tags, before.levels[0].tags);
    }

    #[test]
    fn boundary_points_are_unresolved_and_invalid_metadata_is_blocked() {
        let p = sample();
        let mut tags = p.levels[0].tags.clone();
        tags[0].point = [0., 1000.];
        let labels = Assignments::new(&detect(&p.levels[0].walls), &tags);
        assert_eq!(labels.unresolved, [0]);
        tags[0].number = tags[1].number.clone();
        assert!(!valid_tags(&tags));
        tags[0].number = "A.12".into();
        assert!(valid_tags(&tags));
        tags[1].name = "=formula".into();
        assert!(!valid_tags(&tags));
    }
}

impl Room {
    // A hole must be strictly inside one slab region. Check every boundary
    // segment in flight coordinates, including courtyards and prior holes.
    pub fn cut_stair(&mut self, mut rect: [Point; 4]) -> bool {
        if !self.includes(rect[0].map(|x| x as f32)) {
            return false;
        }
        let origin = glam::DVec2::from_array(rect[0]);
        let along = glam::DVec2::from_array(rect[1]) - origin;
        let across = glam::DVec2::from_array(rect[3]) - origin;
        let local = |p: Point| {
            let d = glam::DVec2::from_array(p) - origin;
            [
                d.dot(along) / along.length_squared(),
                d.dot(across) / across.length_squared(),
            ]
        };
        for (a, b) in self.rings.iter().flat_map(|r| edges(r)) {
            let (a, b) = (local(a), local(b));
            let (mut lo, mut hi) = (0_f64, 1_f64);
            for k in 0..2 {
                let d = b[k] - a[k];
                if d.abs() < 1e-10 {
                    if !(-1e-9..=1. + 1e-9).contains(&a[k]) {
                        lo = 2.;
                        break;
                    }
                } else {
                    let t = -a[k] / d;
                    let u = (1. - a[k]) / d;
                    lo = lo.max(t.min(u));
                    hi = hi.min(t.max(u));
                }
            }
            if lo <= hi + 1e-9 {
                return false;
            }
        }
        if signed_area(&self.rings[0]).signum() == signed_area(&rect).signum() {
            rect.reverse();
        }
        self.area -= signed_area(&rect).abs();
        self.rings.push(rect.to_vec());
        true
    }
}
