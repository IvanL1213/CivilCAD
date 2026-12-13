use crate::dimensions::Dimension;
use crate::elevation::{Direction, Elevation, Section};
use crate::grids::Grid;
use gpui_kit::component::Disableable;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{AppContext, Entity};
use std::{cell::Cell, rc::Rc};

use gpui_kit::base::dock::{Panel, PanelEvent};
use gpui_kit::component::{ActiveTheme, Sizable, button::Button, dock};
use gpui_kit::{
    App, Bounds, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    MouseButton, ParentElement, Pixels, Point, Render, StatefulInteractiveElement, Styled, Window,
    canvas, div, fill, point, px, rgb, size,
};

use crate::model::{Editor, Opening, Project, Wall, XY};
use gpui_kit::component::button::ButtonVariants;
use std::path::PathBuf;

const INITIAL_SCALE: f32 = 32.0;

#[derive(Clone, Copy)]
struct Camera {
    offset: Point<Pixels>,
    scale: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            offset: Point::default(),
            scale: INITIAL_SCALE,
        }
    }
}

impl Camera {
    fn origin(self, bounds: Bounds<Pixels>) -> Point<Pixels> {
        bounds.center() + self.offset
    }

    fn zoom(&mut self, bounds: Bounds<Pixels>, anchor: Point<Pixels>, factor: f32) {
        let scale = (self.scale * factor).clamp(0.01, 4096.0);
        self.offset += (anchor - self.origin(bounds)) * (1.0 - scale / self.scale);
        self.scale = scale;
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Tool {
    Select,
    Wall,
    Move,
    Copy,
    Resize,
    Trim(bool),
    Split,
    Join,
    Length,
    Offset { right: bool, openings: bool },
    Place(Opening),
    Preview,
    Section(Direction),
    Rooms,
    Schedule,
    Measure,
    Grid(bool, Option<Grid>),
}
pub struct Viewport {
    focus: FocusHandle,
    camera: Camera,
    plan_camera: Option<Camera>,
    pub direction: Option<Direction>,
    pub cut: Option<Section>,
    elevation_cache: Option<(Project, Rc<Elevation>)>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    cursor: Option<Point<Pixels>>,
    drag: Option<(MouseButton, Point<Pixels>)>,
    space_held: bool,
    ortho: bool,
    pub editor: Editor,
    tool: Tool,
    drawing_type: Option<usize>,
    schedule: crate::schedule::Options,
    search: Entity<InputState>,
    distance_input: String,
    cache: std::cell::RefCell<crate::rooms::Cache>,
    pub room: Option<usize>,
    start: Option<XY>,
    pending: Option<Dimension>,
    path: PathBuf,
    saved: Option<Project>,
    message: String,
    closing: bool,
}

impl Viewport {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        cx.on_focus_out(&focus, window, |this, _, _, _| {
            this.space_held = false;
            this.drag = None;
        })
        .detach();
        let search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Find room name, number or level"));
        cx.subscribe_in(
            &search,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.schedule.query = input.read(cx).value().to_string();
                    this.message.clear();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.focus.focus(window, cx),
                _ => {}
            },
        )
        .detach();
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::home_dir()
                    .unwrap_or_default()
                    .join("CivilCAD.json")
            });
        let mut editor = Editor::default();
        let (saved, message) = match Project::load(&path) {
            Ok(project) => {
                editor.plan.project = project.clone();
                (Some(project), "Opened".into())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (Some(Project::default()), "New project".into())
            }
            Err(e) => (None, format!("Open failed · {e}")),
        };
        Self {
            editor,
            path,
            saved,
            message,
            closing: false,
            start: None,
            pending: None,
            tool: Tool::Select,
            drawing_type: None,
            schedule: Default::default(),
            search,
            distance_input: String::new(),
            cache: Default::default(),
            room: None,
            focus,
            camera: Camera::default(),
            plan_camera: None,
            direction: None,
            cut: None,
            elevation_cache: None,
            bounds: Rc::default(),
            cursor: None,
            drag: None,
            space_held: false,
            ortho: true,
        }
    }

    pub fn request_close(&mut self, cx: &mut Context<Self>) -> bool {
        if self
            .saved
            .as_ref()
            .map_or(self.editor.plan.project == Project::default(), |p| {
                p == &self.editor.plan.project
            })
        {
            return true;
        }
        self.closing = true;
        cx.notify();
        false
    }
    pub fn rooms(&self) -> Rc<Vec<crate::rooms::Room>> {
        self.cache.borrow_mut().get(self.editor.walls())
    }
    pub fn edit_dimension(&mut self, id: u64, action: &str) {
        self.pending = None;
        self.start = None;
        if action == "Move" {
            self.pending = self.editor.plan.project.levels[self.editor.plan.level]
                .dimensions
                .iter()
                .copied()
                .find(|d| d.id == id);
            return;
        }
        self.editor.edit(|p| {
            let dims = &mut p.project.levels[p.level].dimensions;
            if action == "Remove" {
                dims.retain(|d| d.id != id);
            } else if let Some(d) = dims.iter_mut().find(|d| d.id == id) {
                d.offset = if d.offset == 0 { 10 } else { -d.offset };
            }
        });
    }
    pub fn measuring(&self) -> bool {
        self.tool == Tool::Measure
    }
    pub fn viewing_rooms(&self) -> bool {
        self.tool == Tool::Rooms
    }
    fn export(&self, file: &str) -> std::io::Result<()> {
        use std::io::Write;
        if file == "section.pdf" {
            let cut = self.cut.ok_or(std::io::ErrorKind::InvalidInput)?;
            return std::fs::File::create_new(self.path.with_extension(file))?
                .write_all(&crate::sheets::section(&self.editor.plan.project, cut));
        }
        let path = self.path.with_extension(file);
        let mut f = std::fs::File::create_new(&path)?;
        let project = &self.editor.plan.project;
        if file == "room-view.pdf" {
            return f.write_all(&crate::sheets::room_schedule(
                project,
                &self.schedule,
                self.editor.plan.level,
            ));
        }
        if file == "sections.pdf" {
            return f.write_all(&crate::sheets::sections(project));
        }
        if file == "elevations.pdf" {
            return f.write_all(&crate::sheets::elevations(project));
        }
        if file == "plans.pdf" {
            return f.write_all(&crate::sheets::pdf(project));
        }
        let data = match file {
            "dimensions.csv" => crate::dimensions::schedule(project),
            "slabs.csv" => project.slab_schedule(),
            "room-view.csv" => crate::schedule::csv(
                project,
                &self.schedule.rows(project, self.editor.plan.level),
            ),
            "rooms.csv" => crate::rooms::schedule(project),
            "materials.csv" => project.material_schedule(),
            "openings.csv" => project.opening_schedule(),
            _ => project.schedule(),
        };
        f.write_all(data.as_bytes())
    }
    pub fn switch_floor(&mut self) {
        if self.tool != Tool::Preview {
            self.cancel();
        }
    }
    fn elevation(&mut self) -> Option<Rc<Elevation>> {
        let direction = self.direction.or(self.cut.map(|c| c.side))?;
        let project = &self.editor.plan.project;
        if let Some((built, scene)) = &self.elevation_cache
            && built == project
        {
            return Some(scene.clone());
        }
        let scene = Rc::new(match self.cut {
            Some(cut) => Elevation::section(project, cut),
            None => Elevation::new(project, direction),
        });
        self.elevation_cache = Some((project.clone(), scene.clone()));
        Some(scene)
    }
    pub fn section_side(&self) -> Option<Direction> {
        match self.tool {
            Tool::Section(d) => Some(d),
            _ => self.cut.map(|c| c.side),
        }
    }
    pub fn open_section(&mut self, cut: Section) {
        self.cancel();
        self.plan_camera = Some(self.camera);
        self.tool = Tool::Preview;
        self.cut = Some(cut);
        self.fit_preview();
    }
    pub fn start_section(&mut self, side: Direction) {
        let exit = self.tool == Tool::Section(side);
        self.cancel();
        if !exit {
            self.tool = Tool::Section(side);
        }
    }
    pub fn show_elevation(&mut self, direction: Direction) {
        let exit = self.direction == Some(direction);
        self.cancel();
        if !exit {
            self.plan_camera = Some(self.camera);
            self.tool = Tool::Preview;
            self.direction = Some(direction);
            self.fit_preview();
        }
    }
    pub fn fit_preview(&mut self) {
        if self.tool != Tool::Preview {
            return;
        }
        if let Some(scene) = self.elevation() {
            let size = self.bounds.get().size;
            let [x, z] = scene.min;
            let [right, top] = scene.max;
            let extra = scene
                .names
                .iter()
                .map(|n| n.len().saturating_sub(2))
                .max()
                .unwrap_or(0) as f32
                * 10.;
            let scale = ((f32::from(size.width) - 164. - extra).max(10.) / (right - x).max(0.01))
                .min((f32::from(size.height) - 100.).max(10.) / (top - z).max(0.01))
                .clamp(0.001, 256.);
            self.camera = Camera {
                scale,
                offset: point(
                    px(-46. - extra / 2. - (x + right) * scale / 2.),
                    px((z + top) * scale / 2.),
                ),
            };
            return;
        }
        let Some((min, max)) = crate::axon::extents(&self.editor.plan.project) else {
            self.camera = Camera::default();
            return;
        };
        let size = self.bounds.get().size;
        let scale = (f32::from(size.width) / (max[0] - min[0]))
            .min(f32::from(size.height) / (max[1] - min[1]));
        let scale = (scale * 0.82).clamp(0.01, 256.);
        self.camera = Camera {
            scale,
            offset: point(px(min[0] + max[0]), px(min[1] + max[1])) * (-scale / 2.),
        };
    }
    pub fn cancel(&mut self) {
        self.direction = None;
        self.cut = None;
        self.elevation_cache = None;
        if let Some(camera) = self.plan_camera.take() {
            self.camera = camera;
        }
        self.tool = Tool::Select;
        self.room = None;
        self.pending = None;
        self.start = None;

        self.editor.plan.selected = None;
    }
    fn world(&self, at: Point<Pixels>) -> [f32; 2] {
        let d = (at - self.camera.origin(self.bounds.get())) * (10. / self.camera.scale);
        [f32::from(d.x), -f32::from(d.y)]
    }
    pub fn grid_mode(&self) -> Option<bool> {
        if let Tool::Grid(horizontal, _) = self.tool {
            Some(horizontal)
        } else {
            None
        }
    }
    pub fn begin_grid(&mut self, horizontal: bool, moving: Option<Grid>) {
        self.cancel();
        self.tool = Tool::Grid(horizontal, moving);
    }
    fn grid_cursor(&self, at: Point<Pixels>) -> Option<Grid> {
        let Tool::Grid(horizontal, moving) = self.tool else {
            return None;
        };
        let next = moving.unwrap_or_else(|| self.editor.plan.project.next_grid(horizontal));
        Some(next.at(self.snap(at)))
    }
    fn snap(&self, at: Point<Pixels>) -> XY {
        let anchor = match self.tool {
            Tool::Wall => self.start,
            Tool::Resize => self.editor.plan.selected.map(|i| self.editor.walls()[i].a),
            _ => None,
        };
        snap_point(
            self.world(at),
            self.camera.scale,
            self.editor.walls(),
            if self.grid_mode().is_some() {
                &[]
            } else {
                &self.editor.plan.project.grids
            },
            anchor.filter(|_| self.ortho),
        )
    }
    fn preview(&self, end: XY) -> Option<Wall> {
        let selected = || self.editor.walls().get(self.editor.plan.selected?);
        match self.tool {
            Tool::Wall => self
                .editor
                .plan
                .project
                .new_wall(self.start?, end, self.drawing_type),
            Tool::Move | Tool::Copy => selected()?.relocated(end),
            Tool::Resize => selected()?.resized(end),
            _ => None,
        }
    }
    pub fn placing(&self, kind: Opening) -> bool {
        self.tool == Tool::Place(kind)
    }
    fn candidate(&self, at: Point<Pixels>) -> Option<(Opening, i32, bool)> {
        let Tool::Place(kind) = self.tool else {
            return None;
        };
        let w = self.editor.walls().get(self.editor.plan.selected?)?;
        let offset = w.offset_at(self.world(at));
        if w.distance(self.world(at)) > w.width as f32 / 200. + 100. / self.camera.scale {
            return None;
        }
        let valid = w.fits(&crate::model::Insert::new(0, kind, offset));
        Some((kind, offset, valid))
    }
    fn split_candidate(&self, at: Point<Pixels>) -> Result<XY, &'static str> {
        let wall = &self.editor.walls()[self.editor.plan.selected.ok_or("Select a wall")?];
        let pos = self.world(at);
        if wall.distance(pos) > wall.width as f32 / 200. + 80. / self.camera.scale {
            return Err("Pick a point on the selected wall");
        }
        wall.split_point(pos)
    }
    fn target_candidate(&self, at: Point<Pixels>) -> Option<(usize, Result<Wall, &'static str>)> {
        if !matches!(self.tool, Tool::Join | Tool::Trim(_)) {
            return None;
        }
        let selected = self.editor.plan.selected?;
        let walls = self.editor.walls();
        let pos = self.world(at);
        let (index, target) = walls
            .iter()
            .enumerate()
            .filter(|(i, w)| {
                *i != selected && w.distance(pos) <= w.width as f32 / 200. + 60. / self.camera.scale
            })
            .min_by(|(_, a), (_, b)| a.distance(pos).total_cmp(&b.distance(pos)))?;
        let Tool::Trim(flip) = self.tool else {
            let plan = &self.editor.plan;
            return Some((
                index,
                plan.project.join_preview(plan.level, selected, index),
            ));
        };
        let result = walls[selected].trim_to(target, flip).and_then(|wall| {
            let p = &self.editor.plan;
            let mut edited = walls.to_vec();
            edited[selected] = wall.clone();
            if p.project.levels[p.level].collapses_dimension(&edited) {
                return Err("Would collapse a dimension");
            }
            Ok(wall)
        });
        Some((index, result))
    }
    fn click(&mut self, at: Point<Pixels>) {
        let end = self.snap(at);
        match self.tool {
            Tool::Preview => {}
            Tool::Grid(horizontal, moving) => {
                if let Some(g) = self.grid_cursor(at) {
                    let mut placed = false;
                    self.editor.edit(|p| placed = p.project.place_grid(g));
                    if placed && moving.is_some() {
                        self.begin_grid(horizontal, None);
                    }
                }
            }
            Tool::Join => {
                if let Some((index, Ok(_))) = self.target_candidate(at) {
                    self.editor.edit(|p| p.join_selected(index));
                    self.tool = Tool::Select;
                }
            }
            Tool::Split => {
                if let Ok(point) = self.split_candidate(at) {
                    let previous = self.editor.plan.selected;
                    self.editor.edit(|p| p.split_selected(point));
                    if self.editor.plan.selected != previous {
                        self.tool = Tool::Select;
                    }
                }
            }
            Tool::Trim(_) => {
                if let Some((_, Ok(wall))) = self.target_candidate(at) {
                    self.editor.edit(|p| {
                        if let Some(i) = p.selected {
                            p.project.levels[p.level].walls[i] = wall;
                        }
                    });
                    self.tool = Tool::Select;
                }
            }
            Tool::Section(side) => {
                self.open_section(Section::at(side, end));
            }
            Tool::Measure => {
                if let Some(dim) = self.pending.take() {
                    let dim = dim.placed(self.editor.walls(), end);
                    self.editor.edit(|p| {
                        if dim.id == 0 {
                            p.project.add_dimension(p.level, dim);
                        } else if let Some(old) = p.project.levels[p.level]
                            .dimensions
                            .iter_mut()
                            .find(|d| d.id == dim.id)
                        {
                            old.offset = dim.offset;
                        }
                    });
                    self.start = None;
                } else if let Some(a) = self.start {
                    self.pending = Dimension::between(self.editor.walls(), a, end);
                } else {
                    self.start = Some(end);
                }
            }
            Tool::Rooms => {
                let pos = self.world(at);
                self.room = self.rooms().iter().position(|r| r.includes(pos));
            }

            Tool::Place(_) => {
                if let Some((kind, offset, true)) = self.candidate(at) {
                    self.editor.edit(|p| {
                        if let Some(i) = p.selected {
                            p.project.place(p.level, i, kind, offset)
                        }
                    });
                }
            }
            Tool::Select => {
                let pos = self.world(at);
                self.editor.plan.selected = self.editor.walls().iter().rposition(|w| {
                    w.distance(pos) <= w.width as f32 / 200. + 50. / self.camera.scale
                });
            }

            Tool::Wall if self.start.is_none() => self.start = Some(end),
            tool => {
                if let Some(w) = self.preview(end) {
                    self.editor.edit(|p| {
                        if matches!(tool, Tool::Wall | Tool::Copy) {
                            if tool == Tool::Copy {
                                p.selected = Some(p.project.levels[p.level].walls.len());
                            }
                            p.project.append_wall(p.level, w.clone());
                        } else if let Some(i) = p.selected {
                            p.project.levels[p.level].walls[i] = w.clone();
                        }
                    });
                    if tool == Tool::Wall {
                        self.start = Some(w.b)
                    } else {
                        self.tool = Tool::Select
                    }
                }
            }
        }
    }
    pub fn begin_length(&mut self, index: usize) {
        if index >= self.editor.walls().len() {
            return;
        }
        self.cancel();
        self.editor.plan.selected = Some(index);
        self.distance_input.clear();
        self.tool = Tool::Length;
    }
    fn typed_offset(&self, right: bool, openings: bool) -> Result<Wall, String> {
        let p = &self.editor.plan;
        let mm = self
            .distance_input
            .parse::<u32>()
            .map_err(|_| "Type whole millimetres")?;
        p.project.levels[p.level].parallel_copy(
            p.selected.ok_or("Select a wall")?,
            mm,
            right,
            openings,
        )
    }
    fn typed_walls(&self) -> Result<Vec<Wall>, String> {
        let p = &self.editor.plan;
        let mm = self
            .distance_input
            .parse::<u32>()
            .map_err(|_| "Type whole millimetres")?;
        p.project.levels[p.level].length_preview(p.selected.ok_or("Select a wall")?, mm)
    }
    fn key_down(&mut self, key: &str) {
        if !matches!(self.tool, Tool::Length | Tool::Offset { .. }) {
            self.command(key);
            return;
        }
        match key {
            "f" => {
                if let Tool::Offset { right, .. } = &mut self.tool {
                    *right = !*right;
                }
            }
            "b" => {
                if let Tool::Offset { openings, .. } = &mut self.tool {
                    *openings = !*openings;
                }
            }
            "backspace" => {
                self.distance_input.pop();
            }
            "delete" => self.distance_input.clear(),
            "." | "," | "-" | "period" | "comma" | "minus" if self.distance_input.len() < 9 => {
                self.distance_input.push(match key {
                    "minus" | "-" => '-',
                    _ => '.',
                })
            }
            "escape" => self.tool = Tool::Select,
            "enter" | "return" => {
                if let Tool::Offset { right, openings } = self.tool {
                    if let Ok(copy) = self.typed_offset(right, openings) {
                        self.editor.edit(|p| {
                            p.selected = Some(p.project.levels[p.level].walls.len());
                            p.project.append_wall(p.level, copy);
                        });
                        self.tool = Tool::Select;
                    }
                } else if let Ok(walls) = self.typed_walls() {
                    self.editor
                        .edit(|p| p.project.levels[p.level].walls = walls);
                    self.tool = Tool::Select;
                }
            }
            k if k.len() == 1
                && k.as_bytes()[0].is_ascii_digit()
                && self.distance_input.len() < 9 =>
            {
                self.distance_input.push_str(k)
            }
            _ => {}
        }
    }
    pub fn command(&mut self, key: &str) {
        if matches!(self.tool, Tool::Length | Tool::Offset { .. }) {
            self.tool = Tool::Select;
        }

        if key == "delete" || key == "backspace" {
            if self.editor.plan.selected.is_none() {
                return;
            }
            self.tool = Tool::Select;
        }
        if key == "t" && self.tool == Tool::Wall {
            let next = self.drawing_type.map_or(0, |k| k + 1);
            self.drawing_type = (next < self.editor.plan.project.wall_types.len()).then_some(next);
            return;
        }
        match key {
            "g" => {
                if self.grid_mode().is_some() {
                    self.cancel();
                } else {
                    self.begin_grid(false, None);
                }
            }
            "r" if self.grid_mode().is_some() => self.begin_grid(!self.grid_mode().unwrap(), None),
            "d" => {
                self.cancel();
                self.tool = Tool::Measure;
            }
            "p" if self.editor.plan.selected.is_some() => {
                self.distance_input.clear();
                self.tool = Tool::Offset {
                    right: false,
                    openings: false,
                };
            }
            "l" => {
                if let Some(index) = self.editor.plan.selected {
                    self.begin_length(index);
                }
            }
            "dimension-wall" => {
                if let Some(i) = self.editor.plan.selected {
                    let dim = Dimension::wall(&self.editor.walls()[i]);
                    self.cancel();
                    self.tool = Tool::Measure;
                    self.pending = Some(dim);
                }
            }
            "j" if self.editor.plan.selected.is_some() => self.tool = Tool::Join,
            "x" if self.editor.plan.selected.is_some() => self.tool = Tool::Split,
            "t" if self.editor.plan.selected.is_some() => self.tool = Tool::Trim(false),
            "f" => {
                if let Tool::Trim(flip) = self.tool {
                    self.tool = Tool::Trim(!flip);
                }
            }
            "o" => self.ortho = !self.ortho,
            "m" | "c" | "r" if self.editor.plan.selected.is_some() => {
                self.tool = match key {
                    "m" => Tool::Move,
                    "c" => Tool::Copy,
                    _ => Tool::Resize,
                }
            }
            "door" | "window" if self.editor.plan.selected.is_some() => {
                let kind = if key == "door" {
                    Opening::Door
                } else {
                    Opening::Window
                };
                self.tool = if self.placing(kind) {
                    Tool::Select
                } else {
                    Tool::Place(kind)
                };
            }
            "schedule" => {
                self.cancel();
                self.tool = Tool::Schedule;
                self.message.clear();
            }
            "rooms" => {
                let show = !self.viewing_rooms();
                self.cancel();
                if show {
                    self.tool = Tool::Rooms;
                }
            }
            "csv" | "openings" | "materials" | "room-csv" | "slabs" | "dim-csv" | "plans"
            | "elevations" | "section" | "sections" | "table-csv" | "table-pdf" => {
                let file = match key {
                    "openings" => "openings.csv",
                    "section" => "section.pdf",
                    "sections" => "sections.pdf",
                    "elevations" => "elevations.pdf",
                    "plans" => "plans.pdf",
                    "dim-csv" => "dimensions.csv",
                    "slabs" => "slabs.csv",
                    "room-csv" => "rooms.csv",
                    "materials" => "materials.csv",
                    "table-pdf" => "room-view.pdf",
                    "table-csv" => "room-view.csv",
                    _ => "walls.csv",
                };
                self.message = match self.export(file) {
                    Ok(()) => format!("Exported .{file}"),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        format!("Rename existing .{file} first")
                    }
                    Err(e) => format!("Export failed · {e}"),
                };
            }
            "3" => {
                let next =
                    self.tool != Tool::Preview || self.direction.is_some() || self.cut.is_some();
                self.cancel();
                if next {
                    self.plan_camera = Some(self.camera);
                    self.tool = Tool::Preview;
                    self.fit_preview();
                }
            }
            "escape" | "v" => self.cancel(),
            "w" => {
                if let Some(i) = self.editor.plan.selected {
                    self.drawing_type = self.editor.walls()[i].wall_type;
                }
                self.cancel();
                self.tool = Tool::Wall
            }
            "z" | "y" => {
                if self.tool != Tool::Preview {
                    self.tool = Tool::Select;
                }
                self.start = None;
                self.pending = None;
                self.editor.history(key == "y");
                self.drawing_type = self
                    .drawing_type
                    .filter(|&k| k < self.editor.plan.project.wall_types.len());
                if self.tool == Tool::Preview {
                    self.editor.plan.selected = None;
                    self.fit_preview();
                }
            }
            "delete" | "backspace" => self.editor.edit(|p| {
                if let Some(i) = p.selected.take() {
                    p.project.levels[p.level].delete_wall(i);
                }
            }),
            "s" => {
                self.message = if self.saved.is_none()
                    || (self.path.exists() && Project::load(&self.path).ok() != self.saved)
                {
                    "Save blocked · file changed or invalid".into()
                } else {
                    match self.editor.plan.project.save(&self.path) {
                        Ok(()) => {
                            self.saved = Some(self.editor.plan.project.clone());
                            "Saved".into()
                        }
                        Err(e) => format!("Save failed · {e}"),
                    }
                };
            }
            _ => {}
        }
    }

    fn zoom(&mut self, at: Point<Pixels>, factor: f32, cx: &mut Context<Self>) {
        self.camera.zoom(self.bounds.get(), at, factor);
        self.cursor = Some(at);
        cx.notify();
    }
}

