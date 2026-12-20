//! Model-space DXF references use CivilCAD's whole millimetres. Keep these
//! separate from structural elements so tracing never changes quantities.
use crate::model::XY;
use dxf::{Drawing, Point, entities::EntityType, enums::Units};
use glam::{DAffine2, DVec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::Path,
};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Reference {
    pub layers: BTreeMap<String, Layer>,
}

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub lines: Vec<[XY; 2]>,
    pub labels: Vec<Label>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Label {
    pub center: XY,
    pub text: String,
    pub height: i32,
}

fn valid_point(p: XY) -> bool {
    p.iter().all(|x| x.unsigned_abs() <= 10_000_000)
}

impl Reference {
    pub fn valid(&self) -> bool {
        !self.layers.is_empty()
            && self.layers.iter().all(|(name, l)| {
                !name.is_empty()
                    && !name.contains(char::is_control)
                    && (!l.lines.is_empty() || !l.labels.is_empty())
                    && l.lines
                        .iter()
                        .all(|&[a, b]| a != b && valid_point(a) && valid_point(b))
                    && l.labels.iter().all(|t| {
                        valid_point(t.center)
                            && (1..=10_000_000).contains(&t.height)
                            && !t.text.is_empty()
                            && !t.text.contains(char::is_control)
                    })
            })
    }

