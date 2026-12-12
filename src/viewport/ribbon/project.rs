use super::*;
pub(super) fn link(v: &Viewport, index: Option<usize>) -> El {
    let p = &v.editor.plan;
    let linked = index.map_or_else(
        || v.editor.walls().iter().all(|w| w.to_next),
        |i| v.editor.walls()[i].to_next,
    );
    button(
        match (linked, index.is_some()) {
            (true, true) => "Unlink top",
            (true, false) => "Unlink all tops",
            (false, true) => "To next level",
            _ => "Extend all to next level",
        },
        linked,
        linked || p.project.can_link(p.level, index),
    )
    .on_press(move |s: &mut Viewport| s.editor.edit(|p| p.project.link(p.level, index, !linked)))
}
pub(super) fn levels(v: &Viewport, mut r: El) -> El {
    let p = &v.editor.plan;
    let project = &p.project;
    let current = &project.levels[p.level];
    let mut floors = line();
    for (i, l) in project.levels.iter().enumerate() {
        floors = floors.child(
            button(l.title(i), i == p.level, true)
                .key(format!("level-{i}"))
                .on_press(move |s: &mut Viewport| {
                    s.switch_floor();
                    s.editor.plan.level = i;
                    if s.isolate_floor && s.direction.is_none() && s.cut.is_none() {
                        s.fit_preview()
                    }
                }),
        )
    }
    r = r.child(group("Active level", floors));
    if project.levels.len() > 1 {
        let mut reference = line();
        for (label, mode, enabled) in [
            ("Off", None, true),
            ("Below", Some(Underlay::Below), p.level > 0),
            (
                "Above",
                Some(Underlay::Above),
                p.level + 1 < project.levels.len(),
            ),
        ] {
            reference = reference.child(
                button(label, v.underlay == mode, enabled)
                    .key(format!("underlay-{label}"))
                    .on_press(move |s: &mut Viewport| s.underlay = mode),
            );
        }
        r = r.child(group("Plan underlay", reference));
    }
    let mut create = line();
    for (copy, label) in [(false, "+ Level"), (true, "Copy to top")] {
        create = create.child(
            button(
                label,
                false,
                project.can_add_level()
                    && (!copy
                        || !current.walls.is_empty()
                        || !current.columns.is_empty()
                        || !current.footings.is_empty()),
            )
            .on_press(move |s: &mut Viewport| {
                s.switch_floor();
                s.editor.edit(|p| p.add_level(copy));
                s.fit_preview()
            }),
        )
    }
    create = create.child(
        action("Rename", |s| {
            let p = &s.editor.plan;
            let name = p.project.levels[p.level].name.clone().unwrap_or_default();
            Form::Level.open(s, &name, "")
        })
        .key("rename-level"),
    );
    if project.can_remove(p.level) {
        create = create.child(action("Remove empty level", |s| {
            s.switch_floor();
            s.editor.edit(|p| p.remove_empty_level());
            s.fit_preview()
        }))
    }
    r = r.child(group("Manage", create));
    let mut z = line();
    for d in [-100, 100] {
        z = z.child(
            button(
                if d < 0 { "−" } else { "+" },
                false,
                project.accepts_elevation(p.level, current.elevation_mm + d),
            )
            .on_press(move |s: &mut Viewport| {
                s.editor.edit(|p| p.project.shift(p.level, d));
                s.fit_preview()
            }),
        );
        if d < 0 {
            z = z.child(caption(current.label(), 13., INK))
        }
    }
    r = r.child(group("Elevation", z));
    if p.level + 1 < project.levels.len() && !current.walls.is_empty() {
        r = r.child(group("Constraints", link(v, None)))
    }
    let walls = v.editor.walls();
    r.child(group(
        "Level quantities",
        caption(
            format!(
                "{} walls   ·   {:.2} m   ·   {:.3} m³ gross   ·   {:.3} m³ net",
                walls.len(),
                walls.iter().map(Wall::length).sum::<f32>(),
                walls.iter().map(Wall::volume).sum::<f32>(),
                walls.iter().map(Wall::net_volume).sum::<f32>()
            ),
            13.,
            INK,
        ),
    ))
}
pub(super) fn annotations(v: &Viewport, mut r: El) -> El {
    let p = &v.editor.plan;
    r = r
        .child(group(
            "Dimensions",
            commands(
                v,
                &[
                    ("d", "Measure"),
                    ("o", if v.ortho { "Ortho" } else { "Free angle" }),
                    ("dimension-wall", "Dimension wall"),
                ],
            ),
        ))
        .child(group(
            "Reference grids",
            line()
                .child(cmd(v, "g", "Grid"))
                .child(action("Horizontal", |s| s.begin_grid(true, None)))
                .child(action("Vertical", |s| s.begin_grid(false, None))),
        ));
    for d in &p.project.levels[p.level].dimensions {
        let id = d.id;
        let mut a = line();
        for n in ["Move", "Flip", "Remove"] {
            a = a.child(action(n, move |s| {
                if n == "Move" {
                    s.command("d")
                }
                s.edit_dimension(id, n)
            }))
        }
        if let Some(i) = d.wall_index(v.editor.walls()) {
            a = a.child(action("Set length", move |s| s.begin_length(i)))
        }
        r = r.child(group(
            format!(
                "#{id}  ·  {:.3} m",
                d.length(v.editor.walls()).unwrap_or_default()
            ),
            a,
        ))
    }
    for &g in &p.project.grids {
        r = r.child(group(
            format!("{}  ·  {:+.1} m", g.label(), g.coordinate as f32 / 10.),
            line()
                .child(action("Move", move |s| s.begin_grid(g.horizontal, Some(g))))
                .child(action("Remove", move |s| {
                    s.cancel();
                    s.editor.edit(|p| p.project.grids.retain(|a| *a != g))
                })),
        ))
    }
    r
}
pub(super) fn views(v: &Viewport, mut r: El) -> El {
    r = r.child(group(
        "Navigate",
        line()
            .child(cmd(v, "v", "Plan"))
            .child(cmd(v, "3", "3D"))
            .child(reset(v)),
    ));
    r = orbit(v, r);
    if v.tool != Tool::Preview {
        r = r.child(group(
            "Zoom",
            action("Fit plan", Viewport::fit_plan).key("fit-plan"),
        ));
    }
    r = r.child(group(
        "Coordination",
        line()
            .child(
                button("Review model", v.tool == Tool::Review, true)
                    .key("review-model")
                    .on_press(|s: &mut Viewport| {
                        let open = s.tool != Tool::Review;
                        s.cancel();
                        if open {
                            s.tool = Tool::Review
                        }
                    }),
            )
            .child(cmd(v, "issues", "Issues CSV")),
    ));
    for section in [false, true] {
        let mut a = line();
        for side in crate::elevation::DIRECTIONS {
            a = a.child(
                button(
                    side.name(),
                    Some(side)
                        == if section {
                            v.section_side()
                        } else {
                            v.direction
                        },
                    true,
                )
                .on_press(move |s: &mut Viewport| {
                    if section {
                        s.start_section(side)
                    } else {
                        s.show_elevation(side)
                    }
                }),
            )
        }
        r = r.child(group(
            if section {
                "Cut section from"
            } else {
                "Elevation"
            },
            a,
        ))
    }
    let project = &v.editor.plan.project;
    if let Some(cut) = v.cut
        && project.section_id(cut).is_none()
    {
        r = r.child(action("Save section", move |s| {
            s.editor.edit(|p| p.project.save_section(cut))
        }))
    }
    for section in &project.sections {
        let (id, cut) = (section.id, section.cut);
        r = r.child(group(
            cut.label(),
            line()
                .child(
                    action(format!("S{id}"), move |s| s.open_section(cut))
                        .key(format!("section-{id}")),
                )
                .child(action("Remove", move |s| {
                    s.editor.edit(|p| p.project.sections.retain(|c| c.id != id))
                })),
        ))
    }
    r
}

pub(super) fn orbit(v: &Viewport, r: El) -> El {
    if v.tool != Tool::Preview || v.direction.is_some() || v.cut.is_some() {
        return r;
    }
    let mut controls = line();
    for (label, step) in [("↶ 90°", 3), ("↷ 90°", 1)] {
        controls = controls.child(
            action(label, move |s| {
                s.turns = (s.turns + step) % 4;
                s.fit_preview()
            })
            .key(format!("orbit-{step}")),
        );
    }
    r.child(group(
        "3D view",
        controls.child(
            button("Active level only", v.isolate_floor, true)
                .key("isolate-level")
                .on_press(|s: &mut Viewport| {
                    s.isolate_floor = !s.isolate_floor;
                    s.fit_preview()
                }),
        ),
    ))
}
