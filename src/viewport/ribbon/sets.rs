//! Edit a draft independently of project history until Apply.
use super::*;
use crate::sheets::sets::{Page, SheetSet, naming};

impl Viewport {
    pub(in crate::viewport) fn active_set(&self) -> Option<&SheetSet> {
        let sets = &self.editor.plan.project.sheet_sets;
        match self.ui.sheet_set {
            Some(id) => sets.iter().find(|s| s.id == id),
            None => sets.first(),
        }
    }
    fn begin_set(&mut self, id: Option<u64>) {
        let (name, pages, rule) = self
            .editor
            .plan
            .project
            .sheet_sets
            .iter()
            .find(|s| Some(s.id) == id)
            .map(|s| (s.name.clone(), s.pages.clone(), s.file_rule.clone()))
            .unwrap_or_default();
        self.ui.set_pages = pages;
        self.ui.separate_files = rule.is_some();
        Form::SheetSet(id).open(self, &name, rule.as_deref().unwrap_or(naming::DEFAULT));
    }
    pub(super) fn save_set(&mut self, id: Option<u64>, name: String) -> Result<(), &'static str> {
        let project = &self.editor.plan.project;
        project.check_set_name(id, &name)?;
        if self.ui.set_pages.is_empty() {
            return Err("Choose at least one view");
        }
        let file_rule = if self.ui.separate_files {
            let rule = self.ui.second.text.trim();
            naming::validate(rule)?;
            Some(rule.to_owned())
        } else {
            None
        };
        let pages = self.ui.set_pages.clone();
        let mut saved = id;
        if let Some(id) = id {
            let index = project
                .sheet_sets
                .iter()
                .position(|s| s.id == id)
                .ok_or("Set no longer exists")?;
            self.editor.edit(|p| {
                p.project.sheet_sets[index] = SheetSet {
                    id,
                    name,
                    pages,
                    file_rule,
                }
            });
        } else {
            self.editor.edit(|p| {
                saved = Some(p.project.add_sheet_set(SheetSet {
                    id: 0,
                    name,
                    pages,
                    file_rule,
                }))
            });
        }
        self.ui.sheet_set = saved;
        Ok(())
    }
}

fn transition(label: &str, f: impl Fn(&mut Viewport) + 'static) -> El {
    button(label, false, true).on_press(move |s: &mut Viewport, tx: &mut Tx| {
        tx.instant();
        f(s)
    })
}

pub(super) fn tools(v: &Viewport, mut a: El) -> El {
    let sets = &v.editor.plan.project.sheet_sets;
    if !sets.is_empty() {
        a = a.child(picker(
            "set-picker",
            sets.iter()
                .map(|s| format!("{} · {}", s.name, s.pages.len()))
                .collect(),
            v.active_set()
                .and_then(|set| sets.iter().position(|s| s.id == set.id)),
            "Choose set",
            |s, i| s.ui.sheet_set = Some(s.editor.plan.project.sheet_sets[i].id),
        ));
    }
    a = a.child(transition("New", |s| s.begin_set(None)).key("new-set"));
    if let Some(set) = v.active_set() {
        let id = set.id;
        a = a.child(transition("Edit", move |s| s.begin_set(Some(id))).key("edit-set"));
        if set.file_rule.is_some() {
            a = a.child(caption(format!("{} PDFs", set.pages.len()), 12., MUTED));
        }
    }
    a
}

pub(super) fn options(id: Option<u64>, mut a: El) -> El {
    a = a
        .child(
            action("All", |s| {
                s.ui.set_pages = Page::catalog(&s.editor.plan.project)
            })
            .key("set-all"),
        )
        .child(action("Clear", |s| s.ui.set_pages.clear()).key("set-clear"))
        .child(
            action("Sort by number", |s| {
                s.ui.set_pages
                    .sort_by_key(|p| p.number(&s.editor.plan.project))
            })
            .key("sort-set"),
        );
    if let Some(id) = id {
        a = a
            .child(
                transition("Duplicate", |s| {
                    s.ui.form = Some(Form::SheetSet(None));
                    s.ui.first = TextEdit::new("");
                    s.message.clear();
                })
                .key("copy-set"),
            )
            .child(
                transition("Delete set", move |s| {
                    s.editor
                        .edit(|p| p.project.sheet_sets.retain(|set| set.id != id));
                    s.ui.sheet_set = None;
                    s.ui.form = None;
                    s.message = "Sheet set deleted · Undo to restore".into();
                })
                .key("delete-set"),
            );
    }
    a
}

