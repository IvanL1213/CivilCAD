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
mod shell;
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
    typing: Option<Typing>,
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
const STATUS: f32 = 34.;
const FOOTER: f32 = 35.;
const INK: u32 = 0xededed;
const MUTED: u32 = 0xacacac;
const WHITE: u32 = 0xffffff;
const PANEL: u32 = 0x1b1b1b;
fn caption(s: impl Into<String>, sz: f32, c: u32) -> El {
    text(s.into()).font(TextStyle::new(sz, 500.)).color(rgb(c))
}
/// Text that wraps within its container instead of running past it.
fn prose(s: impl Into<String>, sz: f32, c: u32) -> El {
    caption(s, sz, c).wrap().w_full()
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
    let b = if active { b.checked(true) } else { b };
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
    let b = if active { b.checked(true) } else { b };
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
        "m" | "c" | "r" | "l" | "x" | "j" | "t" | "p" | "delete" | "dimension-wall"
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
            "door" | "window" => !v.editor.walls().is_empty(),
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
            | ("stair", Tool::Stair)
            | ("roof", Tool::Roof)
            | ("chain", Tool::Chain { .. })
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
    let mut b = tool_button(key, label, active, enabled)
        .key(format!("cmd-{key}"))
        .on_press(move |s: &mut Viewport| {
            s.command(key);
            s.follow_tool()
        });
    if let Some(tip) = tip(key, enabled) {
        b = b.help(tip)
    }
    b
}
/// What a tool does and its shortcut, or what it still needs when it is disabled.
fn tip(key: &str, enabled: bool) -> Option<&'static str> {
    if !enabled {
        return Some(match key {
            "door" | "window" => "Draw a wall first",
            "m" | "c" | "r" => "Select a wall, column or footing first",
            "delete" => "Select an element first",
            "l" | "x" | "j" | "t" | "p" | "dimension-wall" => "Select a wall first",
            "view-3d" | "window-3d" => "Open 3D first",
            "views-3d" => "Save a 3D view first",
            "sheet-set" => "Create a sheet set first",
            "section" => "Open a section first",
            "sections" => "Save a section first",
            _ => return None,
        });
    }
    Some(match key {
        "v" => "Select elements · V",
        "w" => "Draw walls · W",
        "door" => "Place doors on any wall",
        "window" => "Place windows on any wall",
        "roof" => "Draw a roof over two corners",
        "stair" => "Draw a stair up to the next level",
        "k" => "Place columns · K",
        "b" => "Span a beam between two columns · B",
        "footing" => "Place pad footings",
        "a" => "Align an element to a line · A",
        "m" => "Move the selection · M",
        "c" => "Copy the selection · C",
        "r" => "Resize a wall, or rotate a column · R",
        "p" => "Copy a wall at a typed distance · P",
        "l" => "Type an exact wall length · L",
        "t" => "Trim or extend a wall to another · T",
        "x" => "Split a wall in two · X",
        "j" => "Join two walls on one line · J",
        "delete" => "Delete the selection · Delete",
        "d" => "Measure and place a dimension · D",
        "chain" => "Dimension a row of points",
        "dimension-wall" => "Dimension the selected wall",
        "g" => "Place grid lines · G",
        "import-dxf" => "Trace over a DXF drawing on this level",
        "remove-dxf" => "Remove the DXF drawing from this level",
        _ => return None,
    })
}
fn commands(v: &Viewport, items: &[(&'static str, &'static str)]) -> El {
    items
        .iter()
        .fold(line(), |r, &(k, n)| r.child(cmd(v, k, n)))
}
/// Tools keep their place while in use. Their options open beside them.
fn tools(v: &Viewport) -> El {
    let full_page = shell::full_page(v);
    let r = strip(if full_page {
        "tools-form".into()
    } else {
        format!("tools-{:?}", v.ui.tab)
    })
    .w_full()
    .h(RIBBON)
    .fill(rgb(PANEL));
    if full_page && let Some(form) = v.ui.form {
        return form.controls(v, r);
    }
    let r = r.child(group("Select", cmd(v, "v", "Select")));
    match v.ui.tab {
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
            match v.tool {
                Tool::Stair => return flights::tools(v, r),
                Tool::Roof => return roofs::tools(v, r),
                _ => {}
            }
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
            r
        }
        Modify => {
            let r = r.child(group("Position", cmd(v, "a", "Align")));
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
                    controls = controls
                        .child(action("New reference", |s| s.command("a")).key("align-reference"));
                }
                return r.child(group("Align · wall preference", controls));
            }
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
                    ("enter", "Apply · Enter"),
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
            .child(caption("  Files go to Downloads", 13., MUTED))
        }
    }
}
pub fn keyboard(v: &mut Viewport, e: &KeyEvent, tx: &mut Tx) -> bool {
    if v.closing || v.ui.form.is_some() {
        if e.key == Key::Escape {
            v.closing = false;
            v.after = Default::default();
            v.ui.form = None;
            v.message.clear();
            tx.blur()
        }
        return true;
    }
    if v.tool == Tool::Schedule && e.is_command('f') {
        v.ui.tab = Rooms;
        tx.focus("search", false);
        return true;
    }
    if v.ui.typing.is_some() {
        if e.key == Key::Escape {
            v.ui.typing = None;
            tx.blur()
        }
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
        Key::Command('s') if e.mods.shift => "save-as".into(),
        Key::Command('n') => "new".into(),
        Key::Command('o') => "open".into(),
        Key::Command(c @ ('s' | 'z' | 'y')) => c.to_string(),
        Key::Escape => "escape".into(),
        Key::Enter => "enter".into(),
        Key::Backspace => "backspace".into(),
        Key::Delete => "delete".into(),
        _ => return false,
    };
    // Feedback for a key press must land before the next one.
    tx.instant();
    v.key_down(&key);
    v.follow_tool();
    true
}
impl Viewport {
    /// Show the tab that holds the active tool, so its options are on screen.
    fn follow_tool(&mut self) {
        self.ui.tab = match self.tool {
            Tool::Wall | Tool::Place(_) | Tool::Stair | Tool::Roof => Draw,
            Tool::Equalize { .. }
            | Tool::Chain { .. }
            | Tool::Measure
            | Tool::Grid(..)
            | Tool::Spacing { .. } => Annotate,
            Tool::Offset { .. }
            | Tool::Length
            | Tool::Move
            | Tool::Copy
            | Tool::Resize
            | Tool::Align(_)
            | Tool::Trim(_)
            | Tool::Split
            | Tool::Join => Modify,
            _ => return,
        };
    }
}
fn interactive(v: &Viewport, canvas: El) -> El {
    canvas
        .key("drawing")
        .focusable(true)
        .cursor(if v.space_held {
            Cursor::Grab
        } else if v.hovered().is_some() {
            Cursor::Pointer
        } else if v.tool_active() {
            Cursor::Crosshair
        } else {
            Cursor::Default
        })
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
                        tx.instant();
                        v.click(at);
                        // Clicking a dimension starts a tool with options of its own.
                        if matches!(v.tool, Tool::Spacing { .. } | Tool::Length) {
                            v.follow_tool()
                        }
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
/// The active level, what to do next, and the way out of a tool. Always in the same places.
fn info(v: &Viewport, hint: String) -> El {
    let p = &v.editor.plan;
    let levels = &p.project.levels;
    let mut bar = line().h(STATUS).px(12.).gap(12.);
    // Full-page editors describe the project, not one level.
    if !shell::full_page(v) {
        bar = bar
            .child(level_picker(v, "level-switch").h(25.))
            .child(caption(levels[p.level].label(), 12., MUTED));
    }
    if let Some(i) = v
        .reference_level()
        .filter(|_| !v.table_open() && v.tool != Tool::Preview)
    {
        bar = bar.child(caption(
            format!("Underlay: {}", levels[i].title(i)),
            12.,
            MUTED,
        ));
    }
    bar = bar.child(
        caption(hint, 13., INK)
            .key("hint")
            .truncate()
            .grow(1.)
            .shrink(),
    );
    if v.tool_active() && !shell::full_page(v) {
        bar = bar.child(
            button(
                if v.table_open() {
                    "Back to plan · Esc"
                } else {
                    "Done · Esc"
                },
                false,
                true,
            )
            .h(25.)
            .key("tool-done")
            .help("Finish with this tool and go back to selecting")
            .on_press(|s: &mut Viewport, tx: &mut Tx| {
                tx.instant();
                s.leave_tool()
            }),
        );
    }
    bar
}
impl Viewport {
    fn table_open(&self) -> bool {
        matches!(
            self.tool,
            Tool::Schedule | Tool::ColumnSchedule | Tool::Review
        )
    }
}
pub fn view(v: &Viewport, cx: &mut Cx<Viewport>) -> El {
    cx.focus_ring(1., 1., rgb(INK));
    let (w, h) = cx.window_size();
    let compact = w < 920.;
    let mut drawing = false;
    let (body, hint, coords) = match (v.ui.form, v.tool) {
        (Some(Form::SheetSet(_)), _) => sets::table(v),
        (Some(Form::Metadata), _) => metadata::table(v),
        (_, Tool::Schedule) => table(v),
        (_, Tool::ColumnSchedule) => structure::table(v),
        (_, Tool::Review) => review::table(v),
        _ => {
            drawing = true;
            v.bounds.set(Bounds {
                origin: Point::ZERO,
                size: size(w, h - HEADER - RIBBON - STATUS - FOOTER),
            });
            let (canvas, hint, coords) = v.scene();
            (interactive(v, canvas), hint, coords)
        }
    };
    let mut workspace = el()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .clip_rounded(0.)
        .child(body);
    if drawing && let Some(start) = shell::empty(v) {
        workspace = workspace.child(start)
    }
    // Properties floats, so the drawing keeps still when a selection opens or closes it.
    if let Some(sidebar) = inspector(v).filter(|_| drawing) {
        workspace = workspace.child(sidebar)
    }
    if let Some(notice) = shell::notice(v) {
        workspace = workspace.child(notice)
    }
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
    let mut app = col()
        .key("app")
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
        .child(shell::header(v, compact))
        .child(tools(v))
        .child(info(v, hint))
        .child(workspace)
        .child(footer(v, coords, compact));
    if v.closing {
        app = app.child(shell::unsaved(v))
    } else if let Some(form) = v.ui.form.filter(|_| !shell::full_page(v)) {
        app = app.child(form.dialog(v))
    }
    app
}

impl Ribbon {
    pub(super) fn form_open(&self) -> bool {
        self.form.is_some()
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod workflow;

impl Ribbon {
    pub(super) fn active_dimension(&self) -> Option<usize> {
        (self.tab == Annotate).then_some(self.annotation_index)
    }
}
