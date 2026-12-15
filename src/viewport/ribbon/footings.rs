use super::*;
pub(super) fn tools(v: &Viewport, r: El) -> El {
    const SIZES: [[u16; 3]; 4] = [
        [1200, 1200, 350],
        [1500, 1500, 450],
        [1800, 1500, 500],
        [2000, 2000, 600],
    ];
    let types = picker(
        "pad-size",
        SIZES
            .map(|[w, d, t]| format!("{w} × {d} × {t} mm"))
            .to_vec(),
        SIZES.iter().position(|size| *size == v.pad_size),
        "Size",
        |s, i| s.pad_size = SIZES[i],
    );
    let p = &v.editor.plan;
    let pads = &p.project.levels[p.level].footings;
    let volume = pads.iter().map(|f| f.volume()).sum::<f64>();
    if let Tool::PadBatch { grids } = v.tool {
        return r
            .child(group(
                if grids {
                    "Grid intersections"
                } else {
                    "Column supports"
                },
                line()
                    .child(
                        button("Place", true, v.pad_points().is_ok())
                            .key("pad-finish")
                            .on_press(Viewport::finish_pads),
                    )
                    .child(action("Cancel", Viewport::cancel)),
            ))
            .child(group(
                "Selection",
                line()
                    .child(action("Select all", |s| s.select_pad_targets(true)).key("pad-all"))
                    .child(action("Clear", |s| s.select_pad_targets(false)).key("pad-clear")),
            ))
            .child(group("Width × depth × thickness · mm", types));
    }
    r.child(group("Placement", action("Finish", Viewport::cancel)))
        .child(group(
            "Multiple",
            line()
                .child(action("At columns", |s| s.begin_pad_batch(false)).key("pads-at-columns"))
                .child(action("At grids", |s| s.begin_pad_batch(true)).key("pads-at-grids")),
        ))
        .child(group("Width × depth × thickness · mm", types))
        .child(group(
            format!("{} pads · {volume:.3} m³", pads.len()),
            caption("Click to place", 13., INK),
        ))
}
pub(super) fn details(v: &Viewport, i: usize, mut r: El) -> El {
    let p = &v.editor.plan;
    let l = &p.project.levels[p.level];
    let f = l.footings[i];
    r = r.child(detail(
        format!("Footing F{} · {}", f.id, l.title(p.level)),
        caption(
            f.host
                .map_or("Freestanding".into(), |id| format!("Linked to C{id}")),
            14.,
            INK,
        ),
    ));
    for (name, value) in [
        ("Width", f.width),
        ("Depth", f.depth),
        ("Thickness", f.thickness),
    ] {
        let resized = move |d: i32| {
            let mut next = f;
            let n = (i32::from(value) + d) as u16;
            match name {
                "Width" => next.width = n,
                "Depth" => next.depth = n,
                _ => next.thickness = n,
            }
            next
        };
        r = r.child(detail(
            name,
            stepper(
                format!("{value} mm"),
                if name == "Thickness" { 50 } else { 100 },
                |d| l.valid_footing(resized(d), Some(i)),
                move |s, d| {
                    s.editor
                        .edit(|p| p.project.levels[p.level].footings[i] = resized(d))
                },
            ),
        ));
    }
    r = r
        .child(detail(
            "Elevation at bottom",
            caption(format!("{:.3} m", l.metres() + f.bottom()), 14., INK),
        ))
        .child(detail(
            "Volume",
            caption(format!("{:.4} m³", f.volume()), 14., INK),
        ));
    if let Some(c) = l.columns.iter().find(|c| c.center == f.center) {
        let next = if f.host.is_some() { None } else { Some(c.id) };
        r = r.child(
            action(
                if next.is_none() {
                    "Detach from column"
                } else {
                    "Link to column"
                },
                move |s| {
                    s.editor
                        .edit(|p| p.project.levels[p.level].footings[i].host = next)
                },
            )
            .key("pad-link"),
        );
    }
    r.child(
        line()
            .child(
                button("Move", false, f.host.is_none()).on_press(|s: &mut Viewport| s.command("m")),
            )
            .child(action("Copy", |s| s.command("c"))),
    )
    .child(action("Delete footing", |s| s.command("delete")))
}
