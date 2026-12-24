use super::*;
use rune::{App, AppSpec, Env, Runtime};

pub(super) fn workspace(path: &str) -> Runtime<Viewport> {
    let mut spec = AppSpec::new("CivilCAD", (1240., 800.), Viewport::new, view);
    spec.on_key = Some(keyboard);
    let mut rt = App::new(spec)
        .on_key_capture(Viewport::cycle_key)
        .with_state(Viewport::open(path.into()))
        .headless_runtime((1240., 800.), Env::default());
    rt.frame(0.);
    rt
}
pub(super) fn tap(rt: &mut Runtime<Viewport>, x: f32, y: f32) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}
pub(super) fn press(rt: &mut Runtime<Viewport>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    tap(rt, x, y);
}
pub(super) fn pick(rt: &mut Runtime<Viewport>, key: &str, i: usize) {
    press(rt, key);
    rt.resolve_popup(Some(&i.to_string())).unwrap();
    rt.frame(0.02);
}
pub(super) fn key(rt: &mut Runtime<Viewport>, key: Key) {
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
    assert_eq!(rt.state.editor.walls()[0].b, [5000, 0]);
    key(&mut rt, Key::Escape);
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
        Some([[0, 0], [5000, 0]])
    );
    tap(&mut rt, x + 90., y - 32.);
    assert_eq!(
        rt.state.editor.plan.project.levels[0].dimensions[0]
            .offset
            .abs(),
        1000
    );
    press(&mut rt, "cmd-o");
    tap(&mut rt, x, y);
    tap(&mut rt, x + 160., y - 64.);
    assert_eq!(
        rt.state.pending.unwrap().points(&[]),
        Some([[0, 0], [5000, 2000]])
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

#[test]
fn grid_columns_skip_occupied_positions_and_undo_together() {
    let mut rt = workspace("examples/grids.json");
    press(&mut rt, "tab-Structure");
    for _ in 0..2 {
        press(&mut rt, "place-grid-columns");
        assert_eq!(rt.state.editor.plan.project.levels[0].columns.len(), 6);
    }
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.levels[0].columns.is_empty());
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.plan.project.levels[0].columns.len(), 6);
}

#[test]
fn underlay_is_read_only_and_supports_snapping_and_aligned_copy() {
    let mut rt = workspace("examples/columns.json");
    rt.state.editor.plan.project.grids.clear();
    press(&mut rt, "tab-Levels");
    pick(&mut rt, "active-level", 1);
    press(&mut rt, "underlay-Below");
    assert_eq!(rt.state.reference_level(), Some(0));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 96.);
    assert!(rt.state.selected_column().is_none());
    let near = rt.state.bounds.get().center() + point(5., -96.);
    assert_eq!(rt.state.snap(near), [0, 3000]);
    press(&mut rt, "underlay-Off");
    assert_ne!(rt.state.snap(near), [0, 3000]);
    pick(&mut rt, "active-level", 0);
    tap(&mut rt, x, y - 96.);
    assert!(rt.find("properties").is_some());
    press(&mut rt, "column-copy-above");
    let levels = &rt.state.editor.plan.project.levels;
    let copy = levels[1].columns[0];
    assert_eq!(copy.center, [0, 3000]);
    assert!(!copy.to_next);
    assert_ne!(copy.id, levels[0].columns[4].id);
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.levels[1].columns.is_empty());
}
#[test]
fn column_placement_copy_and_delete() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "tab-Structure");
    press(&mut rt, "cmd-k");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x, y);
    assert_eq!(rt.state.editor.plan.project.levels[0].columns.len(), 1);
    key(&mut rt, Key::Escape);
    tap(&mut rt, x, y);
    assert_eq!(rt.state.editor.plan.column, Some(0));
    key(&mut rt, Key::Text("c".into()));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 160., y);
    assert_eq!(rt.state.selected_column().unwrap().center, [5000, 0]);
    key(&mut rt, Key::Delete);
    assert_eq!(rt.state.editor.plan.project.levels[0].columns.len(), 1);
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.levels[0].columns.len(), 2);
}

#[test]
fn fit_plan_centres_remote_columns_without_editing() {
    let mut rt = workspace("examples/columns.json");
    let p = &mut rt.state.editor.plan.project;
    p.grids.clear();
    for c in &mut p.levels[0].columns {
        c.center[0] += 200000;
        c.center[1] -= 100000;
    }
    let before = p.clone();
    press(&mut rt, "tab-View");
    press(&mut rt, "fit-plan");
    let center = rt.state.bounds.get().center();
    assert_eq!(rt.state.snap(center), [200000, -100000]);
    assert!(before == rt.state.editor.plan.project);
}

#[test]
fn column_schedule_locates_selected_instance_after_sorting() {
    let mut rt = workspace("examples/columns.json");
    press(&mut rt, "tab-Levels");
    pick(&mut rt, "active-level", 1);
    press(&mut rt, "tab-Structure");
    press(&mut rt, "column-schedule");
    press(&mut rt, "column-sort-0");
    assert_eq!(rt.state.ui.column_sort, (0, true));
    assert!(rt.find("column-row-6").unwrap().1 < rt.find("column-row-1").unwrap().1);
    press(&mut rt, "column-row-6");
    assert_eq!(rt.state.editor.plan.level, 0);
    assert_eq!(rt.state.selected_column().unwrap().id, 6);
    assert!(rt.find("properties").is_some());
    assert_eq!(rt.state.snap(rt.state.bounds.get().center()), [5000, 3000]);
}

#[test]
fn orbit_and_isolation_follow_active_floor_without_changing_model() {
    let mut rt = workspace("examples/columns.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "tab-View");
    press(&mut rt, "cmd-3");
    pick(&mut rt, "orbit", 1);
    assert_eq!(rt.state.orientation.preset(), Some(1));
    pick(&mut rt, "orbit", 0);
    assert_eq!(rt.state.orientation.preset(), Some(0));
    press(&mut rt, "isolate-level");
    assert!(rt.state.isolate_floor);
    assert!(crate::axon::extents(&before, rt.state.axon_view()).is_some());
    press(&mut rt, "tab-Levels");
    pick(&mut rt, "active-level", 1);
    assert_eq!(rt.state.editor.plan.level, 1);
    assert!(crate::axon::extents(&before, rt.state.axon_view()).is_none());
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.camera.scale, INITIAL_SCALE);
    assert!(before == rt.state.editor.plan.project);
}

#[test]
fn automatic_frame_and_host_deletion_are_undoable() {
    let mut rt = workspace("examples/columns.json");
    press(&mut rt, "tab-Structure");
    for _ in 0..2 {
        press(&mut rt, "frame-columns");
        assert_eq!(rt.state.editor.plan.project.levels[0].beams.len(), 7);
    }
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.levels[0].beams.is_empty());
    press(&mut rt, "cmd-y");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 96.);
    key(&mut rt, Key::Delete);
    assert_eq!(rt.state.editor.plan.project.levels[0].spans().count(), 4);
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.levels[0].spans().count(), 7);
}

#[test]
fn manual_beam_chain_select_and_export() {
    let mut rt = workspace("examples/columns.json");
    press(&mut rt, "tab-Structure");
    press(&mut rt, "cmd-b");
    let (x, y) = rt.find("drawing").unwrap();
    for dx in [-160., 0., 160., 0.] {
        tap(&mut rt, x + dx, y - 96.);
    }
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.editor.plan.project.levels[0].beams.len(), 2);
    tap(&mut rt, x - 80., y - 96.);
    assert_eq!(rt.state.editor.plan.beam, Some(0));
    assert!(rt.find("properties").is_some());
    let dir = std::env::temp_dir().join(format!("civilcad-frame-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    press(&mut rt, "tab-Export");
    pick(&mut rt, "csv-picker", 2);
    press(&mut rt, "cmd-beams");
    let csv = std::fs::read_to_string(dir.join("columns.beams.csv")).unwrap();
    assert_eq!(csv.lines().count(), 3);
    assert!(csv.contains("8,1,4,5,5.000,300,500,3100,3600,0.7500,4.5746,0.6862,12.7,12.7"));
    std::fs::remove_file(dir.join("columns.beams.csv")).unwrap();
    std::fs::remove_dir(dir).unwrap();
    key(&mut rt, Key::Delete);
    assert_eq!(rt.state.editor.plan.project.levels[0].beams.len(), 1);
}

#[test]
fn review_finds_obstructed_window_and_opens_its_host() {
    let mut rt = workspace("examples/openings.json");
    let p = &mut rt.state.editor.plan.project;
    assert!(p.place_column(
        0,
        crate::columns::Column {
            center: [-1300, 5300],
            height: 900,
            ..Default::default()
        }
    ));
    assert!(p.review().is_empty());
    p.levels[0].columns[0].height = 2400;
    assert!(
        p.review_csv()
            .contains("Window 2 on W1 intersects column C9")
    );
    let before = p.clone();
    press(&mut rt, "tab-View");
    press(&mut rt, "review-model");
    press(&mut rt, "issue-0");
    assert_eq!(rt.state.editor.plan.selected, Some(0));
    assert!(rt.find("properties").is_some());
    assert_eq!(rt.state.snap(rt.state.bounds.get().center()), [-1300, 5300]);
    assert!(before == rt.state.editor.plan.project);
}

#[test]
fn export_ribbon_writes_current_ifc_and_review_to_downloads() {
    let mut rt = workspace("examples/frame.json");
    let dir = std::env::temp_dir().join(format!(
        "civilcad-bim-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    rt.state.downloads = Some(dir.clone());
    press(&mut rt, "tab-Export");
    press(&mut rt, "cmd-dxf");
    let plan = dxf::Drawing::load_file(dir.join("frame.plan.dxf")).unwrap();
    assert!(plan.entities().any(|e| e.common.layer == "GRIDS"));
    press(&mut rt, "cmd-ifc");
    let data = std::fs::read_to_string(dir.join("frame.model.ifc")).unwrap();
    assert_eq!(data.matches("=IFCBEAM(").count(), 7);
    pick(&mut rt, "csv-picker", 9);
    press(&mut rt, "cmd-issues");
    assert_eq!(
        std::fs::read_to_string(dir.join("frame.issues.csv")).unwrap(),
        "Level,X_m,Y_m,Issue\n"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn foundation_column_subset_preview_finish_and_undo() {
    let mut rt = workspace("examples/columns.json");
    press(&mut rt, "tab-Structure");
    press(&mut rt, "cmd-footing");
    pick(&mut rt, "pad-size", 2);
    press(&mut rt, "pads-at-columns");
    assert_eq!(rt.state.pad_points().unwrap().len(), 6);
    press(&mut rt, "pad-clear");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 96.);
    tap(&mut rt, x + 160., y - 96.);
    assert_eq!(rt.state.pad_points().unwrap().len(), 2);
    assert!(rt.state.editor.plan.project.levels[0].footings.is_empty());
    press(&mut rt, "pad-finish");
    let pads = &rt.state.editor.plan.project.levels[0].footings;
    assert_eq!(pads.len(), 2);
    assert_eq!(pads[0].host, Some(5));
    assert_eq!(pads[0].width, 1800);
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.levels[0].footings.is_empty());
    press(&mut rt, "cmd-y");
    tap(&mut rt, x + 20., y - 96. + 16.);
    assert_eq!(rt.state.editor.plan.footing, Some(0));
    press(&mut rt, "pad-link");
    assert_eq!(
        rt.state.editor.plan.project.levels[0].footings[0].host,
        None
    );
    key(&mut rt, Key::Delete);
    assert_eq!(rt.state.editor.plan.project.levels[0].footings.len(), 1);
}

#[test]
fn grid_footings_can_be_filtered_cancelled_and_placed_without_columns() {
    let mut rt = workspace("examples/columns.json");
    press(&mut rt, "tab-Levels");
    pick(&mut rt, "active-level", 1);
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "tab-Structure");
    for cancel in [true, false] {
        press(&mut rt, "cmd-footing");
        press(&mut rt, "pads-at-grids");
        let (x, y) = rt.find("drawing").unwrap();
        tap(&mut rt, x, y);
        assert_eq!(rt.state.pad_points().unwrap().len(), 4);
        if cancel {
            key(&mut rt, Key::Escape);
            assert!(before == rt.state.editor.plan.project);
        } else {
            key(&mut rt, Key::Enter);
            let p = &rt.state.editor.plan.project;
            assert_eq!(p.levels[1].footings.len(), 4);
            assert!(p.levels[1].footings.iter().all(|f| f.host.is_none()));
            assert!(!p.can_remove(1));
        }
    }
}

#[test]
fn pad_copy_preserves_dimensions_and_move_preserves_identity() {
    let mut rt = workspace("examples/footings.json");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 20., y - 80.);
    let source = rt.state.selected_pad().unwrap();
    key(&mut rt, Key::Text("m".into()));
    assert!(rt.state.tool == Tool::Select);
    key(&mut rt, Key::Text("c".into()));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    let copy = rt.state.selected_pad().unwrap();
    assert_eq!(copy.host, None);
    assert_ne!(source.id, copy.id);
    assert_eq!(copy.width, source.width);
    key(&mut rt, Key::Text("m".into()));
    tap(&mut rt, x, y - 96.);
    assert_eq!(rt.state.selected_pad(), Some(copy));
    tap(&mut rt, x + 160., y);
    let moved = rt.state.selected_pad().unwrap();
    assert_eq!(copy.id, moved.id);
    assert_eq!(moved.center, [5000, 0]);
}

#[test]
fn global_controls_persist_and_direction_changes_the_active_view() {
    let mut rt = workspace("examples/frame.json");
    let before = rt.state.editor.plan.project.clone();
    let y = rt.find("cmd-o").unwrap().1;
    assert!(y > 760.);
    press(&mut rt, "cmd-o");
    press(&mut rt, "snaps");
    for tab in TABS {
        press(&mut rt, &format!("tab-{tab:?}"));
        assert_eq!(rt.find("cmd-o").unwrap().1, y);
        assert!(!rt.state.ortho && !rt.state.snaps);
    }
    press(&mut rt, "tab-View");
    pick(&mut rt, "direction", 1);
    press(&mut rt, "elevation");
    assert_eq!(rt.state.direction, Some(Direction::East));
    pick(&mut rt, "direction", 2);
    assert_eq!(rt.state.direction, Some(Direction::South));
    press(&mut rt, "plan");
    press(&mut rt, "cut-section");
    assert_eq!(rt.state.section_side(), Some(Direction::South));
    pick(&mut rt, "direction", 3);
    assert_eq!(rt.state.section_side(), Some(Direction::West));
    assert!(before == rt.state.editor.plan.project);
}
#[test]
fn annotation_picker_targets_only_the_chosen_grid() {
    let mut rt = workspace("examples/frame.json");
    press(&mut rt, "tab-Annotate");
    let target = rt.state.editor.plan.project.grids[3];
    pick(&mut rt, "annotation-picker", 3);
    press(&mut rt, "remove-grid");
    let axes = &rt.state.editor.plan.project.grids;
    assert_eq!(axes.len(), 4);
    assert!(!axes.contains(&target));
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.grids[3], target);
}
#[test]
fn compact_window_keeps_status_and_presets_accessible() {
    let mut spec = AppSpec::new("CivilCAD", (820., 400.), Viewport::new, view);
    spec.on_key = Some(keyboard);
    let mut rt = App::new(spec)
        .on_key_capture(Viewport::cycle_key)
        .with_state(Viewport::open("examples/columns.json".into()))
        .headless_runtime((820., 400.), Env::default());
    rt.frame(0.);
    for id in [
        "cmd-o",
        "view-elevation",
        "cmd-3",
        "snaps",
        "usage",
        "cmd-s",
    ] {
        let (x, y) = rt.find(id).unwrap();
        assert!(x > 0. && x < 820. && y > 0. && y < 400., "{id}: {x}, {y}");
    }
    press(&mut rt, "tab-Structure");
    pick(&mut rt, "column-size", 2);
    press(&mut rt, "place-grid-columns");
    assert_eq!(rt.state.column_defaults.depth, 600);
    assert_eq!(rt.state.column_defaults.width, 300);
    assert_eq!(rt.state.editor.plan.project.levels[0].columns.len(), 6);
    press(&mut rt, "cmd-3");
    key(&mut rt, Key::Command('a'));
    pick(&mut rt, "visibility-scope", 1);
    for id in [
        "visibility-scope",
        "hide-elements",
        "isolate-element",
        "zoom-to-selection",
    ] {
        let (x, y) = rt.find(id).unwrap();
        assert!(x > 550. && x < 820. && y > 0. && y < 400., "{id}: {x}, {y}");
    }
    press(&mut rt, "hide-elements");
    for id in ["show-hidden", "usage", "fit-plan"] {
        let (x, y) = rt.find(id).unwrap();
        assert!(x > 0. && x < 820. && y > 0. && y < 400., "{id}: {x}, {y}");
    }
}