impl EventEmitter<PanelEvent> for Viewport {}

impl Focusable for Viewport {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for Viewport {
    fn panel_name(&self) -> &'static str {
        "drawing"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl dock::Panel for Viewport {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Drawing"
    }

    fn title_bar(&self, _: &App) -> bool {
        false
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

impl Render for Viewport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let camera = self.camera;
        let bounds = self.bounds.clone();
        let entity_id = cx.entity_id();
        let track_coordinates = self.cursor.is_some();
        let cursor = if matches!(self.tool, Tool::Trim(_) | Tool::Split | Tool::Join) {
            Some(window.mouse_position())
        } else {
            self.cursor
        };
        let cursor = cursor.filter(|cursor| bounds.get().contains(cursor));
        let coordinates = cursor.map_or_else(
            || "X        —   Y        —".to_owned(),
            |cursor| {
                let position = (cursor - camera.origin(bounds.get())) * (1.0 / camera.scale);
                format!(
                    "X {:>8.2}   Y {:>8.2}",
                    f32::from(position.x),
                    -f32::from(position.y)
                )
            },
        );

        let elevation = self.elevation();
        let building = (self.tool == Tool::Preview && elevation.is_none())
            .then(|| self.editor.plan.project.clone());
        let level = self.editor.plan.level;
        let typed = (self.tool == Tool::Length).then(|| self.typed_walls());
        let length_hint = typed.as_ref().map(|result| {
            let value = if self.distance_input.is_empty() {
                "…"
            } else {
                &self.distance_input
            };
            let status = match result {
                Ok(walls) => {
                    let count = walls
                        .iter()
                        .zip(self.editor.walls())
                        .filter(|(a, b)| a != b)
                        .count();
                    let warning = if self.editor.plan.project.levels[level].loses_contact(walls) {
                        "   ·   Wall junction will separate"
                    } else {
                        ""
                    };
                    format!("Walls affected: {count}{warning}   ·   Enter to apply")
                }
                Err(error) => error.clone(),
            };
            format!("Length  [ {value} mm ]   ·   {status}   ·   Esc to cancel")
        });
        let interfaces: Vec<_> = self
            .editor
            .plan
            .project
            .wall_types
            .iter()
            .map(|t| t.interfaces())
            .collect();
        let mut walls = typed
            .and_then(Result::ok)
            .unwrap_or_else(|| self.editor.walls().to_vec());
        let selected = self.editor.plan.selected;
        let target = cursor.and_then(|at| self.target_candidate(at));
        let target_state = target
            .as_ref()
            .map(|(index, result)| (*index, result.is_ok()));
        let target_hint = if self.tool == Tool::Join {
            Some(match target {
                Some((_, Ok(w))) => format!(
                    "Join   ·   {:.3} m   ·   Keep wall #{}   ·   Click to apply   ·   Esc to cancel",
                    w.length(),
                    w.id
                ),
                Some((_, Err(reason))) => format!("Join   ·   {reason}   ·   Esc to cancel"),
                None => {
                    "Join   ·   Pick an adjacent wall on the same line   ·   Esc to cancel".into()
                }
            })
        } else if matches!(self.tool, Tool::Trim(_)) {
            Some(match (target, selected) {
                (Some((_, Ok(w))), Some(i)) => {
                    let action = if w.length() > walls[i].length() {
                        "Extend"
                    } else {
                        "Trim"
                    };
                    let end = if w.a != walls[i].a { "start" } else { "end" };
                    let length = w.length();
                    walls[i] = w;
                    let warning = if self.editor.plan.project.levels[level].loses_contact(&walls) {
                        "   ·   Junction will separate"
                    } else {
                        ""
                    };
                    let flip = if action == "Trim" {
                        "   ·   F flips trim"
                    } else {
                        ""
                    };
                    format!("{action} {end} to {length:.3} m{warning}   ·   Click to apply{flip}")
                }
                (Some((_, Err(error))), _) => {
                    format!("{error}   ·   F flips trim   ·   Esc to cancel")
                }
                _ => "Trim / Extend   ·   Pick target wall   ·   F flips trim   ·   Esc to cancel"
                    .into(),
            })
        } else {
            None
        };
        let mut preview = cursor.and_then(|c| self.preview(self.snap(c)));
        let mut offset_span = None;
        let offset_hint = if let Tool::Offset { right, openings } = self.tool {
            let status = match self.typed_offset(right, openings) {
                Ok(copy) => {
                    if let Some(i) = selected {
                        offset_span = Some(if right {
                            [copy.a, walls[i].a]
                        } else {
                            [walls[i].a, copy.a]
                        });
                    }
                    preview = Some(copy);
                    "Enter to copy".to_string()
                }
                Err(reason) => reason,
            };
            Some(format!(
                "Offset [ {} mm ]   ·   {status}",
                self.distance_input
            ))
        } else {
            None
        };
        let candidate = cursor.and_then(|at| self.candidate(at));
        let mut split_mark = None;
        let split_hint = if self.tool == Tool::Split {
            let result = cursor
                .ok_or("Pick a point on the selected wall")
                .and_then(|c| self.split_candidate(c))
                .and_then(|point| {
                    let parts = walls[selected.unwrap()].split_parts(point);
                    split_mark = Some((point, parts.is_ok()));
                    parts
                });
            Some(match result {
                Ok([a, b]) => format!(
                    "Split   ·   {:.3} m + {:.3} m   ·   Click to apply   ·   Esc to cancel",
                    a.length(),
                    b.length()
                ),
                Err(reason) => format!("Split   ·   {reason}   ·   Esc to cancel"),
            })
        } else {
            None
        };
        let marker = cursor
            .filter(|_| {
                !matches!(
                    self.tool,
                    Tool::Select
                        | Tool::Preview
                        | Tool::Place(_)
                        | Tool::Rooms
                        | Tool::Offset { .. }
                        | Tool::Length
                        | Tool::Trim(_)
                        | Tool::Split
                        | Tool::Join
                )
            })
            .map(|c| {
                preview.as_ref().map_or_else(
                    || self.snap(c),
                    |w| {
                        if matches!(self.tool, Tool::Move | Tool::Copy) {
                            w.a
                        } else {
                            w.b
                        }
                    },
                )
            });
        let show_labels = self.viewing_rooms();
        let rooms = (show_labels || self.editor.plan.project.levels[level].slab.is_some())
            .then(|| self.cache.borrow_mut().get(&walls));
        let room_titles: Vec<_> = if let Some(spaces) = rooms.as_ref().filter(|_| show_labels) {
            let tags = &self.editor.plan.project.levels[level].tags;
            let assignments = crate::rooms::Assignments::new(spaces, tags);
            (0..spaces.len())
                .map(|i| assignments.title(tags, i))
                .collect()
        } else {
            vec![]
        };
        let picked = self.room;
        let mut dimensions = self.editor.plan.project.levels[level].dimensions.clone();
        let live = if self.measuring() {
            self.pending
                .map(|d| cursor.map_or(d, |c| d.placed(&walls, self.snap(c))))
                .or_else(|| Dimension::between(&walls, self.start?, self.snap(cursor?)))
        } else {
            None
        };
        if let Some(mut d) = live {
            dimensions.retain(|old| old.id != d.id);
            d.id = 0;
            dimensions.push(d);
        }
        let grids = self.editor.plan.project.grids.clone();
        let grid_cursor = cursor.and_then(|at| self.grid_cursor(at));
        let grid_hint = self.grid_mode().map(|_| {
            let label = grid_cursor.map_or_else(
                || "Pick axis position".into(),
                |g| {
                    let occupied = grids.iter().any(|other| {
                        other.horizontal == g.horizontal && other.coordinate == g.coordinate
                    });
                    format!(
                        "{}   ·   {} {:+.1} m   ·   {}",
                        g.label(),
                        if g.horizontal { "Y" } else { "X" },
                        g.coordinate as f32 / 10.,
                        if occupied {
                            "Already occupied"
                        } else {
                            "Click to place"
                        }
                    )
                },
            );
            format!("Grid {label}   ·   R rotates   ·   Esc to finish")
        });
        let saved_sections = self.editor.plan.project.sections.clone();
        let guide = if let Tool::Section(side) = self.tool {
            Some(side)
        } else {
            None
        };
        let hint = if let Some(text) = grid_hint
            .or(offset_hint)
            .or(split_hint)
            .or(target_hint)
            .or(length_hint)
        {
            text
        } else if let Some(side) = guide {
            let label = marker.map_or_else(
                || format!("From {}", side.name()),
                |p| Section::at(side, p).label(),
            );
            format!("{label}   ·   Click to cut section   ·   Esc to cancel")
        } else if let Some(cut) = self.cut {
            let name = self
                .editor
                .plan
                .project
                .sections
                .iter()
                .find(|s| s.cut == cut)
                .map_or_else(
                    || "Temporary section".into(),
                    crate::model::SavedSection::title,
                );
            format!(
                "{name}   ·   {}   ·   Cut in amber   ·   Esc for plan",
                cut.label()
            )
        } else if self.measuring() {
            if let Some(d) = live {
                let distance = d.length(&walls).unwrap_or_default();
                let step = if d.id != 0 {
                    "Click to move dimension"
                } else if self.pending.is_some() {
                    "Click to place dimension"
                } else {
                    "Pick second point"
                };
                format!("{distance:.3} m   ·   {step}   ·   Esc to cancel")
            } else if self.start.is_some() {
                "Pick a different second point".into()
            } else {
                "Pick first point   ·   Snap to wall ends or grid".into()
            }
        } else if let Some(rooms) = rooms.as_ref().filter(|_| show_labels) {
            if rooms.is_empty() {
                "No closed wall boundaries on this level".to_string()
            } else {
                "Click inside a room   ·   Areas use wall centrelines   ·   Esc to exit".to_string()
            }
        } else if let Tool::Place(kind) = self.tool {
            match candidate {
                Some((_, offset, true)) => format!(
                    "{kind:?}   ·   {offset} mm from start   ·   Click to place   ·   Esc to finish"
                ),
                Some(_) => format!("{kind:?}   ·   Pick a clear span on the selected wall"),
                None => format!("Place {kind:?}   ·   Click the selected wall   ·   Esc to finish"),
            }
        } else if let Some(direction) = self.direction {
            format!("{} elevation   ·   Esc for plan", direction.name())
        } else if self.tool == Tool::Preview {
            "3D preview   ·   Active level in teal   ·   Esc for plan".into()
        } else if matches!(self.tool, Tool::Move | Tool::Copy) {
            format!(
                "{}   ·   Place start point   ·   Esc to cancel",
                if self.tool == Tool::Copy {
                    "Copy"
                } else {
                    "Move"
                }
            )
        } else if self.tool == Tool::Resize {
            format!(
                "Set end point   ·   {:.2} m   ·   Esc to cancel",
                preview.as_ref().map_or(0., Wall::length)
            )
        } else if let Some(w) = &preview {
            format!(
                "Finish wall   {:.2} m   ·   {:.1}°   ·   Esc to end",
                w.length(),
                w.angle()
            )
        } else if self.tool == Tool::Wall {
            "Pick wall point   ·   100 mm snap   ·   Esc to end".into()
        } else {
            "Select a wall   ·   Middle drag to pan   ·   Scroll to zoom".into()
        };
        let mut tools = div().flex().items_center().gap_1().px_2().h(px(40.));
        for (key, label) in [
            ("v", "Select"),
            ("w", "Wall"),
            ("o", if self.ortho { "Ortho" } else { "Free angle" }),
            ("d", "Measure"),
            ("g", "Grid"),
            ("3", "3D"),
            ("z", "Undo"),
            ("y", "Redo"),
            ("s", "Save"),
        ] {
            let button = Button::new(key).small().label(label);
            let active = self.direction.is_none()
                && self.cut.is_none()
                && (key == "o" && self.ortho
                    || matches!(
                        (key, self.tool),
                        ("g", Tool::Grid(..))
                            | ("d", Tool::Measure)
                            | ("w", Tool::Wall)
                            | ("3", Tool::Preview)
                            | ("v", Tool::Select)
                    ));
            tools = tools.child(if active { button.primary() } else { button }.on_click(
                cx.listener(move |this, _, window, cx| {
                    this.command(key);
                    this.focus.focus(window, cx);
                    cx.notify();
                }),
            ));
        }
        let mut hint_bar = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .bg(cx.theme().secondary)
            .text_xs();
        if let Tool::Offset { right, openings } = self.tool {
            hint_bar = hint_bar.child(hint);
            for (id, label) in [
                (
                    "f",
                    if right {
                        "Side: Right (F)"
                    } else {
                        "Side: Left (F)"
                    },
                ),
                (
                    "b",
                    if openings {
                        "Openings: On (B)"
                    } else {
                        "Openings: Off (B)"
                    },
                ),
                ("enter", "Copy"),
                ("escape", "Cancel"),
            ] {
                let button = Button::new(format!("offset-{id}"))
                    .small()
                    .label(label)
                    .disabled(id == "enter" && offset_span.is_none());
                let button = if id == "enter" && offset_span.is_some() {
                    button.primary()
                } else {
                    button
                };
                hint_bar =
                    hint_bar.child(button.on_click(cx.listener(move |this, _, window, cx| {
                        this.key_down(id);
                        this.focus.focus(window, cx);
                        cx.notify();
                    })));
            }
        } else {
            if self.tool == Tool::Wall && !self.editor.plan.project.wall_types.is_empty() {
                let label = self.drawing_type.map_or_else(
                    || "Independent · 200 mm".to_owned(),
                    |i| {
                        let t = &self.editor.plan.project.wall_types[i];
                        format!("{} · {} mm", t.name, t.width)
                    },
                );
                hint_bar = hint_bar.child(
                    Button::new("next-wall-type")
                        .small()
                        .label(format!("{label}   ↻ (T)"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.command("t");
                            this.focus.focus(window, cx);
                            cx.notify();
                        })),
                );
            }
            hint_bar = hint_bar.child(format!(
                "{}   ·   {}    /    {}",
                self.editor.plan.project.levels[level].title(level),
                self.editor.plan.project.levels[level].label(),
                hint
            ));
        }
        let close_bar = self.closing.then(|| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .text_sm()
                .bg(cx.theme().secondary)
                .child("Unsaved changes")
                .child(
                    Button::new("save-close")
                        .small()
                        .label("Save and close")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.command("s");
                            if this.request_close(cx) {
                                window.remove_window();
                            }
                        })),
                )
                .child(
                    Button::new("discard")
                        .small()
                        .label("Discard and close")
                        .on_click(|_, window, _| window.remove_window()),
                )
                .child(
                    Button::new("cancel-close")
                        .small()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.closing = false;
                            cx.notify();
                        })),
                )
        });
        if self.tool == Tool::Schedule {
            use crate::schedule::{Column, Status};
            let project = &self.editor.plan.project;
            let options = &self.schedule;
            let rows = options.rows(project, level);
            let (count, area, pending) = crate::schedule::totals(&rows);
            let mut filters = div().flex().items_center().gap_2();
            for (i, status) in [
                None,
                Some(Status::Placed),
                Some(Status::Unnamed),
                Some(Status::Review),
            ]
            .into_iter()
            .enumerate()
            {
                let button = Button::new(("room-filter", i))
                    .small()
                    .label(status.map_or("All", Status::label));
                filters = filters.child(
                    if status == options.filter {
                        button.primary()
                    } else {
                        button
                    }
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.schedule.filter = status;
                        this.focus.focus(window, cx);
                        cx.notify();
                    })),
                );
            }
            let scope = Button::new("schedule-floor")
                .small()
                .label(format!("Only {}", project.levels[level].title(level)));
            filters = filters.child(
                if options.current_only {
                    scope.primary()
                } else {
                    scope
                }
                .on_click(cx.listener(|this, _, window, cx| {
                    this.schedule.current_only = !this.schedule.current_only;
                    this.focus.focus(window, cx);
                    cx.notify();
                })),
            );
            let columns = [
                (Column::Level, "Level", 132.),
                (Column::Number, "Number", 96.),
                (Column::Name, "Name", 164.),
                (Column::Area, "Area (m²)", 105.),
                (Column::Perimeter, "Perimeter (m)", 124.),
                (Column::Status, "Status", 100.),
            ];
            let mut header = div()
                .flex()
                .items_center()
                .px_2()
                .py_2()
                .bg(cx.theme().secondary);
            for (i, (col, name, width)) in columns.iter().copied().enumerate() {
                let suffix = if col != options.sort {
                    ""
                } else if options.reverse {
                    " ↓"
                } else {
                    " ↑"
                };
                header = header.child(
                    div().w(px(width)).flex().flex_none().child(
                        Button::new(("sort", i))
                            .small()
                            .label(format!("{name}{suffix}"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.schedule.reverse =
                                    this.schedule.sort == col && !this.schedule.reverse;
                                this.schedule.sort = col;
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    ),
                );
            }
            let mut body = div()
                .id("room-table")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll();
            if rows.is_empty() {
                body = body.child(
                    div()
                        .p_4()
                        .text_color(cx.theme().muted_foreground)
                        .child("No rooms match this view."),
                );
            }
            for (i, r) in rows.into_iter().enumerate() {
                let mut row = div()
                    .id(("space", i))
                    .flex()
                    .items_center()
                    .px_2()
                    .py_3()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .cursor_pointer()
                    .hover(|s| s.bg(cx.theme().secondary));
                let name = r.display_name();
                let number = if r.number.is_empty() {
                    "—".into()
                } else {
                    r.number
                };
                let measure = |n: Option<f64>| n.map_or_else(|| "—".into(), |v| format!("{v:.2}"));
                let values = [
                    project.levels[r.level].title(r.level),
                    number,
                    name,
                    measure(r.area),
                    measure(r.perimeter),
                    r.status.label().to_owned(),
                ];
                for (k, value) in values.into_iter().enumerate() {
                    let mut cell = div().w(px(columns[k].2)).px_2().flex_none().child(value);
                    if k == 5 {
                        cell = cell.text_color(match r.status {
                            Status::Placed => rgb(0x6bdebb),
                            Status::Review => rgb(0xffbe72),
                            Status::Unnamed => rgb(0xb2c2d5),
                        });
                    }
                    row = row.child(cell);
                }
                let (floor, room) = (r.level, r.room);
                body = body.child(row.on_click(cx.listener(move |this, _, window, cx| {
                    this.cancel();
                    this.editor.plan.level = floor;
                    this.tool = Tool::Rooms;
                    this.room = room;
                    if let Some(region) = room.and_then(|j| this.rooms().get(j).map(|r| r.label)) {
                        let ([x, y], radius) = region;
                        let scale = (1250. / radius.max(0.1) as f32).clamp(0.01, 256.);
                        this.camera = Camera {
                            scale,
                            offset: point(px(-x as f32), px(y as f32)) * (scale / 10.),
                        };
                    }
                    this.focus.focus(window, cx);
                    cx.notify();
                })));
            }
            let mut actions = div().flex().gap_2();
            for (key, label) in [
                ("table-csv", "Export visible CSV"),
                ("table-pdf", "Export A3 PDF"),
                ("escape", "Back to plan"),
            ] {
                actions = actions.child(Button::new(key).small().label(label).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.command(key);
                        this.focus.focus(window, cx);
                        cx.notify();
                    }),
                ));
            }
            let table = div()
                .id("schedule-width")
                .overflow_x_scroll()
                .flex_1()
                .min_h_0()
                .border_1()
                .border_color(cx.theme().border)
                .rounded_md()
                .child(
                    div()
                        .min_w(px(745.))
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(header)
                        .child(body),
                );
            let totals = format!(
                "{count} room{}    ·    {area:.2} m²    ·    {pending} unplaced label{}",
                if count == 1 { "" } else { "s" },
                if pending == 1 { "" } else { "s" }
            );
            let layout = div()
                .id("schedule-view")
                .track_focus(&self.focus)
                .on_key_down(
                    cx.listener(|this, event: &gpui_kit::KeyDownEvent, window, cx| {
                        let key = &event.keystroke;
                        if key.key == "f" && (key.modifiers.control || key.modifiers.platform) {
                            this.search.update(cx, |input, cx| {
                                input.focus(window, cx);
                                input.select_all(window, cx);
                            });
                        } else if key.key == "escape" {
                            if this.search.read(cx).focus_handle(cx).is_focused(window) {
                                this.focus.focus(window, cx);
                            } else {
                                this.command("escape");
                            }
                        }
                        cx.notify();
                    }),
                )
                .flex()
                .flex_col()
                .size_full()
                .p_4()
                .gap_3()
                .text_sm()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_xl().child("Room schedule"))
                        .child(actions),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(filters)
                        .child(div().text_xs().child(self.message.clone())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&self.search).small().cleanable(true)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Ctrl+F"),
                        ),
                )
                .child(table)
                .child(
                    div().flex().justify_between().child(totals).child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child("Click a row to open its plan"),
                    ),
                );
            return div()
                .flex()
                .flex_col()
                .size_full()
                .children(close_bar)
                .child(layout);
        }
        let drawing = div()
            .id("drawing-canvas")
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &gpui_kit::KeyDownEvent, _, cx| {
                this.key_down(&event.keystroke.key);
                cx.notify();
                if event.keystroke.key == "space" {
                    this.space_held = true;
                }
            }))
            .on_key_up(cx.listener(|this, event: &gpui_kit::KeyUpEvent, _, _| {
                if event.keystroke.key == "space" {
                    this.space_held = false;
                    if matches!(this.drag, Some((MouseButton::Left, _))) {
                        this.drag = None;
                    }
                }
            }))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.drag = Some((MouseButton::Middle, event.position));
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    if this.space_held {
                        this.drag = Some((MouseButton::Left, event.position));
                    } else {
                        this.click(event.position);
                        cx.notify();
                    }
                }),
            )
            .capture_any_mouse_up(cx.listener(|this, event: &gpui_kit::MouseUpEvent, _, _| {
                if this.drag.is_some_and(|(button, _)| button == event.button) {
                    this.drag = None;
                }
            }))
            .on_mouse_move(
                cx.listener(|this, event: &gpui_kit::MouseMoveEvent, _, cx| {
                    if let Some((button, previous)) = this.drag {
                        if event.pressed_button == Some(button) {
                            this.camera.offset += event.position - previous;
                            this.drag = Some((button, event.position));
                        } else {
                            this.drag = None;
                        }
                    }
                    this.cursor = Some(event.position);
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if !hovered {
                    this.cursor = None;
                    this.drag = None;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, event: &gpui_kit::ScrollEvent, _, cx| {
                let delta = f32::from(event.delta.pixel_delta(px(32.0)).y);
                this.zoom(event.position, (delta * 0.004).exp(), cx);
            }))
            .on_pinch(cx.listener(|this, event: &gpui_kit::PinchEvent, _, cx| {
                this.zoom(event.position, 1.0 + event.delta, cx);
            }))
            .child(
                canvas(
                    move |area, window, _| {
                        if bounds.replace(area) != area && track_coordinates {
                            // Refresh the readout after layout moves the drawing under the pointer.
                            window.on_next_frame(move |_, cx| cx.notify(entity_id));
                        }
                    },
                    move |area, (), window, cx| {
                        if let Some(scene)=elevation{
                            window.paint_quad(fill(area,rgb(0x14181e)));
                            scene.paint(window,cx,camera.origin(area),camera.scale,level);
                            return;
                        }
                        if let Some(building) = building {
                            window.paint_quad(fill(area, rgb(0x14181e)));
                            crate::axon::paint(
                                window,
                                camera.origin(area),
                                camera.scale,
                                &building,
                                level,
                            );
                            return;
                        }
                        paint_grid(window, area, camera);
                        if let Some(rooms)=rooms{
                            for (index,room) in rooms.iter().enumerate(){
                                let mut fill=gpui_kit::PathBuilder::fill();
                                for ring in &room.rings{
                                    let at=|p:[f64;2]|camera.origin(area)+point(px(p[0] as f32),px(-p[1] as f32))*(camera.scale/10.);
                                    fill.move_to(at(ring[0]));
                                    for &p in &ring[1..]{fill.line_to(at(p));}
                                    fill.close();
                                }
                                if let Ok(path)=fill.build(){window.paint_path(path,rgb(if !show_labels{0x243042}else if picked==Some(index){0x207166}else{[0x254051,0x3c384e,0x254644][index%3]}));}
                                if !show_labels{continue;}
                                let ([x,y],radius)=room.label;
                                let clearance=radius as f32*camera.scale/10.;
                                if clearance>18.{
                                    let center=camera.origin(area)+point(px(x as f32),px(-y as f32))*(camera.scale/10.);
                                    for (text,dy,size) in [(room_titles[index].clone(),-18.,12.),(format!("{:.2} m²",room.area),0.,15.)]{
                                        let run=gpui_kit::TextRun{len:text.len(),font:gpui_kit::Font::default(),color:rgb(0xf0f7fe).into(),background_color:None,underline:None,strikethrough:None};
                                        let line=window.text_system().shape_line(text.into(),px(size),&[run],None);
                                        if line.width<px(clearance*1.65){
                                            let _=line.paint(center+point(line.width*(-0.5),px(dy)),px(18.),gpui_kit::TextAlign::Left,None,window,cx);
                                        }
                                    }
                                }
                            }
                        }
                        let screen = |[x, y]: XY| {
                            camera.origin(area)
                                + point(px(x as f32), px(-y as f32)) * (camera.scale / 10.)
                        };
                        let mut draw = |w: &Wall, color, active: bool| {
                            let a = screen(w.a);
                            let b = screen(w.b);
                            let half = px((camera.scale * w.width as f32 / 2000.).max(1.));
                            let [ux,uy]=w.unit();
                            let normal=point(half*uy,half*ux);
                            let band=|window:&mut Window,from:Point<Pixels>,to:Point<Pixels>,shade|{
                                let mut path=gpui_kit::PathBuilder::fill();
                                path.move_to(from-normal);
                                path.line_to(to-normal);
                                path.line_to(to+normal);
                                path.line_to(from+normal);
                                path.close();
                                if let Ok(path)=path.build(){window.paint_path(path,rgb(shade));}
                            };
                            band(window,a,b,color);
                            if let Some(k)=w.wall_type && half>=px(4.) {
                                for offset in &interfaces[k] {
                                    let delta=normal*(-2. * offset/f32::from(w.width));
                                    let mut seam=gpui_kit::PathBuilder::stroke(px(1.));
                                    seam.move_to(a+delta);
                                    seam.line_to(b+delta);
                                    if let Ok(path)=seam.build(){window.paint_path(path,rgb(0x405366));}
                                }
                            }
                            let offset_point =
                                |offset: i32| a + (b - a) * (offset as f32 / (w.length() * 1000.));
                            let mut cut = |width: i32, offset: i32, shade,door:Option<&crate::model::Insert>| {
                                let gap = px(width as f32 * camera.scale / 1000.);
                                let center = offset_point(offset);
                                let radius=point(gap*ux,gap*(-uy))*0.5;
                                band(window,center-radius,center+radius,shade);
                                if let Some(o)=door.filter(|_|gap>=px(6.)){
                                    let along=(b-a)*(width as f32/(w.length()*1000.));
                                    let leaf=point(-along.y,along.x)*if o.swing_left{-1.}else{1.};
                                    let closed=along*if o.hinge_at_end{-1.}else{1.};
                                    let hinge=center-closed*0.5;
                                    let mut outline=gpui_kit::PathBuilder::stroke(px(1.5));
                                    outline.move_to(hinge);
                                    outline.line_to(hinge+leaf);
                                    for step in 1..=32{
                                        let (s,c)=(std::f32::consts::FRAC_PI_2*step as f32/32.).sin_cos();
                                        outline.line_to(hinge+leaf*c+closed*s);
                                    }
                                    if let Ok(path)=outline.build(){window.paint_path(path,rgb(color));}
                                }
                            };
                            for o in &w.inserts {
                                cut(
                                    o.width,
                                    o.offset,
                                    if o.kind == Opening::Door {
                                        0x14181e
                                    } else {
                                        0x4886aa
                                    },(o.kind==Opening::Door).then_some(o),
                                );
                            }
                            if active {
                                if let Some((kind, offset, valid)) = candidate {
                                    if (0..=(w.length() * 1000.) as i32).contains(&offset) {
                                        cut(
                                            kind.width(),
                                            offset,
                                            if valid { 0x53dec3 } else { 0xfa6868 },None,
                                        );
                                    }
                                }
                                window.paint_quad(fill(
                                    Bounds {
                                        origin: a - point(px(4.), px(4.)),
                                        size: size(px(8.), px(8.)),
                                    },
                                    rgb(0xffbf69),
                                ));
                            }
                        };
                        for (i, w) in walls.iter().enumerate() {
                            draw(
                                w,
                                if target_state==Some((i,true)){0x53dec3}
                                else if target_state==Some((i,false)){0xfa6868}
                                else if selected == Some(i) {
                                    0xffbf69
                                } else {
                                    0xc3d2e2
                                },
                                selected == Some(i),
                            );
                        }
                        if let Some(w) = preview {
                            draw(&w, 0x53dec3, false);
                        }
                        if let Some([a,b])=offset_span{
                            let length=f64::from(b[0]-a[0]).hypot(f64::from(b[1]-a[1]))/10.;
                            crate::dimensions::paint(window,cx,[screen(a),screen(b)],px(22.),length,true);
                        }
                        for dim in dimensions{
                            if let Some(ends)=dim.points(&walls){
                                crate::dimensions::paint(window,cx,ends.map(screen),px(dim.offset as f32*camera.scale/10.),dim.length(&walls).unwrap(),dim.id==0);
                            }
                        }
                        for g in grids{
                            g.paint(window,cx,area,screen([g.coordinate;2]),false);
                        }
                        if let Some(g)=grid_cursor{
                            g.paint(window,cx,area,screen([g.coordinate;2]),true);
                        }
                        for section in saved_sections {
                            let a=section.cut.coordinate;
                            let anchor=screen([a,a]);
                            section.cut.paint_marker(window,cx,area,anchor,&section);
                        }
                        if let Some((p,valid))=split_mark{
                            let center=screen(p);
                            for (r,c) in [(7.,0x101820),(5.,if valid{0x53dec3}else{0xfa6868})]{
                                window.paint_quad(fill(Bounds{origin:center-point(px(r),px(r)),size:size(px(2.*r),px(2.*r))},rgb(c)));
                            }
                        }
                        if let Some(p) = marker {
                            if let Some(side)=guide {
                                let at=screen(p);
                                let line=if side.horizontal(){
                                    Bounds{origin:point(area.origin.x,at.y),size:size(area.size.width,px(2.))}
                                }else{
                                    Bounds{origin:point(at.x,area.origin.y),size:size(px(2.),area.size.height)}
                                };
                                window.paint_quad(fill(line,rgb(0xffbf69)));
                            }
                            window.paint_quad(fill(
                                Bounds {
                                    origin: screen(p) - point(px(4.), px(4.)),
                                    size: size(px(8.), px(8.)),
                                },
                                rgb(0x53dec3),
                            ));
                        }
                    },
                )
                .size_full(),
            );

        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                tools
                    .child(
                        Button::new("reset-view")
                            .small()
                            .label(if self.tool == Tool::Preview {
                                "Fit building"
                            } else {
                                "Reset view"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.tool == Tool::Preview {
                                    this.fit_preview();
                                } else {
                                    this.camera = Camera::default();
                                }
                                this.focus.focus(window, cx);
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .text_xs()
                            .child(format!(
                                "{} {}",
                                if self.saved.as_ref() != Some(&self.editor.plan.project) {
                                    "●"
                                } else {
                                    ""
                                },
                                if matches!(
                                    self.message.as_str(),
                                    "Saved" | "Opened" | "New project"
                                ) && self.saved.as_ref() != Some(&self.editor.plan.project)
                                {
                                    "Unsaved changes"
                                } else {
                                    &self.message
                                }
                            )),
                    ),
            )
            .child(hint_bar)
            .children(close_bar)
            .child(drawing)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .px_2()
                    .h(px(26.0))
                    .font_family("monospace")
                    .text_xs()
                    .child(if self.tool == Tool::Preview {
                        format!(
                            "Active elevation {:+.2}",
                            self.editor.plan.project.levels[level].metres()
                        )
                    } else {
                        coordinates
                    })
                    .child("m")
                    .child(format!("{:.0}%", camera.scale / INITIAL_SCALE * 100.0))
                    .child(self.path.display().to_string()),
            )
    }
}

