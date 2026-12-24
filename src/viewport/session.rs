//! What the window is working on: the document, its messages, and leaving tools.
use super::*;
use std::path::Path;
use std::time::{Duration, Instant};

/// Width of Properties. It floats over the drawing, so opening it never moves the model.
pub(super) const PROPERTIES: f32 = 270.;
/// Long enough to read a sentence and reach for its button.
const NOTICE: Duration = Duration::from_secs(8);

/// What to continue with once unsaved changes are dealt with.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) enum After {
    #[default]
    Close,
    New,
    Open,
}

impl Viewport {
    pub(super) fn properties_open(&self) -> bool {
        if self.viewing_rooms() {
            self.room.is_some()
        } else {
            !self.multi.is_empty() || self.selected_id().is_some()
        }
    }
    fn covered(&self) -> f32 {
        let width = self.bounds.get().size.width;
        if self.properties_open() && width > PROPERTIES {
            PROPERTIES
        } else {
            0.
        }
    }
    /// The part of the drawing that Properties leaves uncovered.
    pub(super) fn visible(&self) -> Bounds {
        let mut area = self.bounds.get();
        area.size.width -= self.covered();
        area
    }
    /// A camera whose offset is measured from the middle of the uncovered drawing.
    pub(super) fn framed(&self, scale: f32, offset: Point) -> Camera {
        Camera {
            scale,
            offset: offset - point(self.covered() / 2., 0.),
        }
    }

    pub(super) fn dirty(&self) -> bool {
        self.saved
            .as_ref()
            .map_or(self.editor.plan.project != Project::default(), |p| {
                p != &self.editor.plan.project
            })
    }
    pub(super) fn document(&self) -> String {
        if self.untitled {
            return "Untitled".into();
        }
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    /// Start `next` now, or ask about unsaved changes first.
    pub(super) fn leave_document(&mut self, next: After) {
        self.after = next;
        if self.dirty() {
            self.message.clear();
            self.closing = true;
        } else {
            self.finish_leaving();
        }
    }
    /// Returns whether the window should close.
    pub(super) fn finish_leaving(&mut self) -> bool {
        self.closing = false;
        match std::mem::take(&mut self.after) {
            After::Close => return true,
            After::New => self.new_document(),
            After::Open => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CivilCAD project or DXF drawing", &["json", "dxf"])
                    .pick_file()
                {
                    self.open_document(&path);
                }
            }
        }
        false
    }
    fn replace(&mut self, mut next: Self) {
        std::mem::swap(&mut next.usage, &mut self.usage);
        next.downloads = self.downloads.take();
        next.bounds = self.bounds.clone();
        (next.ortho, next.snaps, next.step_mm) = (self.ortho, self.snaps, self.step_mm);
        *self = next;
    }
    pub(super) fn new_document(&mut self) {
        let home = std::env::home_dir().unwrap_or_default();
        self.replace(Self::with(
            home.join("Untitled.json"),
            Ok(Project::default()),
        ));
        self.untitled = true;
        self.message.clear();
    }
    /// A file that cannot be read leaves the current project open.
    pub(super) fn open_document(&mut self, path: &Path) {
        let dxf = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dxf"));
        if !dxf && let Err(e) = Project::load(path) {
            self.message = format!("Open failed · {e}");
            return;
        }
        self.replace(Self::open(path.to_owned()));
        if !dxf {
            self.fit_plan();
            self.message = format!("Opened {}", self.document());
        }
    }
    pub(super) fn save(&mut self) {
        if self.untitled {
            self.save_as();
            return;
        }
        let changed = self.saved.is_none()
            || (self.path.exists() && Project::load(&self.path).ok() != self.saved);
        if changed {
            self.message =
                "Save blocked · The file changed on disk or is invalid · Use Save as to keep your version"
                    .into();
        } else {
            self.save_to(self.path.clone());
        }
    }
    pub(super) fn save_as(&mut self) {
        let picked = rfd::FileDialog::new()
            .add_filter("CivilCAD project", &["json"])
            .set_directory(self.path.parent().unwrap_or(Path::new("")))
            .set_file_name(
                self.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            )
            .save_file();
        if let Some(path) = picked {
            self.save_to(path);
        }
    }
    pub(super) fn save_to(&mut self, path: PathBuf) {
        self.message = match self.editor.plan.project.save(&path) {
            Ok(()) => {
                self.saved = Some(self.editor.plan.project.clone());
                self.path = path;
                self.untitled = false;
                format!("Saved {}", self.document())
            }
            Err(e) => format!("Save failed · {e}"),
        };
    }

