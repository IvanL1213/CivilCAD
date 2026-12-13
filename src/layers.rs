mod assembly;
mod material;
use crate::model::{Opening, Property};
use crate::viewport::Viewport;
use gpui_kit::AppContext;
use gpui_kit::base::dock::{Panel, PanelEvent};
use gpui_kit::component::Disableable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, dock};
use gpui_kit::component::{
    Sizable,
    button::{Button, ButtonVariants},
};
use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, IntoElement, ParentElement, Render, Styled,
    Window, div,
};
use gpui_kit::{Entity, InteractiveElement, StatefulInteractiveElement};

use crate::rooms::{Assignments, Tag};
struct TagEditor {
    level: usize,
    room: usize,
    number: Entity<InputState>,
    name: Entity<InputState>,
}

pub struct Layers {
    tag_editor: Option<TagEditor>,
    focus: FocusHandle,
    view: Entity<Viewport>,
    expanded: Option<u64>,
    material_menu: Option<(u64, usize, Option<usize>)>,
    material_form: Option<material::Form>,
    takeoff: bool,
    assembly: Option<u64>,
    type_menu: Option<u64>,
    type_input: Option<(Option<usize>, Entity<InputState>)>,
    section_name: Option<(u64, Entity<InputState>)>,
    naming: Option<(usize, Entity<InputState>)>,
}

impl Layers {
    fn apply_section_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, input)) = &self.section_name else {
            return;
        };
        let id = *id;
        let name = input.read(cx).value().trim().to_owned();
        if self
            .view
            .read(cx)
            .editor
            .plan
            .project
            .check_section_name(id, &name)
            .is_err()
        {
            return;
        }
        self.view.update(cx, |v, cx| {
            v.editor.edit(|p| p.project.rename_section(id, &name));
            v.focus_handle(cx).focus(window, cx);
            cx.notify();
        });
        self.section_name = None;
        cx.notify();
    }

    fn remove_tag(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.tag_editor = None;
        self.view.update(cx, |v, cx| {
            v.editor.edit(|p| {
                p.project.levels[p.level].tags.remove(index);
            });
            v.focus_handle(cx).focus(window, cx);
            cx.notify();
        });
    }

    fn finish_name(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((index, input)) = &self.naming else {
            return;
        };
        let index = *index;
        let plan = &self.view.read(cx).editor.plan;
        let text = input.read(cx).value().trim().to_owned();
        if index == plan.level && action != "Cancel" {
            if action == "Apply" && plan.project.check_name(index, &text).is_err() {
                return;
            }
            self.view.update(cx, |v, cx| {
                v.editor
                    .edit(|p| p.project.levels[index].name = (action == "Apply").then_some(text));
                v.fit_preview();
                cx.notify();
            });
        }
        self.naming = None;
        self.view.read(cx).focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    fn edit_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = &self.view.read(cx).editor.plan;
        let index = p.level;
        let current = p.project.levels[index].name.clone().unwrap_or_default();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(current)
                .placeholder("Level name")
        });
        cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.finish_name("Apply", window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        )
        .detach();
        input.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.naming = Some((index, input));
        cx.notify();
    }

    pub fn new(view: Entity<Viewport>, cx: &mut Context<Self>) -> Self {
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        Self {
            focus: cx.focus_handle(),
            view,
            expanded: None,
            section_name: None,
            naming: None,
            material_menu: None,
            material_form: None,
            takeoff: false,
            assembly: None,
            type_menu: None,
            type_input: None,
            tag_editor: None,
        }
    }
}

impl EventEmitter<PanelEvent> for Layers {}

