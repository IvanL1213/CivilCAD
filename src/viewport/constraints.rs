//! Screen-space badges share geometry for painting and picking. They are
//! transient plan aids and never enter the model or drawing exports.
use super::*;
use crate::locks::{Feature, Lock};
use crate::model::Level;

fn separated(a: Bounds, b: Bounds) -> bool {
    a.left() > b.right() + 2.
        || a.right() + 2. < b.left()
        || a.top() > b.bottom() + 2.
        || a.bottom() + 2. < b.top()
}

pub(super) struct Badge {
    pub lock: Lock,
    pub bounds: Bounds,
    anchor: Point,
    outline: [[f32; 2]; 4],
}
fn geometry(l: &Level, lock: Lock) -> Option<([f32; 2], [[f32; 2]; 4])> {
    let id = lock.target;
    let metres = |xy: XY| xy.map(|x| x as f32 / 1000.);
    let middle = |w: &Wall| [0, 1].map(|i| (w.a[i] + w.b[i]) as f32 / 2000.);
    if let Some(w) = l.walls.iter().find(|w| w.id == id) {
        let anchor = match lock.feature {
            Feature::Start => metres(w.a),
            Feature::End => metres(w.b),
            _ => middle(w),
        };
        return Some((anchor, w.footprint(0., w.length())));
    }
    if let Some(c) = l.columns.iter().find(|c| c.id == id) {
        return Some((metres(c.center), c.footprint()));
    }
    if let Some(f) = l.footings.iter().find(|c| c.id == id) {
        return Some((metres(f.center), f.footprint()));
    }
    let span = l.beams.iter().find(|c| c.id == id)?.span(l)?;
    Some((middle(&span.axis), span.footprint()))
}
impl Viewport {
    pub(super) fn level_locks(&self) -> impl Iterator<Item = Lock> + '_ {
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        p.project
            .locks
            .iter()
            .copied()
            .filter(move |&lock| geometry(l, lock).is_some())
    }
    pub(super) fn lock_badges(&self) -> Vec<Badge> {
        let filter = match self.tool {
            Tool::Grid(_, Some(g)) => Some(g),
            Tool::Select if self.ui.show_locks => None,
            _ => return Vec::new(),
        };
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        let area = self.bounds.get();
        let labels = self.dimension_labels();
        let mut result: Vec<Badge> = vec![];
        for &lock in &p.project.locks {
            if filter.is_some_and(|g| g != lock.grid) {
                continue;
            }
            let Some((mut xy, outline)) = geometry(l, lock) else {
                continue;
            };
            xy[lock.grid.axis()] = lock.grid.coordinate as f32 / 1000.;
            let anchor = self.camera.origin(area) + point(xy[0], -xy[1]) * self.camera.scale;
            if !area.contains(&anchor) {
                continue;
            }
            let width = Drawing::label_width(&lock.grid.label(), 12.).ceil() + 27.;
            let dx = width * 0.5 + 10.;
            let lift = if l.beams.iter().any(|b| b.id == lock.target) {
                42.0_f32
            } else {
                23.
            };
            let offsets: [(f32, f32); 4] = if lock.grid.horizontal {
                [(dx, -lift), (-dx, -lift), (dx, lift), (-dx, lift)]
            } else {
                [(-dx, 23.), (dx, 23.), (-dx, -23.), (dx, -23.)]
            };
            let bounds =
                offsets
                    .into_iter()
                    .cycle()
                    .take(20)
                    .enumerate()
                    .find_map(|(i, (x, y))| {
                        let origin = anchor
                            + point(
                                x - width / 2.,
                                y.signum() * (y.abs() + 25. * (i / 4) as f32) - 11.,
                            );
                        let b = Bounds {
                            origin,
                            size: size(width, 22.),
                        };
                        (area.contains(&origin)
                            && b.right() <= area.right()
                            && b.bottom() <= area.bottom()
                            && result.iter().all(|other| separated(other.bounds, b))
                            && labels.iter().all(|label| separated(*label, b)))
                        .then_some(b)
                    });
            if let Some(bounds) = bounds {
                result.push(Badge {
                    lock,
                    bounds,
                    anchor,
                    outline,
                });
            }
        }
        result
    }
    pub(super) fn paint_locks(&self, window: &mut Drawing, badges: &[Badge]) {
        let area = self.bounds.get();
        let screen = |[x, y]: [f32; 2]| self.camera.origin(area) + point(x, -y) * self.camera.scale;
        for b in badges {
            let active = matches!(self.tool, Tool::Grid(..))
                || self.selected_id() == Some(b.lock.target)
                || self.cursor.is_some_and(|p| b.bounds.contains(&p));
            if active {
                let mut path = rune::shape::Path::new().move_to(screen(b.outline[0]).to_array());
                for &v in b.outline[1..].iter().chain(b.outline.first()) {
                    path = path.line_to(screen(v).to_array());
                }
                window.path(path, Some(2.), rgb(0xffffff));
            }
            let leader = rune::shape::Path::new()
                .move_to(b.anchor.to_array())
                .line_to(b.bounds.center().to_array());
            window.path(leader, Some(1.), rgb(0xffffff));
            let ink = paint_badge(window, b.bounds, true, active);
            window.label(
                b.lock.grid.label(),
                b.bounds.origin + point(20., 2.),
                12.,
                ink,
            );
        }
    }
}

