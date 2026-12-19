//! Saved orthographic views reference building instances by stable project ID.
//! Hidden IDs are a snapshot, so subsequently created elements stay visible.
use crate::{
    axon::{Orientation, VisualStyle},
    model::Project,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedView {
    pub id: u64,
    pub name: String,
    pub orientation: Orientation,
    pub style: VisualStyle,
    pub level: usize,
    pub level_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section_box: Option<crate::axon::SectionBox>,
    pub scale: f32,
    pub offset: [f32; 2],
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<u64>,
}
impl Project {
    pub fn check_view_name(&self, except: Option<u64>, name: &str) -> Result<(), &'static str> {
        if name.trim() != name
            || name.is_empty()
            || name.chars().count() > 40
            || name.chars().any(char::is_control)
        {
            return Err("Use 1 to 40 visible characters");
        }
        let key = name.to_lowercase();
        if self
            .views
            .iter()
            .any(|v| Some(v.id) != except && v.name.to_lowercase() == key)
        {
            return Err("A 3D view already has this name");
        }
        Ok(())
    }
    pub fn element_ids(&self) -> BTreeSet<u64> {
        self.levels
            .iter()
            .flat_map(|l| {
                l.walls
                    .iter()
                    .map(|w| w.id)
                    .chain(l.beams.iter().map(|b| b.id))
                    .chain(l.columns.iter().map(|c| c.id))
                    .chain(l.footings.iter().map(|f| f.id))
                    .chain(l.stairs.iter().map(|s| s.id))
                    .chain(l.roofs.iter().map(|r| r.id))
                    .chain(l.slab.iter().map(|s| s.id))
            })
            .collect()
    }
    pub fn valid_views(&self) -> bool {
        if self
            .home_view
            .is_some_and(|id| !self.views.iter().any(|v| v.id == id))
        {
            return false;
        }
        if self.views.is_empty() {
            return true;
        }
        let ids = self.element_ids();
        self.views.iter().all(|v| {
            self.check_view_name(Some(v.id), &v.name).is_ok()
                && v.level < self.levels.len()
                && v.orientation.valid()
                && v.section_box.is_none_or(|b| b.valid())
                && (0.01..=4096.).contains(&v.scale)
                && v.offset.iter().all(|a| a.abs() <= 1e10)
                && v.hidden.is_subset(&ids)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Editor;

    #[test]
    fn invalid_view_data_is_rejected() {
        let source: serde_json::Value =
            serde_json::from_str(include_str!("../examples/views.json")).unwrap();
        for (path, value) in [
            ("/views/2/section_box/min/1", serde_json::json!(1)),
            ("/views/2/section_box/max/2", serde_json::json!(90000)),
            ("/home_view", serde_json::json!(99)),
            ("/views/0/id", serde_json::json!(1)),
            ("/views/1/id", serde_json::json!(21)),
            ("/views/0/scale", serde_json::json!(0)),
            ("/views/0/offset/1", serde_json::json!(1e20)),
            ("/views/0/orientation/pitch", serde_json::json!(-30)),
            ("/views/0/level", serde_json::json!(12)),
            ("/views/1/hidden", serde_json::json!([7])),
            ("/views/1/name", serde_json::json!("FRAME OVERVIEW")),
        ] {
            let mut data = source.clone();
            *data.pointer_mut(path).unwrap() = value;
            assert!(
                !serde_json::from_value::<Project>(data).unwrap().valid(),
                "{path}"
            );
        }
    }
    #[test]
    fn deleting_members_and_levels_repairs_saved_views_and_undo_restores_them() {
        let mut e = Editor::default();
        e.plan.project = Project::load("examples/views.json".as_ref()).unwrap();
        e.edit(|p| {
            p.project.levels[0].beams.remove(0);
        });
        assert!(e.plan.project.valid());
        assert_eq!(e.plan.project.views[1].hidden.len(), 12);
        e.history(false);
        assert_eq!(e.plan.project.views[1].hidden.len(), 13);
        e.plan.add_level(false);
        let removed = e.plan.level;
        e.plan.add_level(false);
        for (i, v) in e.plan.project.views.iter_mut().enumerate() {
            v.level = removed + i.min(1);
            v.level_only = true;
        }
        e.plan.level = removed;
        e.edit(|p| p.remove_empty_level());
        assert!(e.plan.project.valid());
        let views = &e.plan.project.views;
        assert_eq!(views[1].level, removed);
        assert!(views[1].level_only && !views[0].level_only);
        e.history(false);
        assert_eq!(e.plan.project.views[1].level, removed + 1);
        assert!(e.plan.project.views[0].level_only);
    }
}
