use super::*;
use crate::metadata::{Logo, Metadata, Revision};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Draft {
    fields: [TextEdit; 6],
    logos: [Option<Arc<Logo>>; 2],
    revisions: Vec<[TextEdit; 6]>,
}

pub(super) fn open(v: &mut Viewport) {
    let m = &v.editor.plan.project.metadata;
    v.ui.metadata = Draft {
        fields: [
            &m.project,
            &m.client,
            &m.contact,
            &m.consultant,
            &m.suitability,
            &m.status,
        ]
        .map(|s| TextEdit::new(s)),
        logos: m.logos.clone(),
        revisions: m
            .revisions
            .iter()
            .map(|r| {
                [
                    &r.code,
                    &r.by,
                    &r.checked,
                    &r.approved,
                    &r.date,
                    &r.description,
                ]
                .map(|s| TextEdit::new(s))
            })
            .collect(),
    };
    Form::Metadata.open(v, "", "");
}

pub(super) fn apply(v: &mut Viewport) -> Result<(), &'static str> {
    let d = &v.ui.metadata;
    let strings = |edits: &[TextEdit; 6]| edits.each_ref().map(|e| e.text.trim().to_owned());
    let [project, client, contact, consultant, suitability, status] = strings(&d.fields);
    let m = Metadata {
        project,
        client,
        contact,
        consultant,
        suitability,
        status,
        logos: d.logos.clone(),
        revisions: d
            .revisions
            .iter()
            .map(|row| {
                let [code, by, checked, approved, date, description] = strings(row);
                Revision {
                    code,
                    by,
                    checked,
                    approved,
                    date,
                    description,
                }
            })
            .collect(),
    };
    m.check()?;
    v.editor.edit(|p| p.project.metadata = m);
    Ok(())
}

pub(super) fn table(v: &Viewport) -> (El, String, String) {
    let d = &v.ui.metadata;
    let mut body = col()
        .key("metadata-body")
        .w_full()
        .h_full()
        .px(22.)
        .py(12.)
        .gap(8.)
        .scroll(rune::ScrollSpec::default());
    for (i, name) in [
        "Project · 64",
        "Client · 40",
        "Client contact · 48",
        "Consultant · 40",
        "Suitability · 6",
        "Issue status · 32",
    ]
    .into_iter()
    .enumerate()
    {
        body = body.child(
            line().h(34.).child(caption(name, 13., INK).w(160.)).child(
                field(&d.fields[i], &format!("metadata-{i}"), name)
                    .w(420.)
                    .on_edit(move |s: &mut Viewport| &mut s.ui.metadata.fields[i]),
            ),
        );
    }
    for (i, name) in ["Client logo", "Consultant logo"].into_iter().enumerate() {
        let mut r = line().h(34.).child(caption(name, 13., INK).w(160.)).child(
            action(
                if d.logos[i].is_some() {
                    "Replace"
                } else {
                    "Choose PNG or JPEG"
                },
                move |s| {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Logo", &["png", "jpg", "jpeg"])
                        .pick_file()
                    {
                        match Logo::load(&path) {
                            Ok(img) => {
                                s.ui.metadata.logos[i] = Some(Arc::new(img));
                                s.message.clear();
                            }
                            Err(err) => s.message = err.into(),
                        }
                    }
                },
            )
            .key(format!("logo-{i}")),
        );
        if let Some(img) = &d.logos[i] {
            r = r
                .child(caption(
                    format!("{} × {} px", img.width, img.height),
                    13.,
                    MUTED,
                ))
                .child(
                    action("Remove", move |s| s.ui.metadata.logos[i] = None)
                        .key(format!("remove-logo-{i}")),
                );
        }
        body = body.child(r);
    }
    body = body.child(
        line()
            .h(40.)
            .child(caption(
                "Revisions   ·   Oldest first, latest five printed",
                14.,
                INK,
            ))
            .child(
                action("Add revision", |s| {
                    s.ui.metadata.revisions.push(Default::default())
                })
                .key("add-revision"),
            ),
    );
    let columns = [
        ("Rev", 65.),
        ("By", 56.),
        ("Checked", 80.),
        ("Approved", 86.),
        ("Date", 110.),
        ("Description", 254.),
    ];
    let mut header = line().h(20.);
    for (label, w) in columns {
        header = header.child(caption(label, 12., MUTED).w(w));
    }
    body = body.child(header);
    for (i, edits) in d.revisions.iter().enumerate() {
        let mut r = line().h(34.);
        for (j, (label, w)) in columns.into_iter().enumerate() {
            r = r.child(
                field(&edits[j], &format!("rev-{i}-{j}"), label)
                    .w(w)
                    .on_edit(move |s: &mut Viewport| &mut s.ui.metadata.revisions[i][j]),
            );
        }
        body = body.child(
            r.child(
                action("Remove", move |s| {
                    s.ui.metadata.revisions.remove(i);
                })
                .key(format!("remove-rev-{i}")),
            ),
        );
    }
    (
        body,
        if v.message.is_empty() {
            "Project-wide drawing details · Numbers beside fields are character limits".into()
        } else {
            v.message.clone()
        },
        "Esc to cancel".into(),
    )
}