#[test]
fn top_preset_keeps_3d_selection_and_can_return_to_isometric() {
    let mut rt = workspace("examples/footings.json");
    press(&mut rt, "cmd-3");
    pick(&mut rt, "orbit", 4);
    assert!(rt.state.orientation.is_top());
    let screen = |p| rt.state.orientation.screen(p);
    assert_eq!(screen([-5., -3., 0.]), screen([-5., -3., 3.6]));
    assert!(screen([0., 1., 0.]).y < 0.);
    click_model(&mut rt, [-5., -3., 0.]);
    assert_eq!(rt.state.selected_id(), Some(1));
    press(&mut rt, "isolate-element");
    assert_eq!(
        rt.state.visibility.isolated,
        Some(selection::Ids::from([1]))
    );
    pick(&mut rt, "orbit", 0);
    assert_eq!(rt.state.orientation.preset(), Some(0));
    assert_eq!(
        rt.state.visibility.isolated,
        Some(selection::Ids::from([1]))
    );
}

#[test]
fn hidden_line_style_keeps_camera_and_selection_without_editing_project() {
    let mut rt = workspace("examples/footings.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "tab-View");
    assert!(rt.find("visual-style").is_none());
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    assert_eq!(rt.state.selected_id(), Some(1));
    let orientation = rt.state.orientation;
    let camera = rt.state.camera;
    pick(&mut rt, "visual-style", 1);
    assert_eq!(rt.state.visual_style, crate::axon::VisualStyle::HiddenLine);
    assert_eq!(rt.state.orientation, orientation);
    assert_eq!(rt.state.camera.scale, camera.scale);
    assert_eq!(rt.state.camera.offset, camera.offset);
    assert_eq!(rt.state.selected_id(), Some(1));
    click_model(&mut rt, [-2.5, -3., 3.6]);
    assert_eq!(rt.state.selected_id(), Some(8));
    pick(&mut rt, "visual-style", 0);
    assert_eq!(rt.state.visual_style, crate::axon::VisualStyle::Shaded);
    assert_eq!(rt.state.editor.plan.project, before);
}

#[test]
fn xray_cycles_to_a_slab_behind_a_wall_and_reuses_the_projection() {
    let mut rt = workspace("examples/slab.json");
    press(&mut rt, "tab-View");
    press(&mut rt, "cmd-3");
    let geometry = rt.state.projection();
    let camera = rt.state.camera;
    pick(&mut rt, "visual-style", 2);
    assert_eq!(rt.state.visual_style, crate::axon::VisualStyle::Xray);
    assert!(Rc::ptr_eq(&geometry, &rt.state.projection()));
    assert_eq!(rt.state.camera.offset, camera.offset);
    assert_eq!(rt.state.camera.scale, camera.scale);

    let (x, y) = rt.find("drawing").unwrap();
    let at =
        point(x, y) + camera.offset + rt.state.orientation.screen([-2.5, 2., 0.]) * camera.scale;
    rt.pointer_move(at.x, at.y);
    rt.frame(0.02);
    assert_eq!(
        rt.state
            .candidate_3d(&geometry, rt.state.cursor.unwrap(), 0)
            .unwrap()
            .hit,
        (0, 9)
    );
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: rune::Mods {
            shift: true,
            ..Default::default()
        },
    });
    rt.frame(0.02);
    tap(&mut rt, at.x, at.y);
    assert_eq!(rt.state.selected_id(), Some(11));
    assert!(rt.state.slab_selected);
}

#[test]
fn bottom_preset_picks_footing_and_pans_without_changing_angle() {
    let mut rt = workspace("examples/footings.json");
    press(&mut rt, "cmd-3");
    pick(&mut rt, "orbit", 5);
    assert!(rt.state.orientation.is_bottom());
    click_model(&mut rt, [-5., -3., 0.]);
    assert_eq!(rt.state.selected_id(), Some(15));
    let (x, y) = rt.find("drawing").unwrap();
    let offset = rt.state.camera.offset;
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 40., y - 20.);
    rt.pointer_up(x + 40., y - 20.);
    rt.frame(0.02);
    assert_eq!(rt.state.camera.offset, offset + point(40., -20.));
    assert!(rt.state.orientation.is_bottom());
    assert_eq!(rt.state.selected_id(), Some(15));
}

#[test]
fn orbit_keeps_selected_column_fixed_and_middle_drag_pans() {
    let mut rt = workspace("examples/frame.json");
    rt.state.editor.plan.column = Some(0);
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "cmd-3");
    let pivot = [-5., -3., 1.8];
    let screen = |v: &Viewport| v.camera.offset + v.orientation.screen(pivot) * v.camera.scale;
    let anchor = screen(&rt.state);
    let scale = rt.state.camera.scale;
    let (x, y) = rt.find("drawing").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 60., y + 20.);
    rt.frame(0.02);
    assert!(rt.state.orientation.preset().is_none());
    assert!((screen(&rt.state) - anchor).length() < 0.001);
    rt.pointer_up(x + 60., y + 20.);
    rt.frame(0.02);
    let rotated = rt.state.orientation;
    for shift in [false, true] {
        rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods {
            shift,
            ..Default::default()
        }));
        rt.button_down(x, y, PointerButton::Middle);
        rt.physical_input(rune::PhysicalInput::Modifiers(Default::default()));
        rt.pointer_move(x + 30., y - 10.);
        rt.button_up(x + 30., y - 10., PointerButton::Middle);
        rt.frame(0.02);
        assert_eq!(rotated != rt.state.orientation, shift);
        assert!((screen(&rt.state) - anchor - point(30., -10.)).length() < 0.001);
        assert_eq!(rt.state.camera.scale, scale);
    }
    pick(&mut rt, "orbit", 2);
    assert_eq!(rt.state.orientation.preset(), Some(2));
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.camera.scale, INITIAL_SCALE);
    assert!(rt.state.editor.plan.project == before);
}

fn click_model(rt: &mut Runtime<Viewport>, xyz: [f32; 3]) {
    let (x, y) = rt.find("drawing").unwrap();
    let v = &rt.state;
    let at = point(x, y) + v.camera.offset + v.orientation.screen(xyz) * v.camera.scale;
    tap(rt, at.x, at.y);
}

#[test]
fn select_in_3d_inspect_rotate_undo_and_locate_in_plan() {
    let mut rt = workspace("examples/footings.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    assert_eq!(rt.state.selected_id(), Some(1));
    assert!(rt.find("properties").is_some());
    key(&mut rt, Key::Text("r".into()));
    assert_eq!(rt.state.selected_column().unwrap().width, 600);
    let clear_lengths = |rt: &Runtime<Viewport>| {
        rt.state.editor.plan.project.levels[0]
            .spans()
            .map(|(_, s)| (s.cut_length.unwrap() * 1000.).round() as i32)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        clear_lengths(&rt),
        [4500, 4600, 4600, 4600, 5500, 5400, 5400]
    );
    assert!(rt.state.tool == Tool::Preview);
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project == before);
    assert_eq!(
        clear_lengths(&rt),
        [4600, 4600, 4600, 4600, 5400, 5400, 5400]
    );
    assert!(rt.find("properties").is_none());
    click_model(&mut rt, [-2.5, -3., 3.6]);
    assert_eq!(rt.state.selected_id(), Some(8));
    press(&mut rt, "close-properties");
    assert!(rt.state.tool == Tool::Preview);
    assert!(rt.find("properties").is_none());
    click_model(&mut rt, [-4.4, -3.5, 0.]);
    assert_eq!(rt.state.selected_id(), Some(15));
    key(&mut rt, Key::Escape);
    assert!(rt.state.tool == Tool::Preview);
    assert!(rt.state.selected_id().is_none());
    click_model(&mut rt, [-5., -3., 1.8]);
    press(&mut rt, "show-in-plan");
    assert!(rt.state.tool == Tool::Select);
    assert_eq!(rt.state.selected_id(), Some(1));
    assert_eq!(
        rt.state.world(rt.state.bounds.get().center()),
        [-5000. + 135. / rt.state.camera.scale * 1000., -3000.]
    );
}

#[test]
fn zoom_to_3d_selection_keeps_orientation_and_centers_projected_geometry() {
    let mut rt = workspace("examples/footings.json");
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    let id = rt.state.selected_id().unwrap();
    let orientation = rt.state.orientation;
    let before = rt.state.camera.scale;
    let (lo, hi) = rt
        .state
        .projection()
        .element_bounds(rt.state.editor.plan.level, id)
        .unwrap();
    press(&mut rt, "zoom-to-selection");
    assert_eq!(rt.state.selected_id(), Some(id));
    assert_eq!(rt.state.orientation, orientation);
    assert!(rt.state.camera.scale > before);
    let center = (lo + hi) * 0.5;
    assert!(
        (rt.state.camera.offset + center * rt.state.camera.scale + point(135., 0.)).length()
            < 0.001
    );
}

#[test]
fn isolate_3d_selection_filters_picking_and_restores_the_full_model() {
    let mut rt = workspace("examples/footings.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    assert_eq!(rt.state.selected_id(), Some(1));
    let projection = rt.state.projection();
    assert!(projection.element_bounds(0, 8).is_some());
    press(&mut rt, "isolate-element");
    assert_eq!(
        rt.state.visibility.isolated,
        Some(selection::Ids::from([1]))
    );
    let projection = rt.state.projection();
    assert!(projection.element_bounds(0, 8).is_none());
    let (lo, hi) = projection.element_bounds(0, 1).unwrap();
    assert_eq!(projection.hits((lo + hi) * 0.5, 0.), vec![(0, 1)]);
    press(&mut rt, "isolate-element");
    assert!(rt.state.visibility.isolated.is_none());
    assert!(rt.state.projection().element_bounds(0, 8).is_some());
    press(&mut rt, "isolate-element");
    key(&mut rt, Key::Escape);
    assert!(rt.state.visibility.isolated.is_none());
    assert!(rt.state.selected_id().is_none());
    assert_eq!(rt.state.editor.plan.project, before);
}

#[test]
fn select_in_3d_drag_and_blank_click_are_distinct() {
    let mut rt = workspace("examples/frame.json");
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    let (x, y) = rt.find("drawing").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 50., y - 10.);
    rt.frame(0.02);
    rt.pointer_move(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert_eq!(rt.state.selected_id(), Some(1));
    tap(&mut rt, 10., y);
    assert!(rt.state.selected_id().is_none());
    assert!(rt.state.tool == Tool::Preview);
}

#[test]
fn select_in_3d_slab_and_wall_obey_visibility_and_history() {
    let mut rt = workspace("examples/slab.json");
    press(&mut rt, "cmd-3");
    // A wall hides this part of the slab in the default projection.
    click_model(&mut rt, [-2.5, 2., 0.]);
    assert_eq!(rt.state.selected_id(), Some(9));
    click_model(&mut rt, [1.5, 4.5, 0.]);
    assert_eq!(rt.state.selected_id(), Some(11));
    assert!(rt.find("properties").is_some());
    key(&mut rt, Key::Delete);
    assert!(rt.state.editor.plan.project.levels[0].slab.is_none());
    assert!(rt.state.tool == Tool::Preview);
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.levels[0].slab.is_some());
    click_model(&mut rt, [-7.5, 1., 3.]);
    assert_eq!(rt.state.selected_id(), Some(1));
    key(&mut rt, Key::Text("m".into()));
    assert!(rt.state.tool == Tool::Move);
    assert!(rt.state.plan_camera.is_none());
}

#[test]
fn hover_cycle_exposes_hidden_slab_without_editing_or_opening_properties() {
    let mut rt = workspace("examples/slab.json");
    press(&mut rt, "cmd-3");
    let before = rt.state.editor.plan.project.clone();
    let geometry = rt.state.projection();
    let (x, y) = rt.find("drawing").unwrap();
    let at = point(x, y)
        + rt.state.camera.offset
        + rt.state.orientation.screen([-2.5, 2., 0.]) * rt.state.camera.scale;
    rt.pointer_move(at.x, at.y);
    rt.frame(0.02);
    let hover = |rt: &Runtime<Viewport>| {
        rt.state
            .candidate_3d(&geometry, rt.state.cursor.unwrap(), 0)
            .unwrap()
    };
    assert_eq!(hover(&rt).hit, (0, 9));
    assert!(hover(&rt).hint(&before, false).contains("Tab"));
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: rune::Mods {
            shift: true,
            ..Default::default()
        },
    });
    rt.frame(0.02);
    assert_eq!(hover(&rt).hit, (0, 11));
    assert!(hover(&rt).label(&before).contains("Slab 11"));
    key(&mut rt, Key::Tab);
    assert_eq!(hover(&rt).hit, (0, 9));
    assert!(rt.find("properties").is_none());
    assert!(rt.state.selected_id().is_none());
    assert!(Rc::ptr_eq(&geometry, &rt.state.projection()));
    assert!(before == rt.state.editor.plan.project);
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: rune::Mods {
            shift: true,
            ..Default::default()
        },
    });
    rt.frame(0.02);
    tap(&mut rt, at.x, at.y);
    assert_eq!(rt.state.selected_id(), Some(11));
    assert!(rt.find("properties").is_some());
    key(&mut rt, Key::Delete);
    assert!(!Rc::ptr_eq(&geometry, &rt.state.projection()));
    assert!(rt.state.cycle.is_none());
}

#[test]
fn hover_cycle_resets_after_motion_and_does_not_steal_tab_in_plan() {
    let mut rt = workspace("examples/slab.json");
    press(&mut rt, "cmd-3");
    let (x, y) = rt.find("drawing").unwrap();
    let at = point(x, y)
        + rt.state.camera.offset
        + rt.state.orientation.screen([-2.5, 2., 0.]) * rt.state.camera.scale;
    rt.pointer_move(at.x, at.y);
    rt.frame(0.02);
    key(&mut rt, Key::Tab);
    assert!(rt.state.cycle.is_some());
    rt.pointer_move(at.x + 40., at.y);
    rt.frame(0.02);
    assert!(rt.state.cycle.is_none());
    tap(&mut rt, at.x, at.y);
    assert_eq!(rt.state.selected_id(), Some(9));
    press(&mut rt, "plan");
    rt.pointer_move(at.x, at.y);
    rt.frame(0.02);
    key(&mut rt, Key::Tab);
    assert!(rt.state.cycle.is_none());
}

fn modified_pick(rt: &mut Runtime<Viewport>, xyz: [f32; 3], mods: rune::Mods) {
    rt.physical_input(rune::PhysicalInput::Modifiers(mods));
    click_model(rt, xyz);
    rt.physical_input(rune::PhysicalInput::Modifiers(Default::default()));
}

