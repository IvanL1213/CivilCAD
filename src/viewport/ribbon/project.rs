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
    r = r.child(group(
        "Active level",
        picker(
            "active-level",
            project
                .levels
                .iter()
                .enumerate()
                .map(|(i, l)| l.title(i))
                .collect(),
            Some(p.level),
            "Level",
            |s, i| {
                if s.editor.plan.level != i {
                    s.switch_floor();
                    s.editor.plan.level = i;
                    if s.isolate_floor && s.direction.is_none() && s.cut.is_none() {
                        s.fit_preview()
                    }
                }
            },
        ),
    ));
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
                "{} walls   ·   {:.3} m   ·   {:.3} m³ gross   ·   {:.3} m³ net",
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
    let dims = &p.project.levels[p.level].dimensions;
    r = r.child(group(
        "Dimensions",
        commands(
            v,
            &[
                ("d", "Measure"),
                ("chain", "Chain"),
                ("dimension-wall", "Dimension wall"),
            ],
        ),
    ));
    let mut grid = line().child(cmd(v, "g", "Grid"));
    if let Some(horizontal) = v.grid_mode() {
        grid = grid.child(picker(
            "grid-direction",
            vec!["Vertical".into(), "Horizontal".into()],
            Some(usize::from(horizontal)),
            "Orientation",
            |s, i| s.begin_grid(i == 1, None),
        ));
    }
    r = r.child(group("Reference", grid));
    let axes = &p.project.grids;
    let labels = dims
        .iter()
        .map(|d| {
            format!(
                "{} #{} · {:.3} m",
                if p.project.levels[p.level].equality(d.id).is_some() {
                    "EQ"
                } else if d.locked_squared.is_some() {
                    "Locked"
                } else if d.has_opening() {
                    "Opening"
                } else if d.has_midpoint() {
                    "Midpoint"
                } else {
                    "Dimension"
                },
                d.id,
                d.length(v.editor.walls()).unwrap_or_default()
            )
        })
        .chain(axes.iter().map(|g| {
            let n = p.project.locks.iter().filter(|c| c.grid == *g).count();
            let suffix = if n == 0 {
                String::new()
            } else {
                format!(" · {n} locked")
            };
            format!(
                "Grid {} · {:+.3} m{suffix}",
                g.label(),
                g.coordinate as f32 / 1000.
            )
        }))
        .collect::<Vec<_>>();
    if !labels.is_empty() {
        let k = v.ui.annotation_index.min(labels.len() - 1);
        let mut a = line().child(picker(
            "annotation-picker",
            labels,
            Some(k),
            "Annotation",
            |s, i| s.ui.annotation_index = i,
        ));
        if let Some(d) = dims.get(k) {
            let id = d.id;
            if let Some(group) = p.project.levels[p.level].equality(id) {
                use crate::dimensions::DimensionLabel::{Both, Equality, Value};
                let modes = [Both, Equality, Value];
                a = a.child(picker(
                    "eq-display",
                    vec![
                        "EQ + value".into(),
                        "EQ only".into(),
                        "Value only".into(),
                        "Formula…".into(),
                    ],
                    if group.formula.is_some() {
                        Some(3)
                    } else {
                        modes.iter().position(|m| *m == group.display)
                    },
                    "Label",
                    move |s, i| {
                        if i == 3 {
                            open_formula(s, id);
                            return;
                        }
                        s.editor.edit(|p| {
                            if let Some(g) = p.project.levels[p.level]
                                .equalities
                                .iter_mut()
                                .find(|g| g.spans.contains(&id))
                            {
                                g.display = modes[i];
                                g.formula = None;
                            }
                        });
                    },
                ));

                if group.formula.is_some() {
                    a = a.child(
                        action("Edit formula", move |s| open_formula(s, id)).key("edit-formula"),
                    );
                }
                use crate::dimensions::Witness::{Hidden, Line, Tick};
                let styles = [Line, Tick, Hidden];
                a = a.child(
                    picker(
                        "eq-witnesses",
                        vec![
                            "Tick and line".into(),
                            "Tick only".into(),
                            "Hide interior".into(),
                        ],
                        styles.iter().position(|style| *style == group.witnesses),
                        "Witness lines",
                        move |s, i| {
                            s.editor.edit(|p| {
                                if let Some(g) = p.project.levels[p.level]
                                    .equalities
                                    .iter_mut()
                                    .find(|g| g.spans.contains(&id))
                                {
                                    g.witnesses = styles[i];
                                }
                            });
                        },
                    )
                    .help("Interior witness lines"),
                );
                a = a.child(
                    action("Release EQ", move |s| s.edit_dimension(id, "Release EQ"))
                        .key("release-eq"),
                );
            } else if d.lockable(v.editor.walls()) {
                let label = if d.locked_squared.is_some() {
                    "Unlock"
                } else {
                    "Lock"
                };
                a = a.child(
                    action(label, move |s| s.edit_dimension(id, label)).key("dimension-lock"),
                );
            }
            if d.has_midpoint()
                && d.locked_squared.is_none()
                && p.project.levels[p.level].equality(id).is_none()
            {
                a = a.child(
                    action("Detach midpoint", move |s| s.edit_dimension(id, "Detach"))
                        .key("detach-midpoint")
                        .help("Keep midpoint coordinates fixed when walls change"),
                );
            }
            for name in ["Move", "Flip", "Remove"] {
                a = a.child(
                    action(name, move |s| {
                        if name == "Move" {
                            s.command("d")
                        }
                        s.edit_dimension(id, name)
                    })
                    .key(format!("dimension-{name}")),
                )
            }
            if d.locked_squared.is_none()
                && d.lockable(v.editor.walls())
                && d.wall_index(v.editor.walls()).is_none()
            {
                let dim = *d;
                let moving = usize::from(dim.anchors[1].host().is_some());
                a = a.child(
                    action(
                        if dim.half_wall() {
                            "Set half length"
                        } else {
                            "Set spacing"
                        },
                        move |s| s.begin_spacing(dim, moving),
                    )
                    .key("set-spacing"),
                );
            }
            if d.locked_squared.is_none()
                && let Some(i) = d.wall_index(v.editor.walls())
            {
                a = a
                    .child(action("Set length", move |s| s.begin_length(i)).key("dimension-length"))
            }
        } else {
            let g = axes[k - dims.len()];
            let count = p.project.locks.iter().filter(|c| c.grid == g).count();
            if count > 0 {
                a = a.child(
                    action(format!("Unlock all ({count})"), move |s| {
                        s.cancel();
                        s.editor.edit(|p| p.project.locks.retain(|c| c.grid != g));
                        s.message = format!("Grid {} unlocked", g.label());
                    })
                    .key("unlock-all-grid"),
                );
            }
            a = a
                .child(
                    action("Move", move |s| s.begin_grid(g.horizontal, Some(g))).key("move-grid"),
                )
                .child(
                    action("Remove", move |s| {
                        s.cancel();
                        s.editor.edit(|p| p.project.grids.retain(|x| *x != g))
                    })
                    .key("remove-grid"),
                );
        }
        r = r.child(group("Edit annotation", a))
    }
    r
}
pub(super) fn views(v: &Viewport, r: El) -> El {
    let mut r = named::tools(v, r);
    if let Some(section) = v.section_box {
        let angle = v.member_angle();
        let mut options = ["X limits", "Y limits", "Z limits", "Rotate…"]
            .map(String::from)
            .to_vec();
        if angle.is_some() {
            options.push("Align and fit to selection".into());
        }
        if section.angle != 0. {
            options.push("Reset rotation".into());
        }
        r = r.child(group(
            "Section box",
            picker(
                "box-limits",
                options,
                None,
                &format!("Edit · {:.1}°", section.angle),
                move |s, i| match i {
                    0..=2 => Form::BoxLimits(i).open(
                        s,
                        &format!("{:.3}", section.min[i]),
                        &format!("{:.3}", section.max[i]),
                    ),
                    3 => Form::BoxAngle.open(s, &section.angle.to_string(), ""),
                    4 if let Some(angle) = angle => s.fit_box_at(angle),
                    _ => {
                        if let Some(reset) = section.rotated(0.) {
                            s.apply_box(reset);
                        } else {
                            s.message = "Rotated box exceeds project limits".into();
                        }
                    }
                },
            ),
        ));
    }
    let side = side(v);
    r = r.child(group(
        "Vertical views",
        line()
            .child(
                button("Elevation", v.direction.is_some(), true)
                    .key("elevation")
                    .on_press(move |s: &mut Viewport| s.show_elevation(side)),
            )
            .child(
                button("Cut section", matches!(v.tool, Tool::Section(_)), true)
                    .key("cut-section")
                    .on_press(move |s: &mut Viewport| s.start_section(side)),
            ),
    ));
    if v.tool == Tool::Preview && v.direction.is_none() && v.cut.is_none() {
        let choices = crate::axon::VisualStyle::CHOICES;
        r = r.child(group(
            "Visual style",
            picker(
                "visual-style",
                choices
                    .iter()
                    .map(|(_, label)| (*label).to_owned())
                    .collect(),
                choices
                    .iter()
                    .position(|(style, _)| *style == v.visual_style),
                "Visual style",
                move |s, i| s.visual_style = choices[i].0,
            ),
        ));
    }
    let project = &v.editor.plan.project;
    if let Some(cut) = v.cut
        && project.section_id(cut).is_none()
    {
        r = r.child(action("Save section", move |s| {
            s.editor.edit(|p| p.project.save_section(cut))
        }))
    }
    let sections = &project.sections;
    if !sections.is_empty() {
        let k = v.ui.section_index.min(sections.len() - 1);
        let (id, cut) = (sections[k].id, sections[k].cut);
        let labels = sections
            .iter()
            .map(|s| format!("S{} · {}", s.id, s.cut.label()))
            .collect();
        r = r.child(group(
            "Saved sections",
            line()
                .child(picker(
                    "section-picker",
                    labels,
                    Some(k),
                    "Select section",
                    |s, i| s.ui.section_index = i,
                ))
                .child(action("Open", move |s| s.open_section(cut)).key(format!("section-{id}")))
                .child(action("Remove", move |s| {
                    s.editor.edit(|p| p.project.sections.retain(|c| c.id != id))
                })),
        ));
    }
    r.child(group(
        "Coordination",
        line().child(
            button("Review model", v.tool == Tool::Review, true)
                .key("review-model")
                .on_press(|s: &mut Viewport| {
                    let open = s.tool != Tool::Review;
                    s.cancel();
                    if open {
                        s.tool = Tool::Review
                    }
                }),
        ),
    ))
}

fn open_formula(s: &mut Viewport, id: u64) {
    let p = &s.editor.plan;
    let Some(g) = p.project.levels[p.level].equality(id) else {
        return;
    };
    let pattern = g
        .formula
        .clone()
        .unwrap_or_else(|| crate::dimensions::Equality::DEFAULT_FORMULA.to_owned());
    Form::Formula(id).open(s, &pattern, "");
}
