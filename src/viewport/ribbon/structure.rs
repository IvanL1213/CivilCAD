use super::*;
use crate::columns::Column;

impl Ribbon {
    pub(in crate::viewport) fn show_structure(&mut self) {
        self.tab = Structure;
    }
}
pub(super) fn tools(v: &Viewport, r: El) -> El {
    let p = &v.editor.plan;
    let floor = &p.project.levels[p.level];
    const SIZES: [(u16, u16); 4] = [(300, 300), (400, 400), (300, 600), (500, 500)];
    let sizes = picker(
        "column-size",
        SIZES.map(|(w, d)| format!("{w} × {d} mm")).to_vec(),
        SIZES
            .iter()
            .position(|&size| size == (v.column_defaults.width, v.column_defaults.depth)),
        "Column size",
        |s, i| {
            (s.column_defaults.width, s.column_defaults.depth) = SIZES[i];
        },
    );
    let volume = floor.columns.iter().map(|c| c.volume()).sum::<f64>();
    let r = r.child(group(
        "Structure",
        commands(v, &[("k", "Column"), ("b", "Beam"), ("footing", "Footing")]),
    ));
    if matches!(v.tool, Tool::Footing | Tool::PadBatch { .. }) {
        return footings::tools(v, r);
    }
    r.child(group(
        "New columns",
        line()
            .child(sizes)
            .child(action("Place at grids", Viewport::at_grids).key("place-grid-columns")),
    ))
    .child(group(
        format!("{} beams", floor.beams.len()),
        line()
            .child(
                button("Frame columns", false, floor.columns.len() > 1)
                    .key("frame-columns")
                    .on_press(Viewport::frame_columns),
            )
            .child(Ends::Defaults.control(v)),
    ))
    .child(group(
        format!("{} columns · {volume:.3} m³", floor.columns.len()),
        button("Column schedule", v.tool == Tool::ColumnSchedule, true)
            .key("column-schedule")
            .on_press(|s: &mut Viewport| {
                let open = s.tool != Tool::ColumnSchedule;
                s.cancel();
                if open {
                    s.tool = Tool::ColumnSchedule
                }
            }),
    ))
}
pub(super) fn details(v: &Viewport, c: Column, mut r: El) -> El {
    let p = &v.editor.plan;
    let level = &p.project.levels[p.level];
    r = r.child(detail(
        format!("Column C{}  ·  {}", c.id, level.title(p.level)),
        caption(
            format!(
                "X {:.3} m    Y {:.3} m",
                c.center[0] as f32 / 1000.,
                c.center[1] as f32 / 1000.
            ),
            13.,
            INK,
        ),
    ));
    for (name, value) in [("Width", c.width), ("Depth", c.depth), ("Height", c.height)] {
        if name == "Height" && c.to_next {
            r = r.child(detail(
                "Height · driven by level",
                caption(format!("{value} mm"), 13., INK),
            ));
            continue;
        }
        let max = if name == "Height" { 20000 } else { 2000 };
        r = r.child(detail(
            name,
            stepper(
                v,
                name,
                format!("{value} mm"),
                if name == "Height" { 100 } else { 50 },
                |d| (100..=max).contains(&(value as i32 + d)),
                move |s, d| {
                    s.change_column(|c| {
                        let target = match name {
                            "Width" => &mut c.width,
                            "Depth" => &mut c.depth,
                            _ => &mut c.height,
                        };
                        *target = (*target as i32 + d) as u16
                    })
                },
            ),
        ));
    }
    if let Some(height) = p.project.column_gap(p.level) {
        r = r.child(
            button(
                if c.to_next {
                    "Unlink top"
                } else {
                    "Extend to next level"
                },
                c.to_next,
                true,
            )
            .key("column-link")
            .on_press(move |s: &mut Viewport| {
                s.change_column(|c| {
                    c.to_next = !c.to_next;
                    if c.to_next {
                        c.height = height
                    }
                })
            }),
        );
    }
    let above = p.level + 1;
    if let Some(i) = level.footings.iter().position(|f| f.center == c.center) {
        r = r.child(
            action("Select footing", move |s| {
                s.cancel();
                s.editor.plan.footing = Some(i)
            })
            .key("select-footing"),
        );
    } else {
        r = r.child(
            action("Place footing", move |s| s.place_pads(vec![c.center])).key("pad-under-column"),
        );
    }
    if let Some(target) = p.project.levels.get(above) {
        let gap = p.project.column_gap(above);
        let copy = Column {
            height: gap.unwrap_or(c.height),
            to_next: gap.is_some(),
            ..c
        };
        r = r.child(
            button(
                "Copy aligned to level above",
                false,
                target.fits_column(copy, None),
            )
            .key("column-copy-above")
            .on_press(move |s: &mut Viewport| {
                s.editor.edit(|p| {
                    p.project.place_column(above, copy);
                });
                s.message = "Column copied to level above".into();
            }),
        );
    }
    r.child(detail(
        "Volume",
        caption(format!("{:.3} m³", c.volume()), 13., INK),
    ))
    .child(
        line()
            .child(action("Move", |s| s.command("m")))
            .child(action("Copy", |s| s.command("c")))
            .child(action("Rotate 90°", |s| s.command("r"))),
    )
    .child(action(
        match level
            .beams
            .iter()
            .filter(|b| b.supports.contains(&c.id))
            .count()
        {
            0 => "Delete column".into(),
            1 => "Delete column + 1 beam".into(),
            n => format!("Delete column + {n} beams"),
        },
        |s| s.command("delete"),
    ))
}

