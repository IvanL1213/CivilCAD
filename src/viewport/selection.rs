//! 3D sets use persistent model IDs. A single remaining item goes back to
//! the normal instance inspector, so single-item commands never edit a subset.
use super::*;
use std::collections::BTreeSet;
pub(super) type Ids = BTreeSet<u64>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Replace,
    Add,
    Remove,
}
impl Mode {
    pub fn from_mods(m: rune::Mods) -> Self {
        if m.shift {
            Self::Remove
        } else if m.ctrl || m.cmd || m.logo {
            Self::Add
        } else {
            Self::Replace
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Category {
    Wall,
    Column,
    Beam,
    Footing,
    Stair,
    Roof,
    Slab,
}
use Category::*;
impl Category {
    pub const ALL: [Self; 7] = [Wall, Column, Beam, Footing, Slab, Roof, Stair];
    pub fn name(self) -> &'static str {
        match self {
            Wall => "Walls",
            Column => "Columns",
            Beam => "Beams",
            Footing => "Footings",
            Slab => "Slabs",
            Roof => "Roofs",
            Stair => "Stairs",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Field {
    Width,
    Depth,
    Height,
    Thickness,
}
use Field::*;
impl Field {
    pub const ALL: [Self; 4] = [Width, Depth, Height, Thickness];
    pub fn step(self) -> i32 {
        match self {
            Height => 100,
            Thickness => 25,
            _ => 50,
        }
    }
}
// Values are instance parameters in mm. Shared types and level constraints
// remain controlled by their existing editors.
pub(super) struct Item {
    pub id: u64,
    pub level: usize,
    index: usize,
    pub kind: Category,
    pub values: [Option<u16>; 4],
}
pub(super) fn items(project: &Project, ids: &Ids) -> Vec<Item> {
    let mut result = vec![];
    for (level, l) in project.levels.iter().enumerate() {
        let mut push = |index, id, kind, values| {
            if ids.contains(&id) {
                result.push(Item {
                    id,
                    index,
                    level,
                    kind,
                    values,
                })
            }
        };
        for (index, w) in l.walls.iter().enumerate() {
            push(
                index,
                w.id,
                Wall,
                [
                    w.wall_type.is_none().then_some(w.width),
                    None,
                    (!w.to_next && w.top_roof.is_none()).then_some(w.height),
                    None,
                ],
            );
        }
        for (index, c) in l.columns.iter().enumerate() {
            push(
                index,
                c.id,
                Column,
                [
                    Some(c.width),
                    Some(c.depth),
                    (!c.to_next).then_some(c.height),
                    None,
                ],
            );
        }
        for (index, b) in l.beams.iter().enumerate() {
            push(
                index,
                b.id,
                Beam,
                [Some(b.width), Some(b.depth), None, None],
            );
        }
        for (index, f) in l.footings.iter().enumerate() {
            push(
                index,
                f.id,
                Footing,
                [Some(f.width), Some(f.depth), None, Some(f.thickness)],
            );
        }
        for (index, s) in l.stairs.iter().enumerate() {
            push(index, s.id, Stair, [Some(s.width), None, None, None]);
        }
        for (index, r) in l.roofs.iter().enumerate() {
            push(index, r.id, Roof, [None, None, None, Some(r.thickness)]);
        }
        if let Some(s) = &l.slab {
            push(0, s.id, Slab, [None, None, None, Some(s.thickness_mm)]);
        }
    }
    result
}
impl Viewport {
    pub(super) fn selected_ids(&self) -> Ids {
        if self.multi.is_empty() {
            self.selected_id().into_iter().collect()
        } else {
            self.multi.clone()
        }
    }
    pub(super) fn set_selection(&mut self, ids: Ids) {
        let visible = items(&self.editor.plan.project, &ids)
            .into_iter()
            .filter(|i| {
                self.visibility.includes(i.id)
                    && (!self.isolate_floor || self.editor.plan.level == i.level)
            })
            .collect::<Vec<_>>();
        if visible.is_empty() {
            self.clear_3d_selection();
            return;
        }
        self.category_scope = false;
        self.clear_instances();
        match visible.as_slice() {
            [item] => self.select_instance(item.level, item.id),
            _ => self.multi = visible.into_iter().map(|i| i.id).collect(),
        }
    }
    pub(super) fn combine_selection(&mut self, mode: Mode, affected: Ids) {
        let mut ids = self.selected_ids();
        match mode {
            Mode::Replace => ids = affected,
            Mode::Add => ids.extend(affected),
            Mode::Remove => ids.retain(|i| !affected.contains(i)),
        }
        if ids != self.selected_ids() {
            self.set_selection(ids);
        }
    }
    pub(super) fn filter_selection(&mut self, category: Category, keep: bool) {
        let ids = items(&self.editor.plan.project, &self.multi)
            .into_iter()
            .filter(|i| (i.kind == category) == keep)
            .map(|i| i.id)
            .collect();
        self.set_selection(ids);
    }
    pub(super) fn adjust_selection(&mut self, field: Field, delta: i32) {
        let mut project = self.editor.plan.project.clone();
        let selected = items(&project, &self.multi);
        if selected.len() != self.multi.len() || selected.is_empty() {
            return;
        }
        for i in selected {
            let Some(value) =
                i.values[field as usize].and_then(|n| u16::try_from(i32::from(n) + delta).ok())
            else {
                return;
            };
            let l = &mut project.levels[i.level];
            match i.kind {
                Wall => {
                    let w = &mut l.walls[i.index];
                    if field == Width {
                        w.width = value
                    } else {
                        w.height = value
                    }
                }
                Column => {
                    let c = &mut l.columns[i.index];
                    match field {
                        Width => c.width = value,
                        Depth => c.depth = value,
                        _ => c.height = value,
                    }
                }
                Beam => {
                    let b = &mut l.beams[i.index];
                    if field == Width {
                        b.width = value
                    } else {
                        b.depth = value
                    }
                }
                Footing => {
                    let f = &mut l.footings[i.index];
                    match field {
                        Width => f.width = value,
                        Depth => f.depth = value,
                        _ => f.thickness = value,
                    }
                }
                Stair => l.stairs[i.index].width = value,
                Roof => l.roofs[i.index].thickness = value,
                Slab => l.slab.as_mut().unwrap().thickness_mm = value,
            }
        }
        if !project.valid() {
            self.message = "No changes · check dimensions, overlaps and supports".into();
            return;
        }
        self.editor.edit(|p| p.project.levels = project.levels);
        self.message.clear();
    }
    pub(super) fn delete_selection(&mut self) {
        let ids = self.multi.clone();
        self.editor.edit(|p| {
            for l in &mut p.project.levels {
                for i in (0..l.walls.len()).rev() {
                    if ids.contains(&l.walls[i].id) {
                        l.delete_wall(i);
                    }
                }
                l.stairs.retain(|s| !ids.contains(&s.id));
                l.roofs.retain(|r| !ids.contains(&r.id));
                l.beams.retain(|b| !ids.contains(&b.id));
                l.footings.retain(|f| !ids.contains(&f.id));
                for i in (0..l.columns.len()).rev() {
                    if ids.contains(&l.columns[i].id) {
                        l.remove_column(i);
                    }
                }
                if l.slab.as_ref().is_some_and(|s| ids.contains(&s.id)) {
                    l.slab = None;
                }
            }
        });
        self.clear_3d_selection();
    }
}
