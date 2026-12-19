//! Reference-first plan alignment. Only exact intersections on the model lattice are accepted.
use super::*;
use crate::locks::{Feature, Lock};
use crate::model::{Level, WallType};

type Result<T> = std::result::Result<T, &'static str>;
type Vector = [i64; 2];
fn delta(a: XY, b: XY) -> Vector {
    [0, 1].map(|i| i64::from(b[i]) - i64::from(a[i]))
}
fn cross(a: Vector, b: Vector) -> i64 {
    a[0] * b[1] - a[1] * b[0]
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Preference {
    #[default]
    Centre,
    Face,
    CoreFace,
    CoreCentre,
}
impl Preference {
    fn feature(self, w: &Wall, types: &[WallType], pos: [f32; 2]) -> Feature {
        let [x, y] = w.unit();
        let side = (pos[1] - w.a[1] as f32) * x - (pos[0] - w.a[0] as f32) * y;
        match self {
            Self::Centre => Feature::Axis,
            Self::CoreCentre => Feature::CoreCentre,
            Self::Face => Feature::Face(side >= 0.),
            Self::CoreFace => {
                Feature::CoreFace(side * 2. >= Feature::CoreCentre.offset(w, types) as f32)
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Line {
    pub grid: Option<Grid>,
    pub locking: bool,
    origin: XY,
    direction: Vector,
    beam: Option<u64>,
    wall: Option<u64>,
    offset: i32,
}
impl Line {
    fn wall(w: &Wall) -> Self {
        Self {
            grid: None,
            locking: false,
            origin: w.a,
            direction: delta(w.a, w.b),
            beam: None,
            wall: Some(w.id),
            offset: 0,
        }
    }
    fn normal(self) -> Vector {
        [-self.direction[1], self.direction[0]]
    }
    fn intersect(self, start: XY, d: Vector) -> Result<XY> {
        let den = cross(d, self.direction);
        if den == 0 {
            return Err("Parallel lines");
        }
        // Offset cross products by signed face distance times reference length.
        // A nonzero offset with irrational length cannot hit a lattice point.
        let mut num = i128::from(cross(delta(start, self.origin), self.direction)) * 2;
        if self.offset != 0 {
            let [x, y] = self.direction;
            let squared = x * x + y * y;
            let length = squared.isqrt();
            if length * length != squared {
                return Err("Face is off the 1 mm grid");
            }
            num -= i128::from(length) * i128::from(self.offset);
        }
        let den = i128::from(den) * 2;
        let step = d.map(|v| i128::from(v) * num);
        if step.iter().any(|s| s % den != 0) {
            return Err("Intersection is off the 1 mm grid");
        }
        let p = [0, 1].map(|i| i128::from(start[i]) + step[i] / den);
        if p.iter().any(|v| v.abs() > 10_000_000) {
            return Err("Outside model limits");
        }
        let p = p.map(|v| v as i32);
        if p == start && !self.locking {
            return Err("Already aligned");
        }
        Ok(p)
    }
}

struct Change {
    lock: Option<Lock>,
    floor: Level,
    from: XY,
    to: XY,
    description: String,
    outline: Vec<[f32; 2]>,
}
impl Line {
    fn change(
        self,
        l: &Level,
        pos: [f32; 2],
        pad: f32,
        preference: Preference,
        types: &[WallType],
    ) -> Result<Change> {
        let mut floor;
        let target;
        let mut feature = Feature::Axis;
        let (from, to, description, outline) = if let Some((i, c)) = l
            .columns
            .iter()
            .enumerate()
            .rfind(|(_, c)| c.contains(pos, pad))
        {
            if l.beams
                .iter()
                .any(|b| Some(b.id) == self.beam && b.supports.contains(&c.id))
            {
                return Err("Pick a column outside the reference beam");
            }
            target = c.id;
            let to = self.intersect(c.center, self.normal())?;
            floor = l.clone();
            floor.move_column(i, to);
            if floor.columns[i].center != to {
                return Err("Column or linked footing would overlap");
            }
            (
                c.center,
                to,
                format!("Move column C{}", c.id),
                floor.columns[i].footprint().to_vec(),
            )
        } else if let Some((i, w)) = l
            .walls
            .iter()
            .enumerate()
            .filter(|(_, w)| w.distance(pos) <= w.width as f32 / 2. + pad)
            .min_by(|(_, a), (_, b)| a.distance(pos).total_cmp(&b.distance(pos)))
        {
            target = w.id;
            if self.wall == Some(w.id) {
                return Err("Pick a different wall from the reference");
            }
            let d = delta(w.a, w.b);
            let (from, to, new, action) = if cross(d, self.direction) == 0 {
                feature = preference.feature(w, types, pos);
                let offset = feature.offset(w, types);
                let reversed = d[0] * self.direction[0] + d[1] * self.direction[1] < 0;
                let centre = Self {
                    offset: self.offset - if reversed { -offset } else { offset },
                    ..self
                };
                let to = centre.intersect(w.a, self.normal())?;
                (w.a, to, w.relocated(to), "Move wall")
            } else {
                let at = self.intersect(w.a, d)?;
                if at == w.b && !self.locking {
                    return Err("Already aligned");
                }
                let dot = |a: Vector| a[0] * d[0] + a[1] * d[1];
                let station = dot(delta(w.a, at));
                let start =
                    station <= 0 || (station < dot(d) && w.station(pos) < w.length() * 500.);
                feature = if start { Feature::Start } else { Feature::End };
                if start {
                    (w.a, at, w.resized_start(at), "Align wall start")
                } else {
                    (w.b, at, w.resized(at), "Align wall end")
                }
            };
            let new = new.ok_or("Outside limits or would cut an opening")?;
            if l.walls
                .iter()
                .enumerate()
                .any(|(k, other)| k != i && new.overlaps_parallel(other))
            {
                return Err("Walls would overlap");
            }
            let outline = new.footprint(0., new.length()).to_vec();
            floor = l.clone();
            floor.walls[i] = new;
            if l.collapses_dimension(&floor.walls) {
                return Err("Would collapse a dimension");
            }
            let warning = if l.loses_contact(&floor.walls) {
                " · Junction will separate"
            } else {
                ""
            };
            (from, to, format!("{action} #{}{warning}", w.id), outline)
        } else if let Some((b, span)) = l.spans().find(|(_, s)| s.contains(pos, pad)) {
            target = b.id;
            if cross(delta(span.axis.a, span.axis.b), self.direction) != 0 {
                return Err("Choose a parallel beam or move a support");
            }
            floor = l.clone();
            for id in b.supports {
                let i = l.columns.iter().position(|c| c.id == id).unwrap();
                if l.beams
                    .iter()
                    .any(|other| Some(other.id) == self.beam && other.supports.contains(&id))
                {
                    return Err("Shared support would move the reference");
                }
                let to = self.intersect(l.columns[i].center, self.normal())?;
                floor.move_column(i, to);
                if floor.columns[i].center != to {
                    return Err("Beam support or linked footing would overlap");
                }
            }
            let moved = b.span(&floor).ok_or("Invalid beam span")?;
            (
                span.axis.a,
                moved.axis.a,
                format!("Move B{} and both supports", b.id),
                moved.footprint().to_vec(),
            )
        } else if let Some((i, f)) = l
            .footings
            .iter()
            .enumerate()
            .rfind(|(_, f)| f.contains(pos))
        {
            target = f.id;
            if f.host.is_some() {
                return Err("Pick the linked column to move this footing");
            }
            let to = self.intersect(f.center, self.normal())?;
            floor = l.clone();
            floor.footings[i].center = to;
            if !floor.valid_footing(floor.footings[i], Some(i)) {
                return Err("Footings would overlap");
            }
            (
                f.center,
                to,
                format!("Move footing F{}", f.id),
                floor.footings[i].footprint().to_vec(),
            )
        } else {
            return Err("Pick a wall, column, beam or unlinked footing");
        };
        Ok(Change {
            lock: self.grid.filter(|_| self.locking).map(|grid| Lock {
                grid,
                target,
                feature,
            }),
            floor,
            from,
            to,
            description,
            outline,
        })
    }
}

impl Viewport {
    fn reference_line(&self, at: Point) -> Option<Line> {
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        let pos = self.world(at);
        let pad = 6000. / self.camera.scale;
        let wall = l
            .walls
            .iter()
            .filter(|w| w.distance(pos) <= w.width as f32 / 2. + pad)
            .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
            .map(|w| Line {
                offset: self
                    .ui
                    .align_preference
                    .feature(w, &p.project.wall_types, pos)
                    .offset(w, &p.project.wall_types),
                ..Line::wall(w)
            });
        // A grid often runs along the centre of the wall being picked.
        if self.ui.align_preference != Preference::Centre && wall.is_some() {
            return wall;
        }
        let dist = |g: &Grid| (pos[g.axis()] - g.coordinate as f32).abs();
        if let Some(g) = p
            .project
            .grids
            .iter()
            .filter(|g| dist(g) <= pad)
            .min_by(|a, b| dist(a).total_cmp(&dist(b)))
        {
            return Some(Line {
                grid: Some(*g),
                locking: false,
                origin: [g.coordinate; 2],
                direction: if g.horizontal { [1, 0] } else { [0, 1] },
                beam: None,
                wall: None,
                offset: 0,
            });
        }
        if wall.is_some() {
            return wall;
        }
        l.spans()
            .find(|(_, s)| s.contains(pos, pad))
            .map(|(b, s)| Line {
                beam: Some(b.id),
                wall: None,
                ..Line::wall(&s.axis)
            })
    }
    fn align_change(&self, at: Point, line: Line) -> Result<Change> {
        let p = &self.editor.plan;
        let mut change = line.change(
            &p.project.levels[p.level],
            self.world(at),
            4000. / self.camera.scale,
            self.ui.align_preference,
            &p.project.wall_types,
        )?;
        change.floor.resolve_spacing(&p.project.levels[p.level])?;
        if change
            .lock
            .is_some_and(|lock| p.project.locks.contains(&lock))
        {
            return Err("Already locked to this grid");
        }
        if !p.project.locks.is_empty() {
            let mut test = p.project.clone();
            test.levels[p.level] = change.floor.clone();
            if let Some(lock) = change.lock {
                test.locks.push(lock);
            }
            if !test.valid_locks() {
                return Err("Unlock the conflicting grid in Properties first");
            }
        }
        Ok(change)
    }
    pub(super) fn align_click(&mut self, at: Point, reference: Option<Line>) {
        if let Some(line) = reference {
            match self.align_change(at, line) {
                Ok(change) => {
                    self.editor.edit(|p| {
                        p.project.levels[p.level] = change.floor;
                        if let Some(lock) = change.lock {
                            p.project.locks.push(lock);
                        }
                    });
                    self.message = if change.lock.is_some() {
                        "Grid alignment locked"
                    } else {
                        "Aligned · Pick another target or finish"
                    }
                    .into();
                }
                Err(reason) => self.message = reason.into(),
            }
        } else if let Some(line) = self.reference_line(at) {
            self.tool = Tool::Align(Some(line));
            self.message.clear();
        }
    }
    pub(super) fn align_preview(&self, cursor: Option<Point>) -> Option<Preview> {
        let Tool::Align(reference) = self.tool else {
            return None;
        };
        let mut change = None;
        let hint = if let Some(line) = reference {
            match cursor.map(|at| self.align_change(at, line)) {
                Some(Ok(c)) => {
                    let [x, y] = delta(c.from, c.to);
                    let distance = (x as f64).hypot(y as f64);
                    let hint = if c.from == c.to {
                        "Click to lock this alignment".into()
                    } else {
                        format!(
                            "{} · {distance:.1} mm · Click to {}",
                            c.description,
                            if c.lock.is_some() {
                                "align and lock"
                            } else {
                                "apply"
                            }
                        )
                    };
                    change = Some(c);
                    hint
                }
                Some(Err(reason)) => reason.into(),
                None => "Pick a target to align".into(),
            }
        } else {
            match self.ui.align_preference {
                Preference::Face | Preference::CoreFace => {
                    "Pick near the desired wall face, or choose a grid or beam".into()
                }
                Preference::CoreCentre => "Pick a wall core centre, grid or beam".into(),
                Preference::Centre => "Pick a reference grid, wall or beam centreline".into(),
            }
        };
        Some(Preview {
            line: reference.or_else(|| self.reference_line(cursor?)),
            change,
            hint: format!("Align · {hint} · Esc to finish"),
        })
    }
}

pub(super) struct Preview {
    line: Option<Line>,
    change: Option<Change>,
    pub hint: String,
}
impl Preview {
    pub fn paint(self, window: &mut Drawing, area: Bounds, camera: Camera) {
        let Some(line) = self.line else { return };
        let screen = |p: XY| {
            camera.origin(area) + point(p[0] as f32, -(p[1] as f32)) * (camera.scale / 1000.)
        };
        let origin = screen(line.origin);
        let d = point(line.direction[0] as f32, -(line.direction[1] as f32)).normalize();
        let origin = origin + point(d.y, -d.x) * (line.offset as f32 * camera.scale / 2000.);
        let center = origin + d * (area.center() - origin).dot(d);
        let half = area.size.width.hypot(area.size.height) / 2.;
        let mut path = rune::shape::Path::new();
        let mut t = -half;
        while t < half {
            path = path
                .move_to((center + d * t).to_array())
                .line_to((center + d * (t + 8.)).to_array());
            t += 12.;
        }
        window.path(path, Some(1.5), rgb(0xffffff));
        if let Some(c) = self.change {
            let mut outline = rune::shape::Path::new();
            for (i, [x, y]) in c.outline.iter().chain(c.outline.first()).enumerate() {
                let v = (camera.origin(area) + point(*x, -*y) * camera.scale).to_array();
                outline = if i == 0 {
                    outline.move_to(v)
                } else {
                    outline.line_to(v)
                };
            }
            window.path(outline, Some(2.), rgb(0xffffff));
            if c.from == c.to {
                return;
            }
            let [x, y] = delta(c.from, c.to);
            let ends = [screen(c.from), screen(c.to)];
            crate::dimensions::paint(window, ends, 18., true, Default::default());
            crate::dimensions::paint_label(
                window,
                ends,
                18.,
                format!("{:.3} m", (x as f64).hypot(y as f64) / 1000.),
                true,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_faces_are_not_silently_rounded() {
        let mut p = Project::default();
        p.append_wall(0, Wall::between([0, 1000], [3000, 1000]).unwrap());
        p.set_width(0, 0, 201);
        let mut line = Line::wall(&Wall::between([0, 0], [3000, 0]).unwrap());
        assert!(
            line.change(&p.levels[0], [1500., 1100.], 0., Preference::Face, &[])
                .is_err()
        );
        line.offset = 201;
        let change = line
            .change(&p.levels[0], [1500., 1100.], 0., Preference::Face, &[])
            .unwrap();
        assert_eq!(change.to, [0, 0]);
    }
    #[test]
    fn diagonal_projection_is_exact_or_rejected() {
        let line = Line::wall(&Wall::between([0, 0], [2000, 2000]).unwrap());
        assert_eq!(line.intersect([600, 200], line.normal()), Ok([400, 400]));
        assert!(line.intersect([701, 200], line.normal()).is_err());
        let mut project = Project::default();
        project.append_wall(0, Wall::between([2400, 1600], [4400, 3600]).unwrap());
        let c = line
            .change(
                &project.levels[0],
                [3400., 2600.],
                0.,
                Preference::Centre,
                &[],
            )
            .unwrap();
        assert_eq!(c.floor.walls[0].a, [2000, 2000]);
        assert_eq!(c.floor.walls[0].b, [4000, 4000]);
    }
    #[test]
    fn alignment_rejects_removed_openings_and_column_collisions() {
        let mut project = Project::default();
        project.append_wall(0, Wall::between([0, 0], [6000, 0]).unwrap());
        project.place(0, 0, Opening::Door, 2000);
        let floor = &project.levels[0];
        let line = Line::wall(&Wall::between([2200, -1000], [2200, 1000]).unwrap());
        assert!(
            line.change(floor, [500., 0.], 0., Preference::Centre, &[])
                .is_err()
        );
        let project = Project::load("examples/footings.json".as_ref()).unwrap();
        let mut floor = project.levels[0].clone();
        floor.move_column(4, [0, 0]);
        let line = Line::wall(&Wall::between([0, 0], [1000, 0]).unwrap());
        assert!(
            line.change(&floor, [-2500., -3000.], 0., Preference::Centre, &[])
                .is_err()
        );
        assert_eq!(floor.columns[0].center, [-5000, -3000]);
    }
}
