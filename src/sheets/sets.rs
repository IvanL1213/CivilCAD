//! Persistent page references. Drawing numbers and labels follow the current model.
pub mod naming;
use super::{DIRECTIONS, Project};
use crate::elevation::Direction;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Page {
    Plan(usize),
    Elevation(Direction),
    Section(u64),
    View(u64),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetSet {
    pub id: u64,
    pub name: String,
    pub pages: Vec<Page>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_rule: Option<String>,
}

impl Page {
    pub fn catalog(p: &Project) -> Vec<Self> {
        (0..p.levels.len())
            .map(Self::Plan)
            .chain(DIRECTIONS.map(Self::Elevation))
            .chain(p.sections.iter().map(|s| Self::Section(s.id)))
            .chain(p.views.iter().map(|v| Self::View(v.id)))
            .collect()
    }
    pub fn number(self, p: &Project) -> usize {
        match self {
            Self::Plan(i) => 101 + i,
            Self::Elevation(d) => 201 + DIRECTIONS.iter().position(|&v| v == d).unwrap(),
            Self::Section(id) => 301 + p.sections.iter().position(|s| s.id == id).unwrap(),
            Self::View(id) => 701 + p.views.iter().position(|v| v.id == id).unwrap(),
        }
    }
    pub fn label(self, p: &Project) -> String {
        let number = self.number(p);
        let name = match self {
            Self::Plan(i) => format!("Plan · {}", p.levels[i].title(i)),
            Self::Elevation(d) => format!("{} elevation", d.name()),
            Self::Section(id) => format!("S{id} · {}", p.sections[number - 301].cut.label()),
            Self::View(_) => format!("3D · {}", p.views[number - 701].name),
        };
        format!("A-{number}   {name}")
    }
}

impl Project {
    pub fn check_set_name(&self, except: Option<u64>, name: &str) -> Result<(), &'static str> {
        if name.trim() != name
            || name.is_empty()
            || name.chars().count() > 40
            || name.chars().any(char::is_control)
        {
            return Err("Use 1 to 40 visible characters");
        }
        if self
            .sheet_sets
            .iter()
            .any(|s| Some(s.id) != except && s.name.to_lowercase() == name.to_lowercase())
        {
            return Err("A sheet set already has this name");
        }
        Ok(())
    }
    pub fn valid_sheet_sets(&self) -> bool {
        if self.sheet_sets.is_empty() {
            return true;
        }
        let catalog = Page::catalog(self).into_iter().collect::<HashSet<_>>();
        self.sheet_sets.iter().all(|s| {
            let mut seen = HashSet::new();
            self.check_set_name(Some(s.id), &s.name).is_ok()
                && s.file_rule
                    .as_deref()
                    .is_none_or(|r| naming::validate(r).is_ok())
                && s.pages
                    .iter()
                    .all(|page| catalog.contains(page) && seen.insert(page))
        })
    }
    pub fn remove_plan_references(&mut self, index: usize) {
        for set in &mut self.sheet_sets {
            set.pages.retain_mut(|page| {
                if let Page::Plan(i) = page {
                    if *i == index {
                        return false;
                    }
                    if *i > index {
                        *i -= 1;
                    }
                }
                true
            });
        }
    }
    pub fn prune_sheet_sets(&mut self) {
        if self.sheet_sets.is_empty() {
            return;
        }
        let catalog = Page::catalog(self).into_iter().collect::<HashSet<_>>();
        for set in &mut self.sheet_sets {
            set.pages.retain(|p| catalog.contains(p));
        }
    }
}

pub fn pdf(project: &Project, set: &SheetSet) -> Vec<u8> {
    let titles = set
        .pages
        .iter()
        .map(|page| page.label(project))
        .collect::<Vec<_>>();
    let render = renderer(project, set);
    super::navigable(Some(&project.metadata), set.pages.len(), &titles, |i| {
        render(i, None)
    })
}
fn renderer<'a>(
    project: &'a Project,
    set: &'a SheetSet,
) -> impl Fn(usize, Option<&[String]>) -> (String, Vec<String>) + 'a {
    use super::Elevation;
    let vertical = set
        .pages
        .iter()
        .map(|page| match *page {
            Page::Elevation(d) => Some((Elevation::new(project, d), None)),
            Page::Section(id) => {
                let cut = project.sections.iter().find(|s| s.id == id).unwrap().cut;
                Some((Elevation::section(project, cut), Some((Some(id), cut))))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let scale = super::vertical_scale(vertical.iter().flatten().map(|(v, _)| v));
    let count = set.pages.len();
    move |i, files| {
        let page = set.pages[i];
        let number = page.number(project);
        let mut markers = vec![];
        let stream = match page {
            Page::Plan(level) => super::page(project, level, i, count, &mut markers),
            Page::View(_) => {
                super::axon::saved_page(project, &project.views[number - 701], i, count, number)
            }
            Page::Elevation(_) | Page::Section(_) => {
                let (view, cut) = vertical[i].as_ref().unwrap();
                super::vertical_page(project, view, *cut, scale, i, count, number, &mut markers)
            }
        };
        let annotations = markers
            .iter()
            .filter_map(|m| m.annotation(&set.pages, files))
            .collect();
        (stream, annotations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Editor;
    #[test]
    fn deleted_sources_are_not_replaced_by_other_drawings() {
        let mut e = Editor::default();
        e.plan.project = Project::load("examples/views.json".as_ref()).unwrap();
        e.plan.add_level(false);
        let index = e.plan.level;
        e.plan.add_level(false);
        e.plan.level = index;
        e.plan.project.sheet_sets[0]
            .pages
            .extend([Page::Plan(index), Page::Plan(index + 1)]);
        let original = e.plan.project.sheet_sets.clone();
        e.edit(|p| {
            p.remove_empty_level();
            p.project.views.retain(|v| v.id != 23);
            p.project.sections.clear();
        });
        assert!(e.plan.project.valid());
        assert_eq!(
            e.plan.project.sheet_sets[0].pages,
            [
                Page::Plan(0),
                Page::Elevation(Direction::South),
                Page::Plan(index)
            ]
        );
        e.history(false);
        assert_eq!(e.plan.project.sheet_sets, original);
    }
    #[test]
    fn invalid_set_references_and_duplicates_are_rejected() {
        let mut p = Project::load("examples/views.json".as_ref()).unwrap();
        for page in [
            Page::View(22),
            Page::Plan(100),
            Page::View(7),
            Page::Section(23),
            Page::Plan(0),
        ] {
            p.sheet_sets[0].pages.push(page);
            assert_eq!(p.valid(), page == Page::View(22));
            p.sheet_sets[0].pages.pop();
        }
        p.sheet_sets[0].id = 21;
        assert!(!p.valid());
    }
}
