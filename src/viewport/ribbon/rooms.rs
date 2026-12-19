use super::*;
use crate::{
    rooms::Assignments,
    schedule::{Column, Status},
};
impl Viewport {
    pub(in crate::viewport) fn options(&self) -> crate::schedule::Options {
        crate::schedule::Options {
            query: self.ui.search.text.clone(),
            ..self.schedule.clone()
        }
    }
}
pub(super) fn rooms(v: &Viewport, mut r: El) -> El {
    let p = &v.editor.plan;
    let l = &p.project.levels[p.level];
    if v.tool == Tool::Schedule {
        let mut filters = line();
        for status in [
            None,
            Some(Status::Placed),
            Some(Status::Unnamed),
            Some(Status::Review),
        ] {
            filters = filters.child(
                button(
                    status.map_or("All", Status::label),
                    v.schedule.filter == status,
                    true,
                )
                .on_press(move |s: &mut Viewport| s.schedule.filter = status),
            )
        }
        filters = filters.child(
            button(
                format!("Only {}", l.title(p.level)),
                v.schedule.current_only,
                true,
            )
            .on_press(|s: &mut Viewport| s.schedule.current_only = !s.schedule.current_only),
        );
        return r
            .child(group(
                "Search · ⌘/Ctrl F",
                field(&v.ui.search, "search", "Name, number or level")
                    .on_edit(|s: &mut Viewport| &mut s.ui.search)
                    .on_submit(|_: &mut Viewport, tx| tx.blur()),
            ))
            .child(group("Filter", filters))
            .child(group(
                "Visible rows",
                commands(
                    v,
                    &[
                        ("table-csv", "CSV"),
                        ("table-pdf", "A3 PDF"),
                        ("escape", "Back to plan"),
                    ],
                ),
            ));
    }
    let rooms = v.rooms();
    let area = rooms.iter().map(|r| r.area).sum::<f64>();
    r = r.child(group(
        format!("{} rooms  ·  {area:.2} m²", rooms.len()),
        commands(v, &[("rooms", "Rooms"), ("schedule", "Room schedule")]),
    ));
    if v.slab_selected {
        return r;
    }
    if let Some(slab) = &l.slab {
        let t = slab.thickness_mm as i32;
        r = r.child(group(
            if rooms.is_empty() {
                "Slab · no closed rooms".into()
            } else {
                format!(
                    "Slab  ·  {:.3} m³",
                    slab.volume(p.project.slab_area(p.level))
                )
            },
            slab_controls(t),
        ))
    } else {
        r = r.child(group(
            "Floor",
            button("+ Slab under all rooms", false, !rooms.is_empty())
                .on_press(|s: &mut Viewport| s.editor.edit(|p| p.project.add_slab(p.level, 200))),
        ))
    }
    if !v.viewing_rooms() {
        return r;
    }
    let assigned = Assignments::new(&rooms, &l.tags);
    let destination = v
        .room
        .filter(|&i| {
            i < rooms.len()
                && !assigned.conflict[i]
                && assigned.slots[i].is_none()
                && rooms[i].label.1 > 0.
        })
        .map(|i| rooms[i].label.0);
    if !assigned.unresolved.is_empty() {
        let i = v.ui.unresolved_index.min(assigned.unresolved.len() - 1);
        let k = assigned.unresolved[i];
        let labels = assigned
            .unresolved
            .iter()
            .map(|&i| l.tags[i].title())
            .collect();
        let mut a = line().child(picker("label-picker", labels, Some(i), "Label", |s, i| {
            s.ui.unresolved_index = i
        }));
        if let Some(point) = destination {
            a = a.child(action("Assign here", move |s| {
                s.editor
                    .edit(|p| p.project.levels[p.level].tags[k].point = point)
            }))
        }
        r = r.child(group("Unassigned labels", a.child(remove_tag(k, "Remove"))))
    }
    if !rooms.is_empty() {
        let labels = rooms
            .iter()
            .enumerate()
            .map(|(i, room)| format!("{} · {:.2} m²", assigned.title(&l.tags, i), room.area))
            .collect();
        r = r.child(group(
            "Selected room",
            picker("room-picker", labels, v.room, "Choose room", |s, i| {
                s.room = Some(i)
            }),
        ))
    }
    r
}
fn remove_tag(k: usize, label: &str) -> El {
    action(label, move |s| {
        s.editor.edit(|p| {
            p.project.levels[p.level].tags.remove(k);
        })
    })
}
pub(super) fn table(v: &Viewport) -> (El, String, String) {
    let p = &v.editor.plan;
    let options = v.options();
    let rows = options.rows(&p.project, p.level);
    let (count, area, pending) = crate::schedule::totals(&rows);
    let columns = [
        (Column::Level, "Level", 142.),
        (Column::Number, "Number", 104.),
        (Column::Name, "Name", 200.),
        (Column::Area, "Area (m²)", 108.),
        (Column::Perimeter, "Perimeter (m)", 128.),
        (Column::Status, "Status", 100.),
    ];
    let mut header = line().px(12.).h(42.);
    for (c, n, w) in columns {
        let suffix = if options.sort != c {
            ""
        } else if options.reverse {
            " ↓"
        } else {
            " ↑"
        };
        header = header.child(
            button(format!("{n}{suffix}"), options.sort == c, true)
                .w(w)
                .on_press(move |s: &mut Viewport| {
                    s.schedule.reverse = s.schedule.sort == c && !s.schedule.reverse;
                    s.schedule.sort = c
                }),
        )
    }
    let mut body = col()
        .key("room-table")
        .w_full()
        .grow(1.)
        .shrink()
        .scroll(rune::ScrollSpec::default());
    if rows.is_empty() {
        body = body.child(caption("   No rooms match this view.", 14., MUTED))
    }
    for (i, r) in rows.into_iter().enumerate() {
        let measure = |n: Option<f64>| n.map_or("—".into(), |v| format!("{v:.2}"));
        let (floor, room) = (r.level, r.room);
        let mut a = line()
            .key(format!("row-{i}"))
            .h(36.)
            .px(12.)
            .w_full()
            .cursor(Cursor::Pointer)
            .hover(rgb(0x363636))
            .fill(rgb(if i % 2 == 0 { 0x1e1e1e } else { 0x171717 }))
            .on_press(move |s: &mut Viewport| {
                s.cancel();
                s.editor.plan.level = floor;
                s.tool = Tool::Rooms;
                s.ui.tab = Rooms;
                s.room = room;
                if let Some(([x, y], radius)) = room.and_then(|j| s.rooms().get(j).map(|r| r.label))
                {
                    let scale = (125000. / radius.max(10.) as f32).clamp(0.01, 256.);
                    s.camera = Camera {
                        scale,
                        offset: point(-x as f32, y as f32) * (scale / 1000.),
                    }
                }
            });
        for ((_, _, w), value) in columns.into_iter().zip([
            p.project.levels[floor].title(floor),
            r.number.clone(),
            r.display_name(),
            measure(r.area),
            measure(r.perimeter),
            r.status.label().into(),
        ]) {
            a = a.child(
                el().w(w)
                    .center()
                    .child(caption(value, 13., INK).truncate()),
            )
        }
        body = body.child(a)
    }
    (
        col().w_full().h_full().child(header).child(body),
        format!("{count} rooms  ·  {area:.2} m²  ·  {pending} unplaced labels"),
        "Select a row to open its plan".into(),
    )
}

