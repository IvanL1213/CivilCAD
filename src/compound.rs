//! Layers are stored in order of application, from the core outward.
use crate::model::{Project, WallType};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub left: bool,
    pub width: u16,
    pub material: Option<usize>,
}
impl WallType {
    pub fn core(&self) -> u16 {
        self.width - self.layers.iter().map(|l| l.width).sum::<u16>()
    }
    pub fn valid_layers(&self, materials: usize) -> bool {
        self.layers.len() <= 190
            && self
                .layers
                .iter()
                .all(|l| l.width >= 5 && l.material.is_none_or(|i| i < materials))
            && self.layers.iter().map(|l| u32::from(l.width)).sum::<u32>() + 50
                <= u32::from(self.width)
    }
    // Signed millimetres from the centreline. Positive is left of the wall.
    // Depth zero denotes the core. Higher depths run outward on each side.
    pub fn bands(&self) -> Vec<(f32, f32, usize)> {
        let mut result = Vec::with_capacity(self.layers.len() + 1);
        let half = f32::from(self.width) * 0.5;
        let (mut low, mut high) = (-half, half);
        for left in [true, false] {
            let side = self.layers.iter().filter(|l| l.left == left);
            let mut depth = side.clone().count();
            for layer in side.rev() {
                let width = f32::from(layer.width);
                if left {
                    result.push((high - width, high, depth));
                    high -= width;
                } else {
                    result.push((low, low + width, depth));
                    low += width;
                }
                depth -= 1;
            }
        }
        result.push((low, high, 0));
        // Traverse the assembled wall from its left face to its right face.
        result.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        result
    }
    pub fn interfaces(&self) -> Vec<f32> {
        self.bands()
            .into_iter()
            .take(self.layers.len())
            .map(|(low, _, _)| low)
            .collect()
    }
}
impl Project {
    pub fn change_layers(&mut self, k: usize, edit: impl FnOnce(&mut Vec<Layer>)) {
        let mut t = self.wall_types[k].clone();
        let core = t.core();
        edit(&mut t.layers);
        if t.layers.len() > 190 {
            return;
        }
        let width = u32::from(core) + t.layers.iter().map(|l| u32::from(l.width)).sum::<u32>();
        if width > 1000 {
            return;
        }
        t.width = width as u16;
        if !t.valid_layers(self.materials.len()) {
            return;
        }
        self.wall_types[k] = t;
        self.sync_width(k);
    }
    pub fn sync_width(&mut self, k: usize) {
        for w in self
            .levels
            .iter_mut()
            .flat_map(|l| &mut l.walls)
            .filter(|w| w.wall_type == Some(k))
        {
            w.width = self.wall_types[k].width;
        }
    }
    pub fn join_preview(
        &self,
        level: usize,
        keep: usize,
        remove: usize,
    ) -> Result<crate::model::Wall, &'static str> {
        let floor = &self.levels[level];
        let a = &floor.walls[keep];
        let b = &floor.walls[remove];
        if a.wall_type
            .is_some_and(|i| !self.wall_types[i].layers.is_empty())
            && (a.a == b.a || a.b == b.b)
        {
            return Err("Compound walls must run in the same direction");
        }
        floor.joined_wall(keep, remove)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Editor;
    use std::path::Path;
    fn sample() -> Project {
        Project::load(Path::new("examples/compound-walls.json")).unwrap()
    }
    #[test]
    fn repeated_materials_count_each_wall_once() {
        let p = sample();
        let t = &p.wall_types[0];
        assert_eq!(t.interfaces(), vec![115., -135.]);
        assert_eq!(t.core(), 250);
        let rows = p.takeoff(0);
        assert_eq!(rows[&Some(1)].count, 2);
        assert!((rows[&Some(1)].net - 3.072).abs() < 1e-5);
        assert!((rows[&Some(0)].net - 19.2).abs() < 1e-5);
        assert!(p.material_schedule().contains("3.0720,900,2764.80"));
    }
    #[test]
    fn openings_reduce_each_layer_and_totals_reconcile() {
        let mut p = sample();
        p.assign_type(0, 1, Some(0));
        let rows = p.takeoff(0);
        for (i, width) in [(0, 0.25), (1, 0.04)] {
            let q = &rows[&Some(i)];
            assert!((q.gross - q.net - 3.33 * width).abs() < 1e-5);
        }
        assert!(
            (rows.values().map(|q| q.net).sum::<f64>()
                - p.levels[0]
                    .walls
                    .iter()
                    .map(|w| f64::from(w.net_volume()))
                    .sum::<f64>())
            .abs()
                < 1e-6
        );
    }
    #[test]
    fn layer_changes_propagate_and_undo_across_levels() {
        let mut editor = Editor::default();
        editor.plan.project = sample();
        editor.edit(|p| p.add_level(true));
        editor.edit(|p| {
            p.project.change_layers(0, |v| {
                v.remove(0);
            })
        });
        assert!(
            editor
                .plan
                .project
                .levels
                .iter()
                .all(|l| l.walls[6].width == 260 && l.walls[7].width == 260)
        );
        editor.history(false);
        assert_eq!(editor.plan.project.wall_types[0].width, 290);
        editor.edit(|p| p.project.set_width(0, 7, 340));
        assert_eq!(editor.plan.project.wall_types[0].core(), 300);
        assert_eq!(editor.plan.project.wall_types[0].layers[0].width, 30);
    }
    #[test]
    fn invalid_edits_are_atomic_and_v11_has_no_layers() {
        let mut p = sample();
        let before = p.clone();
        p.change_layers(0, |v| v[0].width = u16::MAX);
        p.change_layers(0, |v| v[0].material = Some(8));
        p.change_layers(0, |v| v[1].width = 0);
        p.set_width(0, 6, 50);
        assert_eq!(p, before);
        let old = Project::load(Path::new("examples/materials.json")).unwrap();
        assert!(old.wall_types[0].interfaces().is_empty());
        assert_eq!(old.wall_types[0].core(), 250);
    }
}
