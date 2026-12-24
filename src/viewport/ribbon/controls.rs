use super::*;

/// Keep one control in the ribbon regardless of project size. The menu
/// holds descriptive labels, while the action receives the model index.
pub(super) fn picker(
    key: &'static str,
    labels: Vec<String>,
    current: Option<usize>,
    placeholder: &str,
    select: impl Fn(&mut Viewport, usize) + Clone + 'static,
) -> El {
    let selected = current.filter(|&i| i < labels.len());
    let title = selected.map_or(placeholder, |i| labels[i].as_str());
    // Keep long project names from pushing neighbouring actions off the ribbon.
    // The menu itself always shows the full name.
    let title = if title.chars().count() > 24 {
        format!("{}…", title.chars().take(23).collect::<String>())
    } else {
        title.to_owned()
    };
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
        let select = select.clone();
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
pub(super) fn side(v: &Viewport) -> Direction {
    v.direction
        .or_else(|| v.section_side())
        .unwrap_or(crate::elevation::DIRECTIONS[v.ui.side])
}

fn toggle(
    key: &'static str,
    label: &str,
    active: bool,
    help: &str,
    f: impl Fn(&mut Viewport) + 'static,
) -> El {
    button(label, active, true)
        .h(25.)
        .px(7.)
        .key(key)
        .help(help.to_owned())
        .on_press(move |s: &mut Viewport, tx: &mut Tx| {
            tx.instant();
            f(s)
        })
}

/// Plan, 3D and Elevation stay put. Only the options of the current view change.
fn view_switch(v: &Viewport, enabled: bool) -> El {
    let preview = v.tool == Tool::Preview;
    let axon = v.in_axon();
    let segment = |key: &'static str, label: &str, active: bool, help: &str| {
        button(label, active, enabled)
            .h(25.)
            .key(key)
            .help(help.to_owned())
    };
    let go = |b: El, idle: bool, f: fn(&mut Viewport)| {
        if !enabled {
            return b;
        }
        b.on_press(move |s: &mut Viewport, tx: &mut Tx| {
            tx.instant();
            if !idle {
                f(s)
            }
        })
    };
    line()
        .gap(1.)
        .radius(5.)
        .fill(rgb(0x2c2c2c))
        .child(go(
            segment(
                "plan",
                "Plan",
                !preview && !v.table_open(),
                "Plan view · Esc",
            ),
            !preview && !v.table_open(),
            Viewport::cancel,
        ))
        .child(go(
            segment("cmd-3", "3D", axon, "3D view · 3"),
            axon,
            |s| s.command("3"),
        ))
        .child(go(
            segment(
                "view-elevation",
                "Elevation",
                preview && !axon,
                "Elevation view · choose its direction beside this control",
            ),
            v.direction.is_some(),
            |s| s.show_elevation(side(s)),
        ))
}

pub(super) fn direction_picker(v: &Viewport, key: &'static str) -> El {
    let directions = crate::elevation::DIRECTIONS;
    picker(
        key,
        directions.map(|d| d.name().to_owned()).to_vec(),
        directions.iter().position(|&d| d == side(v)),
        "Direction",
        move |s, i| {
            s.ui.side = i;
            let d = directions[i];
            if s.direction.is_some() && s.direction != Some(d) {
                s.show_elevation(d)
            } else if matches!(s.tool, Tool::Section(_)) {
                s.tool = Tool::Section(d)
            }
        },
    )
    .help("Direction for elevations and section cuts")
}

