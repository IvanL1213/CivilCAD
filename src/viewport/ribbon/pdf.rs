//! Saved-view print order is session state. Refer to views by ID so
//! renaming or removing a view cannot silently substitute another page.
use super::*;
use crate::views::SavedView;

impl Viewport {
    pub(in crate::viewport) fn print_views(&self) -> Vec<&SavedView> {
        let views = &self.editor.plan.project.views;
        if let Some(ids) = &self.ui.print_order {
            ids.iter()
                .filter_map(|id| views.iter().find(|v| v.id == *id))
                .collect()
        } else {
            views.iter().collect()
        }
    }
    pub(in crate::viewport) fn in_axon(&self) -> bool {
        self.tool == Tool::Preview && self.direction.is_none() && self.cut.is_none()
    }
}

pub(super) fn sheets(v: &Viewport) -> El {
    let choices = [
        ("plans", "Plans"),
        ("elevations", "Elevations"),
        ("section", "Current section"),
        ("sections", "Saved sections"),
        ("view-3d", "Current 3D · fit"),
        ("window-3d", "Visible 3D window"),
        ("views-3d", "Saved 3D views"),
        ("sheet-set", "Sheet sets"),
    ];
    let index = v.ui.sheet_index;
    let key = choices[index].0;
    let mut controls = line().child(picker(
        "sheet-picker",
        choices.map(|(_, label)| label.into()).to_vec(),
        Some(index),
        "Sheet set",
        |s, i| s.ui.sheet_index = i,
    ));
    if key == "sheet-set" {
        controls = sets::tools(v, controls);
    } else if key == "views-3d" {
        let views = &v.editor.plan.project.views;
        if views.is_empty() {
            controls = controls.child(caption("Save a 3D view first", 12., MUTED));
        } else {
            let order = v.print_views();
            let mut labels = vec![
                "Select all in project order".into(),
                "Clear selection".into(),
            ];
            for view in views {
                let position = order.iter().position(|item| item.id == view.id);
                labels.push(match position {
                    Some(i) => format!("{}   {}", i + 1, view.name),
                    None => format!("+   {}", view.name),
                });
            }
            controls = controls.child(
                picker(
                    "pdf-views",
                    labels,
                    None,
                    &format!("{} of {} views", order.len(), views.len()),
                    |s, i| {
                        s.ui.print_order = match i {
                            0 => None,
                            1 => Some(vec![]),
                            _ => {
                                let id = s.editor.plan.project.views[i - 2].id;
                                let mut ids =
                                    s.print_views().iter().map(|v| v.id).collect::<Vec<_>>();
                                if ids.contains(&id) {
                                    ids.retain(|old| *old != id);
                                } else {
                                    ids.push(id);
                                }
                                Some(ids)
                            }
                        };
                    },
                )
                .help("Choose views in page order · pick a numbered view to remove it"),
            );
        }
    } else if matches!(key, "view-3d" | "window-3d") && !v.in_axon() {
        controls = controls.child(caption("Open 3D first", 12., MUTED));
    }
    group("A3 sheets", controls.child(cmd(v, key, "Export PDF")))
}
