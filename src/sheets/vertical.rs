//! Paper-space linework for orthographic drawings, in millimetres.
use super::{Elevation, Marker, Material, Project, frame, sets, text};
use crate::elevation::Direction;
use std::fmt::Write;

const BLACK: &str = "0 0 0";

// Clip a continuous 45-degree pattern to the current cut path. Keep the phase
// fixed across fragments of one face, reversing it for adjacent finish layers.
fn hatch(o: &mut String, [l, b, r, t]: [f64; 4], reverse: bool) {
    o.push_str("W n 0.11 w 0.25 G\n");
    let (y, z) = if reverse { (t, b) } else { (b, t) };
    let mut u = ((l - y.max(z)) / 3.).floor() * 3.;
    while u < r - y.min(z) {
        writeln!(o, "{:.3} {y:.3} m {:.3} {z:.3} l", u + b, u + t).unwrap();
        u += 3.;
    }
    o.push_str("S Q\n");
}

pub(super) fn geometry(
    o: &mut String,
    view: &Elevation,
    x: impl Fn(f32) -> f64,
    y: impl Fn(f32) -> f64,
) {
    o.push_str("0 G 1 g 1 j\n");
    for p in &view.panels {
        if matches!(p.material, Material::Cut | Material::Finish(_)) {
            let bounds = [x(p.left), y(p.bottom), x(p.right), y(p.top)];
            let [l, b, r, t] = bounds;
            writeln!(o, "q {l:.4} {b:.4} {:.4} {:.4} re", r - l, t - b).unwrap();
            hatch(
                o,
                bounds,
                matches!(p.material,Material::Finish(d) if d%2==1),
            );
        }
    }
    for p in &view.panels {
        let weight = match p.material {
            Material::Cut => 0.45,
            Material::Finish(_) => 0.2,
            Material::Window | Material::Door => 0.18,
            _ => 0.28,
        };
        for [[a, b], [c, d]] in p.visible_edges() {
            writeln!(
                o,
                "{weight} w {:.4} {:.4} m {:.4} {:.4} l S",
                x(a),
                y(b),
                x(c),
                y(d)
            )
            .unwrap();
        }
    }
    // Roofs and handrails arrive as overlapping polygons, in painter's order.
    for (points, cut) in view
        .rails
        .iter()
        .map(|p| (p.as_slice(), false))
        .chain(view.roofs.iter().map(|r| (r.points.as_slice(), r.cut)))
    {
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let weight = if cut { 0.45 } else { 0.22 };
        writeln!(o, "{weight} w").unwrap();
        for pass in 0..=usize::from(cut) {
            if pass == 1 {
                o.push_str("q\n");
            }
            for (i, &[a, b]) in points.iter().enumerate() {
                let (u, v) = (x(a), y(b));
                bounds = [
                    bounds[0].min(u),
                    bounds[1].min(v),
                    bounds[2].max(u),
                    bounds[3].max(v),
                ];
                writeln!(o, "{u:.4} {v:.4} {}", if i == 0 { "m" } else { "l" }).unwrap();
            }
            if pass == 0 {
                o.push_str("h B\n");
            } else {
                hatch(o, bounds, false);
            }
        }
    }
}

fn dimension(o: &mut String, a: f64, b: f64, y: f64, mm: i64) {
    let s = format!("{:.3}", mm as f64 / 1000.);
    if b - a < frame::width(&s, false) * 2.7 + 3. {
        return;
    }
    writeln!(o, "0 G 0.16 w {a:.3} {y:.3} m {b:.3} {y:.3} l S").unwrap();
    for x in [a, b] {
        writeln!(o, "q 1 0 0 1 {x:.3} {y:.3} cm 0.32 w -1 -1 m 1 1 l S Q").unwrap();
    }
    frame::cell(o, a, b, y + 1.6, 2.7, false, &s);
}

pub(super) fn grids(
    o: &mut String,
    project: &Project,
    side: Direction,
    [l, b, r, t]: [f64; 4],
    x: impl Fn(f32) -> f64,
) {
    let mut axes = project
        .grids
        .iter()
        .filter(|g| g.horizontal != side.horizontal())
        .filter_map(|g| {
            let u = x(side.project([g.coordinate as f32 / 1000.; 2])[0]);
            (u >= l - 0.01 && u <= r + 0.01).then_some((u, g))
        })
        .collect::<Vec<_>>();
    axes.sort_by(|a, b| a.0.total_cmp(&b.0));
    // Never dimension a grid that has no room for its identifying bubble.
    let mut last = f64::NEG_INFINITY;
    axes.retain(|&(u, _)| {
        if u - last < 11. {
            return false;
        }
        last = u;
        true
    });
    for &(u, g) in &axes {
        writeln!(
            o,
            "q 0.52 G 0.13 w [6 1.2 0.7 1.2] 0 d {u:.3} {:.3} m {u:.3} {:.3} l S Q",
            t + 18.,
            b - 7.
        )
        .unwrap();
        writeln!(o,"q 1 0 0 1 {u:.3} {:.3} cm 0 G 0.22 w 4.5 0 m 4.5 2.485 2.485 4.5 0 4.5 c -2.485 4.5 -4.5 2.485 -4.5 0 c -4.5 -2.485 -2.485 -4.5 0 -4.5 c 2.485 -4.5 4.5 -2.485 4.5 0 c S Q",t+22.5).unwrap();
        frame::cell(o, u - 4., u + 4., t + 21.4, 3., true, &g.label());
    }
    for pair in axes.windows(2) {
        let (a, g) = pair[0];
        let (c, h) = pair[1];
        dimension(
            o,
            a,
            c,
            t + 10.,
            i64::from(g.coordinate.abs_diff(h.coordinate)),
        );
    }
}

pub(super) fn levels(
    o: &mut String,
    project: &Project,
    view: &Elevation,
    [l, _, r, _]: [f64; 4],
    y: impl Fn(f32) -> f64,
    markers: &mut Vec<Marker>,
) {
    let mut prior = f64::NEG_INFINITY;
    for (i, &z) in view.levels.iter().enumerate() {
        let h = y(z);
        let level = project.levels[i].elevation_mm;
        if i > 0 {
            let low = y(view.levels[i - 1]);
            writeln!(o, "q 0 1 -1 0 {:.3} 0 cm", l - 10.).unwrap();
            dimension(
                o,
                low,
                h,
                0.,
                i64::from(level) - i64::from(project.levels[i - 1].elevation_mm),
            );
            o.push_str("Q\n");
        }
        writeln!(
            o,
            "0 G 0.14 w {:.3} {h:.3} m {:.3} {h:.3} l S",
            l - 13.,
            l - 1.
        )
        .unwrap();
        if h - prior < 10. {
            continue;
        }
        prior = h;
        let name = &view.names[i];
        let size = (34. / frame::width(name, true)).min(3.);
        let x = r + 12.;
        writeln!(
            o,
            "q 1 0 0 1 {r:.3} {h:.3} cm 0 G 0.18 w 1 0 m 46 0 l S 5 3.5 m 7 0 l 9 3.5 l h S Q"
        )
        .unwrap();
        text(o, x, h + 1.5, size, true, BLACK, name);
        text(
            o,
            x,
            h - 3.7,
            2.8,
            false,
            BLACK,
            &format!("{:+.3} m", f64::from(level) / 1000.),
        );
        markers.push(Marker::datum(sets::Page::Plan(i), x, h));
    }
}
