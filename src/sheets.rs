//! A3 landscape plans. Geometry is in metres, sheet coordinates in millimetres.
mod cad;
pub use cad::plan_dxf;
pub mod axon;
mod navigation;
use navigation::Marker;
mod room_schedule;
pub mod sets;
use crate::{
    model::{Opening, Project, XY},
    rooms,
};
pub use room_schedule::room_schedule;
use std::fmt::Write;

type Pt = [f64; 2];
fn metres(p: XY) -> Pt {
    p.map(|n| n as f64 / 1000.)
}
fn plus(a: Pt, b: Pt, k: f64) -> Pt {
    [a[0] + b[0] * k, a[1] + b[1] * k]
}
fn axes(a: Pt, b: Pt) -> (Pt, Pt) {
    let [dx, dy] = plus(b, a, -1.);
    let l = dx.hypot(dy).max(1e-9);
    ([dx / l, dy / l], [-dy / l, dx / l])
}
const INK: &str = "0.10 0.18 0.24";
const ACCENT: &str = "0.04 0.40 0.43";
const WHITE: &str = "1 1 1";
enum Annotation {
    Room { radius: f64 },
    Dimension { normal: Pt },
}
struct Drawing {
    reference: Option<std::sync::Arc<crate::dxf_import::Reference>>,
    paths: Vec<(Vec<Pt>, f64, &'static str)>,
    dimension_start: usize,
    tags: Vec<(Pt, String, Annotation)>,
}
impl Drawing {
    fn plan(level: usize, project: &Project) -> Self {
        let floor = &project.levels[level];
        let mut d = Self {
            reference: floor.reference.clone(),
            paths: vec![],
            dimension_start: 0,
            tags: vec![],
        };
        for w in &floor.walls {
            let a = metres(w.a);
            let b = metres(w.b);
            let (u, n) = axes(a, b);
            let thickness = w.width as f64 / 1000.;
            d.paths.push((vec![a, b], thickness, INK));
            if let Some(k) = w.wall_type {
                for offset in project.wall_types[k].interfaces() {
                    let d_m = f64::from(offset) / 1000.;
                    d.paths
                        .push((vec![plus(a, n, d_m), plus(b, n, d_m)], 0.003, WHITE));
                }
            }
            for o in &w.inserts {
                let half = o.width as f64 / 2000.;
                let center = plus(a, u, o.offset as f64 / 1000.);
                let left = plus(center, u, -half);
                let right = plus(center, u, half);
                d.paths.push((vec![left, right], thickness + 0.005, WHITE));
                if o.kind == Opening::Door {
                    let hinge = if o.hinge_at_end { right } else { left };
                    let swing = if o.swing_left { 1. } else { -1. };
                    let sign = if o.hinge_at_end { -1. } else { 1. };
                    let mut path = vec![hinge];
                    for i in 0..=48 {
                        let (s, c) = (i as f64 * std::f64::consts::FRAC_PI_2 / 48.).sin_cos();
                        path.push(plus(
                            plus(hinge, n, 2. * half * c * swing),
                            u,
                            2. * half * s * sign,
                        ));
                    }
                    d.paths.push((path, 0., INK));
                } else {
                    for v in [-0.3, 0., 0.3] {
                        d.paths.push((
                            vec![plus(left, n, v * thickness), plus(right, n, v * thickness)],
                            0.,
                            ACCENT,
                        ));
                    }
                }
            }
        }
        for f in &floor.footings {
            let [a, b, c, e] = f.footprint().map(|pt| pt.map(f64::from));
            d.paths.push((vec![a, b, c, e, a], 0., INK));
        }
        for (_, span) in floor.spans() {
            let [a, b, c, e] = span.footprint().map(|pt| pt.map(f64::from));
            d.paths.push((vec![a, b, c, e, a], 0., INK));
        }
        for c in &floor.columns {
            let [a, b, c, d1] = c.footprint().map(|pt| pt.map(f64::from));
            d.paths.push((vec![a, b, c, d1, a, c], 0., INK));
            d.paths.push((vec![b, d1], 0., INK));
        }
        for (s, gap) in project.flights(level) {
            for line in s.lines(gap) {
                d.paths
                    .push((line.map(|p| p.map(|v| v / 1000.)).to_vec(), 0., INK));
            }
        }
        if level > 0 && floor.slab.is_some() {
            let cuts = project.slab_geometry(level).1;
            for (s, gap) in project
                .flights(level - 1)
                .filter(|(s, _)| cuts.contains(&s.id))
            {
                let mut ring = s.footprint(gap).map(|p| p.map(|v| v / 1000.)).to_vec();
                ring.push(ring[0]);
                d.paths.push((ring, 0., INK));
            }
        }
        for roof in &floor.roofs {
            for panel in roof.panels() {
                let mut ring = panel.ring;
                ring.push(ring[0]);
                d.paths.push((ring, 0., INK));
            }
        }
        d.dimension_start = d.paths.len();
        for dim in &floor.dimensions {
            let Some(ends) = dim.points(&floor.walls) else {
                continue;
            };
            let [a, b] = ends.map(metres);
            let (u, n) = axes(a, b);
            let aa = plus(a, n, dim.offset as f64 / 1000.);
            let bb = plus(b, n, dim.offset as f64 / 1000.);
            d.paths.push((vec![aa, bb], 0., ACCENT));
            let tick = plus(u, n, 1.);
            for ((base, p), style) in [(a, aa), (b, bb)].into_iter().zip(floor.witnesses(*dim)) {
                use crate::dimensions::Witness;
                let ends = match style {
                    Witness::Line => [base, p],
                    Witness::Tick => [plus(p, n, -0.12), plus(p, n, 0.12)],
                    Witness::Hidden => continue,
                };
                if ends[0] != ends[1] {
                    d.paths.push((ends.to_vec(), 0., ACCENT));
                }

                d.paths
                    .push((vec![plus(p, tick, -0.09), plus(p, tick, 0.09)], 0., ACCENT));
            }
            if let Some((ends, text)) = floor.annotation(*dim, &floor.walls) {
                let [start, end] = ends.map(metres);
                let center = plus(start, end, 1.).map(|v| v * 0.5);
                d.tags.push((
                    plus(center, n, dim.offset as f64 / 1000.),
                    text,
                    Annotation::Dimension { normal: n },
                ));
            }
        }
        let spaces = rooms::detect(&floor.walls);
        let labels = rooms::Assignments::new(&spaces, &floor.tags);
        for (i, room) in spaces.iter().enumerate() {
            let (center, radius) = room.label;
            d.tags.push((
                center.map(|v| v / 1000.),
                format!("{}   /   {:.2} m2", labels.title(&floor.tags, i), room.area),
                Annotation::Room {
                    radius: radius / 1000.,
                },
            ));
        }
        d
    }
    fn bounds(&self, axes: &[crate::grids::Grid]) -> Option<(Pt, Pt)> {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        if self.paths.is_empty() && axes.is_empty() && self.reference.is_none() {
            return None;
        }
        for (path, width, _) in &self.paths {
            for p in path {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k] - width / 2.);
                    hi[k] = hi[k].max(p[k] + width / 2.);
                }
            }
        }
        for layer in self.reference.iter().flat_map(|r| r.layers.values()) {
            for p in layer.lines.iter().flatten().copied().map(metres) {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            for label in &layer.labels {
                let center = metres(label.center);
                let h = f64::from(label.height) / 1000.;
                let half = [h * 0.35 * label.text.chars().count() as f64, h / 2.];
                for k in 0..2 {
                    lo[k] = lo[k].min(center[k] - half[k]);
                    hi[k] = hi[k].max(center[k] + half[k]);
                }
            }
        }
        for axis in axes {
            let k = axis.axis();
            let v = f64::from(axis.coordinate) / 1000.;
            lo[k] = lo[k].min(v);
            hi[k] = hi[k].max(v);
        }
        for k in 0..2 {
            if !lo[k].is_finite() {
                lo[k] = -5.;
                hi[k] = 5.;
            }
        }
        Some((lo, hi))
    }
    fn frame(&self, axes: &[crate::grids::Grid]) -> (Pt, u32) {
        let Some((lo, hi)) = self.bounds(axes) else {
            return ([0., 0.], 100);
        };
        let center = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
        let need = ((hi[0] - lo[0]) / 350.).max((hi[1] - lo[1]) / 210.) * 1000.;
        let scale = standard_scale(need);
        (center, scale)
    }
}