    pub fn load(path: &Path) -> Result<(Self, String), String> {
        let doc = Drawing::load_file(path).map_err(|e| format!("Cannot read DXF · {e}"))?;
        let units = doc.header.default_drawing_units;
        let scale = match units {
            Units::Unitless | Units::Millimeters => 1.,
            Units::Centimeters => 10.,
            Units::Decimeters => 100.,
            Units::Meters => 1000.,
            Units::Kilometers => 1e6,
            Units::Inches => 25.4,
            Units::Feet => 304.8,
            Units::Yards => 914.4,
            Units::Miles => 1609344.,
            Units::USSurveyFeet => 1_200_000. / 3937.,
            _ => return Err(format!("Unsupported DXF units · {units:?}")),
        };
        let blocks: BTreeMap<_, _> = doc.blocks().map(|b| (b.name.as_str(), b)).collect();
        let root = DAffine2::from_scale(DVec2::splat(scale));
        let off: HashSet<_> = doc
            .layers()
            .filter(|l| !l.is_layer_on)
            .map(|l| l.name.as_str())
            .collect();
        let mut reference = Self::default();
        let mut skipped = 0;
        // Expand block instances in model space. Bound both nesting and total
        // expansion, since a small block graph can describe millions of copies.
        let mut remaining = 1_000_000usize;
        let mut model = doc.entities();
        let mut stack = Vec::new();
        while let Some((entity, transform, parent, depth)) = stack
            .pop()
            .or_else(|| model.next().map(|e| (e, root, "0", 0)))
        {
            remaining = remaining
                .checked_sub(1)
                .ok_or("DXF reference too complex")?;
            let scale = transform.matrix2.x_axis.length();
            let coord = |x, y| transform.transform_point2(DVec2::new(x, y)).to_array();
            let xy = |p: &Point| coord(p.x, p.y);
            let common = &entity.common;
            if common.is_in_paper_space || !common.is_visible || off.contains(common.layer.as_str())
            {
                continue;
            }
            let name = if common.layer == "0" {
                parent
            } else {
                common.layer.as_str()
            };
            if let EntityType::Insert(ins) = &entity.specific {
                let Some(block) = blocks.get(ins.name.as_str()) else {
                    skipped += 1;
                    continue;
                };
                if block.is_xref()
                    || ins.column_count > 1
                    || ins.row_count > 1
                    || ins.x_scale_factor <= 0.
                    || ins.x_scale_factor != ins.y_scale_factor
                {
                    skipped += 1;
                    continue;
                }
                if depth >= 32 || block.entities.len() + stack.len() > remaining {
                    return Err("DXF block nesting or expansion limit exceeded".into());
                }
                let base = DVec2::new(block.base_point.x, block.base_point.y);
                let insert = DAffine2::from_scale_angle_translation(
                    DVec2::splat(ins.x_scale_factor),
                    ins.rotation.to_radians(),
                    DVec2::new(ins.location.x, ins.location.y),
                );
                let child = transform * insert * DAffine2::from_translation(-base);
                stack.extend(
                    block
                        .entities
                        .iter()
                        .rev()
                        .map(|e| (e, child, name, depth + 1)),
                );
                continue;
            }
            let layer = reference.layers.entry(name.to_owned()).or_default();
            let before = layer.lines.len();
            match &entity.specific {
                EntityType::Line(l) => layer.line(xy(&l.p1), xy(&l.p2))?,
                EntityType::LwPolyline(p) => layer.polyline(
                    p.vertices.iter().map(|v| (coord(v.x, v.y), v.bulge)),
                    p.is_closed(),
                )?,
                EntityType::Polyline(p) if !p.is_polyface_mesh() && !p.is_3d_polygon_mesh() => {
                    layer.polyline(
                        p.vertices().map(|v| (xy(&v.location), v.bulge)),
                        p.is_closed(),
                    )?
                }
                EntityType::Circle(c) => {
                    layer.arc(xy(&c.center), c.radius * scale, 0., std::f64::consts::TAU)?
                }
                EntityType::Arc(a) => layer.arc(
                    xy(&a.center),
                    a.radius * scale,
                    a.start_angle.to_radians() + transform.matrix2.x_axis.to_angle(),
                    (a.end_angle - a.start_angle).rem_euclid(360.).to_radians(),
                )?,
                EntityType::Text(t) => {
                    use dxf::enums::{
                        HorizontalTextJustification as H, VerticalTextJustification as V,
                    };
                    let left = t.horizontal_text_justification == H::Left;
                    let base = t.vertical_text_justification == V::Baseline;
                    let mut at = xy(if left && base {
                        &t.location
                    } else {
                        &t.second_alignment_point
                    });
                    let height = t.text_height * scale;
                    let half = t.value.chars().count() as f64 * height * 0.3;
                    at[0] += match t.horizontal_text_justification {
                        H::Left => half,
                        H::Right => -half,
                        _ => 0.,
                    };
                    at[1] += match t.vertical_text_justification {
                        V::Middle => 0.,
                        V::Top => -height / 2.,
                        _ => height / 2.,
                    };
                    layer.label(at, height, &t.value)?;
                }
                EntityType::MText(t) => layer.label(
                    xy(&t.insertion_point),
                    t.initial_text_height * scale,
                    &format!("{}{}", t.extended_text.concat(), t.text).replace("\\P", " "),
                )?,
                _ => skipped += 1,
            }
            remaining = remaining
                .checked_sub(layer.lines.len() - before)
                .ok_or("DXF reference too complex")?;
        }
        reference
            .layers
            .retain(|_, l| !l.lines.is_empty() || !l.labels.is_empty());
        if !reference.valid() {
            return Err("No usable DXF plan geometry or invalid layer data".into());
        }
        let mut message = format!(
            "DXF · {} layers · {skipped} unsupported entities",
            reference.layers.len()
        );
        if units == Units::Unitless {
            message.push_str(" · assumed mm");
        }
        Ok((reference, message))
    }
}

type Pt = [f64; 2];
fn mm(p: Pt) -> Result<XY, String> {
    if !p.iter().all(|v| v.is_finite() && v.abs() <= 10_000_000.) {
        return Err("DXF outside ±10 km model limits".into());
    }
    Ok(p.map(|v| v.round() as i32))
}

impl Layer {
    fn label(&mut self, at: Pt, height: f64, text: &str) -> Result<(), String> {
        let text = text.replace(char::is_control, " ");
        if !text.trim().is_empty() && height > 0. {
            self.labels.push(Label {
                center: mm(at)?,
                height: (height.round() as i32).max(1),
                text,
            });
        }
        Ok(())
    }

