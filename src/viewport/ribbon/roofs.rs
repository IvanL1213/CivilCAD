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
fn pitch(r: Roof) -> El {
    stepper(
        format!("{}°", r.pitch),
        1,
        |d| (1..=75).contains(&(i32::from(r.pitch) + d)),
        |s, d| s.change_roof(|r| r.pitch = (i32::from(r.pitch) + d) as u16),
    )
}
fn overhang(r: Roof) -> El {
    stepper(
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
        row = row.child(group("Pitch", pitch(r)).key("roof-pitch"));
    }
    row = row.child(group("Overhang", overhang(r)));
    let mut actions = line().gap(5.);
    if let Some(roof) = v.roof_from_walls() {
        actions = actions.child(
            action("Use wall extents", move |s| s.finish_roof(roof))
                .key("roof-fit")
                .help("Use the bounding rectangle of all walls on this level"),
        );
    }
    row.child(group(
        "Placement",
        actions.child(action("Cancel", Viewport::cancel).key("roof-cancel")),
    ))
}
pub(super) fn details(mut panel: El, r: Roof) -> El {
    panel = panel.child(detail(format!("Roof R{}", r.id), forms(r)));
    if r.form != Form::Flat {
        panel = panel.child(detail("Pitch", pitch(r)).key("roof-pitch"));
    }
    panel
        .child(detail("Overhang", overhang(r)))
        .child(detail(
            "Base above level",
            stepper(
                format!("{} mm", r.base),
                100,
                |d| (-20000..=100000).contains(&(r.base + d)),
                |s, d| s.change_roof(|r| r.base += d),
            ),
        ))
        .child(detail(
            "Vertical thickness",
            stepper(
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