pub(super) fn table(v: &Viewport) -> (El, String, String) {
    let project = &v.editor.plan.project;
    let fields = [
        ("ID", 68.),
        ("Level", 140.),
        ("Size (mm)", 112.),
        ("Base (m)", 98.),
        ("Top (m)", 98.),
        ("Constraint", 120.),
        ("Vol. (m³)", 100.),
    ];
    let (sort, reverse) = v.ui.column_sort;
    let mut header = line().px(12.).h(42.);
    for (i, (name, width)) in fields.into_iter().enumerate() {
        let arrow = if i != sort {
            ""
        } else if reverse {
            " ↓"
        } else {
            " ↑"
        };
        header = header.child(
            button(format!("{name}{arrow}"), i == sort, true)
                .w(width)
                .key(format!("column-sort-{i}"))
                .on_press(move |s: &mut Viewport, tx: &mut Tx| {
                    tx.instant();
                    s.ui.column_sort = (i, i == sort && !reverse)
                }),
        );
    }
    let mut rows = Vec::new();
    let mut volume = 0.;
    for (level, l) in project.levels.iter().enumerate() {
        for (index, &c) in l.columns.iter().enumerate() {
            volume += c.volume();
            rows.push((level, index, c, l.elevation_mm));
        }
    }
    rows.sort_by_key(|&(level, _, c, base)| match sort {
        1 => level as i128,
        2 => i128::from(c.width) * 65536 + i128::from(c.depth),
        3 => base.into(),
        4 => (base + i32::from(c.height)).into(),
        5 => c.to_next.into(),
        6 => i128::from(c.width) * i128::from(c.depth) * i128::from(c.height),
        _ => c.id.into(),
    });
    if reverse {
        rows.reverse()
    }
    let count = rows.len();
    let mut body = col()
        .key("column-table")
        .w_full()
        .grow(1.)
        .shrink()
        .scroll(rune::ScrollSpec::default());
    if count == 0 {
        body = body.child(caption(
            "   Place a column or use Place at grids to populate this schedule.",
            14.,
            MUTED,
        ))
    }
    for (i, (level, index, c, base)) in rows.into_iter().enumerate() {
        let mut row = line()
            .key(format!("column-row-{}", c.id))
            .h(36.)
            .px(12.)
            .w_full()
            .cursor(Cursor::Pointer)
            .hover(rgb(0x363636))
            .fill(rgb(if i % 2 == 0 { 0x1e1e1e } else { 0x171717 }))
            .on_press(move |s: &mut Viewport| {
                s.cancel();
                s.editor.plan.level = level;
                s.editor.plan.column = Some(index);
                s.ui.tab = Structure;
                let [x, y] = c.center;
                let scale = 96.;
                s.camera = Camera {
                    scale,
                    offset: point(-(x as f32), y as f32) * (scale / 1000.),
                };
            });
        for ((_, width), value) in fields.into_iter().zip([
            format!("C{}", c.id),
            project.levels[level].title(level),
            format!("{} × {}", c.width, c.depth),
            format!("{:.3}", base as f64 / 1000.),
            format!("{:.3}", (base + i32::from(c.height)) as f64 / 1000.),
            if c.to_next { "Next level" } else { "Fixed" }.into(),
            format!("{:.4}", c.volume()),
        ]) {
            row = row.child(
                el().w(width)
                    .center()
                    .child(caption(value, 13., INK).truncate()),
            );
        }
        body = body.child(row);
    }
    (
        col().w_full().h_full().child(header).child(body),
        format!("All levels   ·   {count} columns   ·   {volume:.4} m³"),
        "Select a row to locate a column".into(),
    )
}