fn output(v: &Viewport) -> El {
    let rule = v.ui.second.text.trim();
    let selected = match (v.ui.separate_files, rule) {
        (false, _) => 0,
        (_, naming::DEFAULT) => 1,
        (_, naming::PROJECT) => 2,
        _ => 3,
    };
    let mut bar = line()
        .px(12.)
        .h(48.)
        .w_full()
        .child(caption("Output", 13., MUTED))
        .child(picker(
            "pdf-mode",
            [
                "One PDF",
                "PDFs · page order",
                "PDFs · project name",
                "PDFs · custom rule",
            ]
            .map(String::from)
            .to_vec(),
            Some(selected),
            "Output",
            |s, i| {
                s.ui.separate_files = i != 0;
                if i != 0 {
                    s.ui.second = TextEdit::new(match i {
                        1 => naming::DEFAULT,
                        2 => naming::PROJECT,
                        _ => "",
                    });
                }
                s.message.clear();
            },
        ));
    if v.ui.separate_files {
        bar = bar.child(
            field(&v.ui.second, "second", "{number} - {name}")
                .w(310.)
                .on_edit(|s: &mut Viewport| {
                    s.message.clear();
                    &mut s.ui.second
                }),
        );
        let preview = match v.ui.set_pages.first() {
            Some(&page) => naming::filename(
                &v.editor.plan.project,
                &v.path,
                v.ui.first.text.trim(),
                rule,
                page,
                0,
            )
            .unwrap_or_else(String::from),
            None => "Choose a view to preview its filename".into(),
        };
        bar = bar.child(
            caption(preview.clone(), 13., INK)
                .grow(1.)
                .truncate()
                .help(preview),
        );
    } else {
        bar = bar.child(caption(
            "Combine the selected views into one PDF",
            13.,
            MUTED,
        ));
    }
    bar
}

pub(super) fn table(v: &Viewport) -> (El, String, String) {
    let project = &v.editor.plan.project;
    let pages = &v.ui.set_pages;
    let list = |key: &str| {
        col()
            .key(key.to_owned())
            .w_full()
            .grow(1.)
            .shrink()
            .scroll(rune::ScrollSpec::default())
    };
    let mut available = list("available-pages");
    let mut order = list("ordered-pages");
    for (i, page) in Page::catalog(project).into_iter().enumerate() {
        let position = pages.iter().position(|&p| p == page);
        let mut item = line().w_full().h(40.).px(12.).child(
            caption(
                page.label(project),
                13.,
                if position.is_some() { MUTED } else { INK },
            )
            .grow(1.)
            .truncate(),
        );
        if let Some(j) = position {
            item = item.child(caption(format!("Page {}", j + 1), 12., MUTED));
        } else {
            item = item
                .key(format!("add-page-{i}"))
                .cursor(Cursor::Pointer)
                .hover(rgb(0x363636))
                .child(caption("+ Add", 13., INK))
                .on_press(move |s: &mut Viewport| {
                    if !s.ui.set_pages.contains(&page) {
                        s.ui.set_pages.push(page);
                        s.message.clear();
                    }
                });
        }
        available = available.child(item);
    }
    for (i, page) in pages.iter().enumerate() {
        order = order.child(
            line()
                .key(format!("ordered-{i}"))
                .w_full()
                .h(40.)
                .px(12.)
                .child(caption(format!("{}", i + 1), 13., MUTED).w(26.))
                .child(caption(page.label(project), 13., INK).grow(1.).truncate())
                .child(
                    button("Up", false, i > 0)
                        .key(format!("page-up-{i}"))
                        .on_press(move |s: &mut Viewport| s.ui.set_pages.swap(i, i - 1)),
                )
                .child(
                    button("Down", false, i + 1 < pages.len())
                        .key(format!("page-down-{i}"))
                        .on_press(move |s: &mut Viewport| s.ui.set_pages.swap(i, i + 1)),
                )
                .child(
                    action("Remove", move |s| {
                        s.ui.set_pages.remove(i);
                    })
                    .key(format!("drop-page-{i}")),
                ),
        );
    }
    if pages.is_empty() {
        order = order.child(caption(
            "    Add views from the left in print order.",
            14.,
            MUTED,
        ));
    }
    let panel = |title: String, body: El| {
        col()
            .h_full()
            .grow(1.)
            .shrink()
            .child(line().h(44.).px(12.).child(caption(title, 14., INK)))
            .child(body)
    };
    (
        col().w_full().h_full().child(output(v)).child(
            row()
                .w_full()
                .grow(1.)
                .shrink()
                .child(panel("Available views".into(), available))
                .child(panel(
                    format!("Print order   ·   {} pages", pages.len()),
                    order,
                )),
        ),
        if v.message.is_empty() && v.ui.separate_files {
            "Filename fields   {project}   {set}   {page}   {number}   {name}     ·     .pdf added automatically".into()
        } else if v.message.is_empty() {
            "Choose views and enter a set name · Apply to keep changes".into()
        } else {
            v.message.clone()
        },
        "Esc to cancel".into(),
    )
}
