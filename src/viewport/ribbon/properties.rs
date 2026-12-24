use super::*;
use crate::{compound::Layer, model::Property, rooms::Tag};
#[derive(Clone, Copy)]
pub(super) enum Form {
    Metadata,
    Formula(u64),
    BeamEnds(structure::Ends),
    BoxLimits(usize),
    BoxAngle,
    SheetSet(Option<u64>),
    NamedView(Option<u64>),
    Level,
    Type(usize, Option<usize>),
    Material(usize, Option<usize>),
    Room([f64; 2], Option<usize>),
}
pub(super) fn field(edit: &TextEdit, key: &str, name: &str) -> El {
    text_input(edit, rune::tok::type_::BODY)
        .single_line()
        .py(7.)
        .caret_color(rgb(WHITE))
        .selection_color(rgb(0x525252))
        .key(key.to_owned())
        .label(name.to_owned())
        .placeholder(name.to_owned(), rgb(MUTED))
        .color(rgb(INK))
        .fill(rgb(0x111111))
        .border(1., rgb(0x464646))
        .radius(5.)
        .size(185., 32.)
        .px(8.)
}
impl Form {
    pub(super) fn open(self, v: &mut Viewport, a: &str, b: &str) {
        v.ui.form = Some(self);
        v.ui.first = TextEdit::new(a);
        v.ui.second = TextEdit::new(b);
        // The first field is ready to type into, with its old text ready to replace.
        if !matches!(self, Self::Metadata) {
            v.ui.first.set_selection(0, a.len());
            v.ui.first.focused = true;
        }
        v.message.clear()
    }
    fn formula_preview(v: &Viewport, id: u64) -> Result<String, &'static str> {
        let p = &v.editor.plan;
        let l = &p.project.levels[p.level];
        let g = l.equality(id).ok_or("Select an EQ row")?;
        let gap = l
            .dimensions
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| d.length(&l.walls))
            .ok_or("Missing dimension")?;
        g.format(v.ui.first.text.trim(), gap)
    }
    fn apply(self, v: &mut Viewport, assign: bool) -> Result<(), &'static str> {
        let a = v.ui.first.text.trim().to_owned();
        let b = v.ui.second.text.trim().to_owned();
        let p = &v.editor.plan;
        let project = &p.project;
        match self {
            Self::Formula(id) => {
                Self::formula_preview(v, id)?;
                v.editor.edit(|p| {
                    let l = &mut p.project.levels[p.level];
                    if let Some(g) = l.equalities.iter_mut().find(|g| g.spans.contains(&id)) {
                        g.formula = Some(a);
                        if let Some(d) = l.dimensions.iter().copied().find(|d| d.id == id) {
                            l.place_dimension(d);
                        }
                    }
                });
            }
            Self::BoxAngle => {
                let angle = a.parse::<f32>().map_err(|_| "Enter an angle in degrees")?;
                let section = v
                    .section_box
                    .and_then(|s| s.rotated(angle))
                    .ok_or("Invalid angle or box outside the supported range")?;
                v.apply_box(section);
            }
            Self::BoxLimits(axis) => {
                let mut section = v.section_box.ok_or("Section box is closed")?;
                let parse = |value: &str| {
                    value
                        .parse::<f32>()
                        .map(|n| (n * 1000.).round() / 1000.)
                        .map_err(|_| "Enter coordinates in metres")
                };
                section.min[axis] = parse(&a)?;
                section.max[axis] = parse(&b)?;
                if !section.valid() {
                    return Err("Use increasing limits between −20000 and 20000 m");
                }
                v.apply_box(section);
            }
            Self::BeamEnds(target) => target.apply(v, [&a, &b])?,
            Self::Metadata => metadata::apply(v)?,
            Self::SheetSet(id) => v.save_set(id, a)?,
            Self::NamedView(id) => v.save_named(id, a)?,
            Self::Level => {
                if !a.is_empty() {
                    project.check_name(p.level, &a)?
                }
                v.editor
                    .edit(|p| p.project.levels[p.level].name = (!a.is_empty()).then_some(a));
                v.fit_preview()
            }
            Self::Type(i, k) => {
                project.check_type_name(k, &a)?;
                v.editor.edit(|p| {
                    if let Some(k) = k {
                        p.project.wall_types[k].name = a
                    } else {
                        p.project.create_type(p.level, i, a)
                    }
                })
            }
            Self::Material(kind, k) => {
                let m = project.check_material(&a, &b, k)?;
                v.editor.edit(|p| {
                    if let Some(k) = k {
                        p.project.materials[k] = m
                    } else {
                        if assign {
                            p.project.wall_types[kind].material = Some(p.project.materials.len())
                        }
                        p.project.materials.push(m)
                    }
                })
            }
            Self::Room(point, slot) => {
                let tag = Tag {
                    point,
                    number: a,
                    name: b,
                };
                tag.check()?;
                if project.levels[p.level]
                    .tags
                    .iter()
                    .enumerate()
                    .any(|(i, t)| Some(i) != slot && t.number.eq_ignore_ascii_case(&tag.number))
                {
                    return Err("Number already used on this level");
                }
                v.editor.edit(|p| {
                    let tags = &mut p.project.levels[p.level].tags;
                    if let Some(i) = slot {
                        tags[i] = tag
                    } else {
                        tags.push(tag)
                    }
                })
            }
        }
        v.ui.form = None;
        if !matches!(self, Self::BoxLimits(_) | Self::BoxAngle) {
            v.message.clear();
        }
        Ok(())
    }
    fn submit(self, v: &mut Viewport, assign: bool) {
        if let Err(e) = self.apply(v, assign) {
            v.message = e.into()
        }
    }
    fn close(s: &mut Viewport) {
        s.ui.form = None;
        s.message.clear()
    }
    /// Ribbon actions for the editors that use the whole workspace.
    pub(super) fn controls(self, v: &Viewport, r: El) -> El {
        let mut a = line().gap(6.);
        if let Self::SheetSet(id) = self {
            a = a.child(
                field(&v.ui.first, "first", "Set name")
                    .on_edit(|s: &mut Viewport| &mut s.ui.first)
                    .on_submit(move |s: &mut Viewport, _| self.submit(s, true)),
            );
            a = sets::options(id, a);
        }
        r.child(group(
            if matches!(self, Self::Metadata) {
                "Project title block"
            } else {
                "PDF sheet set"
            },
            a.child(self.apply_button("Apply"))
                .child(action("Cancel", Self::close).key("cancel-form")),
        ))
    }
    fn apply_button(self, label: &str) -> El {
        button(label, true, true)
            .key("apply-form")
            .on_press(move |s: &mut Viewport| self.submit(s, true))
    }
    fn labels(self, v: &Viewport) -> (String, &'static str, String, Option<String>) {
        let two = |title: &str, help, a: &str, b: &str| {
            (title.to_owned(), help, a.to_owned(), Some(b.to_owned()))
        };
        let one = |title: &str, help, a: &str| (title.to_owned(), help, a.to_owned(), None);
        match self {
            Self::Formula(_) => one(
                "Equality label",
                "Use {n}, {gap}, {total}, {gap_mm} and {total_mm} where values should appear.",
                "Label pattern",
            ),
            Self::BoxAngle => one(
                "Rotate section box",
                "Counterclockwise from project X. Enter 0 to reset.",
                "Angle in degrees",
            ),
            Self::BoxLimits(axis) => two(
                &format!("Section box · {} limits", ["X", "Y", "Z"][axis]),
                if axis < 2 && v.section_box.is_some_and(|b| b.angle != 0.) {
                    "Metres from the project origin, along the rotated box. Rounded to 1 mm."
                } else {
                    "Project coordinates in metres. Rounded to 1 mm."
                },
                "Minimum",
                "Maximum",
            ),
            Self::BeamEnds(structure::Ends::Defaults) => two(
                "End cutbacks for new beams",
                "Millimetres. Positive leaves a gap, negative extends the beam.",
                "Start",
                "End",
            ),
            Self::BeamEnds(structure::Ends::Selection) => {
                let p = &v.editor.plan;
                let help = "Millimetres. Positive leaves a gap, negative extends the beam. Leave a field blank to keep its value.";
                match p.beam.filter(|_| v.multi.is_empty()) {
                    Some(i) => {
                        let beam = p.project.levels[p.level].beams[i];
                        two(
                            &format!("End cutbacks for B{}", beam.id),
                            help,
                            &format!("Start · C{}", beam.supports[0]),
                            &format!("End · C{}", beam.supports[1]),
                        )
                    }
                    None => two(
                        &format!("End cutbacks for {} beams", v.multi.len()),
                        help,
                        "Start",
                        "End",
                    ),
                }
            }
            Self::NamedView(Some(_)) => one("Edit 3D view", "", "View name"),
            Self::NamedView(None) => one(
                "Save 3D view",
                "Keeps the current camera, level and style.",
                "View name",
            ),
            Self::Level => one(
                "Rename level",
                "Leave blank to go back to the automatic name.",
                "Level name",
            ),
            Self::Type(_, None) => one(
                "New wall type",
                "Starts from this wall and is assigned to it.",
                "Type name",
            ),
            Self::Type(..) => one("Rename wall type", "", "Type name"),
            Self::Material(_, None) => two(
                "New material",
                "",
                "Material name",
                "Density in kg/m³ (optional)",
            ),
            Self::Material(..) => two(
                "Edit material",
                "",
                "Material name",
                "Density in kg/m³ (optional)",
            ),
            Self::Room(_, slot) => two(
                if slot.is_some() {
                    "Edit room label"
                } else {
                    "Name room"
                },
                "",
                "Number",
                "Room name",
            ),
            Self::SheetSet(_) | Self::Metadata => one("", "", ""),
        }
    }
    pub(super) fn dialog(self, v: &Viewport) -> El {
        let (title, help, first, second) = self.labels(v);
        let input = |edit: &TextEdit, key: &str, name: &str| {
            field(edit, key, name)
                .w_full()
                .h(34.)
                // The label is right above, so an empty field looks empty.
                .placeholder("", rgb(MUTED))
        };
        let mut body = col().w_full().gap(14.);
        if !help.is_empty() {
            body = body.child(prose(help, 13., MUTED));
        }
        let has_second = second.is_some();
        body = body.child(detail(
            first.clone(),
            input(&v.ui.first, "first", &first)
                .on_edit(|s: &mut Viewport| &mut s.ui.first)
                .on_submit(move |s: &mut Viewport, tx| {
                    if has_second {
                        tx.focus("second", false)
                    } else {
                        self.submit(s, true)
                    }
                }),
        ));
        if let Some(name) = second {
            body = body.child(detail(
                name.clone(),
                input(&v.ui.second, "second", &name)
                    .on_edit(|s: &mut Viewport| &mut s.ui.second)
                    .on_submit(move |s: &mut Viewport, _| self.submit(s, true)),
            ));
        }
        match self {
            Self::Formula(id) => {
                let preview = Self::formula_preview(v, id).unwrap_or_else(str::to_owned);
                body = body
                    .child(
                        line()
                            .child(
                                action("Metres", |s| {
                                    s.ui.first =
                                        TextEdit::new(crate::dimensions::Equality::DEFAULT_FORMULA)
                                })
                                .key("formula-m"),
                            )
                            .child(
                                action("Millimetres", |s| {
                                    s.ui.first = TextEdit::new("{n} x {gap_mm} = {total_mm} mm")
                                })
                                .key("formula-mm"),
                            ),
                    )
                    .child(detail("Preview", prose(preview, 13., INK)));
            }
            Self::NamedView(id) => {
                body = body.child(named::options(v, id, line().gap(6.)));
            }
            Self::BeamEnds(_) => {
                body = body.child(
                    line().child(
                        action("Flush both ends", |v| {
                            v.ui.first = TextEdit::new("0");
                            v.ui.second = TextEdit::new("0");
                        })
                        .key("flush-ends"),
                    ),
                );
            }
            _ => {}
        }
        body = body.child(shell::problem(&v.message));
        let mut actions = line().w_full().gap(8.);
        if let Self::NamedView(Some(id)) = self {
            actions = actions.child(named::remove(id));
        }
        actions = actions
            .child(el().grow(1.))
            .child(action("Cancel", Self::close).key("cancel-form"));
        if matches!(self, Self::Material(_, None)) {
            actions = actions.child(
                action("Add to library", move |s| self.submit(s, false))
                    .help("Create it without assigning it to this wall type"),
            );
        }
        let apply = match self {
            Self::Material(_, None) | Self::Type(_, None) => "Create and assign",
            Self::NamedView(None) => "Save view",
            Self::Level | Self::Type(..) => "Rename",
            _ => "Apply",
        };
        shell::dialog(
            title,
            body,
            actions.child(self.apply_button(apply)),
            Self::close,
        )
    }
}
/// A value being typed in place of a stepper's reading.
pub(super) struct Typing {
    name: String,
    owner: Option<u64>,
    pub(super) edit: TextEdit,
}
/// Nudge a value with − and +, or click the reading and type it exactly.
pub(super) fn stepper(
    v: &Viewport,
    name: impl Into<String>,
    value: impl Into<String>,
    step: i32,
    valid: impl Fn(i32) -> bool,
    change: impl Fn(&mut Viewport, i32) + Copy + 'static,
) -> El {
    let (name, value) = (name.into(), value.into());
    let owner = v.selected_id();
    let digits = value
        .trim_end_matches(|c: char| !c.is_ascii_digit())
        .to_owned();
    if let (Some(t), Ok(current)) = (
        v.ui.typing
            .as_ref()
            .filter(|t| t.name == name && t.owner == owner),
        digits.parse::<i32>(),
    ) {
        let expected = t.edit.text.clone();
        let delta = expected
            .trim()
            .trim_end_matches("mm")
            .trim_end_matches('°')
            .trim()
            .parse::<i32>()
            .ok()
            .and_then(|n| n.checked_sub(current))
            .filter(|&d| d == 0 || d.unsigned_abs() < 1_000_000 && valid(d));
        // The text was checked against this frame's model, so apply only that text.
        let commit = move |s: &mut Viewport, keep_invalid: bool| {
            let current = s.selected_id() == owner
                && s.ui
                    .typing
                    .as_ref()
                    .is_some_and(|t| t.edit.text == expected);
            match delta.filter(|_| current) {
                Some(d) => {
                    s.ui.typing = None;
                    if d != 0 {
                        change(s, d)
                    }
                }
                None if keep_invalid => {}
                None => s.ui.typing = None,
            }
        };
        let blur = commit.clone();
        return line().child(
            field(&t.edit, "exact-value", &name)
                .size(132., 29.)
                .py(5.)
                .invalid(delta.is_none())
                .border(1., rgb(if delta.is_some() { WHITE } else { 0xffb4a8 }))
                .help(if delta.is_some() {
                    "Enter to apply · Esc to cancel"
                } else {
                    "This value isn't allowed here"
                })
                .on_edit(|s: &mut Viewport| {
                    &mut s
                        .ui
                        .typing
                        .get_or_insert_with(|| Typing {
                            name: String::new(),
                            owner: None,
                            edit: Default::default(),
                        })
                        .edit
                })
                .on_submit(move |s: &mut Viewport, _| commit(s, true))
                .on_focus_change(move |s: &mut Viewport, focused, _| {
                    if !focused {
                        blur(s, false)
                    }
                }),
        );
    }
    let step_button = |d: i32| {
        let label = format!("{} {name}", if d < 0 { "Decrease" } else { "Increase" });
        button(if d < 0 { "−" } else { "+" }, false, valid(d))
            .label(label.clone())
            .help(label)
            .on_press(move |s: &mut Viewport| change(s, d))
    };
    let (less, more) = (step_button(-step), step_button(step));
    let reading = el()
        .key(format!("type-{name}"))
        .role("button")
        .label(format!("{name}, {value}"))
        .help("Click to type an exact value")
        .focusable(true)
        .cursor(Cursor::Text)
        .min_w(74.)
        .h(29.)
        .px(4.)
        .radius(5.)
        .center()
        .fill(rgb(0x101010))
        .border(1., rgb(0x393939))
        .hover(rgb(0x333333))
        .child(caption(value, 13., INK))
        .on_press(move |s: &mut Viewport| {
            let mut edit = TextEdit::new(&digits);
            edit.set_selection(0, digits.len());
            edit.focused = true;
            s.ui.typing = Some(Typing {
                name: name.clone(),
                owner,
                edit,
            });
        });
    line().child(less).child(reading).child(more)
}
pub(super) fn material_tools(v: &Viewport, mut r: El) -> El {
    let p = &v.editor.plan;
    let project = &p.project;

    if let Some(k) = p.selected.and_then(|i| v.editor.walls()[i].wall_type) {
        r = materials(v, k, r)
    } else {
        r = r.child(group(
            "Core material & layers",
            caption("Select a wall with a named type", 13., MUTED),
        ))
    }
    let rows = project.takeoff(p.level);
    if !rows.is_empty() {
        let index = v.ui.quantity_index.min(rows.len() - 1);
        let labels = rows
            .keys()
            .map(|m| {
                m.map_or_else(
                    || "Unassigned".into(),
                    |k| project.materials[k].name.clone(),
                )
            })
            .collect();
        let (k, q) = rows.iter().nth(index).unwrap();
        let mass = k
            .and_then(|m| project.materials[m].density)
            .map_or(String::new(), |d| format!(" · {:.2} kg", q.net * d as f64));
        r = r.child(group(
            format!("{} walls · {:.3} m³{mass}", q.count, q.net),
            picker("takeoff", labels, Some(index), "Material", |s, i| {
                s.ui.quantity_index = i
            }),
        ))
    }
    r
}