pub(super) fn beam_details(v: &Viewport, i: usize, mut r: El) -> El {
    let p = &v.editor.plan;
    let l = &p.project.levels[p.level];
    let b = l.beams[i];
    let span = b.span(l).unwrap();
    r = r.child(detail(
        format!("Beam B{} · {}", b.id, l.title(p.level)),
        caption(
            format!(
                "C{} → C{}   ·   {:.3} m",
                b.supports[0],
                b.supports[1],
                span.axis.length()
            ),
            14.,
            INK,
        ),
    ));
    r = r.child(Ends::Selection.control(v));
    for (name, value, max) in [
        ("Width", b.width, 2000),
        ("Depth", b.depth, 2000.min(span.top)),
    ] {
        r = r.child(detail(
            name,
            stepper(
                v,
                name,
                format!("{value} mm"),
                50,
                |d| (100..=i32::from(max)).contains(&(i32::from(value) + d)),
                move |s, d| {
                    s.editor.edit(|p| {
                        let beam = &mut p.project.levels[p.level].beams[i];
                        let field = if name == "Width" {
                            &mut beam.width
                        } else {
                            &mut beam.depth
                        };
                        *field = (i32::from(*field) + d) as u16;
                    })
                },
            ),
        ));
    }
    r.child(detail(
        "Top · lower support",
        caption(format!("{:.3} m", l.metres() + span.heights()[1]), 14., INK),
    ))
    .child(detail(
        "Gross volume",
        caption(format!("{:.4} m³", span.volume()), 14., INK),
    ))
    .child(detail(
        "Cut length · volume",
        caption(
            match (span.cut_length, span.cut_volume()) {
                (Some(m), Some(v)) => format!("{m:.4} m · {v:.4} m³"),
                _ => "Check supports".into(),
            },
            14.,
            INK,
        ),
    ))
    .child(action("Delete beam", |s| s.command("delete")))
}

#[derive(Clone, Copy)]
pub(super) enum Ends {
    Defaults,
    Selection,
}

impl Ends {
    pub(super) fn control(self, v: &Viewport) -> El {
        let (key, title, values) = match self {
            Self::Defaults => (
                "beam-defaults",
                "New beam cutbacks",
                v.beam_cutbacks.map(Some),
            ),
            Self::Selection => {
                let ids = v.selected_ids();
                let mut selected = v
                    .editor
                    .plan
                    .project
                    .levels
                    .iter()
                    .flat_map(|l| &l.beams)
                    .filter(|b| ids.contains(&b.id));
                let Some(first) = selected.next() else {
                    return el();
                };
                let mut values = first.cutback_tenths_mm.map(Some);
                for beam in selected {
                    for (slot, n) in values.iter_mut().zip(beam.cutback_tenths_mm) {
                        if *slot != Some(n) {
                            *slot = None;
                        }
                    }
                }
                ("beam-ends", "Join cutbacks", values)
            }
        };
        let [start, end] = values.map(|value| {
            value
                .map(|n| format!("{:.1}", f64::from(n) / 10.))
                .unwrap_or_default()
        });
        let show = |s: &str| {
            if s.is_empty() {
                "Varies".to_owned()
            } else {
                s.to_owned()
            }
        };
        let label = format!("{} / {} mm", show(&start), show(&end));
        let b = action(
            if matches!(self, Self::Defaults) {
                title.to_owned()
            } else {
                label.clone()
            },
            move |s| Form::BeamEnds(self).open(s, &start, &end),
        )
        .key(key)
        .help(format!(
            "Start / end · {label} · positive shortens, negative extends"
        ));
        match self {
            Self::Defaults => b,
            Self::Selection => detail("Join cutbacks · start / end", b),
        }
    }
    pub(super) fn apply(self, v: &mut Viewport, input: [&str; 2]) -> Result<(), &'static str> {
        let parse = |s: &str| {
            if s.is_empty() {
                return Ok(None);
            }
            let n = s
                .parse::<f64>()
                .map_err(|_| "Enter millimetres, e.g. 12.7 or -5")?
                * 10.;
            if !n.is_finite()
                || n.abs() > f64::from(crate::beams::MAX_CUTBACK)
                || (n - n.round()).abs() > 1e-7
            {
                return Err("Use −20000 to 20000 mm in 0.1 mm steps");
            }
            Ok(Some(n.round() as i32))
        };
        let changes = [parse(input[0])?, parse(input[1])?];
        let update = |ends: &mut [i32; 2]| {
            for (end, value) in ends.iter_mut().zip(changes) {
                if let Some(value) = value {
                    *end = value;
                }
            }
        };
        match self {
            Self::Defaults => update(&mut v.beam_cutbacks),
            Self::Selection => {
                let ids = v.selected_ids();
                for floor in &v.editor.plan.project.levels {
                    for mut b in floor.beams.iter().copied().filter(|b| ids.contains(&b.id)) {
                        update(&mut b.cutback_tenths_mm);
                        if b.span(floor).and_then(|s| s.cut_length).is_none() {
                            return Err("No clear span · reduce cutbacks or move supports");
                        }
                    }
                }
                v.editor.edit(|p| {
                    for floor in &mut p.project.levels {
                        for beam in &mut floor.beams {
                            if ids.contains(&beam.id) {
                                update(&mut beam.cutback_tenths_mm);
                            }
                        }
                    }
                });
            }
        }
        Ok(())
    }
}