#[test]
fn multi_select_add_remove_reselect_and_edit_in_one_step() {
    let mut rt = workspace("examples/footings.json");
    press(&mut rt, "cmd-3");
    let before = rt.state.editor.plan.project.clone();
    click_model(&mut rt, [-5., -3., 1.8]);
    let add = rune::Mods {
        ctrl: true,
        ..Default::default()
    };
    modified_pick(&mut rt, [0., -3., 1.8], add);
    assert_eq!(rt.state.multi, selection::Ids::from([1, 2]));
    modified_pick(&mut rt, [0., -3., 1.8], add);
    assert_eq!(rt.state.multi.len(), 2);
    modified_pick(
        &mut rt,
        [-2.5, -3., 3.6],
        rune::Mods {
            cmd: true,
            ..Default::default()
        },
    );
    assert_eq!(rt.state.multi.len(), 3);
    press(&mut rt, "only-Column");
    assert_eq!(rt.state.multi, selection::Ids::from([1, 2]));
    assert!(rt.find("adjust-Height-100").is_none());
    modified_pick(
        &mut rt,
        [0., -3., 1.8],
        rune::Mods {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(rt.state.selected_id(), Some(1));
    rt.key(KeyEvent {
        key: Key::Left,
        mods: add,
    });
    rt.frame(0.02);
    assert_eq!(rt.state.multi.len(), 2);
    assert!(rt.state.editor.plan.project == before);
    press(&mut rt, "adjust-Width-50");
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(
        [l.columns[0].width, l.columns[1].width, l.columns[2].width],
        [450, 450, 400]
    );
    assert!(rt.state.editor.plan.project.valid());
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project == before);
    assert!(rt.state.multi.is_empty());
    assert!(rt.find("properties").is_none());
}

#[test]
fn multi_select_box_filter_and_delete_retains_detached_footings() {
    let mut rt = workspace("examples/footings.json");
    press(&mut rt, "cmd-3");
    let before = rt.state.editor.plan.project.clone();
    let (x, y) = rt.find("drawing").unwrap();
    rt.physical_input(rune::PhysicalInput::Modifiers(rune::Mods {
        ctrl: true,
        ..Default::default()
    }));
    rt.pointer_down(x - 590., y - 295.);
    rt.pointer_move(x + 590., y + 295.);
    rt.frame(0.02);
    rt.pointer_up(x + 590., y + 295.);
    rt.physical_input(rune::PhysicalInput::Modifiers(Default::default()));
    rt.frame(0.02);
    assert_eq!(rt.state.multi.len(), 19);
    assert_eq!(rt.state.orientation.preset(), Some(0));
    press(&mut rt, "omit-Beam");
    assert_eq!(rt.state.multi.len(), 12);
    press(&mut rt, "only-Column");
    assert_eq!(rt.state.multi.len(), 6);
    press(&mut rt, "delete-selection");
    let l = &rt.state.editor.plan.project.levels[0];
    assert!(l.columns.is_empty() && l.beams.is_empty());
    assert_eq!(l.footings.len(), 6);
    assert!(l.footings.iter().all(|f| f.host.is_none()));
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project == before);
}

#[test]
fn multi_select_invalid_resize_keeps_every_member_and_history_unchanged() {
    let mut rt = workspace("examples/columns.json");
    rt.state.editor.plan.project.levels[0].columns[0].width = 2000;
    press(&mut rt, "cmd-3");
    key(&mut rt, Key::Command('a'));
    assert_eq!(rt.state.multi.len(), 6);
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "adjust-Width-50");
    assert!(rt.state.message.contains("No changes"));
    assert!(rt.state.editor.plan.project == before);
    key(&mut rt, Key::Escape);
    assert!(rt.state.multi.is_empty());
    assert!(rt.state.tool == Tool::Preview);
}

#[test]
fn temporary_visibility_zoom_and_isolate_multiple_members_in_every_orientation() {
    let mut rt = workspace("examples/footings.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "tab-View");
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    modified_pick(
        &mut rt,
        [0., -3., 1.8],
        rune::Mods {
            ctrl: true,
            ..Default::default()
        },
    );
    let ids = selection::Ids::from([1, 2]);
    let original = rt.state.projection();
    let (a, b) = original.element_bounds(0, 1).unwrap();
    let (c, d) = original.element_bounds(0, 2).unwrap();
    press(&mut rt, "zoom-to-selection");
    let center = (a.min(c) + b.max(d)) * 0.5;
    assert!(
        (rt.state.camera.offset + center * rt.state.camera.scale + point(135., 0.)).length()
            < 0.001
    );
    press(&mut rt, "isolate-element");
    for i in [4, 5, 2, 1, 0, 3] {
        pick(&mut rt, "orbit", i);
        pick(&mut rt, "visual-style", i % 3);
        assert_eq!(rt.state.projection().all_ids(), ids);
        assert_eq!(rt.state.selected_ids(), ids);
        let (lo, hi) = rt.state.projection().bounds_for(&ids).unwrap();
        let bounds = rt.state.bounds.get();
        for p in [lo, hi] {
            assert!(bounds.contains(&(rt.state.camera.origin(bounds) + p * rt.state.camera.scale)));
        }
    }
    press(&mut rt, "isolate-element");
    assert_eq!(rt.state.projection().all_ids(), original.all_ids());
    assert_eq!(rt.state.editor.plan.project, before);
}

#[test]
fn temporary_visibility_category_preserves_projection_when_picking_subset() {
    let mut rt = workspace("examples/footings.json");
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    pick(&mut rt, "visibility-scope", 1);
    press(&mut rt, "isolate-element");
    let columns = (1..=6).collect::<selection::Ids>();
    assert_eq!(rt.state.projection().all_ids(), columns);
    click_model(&mut rt, [0., -3., 1.8]);
    assert_eq!(rt.state.selected_id(), Some(2));
    assert_eq!(rt.state.projection().all_ids(), columns);
    key(&mut rt, Key::Command('a'));
    assert_eq!(rt.state.multi, columns);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.projection().all_ids().len(), 19);
    assert!(!rt.state.visibility.active());
}

#[test]
fn temporary_visibility_hide_categories_excludes_hidden_ids_from_reselection() {
    let mut rt = workspace("examples/footings.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    modified_pick(
        &mut rt,
        [-2.5, -3., 3.6],
        rune::Mods {
            ctrl: true,
            ..Default::default()
        },
    );
    pick(&mut rt, "visibility-scope", 1);
    press(&mut rt, "hide-elements");
    assert!(rt.find("properties").is_none());
    let pads = (15..=20).collect::<selection::Ids>();
    assert_eq!(rt.state.projection().all_ids(), pads);
    rt.key(KeyEvent {
        key: Key::Left,
        mods: rune::Mods {
            ctrl: true,
            ..Default::default()
        },
    });
    rt.frame(0.02);
    assert!(rt.state.selected_ids().is_empty());
    key(&mut rt, Key::Command('a'));
    assert_eq!(rt.state.multi, pads);
    press(&mut rt, "hide-elements");
    assert!(rt.state.projection().all_ids().is_empty());
    press(&mut rt, "show-hidden");
    assert_eq!(rt.state.projection().all_ids().len(), 19);
    assert_eq!(rt.state.editor.plan.project, before);
}

#[test]
fn temporary_visibility_hiding_walls_preserves_slab_then_resets_on_plan() {
    let mut rt = workspace("examples/slab.json");
    press(&mut rt, "cmd-3");
    key(&mut rt, Key::Command('a'));
    press(&mut rt, "only-Wall");
    press(&mut rt, "hide-elements");
    assert_eq!(rt.state.projection().all_ids(), selection::Ids::from([11]));
    press(&mut rt, "fit-plan");
    click_model(&mut rt, [-2.5, 2., 0.]);
    assert_eq!(rt.state.selected_id(), Some(11));
    press(&mut rt, "plan");
    press(&mut rt, "cmd-3");
    assert!(!rt.state.visibility.active());
    assert!(rt.state.projection().all_ids().len() > 1);
}

#[test]
fn temporary_visibility_spans_levels_and_never_changes_saved_geometry() {
    let mut rt = workspace("examples/slab.json");
    rt.state.editor.plan.add_level(true);
    let before = rt.state.editor.plan.project.clone();
    let upper = before.levels[1].slab.as_ref().unwrap().id;
    press(&mut rt, "cmd-3");
    key(&mut rt, Key::Command('a'));
    press(&mut rt, "only-Slab");
    press(&mut rt, "isolate-element");
    assert_eq!(
        rt.state.projection().all_ids(),
        selection::Ids::from([11, upper])
    );
    press(&mut rt, "isolate-level");
    assert!(
        rt.state.isolate_floor,
        "level button, actual level {} selected {:?}",
        rt.state.editor.plan.level,
        rt.state.selected_ids()
    );
    assert_eq!(
        rt.state.projection().all_ids(),
        selection::Ids::from([upper])
    );
    assert_eq!(rt.state.selected_id(), Some(upper));
    press(&mut rt, "isolate-element");
    press(&mut rt, "hide-elements");
    let dir = std::env::temp_dir().join(format!("civilcad-visibility-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("check.json");
    rt.state.editor.plan.project.save(&path).unwrap();
    assert_eq!(Project::load(&path).unwrap(), before);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn save_home_view_and_reopen_from_plan() {
    let path = std::env::temp_dir().join(format!("civilcad-views-{}.json", std::process::id()));
    std::fs::copy("examples/footings.json", &path).unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    press(&mut rt, "tab-View");
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-5., -3., 1.8]);
    press(&mut rt, "isolate-element");
    pick(&mut rt, "visual-style", 2);
    pick(&mut rt, "orbit", 5);
    press(&mut rt, "isolate-level");
    let (x, y) = rt.find("drawing").unwrap();
    rt.wheel_event(rune::WheelEvent::new(0., 50.).at(x + 60., y));
    rt.frame(0.02);
    let camera = rt.state.camera;
    press(&mut rt, "save-view");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("  Base  ".into()));
    press(&mut rt, "set-home");
    press(&mut rt, "view-visibility");
    press(&mut rt, "apply-form");
    let project = rt.state.editor.plan.project.clone();
    assert_eq!(project.views[0].name, "Base");
    assert_eq!(project.views[0].hidden.len(), 18);
    press(&mut rt, "cmd-s");
    let mut rt = workspace(path.to_str().unwrap());
    std::fs::remove_file(path).unwrap();
    assert_eq!(rt.state.editor.plan.project, project);
    let plan = rt.state.camera;
    press(&mut rt, "tab-View");
    press(&mut rt, "home-view");
    assert_eq!(rt.state.camera.offset, camera.offset);
    assert_eq!(rt.state.camera.scale, camera.scale);
    assert!(rt.state.orientation.is_bottom() && rt.state.isolate_floor);
    assert_eq!(rt.state.visual_style, crate::axon::VisualStyle::Xray);
    assert_eq!(rt.state.projection().all_ids(), selection::Ids::from([1]));
    press(&mut rt, "plan");
    assert_eq!(rt.state.camera.offset, plan.offset);
    assert_eq!(rt.state.camera.scale, plan.scale);
}

#[test]
fn named_views_rename_update_delete_and_history() {
    let mut rt = workspace("examples/views.json");
    press(&mut rt, "tab-View");
    pick(&mut rt, "named-views", 1);
    assert_eq!(rt.state.projection().all_ids().len(), 6);
    press(&mut rt, "save-view");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("FRAME OVERVIEW".into()));
    key(&mut rt, Key::Enter);
    assert!(rt.state.message.contains("already"));
    rt.state.ui.first = TextEdit::new("Copy");
    press(&mut rt, "apply-form");
    assert!(rt.state.editor.plan.project.views[3].hidden.is_empty());
    press(&mut rt, "home-view");
    assert_eq!(rt.state.projection().all_ids().len(), 19);
    pick(&mut rt, "orbit", 4);
    press(&mut rt, "edit-view");
    rt.state.ui.first = TextEdit::new("Structure");
    press(&mut rt, "apply-form");
    let view = &rt.state.editor.plan.project.views[0];
    assert_eq!(view.name, "Structure");
    assert!(!view.orientation.is_top());
    press(&mut rt, "edit-view");
    press(&mut rt, "update-view");
    press(&mut rt, "apply-form");
    assert!(rt.state.editor.plan.project.views[0].orientation.is_top());
    press(&mut rt, "edit-view");
    press(&mut rt, "delete-view");
    assert!(rt.state.editor.plan.project.home_view.is_none());
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.home_view, Some(21));
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.plan.project.views.len(), 3);
    assert!(rt.state.editor.plan.project.home_view.is_none());
}

#[test]
fn beam_defaults_and_selection_cutbacks_are_independent() {
    let mut rt = workspace("examples/columns.json");
    press(&mut rt, "tab-Structure");
    press(&mut rt, "beam-defaults");
    assert_eq!(rt.state.ui.first.text, "12.7");
    press(&mut rt, "flush-ends");
    press(&mut rt, "apply-form");
    press(&mut rt, "frame-columns");
    assert!(
        rt.state.editor.plan.project.levels[0]
            .beams
            .iter()
            .all(|b| b.cutback_tenths_mm == [0; 2])
    );
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 80., y + 96.);
    press(&mut rt, "beam-ends");
    rt.state.ui.first = TextEdit::new("12.7");
    rt.state.ui.second = TextEdit::new("-25");
    press(&mut rt, "apply-form");
    let floor = &rt.state.editor.plan.project.levels[0];
    let index = rt.state.editor.plan.beam.unwrap();
    assert_eq!(floor.beams[index].supports, [1, 2]);
    let span = floor.beams[index].span(floor).unwrap();
    let [a, b, _, _] = span.footprint();
    assert!((a[0] + 4.7873).abs() < 1e-6 && (b[0] + 0.175).abs() < 1e-6);
    assert!((span.cut_length.unwrap() - 4.6123).abs() < 1e-8);
    assert_eq!(rt.state.beam_cutbacks, [0; 2]);
    assert_eq!(floor.beams[1].cutback_tenths_mm, [0; 2]);
    press(&mut rt, "cmd-z");
    assert_eq!(
        rt.state.editor.plan.project.levels[0].beams[index].cutback_tenths_mm,
        [0; 2]
    );
}

#[test]
fn batch_cutbacks_preserve_mixed_ends_and_reject_collapsed_spans_atomically() {
    let mut rt = workspace("examples/beam-ends.json");
    let before = rt.state.editor.plan.project.clone();
    press(&mut rt, "cmd-3");
    key(&mut rt, Key::Command('a'));
    press(&mut rt, "only-Beam");
    press(&mut rt, "beam-ends");
    assert!(rt.state.ui.first.text.is_empty() && rt.state.ui.second.text.is_empty());
    for input in ["NaN", "0.01", "4600"] {
        rt.state.ui.second = TextEdit::new(input);
        press(&mut rt, "apply-form");
        assert!(rt.state.ui.form.is_some() && !rt.state.message.is_empty());
        assert_eq!(rt.state.editor.plan.project, before);
    }
    rt.state.ui.second = TextEdit::new("7.5");
    press(&mut rt, "apply-form");
    let project = &rt.state.editor.plan.project;
    let ends = |p: &crate::model::Project| {
        p.levels[0]
            .beams
            .iter()
            .map(|b| b.cutback_tenths_mm)
            .collect::<Vec<_>>()
    };
    assert_eq!(ends(project), [[127, 75], [-500, 75]]);
    let path = std::env::temp_dir().join(format!("civilcad-cutback-{}.json", std::process::id()));
    project.save(&path).unwrap();
    let loaded = crate::model::Project::load(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(loaded, *project);
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project, before);
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.plan.project, loaded);
}

#[test]
fn plan_selection_box_cuts_neighbours_and_drag_updates_hits_without_model_edits() {
    let mut rt = workspace("examples/footings.json");
    let before = rt.state.editor.plan.project.clone();
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 160., y + 96.);
    assert_eq!(rt.state.selected_id(), Some(1));
    press(&mut rt, "selection-box");
    assert!(rt.state.tool == Tool::Preview);
    assert_eq!(
        rt.state.projection().all_ids(),
        selection::Ids::from([1, 8, 12, 15])
    );
    let v = &rt.state;
    let section = v.section_box.unwrap();
    let mut top = section.center();
    top[2] = section.max[2];
    let (x, y) = rt.find("drawing").unwrap();
    let at = point(x, y) + v.camera.offset + v.orientation.screen(top) * v.camera.scale;
    let end = at + point(0., v.camera.scale);
    rt.pointer_move(at.x, at.y);
    rt.pointer_down(at.x, at.y);
    rt.pointer_move(end.x, end.y);
    rt.pointer_up(end.x, end.y);
    rt.frame(0.02);
    assert!((rt.state.section_box.unwrap().max[2] - 2.7).abs() < 0.001);
    assert_eq!(
        rt.state.projection().all_ids(),
        selection::Ids::from([1, 15])
    );
    press(&mut rt, "box-handles");
    assert!(!rt.state.box_handles);
    pick(&mut rt, "orbit", 4);
    click_model(&mut rt, [-5., -3., 2.7]);
    assert_eq!(rt.state.selected_id(), Some(1));
    press(&mut rt, "clear-box");
    assert_eq!(rt.state.projection().all_ids().len(), 19);
    assert_eq!(rt.state.editor.plan.project, before);
    press(&mut rt, "plan");
    assert!(rt.state.section_box.is_none());
    assert_eq!(rt.state.camera.scale, INITIAL_SCALE);
}

