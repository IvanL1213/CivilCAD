//! What a click leaves in place, what it changes, and how it is undone.
use super::{tests::*, *};
use rune::Runtime;

fn text(rt: &mut Runtime<Viewport>, s: &str) {
    key(rt, Key::Text(s.into()));
}
fn select_top_wall(rt: &mut Runtime<Viewport>) {
    let (x, y) = rt.find("drawing").unwrap();
    tap(rt, x - 80., y - 170.);
    assert!(rt.state.editor.plan.selected.is_some());
}

#[test]
fn selecting_keeps_the_model_and_every_fixed_control_in_place() {
    let mut rt = workspace("examples/openings.json");
    let fixed = [
        "drawing",
        "cmd-w",
        "cmd-v",
        "tab-View",
        "plan",
        "cmd-3",
        "view-elevation",
        "fit-plan",
        "reset-plan",
        "usage",
        "hint",
    ];
    let places = |rt: &Runtime<Viewport>| fixed.map(|k| rt.find(k).unwrap());
    let before = (places(&rt), rt.state.world(point(300., 200.)));
    select_top_wall(&mut rt);
    assert!(rt.find("properties").is_some());
    assert_eq!(before, (places(&rt), rt.state.world(point(300., 200.))));
    press(&mut rt, "close-properties");
    assert_eq!(before, (places(&rt), rt.state.world(point(300., 200.))));
}

#[test]
fn drawing_tools_and_views_stay_under_the_pointer_after_a_click() {
    let mut rt = workspace("examples/stairs.json");
    for k in ["cmd-w", "cmd-roof", "cmd-stair"] {
        let at = rt.find(k).unwrap();
        press(&mut rt, k);
        assert_eq!(rt.find(k), Some(at), "{k}");
        assert!(rt.find("tool-done").is_some());
    }
    let switch = ["plan", "cmd-3", "view-elevation"];
    let at = switch.map(|k| rt.find(k).unwrap());
    for k in ["cmd-3", "view-elevation", "cmd-3", "plan"] {
        press(&mut rt, k);
        assert_eq!(switch.map(|k| rt.find(k).unwrap()), at, "{k}");
    }
    assert!(rt.state.tool == Tool::Select);
    press(&mut rt, "cmd-3");
    let turned = rt.state.camera.scale * 2.;
    rt.state.camera.scale = turned;
    press(&mut rt, "cmd-3");
    assert_eq!(rt.state.camera.scale, turned);
}

#[test]
fn doors_go_on_the_wall_under_the_pointer_without_selecting_it_first() {
    let mut rt = workspace("examples/openings.json");
    let count = |rt: &Runtime<Viewport>| -> usize {
        rt.state
            .editor
            .walls()
            .iter()
            .map(|w| w.inserts.len())
            .sum()
    };
    let before = count(&rt);
    press(&mut rt, "cmd-door");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 150., y + 80.);
    assert_eq!(count(&rt), before + 1);
}

#[test]
fn escape_steps_back_once_at_a_time() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "start-w");
    assert!(rt.find("empty-state").is_none());
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    assert!(rt.state.start.is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.start.is_none() && rt.state.tool == Tool::Wall);
    press(&mut rt, "tool-done");
    assert!(rt.state.tool == Tool::Select && rt.find("tool-done").is_none());
    let mut rt = workspace("examples/openings.json");
    select_top_wall(&mut rt);
    press(&mut rt, "wall-move");
    assert!(rt.state.tool == Tool::Move);
    key(&mut rt, Key::Escape);
    assert!(rt.state.tool == Tool::Select && rt.state.editor.plan.selected.is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.editor.plan.selected.is_none());
}

