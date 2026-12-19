//! Checks for the editable model. Each result carries a plan location.
use crate::model::{Project, XY};
use crate::rooms::{Assignments, detect};
use std::fmt::Write;

#[derive(Clone, Copy)]
pub enum Target {
    Wall(usize),
    Beam(usize),
    Column(usize),
    Tag,
}

pub struct Issue {
    pub level: usize,
    pub target: Target,
    pub at: [f32; 2],
    pub description: String,
}

// A separating axis exists if either convex polygon has a face outside the other.
// Touching faces are permitted. Project relative to a common origin.
fn clash(a: [[f32; 2]; 4], b: [[f32; 2]; 4]) -> bool {
    for poly in [a, b] {
        for (p, q) in poly.iter().zip(poly.iter().cycle().skip(1)) {
            let x = f64::from(q[1]) - f64::from(p[1]);
            let y = f64::from(p[0]) - f64::from(q[0]);
            let len = x.hypot(y);
            let range = |points: [[f32; 2]; 4]| {
                let projection = points.map(|[u, v]| {
                    ((f64::from(u) - f64::from(a[0][0])) * x
                        + (f64::from(v) - f64::from(a[0][1])) * y)
                        / len
                });
                (
                    projection.into_iter().fold(f64::INFINITY, f64::min),
                    projection.into_iter().fold(f64::NEG_INFINITY, f64::max),
                )
            };
            let (lo, hi) = range(a);
            let (other_lo, other_hi) = range(b);
            if hi.min(other_hi) - lo.max(other_lo) <= 0.00001 {
                return false;
            }
        }
    }
    true
}
fn midpoint(a: XY, b: XY) -> [f32; 2] {
    [0, 1].map(|k| (a[k] + b[k]) as f32 / 2.)
}

impl Project {
    pub fn review(&self) -> Vec<Issue> {
        let mut issues = vec![];
        for (level, l) in self.levels.iter().enumerate() {
            let mut report = |target, at, description| {
                issues.push(Issue {
                    level,
                    target,
                    at,
                    description,
                })
            };
            let spans = l.spans().collect::<Vec<_>>();
            for (i, w) in l.walls.iter().enumerate() {
                for other in &l.walls[..i] {
                    if w.overlaps_parallel(other) {
                        report(
                            Target::Wall(i),
                            midpoint(w.a, w.b),
                            format!("Parallel walls W{} and W{} overlap", w.id, other.id),
                        );
                    }
                }
                for o in &w.inserts {
                    let a = (o.offset - o.width / 2) as f32 / 1000.;
                    let b = (o.offset + o.width / 2) as f32 / 1000.;
                    let opening = w.footprint(a, b);
                    let at = [0, 1].map(|k| (opening[0][k] + opening[2][k]) * 500.);
                    let top = o.sill + o.height;
                    for c in &l.columns {
                        if i32::from(c.height) > o.sill && clash(opening, c.footprint()) {
                            report(
                                Target::Wall(i),
                                at,
                                format!(
                                    "{:?} {} on W{} intersects column C{}",
                                    o.kind, o.id, w.id, c.id
                                ),
                            );
                        }
                    }
                    for (beam, span) in &spans {
                        if i32::from(span.top) > o.sill
                            && i32::from(span.top - span.depth) < top
                            && clash(opening, span.footprint())
                        {
                            report(
                                Target::Wall(i),
                                at,
                                format!(
                                    "{:?} {} on W{} intersects beam B{}",
                                    o.kind, o.id, w.id, beam.id
                                ),
                            );
                        }
                    }
                }
            }
            for (i, (b, s)) in spans.iter().enumerate() {
                if s.cut_length.is_none() {
                    report(
                        Target::Beam(i),
                        midpoint(s.axis.a, s.axis.b),
                        format!("Beam B{} has no clear span between support faces", b.id),
                    );
                }
                for (other, t) in &spans[..i] {
                    if b.supports.iter().any(|id| other.supports.contains(id)) {
                        continue;
                    }
                    if s.top > t.top - t.depth
                        && t.top > s.top - s.depth
                        && clash(s.footprint(), t.footprint())
                    {
                        report(
                            Target::Beam(i),
                            midpoint(s.axis.a, s.axis.b),
                            format!(
                                "Beams B{} and B{} intersect without a shared support",
                                b.id, other.id
                            ),
                        );
                    }
                }
                for (j, c) in l.columns.iter().enumerate() {
                    if !b.supports.contains(&c.id)
                        && c.height > s.top - s.depth
                        && clash(s.footprint(), c.footprint())
                    {
                        report(
                            Target::Column(j),
                            c.center.map(|v| v as f32),
                            format!(
                                "Column C{} intersects beam B{} between supports",
                                c.id, b.id
                            ),
                        );
                    }
                }
            }
            if !l.tags.is_empty() {
                for i in Assignments::new(&detect(&l.walls), &l.tags).unresolved {
                    let tag = &l.tags[i];
                    report(
                        Target::Tag,
                        tag.point.map(|x| x as f32),
                        format!("Room label {} needs reassignment", tag.title()),
                    );
                }
            }
        }
        issues
    }
    pub fn review_csv(&self) -> String {
        let mut csv = String::from("Level,X_m,Y_m,Issue\n");
        for issue in self.review() {
            writeln!(
                csv,
                "{},{:.3},{:.3},\"{}\"",
                issue.level + 1,
                issue.at[0] / 1000.,
                issue.at[1] / 1000.,
                issue.description.replace('"', "\"\"")
            )
            .unwrap();
        }
        csv
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{beams::Beam, columns::Column, model::Wall};
    #[test]
    fn touching_faces_do_not_overlap() {
        let a = Column::default();
        let mut b = Column {
            center: [400, 0],
            ..a
        };
        assert!(!clash(a.footprint(), b.footprint()));
        b.center[0] = 3;
        assert!(clash(a.footprint(), b.footprint()));
        let w = Wall::between([-1000, -1000], [1000, 1000]).unwrap();
        assert!(clash(a.footprint(), w.footprint(0., w.length())));
    }
    #[test]
    fn crossing_beams_are_flagged_but_shared_supports_are_allowed() {
        let mut p = Project::load(std::path::Path::new("examples/frame.json")).unwrap();
        assert!(p.review().is_empty());
        p.levels[0].beams.clear();
        p.place_beam(0, Beam::new(1, 6));
        p.place_beam(0, Beam::new(3, 4));
        assert_eq!(p.review().len(), 1);
        assert!(p.review_csv().contains("without a shared support"));
    }
}