#[test]
fn saved_joint_box_survives_orbit_and_can_be_replaced_from_a_multi_selection() {
    let mut rt = workspace("examples/views.json");
    press(&mut rt, "tab-View");
    pick(&mut rt, "named-views", 2);
    let joint = rt.state.section_box.unwrap();
    let ids = selection::Ids::from([1, 8, 12]);
    for i in 0..6 {
        pick(&mut rt, "orbit", i);
        assert_eq!(rt.state.projection().all_ids(), ids);
    }
    key(&mut rt, Key::Command('a'));
    press(&mut rt, "only-Beam");
    press(&mut rt, "selection-box");
    let larger = rt.state.section_box.unwrap();
    assert_ne!(larger, joint);
    assert_eq!(rt.state.multi, selection::Ids::from([8, 12]));
    press(&mut rt, "save-view");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("Framing".into()));
    key(&mut rt, Key::Enter);
    press(&mut rt, "clear-box");
    let path =
        std::env::temp_dir().join(format!("civilcad-section-box-{}.json", std::process::id()));
    rt.state.editor.plan.project.save(&path).unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    std::fs::remove_file(path).unwrap();
    press(&mut rt, "tab-View");
    pick(&mut rt, "named-views", 3);
    assert_eq!(rt.state.section_box, Some(larger));
    assert!(!rt.state.box_handles);
    press(&mut rt, "home-view");
    assert!(rt.state.section_box.is_none());
}

#[test]
fn numeric_section_box_limits_in_top_view_validate_and_discard_clipped_selection() {
    let mut rt = workspace("examples/views.json");
    press(&mut rt, "tab-View");
    pick(&mut rt, "named-views", 2);
    pick(&mut rt, "orbit", 4);
    key(&mut rt, Key::Command('a'));
    let initial = rt.state.section_box;
    pick(&mut rt, "box-limits", 2);
    for invalid in ["NaN", "-1", "99999"] {
        rt.state.ui.second = TextEdit::new(invalid);
        press(&mut rt, "apply-form");
        assert_eq!(rt.state.section_box, initial);
        assert!(rt.state.ui.form.is_some());
    }
    rt.state.ui.second = TextEdit::new("3.0001");
    press(&mut rt, "apply-form");
    assert_eq!(rt.state.section_box.unwrap().max[2], 3.);
    assert_eq!(rt.state.selected_ids(), selection::Ids::from([1]));
    assert_eq!(rt.state.projection().all_ids(), selection::Ids::from([1]));
    assert_eq!(rt.state.editor.plan.project.views[2].section_box, initial);
}

#[test]
fn rotated_box_clips_two_beams_and_aligns_to_selected_member() {
    let mut rt = workspace("examples/angled-box.json");
    press(&mut rt, "tab-View");
    press(&mut rt, "home-view");
    pick(&mut rt, "orbit", 4);
    let v = &rt.state;
    let proj = v.projection();
    let hit = |x, y| proj.hits(v.orientation.screen([x, y, 3.]), 0.);
    assert_eq!(hit(1.44, 1.08), vec![(0, 5)]);
    assert!(hit(1.68, 1.26).is_empty());
    assert_eq!(hit(-0.42, 0.56), vec![(0, 6)]);
    assert!(hit(-0.54, 0.72).is_empty());
    click_model(&mut rt, [-0.42, 0.56, 2.85]);
    assert_eq!(rt.state.selected_id(), Some(6));
    pick(&mut rt, "box-limits", 4);
    let aligned = rt.state.section_box.unwrap();
    assert!((aligned.angle + 53.1301).abs() < 0.001);
    assert!((aligned.max[1] - aligned.min[1] - 0.5).abs() < 0.001);
    assert!(aligned.max[0] - aligned.min[0] > 9.);
    assert_eq!(
        rt.state.projection().all_ids(),
        selection::Ids::from([6, 3, 4])
    );
    assert!(rt.state.box_handles);
}

#[test]
fn rotated_box_tracks_wall_and_round_trips_angle_without_moving_centre() {
    let mut rt = workspace("examples/slab.json");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 160., y - 150.);
    assert_eq!(rt.state.selected_id(), Some(2));
    press(&mut rt, "selection-box");
    press(&mut rt, "tab-View");
    pick(&mut rt, "box-limits", 4);
    let aligned = rt.state.section_box.unwrap();
    assert!((aligned.angle - 37.23483).abs() < 0.001);
    assert!((aligned.max[1] - aligned.min[1] - 0.4).abs() < 0.001);
    pick(&mut rt, "box-limits", 3);
    rt.state.ui.first = TextEdit::new("NaN");
    press(&mut rt, "apply-form");
    assert!(rt.state.ui.form.is_some());
    assert_eq!(rt.state.section_box, Some(aligned));
    rt.state.ui.first = TextEdit::new("-315");
    press(&mut rt, "apply-form");
    let turn = rt.state.section_box.unwrap();
    assert_eq!(turn.angle, 45.);
    for i in 0..3 {
        assert!((aligned.center()[i] - turn.center()[i]).abs() < 1e-5);
        assert!((aligned.max[i] - aligned.min[i] - turn.max[i] + turn.min[i]).abs() < 1e-5);
    }
    press(&mut rt, "save-view");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("Diagonal".into()));
    key(&mut rt, Key::Enter);
    let path = std::env::temp_dir().join(format!("cc-rotation-{}.json", std::process::id()));
    rt.state.editor.plan.project.save(&path).unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    std::fs::remove_file(path).unwrap();
    press(&mut rt, "tab-View");
    pick(&mut rt, "named-views", 0);
    assert_eq!(rt.state.section_box, Some(turn));
    pick(&mut rt, "box-limits", 4);
    assert_eq!(rt.state.section_box.unwrap().angle, 0.);
}

#[test]
fn rotate_and_resize_box_handles_follow_local_axes_above_and_below() {
    for preset in [4, 5] {
        let mut rt = workspace("examples/views.json");
        press(&mut rt, "tab-View");
        pick(&mut rt, "named-views", 2);
        pick(&mut rt, "orbit", preset);
        press(&mut rt, "box-handles");
        let v = &rt.state;
        let original = v.section_box.unwrap();
        let (x, y) = rt.find("drawing").unwrap();
        let center = point(x, y)
            + v.camera.offset
            + v.orientation.screen(original.center()) * v.camera.scale;
        let x_axis = v.orientation.screen([1., 0., 0.]) * v.camera.scale;
        let y_axis = v.orientation.screen([0., 1., 0.]) * v.camera.scale;
        let start = center + x_axis + x_axis.normalize() * 30.;
        let end = center + y_axis + y_axis.normalize() * 30.;
        let drag = |rt: &mut Runtime<Viewport>, a: Point, b: Point| {
            rt.pointer_move(a.x, a.y);
            rt.pointer_down(a.x, a.y);
            rt.pointer_move(b.x, b.y);
            rt.pointer_up(b.x, b.y);
            rt.frame(0.02);
        };
        drag(&mut rt, start, end);
        let rotated = rt.state.section_box.unwrap();
        assert!((rotated.angle - 90.).abs() < 0.001, "{rotated:?}");
        drag(&mut rt, center + y_axis, center + y_axis * 0.75);
        let resized = rt.state.section_box.unwrap();
        assert!((resized.max[0] - rotated.max[0] + 0.25).abs() < 0.001);
        assert_eq!(resized.min, rotated.min);
        assert_eq!(rt.state.orientation.preset(), Some(preset));
    }
}

#[test]
fn export_ordered_saved_3d_sheets_without_opening_a_view() {
    let mut rt = workspace("examples/views.json");
    let before = rt.state.editor.plan.project.clone();
    let dir = std::env::temp_dir().join(format!("cc-saved-pdf-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 6);
    assert_eq!(rt.state.print_views().len(), 3);
    pick(&mut rt, "pdf-views", 1);
    assert!(rt.state.export("views-3d.pdf").is_err());
    pick(&mut rt, "pdf-views", 4);
    pick(&mut rt, "pdf-views", 3);
    press(&mut rt, "cmd-views-3d");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let pdf = read("views.views-3d.pdf");
    assert!(pdf.contains("/Count 2 /Kids"));
    assert!(pdf.find("(Corner joint)").unwrap() < pdf.find("(Footings below)").unwrap());
    assert!(!pdf.contains("Frame overview"));
    assert!(pdf.contains("Hidden line") && pdf.contains("Section box"));
    assert!(rt.state.tool == Tool::Select);
    assert_eq!(rt.state.editor.plan.project, before);
    pick(&mut rt, "pdf-views", 0);
    press(&mut rt, "cmd-views-3d");
    assert!(read("views.views-3d (1).pdf").contains("/Count 3 /Kids"));
    assert_eq!(pdf, read("views.views-3d.pdf"));
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::copy(
            dir.join("views.views-3d (1).pdf"),
            std::path::Path::new(&target).join("saved.pdf"),
        )
        .unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_current_box_and_visible_window_use_live_geometry_without_overlays() {
    let mut rt = workspace("examples/angled-box.json");
    let dir = std::env::temp_dir().join(format!("cc-3d-pdf-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    assert!(rt.state.export("view-3d.pdf").is_err());
    press(&mut rt, "tab-View");
    press(&mut rt, "home-view");
    pick(&mut rt, "visual-style", 2);
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 4);
    press(&mut rt, "cmd-view-3d");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let fit = read("angled-box.view-3d.pdf");
    assert!(fit.contains("/XR gs") && fit.contains("X-ray") && fit.contains("Section box"));
    assert_eq!(fit.matches(" re W n").count(), 1); // Drawing frame only.
    press(&mut rt, "box-handles");
    key(&mut rt, Key::Command('a'));
    rt.state.camera.scale *= 3.;
    rt.state.camera.offset *= 3.;
    rt.state.camera.offset.x += 120.;
    press(&mut rt, "cmd-view-3d");
    assert_eq!(fit, read("angled-box.view-3d (1).pdf"));
    pick(&mut rt, "sheet-picker", 5);
    press(&mut rt, "cmd-window-3d");
    let window = read("angled-box.window-3d.pdf");
    assert!(window.contains("Visible window") && window.matches(" re W n").count() == 2);
    assert_ne!(fit, window);
    assert_eq!(rt.state.selected_ids().len(), 2);
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        for (name, doc) in [("fit.pdf", fit), ("window.pdf", window)] {
            std::fs::write(std::path::Path::new(&target).join(name), doc).unwrap();
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_pdf_view_order_uses_ids_and_keeps_titles_through_rename_and_removal() {
    let mut rt = workspace("examples/views.json");
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 6);
    pick(&mut rt, "pdf-views", 1);
    pick(&mut rt, "pdf-views", 3);
    pick(&mut rt, "pdf-views", 4);
    rt.state.editor.edit(|p| {
        p.project.views.remove(1);
        p.project.views[1].name = "Café (北)".to_owned();
    });
    let views = rt.state.print_views();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].name, "Café (北)");
    let doc = crate::sheets::axon::saved(&rt.state.editor.plan.project, &views);
    assert!(
        std::str::from_utf8(&doc)
            .unwrap()
            .contains("/ActualText <FEFF00430061006600E90020002853170029>")
    );
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::write(std::path::Path::new(&target).join("title.pdf"), doc).unwrap();
    }
    key(&mut rt, Key::Command('z'));
    assert_eq!(
        rt.state
            .print_views()
            .iter()
            .map(|v| v.id)
            .collect::<Vec<_>>(),
        [22, 23]
    );
}

#[test]
fn export_mixed_sheet_set_after_edit_history_and_reopening() {
    let mut rt = workspace("examples/views.json");
    let expected = rt.state.active_set().unwrap().pages.clone();
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 7);
    press(&mut rt, "new-set");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("Issue".into()));
    press(&mut rt, "apply-form");
    assert!(rt.state.message.contains("at least one"));
    press(&mut rt, "set-all");
    assert_eq!(rt.state.ui.set_pages.len(), 10);
    press(&mut rt, "set-clear");
    for i in [0, 9, 4, 6, 1] {
        press(&mut rt, &format!("add-page-{i}"));
    }
    press(&mut rt, "drop-page-4");
    press(&mut rt, "page-up-1");
    press(&mut rt, "page-down-2");
    press(&mut rt, "apply-form");
    assert_eq!(rt.state.active_set().unwrap().pages, expected);
    assert_eq!(rt.state.active_set().unwrap().name, "Issue");
    press(&mut rt, "edit-set");
    press(&mut rt, "sort-set");
    press(&mut rt, "copy-set");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("ISSUE".into()));
    press(&mut rt, "apply-form");
    assert!(rt.state.message.contains("already"));
    key(&mut rt, Key::Escape);
    press(&mut rt, "edit-set");
    press(&mut rt, "copy-set");
    press(&mut rt, "first");
    key(&mut rt, Key::Text("Archive".into()));
    press(&mut rt, "apply-form");
    assert_eq!(rt.state.active_set().unwrap().name, "Archive");
    press(&mut rt, "edit-set");
    press(&mut rt, "delete-set");
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.sheet_sets.len(), 3);
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.plan.project.sheet_sets.len(), 2);
    let dir = std::env::temp_dir().join(format!("cc-mixed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("frame.json");
    rt.state.editor.plan.project.save(&path).unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    rt.state.downloads = Some(dir.clone());
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 7);
    pick(&mut rt, "set-picker", 1);
    assert_eq!(rt.state.active_set().unwrap().name, "Issue");
    assert_eq!(rt.state.active_set().unwrap().pages, expected);
    press(&mut rt, "cmd-sheet-set");
    let doc = std::fs::read_to_string(dir.join("frame.sheet-set.pdf")).unwrap();
    let mut rest = doc.as_str();
    for n in [703, 101, 301, 203] {
        rest = rest.split_once(&format!("(A-{n})")).unwrap().1;
    }
    assert!(doc.contains("/Count 4 /Kids"));
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::write(std::path::Path::new(&target).join("mixed.pdf"), doc).unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_individual_pdfs_with_saved_naming_rule_and_no_overwrites() {
    let mut rt = workspace("examples/views.json");
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 7);
    press(&mut rt, "edit-set");
    pick(&mut rt, "pdf-mode", 3);
    press(&mut rt, "second");
    key(&mut rt, Key::Text("{typo}".into()));
    press(&mut rt, "apply-form");
    assert!(rt.state.message.contains("{project}"));
    pick(&mut rt, "pdf-mode", 1);
    press(&mut rt, "apply-form");
    assert_eq!(
        rt.state.active_set().unwrap().file_rule.as_deref(),
        Some(crate::sheets::sets::naming::DEFAULT)
    );
    press(&mut rt, "cmd-z");
    assert!(rt.state.active_set().unwrap().file_rule.is_none());
    press(&mut rt, "cmd-y");
    press(&mut rt, "edit-set");
    pick(&mut rt, "pdf-mode", 3);
    press(&mut rt, "second");
    let rule = "{project}_{set}_{page}_{number}_{name}-D";
    key(&mut rt, Key::Text(rule.into()));
    press(&mut rt, "apply-form");
    let dir = std::env::temp_dir().join(format!("cc-individual-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Review.json");
    rt.state.editor.plan.project.save(&path).unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    assert_eq!(
        rt.state.active_set().unwrap().file_rule.as_deref(),
        Some(rule)
    );
    rt.state.downloads = Some(dir.clone());
    press(&mut rt, "tab-Export");
    pick(&mut rt, "sheet-picker", 7);
    press(&mut rt, "cmd-sheet-set");
    let folder = dir.join("Review - Frame review");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
    for (i, title) in [
        "A-703_Corner joint",
        "A-101_Ground",
        "A-301_Section S7",
        "A-203_South elevation",
    ]
    .iter()
    .enumerate()
    {
        let n = i + 1;
        let name = format!("Review_Frame review_{n:03}_{title}-D.pdf");
        let doc = std::fs::read_to_string(folder.join(&name)).unwrap();
        assert!(doc.contains("/Count 1 /Kids"));
        assert!(doc.contains(&format!("SHEET {n} OF 4")));
        if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
            std::fs::write(std::path::Path::new(&target).join(name), doc).unwrap();
        }
    }
    std::fs::write(folder.join("keep"), "ok").unwrap();
    press(&mut rt, "cmd-sheet-set");
    assert_eq!(
        std::fs::read_dir(dir.join("Review - Frame review (1)"))
            .unwrap()
            .count(),
        4
    );
    assert_eq!(std::fs::read_to_string(folder.join("keep")).unwrap(), "ok");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn align_reuses_grid_moves_beam_supports_and_pads_and_undoes_each_click() {
    let mut rt = workspace("examples/footings.json");
    let p = &mut rt.state.editor.plan.project;
    assert!(p.place_grid(Grid {
        horizontal: true,
        number: 3,
        coordinate: 0
    }));
    let original = p.clone();
    press(&mut rt, "tab-Modify");
    press(&mut rt, "cmd-a");
    assert!(rt.state.tool == Tool::Align(None));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 240., y);
    assert!(matches!(rt.state.tool, Tool::Align(Some(_))));
    rt.pointer_move(x - 80., y + 96.);
    rt.frame(0.02);
    assert_eq!(rt.state.editor.plan.project, original);
    tap(&mut rt, x - 80., y + 96.);
    let moved = rt.state.editor.plan.project.clone();
    let floor = &moved.levels[0];
    assert_eq!(floor.columns[0].center, [-5000, 0]);
    assert_eq!(floor.columns[1].center, [0, 0]);
    assert_eq!(floor.beams[0].span(floor).unwrap().axis.a, [-5000, 0]);
    for id in [1, 2] {
        assert_eq!(
            floor
                .footings
                .iter()
                .find(|f| f.host == Some(id))
                .unwrap()
                .center[1],
            0
        );
    }
    assert!(moved.valid());
    tap(&mut rt, x + 160., y + 96.);
    assert_eq!(
        rt.state.editor.plan.project.levels[0].columns[2].center,
        [5000, 0]
    );
    press(&mut rt, "cmd-v");
    assert!(rt.state.tool == Tool::Select);
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project, moved);
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project, original);
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.plan.project, moved);
}

