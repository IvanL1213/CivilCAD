//! The frame around the drawing: header, dialogs, notices and the empty state.
//! Everything here overlays or keeps its place, so using it never moves the model.
use super::*;
use rune::{LiveRegion, PopupItem, PopupMenu};

const SCRIM: u32 = 0x000000;
const CARD: u32 = 0x232323;
const EDGE: u32 = 0x464646;
const PROBLEM: u32 = 0xffb4a8;

fn rule() -> El {
    el().size(1., 18.).fill(rgb(0x393939))
}

fn file_menu(enabled: bool) -> El {
    let items = [
        ("new", "New", "mod+n"),
        ("open", "Open…", "mod+o"),
        ("s", "Save", "mod+s"),
        ("save-as", "Save as…", "mod+shift+s"),
    ];
    if !(rune::popup_menu_supported() || cfg!(test)) {
        return items.into_iter().fold(line(), |row, (key, name, _)| {
            row.child(
                button(name, false, enabled)
                    .key(format!("file-{key}"))
                    .on_press(move |s: &mut Viewport| s.command(key)),
            )
        });
    }
    let mut menu = PopupMenu::new();
    for (key, name, shortcut) in items {
        if key == "s" {
            menu = menu.separator();
        }
        let mut item = PopupItem::new(key, name);
        if let Ok(shortcut) = shortcut.parse() {
            item = item.key_equivalent(shortcut);
        }
        menu = menu.item(item);
    }
    button("File   ▾", false, enabled)
        .key("file-menu")
        .help("New, open or save a project")
        .on_press(move |_: &mut Viewport, tx: &mut Tx| {
            tx.popup_menu(
                menu.clone(),
                "file-menu",
                move |s: &mut Viewport, picked, _| {
                    if let Some((key, ..)) = items.iter().find(|(key, ..)| Some(*key) == picked) {
                        s.command(key)
                    }
                },
            )
        })
}

pub(super) fn header(v: &Viewport, compact: bool) -> El {
    // Full-page editors hold a draft, so leaving goes through their Apply and Cancel.
    let enabled = !full_page(v);
    let dirty = v.dirty();
    let mut quick = line()
        .gap(2.)
        .child(file_menu(enabled))
        .child(rule().ml(6.).mr(2.));
    for (key, name, tip, ready) in [
        ("s", "Save", "Save · ⌘/Ctrl S", dirty),
        ("z", "Undo", "Undo · ⌘/Ctrl Z", v.editor.can_step(false)),
        ("y", "Redo", "Redo · ⌘/Ctrl ⇧ Z", v.editor.can_step(true)),
    ] {
        let ready = ready && enabled;
        let b = el()
            .key(format!("cmd-{key}"))
            .role("button")
            .label(name)
            .help(tip)
            .size(30., 30.)
            .radius(5.)
            .center()
            .child(
                rune::icon(icons::symbol(key).unwrap(), 18.).color(rgb(if ready {
                    INK
                } else {
                    0x6a6a6a
                })),
            );
        quick = quick.child(if ready {
            b.focusable(true)
                .cursor(Cursor::Pointer)
                .hover(rgb(0x333333))
                .on_press(move |s: &mut Viewport, tx: &mut Tx| {
                    tx.instant();
                    s.command(key)
                })
        } else {
            b.disabled(true)
        });
    }
    let mut tabs = strip("tabs").grow(1.).shrink().h(HEADER);
    for tab in TABS {
        let active = v.ui.tab == tab;
        let mut b = el()
            .key(format!("tab-{tab:?}"))
            .role("tab")
            .label(format!("{tab:?}"))
            .h(HEADER)
            .px(if compact { 6. } else { 11. })
            .center()
            .fill(rgb(if active { PANEL } else { 0x101010 }))
            .child(caption(
                format!("{tab:?}"),
                13.,
                if !enabled {
                    0x828282
                } else if active {
                    WHITE
                } else {
                    INK
                },
            ))
            .child(
                el().h(2.)
                    .w_full()
                    .absolute(0., HEADER - 2.)
                    .fill(rgb(if active { WHITE } else { 0x101010 })),
            );
        if active {
            b = b.current(rune::Current::Page);
        }
        tabs = tabs.child(if enabled {
            b.focusable(true)
                .cursor(Cursor::Pointer)
                .hover(rgb(0x292929))
                .on_press(move |s: &mut Viewport| s.ui.tab = tab)
        } else {
            b.disabled(true)
        });
    }
    let state = if dirty { "Edited" } else { "Saved" };
    let document = line()
        .key("document")
        .gap(8.)
        .shrink()
        .max_w(if compact { 84. } else { 260. })
        .help(format!("{state} · {}", v.path.display()))
        .child(caption(v.document(), 13., INK).truncate().shrink())
        .child(match (dirty, compact) {
            (true, true) => caption("●", 12., MUTED).w(10.),
            (true, false) => caption("Edited", 12., MUTED).w(38.),
            (false, _) => el().w(if compact { 10. } else { 38. }),
        });
    line()
        .h(HEADER)
        .px(12.)
        .gap(10.)
        .child(quick)
        .child(tabs)
        .child(document)
}

/// These editors need the whole workspace. Every other form is a dialog.
pub(super) fn full_page(v: &Viewport) -> bool {
    matches!(v.ui.form, Some(Form::SheetSet(_) | Form::Metadata))
}