fn paint_grid(window: &mut Window, bounds: Bounds<Pixels>, camera: Camera) {
    window.paint_quad(fill(bounds, rgb(0x14181e)));
    let origin = camera.origin(bounds);

    // Double or halve the world spacing as zoom changes to bound the grid line count.
    let step = camera.scale * 2.0_f32.powf((INITIAL_SCALE / camera.scale).log2().ceil());
    let first_x = f32::from(origin.x - bounds.left()).rem_euclid(step);
    let first_y = f32::from(origin.y - bounds.top()).rem_euclid(step);
    let vertical = |x| Bounds {
        origin: point(x, bounds.top()),
        size: size(px(1.0), bounds.size.height),
    };
    let horizontal = |y| Bounds {
        origin: point(bounds.left(), y),
        size: size(bounds.size.width, px(1.0)),
    };

    for column in 0..(f32::from(bounds.size.width) / step).ceil() as u32 {
        window.paint_quad(fill(
            vertical(bounds.left() + px(first_x + column as f32 * step)),
            rgb(0x29313b),
        ));
    }
    for row in 0..(f32::from(bounds.size.height) / step).ceil() as u32 {
        window.paint_quad(fill(
            horizontal(bounds.top() + px(first_y + row as f32 * step)),
            rgb(0x29313b),
        ));
    }
    if origin.x >= bounds.left() && origin.x < bounds.right() {
        window.paint_quad(fill(vertical(origin.x), rgb(0x619978)));
    }
    if origin.y >= bounds.top() && origin.y < bounds.bottom() {
        window.paint_quad(fill(horizontal(origin.y), rgb(0xac666a)));
    }
}

