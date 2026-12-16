use super::*;
use crate::views::SavedView;

#[derive(Default)]
pub(super) struct Options {
    pub update: bool,
    pub visibility: bool,
    pub home: bool,
}

impl Viewport {
    fn begin_view_form(&mut self, id: Option<u64>) {
        let project = &self.editor.plan.project;
        let old = project.views.iter().find(|v| Some(v.id) == id);
        let name = old.map(|v| v.name.clone()).unwrap_or_default();
        self.ui.view_options = Options {
            update: id.is_none(),
            visibility: old.is_some_and(|v| !v.hidden.is_empty()),
            home: id.is_some() && project.home_view == id,
        };
        Form::NamedView(id).open(self, &name, "");
    }

    pub(super) fn save_named(&mut self, id: Option<u64>, name: String) -> Result<(), &'static str> {
        let p = &self.editor.plan;
        p.project.check_view_name(id, &name)?;
        let options = &self.ui.view_options;
        let home = options.home;
        let mut view = if let Some(id) = id
            && !options.update
        {
            p.project
                .views
                .iter()
                .find(|v| v.id == id)
                .cloned()
                .ok_or("This view no longer exists")?
        } else {
            let hidden = if options.visibility {
                p.project
                    .element_ids()
                    .into_iter()
                    .filter(|&id| !self.visibility.includes(id))
                    .collect()
            } else {
                Default::default()
            };
            SavedView {
                id: id.unwrap_or_default(),
                name: String::new(),
                level: p.level,
                level_only: self.isolate_floor,
                section_box: self.section_box,
                orientation: self.orientation,
                style: self.visual_style,
                scale: self.camera.scale,
                offset: self.camera.offset.to_array(),
                hidden,
            }
        };
        view.name = name;
        let mut saved = id;
        self.editor.edit(|p| {
            if let Some(id) = id {
                let Some(slot) = p.project.views.iter_mut().find(|v| v.id == id) else {
                    return;
                };
                *slot = view;
            } else {
                saved = Some(p.project.add_view(view));
            }
            if home {
                p.project.home_view = saved;
            } else if p.project.home_view == saved {
                p.project.home_view = None;
            }
        });
        self.named_view = saved;
        Ok(())
    }
    fn restore_named(&mut self, id: u64) {
        let Some(view) = self
            .editor
            .plan
            .project
            .views
            .iter()
            .find(|v| v.id == id)
            .cloned()
        else {
            return;
        };
        self.cancel();
        self.plan_camera = Some(self.camera);
        self.editor.plan.level = view.level;
        self.tool = Tool::Preview;
        self.named_view = Some(id);
        self.orientation = view.orientation;
        self.visual_style = view.style;
        self.isolate_floor = view.level_only;
        self.section_box = view.section_box;
        self.box_handles = false;
        self.camera = Camera {
            scale: view.scale,
            offset: view.offset.into(),
        };
        self.visibility.hidden = view.hidden;
        self.message.clear();
    }
    fn remove_named(&mut self, id: u64) {
        self.editor.edit(|p| {
            p.project.views.retain(|v| v.id != id);
            if p.project.home_view == Some(id) {
                p.project.home_view = None;
            }
        });
        self.named_view = None;
        self.ui.form = None;
        self.message.clear();
    }
}

pub(super) fn tools(v: &Viewport, r: El) -> El {
    let project = &v.editor.plan.project;
    let in_3d = v.tool == Tool::Preview && v.direction.is_none() && v.cut.is_none();
    if !in_3d && project.views.is_empty() {
        return r;
    }
    let mut controls = line();
    if !project.views.is_empty() {
        let current = project
            .views
            .iter()
            .position(|view| Some(view.id) == v.named_view);
        controls = controls.child(picker(
            "named-views",
            project.views.iter().map(|v| v.name.clone()).collect(),
            current,
            "Open view",
            |s, i| {
                let id = s.editor.plan.project.views[i].id;
                s.restore_named(id)
            },
        ));
        if let Some(id) = project.home_view {
            controls = controls.child(
                action("Home", move |s| s.restore_named(id))
                    .key("home-view")
                    .help("Restore the project Home view"),
            );
        }
        if let Some(i) = current {
            let id = project.views[i].id;
            controls = controls.child(
                action("Edit", move |s| s.begin_view_form(Some(id)))
                    .key("edit-view")
                    .help("Rename, update or remove this saved view"),
            );
        }
    }
    if in_3d {
        controls = controls.child(
            action(
                if v.named_view.is_some() {
                    "Save as"
                } else {
                    "Save view"
                },
                |s| s.begin_view_form(None),
            )
            .key("save-view"),
        );
    }
    r.child(group("3D views", controls))
}

pub(super) fn options(v: &Viewport, id: Option<u64>, mut row: El) -> El {
    let opts = &v.ui.view_options;
    if id.is_some() {
        row = row.child(
            button("Update view", opts.update, true)
                .key("update-view")
                .help("Replace the saved camera, level and style with the current settings")
                .on_press(|s: &mut Viewport| s.ui.view_options.update = !s.ui.view_options.update),
        );
    }
    if opts.update && (v.visibility.active() || opts.visibility) {
        row = row.child(
            button("Include visibility", opts.visibility, true)
                .key("view-visibility")
                .help("Remember which existing elements are hidden in this view")
                .on_press(|s: &mut Viewport| {
                    s.ui.view_options.visibility = !s.ui.view_options.visibility
                }),
        );
    }
    row.child(
        button("Set as Home", opts.home, true)
            .key("set-home")
            .on_press(|s: &mut Viewport| s.ui.view_options.home = !s.ui.view_options.home),
    )
}
pub(super) fn remove(id: u64) -> El {
    action("Delete view", move |s| s.remove_named(id))
        .key("delete-view")
        .help("Remove the view from the project · Undo restores it")
}