pub fn plan_bounds(project: &Project, level: usize, reference: Option<usize>) -> Option<(Pt, Pt)> {
    let mut drawing = Drawing::plan(level, project);
    if let Some(i) = reference {
        drawing.paths.extend(Drawing::plan(i, project).paths);
    }
    drawing.bounds(&project.grids)
}

// The only text supplied to the PDF writer is generated ASCII.
fn text(out: &mut String, x: f64, y: f64, size: f64, bold: bool, color: &str, s: &str) {
    let font = if bold { "B" } else { "R" };
    let escaped = s
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    writeln!(
        out,
        "{color} rg BT /{font} {size} Tf {x:.3} {y:.3} Td ({escaped}) Tj ET"
    )
    .unwrap();
}
fn standard_scale(need: f64) -> u32 {
    [
        20, 25, 50, 75, 100, 150, 200, 250, 500, 1000, 2000, 5000, 10000, 20000, 50000, 100000,
        200000, 500000,
    ]
    .into_iter()
    .find(|&s| s as f64 >= need)
    .unwrap_or(500000)
}
fn page(
    project: &Project,
    index: usize,
    position: usize,
    count: usize,
    markers: &mut Vec<Marker>,
) -> String {
    let floor = &project.levels[index];
    let drawing = Drawing::plan(index, project);
    let (center, scale) = drawing.frame(&project.grids);
    let unit = 1000. / scale as f64;
    let place = |[x, y]: Pt| [210. + (x - center[0]) * unit, 164. + (y - center[1]) * unit];
    let mut out = sheet_frame();
    for g in &project.grids {
        let [x, y] = place([f64::from(g.coordinate) / 1000.; 2]);
        let (x1, y1, x2, y2) = if g.horizontal {
            (23., y, 397., y)
        } else {
            (x, 52., x, 276.)
        };
        writeln!(
            out,
            "q 0.29 0.41 0.56 RG 0.15 w [4 1 0.7 1] 0 d {x1:.3} {y1:.3} m {x2:.3} {y2:.3} l S Q"
        )
        .unwrap();
        let label = g.label();
        let w = (label.len() as f64 * 2.2 + 2.).max(7.);
        let (tx, ty) = if g.horizontal { (399., y) } else { (x, 52.) };
        writeln!(
            out,
            "q 1 1 1 rg {ACCENT} RG 0.25 w {:.3} {:.3} {w:.2} 6 re B Q",
            tx - w / 2.,
            ty - 3.
        )
        .unwrap();
        text(
            &mut out,
            tx - label.len() as f64 * 0.93,
            ty - 1.1,
            3.2,
            true,
            ACCENT,
            &label,
        );
    }
    for layer in floor.reference.iter().flat_map(|r| r.layers.values()) {
        const TRACE: &str = "0.35 0.43 0.48";
        writeln!(out, "{TRACE} RG 0.16 w").unwrap();
        for &[a, b] in &layer.lines {
            let [x, y] = place(metres(a));
            let [u, v] = place(metres(b));
            writeln!(out, "{x:.4} {y:.4} m {u:.4} {v:.4} l S").unwrap();
        }
        for label in &layer.labels {
            let [x, y] = place(metres(label.center));
            let h = f64::from(label.height) / f64::from(scale);
            let value = label.text.replace(|c: char| !c.is_ascii(), "?");
            text(
                &mut out,
                x - h * 0.3 * value.len() as f64,
                y - h / 2.,
                h,
                false,
                TRACE,
                &value,
            );
        }
    }
    for (path, width, color) in &drawing.paths {
        writeln!(
            out,
            "{color} RG {:.4} w",
            if *width == 0. { 0.22 } else { width * unit }
        )
        .unwrap();
        for (i, p) in path.iter().enumerate() {
            let [x, y] = place(*p);
            writeln!(out, "{x:.4} {y:.4} {}", if i == 0 { "m" } else { "l" }).unwrap();
        }
        out.push_str("S\n");
    }
    // Keep references in the sheet margin without changing the plan scale.
    for (i, section) in project.sections.iter().enumerate() {
        let cut = section.cut;
        let [x, y] = place([cut.coordinate as f64 / 1000.; 2]);
        let label = format!("S{} {} / A-{}", section.id, &cut.side.name()[..1], 301 + i);
        let (x1, y1, x2, y2, tx, ty) = if cut.side.horizontal() {
            if !(55. ..=277.).contains(&y) {
                continue;
            }
            (
                16.,
                y,
                404.,
                y,
                if cut.side == crate::elevation::Direction::North {
                    16.
                } else {
                    375.
                },
                y + 1.,
            )
        } else {
            if !(31. ..=389.).contains(&x) {
                continue;
            }
            (
                x,
                49.,
                x,
                282.,
                x - 10.,
                if cut.side == crate::elevation::Direction::East {
                    283.
                } else {
                    45.
                },
            )
        };
        writeln!(
            out,
            "q {ACCENT} RG 0.16 w [3 2] 0 d {x1:.3} {y1:.3} m {x2:.3} {y2:.3} l S Q"
        )
        .unwrap();
        text(&mut out, tx, ty, 2.5, true, ACCENT, &label);
        markers.push(Marker::label(
            sets::Page::Section(section.id),
            tx,
            ty,
            2.5,
            &label,
        ));
    }
    for (p, label, annotation) in &drawing.tags {
        let [x, y] = place(*p);
        let width = label.len() as f64 * 1.65;
        if let Annotation::Room { radius } = annotation
            && *radius > 0.
            && radius * unit < width * 0.6
        {
            continue;
        }
        writeln!(
            out,
            "1 1 1 rg {:.3} {:.3} {:.3} 5.4 re f",
            x - width / 2. - 1.,
            y - 2.7,
            width + 2.
        )
        .unwrap();
        text(&mut out, x - width / 2., y - 1., 3., true, ACCENT, label);
    }
    if drawing.paths.is_empty() && project.grids.is_empty() && floor.reference.is_none() {
        text(&mut out, 195., 164., 4., false, INK, "Empty level");
    }
    out.push_str(
        "0.25 w 0.1 0.18 0.24 RG 117 10 m 117 41 l 243 10 m 243 41 l 333 10 m 333 41 l S\n",
    );
    text(
        &mut out,
        16.,
        32.,
        3.,
        true,
        ACCENT,
        "CIVILCAD    /    FLOOR PLAN",
    );
    text(
        &mut out,
        16.,
        18.,
        (95. / floor.title(index).len() as f64).min(8.),
        true,
        INK,
        &floor.title(index),
    );
    text(&mut out, 124., 32., 3., true, ACCENT, "PLAN DATUM");
    text(
        &mut out,
        124.,
        23.,
        4.,
        true,
        INK,
        &format!("Elevation {}", floor.label()),
    );
    text(
        &mut out,
        124.,
        15.,
        3.,
        false,
        INK,
        if floor.equalities.iter().any(|g| g.formula.is_some()) {
            "Metres unless noted. Room areas to wall centrelines."
        } else {
            "Dimensions in metres. Room areas to wall centrelines."
        },
    );
    finish(out, scale, position, count, 101 + index)
}