pub(super) fn room_details(v: &Viewport, mut r: El, i: usize) -> El {
    let p = &v.editor.plan;
    let l = &p.project.levels[p.level];
    let rooms = v.rooms();
    let assigned = Assignments::new(&rooms, &l.tags);

    let slot = assigned.slots[i];
    let (point, radius) = rooms[i].label;
    if !assigned.conflict[i] && radius > 0. {
        let mut a = line().child(action(
            if slot.is_some() {
                "Edit label"
            } else {
                "Name room"
            },
            move |s| {
                let tag =
                    slot.map(|k| s.editor.plan.project.levels[s.editor.plan.level].tags[k].clone());
                Form::Room(point, slot).open(
                    s,
                    tag.as_ref().map_or("", |t| &t.number),
                    tag.as_ref().map_or("", |t| &t.name),
                )
            },
        ));
        if let Some(k) = slot {
            a = a.child(remove_tag(k, "Clear"))
        }
        r = r.child(detail(
            format!(
                "{} · {:.2} m² · {:.2} m perimeter",
                assigned.title(&l.tags, i),
                rooms[i].area,
                rooms[i].perimeter()
            ),
            a,
        ))
    } else {
        r = r.child(caption(
            if assigned.conflict[i] {
                "Multiple labels · see Rooms"
            } else {
                "No interior label point"
            },
            13.,
            INK,
        ))
    }

    r
}

pub(super) fn slab_controls(t: i32) -> El {
    line()
        .child(stepper(
            format!("{t} mm"),
            25,
            move |d| (50..=1000).contains(&(t + d)),
            move |s, d| {
                s.editor.edit(|p| {
                    if let Some(slab) = &mut p.project.levels[p.level].slab {
                        slab.thickness_mm = (t + d) as u16
                    }
                })
            },
        ))
        .child(action("Remove slab", |s| {
            s.editor.edit(|p| p.project.levels[p.level].slab = None);
            if s.slab_selected {
                s.clear_3d_selection();
            }
        }))
}
