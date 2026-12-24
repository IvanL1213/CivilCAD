#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod axon;
mod beams;
mod columns;
mod compound;
mod dimensions;
mod drawing;
mod dxf_import;
mod elevation;
mod footings;
mod grids;
mod ifc;
mod locks;
mod materials;
mod metadata;
mod model;
mod review;
mod roofs;
mod rooms;
mod schedule;
mod sheets;
mod stairs;
mod usage;
mod viewport;
mod views;

use rune::{App, AppSpec, CloseResponse, QuitResponse};
fn main() {
    rune::tooling::set_app_id("com.github.ivanl1213.civilcad");
    let mut spec = AppSpec::new(
        "CivilCAD",
        (1240., 800.),
        viewport::Viewport::new,
        viewport::view,
    );
    spec.min_size = Some((820., 400.));
    spec.on_key = Some(viewport::keyboard);
    spec.setup = Some(|v, wake| v.usage.start(wake));
    spec.poll = Some(|v, _, _| {
        let expired = v.expire_notice(std::time::Instant::now());
        v.usage.poll() || expired
    });
    App::new(spec)
        .on_key_capture(viewport::Viewport::cycle_key)
        .on_focus(|v, focused, _| {
            if !focused {
                v.release_pointer()
            }
        })
        .on_close_request(|v, _| {
            if v.request_close() {
                CloseResponse::Close
            } else {
                CloseResponse::Defer
            }
        })
        .on_quit_request(|v, _| {
            if v.request_close() {
                QuitResponse::Quit
            } else {
                QuitResponse::Defer
            }
        })
        .run();
}
