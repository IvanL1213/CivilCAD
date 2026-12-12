use super::*;
use rune::{App, AppSpec, Env, Runtime};

fn workspace(path: &str) -> Runtime<Viewport> {
    let mut spec = AppSpec::new("CivilCAD", (1240., 800.), Viewport::new, view);
    spec.on_key = Some(keyboard);
    let mut rt = App::new(spec)
        .with_state(Viewport::open(path.into()))
        .headless_runtime((1240., 800.), Env::default());
    rt.frame(0.);
    rt
}
fn tap(rt: &mut Runtime<Viewport>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}
fn press(rt: &mut Runtime<Viewport>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    tap(rt, x, y);
}
fn key(rt: &mut Runtime<Viewport>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Default::default(),
    });
    rt.frame(0.02);
}

#[test]
fn ribbon_and_canvas_share_selection_and_history() {
    let mut rt = workspace("examples/empty-test.json");
    assert!(rt.find("properties").is_none());
    press(&mut rt, "cmd-w");
    assert!(rt.state.tool == Tool::Wall);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x + 160., y);
    assert_eq!(rt.state.editor.walls()[0].a, [0, 0]);
    assert_eq!(rt.state.editor.walls()[0].b, [50, 0]);
    key(&mut rt, Key::Escape);
    tap(&mut rt, x + 80., y);
    assert_eq!(rt.state.editor.plan.selected, Some(0));
    assert!(rt.find("properties").is_some());
    let (x, y) = rt.find("drawing").unwrap();
    press(&mut rt, "cmd-door");
    assert!(rt.state.placing(Opening::Door));
    tap(&mut rt, x + 80., y);
    assert_eq!(rt.state.editor.walls()[0].inserts.len(), 1);
    press(&mut rt, "tab-Modify");
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.walls()[0].inserts.is_empty());
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.walls()[0].inserts.len(), 1);
    assert!(!rt.state.request_close());
}
#[test]
fn schedule_search_filters_exports_and_opens_plan() {
    let mut rt = workspace("examples/named-rooms.json");
    press(&mut rt, "tab-Rooms");
    press(&mut rt, "cmd-schedule");
    press(&mut rt, "search");
    key(&mut rt, Key::Text("Studio".into()));
    let rows = rt.state.options().rows(&rt.state.editor.plan.project, 0);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "Studio");
    let dir = std::env::temp_dir().join(format!(
        "civilcad-ribbon-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    rt.state.downloads = Some(dir.clone());
    rt.state.path = "test.json".into();
    press(&mut rt, "cmd-table-csv");
    let csv = std::fs::read_to_string(dir.join("test.room-view.csv")).unwrap();
    std::fs::remove_file(dir.join("test.room-view.csv")).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert!(csv.contains("Studio") && !csv.contains("Meeting"));
    press(&mut rt, "row-0");
    assert!(rt.state.viewing_rooms());
    assert!(rt.state.room.is_some());
    assert!(rt.find("properties").is_some());
    press(&mut rt, "close-properties");
    assert!(rt.state.room.is_none());
    assert!(rt.find("properties").is_none());
    assert!(rt.state.viewing_rooms());
}
#[test]
fn every_tab_preserves_drawing_bounds_and_zoom_anchor() {
    let mut rt = workspace("examples/compound-sections.json");
    let (x, y) = rt.find("drawing").unwrap();
    for tab in TABS {
        press(&mut rt, &format!("tab-{tab:?}"));
        assert_eq!(rt.state.ui.tab, tab);
        assert_eq!(rt.find("drawing"), Some((x, y)))
    }
    let at = rt.state.bounds.get().center() + point(60., 0.);
    let before = rt.state.world(at);
    rt.wheel_event(rune::WheelEvent::new(0., 50.).at(x + 60., y));
    rt.frame(0.02);
    assert_ne!(rt.state.camera.scale, INITIAL_SCALE);
    assert!((rt.state.world(at)[0] - before[0]).abs() < 0.001);
    press(&mut rt, "tab-View");
    press(&mut rt, "cmd-3");
    assert!(rt.state.tool == Tool::Preview);
    key(&mut rt, Key::Escape);
    assert!(rt.state.tool == Tool::Select);
}

#[test]
fn level_form_owns_keystrokes_and_undo_restores_the_name() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "tab-Levels");
    press(&mut rt, "rename-level");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("Workshop".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(
        rt.state.editor.plan.project.levels[0].name.as_deref(),
        Some("Workshop")
    );
    assert!(rt.state.tool == Tool::Select);
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.levels[0].name.is_none());
}
#[test]
fn saved_section_restores_plan_on_escape() {
    let mut rt = workspace("examples/compound-sections.json");
    press(&mut rt, "tab-View");
    press(&mut rt, "section-11");
    assert!(rt.state.cut.is_some());
    key(&mut rt, Key::Escape);
    assert!(rt.state.cut.is_none());
    assert_eq!(rt.state.camera.scale, INITIAL_SCALE);
}

#[test]
fn ortho_constrains_measurement_but_not_dimension_placement() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-d");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x + 160., y - 64.);
    assert_eq!(
        rt.state.pending.unwrap().points(&[]),
        Some([[0, 0], [50, 0]])
    );
    tap(&mut rt, x + 90., y - 32.);
    assert_eq!(
        rt.state.editor.plan.project.levels[0].dimensions[0]
            .offset
            .abs(),
        10
    );
    press(&mut rt, "cmd-o");
    tap(&mut rt, x, y);
    tap(&mut rt, x + 160., y - 64.);
    assert_eq!(
        rt.state.pending.unwrap().points(&[]),
        Some([[0, 0], [50, 20]])
    );
}
#[test]
fn repeat_exports_keep_earlier_files_and_include_sections() {
    let mut v = Viewport::open("examples/compound-sections.json".into());
    let dir = std::env::temp_dir().join(format!(
        "civilcad-exports-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    v.downloads = Some(dir.clone());
    let first = v.export("materials.csv").unwrap();
    assert_eq!(first, dir.join("compound-sections.materials.csv"));
    std::fs::write(&first, "previous").unwrap();
    let next = v.export("materials.csv").unwrap();
    assert_eq!(next, dir.join("compound-sections.materials (1).csv"));
    assert_eq!(std::fs::read_to_string(first).unwrap(), "previous");
    v.open_section(v.editor.plan.project.sections[0].cut);
    let path = v.export("section.pdf").unwrap();
    assert_eq!(path.parent(), Some(dir.as_path()));
    assert!(std::fs::read(path).unwrap().starts_with(b"%PDF"));
    std::fs::remove_dir_all(dir).unwrap();
}