#[test]
fn align_wall_to_wall_keeps_doors_on_their_world_station() {
    let mut rt = workspace("examples/empty-test.json");
    let p = &mut rt.state.editor.plan.project;
    p.append_wall(0, Wall::between([-2000, -2000], [-2000, 2000]).unwrap());
    p.append_wall(0, Wall::between([0, 0], [6000, 0]).unwrap());
    p.place(0, 1, Opening::Door, 2500);
    key(&mut rt, Key::Text("a".into()));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 64., y - 40.);
    tap(&mut rt, x + 32., y);
    let wall = &rt.state.editor.walls()[1];
    assert_eq!((wall.a, wall.b), ([-2000, 0], [6000, 0]));
    assert_eq!(wall.inserts[0].offset, 4500);
    assert!(rt.state.editor.plan.project.valid());
    key(&mut rt, Key::Escape);
    assert!(rt.state.tool == Tool::Select);
}

#[test]
fn align_faces_uses_clicked_side_and_preserves_reference_across_preference_changes() {
    let mut rt = workspace("examples/empty-test.json");
    let p = &mut rt.state.editor.plan.project;
    p.append_wall(0, Wall::between([-6000, 0], [-1000, 0]).unwrap());
    p.append_wall(0, Wall::between([6000, 3000], [1000, 3000]).unwrap());
    p.set_width(0, 1, 400);
    assert!(p.place_grid(Grid {
        horizontal: true,
        number: 1,
        coordinate: 0
    }));
    key(&mut rt, Key::Text("a".into()));
    pick(&mut rt, "align-preference", 1);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 90., y - 3.);
    tap(&mut rt, x - 90., y + 3.);
    assert_eq!(rt.state.editor.walls()[0].a, [-6000, 0]);
    tap(&mut rt, x + 90., y - 96. - 5.);
    assert_eq!(rt.state.editor.walls()[1].a, [6000, -100]);
    pick(&mut rt, "align-preference", 0);
    tap(&mut rt, x + 90., y + 3.);
    assert_eq!(rt.state.editor.walls()[1].a, [6000, 100]);
    assert!(rt.state.editor.plan.project.valid());
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.walls()[1].a, [6000, -100]);
}

#[test]
fn align_core_centre_follows_asymmetric_finishes_across_sessions_of_the_tool() {
    let mut rt = workspace("examples/empty-test.json");
    let p = &mut rt.state.editor.plan.project;
    p.append_wall(0, Wall::between([-4000, 3000], [4000, 3000]).unwrap());
    p.create_type(0, 0, "Cavity".into());
    p.change_layers(0, |layers| {
        layers.push(crate::compound::Layer {
            left: true,
            width: 200,
            material: None,
        })
    });
    assert!(p.place_grid(Grid {
        horizontal: true,
        number: 1,
        coordinate: 0
    }));
    key(&mut rt, Key::Text("a".into()));
    pick(&mut rt, "align-preference", 3);
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Text("a".into()));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x, y - 96.);
    assert_eq!(rt.state.editor.walls()[0].a, [-4000, 100]);
    assert!(rt.state.editor.plan.project.valid());
    pick(&mut rt, "align-preference", 2);
    tap(&mut rt, x, y - 8.);
    assert_eq!(rt.state.editor.walls()[0].a, [-4000, 0]);
}

#[test]
fn grid_lock_reopens_moves_frame_and_unlocks_in_properties() {
    let mut rt = workspace("examples/footings.json");
    key(&mut rt, Key::Text("a".into()));
    assert!(rt.find("lock-grid").is_none());
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 240., y + 96.);
    press(&mut rt, "lock-grid");
    tap(&mut rt, x - 80., y + 96.);
    tap(&mut rt, x + 160., y + 96.);
    let project = &rt.state.editor.plan.project;
    assert_eq!(project.locks.len(), 2);
    assert!(project.valid());
    let path = std::env::temp_dir().join(format!("cc-locks-{}.json", std::process::id()));
    project.save(&path).unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    std::fs::remove_file(path).unwrap();
    assert_eq!(rt.state.editor.plan.project, *project);
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 3);
    press(&mut rt, "move-grid");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 240., y);
    let moved = rt.state.editor.plan.project.clone();
    assert_eq!(moved.grids[3].coordinate, 0);
    for c in &moved.levels[0].columns[..3] {
        assert_eq!(c.center[1], 0);
        assert_eq!(
            moved.levels[0]
                .footings
                .iter()
                .find(|f| f.host == Some(c.id))
                .unwrap()
                .center,
            c.center
        );
    }
    assert!(moved.valid());
    press(&mut rt, "cmd-z");
    assert_eq!(&rt.state.editor.plan.project, project);
    press(&mut rt, "cmd-y");
    assert_eq!(rt.state.editor.plan.project, moved);
    key(&mut rt, Key::Escape);
    tap(&mut rt, x + 160., y);
    press(&mut rt, "unlock-grid-1");
    assert_eq!(rt.state.editor.plan.project.locks.len(), 1);
    press(&mut rt, "close-properties");
    pick(&mut rt, "annotation-picker", 3);
    press(&mut rt, "unlock-all-grid");
    assert!(rt.state.editor.plan.project.locks.is_empty());
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.locks.len(), 1);
}

#[test]
fn grid_lock_wall_face_and_end_follow_grid_without_moving_door() {
    let mut rt = workspace("examples/empty-test.json");
    let p = &mut rt.state.editor.plan.project;
    p.append_wall(0, Wall::between([-6000, 3000], [-1000, 3000]).unwrap());
    p.append_wall(0, Wall::between([2000, 2000], [2000, 8000]).unwrap());
    p.place(0, 1, Opening::Door, 3000);
    assert!(p.place_grid(Grid {
        horizontal: true,
        number: 1,
        coordinate: 0
    }));
    key(&mut rt, Key::Text("a".into()));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    press(&mut rt, "lock-grid");
    pick(&mut rt, "align-preference", 1);
    tap(&mut rt, x - 80., y - 99.);
    tap(&mut rt, x + 64., y - 82.);
    let p = &rt.state.editor.plan.project;
    assert_eq!(p.locks.len(), 2);
    assert_eq!(p.levels[0].walls[0].a[1], -100);
    assert_eq!(p.levels[0].walls[1].a[1], 0);
    assert!(p.valid());
    let mut g = p.grids[0];
    g.coordinate = 1000;
    rt.state.editor.edit(|p| assert!(p.project.place_grid(g)));
    let p = &rt.state.editor.plan.project;
    assert_eq!(p.levels[0].walls[0].a[1], 900);
    assert_eq!(p.levels[0].walls[1].a[1], 1000);
    assert_eq!(p.levels[0].walls[1].inserts[0].offset, 4000);
    let before = p.clone();
    g.coordinate = 5000;
    rt.state.editor.edit(|p| assert!(!p.project.place_grid(g)));
    assert_eq!(rt.state.editor.plan.project, before);
}

#[test]
fn reveal_grid_locks_selects_exact_owner_and_respects_level_and_history() {
    let mut rt = workspace("examples/grid-locks.json");
    let original = rt.state.editor.plan.project.clone();
    assert!(rt.state.lock_badges().is_empty());
    press(&mut rt, "reveal-locks");
    let badges = rt.state.lock_badges();
    assert_eq!(badges.len(), 6);
    for b in &badges {
        assert_eq!(
            badges
                .iter()
                .filter(|other| other.bounds.contains(&b.bounds.center()))
                .count(),
            1
        );
    }
    let (x, y) = rt.find("drawing").unwrap();
    let origin = point(x, y) - rt.state.bounds.get().center();
    let at = origin + badges[0].bounds.center();
    tap(&mut rt, at.x, at.y);
    assert_eq!(rt.state.selected_id(), Some(8));
    assert_eq!(rt.state.editor.plan.project, original);
    press(&mut rt, "unlock-grid-0");
    assert_eq!(rt.state.lock_badges().len(), 5);
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.lock_badges().len(), 6);
    press(&mut rt, "reveal-locks");
    assert!(rt.state.lock_badges().is_empty());
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 3);
    press(&mut rt, "move-grid");
    assert_eq!(rt.state.lock_badges().len(), 2);
    assert!(
        rt.state
            .lock_badges()
            .iter()
            .all(|b| b.lock.grid == original.grids[3])
    );
    key(&mut rt, Key::Escape);
    press(&mut rt, "tab-Levels");
    pick(&mut rt, "active-level", 1);
    assert!(rt.find("reveal-locks").is_none());
    assert_eq!(rt.state.editor.plan.project, original);
}

#[test]
fn dimension_lock_reopens_rejects_resize_and_unlocks_on_plan() {
    let mut rt = workspace("examples/dimensions.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "dimension-lock");
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(l.dimensions[0].locked_squared, Some(225000000));
    assert!(rt.state.editor.plan.project.valid());
    let file = std::env::temp_dir().join(format!("cc-dim-lock-{}.json", std::process::id()));
    rt.state.editor.plan.project.save(&file).unwrap();
    let mut rt = workspace(file.to_str().unwrap());
    std::fs::remove_file(file).unwrap();
    let original = rt.state.editor.plan.project.clone();
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 80., y + 128.);
    assert_eq!(rt.state.editor.plan.selected, Some(5));
    key(&mut rt, Key::Text("l".into()));
    for c in "16000".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    assert!(
        rt.state
            .typed_walls()
            .unwrap_err()
            .contains("Locked dimension")
    );
    key(&mut rt, Key::Enter);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.editor.plan.project, original);
    key(&mut rt, Key::Escape);
    press(&mut rt, "reveal-locks");
    let (x, y) = rt.find("drawing").unwrap();
    let badges = rt.state.dimension_badges(&rt.state.lock_badges());
    assert_eq!(badges.len(), 1);
    let at = point(x, y) - rt.state.bounds.get().center() + badges[0].1.center();
    tap(&mut rt, at.x, at.y);
    assert!(
        rt.state.editor.plan.project.levels[0].dimensions[0]
            .locked_squared
            .is_none()
    );
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project, original);
    press(&mut rt, "cmd-y");
    rt.state.begin_length(5);
    rt.state.distance_input = "16000".into();
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.editor.walls()[5].length(), 16.);
}

#[test]
fn dimension_lock_label_edits_and_host_deletion_are_undoable() {
    let mut rt = workspace("examples/dimensions.json");
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 1);
    press(&mut rt, "dimension-lock");
    let dim = rt.state.editor.plan.project.levels[0].dimensions[1];
    assert_eq!(dim.locked_squared, Some(5000 * 5000 + 3800 * 3800));
    rt.state.edit_dimension(dim.id, "Flip");
    rt.state.edit_dimension(dim.id, "Move");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    let moved = rt.state.editor.plan.project.levels[0].dimensions[1];
    assert_ne!(moved.offset, dim.offset);
    assert_eq!(moved.locked_squared, dim.locked_squared);
    rt.state.editor.edit(|p| p.project.levels[0].delete_wall(1));
    assert!(
        !rt.state.editor.plan.project.levels[0]
            .dimensions
            .contains(&moved)
    );
    rt.state.editor.history(false);
    assert!(
        rt.state.editor.plan.project.levels[0]
            .dimensions
            .contains(&moved)
    );
}

#[test]
fn spacing_value_moves_locked_chain_or_switches_side_as_one_edit() {
    let mut rt = workspace("examples/spacing.json");
    let original = rt.state.editor.plan.project.clone();
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 64., y - 128.);
    assert!(rt.state.tool == Tool::Select);
    tap(&mut rt, x - 64., y - 128.);
    assert!(matches!(rt.state.tool, Tool::Spacing { moving: 1, .. }));
    for c in "5000".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    let positions = |walls: &[Wall]| walls.iter().map(|w| w.a[0]).collect::<Vec<_>>();
    assert_eq!(
        positions(&rt.state.typed_walls().unwrap()),
        [-4000, 1000, 5000]
    );
    press(&mut rt, "spacing-side");
    assert_eq!(
        positions(&rt.state.typed_walls().unwrap()),
        [-5000, 0, 4000]
    );
    assert_eq!(rt.state.editor.plan.project, original);
    press(&mut rt, "apply-spacing");
    assert_eq!(positions(rt.state.editor.walls()), [-5000, 0, 4000]);
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project, original);
    rt.state.editor.history(true);
    assert_eq!(positions(rt.state.editor.walls()), [-5000, 0, 4000]);
}

#[test]
fn spacing_ribbon_commits_connected_walls() {
    let mut rt = workspace("examples/spacing.json");
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 0);
    press(&mut rt, "set-spacing");
    for c in "4127".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    key(&mut rt, Key::Enter);
    assert_eq!(rt.state.editor.walls()[2].a, [4127, -3000]);
    assert!(rt.state.editor.plan.project.valid());
}

#[test]
fn equal_gaps_preview_then_lock_reversed_dimensions_together() {
    let mut rt = workspace("examples/spacing.json");
    let l = &mut rt.state.editor.plan.project.levels[0];
    l.dimensions[1].anchors.reverse();
    l.dimensions[1].locked_squared = None;
    l.walls[1] = l.walls[1].relocated([-1000, -3000]).unwrap();
    let original = l.clone();
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "set-spacing");
    press(&mut rt, "equal-gaps");
    assert_eq!(rt.state.typed_walls().unwrap()[1].a, [0, -3000]);
    assert_eq!(rt.state.editor.walls()[1].a, [-1000, -3000]);
    press(&mut rt, "lock-equal-gaps");
    let l = &rt.state.editor.plan.project.levels[0];
    assert!(
        l.dimensions
            .iter()
            .all(|d| d.locked_squared == Some(16000000))
    );
    assert_eq!(l.walls[1].a, [0, -3000]);
    rt.state.editor.edit(|p| {
        let l = &mut p.project.levels[0];
        l.walls[0] = l.walls[0].relocated([-4500, -3000]).unwrap();
    });
    assert_eq!(rt.state.editor.walls()[2].a, [3500, -3000]);
    rt.state.editor.history(false);
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project.levels[0], original);
}

