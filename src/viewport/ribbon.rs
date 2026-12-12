use super::*;
use rune::{
    Cursor, Cx, El, Key, KeyEvent, Phase, PointerButton, TextEdit, TextStyle, Tx, col, el, row,
    text, text_input,
};
mod footings;
mod icons;
mod project;
mod properties;
mod review;
mod rooms;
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
    opening: Option<u64>,
    form: Option<Form>,
    first: TextEdit,
    second: TextEdit,
    search: TextEdit,
    column_sort: (usize, bool),
}
const HEADER: f32 = 42.;
const RIBBON: f32 = 84.;
const STATUS: f32 = 28.;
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
        || key == "delete" && (v.editor.plan.beam.is_some() || v.editor.plan.footing.is_some()))
        && match key {
            "section" => v.cut.is_some(),
            "sections" => !v.editor.plan.project.sections.is_empty(),
            _ => true,
        };
    let active = matches!(
        (key, v.tool),
        ("v", Tool::Select)
            | ("w", Tool::Wall)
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
fn reset(v: &Viewport) -> El {
    tool_button(
        "reset",
        if v.tool == Tool::Preview {
            "Fit building"
        } else {
            "Reset view"
        },
        false,
        true,
    )
    .on_press(|s: &mut Viewport| {
        if s.tool == Tool::Preview {
            s.fit_preview()
        } else {
            s.camera = Camera::default()
        }
    })
}
fn tools(v: &Viewport) -> El {
    let r = strip(format!(
        "tools-{}-{:?}-{}-{}",
        match v.tool {
            Tool::Schedule => "rooms",
            Tool::Footing => "footing",
            Tool::PadBatch { .. } => "batch",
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
    match v.ui.tab {
        Structure if matches!(v.tool, Tool::Footing | Tool::PadBatch { .. }) => {
            footings::tools(v, r)
        }
        Structure => structure::tools(v, r),
        Draw => {
            let mut r = r
                .child(group(
                    "Build",
                    commands(
                        v,
                        &[
                            ("v", "Select"),
                            ("w", "Wall"),
                            ("k", "Column"),
                            ("door", "+ Door"),
                            ("window", "+ Window"),
                        ],
                    ),
                ))
                .child(group(
                    "Drafting",
                    commands(
                        v,
                        &[
                            ("o", if v.ortho { "Ortho" } else { "Free angle" }),
                            ("g", "Grid"),
                            ("d", "Measure"),
                        ],
                    ),
                ));
            if v.tool == Tool::Wall && !v.editor.plan.project.wall_types.is_empty() {
                let label = v.drawing_type.map_or("Independent · 200 mm".into(), |i| {
                    let t = &v.editor.plan.project.wall_types[i];
                    format!("{} · {} mm", t.name, t.width)
                });
                r = r.child(group("Wall type · T", action(label, |s| s.command("t"))))
            }
            orbit(
                v,
                r.child(group(
                    "Navigate",
                    line().child(cmd(v, "3", "3D")).child(reset(v)),
                )),
            )
        }
        Modify => {
            let mut r = r
                .child(group(
                    "Transform",
                    commands(
                        v,
                        &[
                            ("m", "Move"),
                            ("c", "Copy"),
                            (
                                "r",
                                if v.editor.plan.column.is_some() {
                                    "Rotate"
                                } else {
                                    "Resize"
                                },
                            ),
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
                ));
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
                r = r.child(caption("  Select a wall to edit", 13., MUTED))
            }
            r
        }
        Materials => material_tools(v, r),
        Levels => levels(v, r),
        Annotate => annotations(v, r),
        View => views(v, r),
        Rooms => rooms(v, r),
        Export => r
            .child(group("BIM exchange", cmd(v, "ifc", "IFC4 model")))
            .child(group(
                "Schedules · CSV",
                commands(
                    v,
                    &[
                        ("csv", "Walls"),
                        ("columns", "Columns"),
                        ("beams", "Beams"),
                        ("footings", "Footings"),
                        ("openings", "Openings"),
                        ("materials", "Materials"),
                        ("room-csv", "Rooms"),
                        ("slabs", "Slabs"),
                        ("dim-csv", "Dimensions"),
                    ],
                ),
            ))
            .child(group(
                "A3 sheets · PDF",
                commands(
                    v,
                    &[
                        ("plans", "Plans"),
                        ("elevations", "Elevations"),
                        ("section", "Current section"),
                        ("sections", "Saved sections"),
                    ],
                ),
            )),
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
    v.key_down(&key);
    match v.tool {
        Tool::Wall => v.ui.tab = Draw,
        Tool::Measure | Tool::Grid(..) => v.ui.tab = Annotate,
        Tool::Offset { .. }
        | Tool::Length
        | Tool::Move
        | Tool::Copy
        | Tool::Resize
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
                    if v.space_held || tx.button() == PointerButton::Middle {
                        v.drag = Some(v.camera.offset)
                    } else {
                        // Keep hit testing and the visible canvas in sync when Properties opens.
                        tx.instant();
                        v.click(at)
                    }
                }
                Phase::Move | Phase::Up => {
                    if let Some(start) = v.drag {
                        v.camera.offset = start + point(d.dx, d.dy)
                    }
                    if d.phase == Phase::Up {
                        v.drag = None
                    }
                }
            }
        })
        .on_hover_change(|v: &mut Viewport, inside, _| {
            if !inside {
                v.cursor = None
            }
        })
        .on_pointer_move_local(|v: &mut Viewport, p, _| v.cursor = Some(point(p.x, p.y)))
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
    let mut actions = line();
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
            .on_press(move |s: &mut Viewport| s.command(key));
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
    let (body, hint, coords) = if v.tool == Tool::Schedule && !v.closing && v.ui.form.is_none() {
        table(v)
    } else if v.tool == Tool::ColumnSchedule && !v.closing && v.ui.form.is_none() {
        structure::table(v)
    } else if v.tool == Tool::Review && !v.closing && v.ui.form.is_none() {
        review::table(v)
    } else {
        v.bounds.set(Bounds {
            origin: Point::ZERO,
            size: size(drawing_width, h - HEADER - RIBBON - 2. * STATUS),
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
    let footer = line()
        .h(STATUS)
        .px(14.)
        .gap(18.)
        .child(caption(coords, 12., INK))
        .child(caption(
            format!("{:.0}%", v.camera.scale / INITIAL_SCALE * 100.),
            12.,
            WHITE,
        ))
        .child(
            caption(v.path.display().to_string(), 12., MUTED)
                .truncate()
                .grow(1.)
                .shrink(),
        )
        .child(
            caption(&v.message, 12., INK)
                .truncate()
                .shrink()
                .help(v.message.clone()),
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

#[cfg(test)]
mod tests;
/// Keep one control in the ribbon regardless of project size. The menu
/// holds descriptive labels, while the action receives the model index.
pub(super) fn picker(
    key: &'static str,
    labels: Vec<String>,
    current: Option<usize>,
    placeholder: &str,
    select: impl Fn(&mut Viewport, usize) + Copy + 'static,
) -> El {
    let selected = current.filter(|&i| i < labels.len());
    let title = selected.map_or(placeholder, |i| labels[i].as_str());
    let count = labels.len();
    let native = rune::popup_menu_supported() || cfg!(test);
    let suffix = if native { "▾" } else { "›" };
    let b = button(format!("{title}   {suffix}"), false, count > 0).key(key);
    if !native {
        return b.help("Next option").on_press(move |s: &mut Viewport| {
            if count > 0 {
                select(s, selected.map_or(0, |i| (i + 1) % count))
            }
        });
    }
    let menu = rune::PopupMenu::picker(
        labels
            .into_iter()
            .enumerate()
            .map(|(i, n)| (i.to_string(), n)),
        &selected.map(|i| i.to_string()).unwrap_or_default(),
    );
    b.on_press(move |_: &mut Viewport, tx: &mut Tx| {
        tx.popup_menu(menu.clone(), key, move |s: &mut Viewport, picked, _| {
            if let Some(i) = picked
                .and_then(|id| id.parse::<usize>().ok())
                .filter(|&i| i < count)
            {
                select(s, i)
            }
        })
    })
}