pub(super) fn paint_badge(
    window: &mut Drawing,
    b: Bounds,
    locked: bool,
    active: bool,
) -> rune::Color {
    let bg = rgb(if active { 0xffffff } else { 0x232323 });
    let ink = rgb(if active { 0x101010 } else { 0xffffff });
    window.rect(b, rgb(0xffffff));
    window.rect(
        Bounds {
            origin: b.origin + point(1., 1.),
            size: size(b.size.width - 2., 20.),
        },
        bg,
    );
    let at = b.origin;
    for (x, y, w, h) in [
        (6., 10., 10., 7.),
        (if locked { 7. } else { 14. }, 6., 2., 4.),
        (
            if locked { 13. } else { 8. },
            6.,
            2.,
            if locked { 4. } else { 2. },
        ),
        (if locked { 8. } else { 9. }, 5., 6., 2.),
    ] {
        window.rect(
            Bounds {
                origin: at + point(x, y),
                size: size(w, h),
            },
            ink,
        );
    }

    ink
}

impl Viewport {
    fn dimension_label(&self, d: Dimension) -> Option<Bounds> {
        let area = self.bounds.get();
        let walls = self.editor.walls();
        let screen = |[x, y]: XY| {
            self.camera.origin(area) + point(x as f32, -(y as f32)) * (self.camera.scale / 1000.)
        };
        let (ends, text) =
            self.editor.plan.project.levels[self.editor.plan.level].annotation(d, walls)?;
        crate::dimensions::label_bounds(
            ends.map(screen),
            d.offset as f32 * self.camera.scale / 1000.,
            &text,
        )
    }
    pub(super) fn dimension_at(&self, at: Point) -> Option<Dimension> {
        if self.tool != Tool::Select {
            return None;
        }
        let p = &self.editor.plan;
        p.project.levels[p.level]
            .dimensions
            .iter()
            .rev()
            .copied()
            .find(|d| {
                d.lockable(self.editor.walls())
                    && self.dimension_label(*d).is_some_and(|b| b.contains(&at))
            })
    }
    fn dimension_labels(&self) -> Vec<Bounds> {
        self.editor.plan.project.levels[self.editor.plan.level]
            .dimensions
            .iter()
            .filter_map(|&d| self.dimension_label(d))
            .collect()
    }
    pub(super) fn dimension_badges(&self, grids: &[Badge]) -> Vec<(Dimension, Bounds)> {
        if self.tool != Tool::Select {
            return vec![];
        }
        let p = &self.editor.plan;
        let level = &p.project.levels[p.level];
        let area = self.bounds.get();
        let mut badges: Vec<(Dimension, Bounds)> = vec![];
        let labels = std::cell::OnceCell::new();
        for (i, &d) in level.dimensions.iter().enumerate() {
            let selected = self
                .selected_id()
                .is_some_and(|id| d.anchors.iter().any(|a| a.host() == Some(id)));
            if !(selected
                || self.ui.active_dimension() == Some(i)
                || self.ui.show_locks && d.locked_squared.is_some())
                || level.equality(d.id).is_some()
                || !d.lockable(&level.walls)
            {
                continue;
            }
            let Some(label) = self.dimension_label(d) else {
                continue;
            };
            let center = label.center();
            // Prefer the side away from the measured geometry, clear of witness lines.
            let Some([a, b]) = d.points(&level.walls) else {
                continue;
            };
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let side = if d.offset < 0 { -1. } else { 1. };
            let mut across = point(label.size.width * 0.5 + 15., 0.);
            let mut above = point(0., -label.size.height * 0.5 - 15.);
            if dx.abs() >= dy.abs() {
                above *= side * dx.signum() as f32;
            } else {
                across *= -side * dy.signum() as f32;
                std::mem::swap(&mut above, &mut across);
            }
            let labels = labels.get_or_init(|| self.dimension_labels());
            for delta in [above, -above, across, -across] {
                let at = center + delta;
                let bounds = Bounds {
                    origin: at - point(11., 11.),
                    size: size(22., 22.),
                };
                if area.contains(&bounds.origin)
                    && bounds.bottom() <= area.bottom()
                    && bounds.right() <= area.right()
                    && labels.iter().all(|&b| separated(bounds, b))
                    && grids.iter().all(|g| separated(bounds, g.bounds))
                    && badges.iter().all(|(_, b)| separated(bounds, *b))
                {
                    badges.push((d, bounds));
                    break;
                }
            }
        }
        badges
    }
}