#[test]
fn equal_gaps_excludes_locked_ambiguous_and_half_grid_targets() {
    let rt = workspace("examples/spacing.json");
    let mut p = rt.state.editor.plan.project.clone();
    let first = p.levels[0].dimensions[0];
    assert!(p.equal_gaps(0, first).is_none());
    p.levels[0].dimensions[1].locked_squared = None;
    assert_eq!(p.equal_gaps(0, first).unwrap().mm, 4000);
    let w = &mut p.levels[0].walls[2];
    *w = w.relocated([4101, -3000]).unwrap();
    assert!(p.equal_gaps(0, first).is_none());
    let w = &mut p.levels[0].walls[2];
    *w = w.relocated([4000, -3000]).unwrap();
    p.append_wall(0, Wall::between([6000, -3000], [6000, 3000]).unwrap());
    let d = Dimension::between(&p.levels[0].walls, [0, 3000], [6000, 3000]).unwrap();
    p.add_dimension(0, d);
    assert!(p.equal_gaps(0, first).is_none());
}

#[test]
fn chain_picks_infill_rejects_duplicates_and_places_in_one_undo() {
    let mut rt = workspace("examples/chain.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-chain");
    let (x, y) = rt.find("drawing").unwrap();
    for dx in [-256., 256., 0., 0., 96., -160.] {
        tap(&mut rt, x + dx, y - 96.);
    }
    tap(&mut rt, x, y + 96.);
    assert_eq!(rt.state.chain.len(), 5);
    key(&mut rt, Key::Backspace);
    assert_eq!(rt.state.chain.len(), 4);
    tap(&mut rt, x - 160., y - 96.);
    press(&mut rt, "place-chain");
    press(&mut rt, "chain-back");
    assert_eq!(rt.state.chain.len(), 5);
    key(&mut rt, Key::Enter);
    assert!(rt.state.editor.plan.project.levels[0].dimensions.is_empty());
    tap(&mut rt, x, y - 144.);
    let p = &rt.state.editor.plan.project;
    assert!(p.valid());
    let dims = &p.levels[0].dimensions;
    assert_eq!(dims.len(), 4);
    for (i, d) in dims.iter().enumerate() {
        assert_eq!(d.offset, 1500);
        assert_eq!(
            d.anchors.map(|a| a.host().unwrap()),
            [i as u64 + 1, i as u64 + 2]
        );
    }
    let saved = dims.clone();
    rt.state.editor.history(false);
    assert!(rt.state.editor.plan.project.levels[0].dimensions.is_empty());
    rt.state.editor.history(true);
    assert_eq!(rt.state.editor.plan.project.levels[0].dimensions, saved);
}

#[test]
fn chain_diagonal_keeps_reverse_bearing_and_cancel_discards_draft() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-chain");
    press(&mut rt, "cmd-o");
    let (x, y) = rt.find("drawing").unwrap();
    for dx in [64., 0., -64.] {
        tap(&mut rt, x + dx, y - dx);
    }
    key(&mut rt, Key::Enter);
    tap(&mut rt, x + 32., y);
    let dims = &rt.state.editor.plan.project.levels[0].dimensions;
    assert_eq!(dims.len(), 2);
    assert_eq!(dims[0].points(&[]), Some([[2000, 2000], [0, 0]]));
    assert!(dims.iter().all(|d| d.offset == 707));
    tap(&mut rt, x, y);
    tap(&mut rt, x + 96., y);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.chain.len(), 0);
    assert_eq!(rt.state.editor.plan.project.levels[0].dimensions.len(), 2);
}

#[test]
fn equal_gaps_from_middle_previews_whole_row_and_persists_locks() {
    let mut rt = workspace("examples/chain.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-chain");
    let (x, y) = rt.find("drawing").unwrap();
    for dx in [-256., -160., 0., 96., 256.] {
        tap(&mut rt, x + dx, y - 96.);
    }
    key(&mut rt, Key::Enter);
    tap(&mut rt, x, y - 144.);
    key(&mut rt, Key::Escape);
    rt.state.editor.plan.project.levels[0].dimensions[1]
        .anchors
        .reverse();
    let original = rt.state.editor.plan.project.clone();
    pick(&mut rt, "annotation-picker", 1);
    press(&mut rt, "set-spacing");
    for c in "4100".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    press(&mut rt, "equal-gaps");
    let positions = |walls: &[Wall]| walls.iter().map(|w| w.a[0]).collect::<Vec<_>>();
    assert_eq!(
        positions(&rt.state.typed_walls().unwrap()),
        [-8000, -4000, 0, 4000, 8000]
    );
    assert_eq!(rt.state.editor.plan.project, original);
    press(&mut rt, "equal-back");
    assert_eq!(rt.state.distance_input, "4100");
    press(&mut rt, "equal-gaps");
    press(&mut rt, "lock-equal-gaps");
    let project = &rt.state.editor.plan.project;
    assert!(project.valid());
    let file = std::env::temp_dir().join(format!("cc-gap-row-{}.json", std::process::id()));
    project.save(&file).unwrap();
    let reopened = workspace(file.to_str().unwrap());
    std::fs::remove_file(file).unwrap();
    let l = &reopened.state.editor.plan.project.levels[0];
    assert_eq!(positions(&l.walls), [-8000, -4000, 0, 4000, 8000]);
    assert!(
        l.dimensions
            .iter()
            .all(|d| d.locked_squared == Some(16000000))
    );
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project, original);
}

#[test]
fn equal_gaps_checks_distant_conflicts_before_offering_preview() {
    let rt = workspace("examples/chain.json");
    let mut p = rt.state.editor.plan.project.clone();
    let mut chain = crate::dimensions::Chain::default();
    for w in &p.levels[0].walls {
        chain.push(SnapTarget::new(w.b));
    }
    for d in chain.segments(&p.levels[0].walls, None, None) {
        p.add_dimension(0, d);
    }
    let first = p.levels[0].dimensions[0];
    assert_eq!(p.equal_gaps(0, first).unwrap().ids.len(), 4);
    p.levels[0].dimensions[3].locked_squared = Some(25000000);
    assert!(p.equal_gaps(0, first).is_none());
    p.levels[0].dimensions[3].locked_squared = None;
    p.levels[0].walls[4] = p.levels[0].walls[4].relocated([8202, -3000]).unwrap();
    assert!(p.equal_gaps(0, first).is_none());
    p.levels[0].walls[4] = p.levels[0].walls[4].relocated([8000, -3000]).unwrap();
    p.append_wall(0, Wall::between([4000, -2500], [4000, 2500]).unwrap());
    assert!(p.equal_gaps(0, first).is_none());
}

#[test]
fn equality_create_from_inner_span_reanchor_resize_release_and_undo() {
    let mut rt = workspace("examples/chain.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-chain");
    let (x, y) = rt.find("drawing").unwrap();
    for dx in [-256., -160., 0., 96., 256.] {
        tap(&mut rt, x + dx, y - 96.);
    }
    key(&mut rt, Key::Enter);
    tap(&mut rt, x, y - 144.);
    key(&mut rt, Key::Escape);
    pick(&mut rt, "annotation-picker", 1);
    press(&mut rt, "set-spacing");
    press(&mut rt, "equal-gaps");
    press(&mut rt, "keep-equal");
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(l.equalities[0].spans, [6, 7, 8, 9]);
    assert!(rt.find("dimension-lock").is_none());
    assert!(
        rt.state
            .dimension_badges(&rt.state.lock_badges())
            .is_empty()
    );
    press(&mut rt, "set-spacing");
    assert!(rt.find("spacing-side").is_none());
    pick(&mut rt, "eq-anchor", 2);
    for c in "5000".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    let xs = |w: &[Wall]| w.iter().map(|w| w.a[0]).collect::<Vec<_>>();
    assert_eq!(
        xs(&rt.state.typed_walls().unwrap()),
        [-10000, -5000, 0, 5000, 10000]
    );
    assert_eq!(xs(rt.state.editor.walls()), [-8000, -4000, 0, 4000, 8000]);
    press(&mut rt, "apply-spacing");
    assert_eq!(xs(rt.state.editor.walls()), [-10000, -5000, 0, 5000, 10000]);
    let project = rt.state.editor.plan.project.clone();
    assert!(project.valid());
    let file = std::env::temp_dir().join(format!("cc-eq-{}.json", std::process::id()));
    project.save(&file).unwrap();
    let reopened = workspace(file.to_str().unwrap());
    std::fs::remove_file(file).unwrap();
    assert_eq!(reopened.state.editor.plan.project, project);
    press(&mut rt, "release-eq");
    assert!(rt.state.editor.plan.project.levels[0].equalities.is_empty());
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project, project);
    rt.state.editor.history(false);
    assert_eq!(xs(rt.state.editor.walls()), [-8000, -4000, 0, 4000, 8000]);
}

#[test]
fn equality_driven_move_rejects_fractional_step_and_remaps_copied_level() {
    let mut rt = workspace("examples/equality.json");
    let e = &mut rt.state.editor;
    let move_end = |x| {
        move |p: &mut crate::model::Plan| {
            let w = &mut p.project.levels[0].walls[4];
            *w = w.relocated([x, -3000]).unwrap();
        }
    };
    let original = e.plan.project.clone();
    e.edit(move_end(9101));
    assert!(e.dimension_error.is_some());
    assert_eq!(e.plan.project, original);
    e.edit(move_end(10000));
    assert_eq!(e.walls()[0].a, [-10000, -3000]);
    assert_eq!(e.walls()[2].a, [0, -3000]);
    e.edit(|p| p.add_level(true));
    assert!(e.plan.project.valid());
    let levels = &e.plan.project.levels;
    assert_ne!(levels[0].equalities[0].spans, levels[1].equalities[0].spans);
    e.edit(|p| p.project.levels[1].delete_wall(1));
    assert!(e.plan.project.levels[1].equalities.is_empty());
    assert_eq!(e.plan.project.levels[0].equalities.len(), 1);
    e.history(false);
    assert!(e.plan.project.valid());
    assert_eq!(e.plan.project.levels[1].equalities.len(), 1);
}

#[test]
fn equality_rejects_incomplete_repeated_locked_and_distorted_rows() {
    let rt = workspace("examples/equality.json");
    let p = &rt.state.editor.plan.project;
    for spans in [
        vec![],
        vec![6],
        vec![6, 9],
        vec![6, 7, 7],
        vec![6, 7, 8, 111],
    ] {
        let mut copy = p.clone();
        copy.levels[0].equalities[0].spans = spans;
        assert!(!copy.valid());
    }
    let mut copy = p.clone();
    copy.levels[0].dimensions[2].locked_squared = Some(1600);
    assert!(!copy.valid());
    let mut copy = p.clone();
    copy.levels[0].equalities[0].anchor = 5;
    assert!(!copy.valid());
    let mut copy = p.clone();
    copy.levels[0].walls[0].b[0] += 1;
    assert!(!copy.valid());
}

#[test]
fn equality_grid_drives_row_and_conflicting_lock_rolls_back() {
    use crate::locks::{Feature, Lock};
    let mut rt = workspace("examples/equality.json");
    let p = &mut rt.state.editor.plan.project;
    let g = p.next_grid(false).at([8000, 0]);
    assert!(p.place_grid(g));
    p.locks.push(Lock {
        grid: g,
        target: 5,
        feature: Feature::Axis,
    });
    let d = p.levels[0].dimensions[0];
    assert!(p.spacing_preview(0, d, 1, 5000).is_err());
    let next = g.at([10000, 0]);
    assert!(p.place_grid(next));
    assert_eq!(p.levels[0].walls[0].a, [-10000, -3000]);
    let left = p.next_grid(false).at([-10000, 0]);
    assert!(p.place_grid(left));
    p.locks.push(Lock {
        grid: left,
        target: 1,
        feature: Feature::Axis,
    });
    assert!(p.valid());
    let original = p.clone();
    assert!(!p.place_grid(next.at([12000, 0])));
    assert_eq!(*p, original);
    rt.state.edit_dimension(d.id, "Remove");
    assert!(rt.state.editor.plan.project.levels[0].equalities.is_empty());
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project, original);
}

#[test]
fn export_equality_labels_match_plan_and_keep_numeric_schedule() {
    let mut rt = workspace("examples/equality.json");
    let dir = std::env::temp_dir().join(format!("cc-labels-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    let schedule = crate::dimensions::schedule(&rt.state.editor.plan.project);
    press(&mut rt, "tab-Annotate");
    for (i, (name, label)) in [("both", "EQ 4.000 m"), ("eq", "EQ"), ("value", "4.000 m")]
        .into_iter()
        .enumerate()
    {
        pick(&mut rt, "eq-display", i);
        let project = &rt.state.editor.plan.project;
        let l = &project.levels[0];
        assert!(
            l.dimensions
                .iter()
                .all(|d| l.dimension_label(d.id).text(d.length(&l.walls).unwrap()) == label)
        );
        assert_eq!(crate::dimensions::schedule(project), schedule);
        assert!(project.valid());
        let saved = dir.join("saved.json");
        std::fs::create_dir_all(&dir).unwrap();
        project.save(&saved).unwrap();
        assert_eq!(&crate::model::Project::load(&saved).unwrap(), project);
        let path = rt.state.export("plans.pdf").unwrap();
        let doc = std::fs::read_to_string(&path).unwrap();
        assert_eq!(doc.matches(&format!("({label})")).count(), 4);
        if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
            std::fs::copy(
                path,
                std::path::Path::new(&target).join(format!("equality-{name}.pdf")),
            )
            .unwrap();
        }
    }
    rt.state.editor.history(false);
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(l.dimension_label(6).text(4.), "EQ");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_equality_witnesses_follow_shared_endpoints_and_survive_reopen() {
    use crate::dimensions::Witness::{Hidden, Line, Tick};
    let mut rt = workspace("examples/equality.json");
    let dir = std::env::temp_dir().join(format!("cc-witness-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    rt.state.downloads = Some(dir.clone());
    let d = &mut rt.state.editor.plan.project.levels[0].dimensions[1];
    d.anchors.reverse();
    d.offset = -d.offset;
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 1);
    for (i, style) in [Line, Tick, Hidden].into_iter().enumerate() {
        pick(&mut rt, "eq-witnesses", i);
        let project = &rt.state.editor.plan.project;
        let l = &project.levels[0];
        let marks = l
            .dimensions
            .iter()
            .map(|d| l.witnesses(*d))
            .collect::<Vec<_>>();
        assert_eq!(
            marks,
            [
                [Line, style],
                [style, Hidden],
                [Hidden, style],
                [Hidden, Line]
            ]
        );
        assert!(project.valid());
        let file = dir.join("row.json");
        project.save(&file).unwrap();
        assert_eq!(&crate::model::Project::load(&file).unwrap(), project);
        let path = rt.state.export("plans.pdf").unwrap();
        if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
            std::fs::copy(
                path,
                std::path::Path::new(&target).join(format!("witness-{i}.pdf")),
            )
            .unwrap();
        }
    }
    rt.state.editor.history(false);
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(l.equalities[0].witnesses, Tick);
    let mut separate = l.dimensions[1];
    separate.offset -= 5;
    assert_eq!(l.witnesses(separate), [Tick, Tick]);
    rt.state.edit_dimension(6, "Release EQ");
    let l = &rt.state.editor.plan.project.levels[0];
    assert!(l.dimensions.iter().all(|d| l.witnesses(*d) == [Line, Line]));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_formula_updates_from_geometry_and_reopens_as_one_clickable_label() {
    let mut rt = workspace("examples/equality.json");
    let dir = std::env::temp_dir().join(format!("cc-formula-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "eq-display", 3);
    press(&mut rt, "formula-mm");
    press(&mut rt, "apply-form");
    let labels = |l: &crate::model::Level| {
        l.dimensions
            .iter()
            .filter_map(|d| l.annotation(*d, &l.walls).map(|a| a.1))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(&rt.state.editor.plan.project.levels[0]),
        ["4 x 4000 = 16000 mm"]
    );
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 144.);
    assert!(rt.find("eq-anchor").is_some());
    for c in "5000".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    key(&mut rt, Key::Enter);
    let project = &rt.state.editor.plan.project;
    assert_eq!(labels(&project.levels[0]), ["4 x 5000 = 20000 mm"]);
    let path = rt.state.export("plans.pdf").unwrap();
    let doc = std::fs::read_to_string(&path).unwrap();
    assert_eq!(doc.matches("(4 x 5000 = 20000 mm)").count(), 1);
    assert!(!doc.contains("(EQ 5.000 m)"));
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::copy(path, std::path::Path::new(&target).join("formula.pdf")).unwrap();
    }
    let file = dir.join("row.json");
    project.save(&file).unwrap();
    let mut rt = workspace(file.to_str().unwrap());
    std::fs::remove_dir_all(dir).unwrap();
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "edit-formula");
    press(&mut rt, "first");
    key(&mut rt, Key::Command('a'));
    key(&mut rt, Key::Text("{unknown}".into()));
    press(&mut rt, "apply-form");
    assert!(rt.state.ui.form.is_some());
    assert_eq!(
        labels(&rt.state.editor.plan.project.levels[0]),
        ["4 x 5000 = 20000 mm"]
    );
    press(&mut rt, "first");
    key(&mut rt, Key::Command('a'));
    key(&mut rt, Key::Text("{n} bays @ {gap} m".into()));
    key(&mut rt, Key::Enter);
    assert_eq!(
        labels(&rt.state.editor.plan.project.levels[0]),
        ["4 bays @ 5.000 m"]
    );
    pick(&mut rt, "eq-display", 1);
    assert_eq!(labels(&rt.state.editor.plan.project.levels[0]), ["EQ"; 4]);
    rt.state.editor.history(false);
    assert_eq!(
        labels(&rt.state.editor.plan.project.levels[0]),
        ["4 bays @ 5.000 m"]
    );
}

#[test]
fn formula_aligns_reversed_spans_and_flips_as_one_row() {
    let mut rt = workspace("examples/equality.json");
    let l = &mut rt.state.editor.plan.project.levels[0];
    l.dimensions[0].anchors.reverse();
    l.dimensions[0].offset = 3;
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 2);
    pick(&mut rt, "eq-display", 3);
    press(&mut rt, "apply-form");
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(l.dimensions[0].offset, -1500);
    let (ends, label) = l.annotation(l.dimensions[0], &l.walls).unwrap();
    assert_eq!(ends, [[8000, 3000], [-8000, 3000]]);
    assert_eq!(label, "4 x 4.000 = 16.000 m");
    press(&mut rt, "dimension-Flip");
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(
        l.dimensions.iter().map(|d| d.offset).collect::<Vec<_>>(),
        [1500, -1500, -1500, -1500]
    );
    press(&mut rt, "dimension-Move");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 160.);
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(
        l.dimensions.iter().map(|d| d.offset).collect::<Vec<_>>(),
        [-2000, 2000, 2000, 2000]
    );
}