impl Focusable for Layers {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for Layers {
    fn panel_name(&self) -> &'static str {
        "layers"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl dock::Panel for Layers {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Project"
    }
}

impl Render for Layers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = &self.view.read(cx).editor;
        let p = &editor.plan;
        let walls = editor.walls();
        if self.material_menu
            != p.selected.and_then(|i| {
                walls[i]
                    .wall_type
                    .map(|k| (walls[i].id, k, p.project.wall_types[k].material))
            })
        {
            self.material_menu = None;
            self.material_form = None;
        }
        if self.type_menu != p.selected.map(|i| walls[i].id)
            || self.type_input.as_ref().is_some_and(|(kind, _)| {
                kind.is_some() && *kind != p.selected.and_then(|i| walls[i].wall_type)
            })
        {
            self.type_menu = None;
            self.type_input = None;
        }
        let heading = |title: &'static str| {
            div()
                .mt_2()
                .text_color(cx.theme().muted_foreground)
                .child(title)
        };
        let mut panel = div()
            .id("project-scroll")
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .text_xs()
            .child(heading("FLOOR PLANS"));
        let mut levels = div().flex().flex_col().gap_1().mt_2();
        for (i, level) in p.project.levels.iter().enumerate().rev() {
            let button = Button::new(("level", i)).small().label(format!(
                "{}   ·   {}",
                level.title(i),
                level.label()
            ));
            levels = levels.child(
                if i == p.level {
                    button.primary()
                } else {
                    button
                }
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.switch_floor();
                        v.editor.plan.level = i;
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })
                })),
            );
        }
        if self.naming.as_ref().is_some_and(|(i, _)| *i != p.level) {
            self.naming = None;
        }
        if let Some((i, input)) = &self.naming {
            let value = input.read(cx).value();
            let error = p.project.check_name(*i, value.trim()).err();
            levels = levels.child(Input::new(input).small());
            if let Some(error) = error {
                levels = levels.child(div().text_color(cx.theme().muted_foreground).child(error));
            }
            let mut actions = div().flex().gap_1();
            for action in ["Apply", "Reset", "Cancel"] {
                actions = actions.child(
                    Button::new(action)
                        .small()
                        .label(action)
                        .disabled(action == "Apply" && error.is_some())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.finish_name(action, window, cx)
                        })),
                );
            }
            levels = levels.child(actions);
        } else {
            levels = levels.child(
                Button::new("rename-level")
                    .small()
                    .label("Rename level")
                    .on_click(cx.listener(|this, _, window, cx| this.edit_name(window, cx))),
            );
        }
        if let Some(horizontal) = self.view.read(cx).grid_mode() {
            levels = levels.child(heading("REFERENCE GRIDS"));
            let mut axes = div().flex().gap_1();
            for (h, label) in [(false, "Vertical"), (true, "Horizontal")] {
                let button = Button::new(label).small().label(label);
                let button = if horizontal == h {
                    button.primary()
                } else {
                    button
                };
                axes = axes.child(button.on_click(cx.listener(move |this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.begin_grid(h, None);
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })
                })));
            }
            levels = levels.child(axes);
            for (i, &axis) in p.project.grids.iter().enumerate() {
                let mut line = div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().flex_1().child(format!(
                        "{}  {:+.1} m",
                        axis.label(),
                        axis.coordinate as f32 / 10.
                    )));
                for label in ["Move", "Delete"] {
                    line = line.child(Button::new((label, i)).small().label(label).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.view.update(cx, |v, cx| {
                                if label == "Move" {
                                    v.begin_grid(axis.horizontal, Some(axis));
                                } else {
                                    v.editor.edit(|p| p.project.grids.retain(|g| *g != axis));
                                    v.begin_grid(axis.horizontal, None);
                                }
                                v.focus_handle(cx).focus(window, cx);
                                cx.notify();
                            })
                        }),
                    ));
                }
                levels = levels.child(line);
            }
        }
        for section in [false, true] {
            let mut sides = div().flex().gap_1().items_center().child(
                div()
                    .w(gpui_kit::px(55.))
                    .child(if section { "Section" } else { "Elevation" }),
            );
            for (i, side) in crate::elevation::DIRECTIONS.into_iter().enumerate() {
                let button = Button::new((if section { "section" } else { "elevation" }, i))
                    .small()
                    .label(&side.name()[..1]);
                let active = if section {
                    self.view.read(cx).section_side()
                } else {
                    self.view.read(cx).direction
                };
                sides = sides.child(
                    if active == Some(side) {
                        button.primary()
                    } else {
                        button
                    }
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            if section {
                                v.start_section(side);
                            } else {
                                v.show_elevation(side);
                            }
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
                );
            }
            levels = levels.child(sides);
        }
        if let Some(cut) = self.view.read(cx).cut
            && p.project.section_id(cut).is_none()
        {
            levels = levels.child(
                Button::new("keep-section")
                    .small()
                    .label("+ Save section view")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.editor.edit(|p| p.project.save_section(cut));
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        let active_section = self.view.read(cx).cut;
        if self.section_name.as_ref().is_some_and(|(id, _)| {
            !p.project
                .sections
                .iter()
                .any(|s| s.id == *id && Some(s.cut) == active_section)
        }) {
            self.section_name = None;
        }
        for s in &p.project.sections {
            let (id, cut) = (s.id, s.cut);
            let active = active_section == Some(cut);
            let title = s.title();
            let button = Button::new(("saved-section", id)).small().label(title);
            levels = levels.child((if active { button.primary() } else { button }).on_click(
                cx.listener(move |this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.open_section(cut);
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    });
                }),
            ));
            if !active {
                continue;
            }
            levels = levels.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(cut.label()),
            );
            if let Some((_, input)) = &self.section_name {
                let value = input.read(cx).value();
                let validation = p.project.check_section_name(id, value.trim());
                levels = levels.child(Input::new(input).small());
                if let Err(message) = validation {
                    levels = levels.child(message);
                }
                levels = levels.child(
                    div()
                        .flex()
                        .gap_1()
                        .child(
                            Button::new("apply-section-name")
                                .small()
                                .label("Apply")
                                .disabled(validation.is_err())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.apply_section_name(window, cx);
                                })),
                        )
                        .child(
                            Button::new("cancel-section-name")
                                .small()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.section_name = None;
                                    this.view.read(cx).focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })),
                        ),
                );
                continue;
            }
            let initial = s.name.clone().unwrap_or_default();
            levels = levels.child(
                div()
                    .flex()
                    .gap_1()
                    .child(
                        Button::new(("rename-section", id))
                            .small()
                            .label("Rename")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let input = cx.new(|cx| {
                                    InputState::new(window, cx)
                                        .default_value(initial.clone())
                                        .placeholder("Blank uses section number")
                                });
                                cx.subscribe_in(&input, window, |this, _, event, window, cx| {
                                    match event {
                                        InputEvent::PressEnter { .. } => {
                                            this.apply_section_name(window, cx)
                                        }
                                        InputEvent::Change => cx.notify(),
                                        _ => {}
                                    }
                                })
                                .detach();
                                input.update(cx, |s, cx| {
                                    s.focus(window, cx);
                                    s.select_all(window, cx);
                                });
                                this.section_name = Some((id, input));
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(("remove-section", id))
                            .small()
                            .label("Remove")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.editor.edit(|p| p.project.sections.retain(|s| s.id != id));
                                    v.cancel();
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                });
                            })),
                    ),
            );
        }
        if !p.project.sections.is_empty() {
            levels = levels.child(
                Button::new("section-set")
                    .small()
                    .label("Export saved sections · PDF")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("sections");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        let mut actions = div().flex().gap_1();
        for (id, label) in [("add", "+ Level"), ("duplicate", "Copy to top")] {
            actions = actions.child(
                Button::new(id)
                    .small()
                    .label(label)
                    .disabled(!p.project.can_add_level() || (id == "duplicate" && walls.is_empty()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.switch_floor();
                            v.editor.edit(|p| p.add_level(id == "duplicate"));
                            v.fit_preview();
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        levels = levels.child(actions);
        let current = &p.project.levels[p.level];
        let mut elevation = div()
            .flex()
            .justify_between()
            .items_center()
            .py_1()
            .child("Elevation");
        for delta in [-100, 100] {
            if delta > 0 {
                elevation = elevation.child(current.label());
            }
            elevation = elevation.child(
                Button::new(format!("level-{delta}"))
                    .small()
                    .label(if delta > 0 { "+" } else { "−" })
                    .disabled(
                        !p.project
                            .accepts_elevation(p.level, current.elevation_mm + delta),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.editor.edit(|p| p.project.shift(p.level, delta));
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        levels = levels.child(elevation);
        if p.project.can_remove(p.level) {
            levels = levels.child(
                Button::new("remove-empty")
                    .small()
                    .label("Remove empty level")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.switch_floor();
                            v.editor.edit(|p| p.remove_empty_level());
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        let link_button = |index: Option<usize>, linked: bool| {
            let label = match (index, linked) {
                (None, false) => "Extend all to next level",
                (None, true) => "Unlink all wall tops",
                (Some(_), false) => "Extend to next level",
                (Some(_), true) => "Unlink wall top",
            };
            Button::new(label)
                .small()
                .label(label)
                .disabled(!linked && !p.project.can_link(p.level, index))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.editor.edit(|p| p.project.link(p.level, index, !linked));
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })
                }))
        };
        if p.level + 1 < p.project.levels.len() && !walls.is_empty() {
            levels = levels.child(link_button(None, walls.iter().all(|w| w.to_next)));
        }
        let row = |label: &'static str, value: String| {
            div()
                .flex()
                .justify_between()
                .py_1()
                .child(label)
                .child(value)
        };
        let view = self.view.read(cx);
        let rooms = view.rooms();
        let button = Button::new("room-mode").small().label(format!(
            "Rooms  ·  {}   /   {:.2} m²",
            rooms.len(),
            rooms.iter().map(|r| r.area).sum::<f64>()
        ));
        levels = levels.child(
            if view.viewing_rooms() {
                button.primary()
            } else {
                button
            }
            .on_click(cx.listener(|this, _, window, cx| {
                this.view.update(cx, |v, cx| {
                    v.command("rooms");
                    v.focus_handle(cx).focus(window, cx);
                    cx.notify();
                })
            })),
        );
        levels = levels.child(
            Button::new("room-schedule")
                .small()
                .label("Room schedule")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.command("schedule");
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })
                })),
        );
        if !view.viewing_rooms()
            || self
                .tag_editor
                .as_ref()
                .is_some_and(|edit| edit.level != p.level || Some(edit.room) != view.room)
        {
            self.tag_editor = None;
        }
        if view.viewing_rooms() {
            let assigned = Assignments::new(&rooms, &current.tags);
            if let Some(i) = view.room.filter(|i| *i < rooms.len()) {
                let slot = assigned.slots[i];
                let point = rooms[i].label.0;
                levels = levels
                    .child(heading("ROOM DETAILS"))
                    .child(row("Area", format!("{:.2} m²", rooms[i].area)));
                if assigned.conflict[i] {
                    levels = levels.child("Multiple labels in this room. Resolve them below.");
                } else if rooms[i].label.1 <= 0. {
                    levels = levels.child("No interior label point found.");
                } else if let Some(edit) = &self.tag_editor {
                    let tag = Tag {
                        point,
                        number: edit.number.read(cx).value().trim().to_owned(),
                        name: edit.name.read(cx).value().trim().to_owned(),
                    };
                    let mut error = tag.check().err();
                    if current
                        .tags
                        .iter()
                        .enumerate()
                        .any(|(k, t)| Some(k) != slot && t.number.eq_ignore_ascii_case(&tag.number))
                    {
                        error = Some("Number already used on this level");
                    }
                    levels = levels
                        .child(Input::new(&edit.number).small())
                        .child(Input::new(&edit.name).small());
                    if let Some(msg) = error {
                        levels =
                            levels.child(div().text_color(cx.theme().muted_foreground).child(msg));
                    }
                    let mut buttons = div().flex().gap_1();
                    for action in ["Apply", "Cancel"] {
                        let value = tag.clone();
                        buttons = buttons.child(
                            Button::new(format!("room-tag-{action}"))
                                .small()
                                .label(action)
                                .disabled(action == "Apply" && error.is_some())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if action == "Apply" {
                                        this.view.update(cx, |v, cx| {
                                            v.editor.edit(|p| {
                                                let tags = &mut p.project.levels[p.level].tags;
                                                if let Some(j) = slot {
                                                    tags[j] = value.clone();
                                                } else {
                                                    tags.push(value.clone());
                                                }
                                            });
                                            cx.notify();
                                        });
                                    }
                                    this.tag_editor = None;
                                    this.view.read(cx).focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })),
                        );
                    }
                    levels = levels.child(buttons);
                } else {
                    let existing = slot.map(|j| current.tags[j].clone());
                    if let Some(t) = &existing {
                        levels = levels.child(t.title());
                    }
                    let mut controls = div().flex().gap_1();
                    controls = controls.child(
                        Button::new("edit-tag")
                            .small()
                            .label(if existing.is_some() {
                                "Edit room"
                            } else {
                                "Name room"
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let number = cx.new(|cx| {
                                    InputState::new(window, cx)
                                        .default_value(
                                            existing
                                                .as_ref()
                                                .map(|t| t.number.clone())
                                                .unwrap_or_default(),
                                        )
                                        .placeholder("Room number")
                                });
                                let name = cx.new(|cx| {
                                    InputState::new(window, cx)
                                        .default_value(
                                            existing
                                                .as_ref()
                                                .map(|t| t.name.clone())
                                                .unwrap_or_default(),
                                        )
                                        .placeholder("Room name")
                                });
                                for input in [&number, &name] {
                                    cx.subscribe(input, |_, _, _: &InputEvent, cx| cx.notify())
                                        .detach();
                                }
                                number.update(cx, |s, cx| {
                                    s.focus(window, cx);
                                    s.select_all(window, cx);
                                });
                                this.tag_editor = Some(TagEditor {
                                    level: this.view.read(cx).editor.plan.level,
                                    room: i,
                                    number,
                                    name,
                                });
                                cx.notify();
                            })),
                    );
                    if let Some(index) = slot {
                        controls = controls.child(
                            Button::new("clear-tag")
                                .small()
                                .label("Clear")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.remove_tag(index, window, cx);
                                })),
                        );
                    }
                    levels = levels.child(controls);
                }
            }
            if !assigned.unresolved.is_empty() {
                levels = levels
                    .child(heading("ROOMS TO REVIEW"))
                    .child("Select an unnamed room to reassign a label.");
                let destination = view
                    .room
                    .filter(|&i| {
                        i < rooms.len()
                            && !assigned.conflict[i]
                            && assigned.slots[i].is_none()
                            && rooms[i].label.1 > 0.
                    })
                    .map(|i| rooms[i].label.0);
                for j in assigned.unresolved {
                    let mut actions = div().flex().gap_1();
                    if let Some(point) = destination {
                        actions = actions.child(
                            Button::new(("reassign-tag", j))
                                .small()
                                .label("Assign here")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.tag_editor = None;
                                    this.view.update(cx, |v, cx| {
                                        v.editor.edit(|p| {
                                            p.project.levels[p.level].tags[j].point = point
                                        });
                                        v.focus_handle(cx).focus(window, cx);
                                        cx.notify();
                                    });
                                })),
                        );
                    }
                    levels = levels.child(current.tags[j].title()).child(
                        actions.child(
                            Button::new(("remove-tag", j))
                                .small()
                                .label("Remove")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.remove_tag(j, window, cx)
                                })),
                        ),
                    );
                }
            }
        }
        let slab_area = rooms.iter().map(|r| r.area).sum::<f64>();
        if let Some(slab) = &current.slab {
            levels = levels.child(heading("FLOOR SLAB"));
            let mut controls = div()
                .flex()
                .items_center()
                .justify_between()
                .child("Thickness");
            for delta in [-25, 25] {
                if delta > 0 {
                    controls = controls.child(format!("{} mm", slab.thickness_mm));
                }
                let thickness = slab.thickness_mm as i32 + delta;
                controls = controls.child(
                    Button::new(format!("thickness-{delta}"))
                        .small()
                        .label(if delta < 0 { "−" } else { "+" })
                        .disabled(!(50..=1000).contains(&thickness))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.view.update(cx, |v, cx| {
                                v.editor.edit(|p| {
                                    if let Some(s) = &mut p.project.levels[p.level].slab {
                                        s.thickness_mm = thickness as u16;
                                    }
                                });
                                v.focus_handle(cx).focus(window, cx);
                                cx.notify();
                            })
                        })),
                );
            }
            levels = levels.child(controls);
            if rooms.is_empty() {
                levels = levels.child("No closed boundary");
            } else {
                levels = levels.child(row(
                    "Slab volume",
                    format!("{:.3} m³", slab.volume(slab_area)),
                ));
            }
            levels = levels.child(div().flex().gap_1().children(
                [("slabs", "Slab CSV"), ("remove-slab", "Remove")].map(|(key, label)| {
                    Button::new(key).small().label(label).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.view.update(cx, |v, cx| {
                                if key == "slabs" {
                                    v.command(key);
                                } else {
                                    v.editor.edit(|p| p.project.levels[p.level].slab = None);
                                }
                                v.focus_handle(cx).focus(window, cx);
                                cx.notify();
                            })
                        },
                    ))
                }),
            ));
        } else {
            levels = levels.child(
                Button::new("add-slab")
                    .small()
                    .label("+ Slab under all rooms")
                    .disabled(rooms.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.editor.edit(|p| p.project.add_slab(p.level, 200));
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        panel = panel
            .child(levels)
            .child(heading("LEVEL QUANTITIES"))
            .child(
                div()
                    .mt_2()
                    .rounded_md()
                    .p_2()
                    .bg(cx.theme().secondary)
                    .child(row("Walls", walls.len().to_string()))
                    .child(row(
                        "Length",
                        format!("{:.2} m", walls.iter().map(|w| w.length()).sum::<f32>()),
                    ))
                    .child(row(
                        "Gross volume",
                        format!("{:.3} m³", walls.iter().map(|w| w.volume()).sum::<f32>()),
                    ))
                    .child(row(
                        "Net volume",
                        format!(
                            "{:.3} m³",
                            walls.iter().map(|w| w.net_volume()).sum::<f32>()
                        ),
                    )),
            )
            .child(
                Button::new("takeoff")
                    .small()
                    .label(if self.takeoff {
                        "Hide wall materials"
                    } else {
                        "Wall material takeoff"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.takeoff = !this.takeoff;
                        cx.notify();
                    })),
            );
        if self.takeoff {
            let mut summary = div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .child("Net volume · current level");
            for (key, q) in p.project.takeoff(p.level) {
                let material = key.map(|k| &p.project.materials[k]);
                let label = material.map_or("Unassigned", |m| m.name.as_str());
                summary = summary
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(label.to_string()),
                    )
                    .child(row("Walls", format!("{}  ·  {:.3} m³", q.count, q.net)));
                if let Some(d) = material.and_then(|m| m.density) {
                    summary = summary.child(row("Mass", format!("{:.2} kg", q.net * f64::from(d))));
                }
            }
            panel = panel.child(summary).child(
                Button::new("materials")
                    .small()
                    .label("All levels · materials CSV")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("materials");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        });
                    })),
            );
        }
        panel = panel
            .child(heading("EXPORT"))
            .child(
                div().flex().gap_1().py_1().children(
                    [
                        ("csv", "Walls"),
                        ("openings", "Openings"),
                        ("room-csv", "Rooms"),
                    ]
                    .map(|(key, label)| {
                        Button::new(key).small().label(label).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.command(key);
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })
                            },
                        ))
                    }),
                ),
            )
            .child(
                Button::new("plans")
                    .small()
                    .label("Export A3 plans · PDF")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("plans");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            )
            .child(
                Button::new("elevations")
                    .small()
                    .label("Export A3 elevations · PDF")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("elevations");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        if view.cut.is_some() {
            panel = panel.child(
                Button::new("section-pdf")
                    .small()
                    .label("Export A3 section · PDF")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("section");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
        }
        panel = panel.child(heading("PROPERTIES"));
        if view.measuring() {
            panel = panel.child(heading("ALIGNED DIMENSIONS")).child(
                Button::new("dim-csv")
                    .small()
                    .label("Export dimensions · CSV")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("dim-csv");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
            for dim in &current.dimensions {
                let id = dim.id;
                panel = panel.child(row(
                    "Dimension",
                    format!("#{id}   {:.3} m", dim.length(walls).unwrap_or_default()),
                ));
                let mut actions = div().flex().gap_1();
                for label in ["Move", "Flip", "Remove"] {
                    actions = actions.child(
                        Button::new(format!("dim-{id}-{label}"))
                            .small()
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.edit_dimension(id, label);
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })
                            })),
                    );
                }
                panel = panel.child(actions);
                if let Some(index) = dim.wall_index(walls) {
                    panel = panel.child(
                        Button::new(format!("edit-length-{id}"))
                            .small()
                            .label("Set wall length · mm")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.begin_length(index);
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })
                            })),
                    );
                }
            }
        } else if view.viewing_rooms() {
            let labels = Assignments::new(&rooms, &current.tags);
            panel = panel.child(heading("WALL CENTRELINES"));
            for (i, room) in rooms.iter().enumerate() {
                let button = Button::new(("room", i)).small().label(format!(
                    "{}   ·   {:.2} m²",
                    labels.slots[i].map_or_else(
                        || format!("Room {}", i + 1),
                        |j| current.tags[j].number.clone()
                    ),
                    room.area
                ));
                let picked = view.room == Some(i);
                panel = panel.child(div().mt_1().flex().flex_col().child(
                    if picked { button.primary() } else { button }.on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.view.update(cx, |v, cx| {
                                v.room = Some(i);
                                v.focus_handle(cx).focus(window, cx);
                                cx.notify();
                            })
                        },
                    )),
                ));
                if picked {
                    panel = panel.child(row("Perimeter", format!("{:.2} m", room.perimeter())));
                }
            }
        } else if let Some(i) = p.selected {
            let w = &walls[i];
            panel = panel
                .child(row("Wall", format!("#{}", w.id)))
                .child(row("Length", format!("{:.2} m", w.length())))
                .child(row("Angle", format!("{:.1}°", w.angle())));
            let id = w.id;
            let kind = w.wall_type;
            let type_label = kind.map_or_else(
                || "Independent width".to_owned(),
                |k| p.project.wall_types[k].name.clone(),
            );
            panel = panel.child(heading("WALL TYPE")).child(
                Button::new("wall-types")
                    .small()
                    .label(format!("{type_label}  ▾"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.type_input = None;
                        this.material_menu = None;
                        this.material_form = None;
                        this.type_menu = (this.type_menu != Some(id)).then_some(id);
                        this.view.read(cx).focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })),
            );
            if self.type_menu == Some(id) {
                for choice in std::iter::once(None).chain((0..p.project.wall_types.len()).map(Some))
                {
                    if choice == kind {
                        continue;
                    }
                    let label = choice.map_or_else(
                        || "Detach · keep width".to_owned(),
                        |k| {
                            let t = &p.project.wall_types[k];
                            format!("{} · {} mm", t.name, t.width)
                        },
                    );
                    panel = panel.child(
                        Button::new(("choose-type", choice.map_or(0, |k| k + 1)))
                            .small()
                            .label(label)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.editor.edit(|p| p.project.assign_type(p.level, i, choice));
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                });
                                this.type_menu = None;
                                this.type_input = None;
                            })),
                    );
                }
                if let Some((rename, input)) = &self.type_input {
                    let rename = *rename;
                    let name = input.read(cx).value().trim().to_owned();
                    let check = p.project.check_type_name(rename, &name);
                    panel = panel.child(Input::new(input).small());
                    if let Err(reason) = check
                        && !name.is_empty()
                    {
                        panel = panel.child(reason);
                    }
                    panel = panel.child(
                        Button::new("apply-type")
                            .small()
                            .primary()
                            .disabled(check.is_err())
                            .label(if rename.is_some() {
                                "Save name"
                            } else {
                                "Create and assign"
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.editor.edit(|p| {
                                        if let Some(k) = rename {
                                            p.project.wall_types[k].name = name.clone();
                                        } else {
                                            p.project.create_type(p.level, i, name.clone());
                                        }
                                    });
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                });
                                this.type_menu = None;
                                this.type_input = None;
                            })),
                    );
                } else {
                    let mut buttons = div().flex().gap_1();
                    for (action, rename) in [("New type", None), ("Rename", kind)] {
                        if action == "Rename" && kind.is_none() {
                            continue;
                        }
                        let initial = rename
                            .map_or_else(String::new, |k| p.project.wall_types[k].name.clone());
                        buttons =
                            buttons.child(Button::new(action).small().label(action).on_click(
                                cx.listener(move |this, _, window, cx| {
                                    let input = cx.new(|cx| {
                                        InputState::new(window, cx)
                                            .default_value(initial.clone())
                                            .placeholder("Type name")
                                    });
                                    cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify())
                                        .detach();
                                    input.update(cx, |s, cx| {
                                        s.focus(window, cx);
                                        s.select_all(window, cx);
                                    });
                                    this.type_input = Some((rename, input));
                                    cx.notify();
                                }),
                            ));
                    }
                    panel = panel.child(buttons);
                }
            }
            if let Some(k) = kind {
                panel = panel
                    .child(self.material_picker(k, id, cx))
                    .child(self.assembly(k, id, cx));
            }
            let mut modify = div().flex().gap_1().py_1();
            for (key, label) in [("m", "Move"), ("c", "Copy"), ("r", "Resize")] {
                modify = modify.child(Button::new(key).small().label(label).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command(key);
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    },
                )));
            }
            panel = panel.child(
                Button::new("wall-length")
                    .small()
                    .label("Set length · mm   (L)")
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.begin_length(i);
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
            let mut cuts = div().flex().gap_1();
            for (key, label) in [("t", "Trim (T)"), ("x", "Split (X)"), ("j", "Join (J)")] {
                cuts = cuts.child(Button::new(key).small().label(label).on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command(key);
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    },
                )));
            }
            panel = panel.child(cuts);
            panel = panel.child(
                Button::new("parallel-copy")
                    .small()
                    .label("Offset copy · mm   (P)")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("p");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
            panel = panel.child(modify).child(
                Button::new("dim-wall")
                    .small()
                    .label("Dimension wall")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command("dimension-wall");
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
            );
            if kind.is_some() {
                let count = p
                    .project
                    .levels
                    .iter()
                    .flat_map(|l| &l.walls)
                    .filter(|wall| wall.wall_type == kind)
                    .count();
                panel = panel.child(heading("SHARED WIDTH")).child(format!(
                    "Affects {count} wall{}",
                    if count == 1 { "" } else { "s" }
                ));
            }
            let core = kind.map_or(w.width, |k| p.project.wall_types[k].core());
            let extra = w.width - core;
            for (label, value, step) in [("Width", core, 50), ("Height", w.height, 100)] {
                if label == "Height" && w.to_next {
                    panel = panel.child(row("To next level", format!("{} mm", w.height)));
                    continue;
                }
                let mut controls = div().flex().items_center().justify_between().py_1().child(
                    if label == "Width" && extra > 0 {
                        "Core"
                    } else {
                        label
                    },
                );
                for (sign, delta) in [("−", -step), ("+", step)] {
                    if delta > 0 {
                        controls = controls.child(format!("{value} mm"));
                    }
                    controls = controls.child(
                        Button::new(format!("{label}{sign}"))
                            .disabled(
                                label == "Width"
                                    && ((delta < 0 && core <= 50)
                                        || (delta > 0 && w.width >= 1000)),
                            )
                            .small()
                            .label(sign)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.view.update(cx, |v, cx| {
                                    v.editor.edit(|p| {
                                        if let Some(i) = p.selected {
                                            let w = &mut p.project.levels[p.level].walls[i];
                                            if label == "Width" {
                                                let width = (w.width as i32 + delta)
                                                    .clamp(50 + i32::from(extra), 1000)
                                                    as u16;
                                                p.project.set_width(p.level, i, width);
                                            } else {
                                                w.height = (w.height as i32 + delta)
                                                    .clamp(w.minimum_height(), 20000)
                                                    as u16
                                            }
                                        }
                                    });
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })
                            })),
                    );
                }
                panel = panel.child(controls);
            }
            if p.level + 1 < p.project.levels.len() {
                panel = panel.child(link_button(Some(i), w.to_next));
            }
            let mut openings = div().flex().py_1().gap_1();
            for (kind, key, label) in [
                (Opening::Door, "door", "+ Door"),
                (Opening::Window, "window", "+ Window"),
            ] {
                let button = Button::new(key).small().label(label);
                openings = openings.child(
                    if self.view.read(cx).placing(kind) {
                        button.primary()
                    } else {
                        button
                    }
                    .disabled(w.height < 2200 || w.length() * 1000. <= kind.width() as f32)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.view.update(cx, |v, cx| {
                            v.command(key);
                            v.focus_handle(cx).focus(window, cx);
                            cx.notify();
                        })
                    })),
                );
            }
            panel = panel.child(heading("OPENINGS")).child(openings);
            for ins in &w.inserts {
                let id = ins.id;
                let expanded = self.expanded == Some(id);
                let toggle = Button::new(format!("edit-{id}"))
                    .small()
                    .label(format!(
                        "{}  {:?} #{id}   ·   {} mm",
                        if expanded { "▾" } else { "▸" },
                        ins.kind,
                        ins.offset
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.expanded = (!expanded).then_some(id);
                        cx.notify();
                    }));
                panel = panel.child(div().mt_1().flex().flex_col().child(toggle));
                if !expanded {
                    continue;
                }
                let mut details = div().bg(cx.theme().secondary).p_1().rounded_md();
                for (field, value) in [
                    (Property::Offset, ins.offset),
                    (Property::Width, ins.width),
                    (Property::Height, ins.height),
                    (Property::Sill, ins.sill),
                ] {
                    if field == Property::Sill && ins.kind == Opening::Door {
                        continue;
                    }
                    let mut controls = div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .py_1()
                        .child(format!("{field:?}"));
                    for delta in [-100, 100] {
                        if delta > 0 {
                            controls = controls.child(format!("{value} mm"));
                        }
                        controls = controls.child(
                            Button::new(format!("edit-{id}-{field:?}-{delta}"))
                                .small()
                                .label(if delta < 0 { "−" } else { "+" })
                                .disabled(!w.fits(&ins.changed(field, delta)))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.view.update(cx, |v, cx| {
                                        v.editor.edit(|p| {
                                            if let Some(i) = p.selected {
                                                p.project.levels[p.level].walls[i]
                                                    .adjust(id, field, delta);
                                            }
                                        });
                                        v.focus_handle(cx).focus(window, cx);
                                        cx.notify();
                                    })
                                })),
                        );
                    }
                    details = details.child(controls);
                }
                if ins.kind == Opening::Door {
                    let mut direction = div().flex().gap_1().py_1();
                    for (hinge, label) in [(true, "Flip hinge"), (false, "Flip swing")] {
                        direction = direction.child(
                            Button::new(format!("flip-{id}-{hinge}"))
                                .small()
                                .label(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.view.update(cx, |v, cx| {
                                        v.editor.edit(|p| {
                                            if let Some(i) = p.selected {
                                                if let Some(o) = p.project.levels[p.level].walls[i]
                                                    .inserts
                                                    .iter_mut()
                                                    .find(|o| o.id == id)
                                                {
                                                    if hinge {
                                                        o.hinge_at_end = !o.hinge_at_end;
                                                    } else {
                                                        o.swing_left = !o.swing_left;
                                                    }
                                                }
                                            }
                                        });
                                        v.focus_handle(cx).focus(window, cx);
                                        cx.notify();
                                    })
                                })),
                        );
                    }
                    details = details.child(direction);
                }
                panel = panel.child(
                    details.child(
                        Button::new(format!("remove-{id}"))
                            .small()
                            .label("Remove opening")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.expanded = None;
                                this.view.update(cx, |v, cx| {
                                    v.editor.edit(|p| {
                                        if let Some(i) = p.selected {
                                            p.project.levels[p.level].walls[i]
                                                .inserts
                                                .retain(|o| o.id != id);
                                        }
                                    });
                                    v.focus_handle(cx).focus(window, cx);
                                    cx.notify();
                                })
                            })),
                    ),
                );
            }
            panel = panel.child(Button::new("remove").small().label("Delete wall").on_click(
                cx.listener(|this, _, window, cx| {
                    this.view.update(cx, |v, cx| {
                        v.command("delete");
                        v.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    })
                }),
            ));
        } else {
            panel = panel.child(
                div()
                    .mt_2()
                    .text_color(cx.theme().muted_foreground)
                    .child("Select a wall to edit its width and height."),
            );
        }
        panel
    }
}
