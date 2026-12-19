//! Material takeoffs. Unassigned walls still contribute to volume.
use crate::model::Project;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub name: String,
    pub density: Option<u16>,
}

#[derive(Default)]
pub struct Quantity {
    pub count: usize,
    pub gross: f64,
    pub net: f64,
}

impl Project {
    pub fn check_material(
        &self,
        name: &str,
        density: &str,
        edit: Option<usize>,
    ) -> Result<Material, &'static str> {
        if name.is_empty()
            || name.len() > 20
            || name.trim() != name
            || name.starts_with(['=', '+', '-', '@'])
            || !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ')
        {
            return Err("Use 1–20 safe ASCII characters");
        }
        if name.eq_ignore_ascii_case("Unassigned")
            || self
                .materials
                .iter()
                .enumerate()
                .any(|(i, m)| Some(i) != edit && m.name.eq_ignore_ascii_case(name))
        {
            return Err("Choose a unique material name");
        }
        let density = if density.is_empty() {
            None
        } else {
            Some(
                density
                    .parse::<u16>()
                    .ok()
                    .filter(|d| *d > 0)
                    .ok_or("Use 1–65535 kg/m³ or leave blank")?,
            )
        };
        Ok(Material {
            name: name.into(),
            density,
        })
    }

    pub fn valid_materials(&self) -> bool {
        self.materials.iter().enumerate().all(|(i, m)| {
            self.check_material(
                &m.name,
                &m.density.map(|d| d.to_string()).unwrap_or_default(),
                Some(i),
            )
            .is_ok()
        }) && self
            .wall_types
            .iter()
            .all(|t| t.material.is_none_or(|k| k < self.materials.len()))
    }

    pub fn takeoff(&self, level: usize) -> BTreeMap<Option<usize>, Quantity> {
        let mut rows = BTreeMap::<_, Quantity>::new();
        for w in &self.levels[level].walls {
            let mut widths = BTreeMap::<Option<usize>, u16>::new();
            if let Some(k) = w.wall_type {
                let t = &self.wall_types[k];
                widths.insert(t.material, t.core());
                for layer in &t.layers {
                    *widths.entry(layer.material).or_default() += layer.width;
                }
            } else {
                widths.insert(None, w.width);
            }
            let (gross, net) = self.levels[level].wall_volumes(w);
            for (key, width) in widths {
                let fraction = f64::from(width) / f64::from(w.width);
                let q = rows.entry(key).or_default();
                q.count += 1;
                q.gross += gross * fraction;
                q.net += net * fraction;
            }
        }
        rows
    }

    pub fn material_schedule(&self) -> String {
        let mut out =
            "Level,LevelName,Material,Walls,Gross_m3,Openings_m3,Net_m3,Density_kg_m3,Mass_kg\n"
                .to_string();
        for (i, level) in self.levels.iter().enumerate() {
            for (key, q) in self.takeoff(i) {
                let m = key.map(|k| &self.materials[k]);
                let density = m.and_then(|m| m.density);
                let name = m.map_or("Unassigned", |m| m.name.as_str());
                writeln!(
                    out,
                    "{},\"{}\",\"{}\",{},{:.4},{:.4},{:.4},{},{}",
                    i + 1,
                    level.title(i).replace('"', "\"\""),
                    name.replace('"', "\"\""),
                    q.count,
                    q.gross,
                    q.gross - q.net,
                    q.net,
                    density.map(|d| d.to_string()).unwrap_or_default(),
                    density
                        .map(|d| format!("{:.2}", f64::from(d) * q.net))
                        .unwrap_or_default()
                )
                .unwrap();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Editor;
    use std::path::Path;
    fn project() -> Project {
        Project::load(Path::new("examples/materials.json")).unwrap()
    }
    #[test]
    fn openings_reduce_volume_and_mass_even_when_types_share_a_material() {
        let mut p = project();
        let rows = p.takeoff(0);
        assert_eq!(rows[&None].count, 6);
        assert!((rows[&None].gross - rows[&None].net - 0.666).abs() < 0.00001);
        assert!(p.material_schedule().contains("19.2000,1800,34560.00"));
        p.create_type(0, 1, "Exterior".into());
        p.wall_types[1].material = Some(0);
        let q = &p.takeoff(0)[&Some(0)];
        assert_eq!(q.count, 3);
        assert!((q.gross - q.net - 0.666).abs() < 0.00001);
        assert!(
            p.material_schedule()
                .contains("0.6660,22.3021,1800,40143.74")
        );
    }
    #[test]
    fn material_edits_are_shared_and_undoable() {
        let mut editor = Editor::default();
        editor.plan.project = project();
        editor.edit(|p| p.add_level(true));
        editor.edit(|p| p.project.materials[0].density = None);
        let csv = editor.plan.project.material_schedule();
        assert_eq!(csv.lines().count(), 5);
        assert!(csv.lines().skip(1).all(|line| line.ends_with(",,")));
        editor.history(false);
        assert_eq!(
            editor
                .plan
                .project
                .material_schedule()
                .matches("34560.00")
                .count(),
            2
        );
        editor.edit(|p| p.project.set_width(0, 7, 500));
        assert_eq!(
            editor
                .plan
                .project
                .material_schedule()
                .matches("69120.00")
                .count(),
            2
        );
        editor.edit(|p| p.project.assign_type(0, 7, None));
        assert_eq!(editor.plan.project.takeoff(0)[&None].count, 7);
    }
    #[test]
    fn material_validation_and_csv_escaping() {
        let mut p = project();
        for name in ["MASONRY", "Unassigned", "-bad", "", "a\nb"] {
            assert!(p.check_material(name, "", None).is_err());
        }
        for density in ["0", "-1", "99999", "abc"] {
            assert!(p.check_material("Test", density, None).is_err());
        }
        p.materials[0] = p.check_material("Block, \"A\"", "", Some(0)).unwrap();
        assert!(p.material_schedule().contains("\"Block, \"\"A\"\"\""));
        assert!(p.valid_materials());
        p.wall_types[0].material = Some(99);
        assert!(!p.valid_materials());
        let legacy = Project::load(Path::new("examples/wall-types.json")).unwrap();
        assert_eq!(legacy.takeoff(0)[&None].count, 8);
    }
}
