use super::*;
use crate::{compound::Layer, model::Property, rooms::Tag};
#[derive(Clone, Copy)]
pub(super) enum Form {
    Level,
    Type(usize, Option<usize>),
    Material(usize, Option<usize>),
    Room([f64; 2], Option<usize>),
}
pub(super) fn field(edit: &TextEdit, key: &str, name: &str) -> El {
    text_input(edit, rune::tok::type_::BODY)
        .single_line()
        .py(7.)
        .caret_color(rgb(WHITE))
        .selection_color(rgb(0x525252))
        .key(key.to_owned())
        .label(name.to_owned())
        .placeholder(name.to_owned(), rgb(MUTED))
        .color(rgb(INK))
        .fill(rgb(0x111111))
        .radius(5.)
        .size(185., 32.)
        .px(8.)
}
impl Form {
    pub(super) fn open(self, v: &mut Viewport, a: &str, b: &str) {
        v.ui.form = Some(self);
        v.ui.first = TextEdit::new(a);
        v.ui.second = TextEdit::new(b);
        v.message.clear()
    }
    fn apply(self, v: &mut Viewport, assign: bool) -> Result<(), &'static str> {
        let a = v.ui.first.text.trim().to_owned();
        let b = v.ui.second.text.trim().to_owned();
        let p = &v.editor.plan;
        let project = &p.project;
        match self {
            Self::Level => {
                if !a.is_empty() {
                    project.check_name(p.level, &a)?
                }
                v.editor
                    .edit(|p| p.project.levels[p.level].name = (!a.is_empty()).then_some(a));
                v.fit_preview()
            }
            Self::Type(i, k) => {
                project.check_type_name(k, &a)?;
                v.editor.edit(|p| {
                    if let Some(k) = k {
                        p.project.wall_types[k].name = a
                    } else {
                        p.project.create_type(p.level, i, a)
                    }
                })
            }
            Self::Material(kind, k) => {
                let m = project.check_material(&a, &b, k)?;
                v.editor.edit(|p| {
                    if let Some(k) = k {
                        p.project.materials[k] = m
                    } else {
                        if assign {
                            p.project.wall_types[kind].material = Some(p.project.materials.len())
                        }
                        p.project.materials.push(m)
                    }
                })
            }
            Self::Room(point, slot) => {
                let tag = Tag {
                    point,
                    number: a,
                    name: b,
                };
                tag.check()?;
                if project.levels[p.level]
                    .tags
                    .iter()
                    .enumerate()
                    .any(|(i, t)| Some(i) != slot && t.number.eq_ignore_ascii_case(&tag.number))
                {
                    return Err("Number already used on this level");
                }
                v.editor.edit(|p| {
                    let tags = &mut p.project.levels[p.level].tags;
                    if let Some(i) = slot {
                        tags[i] = tag
                    } else {
                        tags.push(tag)
                    }
                })
            }
        }
        v.ui.form = None;
        v.message.clear();
        Ok(())
    }
    fn submit(self, v: &mut Viewport, assign: bool) {
        if let Err(e) = self.apply(v, assign) {
            v.message = e.into()
        }
    }
    pub(super) fn controls(self, v: &Viewport, r: El) -> El {
        let (title, first, second) = match self {
            Self::Level => ("Level name", "Blank to reset", None),
            Self::Type(..) => ("Wall type", "Type name", None),
            Self::Material(..) => (
                "Material",
                "Material name",
                Some("Density · kg/m³ (optional)"),
            ),
            Self::Room(..) => ("Room label", "Number", Some("Room name")),
        };
        let mut a = line().child(
            field(&v.ui.first, "first", first)
                .on_edit(|s: &mut Viewport| &mut s.ui.first)
                .on_submit(move |s: &mut Viewport, tx| {
                    if second.is_some() {
                        tx.focus("second", false)
                    } else {
                        self.submit(s, true)
                    }
                }),
        );
        if let Some(name) = second {
            a = a.child(
                field(&v.ui.second, "second", name)
                    .on_edit(|s: &mut Viewport| &mut s.ui.second)
                    .on_submit(move |s: &mut Viewport, _| self.submit(s, true)),
            )
        }
        a = a.child(
            button(
                if matches!(self, Self::Material(_, None) | Self::Type(_, None)) {
                    "Create and assign"
                } else {
                    "Apply"
                },
                true,
                true,
            )
            .on_press(move |s: &mut Viewport| self.submit(s, true)),
        );
        if matches!(self, Self::Material(_, None)) {
            a = a.child(action("Add to library only", move |s| {
                self.submit(s, false)
            }))
        }
        r.child(group(
            title,
            a.child(action("Cancel", |s| {
                s.ui.form = None;
                s.message.clear()
            })),
        ))
    }
}
pub(super) fn stepper(
    value: impl Into<String>,
    step: i32,
    valid: impl Fn(i32) -> bool,
    change: impl Fn(&mut Viewport, i32) + Copy + 'static,
) -> El {
    let step_button = move |d| {
        button(if d < 0 { "−" } else { "+" }, false, valid(d))
            .on_press(move |s: &mut Viewport| change(s, d))
    };
    line()
        .child(step_button(-step))
        .child(caption(value, 13., INK))
        .child(step_button(step))
}
pub(super) fn material_tools(v: &Viewport, mut r: El) -> El {
    let p = &v.editor.plan;
    let project = &p.project;

    if let Some(k) = p.selected.and_then(|i| v.editor.walls()[i].wall_type) {
        r = materials(project, k, r)
    } else {
        r = r.child(group(
            "Core material & layers",
            caption("Select a wall with a named type", 13., MUTED),
        ))
    }
    for (k, q) in project.takeoff(p.level) {
        let mat = k.map(|k| &project.materials[k]);
        let mass = mat
            .and_then(|m| m.density)
            .map_or(String::new(), |d| format!(" · {:.2} kg", q.net * d as f64));
        r = r.child(group(
            mat.map_or("Unassigned", |m| m.name.as_str()),
            caption(
                format!("{} walls · {:.3} m³{mass}", q.count, q.net),
                13.,
                INK,
            ),
        ))
    }
    r.child(cmd(v, "materials", "Materials CSV"))
}