#[test]
fn stepper_values_can_be_typed_rejected_and_cancelled() {
    let mut rt = workspace("examples/openings.json");
    select_top_wall(&mut rt);
    let i = rt.state.editor.plan.selected.unwrap();
    let height = |rt: &Runtime<Viewport>| rt.state.editor.walls()[i].height;
    press(&mut rt, "type-Height");
    text(&mut rt, "2750");
    key(&mut rt, Key::Enter);
    assert_eq!(height(&rt), 2750);
    assert!(rt.find("exact-value").is_none());
    // Out of range: the field stays for a correction and the wall keeps its height.
    press(&mut rt, "type-Height");
    text(&mut rt, "90000");
    key(&mut rt, Key::Enter);
    assert_eq!(height(&rt), 2750);
    assert!(rt.find("exact-value").is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.find("exact-value").is_none());
    assert!(rt.state.editor.plan.selected.is_some());
    // Leaving the field applies a valid value to the wall it was typed for.
    press(&mut rt, "type-Height");
    text(&mut rt, "3100");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 300., y + 200.);
    assert_eq!(height(&rt), 3100);
    press(&mut rt, "cmd-z");
    press(&mut rt, "cmd-z");
    assert_eq!(height(&rt), 3000);
}

#[test]
fn dialogs_focus_their_field_and_keep_the_ribbon_behind_them() {
    let mut rt = workspace("examples/named-rooms.json");
    press(&mut rt, "tab-Levels");
    let at = rt.find("rename-level");
    press(&mut rt, "rename-level");
    assert_eq!(rt.find("rename-level"), at);
    text(&mut rt, "Ground");
    key(&mut rt, Key::Enter);
    assert!(rt.find("dialog").is_none());
    assert_eq!(rt.state.editor.plan.project.levels[0].title(0), "Ground");
    press(&mut rt, "rename-level");
    text(&mut rt, "Other");
    key(&mut rt, Key::Escape);
    assert!(rt.find("dialog").is_none());
    assert_eq!(rt.state.editor.plan.project.levels[0].title(0), "Ground");
}

#[test]
fn unsaved_changes_are_confirmed_before_starting_a_new_project() {
    let mut rt = workspace("examples/openings.json");
    select_top_wall(&mut rt);
    press(&mut rt, "wall-delete");
    let edited = rt.state.editor.plan.project.clone();
    press(&mut rt, "file-menu");
    rt.resolve_popup(Some("new")).unwrap();
    rt.frame(0.02);
    assert!(rt.state.closing);
    press(&mut rt, "close-cancel");
    assert!(!rt.state.closing && rt.state.editor.plan.project == edited);
    rt.key(KeyEvent {
        key: Key::Command('n'),
        mods: Default::default(),
    });
    rt.frame(0.02);
    press(&mut rt, "close-discard");
    assert!(rt.state.untitled && rt.state.blank() && !rt.state.dirty());
    assert!(rt.find("empty-state").is_some());
}

#[test]
fn deleting_offers_undo_and_confirmations_leave_on_their_own() {
    use std::time::{Duration, Instant};
    let mut rt = workspace("examples/openings.json");
    let before = rt.state.editor.plan.project.clone();
    select_top_wall(&mut rt);
    press(&mut rt, "wall-delete");
    press(&mut rt, "notice-undo");
    assert!(rt.state.editor.plan.project == before);
    // After another edit the offer would undo the wrong thing, so it goes away.
    select_top_wall(&mut rt);
    press(&mut rt, "wall-delete");
    assert!(rt.find("notice-undo").is_some());
    press(&mut rt, "tab-Levels");
    press(&mut rt, "add-level");
    assert!(rt.find("notice-undo").is_none());
    press(&mut rt, "cmd-z");
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project == before);
    assert!(rt.find("notice").is_none());
    let now = Instant::now();
    rt.state.message = "Saved plan.json".into();
    assert!(!rt.state.expire_notice(now));
    assert!(!rt.state.expire_notice(now + Duration::from_secs(5)));
    assert!(rt.state.expire_notice(now + Duration::from_secs(9)));
    rt.state.message = "Save failed · disk full".into();
    rt.state.expire_notice(now);
    assert!(!rt.state.expire_notice(now + Duration::from_secs(60)));
}