pub(super) fn detail(title: impl Into<String>, content: El) -> El {
    col()
        .w_full()
        .gap(6.)
        .child(caption(title, 12., MUTED))
        .child(content)
}

pub(super) fn inspector(v: &Viewport) -> Option<El> {
    if !v.properties_open() {
        return None;
    }
    let panel = col()
        .key("properties")
        .hit()
        .pin(None, Some(0.), Some(0.), Some(0.))
        .w(session::PROPERTIES)
        .padding(14.)
        .gap(14.)
        .fill(rgb(PANEL))
        .scroll(rune::ScrollSpec::default())
        .child(
            line()
                .child(caption("Properties", 16., WHITE).grow(1.))
                .child(
                    button("×", false, true)
                        .on_press(|s: &mut Viewport, tx: &mut Tx| {
                            tx.instant();
                            if s.viewing_rooms() {
                                s.room = None
                            } else if s.tool == Tool::Preview {
                                s.clear_3d_selection()
                            } else {
                                s.cancel()
                            }
                        })
                        .key("close-properties")
                        .label("Close properties")
                        .help("Close properties"),
                ),
        );
    let p = &v.editor.plan;
    if v.viewing_rooms() {
        return v.room.map(|i| room_details(v, panel, i));
    }
    let mut panel = panel;
    if v.multi.is_empty()
        && let Some(id) = v.selected_id()
    {
        for (i, &lock) in p
            .project
            .locks
            .iter()
            .enumerate()
            .filter(|(_, c)| c.target == id)
        {
            panel = panel.child(
                action(format!("Unlock grid {}", lock.grid.label()), move |s| {
                    s.editor.edit(|p| p.project.locks.retain(|c| *c != lock));
                    s.message = "Grid alignment unlocked".into();
                })
                .key(format!("unlock-grid-{i}")),
            );
        }
    }
    let panel = if matches!(v.tool, Tool::Select | Tool::Preview)
        && v.direction.is_none()
        && v.cut.is_none()
        && (!v.multi.is_empty() || v.selected_id().is_some())
    {
        panel.child(
            action("Selection box", Viewport::box_selection)
                .key("selection-box")
                .help("Clip 3D around these elements · drag the square handles to resize"),
        )
    } else {
        panel
    };
    let panel = if v.tool == Tool::Preview
        && v.direction.is_none()
        && v.cut.is_none()
        && (!v.multi.is_empty() || v.selected_id().is_some())
    {
        let mut controls = line();
        if v.visibility.isolated.is_some() {
            controls = controls.child(
                action("End isolation", Viewport::toggle_element_isolation).key("isolate-element"),
            );
        } else {
            controls = controls
                .child(picker(
                    "visibility-scope",
                    vec!["Selection".into(), "Categories".into()],
                    Some(v.category_scope as usize),
                    "Scope",
                    |s, i| s.category_scope = i == 1,
                ))
                .child(action("Isolate", Viewport::toggle_element_isolation).key("isolate-element"))
                .child(button("Hide", false, true).key("hide-elements").on_press(
                    |s: &mut Viewport, tx: &mut Tx| {
                        tx.instant();
                        s.hide_selected()
                    },
                ));
        }
        panel
            .child(
                action("Zoom to selection", Viewport::zoom_to_selection).key("zoom-to-selection"),
            )
            .child(detail("Temporary visibility", controls).key("temporary-visibility"))
    } else {
        panel
    };
    if !v.multi.is_empty() {
        return Some(multi::inspector(v, panel));
    }
    if let Some((s, g)) = v.selected_stair() {
        return Some(flights::details(v, panel, s, g));
    }
    if let Some(r) = v.selected_roof() {
        return Some(roofs::details(v, panel, r));
    }
    if v.slab_selected
        && let Some(slab) = &p.project.levels[p.level].slab
    {
        let area = p.project.slab_area(p.level);
        return Some(
            panel
                .child(detail(
                    format!("Slab {}", slab.id),
                    caption(
                        format!("{area:.2} m²  ·  {:.3} m³", slab.volume(area)),
                        13.,
                        INK,
                    ),
                ))
                .child(detail(
                    "Thickness",
                    rooms::slab_controls(v, slab.thickness_mm as i32),
                )),
        );
    }
    let panel = if v.tool == Tool::Preview && v.selected_id().is_some() {
        panel.child(action("Show in plan", Viewport::show_in_plan).key("show-in-plan"))
    } else {
        panel
    };
    if let Some(i) = p.footing {
        return Some(footings::details(v, i, panel));
    }
    if let Some(i) = p.beam {
        return Some(structure::beam_details(v, i, panel));
    }
    if let Some(c) = v.selected_column() {
        return Some(structure::details(v, c, panel));
    }
    let i = p.selected?;
    let project = &p.project;
    let mut r = panel;
    let w = &v.editor.walls()[i];
    let kind = w.wall_type;
    let core = kind.map_or(w.width, |k| project.wall_types[k].core());
    let extra = w.width - core;
    r = r.child(
        detail(
            format!("Wall {} · {:.1}°", w.id, w.angle()),
            caption(format!("Length  {:.3} m", w.length()), 14., INK),
        )
        .key("wall-length"),
    );
    r = r.child(
        detail(
            if let Some(k) = kind {
                let count = project
                    .levels
                    .iter()
                    .flat_map(|l| &l.walls)
                    .filter(|w| w.wall_type == Some(k))
                    .count();
                format!("Shared core width · {count} walls")
            } else {
                "Width".to_owned()
            },
            stepper(
                v,
                "Width",
                format!("{core} mm"),
                50,
                |d| match d {
                    -50 => core > 50,
                    50 => w.width < 1000,
                    _ => (50 + i32::from(extra)..=1000).contains(&(i32::from(w.width) + d)),
                },
                move |s, d| {
                    s.editor.edit(|p| {
                        let width = (p.project.levels[p.level].walls[i].width as i32 + d)
                            .clamp(50 + extra as i32, 1000);
                        p.project.set_width(p.level, i, width as u16)
                    })
                },
            ),
        )
        .key("wall-width"),
    );
    r = roofs::wall_top(v, i, r);
    if !w.to_next && w.top_roof.is_none() {
        let height = w.height as i32;
        let min = w.minimum_height();
        r = r.child(
            detail(
                "Height",
                stepper(
                    v,
                    "Height",
                    format!("{height} mm"),
                    100,
                    |d| match d {
                        -100 => height > min,
                        100 => height < 20000,
                        _ => (min..=20000).contains(&(height + d)),
                    },
                    move |s, d| {
                        s.editor.edit(|p| {
                            p.project.levels[p.level].walls[i].height =
                                (height + d).clamp(min, 20000) as u16
                        })
                    },
                ),
            )
            .key("wall-height"),
        )
    }
    if w.top_roof.is_none() && p.level + 1 < project.levels.len() {
        r = r.child(detail("Wall top", link(v, Some(i))))
    }
    let mut types = col().w_full().gap(4.).child(action("New type", move |s| {
        Form::Type(i, None).open(s, "", "")
    }));
    if let Some(k) = kind {
        types = types
            .child(action("Rename", move |s| {
                let name = s.editor.plan.project.wall_types[k].name.clone();
                Form::Type(i, Some(k)).open(s, &name, "")
            }))
            .child(action("Detach", move |s| {
                s.editor.edit(|p| p.project.assign_type(p.level, i, None))
            }))
    }
    if !project.wall_types.is_empty() {
        let labels = project
            .wall_types
            .iter()
            .map(|t| format!("{} · {} mm", t.name, t.width))
            .collect();
        types = types.child(picker(
            "wall-type",
            labels,
            kind,
            "Assign type",
            move |s, k| {
                s.editor
                    .edit(|p| p.project.assign_type(p.level, i, Some(k)))
            },
        ))
    }
    r = r.child(detail("Wall type", types).key("wall-type-controls"));
    if !w.inserts.is_empty() {
        let current = w.inserts.iter().position(|o| Some(o.id) == v.ui.opening);
        let labels = w
            .inserts
            .iter()
            .map(|o| format!("{:?} #{} · {} mm", o.kind, o.id, o.offset))
            .collect();
        r = r.child(detail(
            format!("Openings · {}", w.inserts.len()),
            picker(
                "opening-picker",
                labels,
                current,
                "Choose opening",
                move |s, k| s.ui.opening = Some(s.editor.walls()[i].inserts[k].id),
            ),
        ));
    }
    if let Some(ins) = w.inserts.iter().find(|o| Some(o.id) == v.ui.opening) {
        let id = ins.id;
        for (field, value) in [
            (Property::Offset, ins.offset),
            (Property::Width, ins.width),
            (Property::Height, ins.height),
            (Property::Sill, ins.sill),
        ] {
            if field == Property::Sill && ins.kind == Opening::Door {
                continue;
            }
            r = r.child(detail(
                format!("{field:?}"),
                stepper(
                    v,
                    format!("{field:?}"),
                    format!("{value} mm"),
                    100,
                    |d| w.fits(&ins.changed(field, d)),
                    move |s, d| {
                        s.editor
                            .edit(|p| p.project.levels[p.level].walls[i].adjust(id, field, d))
                    },
                ),
            ))
        }
        if ins.kind == Opening::Door {
            for (hinge, name) in [(true, "Flip hinge"), (false, "Flip swing")] {
                r = r.child(action(name, move |s| {
                    s.editor.edit(|p| {
                        if let Some(o) = p.project.levels[p.level].walls[i]
                            .inserts
                            .iter_mut()
                            .find(|o| o.id == id)
                        {
                            if hinge {
                                o.hinge_at_end = !o.hinge_at_end
                            } else {
                                o.swing_left = !o.swing_left
                            }
                        }
                    })
                }))
            }
        }
        r = r.child(
            action("Remove opening", move |s| {
                s.editor.edit(|p| {
                    let floor = &mut p.project.levels[p.level];
                    floor.walls[i].inserts.retain(|o| o.id != id);
                    floor
                        .dimensions
                        .retain(|d| !d.anchors.iter().any(|a| a.opening() == Some(id)));
                })
            })
            .key("remove-opening"),
        )
    }
    r = r.child(
        line()
            .child(action("Move", |s| s.command("m")).key("wall-move"))
            .child(action("Copy", |s| s.command("c")).key("wall-copy"))
            .child(
                action("Delete wall", |s| s.command("delete"))
                    .key("wall-delete")
                    .help("Delete · Undo to restore"),
            ),
    );
    Some(r)
}
fn materials(v: &Viewport, k: usize, mut r: El) -> El {
    let project = &v.editor.plan.project;
    let layer_index = v.ui.layer_index;
    let t = &project.wall_types[k];
    let current = t.material;
    let mut a = line().child(action("New material", move |s| {
        Form::Material(k, None).open(s, "", "")
    }));
    if let Some(m) = current {
        a = a.child(action("Edit", move |s| {
            let mat = s.editor.plan.project.materials[m].clone();
            Form::Material(k, Some(m)).open(
                s,
                &mat.name,
                &mat.density.map_or(String::new(), |d| d.to_string()),
            )
        }))
    }
    let material_names = || {
        std::iter::once("Unassigned".into())
            .chain(project.materials.iter().map(|m| m.name.clone()))
            .collect()
    };
    a = a.child(picker(
        "core-material",
        material_names(),
        Some(current.map_or(0, |i| i + 1)),
        "Core",
        move |s, i| {
            s.editor
                .edit(|p| p.project.wall_types[k].material = i.checked_sub(1))
        },
    ));
    r = r.child(group(format!("{} · Core material", t.name), a));
    let mut add = line();
    for left in [true, false] {
        add = add.child(
            button(
                if left { "+ Left" } else { "+ Right" },
                false,
                t.width <= 990,
            )
            .on_press(move |s: &mut Viewport| {
                s.editor.edit(|p| {
                    p.project.change_layers(k, |l| {
                        l.push(Layer {
                            left,
                            width: 10,
                            material: None,
                        })
                    })
                })
            }),
        )
    }
    r = r.child(group(
        format!("{} layers · {} mm", 1 + t.layers.len(), t.width),
        add,
    ));
    if !t.layers.is_empty() {
        let i = layer_index.min(t.layers.len() - 1);
        let l = &t.layers[i];
        let labels = t
            .layers
            .iter()
            .enumerate()
            .map(|(n, l)| {
                format!(
                    "Finish {} · {}",
                    n + 1,
                    if l.left { "Left" } else { "Right" }
                )
            })
            .collect();
        let a = line()
            .child(picker(
                "finish-picker",
                labels,
                Some(i),
                "Finish",
                |s, i| s.ui.layer_index = i,
            ))
            .child(action("Flip side", move |s| {
                s.editor
                    .edit(|p| p.project.change_layers(k, |ls| ls[i].left = !ls[i].left))
            }))
            .child(stepper(
                v,
                "Finish thickness",
                format!("{} mm", l.width),
                5,
                |d| match d {
                    -5 => l.width > 5,
                    5 => t.width <= 995,
                    _ => {
                        i32::from(l.width) + d >= 5
                            && (50..=1000).contains(&(i32::from(t.width) + d))
                    }
                },
                move |s, d| {
                    s.editor.edit(|p| {
                        p.project
                            .change_layers(k, |ls| ls[i].width = (ls[i].width as i32 + d) as u16)
                    })
                },
            ))
            .child(picker(
                "finish-material",
                material_names(),
                Some(l.material.map_or(0, |m| m + 1)),
                "Material",
                move |s, m| {
                    s.editor.edit(|p| {
                        p.project
                            .change_layers(k, |ls| ls[i].material = m.checked_sub(1))
                    })
                },
            ))
            .child(action("Remove", move |s| {
                s.editor.edit(|p| {
                    p.project.change_layers(k, |ls| {
                        ls.remove(i);
                    })
                })
            }));
        r = r.child(group("Edit finish", a))
    }
    r
}
