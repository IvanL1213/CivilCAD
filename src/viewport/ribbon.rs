use super::*;
use rune::{
    Cursor, Cx, El, Key, KeyEvent, Phase, PointerButton, TextEdit, TextStyle, Tx, col, el, row,
    text, text_input,
};
mod controls;
use controls::*;
mod flights;
mod footings;
mod icons;
mod metadata;
mod multi;
mod named;
mod pdf;
mod project;
mod properties;
mod review;
mod roofs;
mod rooms;
mod sets;
mod structure;
use project::*;
use properties::*;
use rooms::*;

#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Tab {
    #[default]
    Draw,
    Structure,
    Modify,
    Materials,
    Annotate,
    Levels,
    Rooms,
    View,
    Export,
}
use Tab::*;
const TABS: [Tab; 9] = [
    Draw, Structure, Modify, Materials, Annotate, Levels, Rooms, View, Export,
];
#[derive(Default)]
pub(super) struct Ribbon {
    tab: Tab,
    railing_for: Option<u64>,
    pub(super) show_locks: bool,
    pub(super) align_preference: align::Preference,
    opening: Option<u64>,
    form: Option<Form>,
    metadata: metadata::Draft,
    view_options: named::Options,
    first: TextEdit,
    second: TextEdit,
    search: TextEdit,
    column_sort: (usize, bool),
    side: usize,
    pub(super) annotation_index: usize,
    csv_index: usize,
    sheet_index: usize,
    sheet_set: Option<u64>,
    separate_files: bool,
    set_pages: Vec<crate::sheets::sets::Page>,
    print_order: Option<Vec<u64>>,
    section_index: usize,
    layer_index: usize,
    quantity_index: usize,
    unresolved_index: usize,
}
const HEADER: f32 = 42.;
const RIBBON: f32 = 84.;
const STATUS: f32 = 28.;
const FOOTER: f32 = 35.;
const INK: u32 = 0xededed;
const MUTED: u32 = 0xacacac;
const WHITE: u32 = 0xffffff;
const PANEL: u32 = 0x1b1b1b;
fn caption(s: impl Into<String>, sz: f32, c: u32) -> El {
    text(s.into()).font(TextStyle::new(sz, 500.)).color(rgb(c))
}
fn line() -> El {
    row().center_y().gap(4.)
}
fn strip(key: impl Into<String>) -> El {
    row()
        .key(key.into())
        .center_y()
        .scroll_x()
        .scroll_x_wheel(true)
        .scroll_edge_fade(8.)
}
fn group(title: impl Into<String>, content: El) -> El {
    line()
        .child(
            col()
                .center()
                .px(12.)
                .gap(4.)
                .child(line().h(52.).child(content))
                .child(caption(title, 11., MUTED)),
        )
        .child(el().size(1., 56.).fill(rgb(0x393939)))
}
fn button(label: impl Into<String>, active: bool, enabled: bool) -> El {
    let name = label.into();
    let b = el()
        .role("button")
        .label(name.clone())
        .h(29.)
        .px(9.)
        .radius(5.)
        .center()
        .fill(rgb(if active { 0xffffff } else { 0x2c2c2c }))
        .child(caption(
            name,
            13.,
            if !enabled {
                0x828282
            } else if active {
                0x090909
            } else {
                INK
            },
        ));
    if enabled {
        b.focusable(true)
            .cursor(Cursor::Pointer)
            .hover(rgb(if active { 0xdddddd } else { 0x464646 }))
    } else {
        b.disabled(true)
    }
}
fn action(label: impl Into<String>, f: impl Fn(&mut Viewport) + 'static) -> El {
    button(label, false, true).on_press(f)
}
fn tool_button(key: &str, label: &str, active: bool, enabled: bool) -> El {
    let Some(icon) = icons::symbol(key) else {
        return button(label, active, enabled);
    };
    let ink = if !enabled {
        0x808080
    } else if active {
        0x101010
    } else {
        INK
    };
    let b = col()
        .role("button")
        .label(label.to_owned())
        .center()
        .min_w(64.)
        .px(9.)
        .h(51.)
        .gap(3.)
        .radius(5.)
        .fill(rgb(if active { WHITE } else { PANEL }))
        .child(rune::icon(icon, 21.).color(rgb(ink)))
        .child(caption(label, 12., ink));
    if enabled {
        b.focusable(true)
            .cursor(Cursor::Pointer)
            .hover(rgb(if active { 0xdddddd } else { 0x333333 }))
    } else {
        b.disabled(true)
    }
}
fn cmd(v: &Viewport, key: &'static str, label: &'static str) -> El {
    let needs_wall = matches!(
        key,
        "door"
            | "window"
            | "m"
            | "c"
            | "r"
            | "l"
            | "x"
            | "j"
            | "t"
            | "p"
            | "delete"
            | "dimension-wall"
    );
    let column_action = v.editor.plan.column.is_some() && matches!(key, "m" | "c" | "r" | "delete");
    let enabled = (!needs_wall
        || v.editor.plan.selected.is_some()
        || column_action
        || v.selected_pad()
            .is_some_and(|f| key == "c" || key == "m" && f.host.is_none())
        || key == "delete"
            && (!v.multi.is_empty()
                || v.stair_id.is_some()
                || v.roof_id.is_some()
                || v.slab_selected
                || v.editor.plan.beam.is_some()
                || v.editor.plan.footing.is_some()))
        && match key {
            "view-3d" | "window-3d" => v.in_axon(),
            "sheet-set" => v.active_set().is_some_and(|set| !set.pages.is_empty()),
            "views-3d" => !v.print_views().is_empty(),
            "section" => v.cut.is_some(),
            "sections" => !v.editor.plan.project.sections.is_empty(),
            _ => true,
        };
    let active = matches!(
        (key, v.tool),
        ("v", Tool::Select)
            | ("w", Tool::Wall)
            | ("c", Tool::PadTransform { copy: true })
            | ("m", Tool::PadTransform { copy: false })
            | ("footing", Tool::Footing)
            | ("b", Tool::Beam(_))
            | ("k", Tool::Column(Placement::New))
            | ("m", Tool::Column(Placement::Move))
            | ("c", Tool::Column(Placement::Copy))
            | ("door", Tool::Place(Opening::Door))
            | ("window", Tool::Place(Opening::Window))
            | ("m", Tool::Move)
            | ("c", Tool::Copy)
            | ("r", Tool::Resize)
            | ("a", Tool::Align(_))
            | ("t", Tool::Trim(_))
            | ("x", Tool::Split)
            | ("j", Tool::Join)
            | ("l", Tool::Length)
            | ("p", Tool::Offset { .. })
            | ("g", Tool::Grid(..))
            | ("d", Tool::Measure)
            | ("rooms", Tool::Rooms)
            | ("schedule", Tool::Schedule)
    ) || key == "o" && v.ortho
        || key == "3" && v.tool == Tool::Preview && v.cut.is_none() && v.direction.is_none();
    tool_button(key, label, active, enabled)
        .key(format!("cmd-{key}"))
        .on_press(move |s: &mut Viewport| s.command(key))
}
fn commands(v: &Viewport, items: &[(&'static str, &'static str)]) -> El {
    items
        .iter()
        .fold(line(), |r, &(k, n)| r.child(cmd(v, k, n)))
}
fn tools(v: &Viewport) -> El {
    let r = strip(format!(
        "tools-{}-{:?}-{}-{}",
        match v.tool {
            Tool::Measure if v.wall_references.is_some() => "wall-references",
            Tool::Stair => "stair",
            Tool::Roof => "roof",
            Tool::Chain { .. } => "chain",
            Tool::Spacing { .. } => "spacing",
            Tool::Equalize { .. } => "equalize",
            Tool::Schedule => "rooms",
            Tool::PadBatch { .. } => "pad-targets",
            Tool::Footing => "footing",
            Tool::Review => "review",
            Tool::ColumnSchedule => "columns",
            Tool::Preview if v.direction.is_none() && v.cut.is_none() => "axon",
            Tool::Preview => "elevation",
            _ => "plan",
        },
        v.ui.tab,
        v.closing,
        v.ui.form.is_some()
    ))
    .w_full()
    .h(RIBBON)
    .fill(rgb(PANEL));
    if v.closing {
        return r
            .child(caption("   Unsaved changes", 14., INK))
            .child(button("Save and close", true, true).on_press(
                |s: &mut Viewport, tx: &mut Tx| {
                    s.command("s");
                    if s.request_close() {
                        tx.quit()
                    }
                },
            ))
            .child(
                button("Discard and close", false, true)
                    .on_press(|_: &mut Viewport, tx: &mut Tx| tx.quit()),
            )
            .child(action("Cancel", |s| s.closing = false));
    }
    if let Some(form) = v.ui.form {
        return form.controls(v, r);
    }
    if v.tool == Tool::Stair {
        return flights::tools(v, r);
    }
    if v.tool == Tool::Roof {
        return roofs::tools(v, r);
    }
    if v.measuring()
        && let Some(mode) = v.wall_references
    {
        use WallReferences::*;
        let modes = [Overall, Centres, Edges];
        let choices = picker(
            "wall-references",
            vec![
                "Overall length".into(),
                "Opening centres".into(),
                "Opening edges".into(),
            ],
            modes.iter().position(|x| *x == mode),
            "References",
            move |s, i| s.wall_references = Some(modes[i]),
        );
        return r.child(group(
            "Dimension wall",
            line()
                .gap(6.)
                .child(choices)
                .child(action("Cancel", Viewport::cancel).key("cancel-wall-dimension")),
        ));
    }
    if let Tool::Chain { placing } = v.tool {
        let count = v.chain.len();
        let mut controls = line().child(caption(format!("{count} references"), 13., INK));
        if !placing {
            controls = controls.child(
                button("Place · Enter", count >= 2, count >= 2)
                    .key("place-chain")
                    .on_press(|s: &mut Viewport| s.command("enter")),
            );
        }
        controls = controls
            .child(
                button(
                    if placing {
                        "Resume picking"
                    } else {
                        "Remove last"
                    },
                    false,
                    count > 0,
                )
                .key("chain-back")
                .on_press(|s: &mut Viewport| s.command("backspace")),
            )
            .child(action("Cancel", Viewport::cancel).key("chain-cancel"));
        return r.child(group("Aligned dimension chain", controls));
    }
    if let Tool::Equalize { dim, .. } = v.tool {
        let p = &v.editor.plan;
        let mut controls =
            line().child(action("Back", |s| s.key_down("backspace")).key("equal-back"));
        if let Some(preview) = p.project.equal_gaps(p.level, dim) {
            let n = preview.ids.len();
            controls = controls
                .child(caption(format!("{n} gaps × {} mm", preview.mm), 13., INK))
                .child(action("Apply", |s| s.apply_equal_gaps(GapMode::Once)).key("apply-spacing"))
                .child(
                    action("Keep equal", |s| s.apply_equal_gaps(GapMode::Equal)).key("keep-equal"),
                )
                .child(
                    action(
                        if n == 2 {
                            "Apply & lock both"
                        } else {
                            "Apply & lock all"
                        },
                        |s| s.apply_equal_gaps(GapMode::Lock),
                    )
                    .key("lock-equal-gaps"),
                );
        }
        return r.child(group(
            "Equal gaps · outer references stay fixed",
            controls.child(action("Cancel", Viewport::cancel)),
        ));
    }
    if let Tool::Spacing { dim, moving } = v.tool {
        let ready = v.typed_walls().is_ok();
        let plan = &v.editor.plan;
        let floor = &plan.project.levels[plan.level];
        let mut controls = line();
        if let Some(g) = floor.equality(dim.id) {
            let id = dim.id;
            let labels = g
                .references(floor)
                .unwrap_or_default()
                .iter()
                .map(|a| format!("Anchor · {}", a.label()))
                .collect();
            controls = controls
                .child(caption(format!("EQ · {} gaps", g.spans.len()), 13., INK))
                .child(picker(
                    "eq-anchor",
                    labels,
                    Some(g.anchor),
                    "Anchor",
                    move |s, i| {
                        s.editor.edit(|p| {
                            if let Some(group) = p.project.levels[p.level]
                                .equalities
                                .iter_mut()
                                .find(|g| g.spans.contains(&id))
                                && i <= group.spans.len()
                            {
                                group.anchor = i;
                            }
                        });
                    },
                ));
        } else if dim.half_wall() {
            controls = controls.child(caption("Half length · Wall start stays fixed", 13., INK));
        } else {
            controls = controls.child(caption(
                format!(
                    "Move {}   ·   {} mm",
                    dim.anchors[moving].label(),
                    if v.distance_input.is_empty() {
                        "…"
                    } else {
                        &v.distance_input
                    }
                ),
                13.,
                INK,
            ));
            if dim.anchors[1 - moving].host().is_some() {
                controls = controls.child(
                    action("Switch side · F", move |s| s.change_side(dim, 1 - moving))
                        .key("spacing-side"),
                );
            }
        }
        if let Some(preview) = plan.project.equal_gaps(plan.level, dim) {
            let label = format!("Equal gaps · {} × {} mm", preview.ids.len(), preview.mm);
            controls = controls.child(
                action(label, move |s| {
                    s.tool = Tool::Equalize {
                        dim,
                        moving,
                        mm: preview.mm,
                    };
                })
                .key("equal-gaps"),
            );
        }
        controls = controls
            .child(
                button("Apply", ready, ready)
                    .key("apply-spacing")
                    .on_press(|s: &mut Viewport| s.key_down("enter")),
            )
            .child(action("Cancel", Viewport::cancel));
        return r.child(group("Set spacing · type whole millimetres", controls));
    }
    match v.ui.tab {
        Structure if matches!(v.tool, Tool::Footing | Tool::PadBatch { .. }) => {
            footings::tools(v, r)
        }
        Structure => structure::tools(v, r),
        Draw => {
            let types = &v.editor.plan.project.wall_types;
            let mut r = r.child(group(
                "Architecture",
                commands(
                    v,
                    &[
                        ("w", "Wall"),
                        ("door", "Door"),
                        ("window", "Window"),
                        ("roof", "Roof"),
                        ("stair", "Stair"),
                    ],
                ),
            ));
            let plan = &v.editor.plan;
            let reference = if plan.project.levels[plan.level].reference.is_some() {
                commands(
                    v,
                    &[("import-dxf", "Replace DXF"), ("remove-dxf", "Remove DXF")],
                )
            } else {
                cmd(v, "import-dxf", "Import DXF")
            };
            r = r.child(group("Reference", reference));
            if !types.is_empty() {
                let labels = std::iter::once("Independent · 200 mm".to_owned())
                    .chain(types.iter().map(|t| format!("{} · {} mm", t.name, t.width)))
                    .collect();
                r = r.child(group(
                    "New wall type",
                    picker(
                        "wall-preset",
                        labels,
                        Some(v.drawing_type.map_or(0, |i| i + 1)),
                        "Wall type",
                        |s, i| {
                            if s.tool != Tool::Wall {
                                s.command("w")
                            }
                            s.drawing_type = i.checked_sub(1);
                        },
                    ),
                ));
            }
            if v.tool == Tool::Wall {
                let options = line()
                    .gap(5.)
                    .child(
                        button("Chain", v.chain_walls, true)
                            .key("wall-chain")
                            .help("Continue drawing from each new wall endpoint")
                            .on_press(|s: &mut Viewport| s.chain_walls = !s.chain_walls),
                    )
                    .child(
                        button("New start", false, v.start.is_some())
                            .key("wall-restart")
                            .help("Discard the pending segment and pick another start point")
                            .on_press(|s: &mut Viewport| s.start = None),
                    );
                r = r.child(group("Wall placement", options).key("wall-placement"));
            }
            if v.editor.plan.selected.is_none()
                && v.tool == Tool::Select
                && !v.editor.walls().is_empty()
            {
                r = r.child(
                    caption("  Select a wall to place a door or window", 13., MUTED)
                        .key("opening-selection-hint"),
                )
            }
            r
        }
        Modify => {
            if matches!(v.tool, Tool::Align(_)) {
                use align::Preference::*;
                let prefs = [Centre, Face, CoreFace, CoreCentre];
                let preference = picker(
                    "align-preference",
                    ["Wall centreline", "Wall face", "Core face", "Core centre"]
                        .map(String::from)
                        .to_vec(),
                    prefs.iter().position(|p| *p == v.ui.align_preference),
                    "Prefer",
                    move |s, i| s.ui.align_preference = prefs[i],
                );
                let mut controls = line().child(preference);
                if let Tool::Align(Some(reference)) = v.tool {
                    if let Some(grid) = reference.grid {
                        controls = controls.child(
                            button(
                                format!("Lock to grid {}", grid.label()),
                                reference.locking,
                                true,
                            )
                            .key("lock-grid")
                            .help("Keep each new target aligned when this grid moves")
                            .on_press(|s: &mut Viewport| {
                                if let Tool::Align(Some(line)) = &mut s.tool {
                                    line.locking = !line.locking;
                                }
                            }),
                        );
                    }
                    controls = controls.child(cmd(v, "a", "New reference"));
                }
                return r.child(group(
                    "Align · wall preference",
                    controls.child(action("Finish", Viewport::cancel).key("finish-align")),
                ));
            }
            let r = r.child(group("Position", cmd(v, "a", "Align")));
            let p = &v.editor.plan;
            let mut r = if p.column.is_some() {
                r.child(group(
                    "Column",
                    commands(
                        v,
                        &[
                            ("m", "Move"),
                            ("c", "Copy"),
                            ("r", "Rotate 90°"),
                            ("delete", "Delete"),
                        ],
                    ),
                ))
            } else if p.footing.is_some() {
                r.child(group(
                    "Footing",
                    commands(v, &[("m", "Move"), ("c", "Copy"), ("delete", "Delete")]),
                ))
            } else if p.beam.is_some() {
                r.child(group("Beam", cmd(v, "delete", "Delete")))
            } else {
                r.child(group(
                    "Transform",
                    commands(
                        v,
                        &[
                            ("m", "Move"),
                            ("c", "Copy"),
                            ("r", "Resize"),
                            ("p", "Offset"),
                        ],
                    ),
                ))
                .child(group(
                    "Geometry",
                    commands(
                        v,
                        &[
                            ("l", "Set length"),
                            ("t", "Trim / extend"),
                            ("x", "Split"),
                            ("j", "Join"),
                            ("delete", "Delete"),
                        ],
                    ),
                ))
            };
            if let Tool::Offset { right, openings } = v.tool {
                for (k, n) in [
                    (
                        "f",
                        if right {
                            "Side · Right"
                        } else {
                            "Side · Left"
                        },
                    ),
                    (
                        "b",
                        if openings {
                            "Openings · On"
                        } else {
                            "Openings · Off"
                        },
                    ),
                    ("enter", "Apply"),
                    ("escape", "Cancel"),
                ] {
                    r = r.child(
                        button(
                            n,
                            false,
                            k != "enter" || v.typed_offset(right, openings).is_ok(),
                        )
                        .on_press(move |s: &mut Viewport| s.key_down(k)),
                    )
                }
            }
            if v.editor.plan.selected.is_none()
                && v.editor.plan.column.is_none()
                && v.editor.plan.beam.is_none()
                && v.editor.plan.footing.is_none()
            {
                r = r.child(caption("  Select an element to edit", 13., MUTED))
            }
            r
        }
        Materials => material_tools(v, r),
        Levels => levels(v, r),
        Annotate => annotations(v, r),
        View => views(v, r),
        Rooms => rooms(v, r),
        Export => {
            let schedules = [
                ("csv", "Walls"),
                ("columns", "Columns"),
                ("beams", "Beams"),
                ("footings", "Footings"),
                ("openings", "Openings"),
                ("materials", "Materials"),
                ("room-csv", "Rooms"),
                ("slabs", "Slabs"),
                ("dim-csv", "Dimensions"),
                ("issues", "Model issues"),
            ];
            let csv = v.ui.csv_index;

            r.child(group(
                "Exchange",
                line()
                    .child(cmd(v, "ifc", "IFC4 model"))
                    .child(cmd(v, "dxf", "DXF plan")),
            ))
            .child(group(
                "Schedule",
                line()
                    .child(picker(
                        "csv-picker",
                        schedules.map(|(_, n)| n.into()).to_vec(),
                        Some(csv),
                        "Schedule",
                        |s, i| s.ui.csv_index = i,
                    ))
                    .child(cmd(v, schedules[csv].0, "Export CSV")),
            ))
            .child(group(
                "Project",
                action("Title block", metadata::open).key("title-block"),
            ))
            .child(pdf::sheets(v))
            .child(caption("  Saves to Downloads", 13., MUTED))
        }
    }
}
pub fn keyboard(v: &mut Viewport, e: &KeyEvent, tx: &mut Tx) -> bool {
    if v.closing || v.ui.form.is_some() {
        if e.key == Key::Escape {
            v.closing = false;
            v.ui.form = None;
            tx.blur()
        }
        return true;
    }
    if v.tool == Tool::Schedule && e.is_command('f') {
        v.ui.tab = Rooms;
        tx.focus("search", false);
        return true;
    }
    if tx.focused() == Some("search") {
        if e.key == Key::Escape {
            tx.blur()
        }
        return true;
    }
    let key = match &e.key {
        Key::Text(t) if t == " " => {
            v.space_held = true;
            return true;
        }
        Key::Text(t) => t.to_lowercase(),
        Key::Command('z') if e.mods.shift => "y".into(),
        Key::Command(c @ ('s' | 'z' | 'y')) => c.to_string(),
        Key::Escape => "escape".into(),
        Key::Enter => "enter".into(),
        Key::Backspace => "backspace".into(),
        Key::Delete => "delete".into(),
        _ => return false,
    };
    // Selection changes resize the drawing when Properties opens or closes.
    // Keep pointer hit testing aligned with its new bounds on the next frame.
    let had_selection = v.selected_id().is_some();
    if v.tool == Tool::Preview {
        tx.instant();
    }
    v.key_down(&key);
    if had_selection != v.selected_id().is_some() {
        tx.instant();
    }
    match v.tool {
        Tool::Wall => v.ui.tab = Draw,
        Tool::Equalize { .. }
        | Tool::Chain { .. }
        | Tool::Measure
        | Tool::Grid(..)
        | Tool::Spacing { .. } => v.ui.tab = Annotate,
        Tool::Offset { .. }
        | Tool::Length
        | Tool::Move
        | Tool::Copy
        | Tool::Resize
        | Tool::Align(_)
        | Tool::Trim(_)
        | Tool::Split
        | Tool::Join => v.ui.tab = Modify,
        _ => {}
    }
    true
}
fn interactive(canvas: El) -> El {
    canvas
        .key("drawing")
        .focusable(true)
        .cursor(Cursor::Crosshair)
        .pointer_buttons([PointerButton::Middle])
        .on_drag(|v: &mut Viewport, d, tx| {
            let at = point(d.x, d.y);
            v.cursor = Some(at);
            match d.phase {
                Phase::Down => {
                    tx.focus("drawing", false);
                    let middle = tx.button() == PointerButton::Middle;
                    if v.tool == Tool::Preview
                        && v.direction.is_none()
                        && v.cut.is_none()
                        && !v.space_held
                        && (!middle || d.press_mods().shift)
                    {
                        if middle {
                            v.begin_orbit()
                        } else if let Some(handle) = v.box_handle(at) {
                            v.drag = Some(handle);
                            v.cycle = None;
                        } else {
                            v.drag = Some(Navigation::PendingPick(
                                at,
                                selection::Mode::from_mods(d.press_mods()),
                            ))
                        }
                    } else if v.space_held || middle {
                        v.cycle = None;
                        v.drag = Some(Navigation::Pan(v.camera.offset))
                    } else {
                        // Keep hit testing and the visible canvas in sync when Properties opens.
                        tx.instant();
                        v.click(at)
                    }
                }
                Phase::Move | Phase::Up => {
                    v.navigate(d.dx, d.dy);
                    if d.phase == Phase::Up {
                        if matches!(
                            v.drag,
                            Some(Navigation::ResizeBox(..) | Navigation::RotateBox(..))
                        ) {
                            v.finish_box();
                        } else if let Some(Navigation::PendingPick(start, mode)) = v.drag {
                            tx.instant();
                            v.pick_3d(start, mode);
                        } else if let Some(Navigation::BoxPick(a, b, mode)) = v.drag {
                            tx.instant();
                            let local = |p| (p - v.camera.origin(v.bounds.get())) / v.camera.scale;
                            let ids = v.projection().boxed(local(a), local(b));
                            v.combine_selection(mode, ids);
                        }
                        v.drag = None
                    }
                }
            }
        })
        .on_hover_change(|v: &mut Viewport, inside, _| {
            if !inside {
                v.cycle = None;
                v.cursor = None
            }
        })
        .on_pointer_move_local(|v: &mut Viewport, p, _| v.move_pointer(point(p.x, p.y)))
        .on_wheel(|v: &mut Viewport, e, _| {
            v.zoom(point(e.x, e.y), (e.dy * 0.004).exp());
            true
        })
        .on_magnify(|v: &mut Viewport, e, _| {
            v.zoom(point(e.x, e.y), 1. + e.delta);
            true
        })
}
fn quick_actions(dirty: bool) -> El {
    let mut actions = line()
        .child(
            el().key("cmd-v")
                .role("button")
                .label("Select")
                .help("Select · V or Esc")
                .size(32., 32.)
                .center()
                .radius(5.)
                .hover(rgb(0x333333))
                .cursor(Cursor::Pointer)
                .child(rune::icon(icons::symbol("v").unwrap(), 18.).color(rgb(INK)))
                .on_press(|s: &mut Viewport| s.cancel()),
        )
        .child(el().size(1., 18.).fill(rgb(0x393939)));
    for (key, name) in [("z", "Undo"), ("y", "Redo"), ("s", "Save")] {
        let mut b = el()
            .key(format!("cmd-{key}"))
            .role("button")
            .label(name)
            .help(name)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .size(32., 32.)
            .radius(5.)
            .center()
            .hover(rgb(0x333333))
            .child(rune::icon(icons::symbol(key).unwrap(), 18.).color(rgb(INK)))
            .on_press(move |s: &mut Viewport, tx: &mut Tx| {
                tx.instant();
                s.command(key)
            });
        if dirty && key == "s" {
            b = b.child(
                el().size(6., 6.)
                    .radius(3.)
                    .absolute(24., 2.)
                    .fill(rgb(WHITE)),
            )
        }
        actions = actions.child(b);
    }
    actions
}
pub fn view(v: &Viewport, cx: &mut Cx<Viewport>) -> El {
    cx.focus_ring(1., 1., rgb(INK));
    let (w, h) = cx.window_size();
    let compact = w < 920.;
    let dirty = v.saved.as_ref() != Some(&v.editor.plan.project);
    let mut tabs = strip("tabs").grow(1.).shrink().h(HEADER);
    for tab in TABS {
        let active = v.ui.tab == tab;
        tabs = tabs.child(
            el().key(format!("tab-{tab:?}"))
                .role("button")
                .label(format!("{tab:?}"))
                .focusable(true)
                .h(HEADER)
                .px(if compact { 6. } else { 11. })
                .center()
                .cursor(Cursor::Pointer)
                .hover(rgb(0x292929))
                .fill(rgb(if active { PANEL } else { 0x101010 }))
                .child(caption(
                    format!("{tab:?}"),
                    13.,
                    if active { WHITE } else { INK },
                ))
                .child(
                    el().h(2.)
                        .w_full()
                        .absolute(0., HEADER - 2.)
                        .fill(rgb(if active { WHITE } else { 0x101010 })),
                )
                .on_press(move |s: &mut Viewport| {
                    s.ui.tab = tab;
                    s.ui.form = None;
                }),
        )
    }
    let header = line()
        .h(HEADER)
        .px(12.)
        .child(caption("CivilCAD   ", 16., WHITE))
        .child(tabs)
        .child(quick_actions(dirty));
    let sidebar = inspector(v);
    let drawing_width = if sidebar.is_some() { w - 270. } else { w };
    let (body, hint, coords) = if matches!(v.ui.form, Some(Form::SheetSet(_))) && !v.closing {
        sets::table(v)
    } else if matches!(v.ui.form, Some(Form::Metadata)) && !v.closing {
        metadata::table(v)
    } else if v.tool == Tool::Schedule && !v.closing && v.ui.form.is_none() {
        table(v)
    } else if v.tool == Tool::ColumnSchedule && !v.closing && v.ui.form.is_none() {
        structure::table(v)
    } else if v.tool == Tool::Review && !v.closing && v.ui.form.is_none() {
        review::table(v)
    } else {
        v.bounds.set(Bounds {
            origin: Point::ZERO,
            size: size(drawing_width, h - HEADER - RIBBON - STATUS - FOOTER),
        });
        let (canvas, hint, coords) = v.scene();
        (
            if v.closing || v.ui.form.is_some() {
                canvas
            } else {
                interactive(canvas)
            },
            hint,
            coords,
        )
    };
    let p = &v.editor.plan;
    let l = &p.project.levels[p.level];
    let level_label = if let Some(i) = v.reference_level().filter(|_| {
        !matches!(
            v.tool,
            Tool::Schedule | Tool::ColumnSchedule | Tool::Preview | Tool::Review
        )
    }) {
        format!(
            "{}   {}   ·   Underlay: {}",
            l.title(p.level),
            l.label(),
            p.project.levels[i].title(i)
        )
    } else {
        format!("{}   {}", l.title(p.level), l.label())
    };
    let hint = match v.ui.form {
        Some(Form::Formula(_)) => {
            "Enter a label pattern or choose a preset · Apply aligns the row · Esc to cancel".into()
        }
        Some(Form::BeamEnds(_) | Form::BoxLimits(_) | Form::BoxAngle) if !v.message.is_empty() => {
            v.message.clone()
        }
        Some(Form::BoxAngle) => {
            "Counterclockwise from project X · Enter 0 to reset · Esc to cancel".into()
        }
        Some(Form::BoxLimits(0 | 1)) if v.section_box.is_some_and(|b| b.angle != 0.) => format!(
            "Box axes at {:.2}° from project X · Distances from project origin · Rounded to 1 mm",
            v.section_box.unwrap().angle
        ),
        Some(Form::BoxLimits(_)) => {
            "World coordinates in metres · Rounded to 1 mm · Esc to cancel".into()
        }
        Some(Form::BeamEnds(structure::Ends::Defaults)) => {
            "Applies to new beams in this session · Enter values in mm · Esc to cancel".into()
        }
        Some(Form::BeamEnds(structure::Ends::Selection)) => {
            "Leave blank to keep existing values · Flush sets both ends to zero · Esc to cancel"
                .into()
        }
        _ => hint,
    };
    let info = line()
        .h(STATUS)
        .px(14.)
        .gap(16.)
        .child(caption(level_label, 12., WHITE))
        .child(caption(hint, 12., INK).truncate().shrink());
    let mut workspace = row()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(el().w(drawing_width).h_full().clip_rounded(0.).child(body));
    if let Some(sidebar) = sidebar {
        workspace = workspace.child(sidebar)
    }
    let path = v.path.display().to_string();
    let count = if v.tool == Tool::Preview {
        v.selected_ids().len()
    } else {
        0
    };
    let coords = if count > 0 {
        format!("{count} selected")
    } else {
        coords
    };
    let footer = line()
        .h(FOOTER)
        .px(12.)
        .gap(if compact { 6. } else { 12. })
        .child(status_controls(v))
        .child(caption(
            format!("{:.0}%", v.camera.scale / INITIAL_SCALE * 100.),
            12.,
            WHITE,
        ))
        .child(caption(coords, 12., INK).truncate().shrink())
        .child(
            caption(
                if let Some(reason) = v.editor.dimension_error {
                    reason.into()
                } else if v.editor.lock_conflict {
                    "Grid lock blocks edit · Unlock in Properties".into()
                } else if v.message.is_empty() || v.message == "Opened" {
                    v.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                } else {
                    v.message.clone()
                },
                12.,
                MUTED,
            )
            .truncate()
            .grow(1.)
            .shrink()
            .help(format!("{}  {}", v.message, path)),
        )
        .child(
            caption(
                if v.usage.label.is_empty() {
                    "CPU —    RAM —"
                } else {
                    &v.usage.label
                },
                12.,
                MUTED,
            )
            .key("usage")
            .help("CivilCAD process · 100% CPU is one core"),
        );
    col()
        .w_full()
        .h_full()
        .fill(rgb(0x101010))
        .on_key_up(|v: &mut Viewport, e, _| {
            if e.key == Key::Text(" ".into()) {
                v.space_held = false;
                true
            } else {
                false
            }
        })
        .child(if v.closing || v.ui.form.is_some() {
            el().h(HEADER)
                .center()
                .child(caption("CivilCAD", 16., WHITE))
        } else {
            header
        })
        .child(tools(v))
        .child(info)
        .child(workspace)
        .child(footer)
}

impl Ribbon {
    pub(super) fn form_open(&self) -> bool {
        self.form.is_some()
    }
}

#[cfg(test)]
mod tests;

impl Ribbon {
    pub(super) fn active_dimension(&self) -> Option<usize> {
        (self.tab == Annotate).then_some(self.annotation_index)
    }
}