fn sheet_frame() -> String {
    format!(
        "q 2.83464567 0 0 2.83464567 0 0 cm\n{INK} RG 0.3 w 10 10 400 277 re S 10 41 m 410 41 l S\n"
    )
}
fn finish(mut out: String, scale: u32, index: usize, count: usize, number: usize) -> String {
    text(
        &mut out,
        250.,
        32.,
        3.,
        true,
        ACCENT,
        &format!("SCALE   1:{scale}   /   A3"),
    );
    let bar = scale as f64 / 20.;
    writeln!(out, "{INK} rg 250 22 25 2 re f 275 22 25 2 re S").unwrap();
    text(&mut out, 250., 16., 3., false, INK, "0");
    text(&mut out, 300., 16., 3., false, INK, &format!("{bar} m"));
    text(
        &mut out,
        340.,
        32.,
        3.,
        true,
        ACCENT,
        &format!("SHEET {} OF {count}", index + 1),
    );
    text(
        &mut out,
        340.,
        17.,
        8.,
        true,
        INK,
        &format!("A-{number:03}"),
    );
    out.push_str("Q\n");
    out
}

pub fn pdf(project: &Project) -> Vec<u8> {
    let count = project.levels.len();
    let titles = (0..count)
        .map(|i| sets::Page::Plan(i).label(project))
        .collect::<Vec<_>>();
    titled_document(&titles, |i| page(project, i, i, count, &mut vec![]))
}