#[test]
fn drawing_step_changes_without_disabling_ortho_or_endpoint_snaps() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "cmd-w");
    assert_eq!(rt.state.step_mm, 100);
    rt.state.camera.scale = 100.;
    pick(&mut rt, "snap-step", 0);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x + 403.5, y + 3.);
    assert_eq!(rt.state.editor.walls()[0].b, [4035, 0]);
    pick(&mut rt, "snap-step", 3);
    tap(&mut rt, x + 404., y - 103.);
    assert_eq!(rt.state.editor.walls()[1].b, [4035, 1025]);
    assert!(rt.state.ortho && rt.state.snaps);
    assert_eq!(rt.state.step_mm, 25);
}

#[test]
fn midpoint_snap_places_wall_and_respects_global_snaps_and_ortho() {
    let mut rt = workspace("examples/empty-test.json");
    rt.state.editor.edit(|p| {
        p.project
            .append_wall(0, Wall::between([-2000, 0], [2070, 0]).unwrap())
    });
    press(&mut rt, "cmd-w");
    let (x, y) = rt.find("drawing").unwrap();
    let cursor = rt.state.bounds.get().center() + point(5., 2.);
    let target = rt.state.snap_target(cursor);
    assert!(target.midpoint.is_some());
    assert_eq!(target.point, [35, 0]);
    press(&mut rt, "snaps");
    assert_eq!(rt.state.snap(cursor), [200, -100]);
    press(&mut rt, "snaps");
    tap(&mut rt, x + 5., y + 2.);
    tap(&mut rt, x + 4., y - 96.);
    let wall = &rt.state.editor.walls()[1];
    assert_eq!((wall.a, wall.b), ([35, 0], [35, 3000]));
    assert!(rt.state.snap_target(cursor).midpoint.is_none());
}

#[test]
fn measure_picks_diagonal_midpoints_but_never_rounds_a_half_millimetre() {
    let mut rt = workspace("examples/empty-test.json");
    rt.state.editor.edit(|p| {
        p.project
            .append_wall(0, Wall::between([-2000, -1000], [2000, 1000]).unwrap());
        p.project
            .append_wall(0, Wall::between([1000, 0], [5001, 0]).unwrap());
    });
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-d");
    let (x, y) = rt.find("drawing").unwrap();
    let center = rt.state.bounds.get().center();
    assert!(
        rt.state
            .snap_target(center + point(96., 0.))
            .midpoint
            .is_none()
    );
    assert!(
        rt.state
            .snap_target(center + point(5., 0.))
            .midpoint
            .is_some()
    );
    tap(&mut rt, x + 5., y);
    assert_eq!(rt.state.start.map(|s| s.point), Some([0, 0]));
    tap(&mut rt, x, y - 96.);
    assert!(
        rt.state
            .snap_target(center + point(5., 0.))
            .midpoint
            .is_none()
    );
}

#[test]
fn wall_chain_and_restart_preserve_completed_segments_and_history() {
    let mut rt = workspace("examples/empty-test.json");
    assert!(rt.find("wall-chain").is_none());
    press(&mut rt, "cmd-w");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x + 128., y);
    assert_eq!(rt.state.start.map(|s| s.point), Some([4000, 0]));
    press(&mut rt, "wall-restart");
    assert_eq!(rt.state.start.map(|s| s.point), None);
    assert_eq!(rt.state.editor.walls().len(), 1);
    tap(&mut rt, x, y - 96.);
    press(&mut rt, "wall-chain");
    assert_eq!(rt.state.start.map(|s| s.point), Some([0, 3000]));
    tap(&mut rt, x + 128., y - 96.);
    assert_eq!(rt.state.start.map(|s| s.point), None);
    assert!(rt.state.tool == Tool::Wall);
    tap(&mut rt, x, y + 96.);
    assert_eq!(rt.state.editor.walls().len(), 2);
    assert_eq!(rt.state.editor.walls()[1].a, [0, 3000]);
    key(&mut rt, Key::Escape);
    assert!(rt.state.tool == Tool::Wall && rt.state.start.is_none());
    key(&mut rt, Key::Escape);
    assert!(rt.find("wall-chain").is_none());
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.walls().len(), 1);
    press(&mut rt, "cmd-w");
    assert!(!rt.state.chain_walls);
}

#[test]
fn midpoint_measure_tracks_both_hosts_and_detaches_in_one_edit() {
    let mut rt = workspace("examples/empty-test.json");
    rt.state.editor.edit(|p| {
        for x in [-2000, 2000] {
            p.project
                .append_wall(0, Wall::between([x, -3000], [x, 3000]).unwrap());
        }
    });
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-d");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 65., y + 3.);
    tap(&mut rt, x + 66., y - 1.);
    tap(&mut rt, x, y - 32.);
    key(&mut rt, Key::Escape);
    let d = rt.state.editor.plan.project.levels[0].dimensions[0];
    assert_eq!(d.anchors.map(|a| a.host()), [Some(1), Some(2)]);
    assert!(!d.half_wall());
    rt.state
        .editor
        .edit(|p| p.project.levels[0].walls[0].b[1] = 4000);
    assert_eq!(
        d.points(rt.state.editor.walls()),
        Some([[-2000, 500], [2000, 0]])
    );
    press(&mut rt, "detach-midpoint");
    let fixed = rt.state.editor.plan.project.levels[0].dimensions[0];
    assert!(!fixed.has_midpoint());
    assert_eq!(fixed.points(&[]), Some([[-2000, 500], [2000, 0]]));
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project.levels[0].dimensions[0], d);
}

#[test]
fn export_half_wall_value_edits_total_length_from_start() {
    let mut rt = workspace("examples/midpoints.json");
    press(&mut rt, "tab-Annotate");
    pick(&mut rt, "annotation-picker", 1);
    press(&mut rt, "set-spacing");
    assert!(rt.find("spacing-side").is_none());
    for c in "3179".chars() {
        key(&mut rt, Key::Text(c.to_string()));
    }
    key(&mut rt, Key::Enter);
    let l = &rt.state.editor.plan.project.levels[0];
    assert_eq!(l.walls[0].a, [-2000, -3000]);
    assert_eq!(l.walls[0].b, [-2000, 3358]);
    assert_eq!(l.dimensions[1].length(&l.walls), Some(3.179));
    assert_eq!(l.dimensions[0].points(&l.walls).unwrap()[0], [-2000, 179]);

    let dir = std::env::temp_dir().join(format!("cc-midpoints-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    let path = rt.state.export("plans.pdf").unwrap();
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("(3.179 m)")
    );
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::copy(path, std::path::Path::new(&target).join("midpoints.pdf")).unwrap();
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn midpoint_chain_sorts_infill_with_its_host_and_drives_eq() {
    let mut rt = workspace("examples/chain.json");
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-chain");
    let (x, y) = rt.find("drawing").unwrap();
    for dx in [-256., 256., 96., 0., -160.] {
        tap(&mut rt, x + dx + 2., y + 3.);
    }
    key(&mut rt, Key::Backspace);
    tap(&mut rt, x - 160., y);
    press(&mut rt, "place-chain");
    tap(&mut rt, x, y - 48.);
    key(&mut rt, Key::Escape);
    let floor = &rt.state.editor.plan.project.levels[0];
    assert_eq!(floor.dimensions.len(), 4);
    for (i, d) in floor.dimensions.iter().enumerate() {
        let id = i as u64 + 1;
        assert_eq!(
            d.anchors,
            [id, id + 1].map(|wall| crate::dimensions::Anchor::Midpoint { wall })
        );
        assert_eq!(d.offset, 1500);
    }
    pick(&mut rt, "annotation-picker", 1);
    press(&mut rt, "set-spacing");
    press(&mut rt, "equal-gaps");
    press(&mut rt, "keep-equal");
    let floor = &rt.state.editor.plan.project.levels[0];
    assert_eq!(floor.equalities.len(), 1);
    assert!(
        floor
            .dimensions
            .iter()
            .all(|d| d.length(&floor.walls) == Some(4.))
    );
    assert!(rt.find("detach-midpoint").is_none());
    rt.state.editor.edit(|p| {
        let w = &mut p.project.levels[0].walls[4];
        *w = w.relocated([10000, -3000]).unwrap();
    });
    let floor = &rt.state.editor.plan.project.levels[0];
    assert!(
        floor
            .dimensions
            .iter()
            .all(|d| d.length(&floor.walls) == Some(4.5))
    );
    assert!(rt.state.editor.plan.project.valid());
}

#[test]
fn close_spans_keep_neighbouring_values_clickable_beside_active_lock() {
    let mut rt = workspace("examples/spacing.json");
    rt.state.camera.scale = 18.;
    rt.state
        .editor
        .edit(|p| p.project.levels[0].dimensions[1].locked_squared = None);
    press(&mut rt, "tab-Annotate");
    let (x, y) = rt.find("drawing").unwrap();
    let center = rt.state.bounds.get().center();
    let other = center + point(36., -72.);
    let d = rt.state.dimension_at(other).unwrap();
    let badges = rt.state.dimension_badges(&rt.state.lock_badges());
    assert_eq!(badges.len(), 1);
    let hit = other - point(21., 0.);
    assert_eq!(rt.state.dimension_at(hit).unwrap().id, d.id);
    assert!(!badges[0].1.contains(&hit));
    tap(&mut rt, x + 15., y - 72.);
    assert!(matches!(rt.state.tool,Tool::Spacing{dim,..} if dim.id==d.id));
    assert!(
        rt.state.editor.plan.project.levels[0]
            .dimensions
            .iter()
            .all(|d| d.locked_squared.is_none())
    );
}

fn wall_dimension_workspace() -> Runtime<Viewport> {
    let mut rt = workspace("examples/openings.json");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 116., y - 170.);
    assert_eq!(rt.state.editor.plan.selected, Some(0));
    press(&mut rt, "tab-Annotate");
    press(&mut rt, "cmd-dimension-wall");
    rt
}

#[test]
fn export_opening_edges_follow_geometry_and_reopen_as_one_undoable_placement() {
    let mut rt = wall_dimension_workspace();
    let before = rt.state.editor.plan.project.clone();
    pick(&mut rt, "wall-references", 2);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 240.);
    let lengths = |p: &Project| {
        let l = &p.levels[0];
        l.dimensions
            .iter()
            .map(|d| (d.length(&l.walls).unwrap() * 1000.).round() as i32)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lengths(&rt.state.editor.plan.project),
        [1450, 900, 2600, 1300, 2200, 900, 1650]
    );
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project, before);
    rt.state.editor.history(true);
    rt.state
        .editor
        .edit(|p| p.project.levels[0].walls[0].adjust(2, crate::model::Property::Width, 100));
    let project = &rt.state.editor.plan.project;
    assert_eq!(lengths(project), [1450, 900, 2550, 1400, 2150, 900, 1650]);
    assert!(crate::dimensions::schedule(project).contains("Opening 2 Start,Opening 2 End"));
    let dir = std::env::temp_dir().join(format!("cc-jambs-{}", std::process::id()));
    rt.state.downloads = Some(dir.clone());
    let pdf = rt.state.export("plans.pdf").unwrap();
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::copy(pdf, std::path::Path::new(&target).join("jambs.pdf")).unwrap();
    }
    let file = dir.join("jambs.json");
    let project = &rt.state.editor.plan.project;
    project.save(&file).unwrap();
    assert_eq!(&Project::load(&file).unwrap(), project);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn opening_centres_cancel_and_removal_only_drop_dependent_spans() {
    let mut rt = wall_dimension_workspace();
    pick(&mut rt, "wall-references", 1);
    press(&mut rt, "tool-done");
    assert!(rt.state.editor.plan.project.levels[0].dimensions.is_empty());
    let mut rt = wall_dimension_workspace();
    pick(&mut rt, "wall-references", 1);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y - 214.);
    key(&mut rt, Key::Escape);
    let before = rt.state.editor.plan.project.clone();
    let floor = &before.levels[0];
    assert_eq!(floor.dimensions.len(), 4);
    assert_eq!(floor.dimensions[1].length(&floor.walls), Some(3.7));
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 116., y - 170.);
    pick(&mut rt, "opening-picker", 0);
    let (x, y) = rt.find("opening-picker").unwrap();
    rt.wheel(x, y, -300.);
    rt.frame(0.3);
    press(&mut rt, "remove-opening");
    let project = &rt.state.editor.plan.project;
    assert_eq!(project.levels[0].dimensions.len(), 2);
    assert!(project.valid());
    rt.state.editor.history(false);
    assert_eq!(rt.state.editor.plan.project, before);
}