    fn line(&mut self, a: Pt, b: Pt) -> Result<(), String> {
        let pair = [mm(a)?, mm(b)?];
        if pair[0] != pair[1] {
            self.lines.push(pair);
        }
        Ok(())
    }

    fn arc(&mut self, [x, y]: Pt, r: f64, start: f64, sweep: f64) -> Result<(), String> {
        if !r.is_finite() || r <= 0. || !sweep.is_finite() {
            return Err("Invalid DXF arc".into());
        }
        // Aim for a chord error of half a millimetre, with bounded subdivision.
        let step = (2. * (1. - 0.5 / r).clamp(-1., 1.).acos()).min(std::f64::consts::PI / 12.);
        let count = ((sweep.abs() / step).ceil() as usize).clamp(1, 16384);
        let at = |angle: f64| [x + r * angle.cos(), y + r * angle.sin()];
        let mut prev = at(start);
        for i in 1..=count {
            let next = at(start + sweep * i as f64 / count as f64);
            self.line(prev, next)?;
            prev = next;
        }
        Ok(())
    }

    fn polyline(
        &mut self,
        mut vertices: impl Iterator<Item = (Pt, f64)>,
        closed: bool,
    ) -> Result<(), String> {
        let Some(first) = vertices.next() else {
            return Ok(());
        };
        let mut prev = first;
        for next in vertices.chain(closed.then_some(first)) {
            let (a, bulge) = prev;
            let b = next.0;
            if bulge.abs() < 1e-10 || a == b {
                self.line(a, b)?;
            } else {
                // DXF bulge is tan(signed included angle / 4).
                let k = (1. / bulge - bulge) / 4.;
                let center = [
                    (a[0] + b[0]) / 2. - (b[1] - a[1]) * k,
                    (a[1] + b[1]) / 2. + (b[0] - a[0]) * k,
                ];
                let (x, y) = (a[0] - center[0], a[1] - center[1]);
                self.arc(center, x.hypot(y), y.atan2(x), 4. * bulge.atan())?;
            }
            prev = next;
        }
        Ok(())
    }
}

#[test]
fn dxf_polyline_bulges_and_closure() {
    let mut layer = Layer::default();
    layer
        .polyline(
            [([0., 0.], 1.), ([2000., 0.], 0.), ([2000., 500.], 0.)].into_iter(),
            true,
        )
        .unwrap();
    assert_eq!(layer.lines.first().unwrap()[0], [0, 0]);
    assert_eq!(layer.lines.last().unwrap(), &[[2000, 500], [0, 0]]);
    assert!(layer.lines.iter().flatten().any(|p| p[1] <= -999));
    assert!(layer.line([f64::NAN, 0.], [0., 0.]).is_err());
}

#[test]
fn dxf_external_fixture() {
    let Some(dir) = std::env::var_os("CIVILCAD_DXF_FIXTURE") else {
        return;
    };
    let dir = Path::new(&dir);
    let (reference, _) = Reference::load(&dir.join("external.dxf")).unwrap();
    assert_eq!(reference.layers["Boundary"].lines.len(), 4);
    assert_eq!(reference.layers["Boundary"].lines[0], [[0, 0], [3048, 0]]);
    assert_eq!(reference.layers["Legacy"].lines.len(), 2);
    assert_eq!(
        reference.layers["Symbols"].lines,
        vec![[[3048, 1524], [3048, 3048]]]
    );
    assert_eq!(reference.layers["Notes"].labels[0].text, "Entry");
    assert!(reference.layers["Curves"].lines.len() > 40);
    assert!(!reference.layers.contains_key("Hidden"));
    assert!(!reference.layers.contains_key("Paper"));
    let mut p = crate::model::Project::default();
    p.levels[0].reference = Some(reference.into());
    std::fs::write(
        dir.join("imported.dxf"),
        crate::sheets::plan_dxf(&p, 0).unwrap(),
    )
    .unwrap();
}
