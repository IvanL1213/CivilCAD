use super::*;
use gpui_kit::Div;

pub(super) struct Form {
    index: Option<usize>,
    name: Entity<InputState>,
    density: Entity<InputState>,
}

impl Layers {
    pub(super) fn material_picker(&self, kind: usize, id: u64, cx: &Context<Self>) -> Div {
        let project = &self.view.read(cx).editor.plan.project;
        let key = project.wall_types[kind].material;
        let label = key.map_or("Unassigned", |k| project.materials[k].name.as_str());
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_1()
            .mt_2()
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("CORE MATERIAL"),
            )
            .child(
                Button::new("material")
                    .small()
                    .label(format!("{label}  ▾"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.material_menu = (this.material_menu != Some((id, kind, key)))
                            .then_some((id, kind, key));
                        this.material_form = None;
                        this.type_menu = None;
                        this.type_input = None;
                        this.view.read(cx).focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })),
            );
        if self.material_menu.is_none() {
            return panel;
        }
        if let Some(form) = &self.material_form {
            let index = form.index;
            let result = project.check_material(
                form.name.read(cx).value().trim(),
                form.density.read(cx).value().trim(),
                index,
            );
            panel = panel
                .child(Input::new(&form.name).small())
                .child("Density · kg/m³ (optional)")
                .child(Input::new(&form.density).small());
            if let Err(reason) = result.as_ref() {
                if !form.name.read(cx).value().is_empty() {
                    panel = panel.child(*reason);
                }
            }
            for assign in [true, false] {
                if !assign && index.is_some() {
                    break;
                }
                let result = result.clone();
                panel = panel.child(
                    Button::new(if assign {
                        "apply-material"
                    } else {
                        "store-material"
                    })
                    .small()
                    .disabled(result.is_err())
                    .label(if index.is_some() {
                        "Update all types"
                    } else if !assign {
                        "Add to library only"
                    } else {
                        "Create and assign"
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let Ok(m) = &result else { return };
                        this.view.update(cx, |v, cx| {
                            v.editor.edit(|p| {
                                let project = &mut p.project;
                                if let Some(k) = index {
                                    project.materials[k] = m.clone();
                                } else {
                                    if assign {
                                        project.wall_types[kind].material =
                                            Some(project.materials.len());
                                    }
                                    project.materials.push(m.clone());
                                }
                            });
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        });
                        this.material_menu = None;
                        this.material_form = None;
                    })),
                );
            }
            return panel;
        }
        panel = panel.child("Applies to all walls of this type");
        for choice in std::iter::once(None).chain((0..project.materials.len()).map(Some)) {
            if choice == key {
                continue;
            }
            let name = choice
                .map_or("Unassigned", |k| project.materials[k].name.as_str())
                .to_owned();
            panel = panel.child(
                Button::new(("choose-material", choice.map_or(0, |k| k + 1)))
                    .small()
                    .label(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.editor
                                .edit(|p| p.project.wall_types[kind].material = choice);
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        });
                        this.material_menu = None;
                    })),
            );
        }
        let mut buttons = div().flex().gap_1();
        for (label, index) in [("New material", None), ("Edit", key)] {
            if label == "Edit" && key.is_none() {
                continue;
            }
            let initial = index.map(|i| project.materials[i].clone());
            buttons = buttons.child(
                Button::new(label)
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let name = cx.new(|cx| {
                            InputState::new(window, cx)
                                .placeholder("Material name")
                                .default_value(
                                    initial.as_ref().map(|m| m.name.clone()).unwrap_or_default(),
                                )
                        });
                        let density = cx.new(|cx| {
                            InputState::new(window, cx)
                                .placeholder("Unknown")
                                .default_value(
                                    initial
                                        .as_ref()
                                        .and_then(|m| m.density)
                                        .map(|d| d.to_string())
                                        .unwrap_or_default(),
                                )
                        });
                        for input in [&name, &density] {
                            cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
                                .detach();
                        }
                        name.update(cx, |s, cx| {
                            s.focus(window, cx);
                            s.select_all(window, cx);
                        });
                        this.material_form = Some(Form {
                            index,
                            name,
                            density,
                        });
                        cx.notify();
                    })),
            );
        }
        panel.child(buttons)
    }
}
