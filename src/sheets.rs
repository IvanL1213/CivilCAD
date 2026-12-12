//! A3 landscape plans. Geometry is in metres, sheet coordinates in millimetres.
use crate::{
    model::{Level, Opening, Project, XY},
    rooms,
};
use std::fmt::Write;

type Pt = [f64; 2];
fn metres(p: XY) -> Pt {
    p.map(|n| n as f64 / 10.)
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
struct Drawing {
    paths: Vec<(Vec<Pt>, f64, &'static str)>,
    tags: Vec<(Pt, String, f64)>,
}
impl Drawing {
    fn plan(floor: &Level) -> Self {
        let mut d = Self {
            paths: vec![],
            tags: vec![],
        };
        for w in &floor.walls {
            let a = metres(w.a);
            let b = metres(w.b);
            let (u, n) = axes(a, b);
            let thickness = w.width as f64 / 1000.;
            d.paths.push((vec![a, b], thickness, INK));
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
        for dim in &floor.dimensions {
            let Some(ends) = dim.points(&floor.walls) else {
                continue;
            };
            let [a, b] = ends.map(metres);
            let (u, n) = axes(a, b);
            let aa = plus(a, n, dim.offset as f64 / 10.);
            let bb = plus(b, n, dim.offset as f64 / 10.);
            d.paths.push((vec![a, aa, bb, b], 0., ACCENT));
            let tick = plus(u, n, 1.);
            for p in [aa, bb] {
                d.paths
                    .push((vec![plus(p, tick, -0.09), plus(p, tick, 0.09)], 0., ACCENT));
            }
            d.tags.push((
                plus(aa, bb, 1.).map(|v| v * 0.5),
                format!("{:.3} m", dim.length(&floor.walls).unwrap()),
                0.,
            ));
        }
        for (i, room) in rooms::detect(&floor.walls).iter().enumerate() {
            let (center, radius) = room.label;
            d.tags.push((
                center.map(|v| v / 10.),
                format!("Room {}   /   {:.2} m2", i + 1, room.area),
                radius / 10.,
            ));
        }
        d
    }
    fn frame(&self) -> (Pt, u32) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        if self.paths.is_empty() {
            return ([0., 0.], 100);
        }
        for (path, width, _) in &self.paths {
            for p in path {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k] - width / 2.);
                    hi[k] = hi[k].max(p[k] + width / 2.);
                }
            }
        }
        let center = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
        let need = ((hi[0] - lo[0]) / 350.).max((hi[1] - lo[1]) / 210.) * 1000.;
        let scale = [
            20, 25, 50, 75, 100, 150, 200, 250, 500, 1000, 2000, 5000, 10000, 20000, 50000, 100000,
            200000, 500000,
        ]
        .into_iter()
        .find(|&s| s as f64 >= need)
        .unwrap_or(500000);
        (center, scale)
    }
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
fn page(floor: &Level, index: usize, count: usize) -> String {
    let drawing = Drawing::plan(floor);
    let (center, scale) = drawing.frame();
    let unit = 1000. / scale as f64;
    let place = |[x, y]: Pt| [210. + (x - center[0]) * unit, 164. + (y - center[1]) * unit];
    let mut out = format!(
        "q 2.83464567 0 0 2.83464567 0 0 cm\n{INK} RG 0.3 w 10 10 400 277 re S 10 41 m 410 41 l S\n"
    );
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
    for (p, label, radius) in &drawing.tags {
        let [x, y] = place(*p);
        let width = label.len() as f64 * 1.65;
        if *radius > 0. && radius * unit < width * 0.6 {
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
    if drawing.paths.is_empty() {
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
        8.,
        true,
        INK,
        &format!("Level {}", index + 1),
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
        "Dimensions in metres. Room areas to wall centrelines.",
    );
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
        &format!("A-{:03}", index + 101),
    );
    out.push_str("Q\n");
    out
}

/// Emit vector pages and a byte-accurate PDF cross-reference table.
pub fn pdf(project: &Project) -> Vec<u8> {
    let count = project.levels.len();
    let kids = (0..count)
        .map(|i| format!("{} 0 R", 5 + 2 * i))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".into(),
    ];
    for (i, floor) in project.levels.iter().enumerate() {
        let stream = page(floor, i, count);
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1190.55118 841.88976] /Resources << /Font << /R 3 0 R /B 4 0 R >> >> /Contents {} 0 R >>",6+2*i));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{stream}endstream",
            stream.len()
        ));
    }
    let mut doc = "%PDF-1.4\n".to_string();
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
        assert_eq!(xref.next(), Some("0 9"));
        for (i, row) in xref.skip(1).take(8).enumerate() {
            let pos = row[..10].parse::<usize>().unwrap();
            assert!(pdf[pos..].starts_with(&format!("{} 0 obj", i + 1)));
        }
    }
    #[test]
    fn annotations_fit_the_scaled_drawing_frame() {
        let p = Project::load(std::path::Path::new("examples/dimensions.json")).unwrap();
        let drawing = Drawing::plan(&p.levels[0]);
        let (center, scale) = drawing.frame();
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
}
