//! Full-size model-space plans. Keep the project origin and positive Y axis.
use super::{Annotation, Drawing, Project, Pt, axes, metres, plus};
use dxf::{
    Drawing as Dxf, Point,
    entities::{Entity, EntityType, Line, Text},
    enums::{
        AcadVersion, DrawingUnits, HorizontalTextJustification, Units, VerticalTextJustification,
    },
};

fn point([x, y]: Pt) -> Point {
    Point::new(x * 1000., y * 1000., 0.)
}

fn add(doc: &mut Dxf, layer: &str, kind: EntityType) {
    let mut entity = Entity::new(kind);
    entity.common.layer = layer.into();
    entity.common.transparency = 0x020000ff; // Fully opaque (DXF group 440).
    doc.add_entity(entity);
}

fn line(doc: &mut Dxf, layer: &str, a: Pt, b: Pt) {
    if a != b {
        add(doc, layer, EntityType::Line(Line::new(point(a), point(b))));
    }
}

fn label(doc: &mut Dxf, layer: &str, at: Pt, value: String, height: f64) {
    add(
        doc,
        layer,
        EntityType::Text(Text {
            value: value.replace(char::is_control, " "),
            location: point(at),
            second_alignment_point: point(at),
            horizontal_text_justification: HorizontalTextJustification::Center,
            vertical_text_justification: VerticalTextJustification::Middle,
            text_height: height,
            ..Default::default()
        }),
    );
}

pub fn plan_dxf(project: &Project, level: usize) -> std::io::Result<Vec<u8>> {
    let mut doc = Dxf::new();
    doc.header.version = AcadVersion::R2007;
    doc.header.default_drawing_units = Units::Millimeters;
    doc.header.drawing_units = DrawingUnits::Metric;
    let drawing = Drawing::plan(level, project);
    if let Some((lo, hi)) = drawing.bounds(&project.grids) {
        let lo = lo.map(|v| v - 1.);
        let hi = hi.map(|v| v + 1.);
        doc.header.minimum_drawing_extents = point(lo);
        doc.header.maximum_drawing_extents = point(hi);
        for view in doc.view_ports_mut() {
            view.view_center = point(plus(lo, hi, 1.).map(|v| v / 2.));
            view.view_height = 1100. * (hi[0] - lo[0]).max(hi[1] - lo[1]);
        }
        for grid in &project.grids {
            let k = grid.axis();
            let mut a = lo;
            let mut b = hi;
            a[k] = f64::from(grid.coordinate) / 1000.;
            b[k] = a[k];
            line(&mut doc, "GRIDS", a, b);
            b[1 - k] += 0.2;
            label(&mut doc, "GRIDS", b, grid.label(), 150.);
        }
    }
    if let Some(reference) = &drawing.reference {
        for (name, layer) in &reference.layers {
            for &[a, b] in &layer.lines {
                line(&mut doc, name, metres(a), metres(b));
            }
            for t in &layer.labels {
                label(
                    &mut doc,
                    name,
                    metres(t.center),
                    t.text.clone(),
                    f64::from(t.height),
                );
            }
        }
    }
    // PDF uses thick strokes and white masks. Draw real wall faces and
    // jambs instead so openings stay clear on any CAD background.
    for wall in &project.levels[level].walls {
        let a = metres(wall.a);
        let b = metres(wall.b);
        let (u, n) = axes(a, b);
        let half = f64::from(wall.width) / 2000.;
        let mut span = |p, q| {
            let at = |base, offset| plus(base, n, offset);
            for offset in [-half, half] {
                line(&mut doc, "WALLS", at(p, offset), at(q, offset));
            }
            for end in [p, q] {
                line(&mut doc, "WALLS", at(end, -half), at(end, half));
            }
            if let Some(k) = wall.wall_type {
                for offset in project.wall_types[k].interfaces() {
                    let offset = f64::from(offset) / 1000.;
                    line(&mut doc, "WALL-LAYERS", at(p, offset), at(q, offset));
                }
            }
        };
        let mut inserts = wall.inserts.iter().collect::<Vec<_>>();
        inserts.sort_by_key(|o| o.offset);
        let mut start = a;
        for o in inserts {
            let center = plus(a, u, o.offset as f64 / 1000.);
            let radius = o.width as f64 / 2000.;
            span(start, plus(center, u, -radius));
            start = plus(center, u, radius);
        }
        span(start, b);
    }
    for (i, (path, width, _)) in drawing.paths.into_iter().enumerate() {
        let layer = if i >= drawing.dimension_start {
            "DIMENSIONS"
        } else {
            "DETAIL"
        };
        if width == 0. {
            for pair in path.windows(2) {
                line(&mut doc, layer, pair[0], pair[1]);
            }
        }
    }
    for (at, value, annotation) in drawing.tags {
        match annotation {
            Annotation::Room { radius } => {
                let height = (radius * 2800. / value.chars().count() as f64).min(150.);
                label(&mut doc, "ROOMS", at, value, height.max(1.));
            }
            Annotation::Dimension { normal } => {
                // Leave clearance above the dimension line without a white mask.
                let shift = if normal[1].abs() > 0.9 {
                    0.16
                } else {
                    0.06 * value.chars().count() as f64 + 0.1
                };
                label(&mut doc, "DIMENSIONS", plus(at, normal, shift), value, 125.);
            }
        }
    }
    // dxf 0.6.2 omits group 5 on symbol table headers. Reserve handles
    // above all entities and records, keeping $HANDSEED ahead of them.
    let first = doc.header.next_available_handle.0;
    doc.header.next_available_handle.0 += 9; // Nine standard DXF tables.
    let mut bytes = Vec::new();
    doc.save(&mut bytes).map_err(std::io::Error::other)?;
    let ascii = String::from_utf8(bytes).map_err(std::io::Error::other)?;
    let marker = "100\r\nAcDbSymbolTable\r\n";
    let mut parts = ascii.split(marker);
    let mut output = parts.next().unwrap().to_owned();
    for (handle, part) in (first..).zip(parts) {
        output.push_str(&format!("  5\r\n{handle:X}\r\n{marker}"));
        output.push_str(part);
    }
    Ok(output.into_bytes())
}

