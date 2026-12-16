//! Temporary visibility belongs to this 3D view. Never write it into the model.
use super::*;
use selection::Ids;

#[derive(Default, Clone, PartialEq)]
pub(super) struct Visibility {
    pub isolated: Option<Ids>,
    pub hidden: Ids,
}
impl Visibility {
    pub fn includes(&self, id: u64) -> bool {
        self.isolated.as_ref().is_none_or(|only| only.contains(&id)) && !self.hidden.contains(&id)
    }
    pub fn active(&self) -> bool {
        self.isolated.is_some() || !self.hidden.is_empty()
    }
}

impl Viewport {
    fn visibility_targets(&self) -> Ids {
        let selected = self.selected_ids();
        if !self.category_scope {
            return selected;
        }
        let project = &self.editor.plan.project;
        let mut kinds = Vec::new();
        for item in selection::items(project, &selected) {
            if !kinds.contains(&item.kind) {
                kinds.push(item.kind);
            }
        }
        selection::items(project, &self.projection().all_ids())
            .into_iter()
            .filter(|i| kinds.contains(&i.kind))
            .map(|i| i.id)
            .collect()
    }
    pub(super) fn toggle_element_isolation(&mut self) {
        if self.visibility.isolated.is_none() {
            let targets = self.visibility_targets();
            if targets.is_empty() {
                return;
            }
            self.visibility.isolated = Some(targets);
        } else {
            self.visibility.isolated = None;
        }
        self.cycle = None;
        self.category_scope = false;
        self.fit_preview();
    }
    pub(super) fn hide_selected(&mut self) {
        let targets = self.visibility_targets();
        self.visibility.hidden.extend(targets);
        self.clear_3d_selection();
    }
    pub(super) fn reset_visibility(&mut self) {
        self.visibility = Default::default();
        self.cycle = None;
        self.category_scope = false;
        self.fit_preview();
    }
    pub(super) fn frame_ids(&mut self, ids: &Ids) {
        let Some((lo, hi)) = self.projection().bounds_for(ids) else {
            self.message = "Selection has no visible geometry".into();
            return;
        };
        let size = self.bounds.get().size;
        let extent = hi - lo;
        let scale = (0.72
            * (size.width / extent.x.max(0.01)).min(size.height / extent.y.max(0.01)))
        .clamp(0.01, 256.);
        self.camera = Camera {
            scale,
            offset: (lo + hi) * (-scale / 2.),
        };
        self.cycle = None;
        self.message.clear();
    }
}
