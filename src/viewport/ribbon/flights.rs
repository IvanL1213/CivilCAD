use super::*;
use crate::stairs::{Sides, Stair, Style};
fn sides(s: Stair) -> El {
    picker(
        "stair-sides",
        Sides::ALL.map(|side| side.label().to_string()).to_vec(),
        Sides::ALL.iter().position(|&x| x == s.railing.sides),
        "Railings",
        |v, i| v.change_stair(|s| s.railing.sides = Sides::ALL[i]),
    )
}
fn style(s: Stair) -> El {
    picker(
        "stair-style",
        vec!["Open posts".into(), "Balusters".into()],
        Some(usize::from(s.railing.style == Style::Balusters)),
        "Railing style",
        |v, i| v.change_stair(|s| s.railing.style = [Style::Posts, Style::Balusters][i]),
    )
}
fn size_control(
    v: &Viewport,
    name: &'static str,
    value: u16,
    step: i32,
    lo: i32,
    hi: i32,
    field: fn(&mut Stair) -> &mut u16,
) -> El {
    stepper(
        v,
        name,
        format!("{value} mm"),
        step,
        |d| (lo..=hi).contains(&(i32::from(value) + d)),
        move |v, d| v.change_stair(|s| *field(s) = (i32::from(value) + d) as u16),
    )
}
fn dimensions(v: &Viewport, s: Stair) -> [(&'static str, El); 3] {
    [
        (
            "Width",
            size_control(v, "Width", s.width, 50, 500, 5000, |s| &mut s.width),
        ),
        (
            "Tread depth",
            size_control(v, "Tread depth", s.going, 10, 150, 500, |s| &mut s.going),
        ),
        (
            "Max rise",
            size_control(v, "Max rise", s.max_rise, 5, 100, 250, |s| &mut s.max_rise),
        ),
    ]
}
fn summary(s: Stair, gap: i32) -> String {
    let n = s.count(gap);
    format!(
        "{n} risers × {:.1} mm · {:.2} m run",
        f64::from(gap) / f64::from(n),
        s.length(gap) / 1000.
    )
}
pub(super) fn tools(v: &Viewport, mut row: El) -> El {
    let p = &v.editor.plan;
    if let Some(gap) = v.stair_gap() {
        let s = v.stair_draft;
        for (name, ctrl) in dimensions(v, s) {
            row = row.child(group(name, ctrl).key(name));
        }
        row = row.child(group("Railings", sides(s)).key("rail-group"));
        if s.railing.sides != Sides::None {
            row = row.child(group("Style", style(s)).key("rail-type-group"));
        }
        row = row.child(group(
            format!("Up to {}", p.project.levels[p.level + 1].title(p.level + 1)),
            caption(summary(s, gap), 13., INK),
        ));
    } else if p.level + 1 == p.project.levels.len() && p.project.can_add_level() {
        row = row.child(group(
            "Destination",
            action("Add level above", |s| {
                s.editor.edit(|p| {
                    let source = p.level;
                    p.add_level(false);
                    p.level = source;
                })
            })
            .key("stair-add-level"),
        ));
    }
    row
}
pub(super) fn details(v: &Viewport, mut panel: El, s: Stair, gap: i32) -> El {
    let p = &v.editor.plan;
    let upper = p.level + 1;
    let status = if !s.opening {
        "Opening off"
    } else if p.project.levels[upper].slab.is_none() {
        "No upper slab"
    } else if p.project.slab_geometry(upper).1.contains(&s.id) {
        "Slab opening cut"
    } else {
        "No cut · fit within one room"
    };
    panel = panel.child(detail(
        format!(
            "Stair ST{} · Up to {}",
            s.id,
            p.project.levels[upper].title(upper)
        ),
        caption(summary(s, gap), 13., WHITE),
    ));
    let rails = v.ui.railing_for == Some(s.id);
    panel = panel.child(
        line()
            .gap(4.)
            .child(
                button("Flight", !rails, true)
                    .key("stair-flight")
                    .on_press(|v: &mut Viewport| v.ui.railing_for = None),
            )
            .child(
                button("Railings", rails, true)
                    .key("stair-railings")
                    .on_press(move |v: &mut Viewport| v.ui.railing_for = Some(s.id)),
            ),
    );
    if rails {
        panel = panel.child(detail("Railings · looking up", sides(s)));
        if s.railing.sides != Sides::None {
            panel = panel
                .child(detail("Railing style", style(s)))
                .child(
                    detail(
                        "Rail height",
                        size_control(v, "Rail height", s.railing.height, 25, 500, 1800, |s| {
                            &mut s.railing.height
                        }),
                    )
                    .key("rail-height"),
                )
                .child(
                    detail(
                        "Inset from tread edge",
                        size_control(
                            v,
                            "Inset from tread edge",
                            s.railing.inset,
                            5,
                            30,
                            200,
                            |s| &mut s.railing.inset,
                        ),
                    )
                    .key("rail-inset"),
                );
        }
        return panel;
    }
    panel = panel.child(detail(
        status,
        action(
            if s.opening {
                "Disable opening"
            } else {
                "Cut upper slab"
            },
            |v| v.change_stair(|s| s.opening = !s.opening),
        )
        .key("stair-opening"),
    ));
    panel = panel.child(
        action("Reposition in plan", move |v| {
            v.cancel();
            v.stair_draft = s;
            v.message.clear();
            v.tool = Tool::Stair;
            v.follow_tool();
        })
        .key("stair-reposition"),
    );
    for (name, ctrl) in dimensions(v, s) {
        panel = panel.child(detail(name, ctrl));
    }
    panel.child(
        line()
            .gap(4.)
            .child(
                action("Reverse", move |v| {
                    v.change_stair(|s| {
                        let [_, a, b, _] = s.footprint(gap);
                        s.start = [0, 1].map(|i| ((a[i] + b[i]) * 0.5).round() as i32);
                        s.direction = s.direction.map(i32::saturating_neg);
                    })
                })
                .key("stair-reverse"),
            )
            .child(action("Delete stair", |v| v.command("delete")).key("stair-delete")),
    )
}