pub(super) fn footer(v: &Viewport, coords: String, compact: bool) -> El {
    let enabled = !shell::full_page(v);
    let drawing = enabled && !v.table_open();
    let mut bar = line()
        .h(FOOTER)
        .px(12.)
        .gap(if compact { 6. } else { 12. })
        .child(view_switch(v, enabled))
        .child(
            if drawing {
                view_options(v)
            } else {
                strip("view-options")
            }
            .grow(1.)
            .shrink(),
        );
    if drawing {
        bar = bar
            .child(
                caption(coords, 12., INK)
                    .nowrap()
                    .w(if compact { 150. } else { 172. }),
            )
            .child(
                toggle(
                    "reset-plan",
                    &format!("{:.0}%", v.camera.scale / INITIAL_SCALE * 100.),
                    false,
                    "Zoom · click for 100%",
                    |s| {
                        let area = s.visible();
                        let factor = INITIAL_SCALE / s.camera.scale;
                        s.camera.zoom(s.bounds.get(), area.center(), factor);
                        s.cycle = None;
                    },
                )
                .min_w(54.),
            )
            .child(toggle(
                "fit-plan",
                "Fit",
                false,
                "Show the whole model",
                |s| {
                    if s.tool == Tool::Preview {
                        s.fit_preview()
                    } else {
                        s.fit_plan()
                    }
                },
            ));
    }
    bar.child(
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
    )
}

fn view_options(v: &Viewport) -> El {
    let preview = v.tool == Tool::Preview;
    let mut row = strip("view-options").gap(4.);
    if v.in_axon() {
        row = row
            .child(
                picker(
                    "orbit",
                    ["SE", "SW", "NW", "NE", "Top", "Bottom"]
                        .map(String::from)
                        .to_vec(),
                    v.orientation.preset(),
                    "Custom",
                    |s, i| {
                        s.orientation = match i {
                            4 => crate::axon::Orientation::TOP,
                            5 => crate::axon::Orientation::BOTTOM,
                            _ => crate::axon::Orientation::corner(i),
                        };
                        s.cycle = None;
                        s.fit_preview()
                    },
                )
                .h(25.),
            )
            .child(toggle(
                "isolate-level",
                "Level only",
                v.isolate_floor,
                "Show only the current level",
                |s| {
                    s.isolate_floor = !s.isolate_floor;
                    if s.isolate_floor && !s.multi.is_empty() {
                        s.set_selection(s.multi.clone());
                    }
                    s.fit_preview()
                },
            ));
        if v.section_box.is_some() {
            row = row
                .child(toggle(
                    "box-handles",
                    "Box handles",
                    v.box_handles,
                    "Show or hide the draggable section box",
                    |s| s.box_handles = !s.box_handles,
                ))
                .child(toggle(
                    "clear-box",
                    "Clear box",
                    false,
                    "Remove the section box",
                    Viewport::clear_box,
                ));
        }
        if !v.visibility.hidden.is_empty() {
            row = row.child(toggle(
                "show-hidden",
                &format!("Show hidden ({})", v.visibility.hidden.len()),
                true,
                "Restore temporarily hidden elements",
                Viewport::reset_visibility,
            ));
        }
    } else if v.direction.is_some() {
        row = row.child(line().child(direction_picker(v, "elevation-side").h(25.)));
    }
    if !preview {
        row = row
            .child(toggle(
                "cmd-o",
                "Ortho",
                v.ortho,
                "Lock drawing and measurement to axes · O",
                |s| s.command("o"),
            ))
            .child(toggle(
                "snaps",
                "Snaps",
                v.snaps,
                "Attract to endpoints, wall midpoints, supports and grids",
                |s| s.snaps = !s.snaps,
            ));
        let steps = [1, 5, 10, 25, 50, 100, 250, 500, 1000];
        row = row.child(
            picker(
                "snap-step",
                steps.iter().map(|n| format!("{n} mm")).collect(),
                steps.iter().position(|&n| n == v.step_mm),
                "Step",
                move |s, i| s.step_mm = steps[i],
            )
            .h(25.)
            .help("Drawing step · typed distances always use millimetres"),
        );
        if v.tool == Tool::Select
            && (v.level_locks().next().is_some()
                || v.editor.plan.project.levels[v.editor.plan.level]
                    .dimensions
                    .iter()
                    .any(|d| d.locked_squared.is_some()))
        {
            row = row.child(toggle(
                "reveal-locks",
                "Locks",
                v.ui.show_locks,
                "Reveal grid and dimension locks",
                |s| s.ui.show_locks = !s.ui.show_locks,
            ));
        }
    }
    row
}
