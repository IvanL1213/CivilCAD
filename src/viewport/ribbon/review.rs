use super::*;
use crate::review::Target;
pub(super) fn table(v: &Viewport) -> (El, String, String) {
    let p = &v.editor.plan.project;
    let results = p.review();
    let count = results.len();
    let mut body = col()
        .key("review-results")
        .w_full()
        .grow(1.)
        .shrink()
        .scroll(rune::ScrollSpec::default());
    if count == 0 {
        body = body.child(caption(
            "   No conflicts found by the current checks.",
            14.,
            INK,
        ))
    }
    for (i, issue) in results.into_iter().enumerate() {
        let level = issue.level;
        let [x, y] = issue.at;
        let target = issue.target;
        let row = line()
            .key(format!("issue-{i}"))
            .h(40.)
            .px(16.)
            .w_full()
            .cursor(Cursor::Pointer)
            .hover(rgb(0x363636))
            .fill(rgb(if i % 2 == 0 { 0x1e1e1e } else { 0x171717 }))
            .child(
                caption(p.levels[level].title(level), 13., MUTED)
                    .w(150.)
                    .truncate(),
            )
            .child(caption(issue.description, 14., INK).grow(1.).truncate())
            .child(caption("Locate →", 13., INK))
            .on_press(move |s: &mut Viewport, tx: &mut Tx| {
                tx.instant();
                s.cancel();
                s.editor.plan.level = level;
                match target {
                    Target::Wall(i) => {
                        s.editor.plan.selected = Some(i);
                        s.ui.tab = Modify;
                    }
                    Target::Column(i) => {
                        s.editor.plan.column = Some(i);
                        s.ui.tab = Structure;
                    }
                    Target::Beam(i) => {
                        s.editor.plan.beam = Some(i);
                        s.ui.tab = Structure;
                    }
                    Target::Tag => {
                        s.tool = Tool::Rooms;
                        s.ui.tab = Rooms;
                    }
                }
                let scale = 64.;
                s.camera = Camera {
                    scale,
                    offset: point(-x, y) * (scale / 1000.),
                };
            });
        body = body.child(row);
    }
    let header = line()
        .px(16.)
        .h(44.)
        .child(caption("Level", 14., MUTED).w(150.))
        .child(caption(
            "Model review   ·   Walls, openings, framing and room labels",
            14.,
            INK,
        ));
    (
        col().w_full().h_full().child(header).child(body),
        format!("{count} issues across {} levels", p.levels.len()),
        "Select a row to inspect it in plan".into(),
    )
}
