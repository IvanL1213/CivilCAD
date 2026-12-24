use crate::dimensions::{Anchor, Dimension};
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

/// Plan coordinates in millimetres.
pub type XY = [i32; 2];
fn legacy_point([x, y]: XY) -> Option<XY> {
    Some([x.checked_mul(100)?, y.checked_mul(100)?])
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Opening {
    Door,
    Window,
}
impl Opening {
    pub fn width(self) -> i32 {
        match self {
            Self::Door => 900,
            Self::Window => 1200,
        }
    }
    pub fn sill(self) -> i32 {
        match self {
            Self::Door => 0,
            Self::Window => 900,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Insert {
    pub id: u64,
    pub kind: Opening,
    /// Centre measured in millimetres from the wall's first endpoint.
    pub offset: i32,
    pub width: i32,
    pub height: i32,
    pub sill: i32,
    #[serde(default)]
    pub hinge_at_end: bool,
    #[serde(default)]
    pub swing_left: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Property {
    Offset,
    Width,
    Height,
    Sill,
}
impl Insert {
    pub fn new(id: u64, kind: Opening, offset: i32) -> Self {
        Self {
            id,
            kind,
            offset,
            width: kind.width(),
            height: 2100 - kind.sill(),
            sill: kind.sill(),
            hinge_at_end: false,
            swing_left: false,
        }
    }
    pub fn changed(&self, field: Property, delta: i32) -> Self {
        let mut result = self.clone();
        let target = match field {
            Property::Offset => &mut result.offset,
            Property::Width => &mut result.width,
            Property::Height => &mut result.height,
            Property::Sill => &mut result.sill,
        };
        *target += delta;
        result
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall_type: Option<usize>,
    pub id: u64,
    pub a: XY,
    pub b: XY,
    pub width: u16,
    pub height: u16,
    pub inserts: Vec<Insert>,
    #[serde(default)]
    pub to_next: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top_roof: Option<u64>,
}
fn grid_steps([x, y]: [i64; 2]) -> i64 {
    let (mut a, mut b) = (x.abs(), y.abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Wall {
    pub fn midpoint(&self) -> Option<XY> {
        let sum = [0, 1].map(|i| i64::from(self.a[i]) + i64::from(self.b[i]));
        sum.iter()
            .all(|v| v % 2 == 0)
            .then(|| sum.map(|v| (v / 2) as i32))
    }

    pub(crate) fn grid_vector(&self, mm: u32) -> Result<XY, String> {
        if mm == 0 || mm > 28_284_272 {
            return Err("Distance outside model limits".into());
        }
        let [dx, dy] = [self.b[0] - self.a[0], self.b[1] - self.a[1]];
        let gcd = grid_steps([i64::from(dx), i64::from(dy)]) as i32;
        let (x, y) = (dx / gcd, dy / gcd);
        let step = f64::from(x).hypot(f64::from(y));
        let count = (f64::from(mm) / step).round().max(1.);
        let nearest = (count * step).round() as u32;
        if nearest != mm {
            return Err(format!("Nearest distance on this bearing is {nearest} mm"));
        }
        Ok([x * count as i32, y * count as i32])
    }

    pub(crate) fn overlaps_parallel(&self, other: &Wall) -> bool {
        let delta = |a: XY, b: XY| [0, 1].map(|i| i64::from(b[i] - a[i]));
        let [x, y] = delta(self.a, self.b);
        let [u, v] = delta(other.a, other.b);
        if x * v != y * u {
            return false;
        }
        let [dx, dy] = delta(self.a, other.a);
        let norm = x * x + y * y;
        let start = dx * x + dy * y;
        let end = start + u * x + v * y;
        if start.max(end) <= 0 || start.min(end) >= norm {
            return false;
        }
        let separation = (x * dy - y * dx).abs() as f64 / (norm as f64).sqrt();
        separation < (f64::from(self.width) + f64::from(other.width)) / 2.
    }

    /// Project onto the original centreline. Only interior lattice points
    /// preserve its bearing without changing the model coordinate system.
    pub fn split_point(&self, cursor: [f32; 2]) -> Result<XY, &'static str> {
        let v = [0, 1].map(|i| i64::from(self.b[i] - self.a[i]));
        let steps = grid_steps(v);
        if steps < 2 {
            return Err("No interior grid point on this wall");
        }
        let along = (0..2)
            .map(|i| (f64::from(cursor[i]) - f64::from(self.a[i])) * v[i] as f64)
            .sum::<f64>();
        let n = (along * steps as f64 / (v[0] * v[0] + v[1] * v[1]) as f64).round() as i64;
        if !(1..steps).contains(&n) {
            return Err("Pick an interior point");
        }
        Ok([0, 1].map(|i| self.a[i] + (v[i] / steps * n) as i32))
    }

    pub fn split_parts(&self, point: XY) -> Result<[Wall; 2], &'static str> {
        if self.split_point(point.map(|x| x as f32))? != point {
            return Err("Point outside wall centreline");
        }
        let offset =
            (f64::from(point[0] - self.a[0]).hypot(f64::from(point[1] - self.a[1]))).round() as i32;
        let mut first = self.clone();
        first.b = point;
        let mut second = self.clone();
        second.a = point;
        second.id = 0;
        first.inserts.retain(|o| o.offset < offset);
        second.inserts.retain(|o| o.offset >= offset);
        for o in &mut second.inserts {
            o.offset -= offset;
        }
        if !first.valid() || !second.valid() {
            return Err("Split must clear doors and windows");
        }
        Ok([first, second])
    }

    /// Intersect the source line with the finite target. Keep the source's
    /// bearing and choose the closest point on its lattice that reaches the
    /// centreline. If it overshoots, it must still be inside the target.
    pub fn trim_to(&self, target: &Wall, flip: bool) -> Result<Self, &'static str> {
        let delta = |a: XY, b: XY| [i64::from(b[0] - a[0]), i64::from(b[1] - a[1])];
        let cross = |a: [i64; 2], b: [i64; 2]| a[0] * b[1] - a[1] * b[0];
        let u = delta(self.a, self.b);
        let v = delta(target.a, target.b);
        let diff = delta(self.a, target.a);
        let det = cross(u, v);
        if det == 0 {
            return Err("Walls are parallel");
        }
        let den = det.abs();
        let t = cross(diff, v) * det.signum();
        let s = cross(diff, u) * det.signum();
        if !(0..=den).contains(&s) {
            return Err("Intersection beyond target wall");
        }
        if t == 0 || t == den {
            return Err("Already joined");
        }
        let inside = (0..den).contains(&t);
        let start = (2 * t < den) ^ (inside && flip);
        let steps = grid_steps(u);
        // A cross product times the number of millimetre steps can exceed i64.
        let numerator = i128::from(t) * i128::from(steps);
        let n = if start {
            numerator.div_euclid(i128::from(den))
        } else {
            -(-numerator).div_euclid(i128::from(den))
        };
        let point = [0, 1].map(|i| i128::from(self.a[i]) + i128::from(u[i] / steps) * n);
        if point.iter().any(|p| p.abs() > 10_000_000) {
            return Err("Outside model limits");
        }
        let point = point.map(|p| p as i32);
        if point == self.a || point == self.b {
            return Err("Already at nearest grid point");
        }
        let d = delta(target.a, point);
        let dot = d[0] * v[0] + d[1] * v[1];
        let norm = v[0] * v[0] + v[1] * v[1];
        let length = (norm as f64).sqrt();
        if !(0..=norm).contains(&dot)
            || cross(d, v).abs() as f64 * 2. > length * f64::from(target.width)
        {
            return Err("No grid point inside target wall");
        }
        let station = s as f64 / den as f64 * length;
        let sine = den as f64 / length / (u[0] as f64).hypot(u[1] as f64);
        let clearance = (f64::from(self.width)
            + f64::from(target.width) * (1. - sine * sine).max(0.).sqrt())
            / (2. * sine);
        if target
            .inserts
            .iter()
            .any(|o| (f64::from(o.offset) - station).abs() <= clearance + f64::from(o.width) / 2.)
        {
            return Err("Target opening blocks the junction");
        }
        let mut wall = self.clone();
        if start {
            wall.a = point;
            let shift = (n as f64 / steps as f64 * (u[0] as f64).hypot(u[1] as f64)).round() as i32;
            for opening in &mut wall.inserts {
                opening.offset -= shift;
            }
        } else {
            wall.b = point;
        }
        if !wall.valid() {
            return Err("Trim would remove or cut an opening");
        }
        let junction = t as f64 / den as f64 * (u[0] as f64).hypot(u[1] as f64);
        let clearance = (f64::from(target.width)
            + f64::from(self.width) * (1. - sine * sine).max(0.).sqrt())
            / (2. * sine);
        if self
            .inserts
            .iter()
            .any(|o| (f64::from(o.offset) - junction).abs() <= clearance + f64::from(o.width) / 2.)
        {
            return Err("Opening too close to the junction");
        }
        Ok(wall)
    }

    pub fn orthogonal(a: XY, mut b: XY) -> XY {
        if a[0].abs_diff(b[0]) >= a[1].abs_diff(b[1]) {
            b[1] = a[1]
        } else {
            b[0] = a[0]
        }
        b
    }
    pub fn between(a: XY, b: XY) -> Option<Self> {
        (a != b).then_some(Self {
            a,
            b,
            wall_type: None,
            width: 200,
            height: 3000,
            id: 0,
            inserts: vec![],
            to_next: false,
            top_roof: None,
        })
    }
    pub fn relocated(&self, a: XY) -> Option<Self> {
        let b = [self.b[0] + a[0] - self.a[0], self.b[1] + a[1] - self.a[1]];
        let moved = Self {
            a,
            b,
            ..self.clone()
        };
        moved.valid().then_some(moved)
    }
    /// Resize from the start without shifting openings in world coordinates.
    pub fn resized_start(&self, a: XY) -> Option<Self> {
        let mut wall = self.clone();
        wall.a = a;
        let delta = [0, 1].map(|i| f64::from(a[i] - self.a[i]));
        let sign = (0..2)
            .map(|i| delta[i] * f64::from(self.b[i] - self.a[i]))
            .sum::<f64>()
            .signum();
        let shift = (sign * delta[0].hypot(delta[1])).round() as i32;
        for insert in &mut wall.inserts {
            insert.offset -= shift;
        }
        wall.valid().then_some(wall)
    }
    pub fn resized(&self, b: XY) -> Option<Self> {
        let resized = Self { b, ..self.clone() };
        resized.valid().then_some(resized)
    }
    fn vector(&self) -> [f32; 2] {
        [
            (self.b[0] - self.a[0]) as f32,
            (self.b[1] - self.a[1]) as f32,
        ]
    }
    pub fn unit(&self) -> [f32; 2] {
        let [x, y] = self.vector();
        let norm = x.hypot(y);
        [x / norm, y / norm]
    }
    pub fn angle(&self) -> f32 {
        let [x, y] = self.vector();
        y.atan2(x).to_degrees().rem_euclid(360.)
    }
    pub fn length(&self) -> f32 {
        let [x, y] = self.vector();
        x.hypot(y) / 1000.
    }
    pub fn volume(&self) -> f32 {
        self.length() * self.width as f32 * self.height as f32 / 1e6
    }
    pub(crate) fn length_mm(&self) -> i32 {
        f64::from(self.b[0] - self.a[0])
            .hypot(f64::from(self.b[1] - self.a[1]))
            .round() as i32
    }
    /// Signed distance along the wall axis in millimetres.
    pub(crate) fn station(&self, p: [f32; 2]) -> f32 {
        let [x, y] = self.unit();
        (p[0] - self.a[0] as f32) * x + (p[1] - self.a[1] as f32) * y
    }
    pub fn offset_at(&self, p: [f32; 2], step_mm: i32) -> i32 {
        ((self.station(p) / step_mm as f32).round() as i32).saturating_mul(step_mm)
    }
    /// Counterclockwise footprint in metres of a span along this wall.
    pub fn footprint(&self, start: f32, end: f32) -> [[f32; 2]; 4] {
        let half = self.width as f32 / 2000.;
        self.layer_footprint(start, end, -half, half)
    }
    pub fn layer_footprint(&self, start: f32, end: f32, low: f32, high: f32) -> [[f32; 2]; 4] {
        let [x, y] = self.unit();
        let at = |t: f32, d: f32| {
            [
                self.a[0] as f32 / 1000. + x * t - y * d,
                self.a[1] as f32 / 1000. + y * t + x * d,
            ]
        };
        [at(start, low), at(end, low), at(end, high), at(start, high)]
    }
    pub fn minimum_height(&self) -> i32 {
        self.inserts
            .iter()
            .map(|o| o.sill + o.height + 100)
            .max()
            .unwrap_or(100)
    }
    pub fn fits(&self, o: &Insert) -> bool {
        (100..=20000).contains(&o.width)
            && o.width % 2 == 0
            && (100..=20000).contains(&o.height)
            && (0..=20000).contains(&o.sill)
            && (o.kind != Opening::Door || o.sill == 0)
            && (o.kind == Opening::Door || !(o.swing_left || o.hinge_at_end))
            && o.height + o.sill + 100 <= self.height as i32
            && o.offset > o.width / 2
            && o.offset < self.length_mm() - o.width / 2
            && self.inserts.iter().all(|other| {
                other.id == o.id
                    || i64::from(other.offset.abs_diff(o.offset)) * 2
                        > i64::from(other.width) + i64::from(o.width)
            })
    }
    pub fn adjust(&mut self, id: u64, field: Property, delta: i32) {
        if let Some(i) = self.inserts.iter().position(|o| o.id == id) {
            let updated = self.inserts[i].changed(field, delta);
            if self.fits(&updated) {
                self.inserts[i] = updated;
            }
        }
    }
    pub fn net_volume(&self) -> f32 {
        self.volume()
            - self
                .inserts
                .iter()
                .map(|o| o.width as f32 * o.height as f32 * self.width as f32 / 1e9)
                .sum::<f32>()
    }
    /// Rectangles measured from the first endpoint for axon rendering.
    pub fn sections(&self) -> Vec<[f32; 4]> {
        let mut parts = vec![];
        let h = self.height as f32 / 1000.;
        let mut last = 0.;
        let mut cuts = self
            .inserts
            .iter()
            .map(|o| {
                let center = o.offset;
                let half = o.width / 2;
                (center - half, center + half, o.sill, o.sill + o.height)
            })
            .collect::<Vec<_>>();
        cuts.sort_unstable();
        for (left, right, sill, head) in cuts {
            let a = left as f32 / 1000.;
            let b = right as f32 / 1000.;
            parts.push([last, a, 0., h]);
            parts.push([a, b, head as f32 / 1000., h]);
            if sill > 0 {
                parts.push([a, b, 0., sill as f32 / 1000.]);
            }
            last = b;
        }
        parts.push([last, self.length(), 0., h]);
        parts
    }
    pub fn distance(&self, p: [f32; 2]) -> f32 {
        let [x, y] = self.unit();
        let t = self.station(p).clamp(0., self.length() * 1000.);
        (p[0] - self.a[0] as f32 - x * t).hypot(p[1] - self.a[1] as f32 - y * t)
    }
    fn valid(&self) -> bool {
        self.a
            .into_iter()
            .chain(self.b)
            .all(|x| x.unsigned_abs() <= 10_000_000)
            && self.a != self.b
            && (50..=1000).contains(&self.width)
            && (100..=20000).contains(&self.height)
            && self.inserts.iter().all(|o| self.fits(o))
    }
}
const FLOOR_STEP: i32 = 3000;
const MAX_Z: i32 = 10_000_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slab {
    pub id: u64,
    pub thickness_mm: u16,
}
impl Slab {
    pub fn volume(&self, area: f64) -> f64 {
        area * self.thickness_mm as f64 / 1000.
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<std::sync::Arc<crate::dxf_import::Reference>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footings: Vec<crate::footings::Footing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roofs: Vec<crate::roofs::Roof>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stairs: Vec<crate::stairs::Stair>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beams: Vec<crate::beams::Beam>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<crate::columns::Column>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<crate::rooms::Tag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub dimensions: Vec<Dimension>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub equalities: Vec<crate::dimensions::Equality>,
    #[serde(default)]
    pub slab: Option<Slab>,
    pub elevation_mm: i32,
    pub walls: Vec<Wall>,
}
impl Level {
    pub fn title(&self, index: usize) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("Level {}", index + 1))
    }
    pub fn datum(&self, index: usize) -> String {
        self.name
            .clone()
            .unwrap_or_else(|| format!("L{}", index + 1))
    }

    pub fn parallel_copy(
        &self,
        index: usize,
        mm: u32,
        right: bool,
        openings: bool,
    ) -> Result<Wall, String> {
        let source = self.walls.get(index).ok_or("Select a wall")?;
        let [x, y] = source.grid_vector(mm)?;
        let [dx, dy] = if right { [y, -x] } else { [-y, x] };
        let mut copy = source
            .relocated([source.a[0] + dx, source.a[1] + dy])
            .ok_or("Offset outside model limits")?;
        if let Some(w) = self.walls.iter().find(|w| copy.overlaps_parallel(w)) {
            return Err(format!("Overlaps wall #{}", w.id));
        }
        if !openings {
            copy.inserts.clear();
        }
        Ok(copy)
    }

    /// Preserve the selected wall's identity and direction. A dimension at
    /// the seam cannot be rebound to an endpoint once the seam disappears.
    pub fn joined_wall(&self, keep: usize, remove: usize) -> Result<Wall, &'static str> {
        let a = &self.walls[keep];
        let b = &self.walls[remove];
        let (seam, outer) = if a.a == b.a || a.b == b.a {
            (b.a, b.b)
        } else if a.a == b.b || a.b == b.b {
            (b.b, b.a)
        } else {
            return Err("Walls must share an endpoint");
        };
        let prepend = seam == a.a;
        let far = if prepend { a.b } else { a.a };
        let vec = |point: XY| [0, 1].map(|i| i64::from(point[i] - seam[i]));
        let ([x, y], [u, v]) = (vec(far), vec(outer));
        if x * v != y * u || x * u + y * v >= 0 {
            return Err("Choose adjacent walls on one straight line");
        }
        if self.references_midpoint(a.id) || self.references_midpoint(b.id) {
            return Err("Detach midpoint dimensions before joining");
        }
        if a.wall_type != b.wall_type {
            return Err("Match wall types first");
        }
        if a.width != b.width || a.height != b.height || a.to_next != b.to_next {
            return Err("Match wall width, height and top constraint first");
        }
        if self
            .dimensions
            .iter()
            .flat_map(|d| d.anchors)
            .any(|anchor| {
                anchor.host().is_some_and(|id| id == a.id || id == b.id)
                    && anchor.resolve(&self.walls) == Some(seam)
            })
        {
            return Err("A dimension references the shared endpoint");
        }
        let mut joined = a.clone();
        if prepend {
            joined.a = outer;
        } else {
            joined.b = outer;
        }
        let reverse = if prepend { b.a == seam } else { b.b == seam };
        let distance = |point: XY| {
            (f64::from(point[0] - joined.a[0]).hypot(f64::from(point[1] - joined.a[1]))).round()
                as i32
        };
        for o in &mut joined.inserts {
            o.offset += distance(a.a);
        }
        for mut o in b.inserts.iter().cloned() {
            if reverse {
                o.offset = distance(b.a) - o.offset;
                if o.kind == Opening::Door {
                    o.hinge_at_end = !o.hinge_at_end;
                    o.swing_left = !o.swing_left;
                }
            } else {
                o.offset += distance(b.a);
            }
            joined.inserts.push(o);
        }
        joined.inserts.sort_by_key(|o| o.offset);
        if !joined.valid() {
            return Err("Opening clearance would be lost");
        }
        Ok(joined)
    }

    pub fn references_midpoint(&self, id: u64) -> bool {
        self.dimensions
            .iter()
            .any(|d| d.anchors.contains(&Anchor::Midpoint { wall: id }))
    }
    pub fn collapses_dimension(&self, walls: &[Wall]) -> bool {
        self.dimensions.iter().any(|d| {
            d.points(walls).is_some_and(|[a, b]| a == b)
                && d.points(&self.walls).is_some_and(|[a, b]| a != b)
        })
    }

    /// Check finite centreline contacts, including crossings between grid points.
    pub fn loses_contact(&self, preview: &[Wall]) -> bool {
        fn intersects(a: &Wall, b: &Wall) -> bool {
            fn side(w: &Wall, p: XY) -> i64 {
                (i64::from(w.b[0] - w.a[0]) * i64::from(p[1] - w.a[1])
                    - i64::from(w.b[1] - w.a[1]) * i64::from(p[0] - w.a[0]))
                .signum()
            }
            (0..2).all(|i| {
                a.a[i].min(a.b[i]) <= b.a[i].max(b.b[i]) && b.a[i].min(b.b[i]) <= a.a[i].max(a.b[i])
            }) && side(a, b.a) * side(a, b.b) <= 0
                && side(b, a.a) * side(b, a.b) <= 0
        }
        for (i, (before, after)) in self.walls.iter().zip(preview).enumerate() {
            if before == after {
                continue;
            }
            for (j, (other, next)) in self.walls.iter().zip(preview).enumerate() {
                if i == j {
                    continue;
                }
                if intersects(before, other) && !intersects(after, next) {
                    return true;
                }
            }
        }
        false
    }
    /// Keep the start fixed. Only integer multiples of the primitive direction
    /// vector preserve both the bearing and our millimetre coordinate grid.
    pub fn length_preview(&self, index: usize, mm: u32) -> Result<Vec<Wall>, String> {
        let wall = self.walls.get(index).ok_or("Select a wall")?;
        let [dx, dy] = wall.grid_vector(mm)?;
        let end = [wall.a[0] + dx, wall.a[1] + dy];
        if end.iter().any(|p| p.unsigned_abs() > 10_000_000) {
            return Err("End outside model limits".into());
        }
        let mut walls = self.walls.clone();
        for w in &mut walls {
            if w.a == wall.b {
                w.a = end;
            } else if w.b == wall.b {
                w.b = end;
            } else {
                continue;
            }
            if w.a == w.b {
                return Err(format!("Would collapse wall #{}", w.id));
            }
            if !w.valid() {
                return Err(format!("Opening no longer fits wall #{}", w.id));
            }
        }
        if self
            .dimensions
            .iter()
            .any(|d| d.has_midpoint() && d.points(&walls).is_none())
        {
            return Err("Midpoint dimension needs whole-mm points".into());
        }
        if self.collapses_dimension(&walls) {
            return Err("Would collapse an existing dimension".into());
        }
        Ok(walls)
    }

    fn empty(elevation_mm: i32) -> Self {
        Self {
            reference: None,
            columns: vec![],
            beams: vec![],
            footings: vec![],
            roofs: vec![],
            stairs: vec![],
            tags: vec![],
            name: None,
            elevation_mm,
            slab: None,
            dimensions: vec![],
            equalities: vec![],
            walls: vec![],
        }
    }
    pub fn metres(&self) -> f32 {
        self.elevation_mm as f32 / 1000.
    }
    pub fn label(&self) -> String {
        format!("{:+.2} m", self.metres())
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSection {
    pub id: u64,
    pub cut: crate::elevation::Section,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallType {
    #[serde(default)]
    pub layers: Vec<crate::compound::Layer>,
    #[serde(default)]
    pub material: Option<usize>,
    pub name: String,
    pub width: u16,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default, skip_serializing_if = "crate::metadata::Metadata::is_empty")]
    pub metadata: crate::metadata::Metadata,
    #[serde(default)]
    pub materials: Vec<crate::materials::Material>,
    // Append-only. Indices remain stable across renames and model copies.
    #[serde(default)]
    pub wall_types: Vec<WallType>,
    #[serde(default)]
    pub grids: Vec<crate::grids::Grid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locks: Vec<crate::locks::Lock>,
    #[serde(default)]
    pub sections: Vec<SavedSection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<crate::views::SavedView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_view: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheet_sets: Vec<crate::sheets::sets::SheetSet>,
    version: u8,
    next_id: u64,
    pub levels: Vec<Level>,
}
const PROJECT_VERSION: u8 = 34;
impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_VERSION,
            metadata: Default::default(),
            materials: vec![],
            wall_types: vec![],
            grids: vec![],
            locks: vec![],
            sections: vec![],
            views: vec![],
            home_view: None,
            sheet_sets: vec![],
            next_id: 1,
            levels: vec![Level::empty(0)],
        }
    }
}
impl Project {
    pub fn check_type_name(&self, except: Option<usize>, name: &str) -> Result<(), &'static str> {
        if name.is_empty()
            || name.len() > 20
            || name.trim() != name
            || !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
            || name.starts_with(['=', '+', '-', '@'])
        {
            return Err("Use 1–20 safe ASCII characters");
        }
        if self
            .wall_types
            .iter()
            .enumerate()
            .any(|(i, t)| Some(i) != except && t.name.eq_ignore_ascii_case(name))
        {
            return Err("Type name already used");
        }
        Ok(())
    }
    pub fn create_type(&mut self, level: usize, wall: usize, name: String) {
        if self.check_type_name(None, &name).is_err() {
            return;
        }
        let w = &mut self.levels[level].walls[wall];
        w.wall_type = Some(self.wall_types.len());
        self.wall_types.push(WallType {
            layers: vec![],
            material: None,
            name,
            width: w.width,
        });
    }
    pub fn new_wall(&self, a: XY, b: XY, kind: Option<usize>) -> Option<Wall> {
        let mut wall = Wall::between(a, b)?;
        if let Some(index) = kind {
            wall.width = self.wall_types.get(index)?.width;
            wall.wall_type = kind;
        }
        Some(wall)
    }

    pub fn assign_type(&mut self, level: usize, wall: usize, kind: Option<usize>) {
        let w = &mut self.levels[level].walls[wall];
        if let Some(index) = kind {
            w.width = self.wall_types[index].width;
        }
        w.wall_type = kind;
    }
    pub fn set_width(&mut self, level: usize, wall: usize, width: u16) {
        if !(50..=1000).contains(&width) {
            return;
        }
        let w = &mut self.levels[level].walls[wall];
        if let Some(kind) = w.wall_type {
            let t = &self.wall_types[kind];
            if width < t.width - t.core() + 50 {
                return;
            }
            self.wall_types[kind].width = width;
            self.sync_width(kind);
        } else {
            w.width = width;
        }
    }
    pub fn check_name(&self, index: usize, name: &str) -> Result<(), &'static str> {
        if name.is_empty() || name.len() > 20 || name.trim() != name {
            return Err("Use 1 to 20 characters");
        }
        if !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
            || name.starts_with(['=', '+', '-', '@'])
        {
            return Err("Use printable ASCII and a safe first character");
        }
        let lower = name.to_ascii_lowercase();
        if lower
            .strip_prefix("level ")
            .is_some_and(|tail| !tail.is_empty() && tail.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err("Level numbers are reserved");
        }
        if self.levels.iter().enumerate().any(|(i, l)| {
            i != index
                && l.name
                    .as_ref()
                    .is_some_and(|s| s.eq_ignore_ascii_case(name))
        }) {
            return Err("That name is already in use");
        }
        Ok(())
    }
    /// Keep the legacy schema for projects with automatic level names only.
    pub fn schedule_levels<'a>(
        &'a self,
        header: &mut String,
    ) -> impl Iterator<Item = (usize, &'a Level, String)> + use<'a> {
        let named = self.levels.iter().any(|l| l.name.is_some());
        if named {
            header.pop();
            header.push_str(",LevelName\n");
        }
        self.levels.iter().enumerate().map(move |(i, floor)| {
            let suffix = if named {
                let escaped = floor.title(i).replace('"', "\"\"");
                format!(",\"{escaped}\"")
            } else {
                String::new()
            };
            (i, floor, suffix)
        })
    }

    pub fn add_sheet_set(&mut self, mut set: crate::sheets::sets::SheetSet) -> u64 {
        set.id = self.next_id;
        self.next_id += 1;
        self.sheet_sets.push(set);
        self.next_id - 1
    }
    pub fn add_view(&mut self, mut view: crate::views::SavedView) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        view.id = id;
        self.views.push(view);
        id
    }
    pub fn section_id(&self, cut: crate::elevation::Section) -> Option<u64> {
        self.sections.iter().find(|s| s.cut == cut).map(|s| s.id)
    }
    pub fn save_section(&mut self, cut: crate::elevation::Section) {
        if cut.coordinate.unsigned_abs() <= 10_000_000 && self.section_id(cut).is_none() {
            self.sections.push(SavedSection {
                id: self.next_id,
                cut,
            });
            self.next_id += 1;
        }
    }

    pub fn gap(&self, i: usize) -> Option<i32> {
        self.levels
            .get(i + 1)?
            .elevation_mm
            .checked_sub(self.levels[i].elevation_mm)
    }
    pub fn can_link(&self, i: usize, index: Option<usize>) -> bool {
        self.gap(i).is_some_and(|gap| {
            self.levels[i]
                .walls
                .iter()
                .enumerate()
                .filter(|(j, _)| index.is_none_or(|k| k == *j))
                .all(|(_, w)| (w.minimum_height()..=20000).contains(&gap))
        })
    }
    pub fn link(&mut self, i: usize, index: Option<usize>, enabled: bool) {
        if enabled && !self.can_link(i, index) {
            return;
        }
        let gap = self.gap(i);
        for (j, w) in self.levels[i].walls.iter_mut().enumerate() {
            if index.is_none_or(|k| k == j) {
                w.to_next = enabled;
                if enabled {
                    w.height = gap.unwrap() as u16;
                }
            }
        }
    }
    pub fn accepts_elevation(&self, i: usize, z: i32) -> bool {
        if !(-MAX_Z..=MAX_Z).contains(&z) || z % 100 != 0 {
            return false;
        }
        let fits =
            |level: &Level, base: i32, top: i32| {
                top.checked_sub(base).is_some_and(|gap| {
                    gap > 0
                        && level.stairs.iter().all(|s| s.valid(gap))
                        && level.columns.iter().filter(|c| c.to_next).all(|c| {
                            (i32::from(level.min_column_height(c.id))..=20000).contains(&gap)
                        })
                        && level
                            .walls
                            .iter()
                            .filter(|w| w.to_next)
                            .all(|w| (w.minimum_height()..=20000).contains(&gap))
                })
            };
        (i == 0 || fits(&self.levels[i - 1], self.levels[i - 1].elevation_mm, z))
            && self
                .levels
                .get(i + 1)
                .is_none_or(|above| fits(&self.levels[i], z, above.elevation_mm))
    }
    pub fn shift(&mut self, i: usize, delta: i32) {
        if let Some(z) = self.levels[i].elevation_mm.checked_add(delta)
            && self.accepts_elevation(i, z)
        {
            self.levels[i].elevation_mm = z;
            for j in i.saturating_sub(1)..=i {
                if let Some(gap) = self.gap(j) {
                    for c in self.levels[j].columns.iter_mut().filter(|c| c.to_next) {
                        c.height = gap as u16;
                    }
                    for w in self.levels[j].walls.iter_mut().filter(|w| w.to_next) {
                        w.height = gap as u16;
                    }
                }
            }
        }
    }
    pub fn can_remove(&self, i: usize) -> bool {
        self.levels.len() > 1
            && self.levels[i].reference.is_none()
            && self.levels[i].columns.is_empty()
            && self.levels[i].footings.is_empty()
            && self.levels[i].roofs.is_empty()
            && self.levels[i].stairs.is_empty()
            && (i == 0 || self.levels[i - 1].stairs.is_empty())
            && (i == 0 || !self.levels[i - 1].columns.iter().any(|c| c.to_next))
            && self.levels[i].walls.is_empty()
            && self.levels[i].slab.is_none()
            && self.levels[i].dimensions.is_empty()
            && self.levels[i].tags.is_empty()
            && (i == 0 || self.levels[i - 1].walls.iter().all(|w| !w.to_next))
    }
    pub fn can_add_level(&self) -> bool {
        self.levels
            .last()
            .is_some_and(|l| l.elevation_mm <= MAX_Z - FLOOR_STEP)
    }
    fn legacy_levels(count: usize) -> io::Result<Vec<Level>> {
        if count > 1 + (MAX_Z / FLOOR_STEP) as usize {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Too many levels",
            ));
        }
        Ok((0..count)
            .map(|i| Level::empty(i as i32 * FLOOR_STEP))
            .collect())
    }

    pub fn add_stair(&mut self, i: usize, mut s: crate::stairs::Stair) -> Option<u64> {
        if !s.valid(self.gap(i)?) {
            return None;
        }
        s.id = self.next_id;
        self.next_id += 1;
        self.levels[i].stairs.push(s);
        Some(s.id)
    }
    pub fn add_roof(&mut self, level: usize, mut roof: crate::roofs::Roof) -> Option<u64> {
        if !roof.valid() {
            return None;
        }
        roof.id = self.next_id;
        self.next_id += 1;
        self.levels[level].roofs.push(roof);
        Some(roof.id)
    }
    pub fn add_slab(&mut self, level: usize, thickness_mm: u16) {
        if self.levels[level].slab.is_none() && (50..=1000).contains(&thickness_mm) {
            self.levels[level].slab = Some(Slab {
                id: self.next_id,
                thickness_mm,
            });
            self.next_id += 1;
        }
    }
    pub fn slab_schedule(&self) -> String {
        use std::fmt::Write;
        let mut out =
            String::from("Level,SlabID,Top_m,Bottom_m,Thickness_mm,Area_m2,Volume_m3,Status\n");
        for (i, floor, suffix) in self.schedule_levels(&mut out) {
            if let Some(s) = &floor.slab {
                let area = self.slab_area(i);
                writeln!(
                    out,
                    "{},{},{},{:.3},{},{:.3},{:.3},{}{suffix}",
                    i + 1,
                    s.id,
                    floor.metres(),
                    (floor.elevation_mm - i32::from(s.thickness_mm)) as f64 / 1000.,
                    s.thickness_mm,
                    area,
                    s.volume(area),
                    if area > 0. {
                        "OK"
                    } else {
                        "No closed boundary"
                    }
                )
                .unwrap();
            }
        }
        out
    }
    pub fn add_dimension(&mut self, level: usize, mut dim: Dimension) {
        let floor = &mut self.levels[level];
        if dim.points(&floor.walls).is_none()
            || dim.anchors[0] == dim.anchors[1]
            || dim.offset.unsigned_abs() > 30_000_000
        {
            return;
        }
        dim.id = self.next_id;
        self.next_id += 1;
        floor.dimensions.push(dim);
    }
    pub fn place_footing(&mut self, level: usize, mut f: crate::footings::Footing) -> bool {
        let l = &mut self.levels[level];
        if !l.valid_footing(f, None) {
            return false;
        }
        f.id = self.next_id;
        self.next_id += 1;
        l.footings.push(f);
        true
    }
    pub fn place_beam(&mut self, level: usize, mut b: crate::beams::Beam) -> bool {
        let l = &mut self.levels[level];
        if b.span(l).is_none() || l.beams.iter().any(|old| old.pair() == b.pair()) {
            return false;
        }
        b.id = self.next_id;
        self.next_id += 1;
        l.beams.push(b);
        true
    }
    pub fn place_column(&mut self, level: usize, mut c: crate::columns::Column) -> bool {
        if !self.levels[level].fits_column(c, None)
            || (c.to_next && self.column_gap(level) != Some(c.height))
        {
            return false;
        }
        c.id = self.next_id;
        self.next_id += 1;
        self.levels[level].columns.push(c);
        true
    }
    pub fn append_wall(&mut self, level: usize, mut wall: Wall) {
        wall.id = self.next_id;
        self.next_id += 1;
        for o in &mut wall.inserts {
            o.id = self.next_id;
            self.next_id += 1;
        }
        self.levels[level].walls.push(wall);
    }
    pub fn place(&mut self, level: usize, index: usize, kind: Opening, offset: i32) {
        let w = &mut self.levels[level].walls[index];
        let opening = Insert::new(self.next_id, kind, offset);
        if w.fits(&opening) {
            w.inserts.push(opening);
            self.next_id += 1;
        }
    }
    // Through version 24 XY, section and grid stations were in decimetres.
    // Heights, widths, insert offsets and saved camera data have their own units.
    fn upgrade_coordinates(&mut self) -> Option<()> {
        for floor in &mut self.levels {
            for w in &mut floor.walls {
                w.a = legacy_point(w.a)?;
                w.b = legacy_point(w.b)?;
            }
            for c in &mut floor.columns {
                c.center = legacy_point(c.center)?;
            }
            for f in &mut floor.footings {
                f.center = legacy_point(f.center)?;
            }
            for tag in &mut floor.tags {
                tag.point = tag.point.map(|v| v * 100.);
            }
            for d in &mut floor.dimensions {
                for a in &mut d.anchors {
                    if let Anchor::Fixed(p) = a {
                        *p = legacy_point(*p)?;
                    }
                }
                d.offset = d.offset.checked_mul(100)?;
                if let Some(n) = &mut d.locked_squared {
                    *n = n.checked_mul(10_000)?;
                }
            }
        }
        for s in &mut self.sections {
            s.cut.coordinate = s.cut.coordinate.checked_mul(100)?;
        }
        for g in self
            .grids
            .iter_mut()
            .chain(self.locks.iter_mut().map(|c| &mut c.grid))
        {
            g.coordinate = g.coordinate.checked_mul(100)?;
        }
        Some(())
    }
    fn decode(bytes: &[u8]) -> io::Result<Self> {
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "Invalid project or unsupported version",
            )
        };
        #[derive(Deserialize)]
        struct Header {
            version: u8,
        }
        let version = serde_json::from_slice::<Header>(bytes)?.version;
        let mut project: Self = match version {
            1 => {
                #[derive(Deserialize)]
                struct Legacy {
                    levels: Vec<Vec<LegacyWall>>,
                }
                #[derive(Deserialize)]
                struct LegacyWall {
                    a: XY,
                    b: XY,
                    width: u16,
                    height: u16,
                    #[serde(default)]
                    opening: Option<String>,
                }
                let old: Legacy = serde_json::from_slice(bytes)?;
                let mut p = Project {
                    levels: Self::legacy_levels(old.levels.len())?,
                    ..Project::default()
                };
                for (level, walls) in old.levels.into_iter().enumerate() {
                    for old in walls {
                        let mut w = Wall {
                            wall_type: None,
                            id: 0,
                            a: legacy_point(old.a).ok_or_else(invalid)?,
                            b: legacy_point(old.b).ok_or_else(invalid)?,
                            width: old.width,
                            height: old.height,
                            inserts: vec![],
                            to_next: false,
                            top_roof: None,
                        };
                        if !w.valid() {
                            return Err(invalid());
                        }
                        let kind = match old.opening.as_deref() {
                            None | Some("None") => None,
                            Some("Door") => Some(Opening::Door),
                            Some("Window") => Some(Opening::Window),
                            _ => return Err(invalid()),
                        };
                        if let Some(kind) = kind {
                            w.inserts.push(Insert::new(0, kind, w.length_mm() / 2));
                        }
                        p.append_wall(level, w);
                    }
                }
                p
            }
            2 => {
                #[derive(Deserialize)]
                struct V2 {
                    next_id: u64,
                    levels: Vec<Vec<Wall>>,
                }
                let old: V2 = serde_json::from_slice(bytes)?;
                let mut levels = Self::legacy_levels(old.levels.len())?;
                for (level, walls) in levels.iter_mut().zip(old.levels) {
                    level.walls = walls;
                }
                Self {
                    levels,
                    next_id: old.next_id,
                    ..Self::default()
                }
            }
            3..=PROJECT_VERSION => serde_json::from_slice(bytes)?,
            _ => return Err(invalid()),
        };
        if (2..=24).contains(&version) {
            project.upgrade_coordinates().ok_or_else(invalid)?;
        }
        project.version = PROJECT_VERSION;
        if !project.valid() {
            return Err(invalid());
        }
        Ok(project)
    }
    pub fn valid(&self) -> bool {
        let project = self;
        let mut ids = std::collections::HashSet::new();
        let mut unique = |id| id > 0 && id < project.next_id && ids.insert(id);
        let mut positions = std::collections::HashSet::new();
        !(project.metadata.check().is_err()
            || !project.valid_materials()
            || !project.levels.iter().enumerate().all(|(i, l)| {
                l.reference.as_ref().is_none_or(|r| r.valid())
                    && l.stairs
                        .iter()
                        .all(|s| unique(s.id) && project.gap(i).is_some_and(|gap| s.valid(gap)))
            })
            || !project.wall_types.iter().enumerate().all(|(i, t)| {
                t.valid_layers(project.materials.len())
                    && (50..=1000).contains(&t.width)
                    && project.check_type_name(Some(i), &t.name).is_ok()
            })
            || !crate::grids::valid(&project.grids)
            || !project.valid_sheet_sets()
            || !project.sheet_sets.iter().all(|s| unique(s.id))
            || !project.valid_views()
            || !project.views.iter().all(|v| unique(v.id))
            || !project.sections.iter().all(|s| {
                unique(s.id)
                    && s.cut.coordinate.unsigned_abs() <= 10_000_000
                    && positions.insert(s.cut)
            })
            || project.levels.is_empty()
            || project.next_id == 0
            || project.next_id > i64::MAX as u64
            || !project.levels.iter().enumerate().all(|(i, l)| {
                let mut pairs = std::collections::HashSet::new();
                l.footings
                    .iter()
                    .enumerate()
                    .all(|(k, f)| unique(f.id) && l.valid_footing(*f, Some(k)))
                    && l.beams
                        .iter()
                        .all(|b| unique(b.id) && pairs.insert(b.pair()) && b.span(l).is_some())
                    && l.columns.iter().enumerate().all(|(k, c)| {
                        unique(c.id)
                            && c.valid()
                            && (!c.to_next || project.column_gap(i) == Some(c.height))
                            && l.fits_column(*c, Some(k))
                    })
            })
            || !project.levels.iter().flat_map(|l| &l.walls).all(|w| {
                unique(w.id)
                    && w.wall_type.is_none_or(|i| {
                        project
                            .wall_types
                            .get(i)
                            .is_some_and(|t| t.width == w.width)
                    })
                    && w.inserts.iter().all(|o| unique(o.id))
                    && w.valid()
            })
            || !project
                .levels
                .iter()
                .flat_map(|l| &l.roofs)
                .all(|r| unique(r.id) && r.valid())
            || !project
                .levels
                .iter()
                .filter_map(|l| l.slab.as_ref())
                .all(|s| unique(s.id) && (50..=1000).contains(&s.thickness_mm))
            || !project.levels.iter().all(|l| {
                l.valid_equalities()
                    && l.walls
                        .iter()
                        .all(|w| w.top_roof.is_none() || l.attached(w).is_some_and(|r| r.covers(w)))
                    && l.dimensions.iter().all(|d| {
                        unique(d.id)
                            && d.offset.unsigned_abs() <= 30_000_000
                            && d.anchors[0] != d.anchors[1]
                            && d.points(&l.walls).is_some_and(|[a, b]| {
                                !(d.has_midpoint() || d.has_opening()) || a != b
                            })
                            && d.lock_valid(&l.walls)
                    })
            })
            || !project.levels.iter().enumerate().all(|(i, l)| {
                l.name
                    .as_ref()
                    .is_none_or(|n| project.check_name(i, n).is_ok())
                    && crate::rooms::valid_tags(&l.tags)
                    && project.accepts_elevation(i, l.elevation_mm)
                    && l.walls
                        .iter()
                        .all(|w| !w.to_next || project.gap(i) == Some(w.height as i32))
            }))
            && project.valid_locks()
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        Self::decode(&fs::read(path)?)
    }
    pub fn opening_schedule(&self) -> String {
        use std::fmt::Write;
        let mut out = String::from(
            "Level,WallID,OpeningID,Type,Offset_mm,Width_mm,Height_mm,Sill_mm,Hinge,Swing,LevelElevation_m,BottomElevation_m\n",
        );
        for (level, floor, suffix) in self.schedule_levels(&mut out) {
            for w in &floor.walls {
                for o in &w.inserts {
                    writeln!(
                        out,
                        "{},{},{},{:?},{},{},{},{},{},{},{},{:.3}{suffix}",
                        level + 1,
                        w.id,
                        o.id,
                        o.kind,
                        o.offset,
                        o.width,
                        o.height,
                        o.sill,
                        if o.kind == Opening::Window {
                            ""
                        } else if o.hinge_at_end {
                            "End"
                        } else {
                            "Start"
                        },
                        if o.kind == Opening::Window {
                            ""
                        } else if o.swing_left {
                            "Left"
                        } else {
                            "Right"
                        },
                        floor.metres(),
                        (floor.elevation_mm + o.sill) as f64 / 1000.
                    )
                    .unwrap();
                }
            }
        }
        out
    }
    pub fn schedule(&self) -> String {
        use std::fmt::Write;
        let mut out = String::from(
            "Level,Elevation_m,WallID,Length_m,Width_mm,Height_mm,Gross_volume_m3,Openings,Net_volume_m3,TopLevel,Angle_deg\n",
        );
        if !self.wall_types.is_empty() {
            out.pop();
            out.push_str(",WallType\n");
        }
        for (level, floor, suffix) in self.schedule_levels(&mut out) {
            for w in &floor.walls {
                let (gross, net) = floor.wall_volumes(w);
                let kind = if self.wall_types.is_empty() {
                    String::new()
                } else {
                    let name = w.wall_type.map_or("", |i| self.wall_types[i].name.as_str());
                    format!(",\"{}\"", name.replace('"', "\"\""))
                };
                writeln!(
                    out,
                    "{},{},{},{:.3},{},{},{:.4},{},{:.4},{},{:.2}{kind}{suffix}",
                    level + 1,
                    floor.metres(),
                    w.id,
                    w.length(),
                    w.width,
                    w.height,
                    gross,
                    w.inserts.len(),
                    net,
                    if w.to_next {
                        (level + 2).to_string()
                    } else {
                        String::new()
                    },
                    w.angle()
                )
                .unwrap();
            }
        }
        out
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let result = (|| {
            serde_json::to_writer_pretty(&mut file, self)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}
#[derive(Clone, Default)]
pub struct Plan {
    pub project: Project,
    pub level: usize,
    pub selected: Option<usize>,
    pub column: Option<usize>,
    pub beam: Option<usize>,
    pub footing: Option<usize>,
}
impl Plan {
    pub fn join_selected(&mut self, remove: usize) {
        let Some(keep) = self.selected else {
            return;
        };
        let Ok(joined) = self.project.join_preview(self.level, keep, remove) else {
            return;
        };
        let floor = &mut self.project.levels[self.level];
        let other = &floor.walls[remove];
        let reversed = other.b == joined.a || other.a == joined.b;
        for anchor in floor.dimensions.iter_mut().flat_map(|d| &mut d.anchors) {
            if let Anchor::Opening {
                wall, reference, ..
            } = anchor
                && *wall == other.id
            {
                *wall = joined.id;
                if reversed {
                    *reference = reference.reversed();
                }
            }
            if let Anchor::Endpoint { wall, end } = anchor
                && *wall == other.id
            {
                *end = if *end { other.b } else { other.a } == joined.b;
                *wall = joined.id;
            }
        }
        floor.walls[keep] = joined;
        floor.walls.remove(remove);
        self.selected = Some(if remove < keep { keep - 1 } else { keep });
    }

    pub fn split_selected(&mut self, point: XY) {
        let Some(index) = self.selected else {
            return;
        };
        let level = &mut self.project.levels[self.level];
        if level.references_midpoint(level.walls[index].id) {
            return;
        }
        let Ok([first, mut second]) = level.walls[index].split_parts(point) else {
            return;
        };
        second.id = self.project.next_id;
        self.project.next_id += 1;
        for anchor in level.dimensions.iter_mut().flat_map(|d| &mut d.anchors) {
            if let Anchor::Opening { wall, insert, .. } = anchor
                && second.inserts.iter().any(|o| o.id == *insert)
            {
                *wall = second.id;
            }
            if let Anchor::Endpoint { wall, end: true } = anchor
                && *wall == first.id
            {
                *wall = second.id;
            }
        }
        level.walls[index] = first;
        level.walls.insert(index + 1, second);
        self.selected = Some(index + 1);
    }

    pub fn add_level(&mut self, copy: bool) {
        if !self.project.can_add_level() {
            return;
        }
        let top = self.project.levels.last().unwrap().elevation_mm;
        let source = self.level;
        self.level = self.project.levels.len();
        self.project.levels.push(Level::empty(top + FLOOR_STEP));
        self.selected = None;
        self.column = None;
        self.beam = None;
        self.footing = None;
        if copy {
            let mut supports = std::collections::HashMap::new();
            for mut c in self.project.levels[source].columns.clone() {
                supports.insert(c.id, self.project.next_id);
                c.to_next = false;
                self.project.place_column(self.level, c);
            }
            for mut f in self.project.levels[source].footings.clone() {
                f.host = f.host.map(|id| supports[&id]);
                self.project.place_footing(self.level, f);
            }
            for mut b in self.project.levels[source].beams.clone() {
                b.supports = b.supports.map(|id| supports[&id]);
                self.project.place_beam(self.level, b);
            }
            self.project.levels[self.level].tags = self.project.levels[source].tags.clone();
            for roof in self.project.levels[source].roofs.clone() {
                supports.insert(roof.id, self.project.add_roof(self.level, roof).unwrap());
            }
            if let Some(s) = &self.project.levels[source].slab {
                self.project.add_slab(self.level, s.thickness_mm);
            }
            let mut hosts = std::collections::HashMap::new();
            for mut wall in self.project.levels[source].walls.clone() {
                hosts.insert(wall.id, self.project.next_id);
                wall.to_next = false;
                wall.top_roof = wall.top_roof.map(|id| supports[&id]);
                let old_ids = wall.inserts.iter().map(|o| o.id).collect::<Vec<_>>();
                self.project.append_wall(self.level, wall);
                let copy = self.project.levels[self.level].walls.last().unwrap();
                hosts.extend(old_ids.into_iter().zip(copy.inserts.iter().map(|o| o.id)));
            }
            let mut ids = std::collections::HashMap::new();
            for mut dim in self.project.levels[source].dimensions.clone() {
                ids.insert(dim.id, self.project.next_id);
                for anchor in &mut dim.anchors {
                    if let Anchor::Opening { wall, insert, .. } = anchor {
                        *wall = hosts[wall];
                        *insert = hosts[insert];
                    }
                    if let Anchor::Endpoint { wall, .. } | Anchor::Midpoint { wall } = anchor {
                        *wall = hosts[wall];
                    }
                }
                self.project.add_dimension(self.level, dim);
            }
            for mut group in self.project.levels[source].equalities.clone() {
                for id in &mut group.spans {
                    *id = ids[id];
                }
                self.project.levels[self.level].equalities.push(group);
            }
        }
    }
    pub fn remove_empty_level(&mut self) {
        if self.project.can_remove(self.level) {
            self.project.remove_plan_references(self.level);
            let levels = &mut self.project.levels;
            levels.remove(self.level);
            for v in &mut self.project.views {
                if v.level == self.level {
                    v.level = self.level.min(levels.len() - 1);
                    v.level_only = false;
                } else if v.level > self.level {
                    v.level -= 1;
                }
            }
            self.level = self.level.min(levels.len() - 1);
            self.selected = None;
        }
    }
}
#[derive(Default)]
pub struct Editor {
    pub lock_conflict: bool,
    pub dimension_error: Option<&'static str>,
    pub plan: Plan,
    undo: Vec<Plan>,
    redo: Vec<Plan>,
}
impl Editor {
    pub fn walls(&self) -> &[Wall] {
        &self.plan.project.levels[self.plan.level].walls
    }
    pub fn edit(&mut self, change: impl FnOnce(&mut Plan)) {
        let mut next = self.plan.clone();
        // A new branch of edits must not reuse IDs from the discarded redo history.
        if let Some(latest) = self.redo.first() {
            next.project.next_id = next.project.next_id.max(latest.project.next_id);
        }
        change(&mut next);
        next.project.prune_locks();
        self.dimension_error = next.project.resolve_dimensions(&self.plan.project).err();
        self.lock_conflict = !next.project.valid_locks();
        if self.lock_conflict || self.dimension_error.is_some() {
            return;
        }
        for level in &mut next.project.levels {
            level.detach_unsupported();
        }
        if next.project.views.len() != self.plan.project.views.len()
            || next.project.sections.len() != self.plan.project.sections.len()
        {
            next.project.prune_sheet_sets();
        }
        let same_levels = next.project.levels == self.plan.project.levels;
        if !same_levels && next.project.views.iter().any(|v| !v.hidden.is_empty()) {
            let ids = next.project.element_ids();
            for v in &mut next.project.views {
                v.hidden.retain(|id| ids.contains(id));
            }
        }
        if same_levels
            && next.project.metadata == self.plan.project.metadata
            && next.project.locks == self.plan.project.locks
            && next.project.sheet_sets == self.plan.project.sheet_sets
            && next.project.views == self.plan.project.views
            && next.project.home_view == self.plan.project.home_view
            && next.project.grids == self.plan.project.grids
            && next.project.wall_types == self.plan.project.wall_types
            && next.project.materials == self.plan.project.materials
            && next.project.sections == self.plan.project.sections
        {
            return;
        }
        self.redo.clear();
        if self.undo.len() == 100 {
            self.undo.remove(0);
        }
        self.undo.push(std::mem::replace(&mut self.plan, next));
    }
    /// Whether undo, or redo, has anything to act on.
    pub fn can_step(&self, redo: bool) -> bool {
        !if redo { &self.redo } else { &self.undo }.is_empty()
    }
    /// Returns whether the geometry or active level needs reframing.
    pub fn history(&mut self, redo: bool) -> bool {
        self.lock_conflict = false;
        self.dimension_error = None;
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(plan) = src.pop() {
            let reframe =
                self.plan.level != plan.level || self.plan.project.levels != plan.project.levels;
            dst.push(std::mem::replace(&mut self.plan, plan));
            reframe
        } else {
            false
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_two_levels_and_preserve_ids() {
        let mut v2: serde_json::Value =
            serde_json::from_str(include_str!("../examples/openings.json")).unwrap();
        assert_eq!(v2["version"], 2);
        v2["levels"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!([]));
        let p = Project::decode(&serde_json::to_vec(&v2).unwrap()).unwrap();
        assert_eq!(p.version, PROJECT_VERSION);
        assert_eq!(p.levels[1].elevation_mm, 3000);
        assert_eq!(p.levels[0].walls[0].inserts[0].id, 2);
        assert!(p.can_remove(1));
        assert_eq!(
            p,
            Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap()
        );
    }
    #[test]
    fn saved_storeys_example_matches_schedules() {
        let p = Project::decode(include_bytes!("../examples/storeys.json")).unwrap();
        let walls = p.schedule();
        let openings = p.opening_schedule();
        assert_eq!(walls.lines().count(), 9);
        assert_eq!(openings.lines().count(), 9);
        assert!(
            walls
                .lines()
                .skip(1)
                .take(4)
                .all(|row| row.split(',').nth(9) == Some("2") && row.contains(",3600,"))
        );
        assert!(openings.lines().any(|row| row.ends_with(",3.3,4.300")));
        let net = p.levels[0].walls.iter().map(Wall::net_volume).sum::<f32>();
        assert!((net - 25.6).abs() < 0.0001);
    }
    #[test]
    fn level_edits_and_history() {
        let mut e = Editor::default();
        e.plan.project = sample();
        e.edit(|p| p.project.shift(0, -300));
        e.edit(|p| p.add_level(true));
        e.edit(|p| p.project.shift(1, 500));
        let p = &e.plan.project;
        assert_eq!(p.levels[0].label(), "-0.30 m");
        assert_eq!(p.levels[1].label(), "+3.20 m");
        assert_eq!(p.levels[1].walls[0].id, 4);
        assert_eq!(p.levels[1].walls[0].inserts[1].id, 6);
        assert!(
            p.opening_schedule()
                .lines()
                .last()
                .unwrap()
                .ends_with(",3.2,4.100")
        );
        assert!(p.schedule().contains("1,-0.3,1,"));
        assert_eq!(
            *p,
            Project::decode(&serde_json::to_vec(p).unwrap()).unwrap()
        );
        e.history(false);
        assert_eq!(e.plan.project.levels[1].elevation_mm, 2700);
        e.history(false);
        assert_eq!(e.plan.level, 0);
        e.history(true);
        assert_eq!(e.plan.level, 1);
        e.plan.remove_empty_level();
        assert_eq!(e.plan.project.levels.len(), 2);
    }
    #[test]
    fn linked_wall_heights_follow_both_neighbours() {
        let mut p = Plan {
            project: sample(),
            ..Plan::default()
        };
        p.add_level(true);
        p.add_level(false);
        p.project.link(0, None, true);
        p.project.link(1, Some(0), true);
        assert!(!p.project.can_remove(2));
        p.project.shift(1, 800);
        assert_eq!(p.project.levels[0].walls[0].height, 3800);
        assert_eq!(p.project.levels[1].walls[0].height, 2200);
        assert_eq!(
            p.project
                .schedule()
                .lines()
                .nth(1)
                .unwrap()
                .split(',')
                .nth(9),
            Some("2")
        );
        let original = p.project.clone();
        p.project.shift(1, 100);
        p.project.shift(0, 3800);
        p.project.shift(2, 30000);
        assert_eq!(p.project, original);
        p.project.link(1, None, false);
        p.remove_empty_level();
        assert_eq!(p.project.levels.len(), 2);
        assert_eq!(p.project.levels[1].walls[0].height, 2200);
        p.level = 0;
        p.add_level(true);
        assert!(!p.project.levels[2].walls[0].to_next);
        assert_eq!(
            p.project,
            Project::decode(&serde_json::to_vec(&p.project).unwrap()).unwrap()
        );
    }
    #[test]
    fn reject_bad_elevations_and_dangling_constraints() {
        let mut p = Plan {
            project: sample(),
            ..Plan::default()
        };
        p.add_level(false);
        let invalid =
            |p: &Plan| assert!(Project::decode(&serde_json::to_vec(&p.project).unwrap()).is_err());
        for z in [0, -100, 1, 3101, i32::MAX, i32::MIN] {
            p.project.levels[1].elevation_mm = z;
            invalid(&p);
        }
        p.project.levels[1].elevation_mm = 3100;
        p.project.levels[0].walls[0].to_next = true;
        invalid(&p);
        p.project.levels.pop();
        invalid(&p);
    }
    #[test]
    fn migrate_legacy_then_roundtrip() {
        let legacy = br#"{"version":1,"levels":[[
            {"a":[0,0],"b":[41,0],"width":200,"height":3000,"opening":"Door"},
            {"a":[41,0],"b":[41,30],"width":200,"height":3000}
        ]]}"#;
        let p = Project::decode(legacy).unwrap();
        assert_eq!(p.version, PROJECT_VERSION);
        assert_eq!(
            p.levels[0].walls[0].inserts,
            vec![Insert::new(2, Opening::Door, 2050)]
        );
        assert_eq!(p.levels[0].walls[1].id, 3);
        assert_eq!(
            Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap(),
            p
        );
        assert!(Project::decode(br#"{"version":3,"levels":[[]]}"#).is_err());
    }

    fn sample() -> Project {
        let mut p = Project::default();
        p.append_wall(0, Wall::between([0, 8000], [0, 0]).unwrap());
        p.place(0, 0, Opening::Door, 1200);
        p.place(0, 0, Opening::Window, 5000);
        p
    }

    #[test]
    fn constraints_and_reversed_geometry() {
        let mut p = sample();
        let before = p.clone();
        for offset in [-100, 450, 1200, 2100, 5000, 7900] {
            p.place(0, 0, Opening::Door, offset);
        }
        assert_eq!(p, before);
        let w = &mut p.levels[0].walls[0];
        assert_eq!(w.offset_at([0., 6800.], 100), 1200);
        assert_eq!(w.sections()[0], [0., 0.75, 0., 3.]);
        assert!(w.resized([0, 2500]).is_none());
        w.adjust(2, Property::Sill, 100);
        w.adjust(3, Property::Height, 900);
        w.adjust(3, Property::Offset, -3000);
        assert_eq!(w, &before.levels[0].walls[0]);
        w.adjust(3, Property::Offset, 100);
        w.adjust(3, Property::Width, 100);
        w.adjust(3, Property::Height, 100);
        w.adjust(3, Property::Sill, 100);
        assert_eq!(w.minimum_height(), 2400);
        assert_eq!(w.sections()[3], [4.45, 5.75, 2.3, 3.]);
        let volume = w
            .sections()
            .iter()
            .map(|[a, b, z, t]| (b - a) * (t - z) * 0.2)
            .sum::<f32>();
        assert!((volume - w.net_volume()).abs() < 0.00001);
        assert!(
            p.opening_schedule()
                .contains("1,1,3,Window,5100,1300,1300,1000")
        );
        assert!(
            p.schedule()
                .contains("1,0,1,8.000,200,3000,4.8000,2,4.0840")
        );
    }

    #[test]
    fn handedness_is_persistent_and_does_not_change_quantities() {
        let mut p = sample();
        let schedule = p.schedule();
        let door = &mut p.levels[0].walls[0].inserts[0];
        door.hinge_at_end = true;
        door.swing_left = true;
        let loaded = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(loaded, p);
        assert_eq!(loaded.schedule(), schedule);
        assert!(
            loaded
                .opening_schedule()
                .contains("1,1,2,Door,1200,900,2100,0,End,Left")
        );
    }

    #[test]
    fn invalid_files_are_rejected() {
        for (id, offset, width) in [
            (1, 5000, 1200),
            (7, 5000, 1200),
            (3, 1200, 1200),
            (3, i32::MIN, 1200),
            (3, 5000, i32::MAX),
        ] {
            let mut p = sample();
            let o = &mut p.levels[0].walls[0].inserts[1];
            o.id = id;
            o.offset = offset;
            o.width = width;
            assert!(Project::decode(&serde_json::to_vec(&p).unwrap()).is_err());
        }
    }

    #[test]
    fn copy_delete_and_undo_preserve_references() {
        let mut e = Editor::default();
        e.plan.project = sample();
        let original = e.plan.project.clone();
        e.edit(|p| {
            let copy = p.project.levels[0].walls[0]
                .relocated([2000, 8000])
                .unwrap();
            p.project.append_wall(0, copy);
        });
        let copied = e.plan.project.clone();
        assert_eq!(e.walls()[1].id, 4);
        assert_eq!(e.walls()[1].inserts[1].id, 6);
        e.edit(|p| {
            p.project.levels[0].walls[0].inserts.remove(0);
        });
        assert_eq!(e.walls()[0].inserts[0].id, 3);
        e.history(false);
        assert_eq!(e.plan.project, copied);
        e.history(false);
        assert_eq!(e.plan.project, original);
        e.history(true);
        assert_eq!(e.plan.project, copied);
        e.history(false);
        e.edit(|p| p.project.place(0, 0, Opening::Door, 3000));
        assert_eq!(e.walls()[0].inserts.last().unwrap().id, 7);
    }
    #[test]
    fn schedule() {
        let mut p = Project::default();
        p.levels.push(Level::empty(3000));
        p.append_wall(1, Wall::between([3000, 0], [0, 0]).unwrap());
        assert_eq!(
            p.schedule().lines().nth(1),
            Some("2,3,1,3.000,200,3000,1.8000,0,1.8000,,180.00")
        );
    }
    #[test]
    fn openings() {
        let mut w = Wall::between([0, 0], [4000, 0]).unwrap();
        for opening in [Opening::Door, Opening::Window] {
            w.inserts = vec![Insert::new(2, opening, 2000)];
            assert!(w.resized([800, 0]).is_none());
            let volume = w
                .sections()
                .iter()
                .map(|[a, b, z, t]| (b - a) * (t - z) * 0.2)
                .sum::<f32>();
            assert!((volume - w.net_volume()).abs() < 0.00001);
            assert!(volume < w.volume());
        }
    }
    #[test]
    fn transforms() {
        let w = Wall::between([0, 0], [0, 2000]).unwrap();
        assert!(w.relocated([0, 9999900]).is_none());
        assert_eq!(w.relocated([200, 100]).unwrap().b, [200, 2100]);
        assert!(w.resized([0, 0]).is_none());
        assert_eq!(w.resized([500, -1000]).unwrap().b, [500, -1000]);
    }
    #[test]
    fn geometry() {
        assert!(Wall::between([0, 0], [0, 0]).is_none());
        let w = Wall::between([1000, 0], Wall::orthogonal([1000, 0], [800, -5000])).unwrap();
        assert_eq!(w.b, [1000, -5000]);
        assert_eq!(w.volume(), 3.);
        assert_eq!(w.distance([1300., -5400.]), 500.);
    }
    #[test]
    fn history() {
        let mut e = Editor::default();
        e.edit(|p| {
            p.project.levels.push(Level::empty(3000));
            p.level = 1;
        });
        e.history(false);
        assert_eq!(e.plan.level, 0);
        e.history(true);
        assert_eq!(e.plan.level, 1);
        e.history(false);
        e.edit(|p| {
            p.project
                .append_wall(0, Wall::between([0, 0], [100, 0]).unwrap())
        });
        e.history(true);
        assert_eq!(e.walls().len(), 1);
    }
    #[test]
    fn sections_round_trip_and_follow_editor_history() {
        use crate::elevation::{Direction, Section};
        let mut e = Editor::default();
        let north = Section::at(Direction::North, [0, -1400]);
        let south = Section::at(Direction::South, [0, -1400]);
        e.edit(|p| p.project.save_section(north));
        e.edit(|p| p.project.save_section(north));
        e.history(false);
        assert!(e.plan.project.sections.is_empty());
        e.history(true);
        e.edit(|p| p.project.save_section(south));
        let original = e.plan.project.clone();
        assert_eq!(original.sections.len(), 2);
        assert_eq!(
            Project::decode(&serde_json::to_vec(&original).unwrap()).unwrap(),
            original
        );
        e.edit(|p| {
            p.project.sections.remove(0);
        });
        assert_eq!(e.plan.project.section_id(south), original.section_id(south));
        e.history(false);
        assert_eq!(e.plan.project, original);
        e.history(true);
        assert_eq!(e.plan.project.section_id(north), None);
    }

    #[test]
    fn reject_duplicate_or_invalid_section_references() {
        use crate::elevation::{Direction, Section};
        let mut p = Project::default();
        p.append_wall(0, Wall::between([0, 0], [4000, 0]).unwrap());
        p.save_section(Section::at(Direction::East, [2000, 0]));
        p.save_section(Section::at(Direction::East, [3000, 0]));
        let invalid =
            |p: &Project| assert!(Project::decode(&serde_json::to_vec(p).unwrap()).is_err());
        p.sections[1].cut.coordinate = 2000;
        invalid(&p);
        p.sections[1].cut.coordinate = i32::MIN;
        invalid(&p);
        p.sections[1].cut.coordinate = 3000;
        p.sections[1].id = p.levels[0].walls[0].id;
        invalid(&p);
    }

    #[test]
    fn length_changes_follow_shared_endpoints_and_undo() {
        let mut editor = Editor::default();
        editor.plan.project = Project::load(Path::new("examples/dimensions.json")).unwrap();
        let original = editor.plan.project.clone();
        let level = &original.levels[0];
        let dim = level.dimensions[0];
        let index = dim.wall_index(&level.walls).unwrap();
        let preview = level.length_preview(index, 16000).unwrap();
        assert_eq!(preview[index].a, [7500, -4000]);
        assert_eq!(preview[index].b, [-8500, -4000]);
        assert_eq!(preview[0].a, preview[index].b);
        assert_eq!(dim.length(&preview), Some(16.));
        assert!(level.loses_contact(&preview));
        assert!(!level.loses_contact(&level.walls));
        editor.edit(|p| p.project.levels[0].walls = preview);
        let edited = editor.plan.project.clone();
        assert_eq!(
            Project::decode(&serde_json::to_vec(&edited).unwrap()).unwrap(),
            edited
        );
        editor.history(false);
        assert_eq!(editor.plan.project, original);
        editor.history(true);
        assert_eq!(editor.plan.project, edited);
    }

    #[test]
    fn length_preserves_bearing_and_rejects_stranded_openings() {
        let p = Project::load(Path::new("examples/dimensions.json")).unwrap();
        let level = &p.levels[0];
        assert!(
            level
                .length_preview(1, 3140)
                .unwrap_err()
                .contains("Opening")
        );
        assert!(level.length_preview(1, 6200).unwrap_err().contains("6186"));
        let walls = level.length_preview(1, 9420).unwrap();
        assert_eq!(walls[1].b, [0, 8500]);
        assert_eq!(walls[1].inserts, level.walls[1].inserts);
        assert_eq!(walls[2].a, walls[1].b);
        assert!(level.loses_contact(&walls));
    }

    #[test]
    fn length_limits_and_collapsing_connections_are_checked() {
        let mut level = Level::empty(0);
        level.walls.push(Wall::between([0, 0], [2000, 0]).unwrap());
        level
            .walls
            .push(Wall::between([3000, 0], [2000, 0]).unwrap());
        for mm in [0, 3000, 10000100, u32::MAX] {
            assert!(level.length_preview(0, mm).is_err());
        }
        let preview = level.length_preview(0, 2500).unwrap();
        assert_eq!(preview[1].b, [2500, 0]);
        assert!(!level.loses_contact(&preview));
    }

    #[test]
    fn persistence() {
        let path = std::env::temp_dir().join(format!("civilcad-test-{}.json", std::process::id()));
        let mut p = Project::default();
        p.save(&path).unwrap();
        p.append_wall(0, Wall::between([0, 0], [4000, 0]).unwrap());
        p.save(&path).unwrap();
        assert_eq!(p, Project::load(&path).unwrap());
        p.levels[0].walls[0].b = [0, 0];
        fs::write(&path, serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(Project::load(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn diagonal_walls_preserve_station_and_dimensions() {
    for (a, b) in [
        ([0, 0], [3000, 4000]),
        ([3000, 4000], [0, 0]),
        ([0, 4000], [3000, 0]),
        ([3000, 0], [0, 4000]),
    ] {
        let mut w = Wall::between(a, b).unwrap();
        assert_eq!(w.length(), 5.);
        assert_eq!(w.volume(), 3.);
        assert!(w.distance([1500., 2000.]) < 0.0001);
        assert_eq!(w.offset_at([1500., 2000.], 1), 2500);
        let outline = w.footprint(0., w.length());
        assert!(
            ((outline[0][0] - outline[3][0]).hypot(outline[0][1] - outline[3][1]) - 0.2).abs()
                < 0.0001
        );
        w.inserts.push(Insert::new(1, Opening::Window, 3000));
        assert_eq!(w.sections()[0], [0., 2.4, 0., 3.]);
        assert!(w.resized([1500, 2000]).is_none());
        assert_eq!(w.relocated([10000, 10000]).unwrap().inserts, w.inserts);
    }
}

#[test]
fn slab_follows_boundaries_and_level_copy() {
    let project = Project::decode(include_bytes!("../examples/slab.json")).unwrap();
    assert_eq!(project.version, PROJECT_VERSION);
    assert!(
        project
            .slab_schedule()
            .contains("1,11,0,-0.250,250,140.000,35.000,OK")
    );
    let mut e = Editor::default();
    e.plan.project = project.clone();
    e.edit(|p| p.add_level(true));
    assert_eq!(e.plan.project.levels[1].slab.as_ref().unwrap().id, 12);
    e.edit(|p| p.project.levels[1].walls.clear());
    assert!(
        e.plan
            .project
            .slab_schedule()
            .contains("No closed boundary")
    );
    assert!(!e.plan.project.can_remove(1));
    e.history(false);
    assert!(
        e.plan
            .project
            .slab_schedule()
            .contains("2,12,3,2.750,250,140.000,35.000,OK")
    );
    e.history(false);
    assert_eq!(e.plan.project, project);
    e.history(true);
    assert_eq!(
        e.plan.project,
        Project::decode(&serde_json::to_vec(&e.plan.project).unwrap()).unwrap()
    );
}

#[test]
fn slab_rejects_duplicate_id_or_invalid_thickness() {
    let mut project = Project::decode(include_bytes!("../examples/slab.json")).unwrap();
    for (id, thickness_mm) in [(1, 200), (11, 0), (11, 1001)] {
        project.levels[0].slab = Some(Slab { id, thickness_mm });
        assert!(Project::decode(&serde_json::to_vec(&project).unwrap()).is_err());
    }
}

#[cfg(test)]
mod junction_tests {
    use super::*;
    fn target(x: i32) -> Wall {
        Wall::between([x * 100, -2000], [x * 100, 2000]).unwrap()
    }
    #[test]
    fn trim_flips_the_retained_side_and_extends_either_end() {
        let w = Wall::between([0, 0], [5000, 0]).unwrap();
        let a = w.trim_to(&target(10), false).unwrap();
        let b = w.trim_to(&target(10), true).unwrap();
        assert_eq!((a.a, a.b), ([1000, 0], [5000, 0]));
        assert_eq!((b.a, b.b), ([0, 0], [1000, 0]));
        assert_eq!(w.trim_to(&target(-20), false).unwrap().a, [-2000, 0]);
        assert_eq!(w.trim_to(&target(60), true).unwrap().b, [6000, 0]);
        let reverse = Wall::between([5000, 0], [0, 0]).unwrap();
        assert_eq!(reverse.trim_to(&target(-20), false).unwrap().b, [-2000, 0]);
        assert_eq!(reverse.trim_to(&target(10), false).unwrap().b, [1000, 0]);
    }

    #[test]
    fn preserves_opening_positions_and_rejects_blocked_junctions() {
        let mut w = Wall::between([0, 0], [5000, 0]).unwrap();
        w.inserts.push(Insert::new(7, Opening::Door, 2000));
        for x in [-20, 10] {
            let edited = w.trim_to(&target(x), false).unwrap();
            assert_eq!(edited.inserts[0].offset + x * 100, 2000);
            assert_eq!(edited.inserts[0].id, 7);
        }
        assert!(w.trim_to(&target(20), false).is_err());
        assert!(w.trim_to(&target(15), false).is_err());
        assert!(w.trim_to(&target(10), true).is_err());
        let mut blocked = target(60);
        blocked.inserts.push(Insert::new(8, Opening::Window, 2000));
        assert_eq!(
            w.trim_to(&blocked, false).unwrap_err(),
            "Target opening blocks the junction"
        );
    }

    #[test]
    fn rejects_invalid_targets_and_unreachable_grid_points() {
        let w = Wall::between([0, 0], [5000, 0]).unwrap();
        for other in [
            target(0),
            target(50),
            Wall::between([0, 1000], [2000, 1000]).unwrap(),
            Wall::between([6000, 500], [6000, 3500]).unwrap(),
        ] {
            assert!(w.trim_to(&other, false).is_err());
        }
        let w = Wall::between([0, 0], [5000, 50]).unwrap();
        let mut target = Wall::between([5120, -100], [5120, 400]).unwrap();
        target.width = 50;
        assert!(w.trim_to(&target, false).is_err());
        target.width = 200;
        assert_eq!(w.trim_to(&target, false).unwrap().b, [5200, 52]);
    }

    #[test]
    fn extension_restores_enclosure_and_preserves_model_history() {
        let mut editor = Editor::default();
        editor.plan.project = Project::load(Path::new("examples/junction.json")).unwrap();
        let original = editor.plan.project.clone();
        let rooms = crate::rooms::detect(editor.walls());
        assert_eq!(rooms.len(), 3);
        let partition = editor.walls().iter().position(|w| w.id == 10).unwrap();
        let replacement = editor.walls()[partition]
            .trim_to(&editor.walls()[0], false)
            .unwrap();
        assert_eq!(replacement.a, [-7912, 0]);
        editor.edit(|p| p.project.levels[0].walls[partition] = replacement);
        assert!(editor.plan.project.levels[0].loses_contact(&original.levels[0].walls));
        let closed = crate::rooms::detect(editor.walls());
        assert_eq!(closed.len(), 4);
        let area = |r: &[crate::rooms::Room]| r.iter().map(|room| room.area).sum::<f64>();
        assert!((area(&closed) - area(&rooms)).abs() < 0.001);
        let saved = editor.plan.project.clone();
        assert_eq!(
            Project::decode(&serde_json::to_vec(&saved).unwrap()).unwrap(),
            saved
        );
        editor.history(false);
        assert_eq!(editor.plan.project, original);
        editor.history(true);
        assert_eq!(editor.plan.project, saved);
    }
}

#[cfg(test)]
mod split_tests {
    use super::*;

    #[test]
    fn splitting_a_linked_wall_preserves_hosts_opening_ids_and_quantities() {
        let mut e = Editor::default();
        e.plan.project = Project::load(Path::new("examples/storeys.json")).unwrap();
        e.plan.selected = Some(0);
        let before = e.plan.project.clone();
        let wall = &before.levels[0].walls[0];
        e.edit(|p| p.split_selected([-2900, 5300]));
        let (a, b) = (&e.walls()[0], &e.walls()[1]);
        assert_eq!((a.id, b.id), (wall.id, 17));
        assert_eq!(a.b, b.a);
        assert_eq!((a.length(), b.length()), (4., 7.));
        assert_eq!(e.plan.selected, Some(1));
        assert!(a.to_next && b.to_next);
        assert!((a.net_volume() + b.net_volume() - wall.net_volume()).abs() < 1e-5);
        assert_eq!(a.inserts, [wall.inserts[1].clone()]);
        for (opening, original) in b.inserts.iter().zip([&wall.inserts[0], &wall.inserts[2]]) {
            let mut restored = opening.clone();
            restored.offset += 4000;
            assert_eq!(&restored, original);
        }
        assert_eq!(b.inserts.len(), 2);
        assert_eq!(crate::rooms::detect(e.walls())[0].area, 85.8);
        let after = e.plan.project.clone();
        assert_eq!(
            Project::decode(&serde_json::to_vec(&after).unwrap()).unwrap(),
            after
        );
        e.history(false);
        assert_eq!(e.plan.project, before);
        e.history(true);
        assert_eq!(e.plan.project, after);
        e.edit(|p| p.project.shift(1, 100));
        assert!(e.walls()[..2].iter().all(|w| w.height == 3700));
    }

    #[test]
    fn invalid_splits_do_not_allocate_ids_or_create_history() {
        let mut e = Editor::default();
        e.plan.project = Project::load(Path::new("examples/storeys.json")).unwrap();
        e.plan.selected = Some(0);
        let original = e.plan.project.clone();
        for point in [
            [-6900, 5300],
            [4100, 5300],
            [4500, 5300],
            [-1300, 5300],
            [-5000, 5300],
            [-2900, 5400],
        ] {
            e.edit(|p| p.split_selected(point));
            assert_eq!(e.plan.project, original);
            assert!(e.undo.is_empty());
        }
        let mut wall = Wall::between([0, 0], [4000, 0]).unwrap();
        wall.inserts.push(Insert::new(1, Opening::Window, 2000));
        for x in [1400, 2600] {
            assert!(wall.split_parts([x * 100, 0]).is_err());
        }
    }

    #[test]
    fn dimensions_stay_on_outer_ends_after_reversed_and_repeated_splits() {
        let mut plan = Plan {
            project: Project::load(Path::new("examples/dimensions.json")).unwrap(),
            selected: Some(5),
            column: None,
            beam: None,
            footing: None,
            level: 0,
        };
        let points = plan.project.levels[0].dimensions[0].points(&plan.project.levels[0].walls);
        plan.split_selected([0, -4000]);
        plan.split_selected([-3000, -4000]);
        let level = &plan.project.levels[0];
        let dim = level.dimensions[0];
        assert_eq!(dim.points(&level.walls), points);
        assert_eq!(dim.length(&level.walls), Some(15.));
        assert_eq!(dim.anchors.map(Anchor::host), [Some(15), Some(6)]);
        assert_eq!(dim.wall_index(&level.walls), None);
        plan.add_level(true);
        let copy = &plan.project.levels[1];
        assert_eq!(copy.dimensions[0].points(&copy.walls), points);
        assert_ne!(copy.dimensions[0].anchors, dim.anchors);
    }

    #[test]
    fn diagonal_split_only_uses_grid_points_on_original_bearing() {
        let wall = Wall::between([50, 38], [0, 0]).unwrap();
        let point = wall.split_point([24.6, 19.2]).unwrap();
        assert_eq!(point, [25, 19]);
        let [a, b] = wall.split_parts(point).unwrap();
        assert_eq!(a.angle(), wall.angle());
        assert!(b.split_point([12., 9.]).is_err());
        assert!(wall.split_parts([25, 18]).is_err());
    }
}

#[cfg(test)]
mod join_tests {
    use super::*;
    fn pair(a: XY, b: XY) -> Plan {
        let mut p = Plan::default();
        p.project
            .append_wall(0, Wall::between([0, 0], [5000, 0]).unwrap());
        p.project.append_wall(0, Wall::between(a, b).unwrap());
        p.selected = Some(0);
        p
    }
    #[test]
    fn joining_preserves_door_hinge_and_swing_in_world_coordinates() {
        for (a, b, expected, reverse) in [
            ([5000, 0], [10000, 0], 6500, false),
            ([10000, 0], [5000, 0], 8500, true),
            ([-5000, 0], [0, 0], 1500, false),
            ([0, 0], [-5000, 0], 3500, true),
        ] {
            let mut p = pair(a, b);
            p.project.place(0, 1, Opening::Door, 1500);
            p.project.place(0, 0, Opening::Window, 2000);
            p.join_selected(1);
            let level = &p.project.levels[0];
            assert_eq!(level.walls.len(), 1);
            let w = &level.walls[0];
            assert_eq!(w.id, 1);
            assert_eq!(w.length(), 10.);
            let door = w.inserts.iter().find(|o| o.id == 3).unwrap();
            assert_eq!(door.offset, expected);
            assert_eq!((door.hinge_at_end, door.swing_left), (reverse, reverse));
            let window = w.inserts.iter().find(|o| o.id == 4).unwrap();
            assert_eq!(window.offset, if w.a[0] < 0 { 7000 } else { 2000 });
            assert_eq!(
                Project::decode(&serde_json::to_vec(&p.project).unwrap()).unwrap(),
                p.project
            );
        }
    }
    #[test]
    fn join_rebinds_outer_anchors_and_undo_restores_split() {
        let mut editor = Editor::default();
        editor.plan.project = Project::load(Path::new("examples/dimensions.json")).unwrap();
        let original = editor.plan.project.levels[0].clone();
        editor.plan.selected = Some(5);
        editor.edit(|p| p.split_selected([0, -4000]));
        let split = editor.plan.project.clone();
        editor.edit(|p| p.join_selected(5));
        assert_eq!(editor.plan.selected, Some(5));
        let merged = editor.plan.project.clone();
        let floor = &merged.levels[0];
        assert_eq!(floor.walls.len(), original.walls.len());
        assert_eq!(floor.walls[5].id, 14);
        assert_eq!(floor.dimensions[0].wall_index(&floor.walls), Some(5));
        assert_eq!(
            floor.dimensions[0].points(&floor.walls),
            original.dimensions[0].points(&original.walls)
        );
        editor.history(false);
        assert_eq!(editor.plan.project, split);
        editor.history(true);
        assert_eq!(editor.plan.project, merged);
    }
    #[test]
    fn seam_references_and_incompatible_geometry_block_join() {
        for (a, b) in [
            ([5000, 0], [3000, 0]),
            ([5000, 0], [5000, 1000]),
            ([5500, 0], [7000, 0]),
        ] {
            let mut p = pair(a, b);
            let original = p.project.clone();
            p.join_selected(1);
            assert_eq!(p.project, original);
        }
        let mut p = pair([5000, 0], [10000, 0]);
        let floor = &mut p.project.levels[0];
        floor.walls[1].width += 50;
        assert!(floor.joined_wall(0, 1).is_err());
        floor.walls[1].width -= 50;
        floor.walls[1].to_next = true;
        assert!(floor.joined_wall(0, 1).is_err());
        floor.walls[1].to_next = false;
        let dim = Dimension::wall(&floor.walls[1]);
        p.project.add_dimension(0, dim);
        let original = p.project.clone();
        p.join_selected(1);
        assert_eq!(p.project, original);
    }
}

#[cfg(test)]
mod offset_tests {
    use super::*;
    #[test]
    fn offsets_are_perpendicular_and_preserve_the_bearing() {
        let mut floor = Level::empty(0);
        floor
            .walls
            .push(Wall::between([0, 0], [3000, 4000]).unwrap());
        for (right, expected) in [(false, [-800, 600]), (true, [800, -600])] {
            let copy = floor.parallel_copy(0, 1000, right, false).unwrap();
            assert_eq!(copy.a, expected);
            assert_eq!(copy.b, [3000 + expected[0], 4000 + expected[1]]);
            assert_eq!(copy.angle(), floor.walls[0].angle());
        }
        assert!(
            floor
                .parallel_copy(0, 1101, false, false)
                .unwrap_err()
                .contains("1100")
        );
    }
    #[test]
    fn parallel_overlap_checks_respect_width_and_finite_length() {
        let mut floor = Level::empty(0);
        floor.walls.push(Wall::between([0, 0], [5000, 0]).unwrap());
        floor
            .walls
            .push(Wall::between([6000, 2000], [3000, 2000]).unwrap());
        for mm in [0, 100, 1900, 2000, 2100, 10000100, u32::MAX] {
            assert!(floor.parallel_copy(0, mm, false, false).is_err());
        }
        for mm in [200, 1800, 2200] {
            assert!(floor.parallel_copy(0, mm, false, false).is_ok());
        }
        floor.walls[1].b = [5000, 2000];
        assert!(floor.parallel_copy(0, 2000, false, false).is_ok());
    }
    #[test]
    fn offset_copy_gets_new_ids_and_keeps_linked_height_and_opening_options() {
        let mut e = Editor::default();
        e.plan.project = Project::load(Path::new("examples/storeys.json")).unwrap();
        let before = e.plan.project.clone();
        let floor = &before.levels[0];
        assert!(
            floor
                .parallel_copy(0, 3000, true, false)
                .unwrap()
                .inserts
                .is_empty()
        );
        let copy = floor.parallel_copy(0, 3000, true, true).unwrap();
        assert_eq!(copy.inserts, floor.walls[0].inserts);
        e.edit(|p| p.project.append_wall(0, copy));
        let w = e.walls().last().unwrap();
        assert_eq!(w.a, [-6900, 2300]);
        assert!(w.to_next);
        assert_eq!(w.id, 17);
        assert_eq!(
            w.inserts.iter().map(|o| o.id).collect::<Vec<_>>(),
            [18, 19, 20]
        );
        let rooms = crate::rooms::detect(e.walls());
        assert_eq!(rooms.len(), 2);
        assert!((rooms.iter().map(|r| r.area).sum::<f64>() - 85.8).abs() < 1e-6);
        let after = e.plan.project.clone();
        assert_eq!(
            Project::decode(&serde_json::to_vec(&after).unwrap()).unwrap(),
            after
        );
        e.history(false);
        assert_eq!(e.plan.project, before);
        e.history(true);
        assert_eq!(e.plan.project, after);
    }
}

#[cfg(test)]
mod level_name_tests {
    use super::*;

    #[test]
    fn level_name_validation_and_history() {
        let mut e = Editor::default();
        e.plan.project = Project::load(Path::new("examples/grids.json")).unwrap();
        let original = e.plan.project.clone();
        assert!(original.check_name(0, "Main (East)").is_ok());
        e.edit(|p| p.project.levels[0].name = Some("Main (East)".into()));
        let renamed = e.plan.project.clone();
        for name in [
            "",
            " main",
            "main (EAST)",
            "Level 4",
            "=1+2",
            "@bad",
            "longer than twenty characters",
            "a\nb",
        ] {
            assert!(renamed.check_name(1, name).is_err(), "{name}");
            let mut invalid = renamed.clone();
            invalid.levels[1].name = Some(name.into());
            assert!(Project::decode(&serde_json::to_vec(&invalid).unwrap()).is_err());
        }
        assert_eq!(
            Project::decode(&serde_json::to_vec(&renamed).unwrap()).unwrap(),
            renamed
        );
        e.history(false);
        assert_eq!(e.plan.project, original);
        e.history(true);
        assert_eq!(e.plan.project, renamed);
        e.edit(|p| p.add_level(true));
        assert_eq!(e.plan.project.levels[2].title(2), "Level 3");
    }
    #[test]
    fn names_are_escaped_in_all_schedules_and_pdf_views() {
        let mut p = Project::load(Path::new("examples/storeys.json")).unwrap();
        p.add_slab(0, 200);
        let d = Dimension::wall(&p.levels[0].walls[0]);
        p.add_dimension(0, d);
        assert!(!p.schedule().contains("LevelName"));
        p.levels[0].name = Some(r#"Floor (A), "East""#.into());
        for csv in [
            p.schedule(),
            p.opening_schedule(),
            p.slab_schedule(),
            crate::rooms::schedule(&p),
            crate::dimensions::schedule(&p),
        ] {
            assert!(csv.lines().next().unwrap().ends_with(",LevelName"));
            assert!(
                csv.lines()
                    .nth(1)
                    .unwrap()
                    .ends_with(r#","Floor (A), ""East""""#)
            );
        }
        let cut = crate::elevation::Section::at(crate::elevation::Direction::North, [0, 0]);
        for doc in [
            crate::sheets::pdf(&p),
            crate::sheets::elevations(&p),
            crate::sheets::section(&p, cut),
        ] {
            assert!(
                String::from_utf8(doc)
                    .unwrap()
                    .contains(r#"Floor \(A\), "East""#)
            );
        }
    }
}

#[cfg(test)]
mod wall_type_tests {
    use super::*;

    fn sample() -> Project {
        Project::load(Path::new("examples/wall-types.json")).unwrap()
    }
    #[test]
    fn shared_width_copies_across_floors_and_reverts_in_one_edit() {
        let mut editor = Editor::default();
        editor.plan.project = sample();
        editor.edit(|p| p.add_level(true));
        editor.edit(|p| p.project.set_width(1, 6, 300));
        for l in &editor.plan.project.levels {
            assert_eq!(l.walls[0].width, 200);
            assert_eq!(l.walls[6].width, 300);
            assert_eq!(l.walls[7].volume(), 13.5);
        }
        editor.history(false);
        assert_eq!(editor.plan.project.wall_types[0].width, 250);
        assert_eq!(editor.plan.project.levels[0].walls[7].width, 250);
        editor.history(true);
        editor.edit(|p| p.project.wall_types[0].name = "Interior".into());
        assert_eq!(
            editor.plan.project.schedule().matches("Interior").count(),
            4
        );
        editor.history(false);
        assert_eq!(editor.plan.project.wall_types[0].name, "Partition");
        assert_eq!(editor.plan.project.wall_types[0].width, 300);
    }

    #[test]
    fn detaching_preserves_width_and_reassignment_updates_it() {
        let mut p = sample();
        p.assign_type(0, 6, None);
        p.set_width(0, 7, 400);
        assert_eq!(p.levels[0].walls[6].width, 250);
        p.assign_type(0, 6, Some(0));
        assert_eq!(p.levels[0].walls[6].width, 400);
        p.create_type(0, 6, "Core, \"A\"".into());
        p.levels[0].name = Some("Lobby".into());
        assert!(p.schedule().contains("\"Core, \"\"A\"\"\",\"Lobby\""));
        assert_eq!(
            Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap(),
            p
        );
    }

    #[test]
    fn invalid_type_metadata_is_rejected() {
        let mut p = sample();
        for name in [
            "",
            "partition",
            "=bad",
            "Trailing ",
            "012345678901234567890",
        ] {
            assert!(p.check_type_name(None, name).is_err());
        }
        let invalid = |p: &Project| Project::decode(&serde_json::to_vec(p).unwrap()).is_err();
        p.levels[0].walls[6].wall_type = Some(99);
        assert!(invalid(&p));
        p.levels[0].walls[6].wall_type = Some(0);
        p.wall_types[0].width = 150;
        assert!(invalid(&p));
        p.wall_types[0].width = 250;
        p.wall_types.push(p.wall_types[0].clone());
        assert!(invalid(&p));
    }

    #[test]
    fn split_inherits_type_and_join_requires_same_type() {
        let mut plan = Plan::default();
        plan.project
            .append_wall(0, Wall::between([0, 0], [8000, 0]).unwrap());
        plan.project.create_type(0, 0, "Core".into());
        plan.selected = Some(0);
        plan.split_selected([4000, 0]);
        assert_eq!(
            plan.project.levels[0].joined_wall(0, 1).unwrap().wall_type,
            Some(0)
        );
        plan.project.assign_type(0, 1, None);
        assert!(plan.project.levels[0].joined_wall(0, 1).is_err());
    }

    #[test]
    fn chained_walls_can_switch_types_without_retroactive_changes() {
        let mut editor = Editor::default();
        editor.plan.project = sample();
        for (i, kind) in [Some(0), None, Some(0)].into_iter().enumerate() {
            let x = i as i32 * 4000;
            let wall = editor
                .plan
                .project
                .new_wall([x, 20000], [x + 4000, 20000], kind)
                .unwrap();
            editor.edit(|p| p.project.append_wall(0, wall));
        }
        assert_eq!(
            editor.walls()[8..]
                .iter()
                .map(|w| w.width)
                .collect::<Vec<_>>(),
            vec![250, 200, 250]
        );
        editor.history(false);
        assert_eq!(editor.walls().last().unwrap().wall_type, None);
        editor.history(true);
        assert_eq!(editor.walls().last().unwrap().wall_type, Some(0));
        assert!(
            editor
                .plan
                .project
                .new_wall([0, 0], [0, 0], Some(0))
                .is_none()
        );
        assert!(
            editor
                .plan
                .project
                .new_wall([0, 0], [1000, 0], Some(1))
                .is_none()
        );
    }
}

#[cfg(test)]
mod column_tests {
    use super::*;
    #[test]
    fn column_constraints_schedules_and_views_survive_round_trip() {
        let mut p = Project::decode(include_bytes!("../examples/columns.json")).unwrap();
        assert!(!p.can_remove(1));
        assert!(!p.accepts_elevation(1, 20100));
        p.shift(1, 100);
        assert!(p.levels[0].columns.iter().all(|c| c.height == 3700));
        assert!(
            p.column_schedule()
                .contains("1,1,-5000,-3000,0,3700,400,600,3700,Next level,0.8880")
        );
        let p = Project::decode(&serde_json::to_vec(&p).unwrap()).unwrap();
        assert!(crate::axon::extents(&p, Default::default()).is_some());
        let section = crate::elevation::Elevation::section(&p, p.sections[0].cut);
        assert!(
            section
                .panels
                .iter()
                .any(|f| f.material == crate::elevation::Material::Cut)
        );
    }
    #[test]
    fn invalid_or_conflicting_columns_are_rejected() {
        let p = Project::decode(include_bytes!("../examples/columns.json")).unwrap();
        for (id, center, height) in [
            (1, [0, 0], 3600),
            (2, [-4800, -3000], 3600),
            (2, [0, 0], 3100),
        ] {
            let mut bad = p.clone();
            let c = &mut bad.levels[0].columns[1];
            c.id = id;
            c.center = center;
            c.height = height;
            assert!(Project::decode(&serde_json::to_vec(&bad).unwrap()).is_err());
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;
    fn frame() -> Project {
        Project::decode(include_bytes!("../examples/frame.json")).unwrap()
    }
    #[test]
    fn beams_follow_columns_and_copy_with_new_supports() {
        let mut p = Plan {
            project: frame(),
            ..Default::default()
        };
        assert!(
            p.project
                .beam_schedule()
                .contains("8,1,1,2,5.000,300,500,3100,3600,0.7500")
        );
        assert!(!p.project.accepts_elevation(1, 400));
        p.project.shift(1, 100);
        p.project.levels[0].columns[0].center[0] -= 1000;
        let span = p.project.levels[0].spans().next().unwrap().1;
        assert_eq!(span.axis.length(), 6.);
        assert_eq!(span.top, 3700);
        p.add_level(true);
        let l = &p.project.levels[2];
        assert_eq!(l.spans().count(), 7);
        assert!(
            l.beams
                .iter()
                .all(|b| b.id >= 15 && b.supports.iter().all(|id| *id >= 15))
        );
        assert_eq!(
            p.project,
            Project::decode(&serde_json::to_vec(&p.project).unwrap()).unwrap()
        );
    }
    #[test]
    fn rejects_dangling_duplicate_or_invalid_beams() {
        for supports in [[1, 1], [99, 2], [3, 2]] {
            let mut p = frame();
            p.levels[0].beams[0].supports = supports;
            assert!(Project::decode(&serde_json::to_vec(&p).unwrap()).is_err());
        }
        let mut p = frame();
        p.levels[0].beams[0].depth = 0;
        assert!(Project::decode(&serde_json::to_vec(&p).unwrap()).is_err());
    }
}

#[cfg(test)]
mod foundation_tests {
    use super::*;
    fn project() -> Project {
        Project::decode(include_bytes!("../examples/footings.json")).unwrap()
    }
    #[test]
    fn pads_follow_supports_reject_collisions_and_remap_on_floor_copy() {
        let mut plan = Plan {
            project: project(),
            ..Default::default()
        };
        let l = &mut plan.project.levels[0];
        l.move_column(0, [-1000, -3000]);
        assert_eq!(l.columns[0].center, [-5000, -3000]);
        l.move_column(0, [-7000, -3000]);
        assert_eq!(l.footings[0].center, [-7000, -3000]);
        plan.add_level(true);
        let copied = &plan.project.levels[2];
        assert_eq!(copied.footings.len(), 6);
        assert_eq!(copied.footings[0].host, Some(copied.columns[0].id));
        assert_ne!(copied.footings[0].host, Some(1));
        plan.project.levels[0].remove_column(0);
        assert!(plan.project.levels[0].footings[0].host.is_none());
        let bytes = serde_json::to_vec(&plan.project).unwrap();
        assert_eq!(Project::decode(&bytes).unwrap(), plan.project);
    }
    #[test]
    fn rejects_misaligned_or_invalid_foundations() {
        for field in ["id", "host", "center", "thickness", "width"] {
            let mut p = project();
            let f = &mut p.levels[0].footings[0];
            match field {
                "id" => f.id = 1,
                "host" => f.host = Some(500),
                "center" => f.center = [0, 0],
                "thickness" => f.thickness = 0,
                _ => f.width = 199,
            }
            assert!(
                Project::decode(&serde_json::to_vec(&p).unwrap()).is_err(),
                "{field}"
            );
        }
    }
    #[test]
    fn pad_section_and_quantities_include_level_shift() {
        let mut p = project();
        p.shift(0, -200);
        let scene = crate::elevation::Elevation::section(&p, p.sections[0].cut);
        assert!(
            scene
                .panels
                .iter()
                .any(|panel| panel.material == crate::elevation::Material::Cut
                    && (panel.bottom + 0.7).abs() < 0.001
                    && (panel.top + 0.2).abs() < 0.001)
        );
        assert!(
            p.footing_schedule()
                .contains("15,1,1,-5000,-3000,1800,1500,500,-200,-700,1.3500")
        );
        assert!(crate::sheets::pdf(&p).starts_with(b"%PDF"));
    }
}

#[cfg(test)]
mod precision_tests {
    use super::*;
    #[test]
    fn migrate_once_and_preserve_dimension_locks() {
        let mut p = Project::decode(include_bytes!("../examples/spacing.json")).unwrap();
        assert_eq!(p.levels[0].dimensions[1].locked_squared, Some(16_000_000));
        assert_eq!(p.levels[0].dimensions[1].offset, 1000);
        p.levels[0].walls[0].a[0] = -4001;
        let encoded = serde_json::to_vec(&p).unwrap();
        assert_eq!(Project::decode(&encoded).unwrap(), p);
        let p = Project::decode(include_bytes!("../examples/precision.json")).unwrap();
        assert_eq!(p.levels[0].walls[0].length_mm(), 4035);
        assert_eq!(p.levels[0].dimensions[0].offset, -517);
    }

    #[test]
    fn legacy_overflow_is_rejected() {
        let mut json: serde_json::Value =
            serde_json::from_slice(include_bytes!("../examples/spacing.json")).unwrap();
        for pointer in [
            "/levels/0/walls/0/a/0",
            "/levels/0/dimensions/1/offset",
            "/levels/0/dimensions/1/locked_squared",
        ] {
            let field = json.pointer_mut(pointer).unwrap();
            let original = field.take();
            *field = if pointer.ends_with("squared") {
                i64::MAX.into()
            } else {
                i32::MAX.into()
            };
            assert!(Project::decode(&serde_json::to_vec(&json).unwrap()).is_err());
            *json.pointer_mut(pointer).unwrap() = original;
        }
    }

    #[test]
    fn trim_at_model_extents_keeps_exact_intersection() {
        let a = Wall::between([-10_000_000, 0], [10_000_000, 0]).unwrap();
        let b = Wall::between([9_999_123, -10_000_000], [9_999_123, 10_000_000]).unwrap();
        assert_eq!(a.trim_to(&b, false).unwrap().b, [9_999_123, 0]);
    }
}

#[cfg(test)]
mod midpoint_tests {
    use super::*;
    fn sample() -> Project {
        Project::decode(include_bytes!("../examples/midpoints.json")).unwrap()
    }
    #[test]
    fn locked_midpoints_follow_moves_copy_and_delete() {
        let mut e = Editor::default();
        e.plan.project = sample();
        e.plan.project.levels[0].dimensions[0].locked_squared = Some(16_000_000);
        e.edit(|p| {
            let w = &mut p.project.levels[0].walls[0];
            *w = w.relocated([-1765, -2987]).unwrap();
        });
        assert_eq!(e.walls()[1].a, [2235, -2987]);
        let saved = serde_json::to_vec(&e.plan.project).unwrap();
        assert_eq!(Project::decode(&saved).unwrap(), e.plan.project);
        assert!(
            crate::dimensions::schedule(&e.plan.project)
                .contains("Wall 1 midpoint,Wall 2 midpoint,-1.765,0.013,2.235,0.013,4.000")
        );
        e.edit(|p| p.add_level(true));
        let copy = &e.plan.project.levels[1];
        assert_eq!(
            copy.dimensions[0].anchors.map(Anchor::host),
            [Some(copy.walls[0].id), Some(copy.walls[1].id)]
        );
        e.edit(|p| p.project.levels[1].delete_wall(0));
        assert!(e.plan.project.levels[1].dimensions.is_empty());
        assert_eq!(e.plan.project.levels[0].dimensions.len(), 2);
        e.history(false);
        assert!(e.plan.project.valid());
    }
    #[test]
    fn midpoint_host_cannot_silently_change_or_disappear() {
        let mut e = Editor::default();
        e.plan.project = sample();
        e.edit(|p| p.project.levels[0].walls[0].b[1] += 1);
        assert!(e.dimension_error.is_some());
        assert_eq!(e.plan.project, sample());
        e.plan.selected = Some(0);
        e.edit(|p| p.split_selected([-2000, 0]));
        assert_eq!(e.plan.project, sample());
        e.plan
            .project
            .append_wall(0, Wall::between([-2000, 3000], [-2000, 6000]).unwrap());
        assert!(
            e.plan
                .project
                .join_preview(0, 0, 2)
                .unwrap_err()
                .contains("midpoint")
        );
        e.plan.project.levels[0].walls[0].b[1] += 1;
        assert!(Project::decode(&serde_json::to_vec(&e.plan.project).unwrap()).is_err());
    }
}

#[test]
fn wall_roof_links_round_trip_and_reject_missing_targets() {
    let mut project = Project::load(std::path::Path::new("examples/gable.json")).unwrap();
    let bytes = serde_json::to_vec(&project).unwrap();
    assert_eq!(Project::decode(&bytes).unwrap(), project);
    project.levels[0].walls[0].top_roof = Some(999);
    assert!(Project::decode(&serde_json::to_vec(&project).unwrap()).is_err());
}
