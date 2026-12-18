//! Reference-first plan alignment. Only exact intersections on the model lattice are accepted.
use super::*;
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
    // Use half millimetres to represent odd thicknesses and asymmetric cores.
    fn offset(self, w: &Wall, types: &[WallType], pos: [f32; 2]) -> i32 {
        if self == Self::Centre {
            return 0;
        }
        let mut left = i32::from(w.width);
        let mut right = -left;
        if matches!(self, Self::CoreFace | Self::CoreCentre)
            && let Some(i) = w.wall_type
        {
            for layer in &types[i].layers {
                let thickness = 2 * i32::from(layer.width);
                if layer.left {
                    left -= thickness;
                } else {
                    right += thickness;
                }
            }
        }
        let middle = (left + right) / 2;
        if self == Self::CoreCentre {
            return middle;
        }
        let [x, y] = w.unit();
        let side = (pos[1] - w.a[1] as f32) * x - (pos[0] - w.a[0] as f32) * y;
        if side * 200. >= middle as f32 {
            left
        } else {
            right
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Line {
    origin: XY,
    direction: Vector,
    beam: Option<u64>,
    wall: Option<u64>,
    offset: i32,
}
impl Line {
    fn wall(w: &Wall) -> Self {
        Self {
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
        let mut num = i128::from(cross(delta(start, self.origin), self.direction)) * 200;
        if self.offset != 0 {
            let [x, y] = self.direction;
            let squared = x * x + y * y;
            let length = squared.isqrt();
            if length * length != squared {
                return Err("Face is off the 100 mm grid");
            }
            num -= i128::from(length) * i128::from(self.offset);
        }
        let den = i128::from(den) * 200;
        let step = d.map(|v| i128::from(v) * num);
        if step.iter().any(|s| s % den != 0) {
            return Err("Intersection is off the 100 mm grid");
        }
        let p = [0, 1].map(|i| i128::from(start[i]) + step[i] / den);
        if p.iter().any(|v| v.abs() > 100000) {
            return Err("Outside model limits");
        }
        let p = p.map(|v| v as i32);
        if p == start {
            return Err("Already aligned");
        }
        Ok(p)
    }
}

struct Change {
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
            .filter(|(_, w)| w.distance(pos) <= w.width as f32 / 200. + pad)
            .min_by(|(_, a), (_, b)| a.distance(pos).total_cmp(&b.distance(pos)))
        {
            if self.wall == Some(w.id) {
                return Err("Pick a different wall from the reference");
            }
            let d = delta(w.a, w.b);
            let (from, to, new, action) = if cross(d, self.direction) == 0 {
                let offset = preference.offset(w, types, pos);
                let reversed = d[0] * self.direction[0] + d[1] * self.direction[1] < 0;
                let centre = Self {
                    offset: self.offset - if reversed { -offset } else { offset },
                    ..self
                };
                let to = centre.intersect(w.a, self.normal())?;
                (w.a, to, w.relocated(to), "Move wall")
            } else {
                let at = self.intersect(w.a, d)?;
                if at == w.b {
                    return Err("Already aligned");
                }
                let dot = |a: Vector| a[0] * d[0] + a[1] * d[1];
                let station = dot(delta(w.a, at));
                let start = station < 0 || (station < dot(d) && w.station(pos) < w.length() * 5.);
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
        let pad = 60. / self.camera.scale;
        let wall = l
            .walls
            .iter()
            .filter(|w| w.distance(pos) <= w.width as f32 / 200. + pad)
            .min_by(|a, b| a.distance(pos).total_cmp(&b.distance(pos)))
            .map(|w| Line {
                offset: self
                    .ui
                    .align_preference
                    .offset(w, &p.project.wall_types, pos),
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
        line.change(
            &p.project.levels[p.level],
            self.world(at),
            40. / self.camera.scale,
            self.ui.align_preference,
            &p.project.wall_types,
        )
    }
    pub(super) fn align_click(&mut self, at: Point, reference: Option<Line>) {
        if let Some(line) = reference {
            match self.align_change(at, line) {
                Ok(change) => {
                    self.editor
                        .edit(|p| p.project.levels[p.level] = change.floor);
                    self.message = "Aligned · Pick another target or finish".into();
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
                    let distance = (x as f64).hypot(y as f64) * 100.;
                    let hint = format!("{} · {distance:.1} mm · Click to apply", c.description);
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
        let screen =
            |p: XY| camera.origin(area) + point(p[0] as f32, -(p[1] as f32)) * (camera.scale / 10.);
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
            let [x, y] = delta(c.from, c.to);
            crate::dimensions::paint(
                window,
                [screen(c.from), screen(c.to)],
                18.,
                (x as f64).hypot(y as f64) / 10.,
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
        p.append_wall(0, Wall::between([0, 10], [30, 10]).unwrap());
        p.set_width(0, 0, 201);
        let mut line = Line::wall(&Wall::between([0, 0], [30, 0]).unwrap());
        assert!(
            line.change(&p.levels[0], [15., 11.], 0., Preference::Face, &[])
                .is_err()
        );
        line.offset = 201;
        let change = line
            .change(&p.levels[0], [15., 11.], 0., Preference::Face, &[])
            .unwrap();
        assert_eq!(change.to, [0, 0]);
    }
    #[test]
    fn diagonal_projection_is_exact_or_rejected() {
        let line = Line::wall(&Wall::between([0, 0], [20, 20]).unwrap());
        assert_eq!(line.intersect([6, 2], line.normal()), Ok([4, 4]));
        assert!(line.intersect([7, 2], line.normal()).is_err());
        let mut project = Project::default();
        project.append_wall(0, Wall::between([24, 16], [44, 36]).unwrap());
        let c = line
            .change(&project.levels[0], [34., 26.], 0., Preference::Centre, &[])
            .unwrap();
        assert_eq!(c.floor.walls[0].a, [20, 20]);
        assert_eq!(c.floor.walls[0].b, [40, 40]);
    }
    #[test]
    fn alignment_rejects_removed_openings_and_column_collisions() {
        let mut project = Project::default();
        project.append_wall(0, Wall::between([0, 0], [60, 0]).unwrap());
        project.place(0, 0, Opening::Door, 2000);
        let floor = &project.levels[0];
        let line = Line::wall(&Wall::between([22, -10], [22, 10]).unwrap());
        assert!(
            line.change(floor, [5., 0.], 0., Preference::Centre, &[])
                .is_err()
        );
        let project = Project::load("examples/footings.json".as_ref()).unwrap();
        let mut floor = project.levels[0].clone();
        floor.move_column(4, [0, 0]);
        let line = Line::wall(&Wall::between([0, 0], [10, 0]).unwrap());
        assert!(
            line.change(&floor, [-25., -30.], 0., Preference::Centre, &[])
                .is_err()
        );
        assert_eq!(floor.columns[0].center, [-50, -30]);
    }
}