#[test]
fn roof_from_wall_extents_can_be_edited_and_deleted_in_3d() {
    let mut rt = workspace("examples/openings.json");
    press(&mut rt, "cmd-roof");
    press(&mut rt, "roof-fit");
    let r = rt.state.selected_roof().unwrap();
    assert_eq!((r.min, r.max), ([-7000, -2600], [4200, 5400]));
    assert!(rt.find("properties").is_some());
    pick(&mut rt, "roof-form", 1);
    assert_eq!(
        rt.state.selected_roof().unwrap().form,
        crate::roofs::Form::GableX
    );
    press(&mut rt, "cmd-3");
    assert!(rt.state.projection().element_bounds(0, r.id).is_some());
    click_model(&mut rt, [-1.4, 0., 3.2 + 2.6 / 3_f32.sqrt()]);
    assert_eq!(rt.state.selected_id(), Some(r.id));
    rt.frame(0.02);
    let (x, y) = rt.find("properties").unwrap();
    rt.wheel(x, y, -300.);
    rt.frame(0.3);
    press(&mut rt, "roof-delete");
    assert!(rt.state.editor.plan.project.levels[0].roofs.is_empty());
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.levels[0].roofs[0].id, r.id);
    press(&mut rt, "cmd-y");
    assert!(rt.state.editor.plan.project.levels[0].roofs.is_empty());
}

#[test]
fn roof_sketch_with_reversed_corners_and_cancel() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "cmd-roof");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    key(&mut rt, Key::Escape);
    assert!(rt.state.editor.plan.project.levels[0].roofs.is_empty());
    press(&mut rt, "cmd-roof");
    tap(&mut rt, x + 128., y - 96.);
    tap(&mut rt, x - 128., y + 96.);
    let r = rt.state.selected_roof().unwrap();
    assert_eq!((r.min, r.max), ([-4000, -3000], [4000, 3000]));
}

#[test]
fn export_roof_section() {
    let rt = workspace("examples/roof.json");
    let p = &rt.state.editor.plan.project;
    let cut = p.sections[0].cut;
    assert!(
        crate::elevation::Elevation::section(p, cut)
            .roofs
            .iter()
            .any(|f| f.cut)
    );
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::write(
            std::path::Path::new(&target).join("roof-section.pdf"),
            crate::sheets::section(p, cut),
        )
        .unwrap();
    }
}

#[test]
fn roof_copy_gets_a_new_id_and_rejects_invalid_edits() {
    let mut rt = workspace("examples/roof.json");
    let p = &mut rt.state.editor.plan;
    p.add_level(true);
    let mut original = p.project.levels[0].roofs[0];
    let copy = p.project.levels[1].roofs[0];
    assert_ne!(original.id, copy.id);
    original.id = copy.id;
    assert_eq!(original, copy);
    assert!(p.project.valid());
    p.project.levels[1].roofs[0].thickness = 0;
    assert!(!p.project.valid());
}

#[test]
fn roof_attachment_actions_and_history() {
    let mut rt = workspace("examples/roof.json");
    press(&mut rt, "cmd-3");
    click_model(&mut rt, [-1.4, 0., 3.2 + 2.6 / 3_f32.sqrt()]);
    press(&mut rt, "roof-attach");
    assert!(
        rt.state
            .editor
            .walls()
            .iter()
            .all(|w| w.top_roof == Some(9))
    );
    pick(&mut rt, "roof-form", 1);
    rt.state.change_roof(|r| r.pitch = 45);
    let l = &rt.state.editor.plan.project.levels[0];
    let w = &l.walls[1];
    assert!((l.wall_volumes(w).0 - 7.8 * 0.2 * 5.05).abs() < 1e-5);
    rt.state.change_roof(|r| r.base = 1500);
    assert_eq!(rt.state.selected_roof().unwrap().base, 3000);
    press(&mut rt, "roof-detach");
    assert!(rt.state.editor.walls().iter().all(|w| w.top_roof.is_none()));
    press(&mut rt, "cmd-z");
    assert!(
        rt.state
            .editor
            .walls()
            .iter()
            .all(|w| w.top_roof == Some(9))
    );
}

#[test]
fn individual_wall_attachment_restores_original_height() {
    let mut rt = workspace("examples/roof.json");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x + 32. * 4.1, y);
    pick(&mut rt, "wall-top-roof", 1);
    assert_eq!(rt.state.editor.walls()[1].top_roof, Some(9));
    assert!(rt.find("wall-height").is_none());
    pick(&mut rt, "wall-top-roof", 0);
    assert!(rt.find("wall-height").is_some());
    assert_eq!(rt.state.editor.walls()[1].height, 3000);
}

#[test]
fn attached_roofs_remap_and_restore_after_deletion() {
    let mut rt = workspace("examples/gable.json");
    let e = &mut rt.state.editor;
    e.edit(|p| p.add_level(true));
    let l = &e.plan.project.levels[1];
    assert_ne!(l.roofs[0].id, 9);
    assert!(l.walls.iter().all(|w| w.top_roof == Some(l.roofs[0].id)));
    e.edit(|p| p.project.levels[0].roofs.clear());
    assert!(e.plan.project.valid());
    assert!(
        e.plan.project.levels[0]
            .walls
            .iter()
            .all(|w| w.top_roof.is_none())
    );
    e.history(false);
    assert_eq!(e.plan.project.levels[0].walls[0].top_roof, Some(9));
}

#[test]
fn export_attached_gable_elevation() {
    let rt = workspace("examples/gable.json");
    let p = &rt.state.editor.plan.project;
    let l = &p.levels[0];
    if let Some(target) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::write(
            std::path::Path::new(&target).join("gable.pdf"),
            crate::sheets::elevations(p),
        )
        .unwrap();
    }
    let (gross, net) = l.wall_volumes(&l.walls[0]);
    assert!((gross - 11. * 0.2 * (3. + 0.1 / 3_f64.sqrt())).abs() < 1e-5);
    assert!((gross - net - (1.3 * 1.3 + 2. * 0.9 * 2.1) * 0.2).abs() < 1e-5);
    let view = crate::elevation::Elevation::new(p, crate::elevation::Direction::East);
    assert!(
        view.roofs
            .iter()
            .any(|f| f.points.iter().any(|pt| (pt[1] - 5.3094).abs() < 0.001)
                && f.points.iter().any(|pt| pt[1] < 3.1 && pt[1] >= 3.))
    );
}

#[test]
fn straight_stair_adds_destination_places_reverses_and_undoes() {
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "cmd-stair");
    press(&mut rt, "stair-add-level");
    assert_eq!(rt.state.editor.plan.level, 0);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x + 160., y + 8.);
    let (s, gap) = rt.state.selected_stair().unwrap();
    assert_eq!(s.direction, [5000, 0]);
    assert_eq!(s.count(gap), 17);
    assert_eq!(s.length(gap), 4480.);
    assert!(rt.find("properties").is_some());
    press(&mut rt, "stair-reverse");
    assert_eq!(rt.state.selected_stair().unwrap().0.start, [4480, 0]);
    press(&mut rt, "stair-delete");
    assert!(rt.state.editor.plan.project.levels[0].stairs.is_empty());
    press(&mut rt, "cmd-z");
    assert!(!rt.state.editor.plan.project.can_remove(1));
    press(&mut rt, "cmd-y");
    assert!(rt.state.editor.plan.project.can_remove(1));
}

#[test]
fn stair_pick_and_cut_follow_levels_without_changing_room_area() {
    let mut rt = workspace("examples/stairs.json");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 64., y - 96.);
    assert_eq!(rt.state.selected_id(), Some(21));
    let area = |rt: &Runtime<Viewport>| rt.state.editor.plan.project.slab_area(1);
    assert!((area(&rt) - (85.8 - 4.48 * 1.1)).abs() < 1e-7);
    press(&mut rt, "stair-opening");
    assert!((area(&rt) - 85.8).abs() < 1e-7);
    press(&mut rt, "stair-opening");
    rt.state.editor.edit(|p| p.project.shift(1, 600));
    let (s, gap) = rt.state.selected_stair().unwrap();
    assert_eq!(s.count(gap), 20);
    assert!((area(&rt) - (85.8 - 5.32 * 1.1)).abs() < 1e-7);
    assert_eq!(
        crate::rooms::detect(&rt.state.editor.plan.project.levels[1].walls)[0].area,
        85.8
    );
    press(&mut rt, "cmd-3");
    pick(&mut rt, "orbit", 4);
    click_model(&mut rt, [-2., 3., 1.]);
    assert_eq!(rt.state.selected_id(), Some(21));
    assert!(rt.find("stair-opening").is_some());
}

#[test]
fn export_stair_section() {
    let rt = workspace("examples/stairs.json");
    let p = &rt.state.editor.plan.project;
    let cut = p.sections[0].cut;
    let section = crate::elevation::Elevation::section(p, cut);
    assert!(
        section
            .panels
            .iter()
            .any(|f| f.level == 0 && (f.top - 3. * 16. / 17.).abs() < 0.0001)
    );
    if let Some(dir) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("stair-section.pdf"),
            crate::sheets::section(p, cut),
        )
        .unwrap();
    }
}

#[test]
fn reposition_stair_preserves_id_and_releases_old_cut() {
    let mut rt = workspace("examples/stairs.json");
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x - 64., y - 96.);
    press(&mut rt, "stair-reposition");
    tap(&mut rt, x, y);
    key(&mut rt, Key::Escape);
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.editor.plan.project.slab_geometry(1).1, vec![21]);
    tap(&mut rt, x - 64., y - 96.);
    press(&mut rt, "stair-reposition");
    tap(&mut rt, x + 96., y);
    tap(&mut rt, x + 160., y);
    assert_eq!(rt.state.selected_id(), Some(21));
    assert!(rt.state.editor.plan.project.slab_geometry(1).1.is_empty());
    press(&mut rt, "cmd-z");
    assert_eq!(rt.state.editor.plan.project.slab_geometry(1).1, vec![21]);
}

#[test]
fn stair_railings_use_ribbon_defaults_and_selection_properties() {
    use crate::stairs::{Sides, Style};
    let mut rt = workspace("examples/empty-test.json");
    press(&mut rt, "cmd-stair");
    press(&mut rt, "stair-add-level");
    assert_eq!(rt.state.stair_draft.railing.sides, Sides::Both);
    pick(&mut rt, "stair-sides", 1);
    pick(&mut rt, "stair-style", 0);
    let (x, y) = rt.find("drawing").unwrap();
    tap(&mut rt, x, y);
    tap(&mut rt, x + 100., y);
    let rail = rt.state.selected_stair().unwrap().0.railing;
    assert_eq!(rail.sides, Sides::Left);
    assert_eq!(rail.style, Style::Posts);
    press(&mut rt, "stair-railings");
    pick(&mut rt, "stair-sides", 0);
    assert!(rt.find("rail-height").is_none());
    pick(&mut rt, "stair-sides", 2);
    pick(&mut rt, "stair-style", 1);
    assert!(rt.find("rail-height").is_some());
    press(&mut rt, "stair-flight");
    press(&mut rt, "stair-reverse");
    let (s, gap) = rt.state.selected_stair().unwrap();
    assert_eq!(s.railing.sides, Sides::Right);
    assert!(
        s.rail_panels(gap, Sides::Right)[0]
            .ring
            .iter()
            .all(|p| p[1] > 0.)
    );
    press(&mut rt, "cmd-z");
    press(&mut rt, "cmd-z");
    assert_eq!(
        rt.state.editor.plan.project.levels[0].stairs[0]
            .railing
            .style,
        Style::Posts
    );
}

#[test]
fn export_railing_section_clips_near_side_and_respects_exterior_walls() {
    use crate::elevation::{Direction, Elevation};
    let rt = workspace("examples/railings.json");
    let p = &rt.state.editor.plan.project;
    let cut = p.sections[0].cut;
    let view = Elevation::section(p, cut);
    assert!(!view.rails.is_empty());
    let peak = view
        .rails
        .iter()
        .flatten()
        .map(|p| p[1])
        .fold(0_f32, f32::max);
    assert!((peak - 3.95).abs() < 0.001);
    assert!(
        Elevation::new(p, Direction::South)
            .rails
            .iter()
            .flatten()
            .all(|pt| pt[1] >= 3.699)
    );
    if let Some(dir) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
        std::fs::write(
            std::path::Path::new(&dir).join("rail-section.pdf"),
            crate::sheets::section(p, cut),
        )
        .unwrap();
    }
}

#[test]
fn picking_a_top_rail_opens_its_stair_and_updates_in_3d() {
    let mut rt = workspace("examples/railings.json");
    press(&mut rt, "cmd-3");
    press(&mut rt, "isolate-level");
    let top = [-2.16, 2.51, 9. * 3. / 17. + 0.95];
    click_model(&mut rt, top);
    assert_eq!(rt.state.selected_id(), Some(21));
    press(&mut rt, "stair-railings");
    let before = rt.state.projection();
    pick(&mut rt, "stair-sides", 0);
    assert_eq!(
        rt.state.selected_stair().unwrap().0.railing.sides,
        crate::stairs::Sides::None
    );
    let after = rt.state.projection();
    let at = rt.state.orientation.screen(top);
    assert!(before.hits(at, 0.).contains(&(0, 21)));
    assert!(!after.hits(at, 0.).contains(&(0, 21)));
    press(&mut rt, "cmd-z");
    assert!(rt.state.projection().hits(at, 0.).contains(&(0, 21)));
}

#[test]
fn dxf_import_traces_saves_and_reexports_without_touching_source() {
    let dir = std::env::temp_dir().join(format!("civilcad-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("source.DXF");
    let source = Project::load(std::path::Path::new("examples/precision.json")).unwrap();
    let bytes = crate::sheets::plan_dxf(&source, 0).unwrap();
    std::fs::write(&path, &bytes).unwrap();
    std::fs::write(dir.join("source.import.json"), "reserved").unwrap();
    let mut rt = workspace(path.to_str().unwrap());
    let v = &mut rt.state;
    assert_eq!(v.path, dir.join("source.import (1).json"));
    assert!(!v.request_close());
    v.closing = false;
    assert!(v.editor.walls().is_empty());
    let at = v.camera.origin(v.bounds.get()) + point(-1.987, 1.583) * v.camera.scale;
    assert_eq!(v.snap(at), [-1987, -1583]);
    let model = v.editor.plan.project.clone();
    let pdf = String::from_utf8(crate::sheets::pdf(&model)).unwrap();
    assert!(pdf.contains("4.035 m") && !pdf.contains("Empty level"));
    v.command("s");
    assert_eq!(Project::load(&v.path).unwrap(), model);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    let exported = dir.join("copy.dxf");
    std::fs::write(&exported, crate::sheets::plan_dxf(&model, 0).unwrap()).unwrap();
    let copy = crate::dxf_import::Reference::load(&exported).unwrap().0;
    assert_eq!(Some(&copy), model.levels[0].reference.as_deref());
    v.import_dxf(&dir.join("source.import.json"));
    assert!(v.message.contains("failed"));
    assert_eq!(v.editor.plan.project, model);
    press(&mut rt, "tab-Draw");
    press(&mut rt, "cmd-remove-dxf");
    assert!(rt.state.editor.plan.project.levels[0].reference.is_none());
    assert!(rt.find("cmd-import-dxf").is_some());
    rt.state.command("z");
    assert_eq!(rt.state.editor.plan.project, model);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn export_title_block_edits_are_atomic_and_undoable() {
    let mut rt = workspace("examples/views.json");
    press(&mut rt, "tab-Export");
    press(&mut rt, "title-block");
    press(&mut rt, "metadata-1");
    key(&mut rt, Key::Text("Westmere".into()));
    press(&mut rt, "add-revision");
    press(&mut rt, "apply-form");
    assert!(rt.state.message.contains("unique code"));
    assert!(rt.state.editor.plan.project.metadata.is_empty());
    press(&mut rt, "rev-0-0");
    key(&mut rt, Key::Text("P01".into()));
    press(&mut rt, "apply-form");
    let m = &rt.state.editor.plan.project.metadata;
    assert_eq!(m.client, "Westmere");
    assert_eq!(m.revisions[0].code, "P01");
    press(&mut rt, "title-block");
    press(&mut rt, "remove-rev-0");
    key(&mut rt, Key::Escape);
    assert_eq!(rt.state.editor.plan.project.metadata.revisions.len(), 1);
    press(&mut rt, "cmd-z");
    assert!(rt.state.editor.plan.project.metadata.is_empty());
}
