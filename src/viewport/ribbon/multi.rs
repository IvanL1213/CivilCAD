use super::*;
use selection::{Category, Field};

pub(super) fn inspector(v: &Viewport, mut panel: El) -> El {
    let project = &v.editor.plan.project;
    let selected = selection::items(project, &v.multi);
    let count = selected.len();
    panel = panel.child(caption(format!("{count} selected"), 15., WHITE));
    let mut groups = col().w_full().gap(5.);
    for category in Category::ALL {
        let n = selected.iter().filter(|i| i.kind == category).count();
        if n == 0 {
            continue;
        }
        let mut row =
            line().child(caption(format!("{}  ·  {n}", category.name()), 13., INK).grow(1.));
        if n < count {
            row = row
                .child(
                    action("Only", move |s| s.filter_selection(category, true))
                        .key(format!("only-{category:?}"))
                        .help(format!("Keep only {}", category.name())),
                )
                .child(
                    action("−", move |s| s.filter_selection(category, false))
                        .key(format!("omit-{category:?}"))
                        .help(format!("Deselect {}", category.name())),
                );
        }
        groups = groups.child(row.key(format!("category-{category:?}")));
    }
    panel = panel.child(detail("Categories", groups).key("multi-categories"));
    if count > 0 && selected.iter().all(|i| i.kind == Category::Beam) {
        panel = panel.child(structure::Ends::Selection.control(v));
    }
    let mut editable = false;
    for field in Field::ALL {
        let Some(values) = selected
            .iter()
            .map(|i| i.values[field as usize])
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let Some(first) = values.first() else {
            continue;
        };
        let label = if values.iter().all(|val| val == first) {
            format!("{first} mm")
        } else {
            "Varies".to_owned()
        };
        let step = field.step();
        let mut controls = line();
        for delta in [-step, step] {
            if delta > 0 {
                controls = controls.child(caption(label.clone(), 13., WHITE).grow(1.));
            }
            controls = controls.child(
                action(format!("{delta:+}"), move |s| {
                    s.adjust_selection(field, delta)
                })
                .key(format!("adjust-{field:?}-{delta}"))
                .help(format!(
                    "Adjust {field:?} by {delta} mm for all selected elements"
                )),
            );
        }
        editable = true;
        panel = panel
            .child(detail(format!("{field:?}  ·  mm"), controls).key(format!("multi-{field:?}")));
    }
    if !editable {
        panel =
            panel.child(caption("No shared editable dimensions", 12., MUTED).key("no-dimensions"));
    }
    let ids = &v.multi;
    let mut beams = 0;
    let mut pads = 0;
    let mut openings = 0;
    let mut dimensions = 0;
    for l in &project.levels {
        beams += l
            .beams
            .iter()
            .filter(|b| !ids.contains(&b.id) && b.supports.iter().any(|id| ids.contains(id)))
            .count();
        pads += l
            .footings
            .iter()
            .filter(|f| !ids.contains(&f.id) && f.host.is_some_and(|id| ids.contains(&id)))
            .count();
        openings += l
            .walls
            .iter()
            .filter(|w| ids.contains(&w.id))
            .map(|w| w.inserts.len())
            .sum::<usize>();
        dimensions += l
            .dimensions
            .iter()
            .filter(|d| {
                d.anchors
                    .iter()
                    .any(|a| a.host().is_some_and(|id| ids.contains(&id)))
            })
            .count();
    }
    let mut effects = col().w_full().gap(4.);
    for (name, n) in [
        ("Connected beams removed", beams),
        ("Footings detached", pads),
        ("Openings removed", openings),
        ("Dimensions removed", dimensions),
    ] {
        if n > 0 {
            effects = effects.child(caption(format!("{name}  ·  {n}"), 12., INK));
        }
    }
    if beams + pads + openings + dimensions > 0 {
        panel = panel.child(detail("If deleted", effects).key("deletion-effects"));
    }
    panel.child(
        button(format!("Delete {count} elements"), false, true)
            .key("delete-selection")
            .on_press(|s: &mut Viewport, tx: &mut Tx| {
                tx.instant();
                s.delete_selection()
            }),
    )
}
