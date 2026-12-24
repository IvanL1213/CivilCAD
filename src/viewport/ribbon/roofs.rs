use super::*;
use crate::roofs::{Form, Roof};
fn forms(r: Roof) -> El {
    picker(
        "roof-form",
        Form::ALL.iter().map(|f| f.name().into()).collect(),
        Form::ALL.iter().position(|&f| f == r.form),
        "Shape",
        |s, i| s.change_roof(|r| r.form = Form::ALL[i]),
    )
}
fn pitch(v: &Viewport, r: Roof) -> El {
    stepper(
        v,
        "Pitch",
        format!("{}°", r.pitch),
        1,
        |d| (1..=75).contains(&(i32::from(r.pitch) + d)),
        |s, d| s.change_roof(|r| r.pitch = (i32::from(r.pitch) + d) as u16),
    )
}
fn overhang(v: &Viewport, r: Roof) -> El {
    stepper(
        v,
        "Overhang",
        format!("{} mm", r.overhang),
        50,
        |d| (0..=5000).contains(&(i32::from(r.overhang) + d)),
        |s, d| s.change_roof(|r| r.overhang = (i32::from(r.overhang) + d) as u16),
    )
}
pub(super) fn tools(v: &Viewport, mut row: El) -> El {
    let r = v.roof_draft;
    row = row.child(group("Roof by footprint", forms(r)));
    if r.form != Form::Flat {
        row = row.child(group("Pitch", pitch(v, r)).key("roof-pitch"));
    }
    row = row.child(group("Overhang", overhang(v, r)));
    if let Some(roof) = v.roof_from_walls() {
        row = row.child(group(
            "Placement",
            action("Use wall extents", move |s| s.finish_roof(roof))
                .key("roof-fit")
                .help("Use the bounding rectangle of all walls on this level"),
        ));
    }
    row
}
pub(super) fn details(v: &Viewport, mut panel: El, r: Roof) -> El {
    panel = panel.child(detail(format!("Roof R{}", r.id), forms(r)));
    panel = attach_controls(v, r, panel);
    if r.form != Form::Flat {
        panel = panel.child(detail("Pitch", pitch(v, r)).key("roof-pitch"));
    }
    panel
        .child(detail("Overhang", overhang(v, r)))
        .child(detail(
            "Base above level",
            stepper(
                v,
                "Base above level",
                format!("{} mm", r.base),
                100,
                |d| (-20000..=100000).contains(&(r.base + d)),
                |s, d| s.change_roof(|r| r.base += d),
            ),
        ))
        .child(detail(
            "Vertical thickness",
            stepper(
                v,
                "Vertical thickness",
                format!("{} mm", r.thickness),
                25,
                |d| (50..=1500).contains(&(i32::from(r.thickness) + d)),
                |s, d| s.change_roof(|r| r.thickness = (i32::from(r.thickness) + d) as u16),
            ),
        ))
        .child(detail(
            "Surface area",
            caption(format!("{:.2} m²", r.area()), 14., INK),
        ))
        .child(detail(
            "Volume",
            caption(format!("{:.3} m³", r.volume()), 14., INK),
        ))
        .child(action("Delete roof", |s| s.command("delete")).key("roof-delete"))
}

pub(super) fn wall_top(v: &Viewport, i: usize, panel: El) -> El {
    let p = &v.editor.plan;
    let l = &p.project.levels[p.level];
    let w = &l.walls[i];
    let roofs = l
        .roofs
        .iter()
        .filter(|r| r.covers(w))
        .copied()
        .collect::<Vec<_>>();
    if roofs.is_empty() {
        return panel;
    }
    let mut labels = vec!["Detached".into()];
    labels.extend(
        roofs
            .iter()
            .map(|r| format!("R{} · {}", r.id, r.form.name())),
    );
    let selected = roofs
        .iter()
        .position(|r| Some(r.id) == w.top_roof)
        .map_or(0, |i| i + 1);
    panel.child(detail(
        "Attach top",
        picker(
            "wall-top-roof",
            labels,
            Some(selected),
            "Roof",
            move |v, k| {
                let id = k.checked_sub(1).map(|j| roofs[j].id);
                v.editor
                    .edit(|p| p.project.levels[p.level].walls[i].top_roof = id);
            },
        ),
    ))
}

fn attach_controls(v: &Viewport, r: Roof, mut panel: El) -> El {
    let p = &v.editor.plan;
    let walls = &p.project.levels[p.level].walls;
    let attached = walls.iter().filter(|w| w.top_roof == Some(r.id)).count();
    let count = walls
        .iter()
        .filter(|w| w.top_roof.is_none() && r.covers(w))
        .count();
    if count > 0 {
        panel = panel.child(
            action(format!("Attach {count} wall tops"), move |s| {
                s.editor.edit(|p| {
                    for w in &mut p.project.levels[p.level].walls {
                        if w.top_roof.is_none() && r.covers(w) {
                            w.top_roof = Some(r.id);
                        }
                    }
                })
            })
            .key("roof-attach")
            .help("Attach unlinked walls fully covered by this roof on this level"),
        );
    }
    if attached > 0 {
        panel = panel.child(
            action(format!("Detach {attached} wall tops"), move |s| {
                s.editor.edit(|p| {
                    for w in &mut p.project.levels[p.level].walls {
                        if w.top_roof == Some(r.id) {
                            w.top_roof = None;
                        }
                    }
                })
            })
            .key("roof-detach"),
        );
    }
    panel
}
