//! IFC4 STEP exchange. Geometry is in metres, relative to each storey.
use crate::model::{Opening, Project};
use std::{fmt::Write, path::Path};
use uuid::Uuid;

fn quoted(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            ' '..='~' => out.push(c),
            _ => write!(out, "\\X4\\{:08X}\\X0\\", c as u32).unwrap(),
        }
    }
    out.push('\'');
    out
}

struct Step {
    data: String,
    count: usize,
    namespace: Uuid,
    context: String,
    typed_walls: Vec<Vec<String>>,
    up: String,
}

impl Step {
    fn id(&self, key: &str) -> String {
        // IFC's base-64 encoding uses 22 digits with the high two bits first.
        const ALPHABET: &[u8; 64] =
            b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";
        let mut value = Uuid::new_v5(&self.namespace, key.as_bytes()).as_u128();
        let mut digits = [0; 22];
        for digit in digits.iter_mut().rev() {
            *digit = ALPHABET[(value & 63) as usize];
            value >>= 6;
        }
        String::from_utf8(digits.to_vec()).unwrap()
    }
    fn add(&mut self, body: impl AsRef<str>) -> String {
        self.count += 1;
        let tag = format!("#{}", self.count);
        writeln!(self.data, "{tag}={};", body.as_ref()).unwrap();
        tag
    }
    fn root(&mut self, kind: &str, key: &str, args: String) -> String {
        let id = self.id(&format!("{kind}/{key}"));
        self.add(format!("IFC{kind}('{id}',$,{args})"))
    }
    fn aggregate(&mut self, parent: &str, children: &[String], key: &str) {
        if !children.is_empty() {
            self.root(
                "RELAGGREGATES",
                key,
                format!("$,$,{parent},({})", children.join(",")),
            );
        }
    }
    fn axis(&mut self, z: f64) -> String {
        let p = self.add(format!("IFCCARTESIANPOINT((0.,0.,{z:.7}))"));
        self.add(format!("IFCAXIS2PLACEMENT3D({p},$,$)"))
    }
    fn placement(&mut self, parent: &str, z: f64) -> String {
        let axis = self.axis(z);
        self.add(format!("IFCLOCALPLACEMENT({parent},{axis})"))
    }
    fn curve(&mut self, points: impl IntoIterator<Item = [f64; 2]>) -> String {
        let mut ids = points
            .into_iter()
            .map(|[x, y]| self.add(format!("IFCCARTESIANPOINT(({x:.8},{y:.8}))")))
            .collect::<Vec<_>>();
        ids.push(ids[0].clone());
        self.add(format!("IFCPOLYLINE(({}))", ids.join(",")))
    }
    fn solid(&mut self, outer: &str, holes: &[String], bottom: f64, height: f64) -> String {
        let profile = if holes.is_empty() {
            self.add(format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,{outer})"))
        } else {
            self.add(format!(
                "IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,{outer},({}))",
                holes.join(",")
            ))
        };
        let at = self.axis(bottom);
        self.add(format!(
            "IFCEXTRUDEDAREASOLID({profile},{at},{},{height:.7})",
            self.up
        ))
    }
    fn body(&mut self, solids: &[String]) -> String {
        if solids.is_empty() {
            return "$".into();
        }
        let rep = self.add(format!(
            "IFCSHAPEREPRESENTATION({},'Body','SweptSolid',({}))",
            self.context,
            solids.join(",")
        ));
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,({rep}))"))
    }
    fn panel_body(&mut self, panels: Vec<crate::roofs::Panel>) -> String {
        let mut bodies = vec![];
        for panel in panels {
            let points = panel
                .vertices()
                .into_iter()
                .map(|[x, y, z]| self.add(format!("IFCCARTESIANPOINT(({x:.8},{y:.8},{z:.8}))")))
                .collect::<Vec<_>>();
            let n = points.len() / 2;
            let mut faces = vec![];
            let mut loops = vec![(0..n).rev().collect::<Vec<_>>(), (n..2 * n).collect()];
            for i in 0..n {
                let j = (i + 1) % n;
                loops.push(vec![i, j, j + n, i + n]);
            }
            for ring in loops {
                let ids = ring
                    .iter()
                    .map(|&i| points[i].as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let poly = self.add(format!("IFCPOLYLOOP(({ids}))"));
                let bound = self.add(format!("IFCFACEOUTERBOUND({poly},.T.)"));
                faces.push(self.add(format!("IFCFACE(({bound}))")));
            }
            let shell = self.add(format!("IFCCLOSEDSHELL(({}))", faces.join(",")));
            bodies.push(self.add(format!("IFCFACETEDBREP({shell})")));
        }
        let rep = self.add(format!(
            "IFCSHAPEREPRESENTATION({},'Body','Brep',({}))",
            self.context,
            bodies.join(",")
        ));
        self.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,({rep}))"))
    }
    fn prism(&mut self, points: [[f32; 2]; 4], bottom: f64, height: f64) -> String {
        let outer = self.curve(points.map(|p| p.map(f64::from)));
        let solid = self.solid(&outer, &[], bottom, height);
        self.body(&[solid])
    }
    fn element(
        &mut self,
        kind: &str,
        id: u64,
        name: &str,
        parent: &str,
        body: String,
        tail: &str,
    ) -> String {
        let at = self.placement(parent, 0.);
        self.root(
            kind,
            &id.to_string(),
            format!("{},$,$,{at},{body},'{id}',{tail}", quoted(name)),
        )
    }
    fn materials(&mut self, project: &Project) {
        let materials=project.materials.iter().map(|m|{
            let material=self.add(format!("IFCMATERIAL({},$,$)",quoted(&m.name)));
            if let Some(density)=m.density{
                let prop=self.add(format!("IFCPROPERTYSINGLEVALUE('MassDensity',$,IFCMASSDENSITYMEASURE({density}.),$)"));
                self.add(format!("IFCMATERIALPROPERTIES('Pset_MaterialCommon',$,({prop}),{material})"));
            }
            material
        }).collect::<Vec<_>>();
        for (i, t) in project.wall_types.iter().enumerate() {
            let name = quoted(&t.name);
            let key = i.to_string();
            let kind = self.root("WALLTYPE", &key, format!("{name},$,$,$,$,$,$,.NOTDEFINED."));
            let walls = &self.typed_walls[i];
            if !walls.is_empty() {
                self.root(
                    "RELDEFINESBYTYPE",
                    &key,
                    format!("$,$,({}),{kind}", walls.join(",")),
                );
            }
            // Wall types store finishes from core outward. IFC lists them face to face.
            let side = |left: bool| {
                t.layers
                    .iter()
                    .filter(move |l| l.left == left)
                    .map(|l| (l.material, l.width, "Finish"))
            };
            let layers = side(true)
                .rev()
                .chain([(t.material, t.core(), "Core")])
                .chain(side(false))
                .map(|(material, width, label)| {
                    let mat = material.map_or("$", |i| materials[i].as_str());
                    self.add(format!(
                        "IFCMATERIALLAYER({mat},{:.3},$,'{label}',$,$,$)",
                        f64::from(width) / 1000.
                    ))
                })
                .collect::<Vec<_>>();
            let set = self.add(format!(
                "IFCMATERIALLAYERSET(({}),{name},$)",
                layers.join(",")
            ));
            self.root("RELASSOCIATESMATERIAL", &key, format!("$,$,({kind}),{set}"));
        }
    }
    fn floor(&mut self, project: &Project, index: usize, building_at: &str) -> String {
        let floor = &project.levels[index];
        let key = format!("storey/{index}");
        let z = f64::from(floor.elevation_mm) / 1000.;
        let at = self.placement(building_at, z);
        let storey = self.root(
            "BUILDINGSTOREY",
            &key,
            format!(
                "{},$,$,{at},$,$,.ELEMENT.,{z:.3}",
                quoted(&floor.title(index))
            ),
        );
        let mut products = vec![];
        let mut columns = std::collections::HashMap::new();
        for c in &floor.columns {
            let body = self.prism(c.footprint(), 0., f64::from(c.height) / 1000.);
            let column = self.element("COLUMN", c.id, &format!("C{}", c.id), &at, body, ".COLUMN.");
            columns.insert(c.id, column.clone());
            products.push(column);
        }
        for f in &floor.footings {
            let thickness = f64::from(f.thickness) / 1000.;
            let body = self.prism(f.footprint(), -thickness, thickness);
            let pad = self.element(
                "FOOTING",
                f.id,
                &format!("F{}", f.id),
                &at,
                body,
                ".PAD_FOOTING.",
            );
            if let Some(id) = f.host {
                self.root(
                    "RELCONNECTSELEMENTS",
                    &format!("footing/{}", f.id),
                    format!("$,$,$,{pad},{}", columns[&id]),
                );
            }
            products.push(pad);
        }
        for (b, s) in floor.spans() {
            let body = self.prism(
                s.footprint(),
                f64::from(s.top - s.depth) / 1000.,
                f64::from(s.depth) / 1000.,
            );
            let beam = self.element("BEAM", b.id, &format!("B{}", b.id), &at, body, ".BEAM.");
            for support in b.supports {
                self.root(
                    "RELCONNECTSELEMENTS",
                    &format!("{}/{support}", b.id),
                    format!("$,$,$,{},{beam}", columns[&support]),
                );
            }
            products.push(beam);
        }
        for w in &floor.walls {
            let footprint = w.footprint(0., w.length());
            let body = if let Some(roof) = floor.attached(w) {
                self.panel_body(roof.wall_panels(footprint, 0.))
            } else {
                self.prism(footprint, 0., f64::from(w.height) / 1000.)
            };
            let name = w.wall_type.map_or_else(
                || format!("Wall {}", w.id),
                |i| project.wall_types[i].name.clone(),
            );
            let wall = self.element("WALL", w.id, &name, &at, body, ".NOTDEFINED.");
            for o in &w.inserts {
                let a = (o.offset - o.width / 2) as f32 / 1000.;
                let b = (o.offset + o.width / 2) as f32 / 1000.;
                let half = w.width as f32 / 2000. + 0.01;
                let sill = f64::from(o.sill) / 1000.;
                let height = f64::from(o.height) / 1000.;
                let width = f64::from(o.width) / 1000.;
                let cut = self.prism(w.layer_footprint(a, b, -half, half), sill, height);
                let opening =
                    self.element("OPENINGELEMENT", o.id, "Opening", &at, cut, ".OPENING.");
                let reference = o.id.to_string();
                self.root(
                    "RELVOIDSELEMENT",
                    &reference,
                    format!("$,$,{wall},{opening}"),
                );
                let kind = match o.kind {
                    Opening::Door => "DOOR",
                    Opening::Window => "WINDOW",
                };
                let panel = self.prism(w.layer_footprint(a, b, -0.02, 0.02), sill, height);
                let fill = self.element(
                    kind,
                    o.id,
                    &format!("{kind} {}", o.id),
                    &at,
                    panel,
                    &format!("{height:.3},{width:.3},.{kind}.,.NOTDEFINED.,$"),
                );
                self.root(
                    "RELFILLSELEMENT",
                    &reference,
                    format!("$,$,{opening},{fill}"),
                );
                products.push(fill);
            }
            if let Some(i) = w.wall_type {
                self.typed_walls[i].push(wall.clone());
            }
            products.push(wall);
        }
        for &roof in &floor.roofs {
            use crate::roofs::Form::*;
            let kind = match roof.form {
                Hip => ".HIP_ROOF.",
                GableX | GableY => ".GABLE_ROOF.",
                Flat => ".FLAT_ROOF.",
                ShedX | ShedY => ".SHED_ROOF.",
            };
            let body = self.panel_body(roof.panels());
            products.push(self.element("ROOF", roof.id, "Roof", &at, body, kind));
        }
        for (s, gap) in project.flights(index) {
            let solids = s
                .steps(gap)
                .map(|step| {
                    let outer = self.curve(step.ring);
                    self.solid(&outer, &[], step.base, step.top - step.base)
                })
                .collect::<Vec<_>>();
            let body = self.body(&solids);
            let n = s.count(gap);
            let tail = format!(
                "{n},{},{:.9},{:.3},.STRAIGHT.",
                n - 1,
                f64::from(gap) / 1000. / f64::from(n),
                f64::from(s.going) / 1000.
            );
            let flight = self.element("STAIRFLIGHT", s.id, "Straight flight", &at, body, &tail);
            for side in s.railing.sides.active() {
                let key = format!("ST{}-{}", s.id, side.label());
                let body = self.panel_body(s.rail_panels(gap, side));
                let local = self.placement(&at, 0.);
                let rail = self.root(
                    "RAILING",
                    &key,
                    format!(
                        "'{} stair railing',$,$,{local},{body},'{key}',.GUARDRAIL.",
                        side.label()
                    ),
                );
                self.root(
                    "RELCONNECTSELEMENTS",
                    &key,
                    format!("$,$,$,{flight},{rail}"),
                );
                products.push(rail);
            }
            products.push(flight);
        }
        let rooms = crate::rooms::detect(&floor.walls);
        let slab_rooms = project.slab_rooms(index);
        let assignments = crate::rooms::Assignments::new(&rooms, &floor.tags);
        let mut spaces = vec![];
        let mut slabs = vec![];
        for (i, room) in rooms.iter().enumerate() {
            let room_key = format!("{key}/room/{i}");
            let name = quoted(&assignments.title(&floor.tags, i));
            let space_at = self.placement(&at, 0.);
            let space = self.root(
                "SPACE",
                &room_key,
                format!("{name},$,$,{space_at},$,$,.ELEMENT.,.SPACE.,$"),
            );
            let area = self.add(format!(
                "IFCQUANTITYAREA('GrossFloorArea',$,$,{:.8},$)",
                room.area
            ));
            let q = self.root(
                "ELEMENTQUANTITY",
                &room_key,
                format!("'Qto_SpaceBaseQuantities',$,$,({area})"),
            );
            self.root(
                "RELDEFINESBYPROPERTIES",
                &room_key,
                format!("$,$,({space}),{q}"),
            );
            spaces.push(space);
            if let Some(s) = &floor.slab {
                let rings = slab_rooms[i]
                    .rings
                    .iter()
                    .map(|ring| self.curve(ring.iter().map(|p| p.map(|n| n / 1000.))))
                    .collect::<Vec<_>>();
                let thickness = f64::from(s.thickness_mm) / 1000.;
                slabs.push(self.solid(&rings[0], &rings[1..], -thickness, thickness));
            }
        }
        self.aggregate(&storey, &spaces, &key);
        if let Some(s) = &floor.slab {
            let body = self.body(&slabs);
            products.push(self.element("SLAB", s.id, "Floor slab", &at, body, ".FLOOR."));
        }
        if !products.is_empty() {
            self.root(
                "RELCONTAINEDINSPATIALSTRUCTURE",
                &key,
                format!("$,$,({}),{storey}", products.join(",")),
            );
        }
        storey
    }
}