use crate::elevation::{DIRECTIONS, Elevation, Material, Section};

pub fn section(project: &Project, cut: Section) -> Vec<u8> {
    vertical_pages(
        &[Elevation::section(project, cut)],
        &[(project.section_id(cut), cut)],
        301 + project
            .sections
            .iter()
            .position(|s| s.cut == cut)
            .unwrap_or(0),
    )
}

pub fn sections(project: &Project) -> Vec<u8> {
    let cuts: Vec<_> = project
        .sections
        .iter()
        .map(|s| (Some(s.id), s.cut))
        .collect();
    let views: Vec<_> = cuts
        .iter()
        .map(|(_, cut)| Elevation::section(project, *cut))
        .collect();
    vertical_pages(&views, &cuts, 301)
}

pub fn elevations(project: &Project) -> Vec<u8> {
    let views = DIRECTIONS.map(|direction| Elevation::new(project, direction));
    vertical_pages(&views, &[], 201)
}
fn vertical_pages(views: &[Elevation], cuts: &[(Option<u64>, Section)], first: usize) -> Vec<u8> {
    // Match all views to the largest projected envelope for comparison.
    let scale = vertical_scale(views.iter());
    let titles = (0..views.len())
        .map(|i| {
            let name = match cuts.get(i) {
                Some((Some(id), _)) => format!("Section S{id}"),
                Some((None, _)) => "Section A".into(),
                None => format!("{} elevation", DIRECTIONS[i].name()),
            };
            format!("A-{}   {name}", first + i)
        })
        .collect::<Vec<_>>();
    titled_document(&titles, |i| {
        vertical_page(
            &views[i],
            cuts.get(i).copied(),
            scale,
            i,
            views.len(),
            first + i,
            &mut vec![],
        )
    })
}
fn vertical_scale<'a>(views: impl Iterator<Item = &'a Elevation>) -> u32 {
    standard_scale(
        views
            .map(|v| {
                ((v.max[0] - v.min[0]) as f64 / 312.).max((v.max[1] - v.min[1]) as f64 / 205.)
                    * 1000.
            })
            .fold(0., f64::max),
    )
}
fn vertical_page(
    view: &Elevation,
    section: Option<(Option<u64>, Section)>,
    scale: u32,
    position: usize,
    count: usize,
    number: usize,
    markers: &mut Vec<Marker>,
) -> String {
    let unit = 1000. / scale as f64;
    let cut = section.map(|(_, cut)| cut);
    let title = match section {
        Some((Some(id), _)) => format!("Section S{id}"),
        Some((None, _)) => "Section A".into(),
        None => DIRECTIONS[number - 201].name().into(),
    };
    let mut out = sheet_frame();
    let x = |v: f32| 194. + (v as f64 - (view.min[0] + view.max[0]) as f64 / 2.) * unit;
    let y = |v: f32| 164. + (v as f64 - (view.min[1] + view.max[1]) as f64 / 2.) * unit;
    for p in &view.panels {
        let color = match p.material {
            Material::Wall => "0.87 0.9 0.92",
            Material::Return => "0.65 0.71 0.76",
            Material::Door => "0.30 0.41 0.47",
            Material::Window => "0.55 0.83 0.88",
            Material::Slab => "0.48 0.57 0.61",
            Material::Cut => "0.11 0.17 0.21",
            Material::Finish(depth) => {
                if depth % 2 == 1 {
                    "0.24 0.48 0.51"
                } else {
                    "0.13 0.31 0.34"
                }
            }
        };
        let (l, b, w, h) = (
            x(p.left),
            y(p.bottom),
            x(p.right) - x(p.left),
            y(p.top) - y(p.bottom),
        );
        writeln!(
            out,
            "{color} rg {INK} RG 0.18 w {l:.4} {b:.4} {w:.4} {h:.4} re f"
        )
        .unwrap();
    }
    for p in &view.panels {
        for [[a, b], [c, d]] in p.frame_lines() {
            writeln!(out, "{:.4} {:.4} m {:.4} {:.4} l S", x(a), y(b), x(c), y(d)).unwrap();
        }
    }
    for rail in &view.rails {
        writeln!(out, "{INK} rg").unwrap();
        for (i, &[a, b]) in rail.iter().enumerate() {
            writeln!(
                out,
                "{:.4} {:.4} {}",
                x(a),
                y(b),
                if i == 0 { "m" } else { "l" }
            )
            .unwrap();
        }
        out.push_str("h f\n");
    }
    for face in &view.roofs {
        let color = if face.cut {
            INK
        } else if face.wall_level.is_some() {
            "0.87 0.9 0.92"
        } else if face.edge {
            "0.52 0.55 0.58"
        } else {
            "0.76 0.78 0.80"
        };
        writeln!(out, "{color} rg {INK} RG 0.18 w").unwrap();
        for (i, &[a, b]) in face.points.iter().enumerate() {
            writeln!(
                out,
                "{:.4} {:.4} {}",
                x(a),
                y(b),
                if i == 0 { "m" } else { "l" }
            )
            .unwrap();
        }
        out.push_str(if face.wall_level.is_some() {
            "h f\n"
        } else {
            "h B\n"
        });
    }
    let mut prior = f64::NEG_INFINITY;
    for (n, &z) in view.levels.iter().enumerate() {
        let height = y(z);
        writeln!(
            out,
            "{ACCENT} RG 0.18 w {:.3} {height:.3} m {:.3} {height:.3} l S",
            x(view.min[0]) - 4.,
            x(view.max[0]) + 4.
        )
        .unwrap();
        if height - prior >= 4. {
            let label = format!("{}   {z:+.2} m", view.names[n]);
            let size = (52. / (view.names[n].len() + 10) as f64).min(3.);
            let left = x(view.max[0]) + 6.;
            text(&mut out, left, height - 1., size, true, ACCENT, &label);
            markers.push(Marker::label(
                sets::Page::Plan(n),
                left,
                height - 1.,
                size,
                &label,
            ));
            prior = height;
        }
    }
    if view.panels.is_empty() && view.roofs.is_empty() && view.rails.is_empty() {
        text(&mut out, 170., 184., 4., false, INK, "No building geometry");
    }
    out.push_str(
        "0.25 w 0.1 0.18 0.24 RG 117 10 m 117 41 l 243 10 m 243 41 l 333 10 m 333 41 l S\n",
    );
    text(
        &mut out,
        16.,
        32.,
        3.,
        true,
        ACCENT,
        if cut.is_some() {
            "CIVILCAD    /    SECTION"
        } else {
            "CIVILCAD    /    ELEVATION"
        },
    );
    text(&mut out, 16., 18., 8., true, INK, &title);
    text(
        &mut out,
        124.,
        32.,
        3.,
        true,
        ACCENT,
        &cut.map_or_else(|| "BUILDING EXTERIOR".into(), Section::label),
    );
    text(
        &mut out,
        124.,
        23.,
        4.,
        true,
        INK,
        &format!(
            "{} level{}",
            view.levels.len(),
            if view.levels.len() == 1 { "" } else { "s" }
        ),
    );
    text(
        &mut out,
        124.,
        15.,
        3.,
        false,
        INK,
        if cut.is_some() {
            "Dark cuts show cores and slabs. Teal bands show wall layers. Heights in metres."
        } else {
            "Level heights in metres. Doors and windows shown symbolically."
        },
    );
    finish(out, scale, position, count, number)
}