pub(super) fn dialog(
    title: impl Into<String>,
    body: El,
    actions: El,
    dismiss: impl Fn(&mut Viewport) + 'static,
) -> El {
    let title = title.into();
    el().key("scrim")
        .pin(Some(0.), Some(0.), Some(0.), Some(0.))
        .center()
        .fill(rgb(SCRIM).alpha(0.55))
        .child(
            col()
                .key("dialog")
                .role("dialog")
                .label(title.clone())
                .w(440.)
                .padding(20.)
                .gap(16.)
                .radius(10.)
                .fill(rgb(CARD))
                .border(1., rgb(EDGE))
                .modal(false, dismiss)
                .child(caption(title, 16., WHITE))
                .child(body)
                .child(actions),
        )
}
/// Space for a problem stays reserved, so buttons do not jump when one appears.
pub(super) fn problem(message: &str) -> El {
    el().key("dialog-problem")
        .w_full()
        .min_h(18.)
        .live_region(LiveRegion::Assertive)
        .child(prose(message, 13., PROBLEM))
}

pub(super) fn unsaved(v: &Viewport) -> El {
    let next = match v.after {
        session::After::Close => "closing",
        session::After::New => "starting a new project",
        session::After::Open => "opening another project",
    };
    let done = |s: &mut Viewport, tx: &mut Tx| {
        if s.finish_leaving() {
            tx.quit()
        }
    };
    let mut body = col().w_full().gap(8.).child(prose(
        format!("Your changes will be lost if you don't save them before {next}."),
        13.,
        INK,
    ));
    if !v.message.is_empty() {
        body = body.child(problem(&v.message));
    }
    let save_as = v.message.contains("blocked") || v.message.contains("failed");
    dialog(
        format!("Save changes to {}?", v.document()),
        body,
        line()
            .w_full()
            .gap(8.)
            .child(
                button("Don't save", false, true)
                    .key("close-discard")
                    .on_press(done),
            )
            .child(el().grow(1.))
            .child(action("Cancel", keep_working).key("close-cancel"))
            .child(
                button(if save_as { "Save as…" } else { "Save" }, true, true)
                    .key("close-save")
                    .on_press(move |s: &mut Viewport, tx: &mut Tx| {
                        s.command(if save_as { "save-as" } else { "s" });
                        if !s.dirty() {
                            done(s, tx)
                        }
                    }),
            ),
        keep_working,
    )
}
fn keep_working(s: &mut Viewport) {
    s.closing = false;
    s.after = Default::default();
}

/// Feedback appears where the work is, above the drawing's bottom edge.
pub(super) fn notice(v: &Viewport) -> Option<El> {
    let (message, is_problem) = v
        .notice()
        .filter(|_| !v.closing && (full_page(v) || !v.ui.form_open()))?;
    let mut card = line()
        .key("notice")
        .hit()
        .h(38.)
        .pl(14.)
        .pr(5.)
        .gap(8.)
        .radius(8.)
        .max_w(v.visible().size.width - 32.)
        .fill(rgb(CARD))
        .border(1., rgb(if is_problem { PROBLEM } else { EDGE }))
        .live_region(if is_problem {
            LiveRegion::Assertive
        } else {
            LiveRegion::Polite
        })
        .child(
            caption(message.clone(), 13., if is_problem { PROBLEM } else { INK })
                .truncate()
                .shrink()
                .help(message.clone()),
        );
    if message.starts_with("Exported")
        && let Some(path) = v.exported.clone()
    {
        card = card.child(
            button("Show in folder", false, true)
                .key("reveal-export")
                .on_press(move |s: &mut Viewport, tx: &mut Tx| {
                    if tx.reveal_path(&path).is_err() {
                        s.message = format!("Open failed · {}", path.display());
                    }
                }),
        );
    } else if v.can_restore() {
        card = card.child(action("Undo", |s| s.command("z")).key("notice-undo"));
    }
    card = card.child(
        button("×", false, true)
            .key("dismiss-notice")
            .label("Dismiss message")
            .help("Dismiss")
            .on_press(Viewport::dismiss_notice),
    );
    Some(
        row()
            .pin(Some(0.), None, None, Some(14.))
            .w(v.visible().size.width)
            .justify_center()
            .child(card),
    )
}

/// The first screen offers the ways a project usually begins.
pub(super) fn empty(v: &Viewport) -> Option<El> {
    if !v.blank() || v.tool != Tool::Select {
        return None;
    }
    let start = |key: &'static str, name: &'static str, primary: bool| {
        button(name, primary, true)
            .key(format!("start-{key}"))
            .h(32.)
            .px(14.)
            .on_press(move |s: &mut Viewport| {
                s.ui.tab = Draw;
                s.command(key)
            })
    };
    Some(
        el().key("empty-state")
            .pin(Some(0.), Some(0.), Some(0.), Some(0.))
            .center()
            .child(
                col()
                    .center()
                    .gap(14.)
                    .padding(22.)
                    .radius(10.)
                    .fill(rgb(0x151515))
                    .border(1., rgb(0x303030))
                    .child(caption("Start your plan", 18., WHITE))
                    .child(caption(
                        "Draw from scratch, trace a DXF drawing, or continue a project.",
                        13.,
                        MUTED,
                    ))
                    .child(
                        line()
                            .gap(8.)
                            .child(start("w", "Draw a wall", true))
                            .child(start("import-dxf", "Import DXF…", false))
                            .child(start("open", "Open project…", false)),
                    ),
            ),
    )
}