/// Grid units are decimetres. Endpoint attraction stays within eight screen pixels.
fn snap_point(p: [f32; 2], scale: f32, walls: &[Wall], axes: &[Grid], anchor: Option<XY>) -> XY {
    let constrain = |q| anchor.map_or(q, |a| Wall::orthogonal(a, q));
    let grid = constrain(p.map(|v| v.round().clamp(-100000., 100000.) as i32));
    let distance = |q: XY| (p[0] - q[0] as f32).hypot(p[1] - q[1] as f32);
    walls
        .iter()
        .flat_map(|w| [w.a, w.b])
        .filter(|&q| Some(q) != anchor && constrain(q) == q && distance(q) * scale <= 80.)
        .min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
        .unwrap_or_else(|| {
            let mut result = grid;
            for k in 0..2 {
                if anchor.is_some_and(|a| grid[k] == a[k]) {
                    continue;
                }
                let distance = |g: &Grid| (p[k] - g.coordinate as f32).abs();
                if let Some(near) = axes
                    .iter()
                    .filter(|g| g.axis() == k && distance(g) * scale <= 70.)
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                {
                    result[k] = near.coordinate;
                }
            }
            result
        })
}

#[test]
fn endpoint_attraction_respects_pixel_tolerance_and_axis_lock() {
    let w = [Wall::between([0, 0], [30, 40]).unwrap()];
    assert_eq!(snap_point([31., 39.], 32., &w, &[], None), [30, 40]);
    assert_eq!(snap_point([31., 39.], 128., &w, &[], None), [31, 39]);
    assert_eq!(snap_point([31., 39.], 32., &w, &[], Some([0, 0])), [0, 39]);
    assert_eq!(
        snap_point([31., 39.], 32., &w, &[], Some([30, 0])),
        [30, 40]
    );
}

#[test]
fn grid_attraction_respects_zoom_endpoint_priority_and_ortho() {
    let axes = [
        Grid {
            horizontal: false,
            number: 1,
            coordinate: 20,
        },
        Grid {
            horizontal: true,
            number: 1,
            coordinate: 40,
        },
    ];
    let p = [21., 39.];
    assert_eq!(snap_point(p, 32., &[], &axes, None), [20, 40]);
    assert_eq!(snap_point(p, 128., &[], &axes, None), [21, 39]);
    assert_eq!(snap_point(p, 32., &[], &axes, Some([22, 0])), [22, 40]);
    let w = [Wall::between([22, 39], [50, 39]).unwrap()];
    assert_eq!(snap_point(p, 32., &w, &axes, None), [22, 39]);
}