    /// The message to show over the drawing, and whether it reports a problem.
    pub(super) fn notice(&self) -> Option<(String, bool)> {
        if let Some(reason) = self.editor.dimension_error {
            return Some((reason.into(), true));
        }
        if self.editor.lock_conflict {
            return Some(("Grid lock blocks edit · Unlock in Properties".into(), true));
        }
        // The header already names the document at launch.
        if self.message.is_empty() || matches!(self.message.as_str(), "Opened" | "New project") {
            return None;
        }
        if is_deletion(&self.message) && !self.can_restore() {
            return None;
        }
        Some((self.message.clone(), is_problem(&self.message)))
    }
    /// Whether Undo would bring back what was just deleted, and nothing else.
    pub(super) fn can_restore(&self) -> bool {
        is_deletion(&self.message)
            && self
                .deleted
                .as_ref()
                .is_some_and(|p| p == &self.editor.plan.project)
    }
    pub(super) fn report_deletion(&mut self, what: String) {
        self.message = format!("Deleted {what}");
        self.deleted = Some(self.editor.plan.project.clone());
    }
    pub(super) fn dismiss_notice(&mut self) {
        self.message.clear();
        self.editor.lock_conflict = false;
        self.editor.dimension_error = None;
    }
    /// Confirmations leave on their own. Problems stay until dismissed or resolved.
    pub fn expire_notice(&mut self, now: Instant) -> bool {
        if self.message != self.noticed.0 {
            self.noticed = (self.message.clone(), now);
            return false;
        }
        if self.message.is_empty()
            || self.closing
            || self.ui.form_open()
            || is_problem(&self.message)
            || now.duration_since(self.noticed.1) < NOTICE
        {
            return false;
        }
        self.message.clear();
        true
    }

    /// Tools that borrow the selection hand it back when they end.
    pub(super) fn leave_tool(&mut self) {
        let keeps_selection = matches!(
            self.tool,
            Tool::Move
                | Tool::Copy
                | Tool::Resize
                | Tool::Trim(_)
                | Tool::Split
                | Tool::Join
                | Tool::Length
                | Tool::Offset { .. }
                | Tool::Place(_)
                | Tool::PadTransform { .. }
                | Tool::Column(Placement::Move | Placement::Copy)
        ) && self.selected_id().is_some();
        if keeps_selection {
            self.tool = Tool::Select;
        } else {
            self.cancel();
        }
    }
    /// One Esc undoes one step: the pending point, then the tool, then the selection.
    pub(super) fn step_back(&mut self) {
        match self.tool {
            Tool::Wall | Tool::Stair | Tool::Roof if self.start.is_some() => self.start = None,
            _ => self.leave_tool(),
        }
    }
    /// Whether a drawing or editing tool is waiting for input.
    pub(super) fn tool_active(&self) -> bool {
        !matches!(self.tool, Tool::Select | Tool::Preview)
    }
    fn element_count(&self) -> usize {
        self.editor.plan.project.element_ids().len()
    }
    pub fn command(&mut self, key: &str) {
        if !matches!(key, "delete" | "backspace") {
            self.run(key);
            return;
        }
        let before = self.element_count();
        self.run(key);
        let removed = before.saturating_sub(self.element_count());
        if removed > 0 {
            self.report_deletion(format!(
                "{removed} element{}",
                if removed == 1 { "" } else { "s" }
            ));
        }
    }
}

fn is_deletion(message: &str) -> bool {
    message.starts_with("Deleted ")
}
fn is_problem(message: &str) -> bool {
    [
        "failed",
        "blocked",
        "Cannot",
        "No changes",
        "invalid",
        "occupied",
    ]
    .iter()
    .any(|word| message.contains(word))
}