pub(super) fn detail(title: impl Into<String>, content: El) -> El {
    col()
        .w_full()
        .gap(6.)
        .child(caption(title, 12., MUTED))
        .child(content)
}

pub(super) fn inspector(v: &Viewport) -> Option<El> {
    if v.closing || v.ui.form.is_some() {
        return None;
    }
    let panel = col()
        .key("properties")
        .w(270.)
        .h_full()
        .padding(14.)
        .gap(14.)
        .fill(rgb(PANEL))
        .scroll(rune::ScrollSpec::default())
        .child(
            line()
                .child(caption("Properties", 16., WHITE).grow(1.))
                .child(
                    action("×", |s| {
                        if s.viewing_rooms() {
                            s.room = None
                        } else {
                            s.cancel()
                        }
                    })
                    .key("close-properties")
                    .label("Close properties")
                    .help("Close properties"),
                ),
        );
    let p = &v.editor.plan;
    if v.viewing_rooms() {
        return v.room.map(|i| room_details(v, panel, i));
    }
    if let Some(i) = p.footing {
        return Some(footings::details(v, i, panel));
    }
    if let Some(i) = p.beam {
        return Some(structure::beam_details(v, i, panel));
    }
    if let Some(c) = v.selected_column() {
        return Some(structure::details(v, c, panel));
    }
    let i = p.selected?;
    let project = &p.project;
    let mut r = panel;
    let w = &v.editor.walls()[i];
    let kind = w.wall_type;
    let core = kind.map_or(w.width, |k| project.wall_types[k].core());
    let extra = w.width - core;
    r = r.child(detail(
        format!(
            "Wall {}  ·  {:.2} m  ·  {:.1}°",
            w.id,
            w.length(),
            w.angle()
        ),
        line()
            .child(action("+ Door", |s| s.command("door")))
            .child(action("+ Window", |s| s.command("window"))),
    ));
    r = r.child(detail(
        format!("Length · {:.3} m", w.length()),
        line()
            .child(action("Set length", move |s| s.begin_length(i)).key("set-length"))
            .child(action("Dimension", |s| s.command("dimension-wall"))),
    ));
    r = r.child(detail(
        if let Some(k) = kind {
            let count = project
                .levels
                .iter()
                .flat_map(|l| &l.walls)
                .filter(|w| w.wall_type == Some(k))
                .count();
            format!("Shared core width · {count} walls")
        } else {
            "Width".to_owned()
        },
        stepper(
            format!("{core} mm"),
            50,
            |d| if d < 0 { core > 50 } else { w.width < 1000 },
            move |s, d| {
                s.editor.edit(|p| {
                    let width = (p.project.levels[p.level].walls[i].width as i32 + d)
                        .clamp(50 + extra as i32, 1000);
                    p.project.set_width(p.level, i, width as u16)
                })
            },
        ),
    ));
    if !w.to_next {
        let height = w.height as i32;
        let min = w.minimum_height();
        r = r.child(detail(
            "Height",
            stepper(
                format!("{height} mm"),
                100,
                |d| if d < 0 { height > min } else { height < 20000 },
                move |s, d| {
                    s.editor.edit(|p| {
                        p.project.levels[p.level].walls[i].height =
                            (height + d).clamp(min, 20000) as u16
                    })
                },
            ),
        ))
    }
    if p.level + 1 < project.levels.len() {
        r = r.child(detail("Wall top", link(v, Some(i))))
    }
    let mut types = col().w_full().gap(4.).child(action("New type", move |s| {
        Form::Type(i, None).open(s, "", "")
    }));
    if let Some(k) = kind {
        types = types
            .child(action("Rename", move |s| {
                let name = s.editor.plan.project.wall_types[k].name.clone();
                Form::Type(i, Some(k)).open(s, &name, "")
            }))
            .child(action("Detach", move |s| {
                s.editor.edit(|p| p.project.assign_type(p.level, i, None))
            }))
    }
    for (k, t) in project.wall_types.iter().enumerate() {
        types = types.child(
            button(
                format!("{} · {} mm", t.name, t.width),
                kind == Some(k),
                true,
            )
            .on_press(move |s: &mut Viewport| {
                s.editor
                    .edit(|p| p.project.assign_type(p.level, i, Some(k)))
            }),
        )
    }
    r = r.child(detail("Wall type", types));
    for ins in &w.inserts {
        let id = ins.id;
        let active = v.ui.opening == Some(id);
        r = r.child(detail(
            "Opening",
            button(format!("{:?} #{id}", ins.kind), active, true)
                .on_press(move |s: &mut Viewport| s.ui.opening = (!active).then_some(id)),
        ));
        if !active {
            continue;
        }
        for (field, value) in [
            (Property::Offset, ins.offset),
            (Property::Width, ins.width),
            (Property::Height, ins.height),
            (Property::Sill, ins.sill),
        ] {
            if field == Property::Sill && ins.kind == Opening::Door {
                continue;
            }
            r = r.child(detail(
                format!("{field:?}"),
                stepper(
                    format!("{value} mm"),
                    100,
                    |d| w.fits(&ins.changed(field, d)),
                    move |s, d| {
                        s.editor
                            .edit(|p| p.project.levels[p.level].walls[i].adjust(id, field, d))
                    },
                ),
            ))
        }
        if ins.kind == Opening::Door {
            for (hinge, name) in [(true, "Flip hinge"), (false, "Flip swing")] {
                r = r.child(action(name, move |s| {
                    s.editor.edit(|p| {
                        if let Some(o) = p.project.levels[p.level].walls[i]
                            .inserts
                            .iter_mut()
                            .find(|o| o.id == id)
                        {
                            if hinge {
                                o.hinge_at_end = !o.hinge_at_end
                            } else {
                                o.swing_left = !o.swing_left
                            }
                        }
                    })
                }))
            }
        }
        r = r.child(action("Remove opening", move |s| {
            s.editor.edit(|p| {
                p.project.levels[p.level].walls[i]
                    .inserts
                    .retain(|o| o.id != id)
            })
        }))
    }
    Some(r)
}
fn materials(project: &Project, k: usize, mut r: El) -> El {
    let t = &project.wall_types[k];
    let current = t.material;
    let mut a = line().child(action("New material", move |s| {
        Form::Material(k, None).open(s, "", "")
    }));
    if let Some(m) = current {
        a = a.child(action("Edit", move |s| {
            let mat = s.editor.plan.project.materials[m].clone();
            Form::Material(k, Some(m)).open(
                s,
                &mat.name,
                &mat.density.map_or(String::new(), |d| d.to_string()),
            )
        }))
    }
    for choice in std::iter::once(None).chain((0..project.materials.len()).map(Some)) {
        a = a.child(
            button(
                choice.map_or("Unassigned", |i| project.materials[i].name.as_str()),
                choice == current,
                true,
            )
            .on_press(move |s: &mut Viewport| {
                s.editor.edit(|p| p.project.wall_types[k].material = choice)
            }),
        )
    }
    r = r.child(group(format!("{} · Core material", t.name), a));
    let mut add = line();
    for left in [true, false] {
        add = add.child(
            button(
                if left { "+ Left" } else { "+ Right" },
                false,
                t.width <= 990,
            )
            .on_press(move |s: &mut Viewport| {
                s.editor.edit(|p| {
                    p.project.change_layers(k, |l| {
                        l.push(Layer {
                            left,
                            width: 10,
                            material: None,
                        })
                    })
                })
            }),
        )
    }
    r = r.child(group(
        format!("{} layers · {} mm", 1 + t.layers.len(), t.width),
        add,
    ));
    for (i, l) in t.layers.iter().enumerate() {
        let count = project.materials.len();
        let a = line()
            .child(action(if l.left { "Left" } else { "Right" }, move |s| {
                s.editor
                    .edit(|p| p.project.change_layers(k, |ls| ls[i].left = !ls[i].left))
            }))
            .child(stepper(
                format!("{} mm", l.width),
                5,
                |d| if d < 0 { l.width > 5 } else { t.width <= 995 },
                move |s, d| {
                    s.editor.edit(|p| {
                        p.project
                            .change_layers(k, |ls| ls[i].width = (ls[i].width as i32 + d) as u16)
                    })
                },
            ))
            .child(action(
                l.material
                    .map_or("Unassigned", |m| project.materials[m].name.as_str()),
                move |s| {
                    s.editor.edit(|p| {
                        p.project.change_layers(k, |ls| {
                            let next = ls[i].material.map_or(0, |m| m + 1);
                            ls[i].material = (next < count).then_some(next)
                        })
                    })
                },
            ))
            .child(action("Remove", move |s| {
                s.editor.edit(|p| {
                    p.project.change_layers(k, |ls| {
                        ls.remove(i);
                    })
                })
            }));
        r = r.child(group(format!("Finish {}", i + 1), a))
    }
    r
}