#[test]
fn dxf_round_trip_plans() {
    for name in [
        "openings",
        "frame",
        "sections",
        "precision",
        "compound-walls",
        "named-rooms",
        "dimensions",
    ] {
        let p = Project::load(std::path::Path::new(&format!("examples/{name}.json"))).unwrap();
        for i in 0..p.levels.len() {
            let bytes = plan_dxf(&p, i).unwrap();
            if let Some(dir) = std::env::var_os("CIVILCAD_DXF_TEST_DIR") {
                std::fs::write(
                    std::path::Path::new(&dir).join(format!("{name}-{i}.dxf")),
                    &bytes,
                )
                .unwrap();
            }
            let doc = Dxf::load(&mut bytes.as_slice()).unwrap();
            assert_eq!(doc.header.default_drawing_units, Units::Millimeters);
            assert!(doc.entities().count() > 0);
            if name == "precision" && i == 0 {
                assert!(doc.entities().any(|e| matches!(&e.specific, EntityType::Line(l)
                    if l.p1 == Point::new(-1987., -1583., 0.) && l.p2 == Point::new(2048., -1583., 0.))));
            }
            if name == "openings" {
                let mut faces = doc.entities().filter_map(|e| match &e.specific {
                    EntityType::Line(l)
                        if e.common.layer == "WALLS" && l.p1.y == 5200. && l.p2.y == 5200. =>
                    {
                        Some((l.p1.x.round() as i32, l.p2.x.round() as i32))
                    }
                    _ => None,
                });
                assert_eq!(faces.next(), Some((-6900, -5450)));
                assert_eq!(faces.next(), Some((-4550, -1950)));
            }
        }
    }
}
