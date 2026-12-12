use super::*;
use crate::compound::Layer;
use gpui_kit::Div;

impl Layers {
    pub(super) fn assembly(&self, k: usize, id: u64, cx: &Context<Self>) -> Div {
        let project = &self.view.read(cx).editor.plan.project;
        let t = &project.wall_types[k];
        let expanded = self.assembly == Some(id);
        let mut panel = div().flex().flex_col().gap_1().mt_1().child(
            Button::new("assembly")
                .small()
                .label(format!(
                    "{} layer{} · {} mm  {}",
                    1 + t.layers.len(),
                    if t.layers.is_empty() { "" } else { "s" },
                    t.width,
                    if expanded { "▴" } else { "▾" }
                ))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.assembly = (!expanded).then_some(id);
                    this.view.read(cx).focus_handle(cx).focus(window, cx);
                    cx.notify();
                })),
        );
        if !expanded {
            return panel;
        }
        panel = panel
            .child(format!("Core · {} mm", t.core()))
            .child("From core outward · 5 mm steps");
        let button = |index: usize, action: &'static str, label: String, disabled: bool| {
            Button::new(format!("layer-{index}-{action}"))
                .small()
                .label(label)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.editor.edit(|p| {
                            let count = p.project.materials.len();
                            p.project.change_layers(k, |layers| match action {
                                "left" | "right" => layers.push(Layer {
                                    left: action == "left",
                                    width: 10,
                                    material: None,
                                }),
                                "less" => layers[index].width -= 5,
                                "more" => layers[index].width += 5,
                                "remove" => {
                                    layers.remove(index);
                                }
                                "side" => layers[index].left = !layers[index].left,
                                "material" => {
                                    let next = layers[index].material.map_or(0, |i| i + 1);
                                    layers[index].material = (next < count).then_some(next);
                                }
                                _ => unreachable!(),
                            });
                        });
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    });
                }))
        };
        for (i, layer) in t.layers.iter().enumerate() {
            let name = layer
                .material
                .map_or("Unassigned", |m| project.materials[m].name.as_str());
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded_md()
                    .p_1()
                    .bg(cx.theme().secondary)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(button(
                                i,
                                "side",
                                if layer.left {
                                    "Left".into()
                                } else {
                                    "Right".into()
                                },
                                false,
                            ))
                            .child(button(i, "less", "−".into(), layer.width <= 5))
                            .child(format!("{} mm", layer.width))
                            .child(button(i, "more", "+".into(), t.width > 995))
                            .child(button(i, "remove", "×".into(), false)),
                    )
                    .child(button(
                        i,
                        "material",
                        format!("{name}  ↻"),
                        project.materials.is_empty(),
                    )),
            );
        }
        panel.child(
            div()
                .flex()
                .gap_1()
                .child(button(0, "left", "+ Left".into(), t.width > 990))
                .child(button(0, "right", "+ Right".into(), t.width > 990)),
        )
    }
}
