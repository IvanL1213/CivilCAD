//! Temporary 3D candidates do not change plan selection or undo history.
use super::*;
use crate::axon::{Projection, View};
use std::rc::Weak;

pub(super) struct CachedView {
    project: Project,
    view: View,
    visibility: visibility::Visibility,
    geometry: Rc<Projection>,
}

pub(super) struct Cycle {
    anchor: Point,
    geometry: Weak<Projection>,
    id: u64,
}

pub(super) struct Candidate {
    pub hit: (usize, u64),
    index: usize,
    count: usize,
}
impl Candidate {
    pub fn label(&self, project: &Project) -> String {
        let (level, id) = self.hit;
        let floor = &project.levels[level];
        let name = if floor.columns.iter().any(|c| c.id == id) {
            format!("Column C{id}")
        } else if floor.beams.iter().any(|b| b.id == id) {
            format!("Beam B{id}")
        } else if floor.footings.iter().any(|f| f.id == id) {
            format!("Footing F{id}")
        } else if floor.stairs.iter().any(|s| s.id == id) {
            format!("Stair ST{id}")
        } else if floor.roofs.iter().any(|r| r.id == id) {
            format!("Roof R{id}")
        } else if floor.slab.as_ref().is_some_and(|s| s.id == id) {
            format!("Slab {id}")
        } else {
            format!("Wall {id}")
        };
        format!("{name}  ·  {}", floor.title(level))
    }
    pub fn hint(&self, project: &Project, pan: bool) -> String {
        let name = self.label(project);
        if self.count > 1 {
            format!(
                "{name}   ·   {} of {}   ·   Tab / Shift+Tab to cycle   ·   Click to select",
                self.index + 1,
                self.count
            )
        } else {
            format!(
                "{name}   ·   Click to select   ·   Drag to {}",
                if pan { "pan" } else { "orbit" }
            )
        }
    }
}

impl Viewport {
    pub(super) fn projection(&self) -> Rc<Projection> {
        let project = &self.editor.plan.project;
        let view = self.axon_view();

        let mut cache = self.projection_cache.borrow_mut();
        if let Some(c) = cache.as_ref()
            && c.view == view
            && c.visibility == self.visibility
            && &c.project == project
        {
            return c.geometry.clone();
        }
        let geometry = Rc::new(Projection::new(project, view, |id| {
            self.visibility.includes(id)
        }));
        *cache = Some(CachedView {
            project: project.clone(),
            view,
            visibility: self.visibility.clone(),
            geometry: geometry.clone(),
        });
        geometry
    }

    pub(super) fn candidate_3d(
        &self,
        geometry: &Rc<Projection>,
        at: Point,
        step: isize,
    ) -> Option<Candidate> {
        let pos = (at - self.camera.origin(self.bounds.get())) / self.camera.scale;
        // Use the same logical-point tolerance as the click/drag threshold.
        let hits = geometry.hits(pos, PICK_RADIUS / self.camera.scale);
        let count = hits.len();
        if count == 0 {
            return None;
        }
        let current = self
            .cycle
            .as_ref()
            .filter(|c| {
                c.anchor.distance(at) <= PICK_RADIUS && c.geometry.ptr_eq(&Rc::downgrade(geometry))
            })
            .and_then(|c| hits.iter().position(|&(_, id)| id == c.id))
            .unwrap_or(0);
        let index = (current as isize + step).rem_euclid(count as isize) as usize;
        Some(Candidate {
            hit: hits[index],
            index,
            count,
        })
    }

    pub fn cycle_key(&mut self, e: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
        if self.tool != Tool::Preview
            || self.direction.is_some()
            || self.cut.is_some()
            || self.closing
            || self.ui.form_open()
            || self.drag.is_some()
            || e.mods.alt
        {
            return false;
        }
        if e.key == rune::Key::Left && e.mods.ctrl && !e.mods.shift && !self.previous.is_empty() {
            tx.instant();
            let previous = self
                .previous
                .intersection(&self.projection().all_ids())
                .copied()
                .collect::<selection::Ids>();
            if !previous.is_empty() {
                self.set_selection(previous);
            }
            return true;
        }
        if e.is_command('a') && !e.mods.shift {
            tx.instant();
            self.set_selection(self.projection().all_ids());
            return true;
        }
        if e.key != rune::Key::Tab || e.mods.cmd || e.mods.ctrl || e.mods.logo {
            return false;
        }
        let Some(at) = self.cursor.filter(|p| self.bounds.get().contains(p)) else {
            return false;
        };
        let geometry = self.projection();
        let Some(next) = self.candidate_3d(&geometry, at, if e.mods.shift { -1 } else { 1 }) else {
            return false;
        };
        if next.count < 2 {
            return false;
        }
        self.cycle = Some(Cycle {
            anchor: at,
            geometry: Rc::downgrade(&geometry),
            id: next.hit.1,
        });
        true
    }

    pub(super) fn move_pointer(&mut self, at: Point) {
        if self
            .cycle
            .as_ref()
            .is_some_and(|c| c.anchor.distance(at) > PICK_RADIUS)
        {
            self.cycle = None;
        }
        self.cursor = Some(at)
    }
}