pub fn export(project: &Project, path: &Path) -> String {
    let name = quoted(&path.file_stem().unwrap_or_default().to_string_lossy());
    let now = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    let namespace = Uuid::new_v5(
        &Uuid::NAMESPACE_URL,
        std::path::absolute(path)
            .unwrap_or_else(|_| path.into())
            .as_os_str()
            .as_encoded_bytes(),
    );
    let mut s = Step {
        count: 0,
        namespace,
        context: String::new(),
        typed_walls: vec![vec![]; project.wall_types.len()],
        up: String::new(),
        data: format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('CivilCAD model exchange'),'2;1');\nFILE_NAME({name},'{now}',('CivilCAD'),('CivilCAD'),'CivilCAD','CivilCAD','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n"
        ),
    };
    let world = s.axis(0.);
    s.up = s.add("IFCDIRECTION((0.,0.,1.))");
    s.context = s.add(format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-6,{world},$)"
    ));
    let units = [
        ("LENGTHUNIT", "METRE"),
        ("AREAUNIT", "SQUARE_METRE"),
        ("VOLUMEUNIT", "CUBIC_METRE"),
    ]
    .map(|(unit, symbol)| s.add(format!("IFCSIUNIT(*,.{unit}.,$,.{symbol}.)")));
    let mass = s.add("IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)");
    let units = s.add(format!("IFCUNITASSIGNMENT(({},{mass}))", units.join(",")));
    let root = s.root(
        "PROJECT",
        "project",
        format!("{name},$,$,$,$,({}),{units}", s.context),
    );
    let site_at = s.placement("$", 0.);
    let site = s.root(
        "SITE",
        "site",
        format!("'Site',$,$,{site_at},$,$,.ELEMENT.,$,$,$,$,$"),
    );
    let building_at = s.placement(&site_at, 0.);
    let building = s.root(
        "BUILDING",
        "building",
        format!("{name},$,$,{building_at},$,$,.ELEMENT.,$,$,$"),
    );
    let levels = (0..project.levels.len())
        .map(|i| s.floor(project, i, &building_at))
        .collect::<Vec<_>>();
    s.materials(project);
    s.aggregate(&building, &levels, "building");
    s.aggregate(&site, &[building], "site");
    s.aggregate(&root, &[site], "project");
    s.data.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    s.data
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_examples() {
        for entry in std::fs::read_dir("examples").unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|s| s != "json") {
                continue;
            }
            let p = Project::load(&path).unwrap();
            let data = export(&p, &path);
            assert_eq!(data.matches("=IFCBUILDINGSTOREY(").count(), p.levels.len());
            assert_eq!(
                data.matches("=IFCWALL(").count(),
                p.levels.iter().map(|l| l.walls.len()).sum::<usize>()
            );
            assert_eq!(
                data.matches("=IFCBEAM(").count(),
                p.levels.iter().map(|l| l.beams.len()).sum::<usize>()
            );
            if let Some(dir) = std::env::var_os("CIVILCAD_IFC_TEST_DIR") {
                let file = Path::new(&dir)
                    .join(path.file_name().unwrap())
                    .with_extension("ifc");
                std::fs::write(file, data).unwrap();
            }
        }
    }
    #[test]
    fn identities_survive_geometry_edits_and_labels_are_escaped() {
        let path = Path::new("examples/frame.json");
        let mut p = Project::load(path).unwrap();
        let original = export(&p, path);
        p.levels[0].columns[1].width = 500;
        p.levels[0].name = Some("Builder's".into());
        let updated = export(&p, path);
        assert!(updated.contains("'Builder''s'"));
        let ids = |s: &str| {
            s.lines()
                .filter(|l| l.contains("=IFCCOLUMN("))
                .map(|l| l.split('\'').nth(1).unwrap().to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&original), ids(&updated));
        assert_eq!(ids(&original).len(), 6);
    }
}