/// Emit vector pages and a byte-accurate PDF cross-reference table.
fn document(count: usize, render: impl Fn(usize) -> String) -> Vec<u8> {
    navigable(count, &[], |i| (render(i), vec![]))
}
fn titled_document(titles: &[String], render: impl Fn(usize) -> String) -> Vec<u8> {
    navigable(titles.len(), titles, |i| (render(i), vec![]))
}
fn navigable(
    count: usize,
    titles: &[String],
    render: impl Fn(usize) -> (String, Vec<String>),
) -> Vec<u8> {
    let kids = (0..count)
        .map(|i| format!("{} 0 R", navigation::page_id(i)))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .into(),
    ];
    let mut annotations = vec![];
    for i in 0..count {
        let (stream, links) = render(i);
        let mut refs = String::new();
        if !links.is_empty() {
            refs.push_str(" /Annots [");
            for link in links {
                write!(
                    refs,
                    "{} 0 R ",
                    navigation::page_id(count) + annotations.len()
                )
                .unwrap();
                annotations.push(link);
            }
            refs.push(']');
        }
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1190.55118 841.88976] /Resources << /ExtGState << /XR << /Type /ExtGState /ca 0.24 /CA 0.65 >> >> /Font << /R 3 0 R /B 4 0 R >> >> /Contents {} 0 R{refs} >>",navigation::page_id(i)+1));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    objects.extend(annotations);
    navigation::bookmarks(&mut objects, titles);
    let mut doc = "%PDF-1.7\n".to_string();
    let mut offsets = vec![];
    for (i, obj) in objects.into_iter().enumerate() {
        offsets.push(doc.len());
        writeln!(doc, "{} 0 obj\n{obj}\nendobj", i + 1).unwrap();
    }
    let start = doc.len();
    let n = offsets.len() + 1;
    writeln!(doc, "xref\n0 {n}\n0000000000 65535 f ").unwrap();
    for pos in offsets {
        writeln!(doc, "{pos:010} 00000 n ").unwrap();
    }
    writeln!(
        doc,
        "trailer\n<< /Root 1 0 R /Size {n} >>\nstartxref\n{start}\n%%EOF"
    )
    .unwrap();
    doc.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Plan;

    #[test]
    fn plan_references_follow_saved_section_order() {
        let mut p = Project::load(std::path::Path::new("examples/sections.json")).unwrap();
        let doc = String::from_utf8(pdf(&p)).unwrap();
        for marker in ["S19 N / A-301", "S20 E / A-302"] {
            assert_eq!(doc.matches(marker).count(), 2);
        }
        let single = String::from_utf8(section(&p, p.sections[1].cut)).unwrap();
        assert!(single.contains("(A-302)") && single.contains("(SHEET 1 OF 1)"));
        p.sections.remove(0);
        let doc = String::from_utf8(pdf(&p)).unwrap();
        assert!(!doc.contains("S19 N"));
        assert_eq!(doc.matches("S20 E / A-301").count(), 2);
    }

    #[test]
    fn section_set_preserves_view_references_and_common_scale() {
        use crate::elevation::Direction;
        let mut p = Project::load(std::path::Path::new("examples/storeys.json")).unwrap();
        p.save_section(Section::at(Direction::North, [0, 1400]));
        p.save_section(Section::at(Direction::East, [-1300, 0]));
        let doc = String::from_utf8(sections(&p)).unwrap();
        assert!(doc.contains("/Count 2 /Kids [5 0 R 7 0 R]"));
        assert_eq!(doc.matches("SCALE   1:50").count(), 2);
        let mut remaining = doc.as_str();
        for marker in ["Section S17", "A-301", "Section S18", "A-302"] {
            remaining = remaining.split_once(marker).unwrap().1;
        }
    }

    #[test]
    fn section_sheet_identifies_plane_and_uses_cut_fill() {
        let project = Project::load(std::path::Path::new("examples/storeys.json")).unwrap();
        let doc = String::from_utf8(section(
            &project,
            Section::at(crate::elevation::Direction::West, [-1300, 0]),
        ))
        .unwrap();
        for token in [
            "/Count 1 /Kids [5 0 R]",
            "(A-301)",
            "(From West at X = -1.300 m)",
            "0.11 0.17 0.21 rg",
        ] {
            assert!(doc.contains(token), "{token}");
        }
    }

    #[test]
    fn elevations_share_one_scale_and_have_distinct_drawing_numbers() {
        let project = Project::load(std::path::Path::new("examples/storeys.json")).unwrap();
        let doc = String::from_utf8(elevations(&project)).unwrap();
        assert!(doc.contains("/Count 4 /Kids [5 0 R 7 0 R 9 0 R 11 0 R]"));
        for (i, direction) in crate::elevation::DIRECTIONS.iter().enumerate() {
            assert!(doc.contains(&format!("({})", direction.name())));
            assert!(doc.contains(&format!("(A-{})", 201 + i)));
        }
        for text in [
            "(SCALE   1:50   /   A3)",
            "(L1   -0.30 m)",
            "(L2   +3.30 m)",
        ] {
            assert_eq!(doc.matches(text).count(), 4);
        }
    }

    #[test]
    fn multiple_levels_have_distinct_sheets_and_valid_object_offsets() {
        let mut plan = Plan {
            project: Project::load(std::path::Path::new("examples/dimensions.json")).unwrap(),
            ..Plan::default()
        };
        plan.add_level(true);
        let pdf = String::from_utf8(pdf(&plan.project)).unwrap();
        assert!(pdf.contains("/Count 2 /Kids [5 0 R 7 0 R]"));
        assert!(pdf.contains("A-101") && pdf.contains("A-102"));
        assert!(pdf.contains("Elevation +3.00 m"));
        assert_eq!(pdf.matches("(15.000 m)").count(), 2);
        let start = pdf
            .split("startxref\n")
            .nth(1)
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let mut xref = pdf[start..].lines();
        assert_eq!(xref.next(), Some("xref"));
        assert_eq!(xref.next(), Some("0 12"));
        for (i, row) in xref.skip(1).take(11).enumerate() {
            let pos = row[..10].parse::<usize>().unwrap();
            assert!(pdf[pos..].starts_with(&format!("{} 0 obj", i + 1)));
        }
    }
    #[test]
    fn annotations_fit_the_scaled_drawing_frame() {
        let p = Project::load(std::path::Path::new("examples/dimensions.json")).unwrap();
        let drawing = Drawing::plan(0, &p);
        let (center, scale) = drawing.frame(&[]);
        assert_eq!(scale, 75);
        for (path, width, _) in drawing.paths {
            for point in path {
                for k in 0..2 {
                    assert!(
                        ((point[k] - center[k]).abs() + width / 2.) * 1000. / (scale as f64)
                            <= [175., 105.][k]
                    );
                }
            }
        }
    }
    #[test]
    fn empty_plan_still_has_a_title_block() {
        let doc = String::from_utf8(pdf(&Project::default())).unwrap();
        assert!(doc.contains("Empty level") && doc.contains("SHEET 1 OF 1"));
        assert!(!doc.contains("NaN"));
    }

    #[test]
    fn saved_sections_include_layers_but_exteriors_do_not() {
        let p = Project::load(std::path::Path::new("examples/compound-sections.json")).unwrap();
        let saved = String::from_utf8(sections(&p)).unwrap();
        let exterior = String::from_utf8(elevations(&p)).unwrap();
        assert_eq!(saved.matches("0.24 0.48 0.51 rg").count(), 8);
        assert!(!exterior.contains("0.24 0.48 0.51 rg"));
    }
}
