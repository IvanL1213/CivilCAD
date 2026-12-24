use crate::dimensions::{Dimension, SnapTarget, WallReferences};
use crate::drawing::*;
use crate::elevation::{Direction, Elevation, Section};
use crate::grids::Grid;
use crate::model::{Editor, Opening, Project, Wall, XY};
use std::path::PathBuf;
use std::{cell::Cell, rc::Rc};

mod align;
mod constraints;
mod flight;
mod footings;
mod preselection;
mod reference;
mod roof;
mod section_box;
mod selection;
mod session;
mod structure;
mod underlay;
mod visibility;
use structure::Placement;
use underlay::Underlay;
const INITIAL_SCALE: f32 = 32.0;
const PICK_RADIUS: f32 = 3.;

#[derive(Clone, Copy)]
struct Camera {
    offset: Point,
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
    fn origin(self, bounds: Bounds) -> Point {
        bounds.center() + self.offset
    }

    fn zoom(&mut self, bounds: Bounds, anchor: Point, factor: f32) {
        let scale = (self.scale * factor).clamp(0.01, 4096.0);
        self.offset += (anchor - self.origin(bounds)) * (1.0 - scale / self.scale);
        self.scale = scale;
    }
}

#[derive(PartialEq, Clone, Copy)]
enum GapMode {
    Once,
    Lock,
    Equal,
}
#[derive(PartialEq, Clone, Copy)]
enum Tool {
    Stair,
    Roof,
    Column(Placement),
    Beam(Option<u64>),
    Footing,
    PadTransform {
        copy: bool,
    },
    PadBatch {
        grids: bool,
    },
    Select,
    Wall,
    Move,
    Copy,
    Resize,
    Align(Option<align::Line>),
    Trim(bool),
    Split,
    Join,
    Length,
    Spacing {
        dim: Dimension,
        moving: usize,
    },
    Equalize {
        dim: Dimension,
        moving: usize,
        mm: u32,
    },
    Offset {
        right: bool,
        openings: bool,
    },
    Place(Opening),
    Preview,
    Section(Direction),
    Rooms,
    Schedule,
    ColumnSchedule,
    Review,
    Measure,
    Chain {
        placing: bool,
    },
    Grid(bool, Option<Grid>),
}
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Column(usize),
    Beam(usize),
    Wall(usize),
    Footing(usize),
    Stair(u64),
    Roof(u64),
}
#[derive(Clone, Copy)]
enum Navigation {
    ResizeBox(crate::axon::SectionBox, usize, Point),
    RotateBox(crate::axon::SectionBox, Point),
    PendingPick(Point, selection::Mode),
    BoxPick(Point, Point, selection::Mode),
    Pan(Point),
    Orbit {
        start: crate::axon::Orientation,
        pivot: [f32; 3],
        anchor: Point,
    },
}
pub struct Viewport {
    ui: ribbon::Ribbon,
    camera: Camera,
    plan_camera: Option<Camera>,
    named_view: Option<u64>,
    section_box: Option<crate::axon::SectionBox>,
    box_handles: bool,
    projection_cache: std::cell::RefCell<Option<preselection::CachedView>>,
    cycle: Option<preselection::Cycle>,
    orientation: crate::axon::Orientation,
    orbit_target: Option<(usize, [f32; 3])>,
    isolate_floor: bool,
    visual_style: crate::axon::VisualStyle,
    visibility: visibility::Visibility,
    category_scope: bool,
    multi: selection::Ids,
    previous: selection::Ids,
    slab_selected: bool,
    stair_id: Option<u64>,
    stair_draft: crate::stairs::Stair,
    roof_id: Option<u64>,
    roof_draft: crate::roofs::Roof,
    pub direction: Option<Direction>,
    pub cut: Option<Section>,
    elevation_cache: std::cell::RefCell<Option<(Project, Rc<Elevation>)>>,
    bounds: Cell<Bounds>,
    cursor: Option<Point>,
    drag: Option<Navigation>,
    space_held: bool,
    ortho: bool,
    snaps: bool,
    step_mm: i32,
    pub editor: Editor,
    tool: Tool,
    underlay: Option<Underlay>,
    column_defaults: crate::columns::Column,
    beam_cutbacks: [i32; 2],
    pad_size: [u16; 3],
    pad_targets: Vec<bool>,
    chain_walls: bool,
    drawing_type: Option<usize>,
    schedule: crate::schedule::Options,

    distance_input: String,
    cache: std::cell::RefCell<crate::rooms::Cache>,
    pub room: Option<usize>,
    start: Option<SnapTarget>,
    pending: Option<Dimension>,
    wall_references: Option<WallReferences>,
    chain: crate::dimensions::Chain,
    path: PathBuf,
    downloads: Option<PathBuf>,
    pub usage: crate::usage::Usage,
    saved: Option<Project>,
    message: String,
    noticed: (String, std::time::Instant),
    exported: Option<PathBuf>,
    /// The project right after a deletion. Its Undo is offered only while nothing else changed.
    deleted: Option<Project>,
    closing: bool,
    after: session::After,
    untitled: bool,
}

impl Viewport {
    pub fn new() -> Self {
        let path = rune::extra_args()
            .first()
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::home_dir()
                    .unwrap_or_default()
                    .join("CivilCAD.json")
            });
        let mut viewport = Self::open(path);
        viewport.fit_plan();
        viewport
    }
    fn open(path: PathBuf) -> Self {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dxf"))
        {
            let mut target = path.with_extension("import.json");
            let mut n = 1;
            while target.exists() {
                target = path.with_extension(format!("import ({n}).json"));
                n += 1;
            }
            let mut viewport = Self::open(target);
            viewport.import_dxf(&path);
            return viewport;
        }
        let project = Project::load(&path);
        Self::with(path, project)
    }
    fn with(path: PathBuf, project: std::io::Result<Project>) -> Self {
        let mut editor = Editor::default();
        let (saved, message) = match project {
            Ok(project) => {
                editor.plan.project = project.clone();
                (Some(project), "Opened".into())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (Some(Project::default()), "New project".into())
            }
            Err(e) => (None, format!("Open failed · {e}")),
        };
        let mut viewport = Self {
            editor,
            path,
            usage: Default::default(),
            downloads: dirs::download_dir()
                .or_else(|| std::env::home_dir().map(|p| p.join("Downloads"))),
            saved,
            message,
            noticed: (String::new(), std::time::Instant::now()),
            exported: None,
            deleted: None,
            closing: false,
            after: Default::default(),
            untitled: false,
            start: None,
            pending: None,
            wall_references: None,
            chain: Default::default(),
            tool: Tool::Select,
            underlay: None,
            column_defaults: Default::default(),
            beam_cutbacks: [127; 2],
            pad_size: [1500, 1500, 450],
            pad_targets: vec![],
            chain_walls: true,
            drawing_type: None,
            schedule: Default::default(),

            distance_input: String::new(),
            cache: Default::default(),
            room: None,
            ui: Default::default(),
            camera: Camera::default(),
            plan_camera: None,
            named_view: None,
            section_box: None,
            box_handles: false,
            projection_cache: Default::default(),
            cycle: None,
            orientation: Default::default(),
            orbit_target: None,
            isolate_floor: false,
            visual_style: Default::default(),
            visibility: Default::default(),
            category_scope: false,
            multi: Default::default(),
            previous: Default::default(),
            slab_selected: false,
            stair_id: None,
            stair_draft: Default::default(),
            roof_id: None,
            roof_draft: Default::default(),
            direction: None,
            cut: None,
            elevation_cache: Default::default(),
            bounds: Cell::default(),
            cursor: None,
            drag: None,
            space_held: false,
            ortho: true,
            snaps: true,
            step_mm: 100,
        };
        if viewport.editor.plan.project.levels[0].reference.is_some() {
            viewport.fit_plan();
        }
        viewport
    }

    pub fn release_pointer(&mut self) {
        self.drag = None;
        self.space_held = false;
        self.cursor = None;
        self.cycle = None;
    }
    pub fn request_close(&mut self) -> bool {
        self.after = session::After::Close;
        if self.dirty() {
            self.message.clear();
            self.closing = true;
        }
        !self.closing
    }
    pub fn rooms(&self) -> Rc<Vec<crate::rooms::Room>> {
        self.cache.borrow_mut().get(self.editor.walls())
    }
    pub fn edit_dimension(&mut self, id: u64, action: &str) {
        self.chain = Default::default();
        self.pending = None;
        self.wall_references = None;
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
            let l = &mut p.project.levels[p.level];
            if action == "Flip"
                && let Some(mut d) = l.dimensions.iter().copied().find(|d| d.id == id)
            {
                d.offset = if d.offset == 0 { 1000 } else { -d.offset };
                l.place_dimension(d);
                return;
            }
            let dims = &mut l.dimensions;
            if action == "Release EQ" {
                l.equalities.retain(|g| !g.spans.contains(&id));
            } else if action == "Remove" {
                dims.retain(|d| d.id != id);
            } else if let Some(d) = dims.iter_mut().find(|d| d.id == id) {
                match action {
                    "Lock" if d.lockable(&l.walls) => d.locked_squared = d.squared(&l.walls),
                    "Unlock" => d.locked_squared = None,
                    "Detach" if d.locked_squared.is_none() => {
                        for anchor in &mut d.anchors {
                            if matches!(anchor, crate::dimensions::Anchor::Midpoint { .. })
                                && let Some(p) = anchor.resolve(&l.walls)
                            {
                                *anchor = crate::dimensions::Anchor::Fixed(p);
                            }
                        }
                    }
                    _ => (),
                }
            }
        });
    }
    pub fn measuring(&self) -> bool {
        self.tool == Tool::Measure
    }
    pub fn viewing_rooms(&self) -> bool {
        self.tool == Tool::Rooms
    }
    fn export(&self, file: &str) -> std::io::Result<PathBuf> {
        use std::io::{Error, ErrorKind, Write};
        let dir = self
            .downloads
            .as_ref()
            .ok_or_else(|| Error::other("Downloads folder unavailable"))?;
        let project = &self.editor.plan.project;
        let level = self.editor.plan.level;
        let data = match file {
            "sheet-set.pdf" => {
                let set = self
                    .active_set()
                    .filter(|set| !set.pages.is_empty())
                    .ok_or_else(|| Error::other("Choose a non-empty sheet set"))?;
                if let Some(rule) = &set.file_rule {
                    return crate::sheets::sets::naming::export(
                        project, set, rule, &self.path, dir,
                    );
                }
                crate::sheets::sets::pdf(project, set)
            }
            "views-3d.pdf" => {
                let views = self.print_views();
                if views.is_empty() {
                    return Err(Error::other("Select at least one saved 3D view"));
                }
                crate::sheets::axon::saved(project, &views)
            }
            "view-3d.pdf" | "window-3d.pdf" => {
                if !self.in_axon() {
                    return Err(Error::other("Open a 3D view first"));
                }
                let geometry = self.projection();
                let window = if file == "window-3d.pdf" {
                    let area = self.visible();
                    if area.size.width <= 0. || area.size.height <= 0. {
                        return Err(Error::other("3D window is empty"));
                    }
                    let origin = self.camera.origin(self.bounds.get());
                    let at = |p: Point| (p - origin) / self.camera.scale;
                    Some((at(area.origin), at(point(area.right(), area.bottom()))))
                } else {
                    None
                };
                let title = project
                    .views
                    .iter()
                    .find(|v| Some(v.id) == self.named_view)
                    .map_or("Current 3D view", |v| v.name.as_str());
                crate::sheets::axon::Sheet {
                    metadata: &project.metadata,
                    title,
                    projection: &geometry,
                    view: self.axon_view(),
                    level,
                    style: self.visual_style,
                    window,
                }
                .pdf()
            }
            "section.pdf" => {
                crate::sheets::section(project, self.cut.ok_or(ErrorKind::InvalidInput)?)
            }
            "room-view.pdf" => crate::sheets::room_schedule(project, &self.options(), level),
            "sections.pdf" => crate::sheets::sections(project),
            "elevations.pdf" => crate::sheets::elevations(project),
            "plan.dxf" => crate::sheets::plan_dxf(project, level)?,
            "plans.pdf" => crate::sheets::pdf(project),
            "dimensions.csv" => crate::dimensions::schedule(project).into_bytes(),
            "slabs.csv" => project.slab_schedule().into_bytes(),
            "room-view.csv" => {
                crate::schedule::csv(project, &self.options().rows(project, level)).into_bytes()
            }
            "rooms.csv" => crate::rooms::schedule(project).into_bytes(),
            "materials.csv" => project.material_schedule().into_bytes(),
            "openings.csv" => project.opening_schedule().into_bytes(),
            "issues.csv" => project.review_csv().into_bytes(),
            "model.ifc" => crate::ifc::export(project, &self.path).into_bytes(),
            "footings.csv" => project.footing_schedule().into_bytes(),
            "beams.csv" => project.beam_schedule().into_bytes(),
            "columns.csv" => project.column_schedule().into_bytes(),
            "walls.csv" => project.schedule().into_bytes(),
            _ => return Err(ErrorKind::InvalidInput.into()),
        };
        std::fs::create_dir_all(dir)?;
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let (kind, ext) = file.rsplit_once('.').ok_or(ErrorKind::InvalidInput)?;
        let mut n = 0u64;
        loop {
            let suffix = if n == 0 {
                String::new()
            } else {
                format!(" ({n})")
            };
            let path = dir.join(format!("{stem}.{kind}{suffix}.{ext}"));
            let mut out = match std::fs::File::create_new(&path) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    n += 1;
                    continue;
                }
                result => result?,
            };
            if let Err(e) = out.write_all(&data) {
                drop(out);
                let _ = std::fs::remove_file(&path);
                return Err(e);
            }
            return Ok(path);
        }
    }
    pub fn switch_floor(&mut self) {
        if self.tool != Tool::Preview {
            self.cancel();
        } else {
            self.clear_3d_selection();
        }
    }
    fn elevation(&self) -> Option<Rc<Elevation>> {
        let direction = self.direction.or(self.cut.map(|c| c.side))?;
        let project = &self.editor.plan.project;
        if let Some((built, scene)) = &*self.elevation_cache.borrow()
            && built == project
        {
            return Some(scene.clone());
        }
        let scene = Rc::new(match self.cut {
            Some(cut) => Elevation::section(project, cut),
            None => Elevation::new(project, direction),
        });
        *self.elevation_cache.borrow_mut() = Some((project.clone(), scene.clone()));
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
    fn fit_plan(&mut self) {
        let p = &self.editor.plan;
        let Some((lo, hi)) =
            crate::sheets::plan_bounds(&p.project, p.level, self.reference_level())
        else {
            self.camera = Camera::default();
            return;
        };
        // Startup imports precede the first canvas layout.
        let mut size = self.visible().size;
        if size.width <= 0. || size.height <= 0. {
            size = crate::drawing::size(1000., 550.);
        }
        let scale = (size.width / (hi[0] - lo[0]).max(1.) as f32)
            .min(size.height / (hi[1] - lo[1]).max(1.) as f32);
        let scale = (scale * 0.82).clamp(0.01, 256.);
        self.camera = self.framed(
            scale,
            point(-(lo[0] + hi[0]) as f32, (lo[1] + hi[1]) as f32) * (scale / 2.),
        );
    }
    fn selected_id(&self) -> Option<u64> {
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        p.column
            .map(|i| l.columns[i].id)
            .or_else(|| p.beam.map(|i| l.beams[i].id))
            .or_else(|| p.footing.map(|i| l.footings[i].id))
            .or_else(|| p.selected.map(|i| l.walls[i].id))
            .or_else(|| self.selected_stair().map(|(s, _)| s.id))
            .or_else(|| self.selected_roof().map(|r| r.id))
            .or_else(|| l.slab.as_ref().filter(|_| self.slab_selected).map(|s| s.id))
    }
    fn clear_3d_selection(&mut self) {
        let was_isolated = self.visibility.isolated.take().is_some();
        self.category_scope = false;
        self.clear_instances();
        if was_isolated {
            self.fit_preview();
        }
    }
    fn clear_instances(&mut self) {
        if self.tool == Tool::Preview {
            let ids = self.selected_ids();
            if !ids.is_empty() {
                self.previous = ids;
            }
        }
        self.multi.clear();
        self.cycle = None;
        self.slab_selected = false;
        self.stair_id = None;
        self.roof_id = None;
        self.orbit_target = None;
        let p = &mut self.editor.plan;
        p.selected = None;
        p.column = None;
        p.beam = None;
        p.footing = None;
    }
    fn pick_3d(&mut self, at: Point, mode: selection::Mode) {
        let hit = self.candidate_3d(&self.projection(), at, 0).map(|c| c.hit);
        self.combine_selection(mode, hit.into_iter().map(|(_, id)| id).collect());
        self.cycle = None;
    }
    fn select_instance(&mut self, level: usize, id: u64) {
        let p = &mut self.editor.plan;
        p.level = level;
        let l = &p.project.levels[level];
        self.stair_id = l.stairs.iter().find(|s| s.id == id).map(|s| s.id);
        self.roof_id = l.roofs.iter().find(|r| r.id == id).map(|r| r.id);
        self.slab_selected = l.slab.as_ref().is_some_and(|s| s.id == id);
        p.column = l.columns.iter().position(|c| c.id == id);
        p.beam = l.beams.iter().position(|b| b.id == id);
        p.footing = l.footings.iter().position(|f| f.id == id);
        p.selected = l.walls.iter().position(|w| w.id == id);
    }
    fn zoom_to_selection(&mut self) {
        if self.tool != Tool::Preview || self.direction.is_some() || self.cut.is_some() {
            return;
        }
        self.frame_ids(&self.selected_ids());
    }

    fn show_in_plan(&mut self) {
        self.named_view = None;
        self.section_box = None;
        self.visibility = Default::default();
        self.category_scope = false;
        if let Some(camera) = self.plan_camera.take() {
            self.camera = camera;
        }
        if let Some([x, y, _]) = crate::axon::selection_center(&self.editor.plan).or_else(|| {
            (self.selected_roof().is_some() || self.selected_stair().is_some())
                .then(|| crate::axon::set_center(&self.editor.plan.project, &self.selected_ids()))
        }) {
            let scale = self.camera.scale;
            self.camera = self.framed(scale, point(-x, y) * scale);
        }
        self.slab_selected = false;
        self.orbit_target = None;
        self.drag = None;
        self.tool = Tool::Select;
    }
    fn begin_orbit(&mut self) {
        self.cycle = None;
        if self.orientation.is_bottom() {
            self.drag = Some(Navigation::Pan(self.camera.offset));
            return;
        }
        let view = self.axon_view();
        let pivot = crate::axon::selection_center(&self.editor.plan)
            .or_else(|| {
                (!self.multi.is_empty()
                    || self.slab_selected
                    || self.stair_id.is_some()
                    || self.roof_id.is_some())
                .then(|| crate::axon::set_center(&self.editor.plan.project, &self.selected_ids()))
            })
            .map(|c| (self.editor.plan.level, c))
            .or(self.orbit_target)
            .filter(|(level, _)| view.only.is_none_or(|i| i == *level))
            .map(|(_, p)| p)
            .unwrap_or_else(|| {
                if self.visibility.active() {
                    crate::axon::set_center(&self.editor.plan.project, &self.projection().all_ids())
                } else {
                    crate::axon::model_center(&self.editor.plan.project, view.only)
                }
            });
        let pivot = self.section_box.map_or(pivot, |b| b.center());
        self.drag = Some(Navigation::Orbit {
            start: self.orientation,
            pivot,
            anchor: self.camera.offset + self.orientation.screen(pivot) * self.camera.scale,
        });
    }
    fn navigate(&mut self, dx: f32, dy: f32) {
        if let Some(Navigation::PendingPick(start, mode)) = self.drag
            && dx.hypot(dy) > PICK_RADIUS
        {
            if matches!(mode, selection::Mode::Replace) {
                self.begin_orbit();
            } else {
                self.drag = Some(Navigation::BoxPick(start, start, mode));
            }
        }
        match self.drag {
            Some(Navigation::RotateBox(section, start)) => {
                self.rotate_box(section, start, point(dx, dy))
            }
            Some(Navigation::ResizeBox(section, i, axis)) => {
                self.resize_box(section, i, axis, point(dx, dy))
            }
            Some(Navigation::PendingPick(..)) => {}
            Some(Navigation::BoxPick(start, _, mode)) => {
                self.drag = Some(Navigation::BoxPick(start, start + point(dx, dy), mode))
            }
            Some(Navigation::Pan(start)) => self.camera.offset = start + point(dx, dy),
            Some(Navigation::Orbit {
                start,
                pivot,
                anchor,
            }) => {
                self.orientation = start.orbit(dx, dy);
                self.camera.offset = anchor - self.orientation.screen(pivot) * self.camera.scale;
            }
            None => {}
        }
    }
    fn axon_view(&self) -> crate::axon::View {
        crate::axon::View {
            orientation: self.orientation,
            section: self.section_box,
            only: self.isolate_floor.then_some(self.editor.plan.level),
        }
    }
    pub fn fit_preview(&mut self) {
        if self.tool != Tool::Preview {
            return;
        }
        if let Some(scene) = self.elevation() {
            let size = self.visible().size;
            let [x, z] = scene.min;
            let [right, top] = scene.max;
            let extra = scene
                .names
                .iter()
                .map(|n| n.len().saturating_sub(2))
                .max()
                .unwrap_or(0) as f32
                * 10.;
            let scale = ((size.width - 164. - extra).max(10.) / (right - x).max(0.01))
                .min((size.height - 100.).max(10.) / (top - z).max(0.01))
                .clamp(0.001, 256.);
            self.camera = self.framed(
                scale,
                point(
                    -46. - extra / 2. - (x + right) * scale / 2.,
                    (z + top) * scale / 2.,
                ),
            );
            return;
        }
        if self.visibility.active() && self.section_box.is_none() {
            let ids = self.projection().all_ids();
            if !ids.is_empty() {
                self.frame_ids(&ids);
            } else {
                self.camera = Camera::default();
            }
            return;
        }
        let Some((min, max)) = self
            .section_box
            .map(|s| self.box_bounds(s))
            .or_else(|| crate::axon::extents(&self.editor.plan.project, self.axon_view()))
        else {
            self.camera = Camera::default();
            return;
        };
        let size = self.visible().size;
        let scale = (size.width / (max[0] - min[0])).min(size.height / (max[1] - min[1]));
        let scale = (scale * 0.82).clamp(0.01, 256.);
        self.camera = self.framed(
            scale,
            point(min[0] + max[0], min[1] + max[1]) * (-scale / 2.),
        );
    }
    pub fn cancel(&mut self) {
        self.editor.lock_conflict = false;
        self.editor.dimension_error = None;
        if matches!(self.tool, Tool::Align(_)) {
            self.message.clear();
        }
        self.named_view = None;
        self.section_box = None;
        self.visibility = Default::default();
        self.drag = None;
        self.clear_3d_selection();
        self.direction = None;
        self.cut = None;
        *self.elevation_cache.borrow_mut() = None;
        if let Some(camera) = self.plan_camera.take() {
            self.camera = camera;
        }
        self.tool = Tool::Select;
        self.room = None;
        self.pad_targets.clear();
        self.chain = Default::default();
        self.pending = None;
        self.wall_references = None;
        self.start = None;
    }
    fn world(&self, at: Point) -> [f32; 2] {
        let d = (at - self.camera.origin(self.bounds.get())) * (1000. / self.camera.scale);
        [d.x, -d.y]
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
    fn grid_cursor(&self, at: Point) -> Option<Grid> {
        let Tool::Grid(horizontal, moving) = self.tool else {
            return None;
        };
        let next = moving.unwrap_or_else(|| self.editor.plan.project.next_grid(horizontal));
        Some(next.at(self.snap(at)))
    }
    fn snap(&self, at: Point) -> XY {
        self.snap_target(at).point
    }
    fn snap_target(&self, at: Point) -> SnapTarget {
        let anchor = match self.tool {
            Tool::Wall | Tool::Stair => self.start.map(|s| s.point),
            Tool::Chain { .. } => self.chain.anchor(),
            Tool::Measure if self.pending.is_none() => self.start.map(|s| s.point),
            Tool::Resize => self.editor.plan.selected.map(|i| self.editor.walls()[i].a),
            _ => None,
        };
        let p = &self.editor.plan;
        let floor = &p.project.levels[p.level];
        let reference = self.reference_level().map(|i| &p.project.levels[i]);
        let floors = std::iter::once(floor).chain(reference);
        let use_midpoints = matches!(
            self.tool,
            Tool::Wall | Tool::Resize | Tool::Move | Tool::Copy | Tool::Chain { placing: false }
        ) || (self.tool == Tool::Measure && self.pending.is_none());
        let midpoints = floors
            .clone()
            .flat_map(|f| &f.walls)
            .filter_map(SnapTarget::midpoint);
        let targets = floors
            .flat_map(|floor| {
                floor
                    .walls
                    .iter()
                    .flat_map(|w| [w.a, w.b])
                    .chain(floor.columns.iter().map(|c| c.center))
                    .chain(floor.footings.iter().map(|f| f.center))
            })
            .chain(
                floor
                    .reference
                    .iter()
                    .flat_map(|r| r.layers.values())
                    .flat_map(|l| l.lines.iter().flatten().copied()),
            )
            .map(SnapTarget::new)
            .chain(midpoints.take(if use_midpoints { usize::MAX } else { 0 }));
        snap_point(
            self.world(at),
            self.camera.scale,
            targets.take(if self.snaps { usize::MAX } else { 0 }),
            if !self.snaps || self.grid_mode().is_some() {
                &[]
            } else {
                &self.editor.plan.project.grids
            },
            anchor.filter(|_| self.ortho),
            self.step_mm,
        )
    }
    fn preview(&self, end: XY) -> Option<Wall> {
        let selected = || self.editor.walls().get(self.editor.plan.selected?);
        match self.tool {
            Tool::Wall => {
                self.editor
                    .plan
                    .project
                    .new_wall(self.start?.point, end, self.drawing_type)
            }
            Tool::Move | Tool::Copy => selected()?.relocated(end),
            Tool::Resize => selected()?.resized(end),
            _ => None,
        }
    }
    pub fn placing(&self, kind: Opening) -> bool {
        self.tool == Tool::Place(kind)
    }
    /// The opening a click would place, on whichever wall is nearest the pointer.
    fn candidate(&self, at: Point) -> Option<(usize, Opening, i32, bool)> {
        let Tool::Place(kind) = self.tool else {
            return None;
        };
        let pos = self.world(at);
        let (index, w) = self
            .editor
            .walls()
            .iter()
            .enumerate()
            .filter(|(_, w)| w.distance(pos) <= w.width as f32 / 2. + 10000. / self.camera.scale)
            .min_by(|(_, a), (_, b)| a.distance(pos).total_cmp(&b.distance(pos)))?;
        let offset = w.offset_at(pos, self.step_mm);
        let valid = w.fits(&crate::model::Insert::new(0, kind, offset));
        Some((index, kind, offset, valid))
    }
    fn split_candidate(&self, at: Point) -> Result<XY, &'static str> {
        let wall = &self.editor.walls()[self.editor.plan.selected.ok_or("Select a wall")?];
        let pos = self.world(at);
        if wall.distance(pos) > wall.width as f32 / 2. + 8000. / self.camera.scale {
            return Err("Pick a point on the selected wall");
        }
        if self.editor.plan.project.levels[self.editor.plan.level].references_midpoint(wall.id) {
            return Err("Detach midpoint dimensions before splitting");
        }
        wall.split_point(pos)
    }
    fn target_candidate(&self, at: Point) -> Option<(usize, Result<Wall, &'static str>)> {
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
                *i != selected && w.distance(pos) <= w.width as f32 / 2. + 6000. / self.camera.scale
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
    /// The plan element a click would select. Hover feedback uses the same answer.
    fn pick(&self, at: Point) -> Option<Pick> {
        let pos = self.world(at);
        let scale = self.camera.scale;
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        if let Some(i) = l
            .columns
            .iter()
            .rposition(|c| c.contains(pos, 3000. / scale))
        {
            return Some(Pick::Column(i));
        }
        if let Some(i) = l
            .beams
            .iter()
            .rposition(|b| b.span(l).is_some_and(|s| s.contains(pos, 3000. / scale)))
        {
            return Some(Pick::Beam(i));
        }
        if let Some(i) = l
            .walls
            .iter()
            .rposition(|w| w.distance(pos) <= w.width as f32 / 2. + 5000. / scale)
        {
            return Some(Pick::Wall(i));
        }
        if let Some(i) = l.footings.iter().rposition(|f| f.contains(pos)) {
            return Some(Pick::Footing(i));
        }
        if let Some((s, _)) = p.project.flights(p.level).find(|(s, g)| s.hit(pos, *g)) {
            return Some(Pick::Stair(s.id));
        }
        l.roofs
            .iter()
            .rev()
            .find(|r| r.hit(pos, 6. / scale))
            .map(|r| Pick::Roof(r.id))
    }
    /// The element under the pointer while the Select tool is idle.
    fn hovered(&self) -> Option<Pick> {
        let at = self.cursor.filter(|at| self.bounds.get().contains(at))?;
        (self.tool == Tool::Select && self.drag.is_none() && !self.space_held)
            .then(|| self.pick(at))
            .flatten()
    }
    fn idle_hint(&self) -> String {
        let p = &self.editor.plan;
        let l = &p.project.levels[p.level];
        let name = self.hovered().map(|pick| match pick {
            Pick::Column(i) => format!("Column C{}", l.columns[i].id),
            Pick::Beam(i) => format!("Beam B{}", l.beams[i].id),
            Pick::Wall(i) => format!("Wall {}", l.walls[i].id),
            Pick::Footing(i) => format!("Footing F{}", l.footings[i].id),
            Pick::Stair(id) => format!("Stair ST{id}"),
            Pick::Roof(id) => format!("Roof R{id}"),
        });
        if let Some(name) = name {
            format!("{name}   ·   Click to select")
        } else if self.selected_id().is_some() {
            "Edit in Properties   ·   Delete to remove   ·   Esc to deselect".into()
        } else if self.blank() {
            "Pick a tool above to start drawing".into()
        } else {
            "Click an element to select it   ·   Middle drag to pan   ·   Scroll to zoom".into()
        }
    }
    /// Nothing has been drawn or imported anywhere in the project.
    fn blank(&self) -> bool {
        let project = &self.editor.plan.project;
        project.grids.is_empty()
            && project.levels.iter().all(|l| l.reference.is_none())
            && project.element_ids().is_empty()
    }
    fn click(&mut self, at: Point) {
        let target = self.snap_target(at);
        let end = target.point;
        match self.tool {
            Tool::Stair => self.stair_click(target),
            Tool::Roof => {
                if let Some(a) = self.start {
                    self.finish_roof(self.roof_draft.between(a.point, end));
                } else {
                    self.start = Some(target);
                }
            }
            Tool::Align(reference) => self.align_click(at, reference),
            Tool::PadBatch { grids } => self.toggle_pad_target(at, grids),
            Tool::PadTransform { copy } => self.commit_pad_transform(end, copy),
            Tool::Footing => self.place_pads(vec![end]),
            Tool::Beam(start) => self.beam_click(at, start),
            Tool::Column(mode) => self.commit_column(end, mode),
            Tool::Preview => {}
            Tool::Grid(horizontal, moving) => {
                if let Some(g) = self.grid_cursor(at) {
                    let mut placed = false;
                    self.editor.edit(|p| placed = p.project.place_grid(g));
                    if placed && moving.is_some() {
                        self.begin_grid(horizontal, None);
                        self.message = format!("Moved grid {}", g.label());
                    } else if !placed && moving.is_some() {
                        self.message =
                            "Grid move blocked · Check occupied axes and locked elements".into();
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
            Tool::Chain { placing: false } => self.chain.push(target),
            Tool::Chain { placing: true } => {
                let segments = self.chain.segments(self.editor.walls(), None, Some(end));
                self.editor.edit(|p| {
                    for d in segments {
                        p.project.add_dimension(p.level, d);
                    }
                });
                self.chain = Default::default();
                self.tool = Tool::Chain { placing: false };
            }
            Tool::Measure => {
                if let Some(dim) = self.pending.take() {
                    let dim = dim.placed(self.editor.walls(), end);
                    let mode = self.wall_references.take().unwrap_or_default();
                    self.editor.edit(|p| {
                        if dim.id == 0 {
                            for span in dim.wall_segments(&p.project.levels[p.level].walls, mode) {
                                p.project.add_dimension(p.level, span);
                            }
                        } else {
                            p.project.levels[p.level].place_dimension(dim);
                        }
                    });
                    self.start = None;
                } else if let Some(a) = self.start {
                    self.pending = Dimension::measured(self.editor.walls(), [a, target]);
                } else {
                    self.start = Some(target);
                }
            }
            Tool::Rooms => {
                let pos = self.world(at);
                self.room = self.rooms().iter().position(|r| r.includes(pos));
            }

            Tool::Place(_) => {
                if let Some((i, kind, offset, true)) = self.candidate(at) {
                    self.editor.edit(|p| {
                        p.project.place(p.level, i, kind, offset);
                        if p.selected.is_some() {
                            p.selected = Some(i);
                        }
                    });
                }
            }
            Tool::Select => {
                let grids = self.lock_badges();
                if let Some((d, _)) = self
                    .dimension_badges(&grids)
                    .into_iter()
                    .find(|(_, b)| b.contains(&at))
                {
                    self.edit_dimension(
                        d.id,
                        if d.locked_squared.is_some() {
                            "Unlock"
                        } else {
                            "Lock"
                        },
                    );
                    return;
                }
                if let Some(b) = grids.iter().find(|b| b.bounds.contains(&at)) {
                    self.select_instance(self.editor.plan.level, b.lock.target);
                    return;
                }
                if let Some(d) = self.dimension_at(at) {
                    if d.locked_squared.is_none() {
                        if let Some(i) = d.wall_index(self.editor.walls()) {
                            self.begin_length(i);
                        } else {
                            self.begin_spacing(d, usize::from(d.anchors[1].host().is_some()));
                        }
                    }
                    return;
                }
                let pick = self.pick(at);
                self.stair_id = None;
                self.roof_id = None;
                let p = &mut self.editor.plan;
                (p.column, p.beam, p.selected, p.footing) = (None, None, None, None);
                match pick {
                    Some(Pick::Column(i)) => p.column = Some(i),
                    Some(Pick::Beam(i)) => p.beam = Some(i),
                    Some(Pick::Wall(i)) => p.selected = Some(i),
                    Some(Pick::Footing(i)) => p.footing = Some(i),
                    Some(Pick::Stair(id)) => self.stair_id = Some(id),
                    Some(Pick::Roof(id)) => self.roof_id = Some(id),
                    None => {}
                }
            }

            Tool::Wall if self.start.is_none() => self.start = Some(target),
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
                        self.start = self.chain_walls.then_some(target)
                    } else {
                        self.tool = Tool::Select
                    }
                }
            }
        }
    }
    fn begin_spacing(&mut self, dim: Dimension, moving: usize) {
        if dim.locked_squared.is_some() || dim.anchors[moving].host().is_none() {
            return;
        }
        self.cancel();
        self.distance_input.clear();
        if let Some(i) = self.editor.plan.project.levels[self.editor.plan.level]
            .dimensions
            .iter()
            .position(|d| d.id == dim.id)
        {
            self.ui.annotation_index = i;
        }
        self.change_side(dim, moving);
    }
    fn change_side(&mut self, dim: Dimension, moving: usize) {
        if let Some(id) = dim.anchors[moving].host() {
            self.select_instance(self.editor.plan.level, id);
            self.tool = Tool::Spacing { dim, moving };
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
    fn apply_equal_gaps(&mut self, mode: GapMode) {
        let Tool::Equalize { dim, .. } = self.tool else {
            return;
        };
        let plan = &self.editor.plan;
        let Some(preview) = plan.project.equal_gaps(plan.level, dim) else {
            return;
        };
        self.editor.edit(|p| {
            let l = &mut p.project.levels[p.level];
            l.walls = preview.walls;
            if mode == GapMode::Equal {
                let mut group = crate::dimensions::Equality {
                    spans: preview.ids,
                    display: Default::default(),
                    witnesses: Default::default(),
                    formula: None,
                    anchor: 0,
                };
                if let Some(refs) = group.references(l) {
                    group.anchor = refs.iter().position(|a| a.host().is_none()).unwrap_or(0);
                    l.equalities.push(group);
                }
            } else if mode == GapMode::Lock {
                for d in &mut l.dimensions {
                    if preview.ids.contains(&d.id) {
                        d.locked_squared = d.squared(&l.walls);
                    }
                }
            }
        });
        self.tool = Tool::Select;
    }
    fn typed_walls(&self) -> Result<Vec<Wall>, String> {
        let p = &self.editor.plan;
        if let Tool::Equalize { dim, .. } = self.tool {
            return p
                .project
                .equal_gaps(p.level, dim)
                .map(|preview| preview.walls)
                .ok_or_else(|| "Cannot equalize this chain".into());
        }
        let mm = self
            .distance_input
            .parse::<u32>()
            .map_err(|_| "Type whole millimetres")?;
        let mm = match self.tool {
            Tool::Spacing { dim, .. } if dim.half_wall() => mm
                .checked_mul(2)
                .ok_or("Half length outside model limits")?,
            Tool::Spacing { dim, moving } => {
                return p.project.spacing_preview(p.level, dim, moving, mm);
            }
            _ => mm,
        };
        let floor = &p.project.levels[p.level];
        let walls = floor.length_preview(p.selected.ok_or("Select a wall")?, mm)?;
        if !p.project.locks.is_empty()
            || !floor.equalities.is_empty()
            || floor.dimensions.iter().any(|d| d.locked_squared.is_some())
        {
            let mut preview = p.project.clone();
            preview.levels[p.level].walls = walls;
            preview.resolve_dimensions(&p.project)?;
            if !preview.valid_locks() {
                return Err("Unlock the grid in Properties first".into());
            }
            Ok(std::mem::take(&mut preview.levels[p.level].walls))
        } else {
            Ok(walls)
        }
    }
    fn key_down(&mut self, key: &str) {
        if let Tool::Equalize { dim, moving, .. } = self.tool {
            match key {
                "enter" | "return" => self.apply_equal_gaps(GapMode::Once),
                "backspace" => {
                    self.tool = Tool::Spacing { dim, moving };
                }
                "escape" => self.cancel(),
                _ => {}
            }
            return;
        }
        if !matches!(
            self.tool,
            Tool::Length | Tool::Spacing { .. } | Tool::Offset { .. }
        ) {
            self.command(key);
            return;
        }
        match key {
            "f" => {
                if let Tool::Spacing { dim, moving } = self.tool
                    && !dim.half_wall()
                    && self.editor.plan.project.levels[self.editor.plan.level]
                        .equality(dim.id)
                        .is_none()
                {
                    self.change_side(dim, 1 - moving);
                }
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
    fn run(&mut self, key: &str) {
        if key == "import-dxf" {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("DXF drawing", &["dxf"])
                .pick_file()
            {
                self.import_dxf(&path);
            }
            return;
        }
        if key == "remove-dxf" {
            self.editor
                .edit(|p| p.project.levels[p.level].reference = None);
            self.message = "DXF reference removed".into();
            return;
        }
        if self.tool == Tool::Preview
            && key == "escape"
            && self.visibility.active()
            && self.selected_ids().is_empty()
        {
            self.reset_visibility();
            return;
        }
        if self.tool == Tool::Preview
            && matches!(key, "delete" | "backspace")
            && self.visibility.isolated.take().is_some()
        {
            self.fit_preview();
        }
        if !self.multi.is_empty() {
            match key {
                "escape" => {
                    self.drag = None;
                    self.clear_3d_selection();
                    return;
                }
                "delete" | "backspace" => {
                    self.delete_selection();
                    return;
                }
                _ => {}
            }
        }
        if matches!(key, "delete" | "backspace")
            && let Some((s, _)) = self.selected_stair()
        {
            self.editor
                .edit(|p| p.project.levels[p.level].stairs.retain(|f| f.id != s.id));
            self.clear_3d_selection();
            return;
        }
        if matches!(key, "delete" | "backspace")
            && let Some(r) = self.selected_roof()
        {
            self.editor.edit(|p| {
                p.project.levels[p.level]
                    .roofs
                    .retain(|roof| roof.id != r.id)
            });
            self.clear_3d_selection();
            return;
        }
        if self.tool == Tool::Preview && self.selected_id().is_some() {
            if self.slab_selected && matches!(key, "delete" | "backspace") {
                self.editor.edit(|p| p.project.levels[p.level].slab = None);
                self.clear_3d_selection();
                return;
            }
            if key == "escape" {
                self.clear_3d_selection();
                return;
            }
            // Point-driven tools consume plan coordinates. Restore that camera
            // before handing them the selected instance.
            if (self.editor.plan.selected.is_some()
                && matches!(
                    key,
                    "m" | "c" | "r" | "p" | "j" | "x" | "t" | "door" | "window"
                ))
                || (self.editor.plan.column.is_some() || self.editor.plan.footing.is_some())
                    && matches!(key, "m" | "c")
            {
                self.show_in_plan();
            }
        }
        if matches!(
            self.tool,
            Tool::Length | Tool::Spacing { .. } | Tool::Equalize { .. } | Tool::Offset { .. }
        ) {
            self.tool = Tool::Select;
        }

        if let Some(pad) = self.selected_pad()
            && matches!(key, "m" | "c")
        {
            if key == "m" && pad.host.is_some() {
                self.message = "Move the linked column or detach the footing first".into();
                return;
            }
            self.tool = Tool::PadTransform { copy: key == "c" };
            return;
        }
        if self.editor.plan.footing.is_some() && matches!(key, "delete" | "backspace") {
            self.editor.edit(|p| {
                p.project.levels[p.level]
                    .footings
                    .remove(p.footing.take().unwrap());
            });
            if self.tool != Tool::Preview {
                self.tool = Tool::Select;
            }
            return;
        }
        if self.editor.plan.beam.is_some() && matches!(key, "delete" | "backspace") {
            self.editor.edit(|p| {
                p.project.levels[p.level]
                    .beams
                    .remove(p.beam.take().unwrap());
            });
            if self.tool != Tool::Preview {
                self.tool = Tool::Select;
            }
            return;
        }
        if self.editor.plan.column.is_some() {
            match key {
                "delete" | "backspace" => {
                    self.editor.edit(|p| {
                        let floor = &mut p.project.levels[p.level];
                        floor.remove_column(p.column.take().unwrap());
                    });
                    if self.tool != Tool::Preview {
                        self.tool = Tool::Select;
                    }
                    return;
                }
                "m" | "c" => {
                    self.tool = Tool::Column(if key == "m" {
                        Placement::Move
                    } else {
                        Placement::Copy
                    });
                    return;
                }
                "r" => {
                    self.change_column(|c| std::mem::swap(&mut c.width, &mut c.depth));
                    return;
                }
                _ => {}
            }
        }
        if key == "backspace"
            && let Tool::Chain { placing } = self.tool
        {
            if !placing {
                self.chain.pop();
            }
            self.tool = Tool::Chain { placing: false };
            return;
        }
        if key == "delete" || key == "backspace" {
            if self.editor.plan.selected.is_none() {
                return;
            }
            if self.tool != Tool::Preview {
                self.tool = Tool::Select;
            }
        }
        if key == "t" && self.tool == Tool::Wall {
            let next = self.drawing_type.map_or(0, |k| k + 1);
            self.drawing_type = (next < self.editor.plan.project.wall_types.len()).then_some(next);
            return;
        }
        match key {
            "stair" => {
                self.cancel();
                self.message.clear();
                self.stair_draft.id = 0;
                self.tool = Tool::Stair;
            }
            "roof" => self.start_roof(),
            "a" => {
                self.cancel();
                self.tool = Tool::Align(None);
                self.message.clear();
            }
            "b" => {
                self.cancel();
                self.tool = Tool::Beam(None);
                self.ui.show_structure();
            }
            "enter" if matches!(self.tool, Tool::PadBatch { .. }) => self.finish_pads(),
            "footing" => {
                self.cancel();
                self.tool = Tool::Footing;
                self.ui.show_structure();
            }
            "k" => {
                self.cancel();
                self.tool = Tool::Column(Placement::New);
                self.ui.show_structure();
            }
            "g" => {
                if self.grid_mode().is_some() {
                    self.cancel();
                } else {
                    self.begin_grid(false, None);
                }
            }
            "r" if self.grid_mode().is_some() => self.begin_grid(!self.grid_mode().unwrap(), None),
            "chain" => {
                self.cancel();
                self.tool = Tool::Chain { placing: false };
            }
            "enter" | "return"
                if matches!(self.tool, Tool::Chain { .. }) && self.chain.len() >= 2 =>
            {
                self.tool = Tool::Chain { placing: true };
            }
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
                    let openings = !self.editor.walls()[i].inserts.is_empty();
                    self.cancel();
                    self.wall_references = openings.then_some(WallReferences::Overall);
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
            "door" | "window" => {
                // Any wall can host an opening, so no selection is needed first.
                if self.editor.plan.selected.is_none() && !matches!(self.tool, Tool::Place(_)) {
                    self.cancel();
                }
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
            "footings" | "issues" | "ifc" | "dxf" | "beams" | "columns" | "csv" | "openings"
            | "materials" | "room-csv" | "slabs" | "dim-csv" | "plans" | "elevations"
            | "view-3d" | "window-3d" | "views-3d" | "sheet-set" | "section" | "sections"
            | "table-csv" | "table-pdf" => {
                let file = match key {
                    "issues" => "issues.csv",
                    "ifc" => "model.ifc",
                    "dxf" => "plan.dxf",
                    "footings" => "footings.csv",
                    "beams" => "beams.csv",
                    "columns" => "columns.csv",
                    "openings" => "openings.csv",
                    "view-3d" => "view-3d.pdf",
                    "window-3d" => "window-3d.pdf",
                    "views-3d" => "views-3d.pdf",
                    "sheet-set" => "sheet-set.pdf",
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
                self.exported = None;
                self.message = match self.export(file) {
                    Ok(path) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy();
                        let message = format!("Exported {name} to Downloads");
                        self.exported = Some(path);
                        message
                    }
                    Err(e) => format!("Export failed · {e}"),
                };
            }
            "3" => {
                let next =
                    self.tool != Tool::Preview || self.direction.is_some() || self.cut.is_some();
                let p = &self.editor.plan;
                let target = crate::axon::selection_center(p).map(|center| (p.level, center));
                self.cancel();
                if next {
                    self.orbit_target = target;
                    self.plan_camera = Some(self.camera);
                    self.tool = Tool::Preview;
                    self.fit_preview();
                }
            }
            "escape" => self.step_back(),
            "v" => self.cancel(),
            "w" => {
                if let Some(i) = self.editor.plan.selected {
                    self.drawing_type = self.editor.walls()[i].wall_type;
                }
                self.cancel();
                self.tool = Tool::Wall
            }
            "z" | "y" => {
                self.dismiss_notice();
                if self.tool != Tool::Preview {
                    self.tool = Tool::Select;
                }
                self.start = None;
                self.chain = Default::default();
                self.pending = None;
                self.wall_references = None;
                let reframe = self.editor.history(key == "y");
                self.named_view = self
                    .named_view
                    .filter(|id| self.editor.plan.project.views.iter().any(|v| v.id == *id));
                self.drawing_type = self
                    .drawing_type
                    .filter(|&k| k < self.editor.plan.project.wall_types.len());
                if self.tool == Tool::Preview {
                    self.clear_3d_selection();
                    if reframe {
                        self.fit_preview();
                    }
                }
            }
            "delete" | "backspace" => self.editor.edit(|p| {
                if let Some(i) = p.selected.take() {
                    p.project.levels[p.level].delete_wall(i);
                }
            }),
            "s" => self.save(),
            "save-as" => self.save_as(),
            "new" => self.leave_document(session::After::New),
            "open" => self.leave_document(session::After::Open),
            _ => {}
        }
    }

    fn zoom(&mut self, at: Point, factor: f32) {
        self.cycle = None;
        self.camera.zoom(self.bounds.get(), at, factor);
        self.cursor = Some(at);
    }
    fn scene(&self) -> (rune::El, String, String) {
        let camera = self.camera;
        let bounds = self.bounds.get();
        let cursor = self.cursor;
        let cursor = cursor.filter(|cursor| bounds.contains(cursor));
        let elevation = self.elevation();
        let building =
            (self.tool == Tool::Preview && elevation.is_none()).then(|| self.projection());
        let hover = building.as_ref().and_then(|g| {
            if self.drag.is_some() || self.ui.form_open() || self.closing {
                return None;
            }
            if self.box_handle(cursor?).is_some() {
                return None;
            }
            self.candidate_3d(g, cursor?, 0)
        });
        let level = self.editor.plan.level;
        let typed = matches!(
            self.tool,
            Tool::Length | Tool::Spacing { .. } | Tool::Equalize { .. }
        )
        .then(|| self.typed_walls());
        let length_hint = typed.as_ref().map(|result| {
            let equal_mm;
            let value = if let Tool::Equalize { mm, .. } = self.tool {
                equal_mm = mm.to_string();
                &equal_mm
            } else if self.distance_input.is_empty() {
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
            let name = if matches!(self.tool, Tool::Equalize { .. }) {
                "Equal gaps"
            } else if matches!(self.tool, Tool::Spacing { .. }) {
                if matches!(self.tool,Tool::Spacing{dim,..} if dim.half_wall()) {
                    "Half length"
                } else {
                    "Spacing"
                }
            } else {
                "Length"
            };
            format!("{name}  [ {value} mm ]   ·   {status}   ·   Esc to cancel")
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
        let eq_spacing = matches!(self.tool,Tool::Spacing{dim,..} if self.editor.plan.project.levels[level].equality(dim.id).is_some());
        let changed = (matches!(self.tool, Tool::Equalize { .. }) || eq_spacing).then(|| {
            walls
                .iter()
                .zip(self.editor.walls())
                .map(|(w, old)| w != old)
                .collect::<Vec<_>>()
        });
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
                        | Tool::PadBatch { .. }
                        | Tool::PadTransform { .. }
                        | Tool::Footing
                        | Tool::Beam(_)
                        | Tool::Column(_)
                        | Tool::Place(_)
                        | Tool::Rooms
                        | Tool::Offset { .. }
                        | Tool::Length
                        | Tool::Equalize { .. }
                        | Tool::Spacing { .. }
                        | Tool::Align(_)
                        | Tool::Trim(_)
                        | Tool::Split
                        | Tool::Join
                )
            })
            .map(|c| {
                let target = self.snap_target(c);
                let point = preview.as_ref().map_or_else(
                    || target.point,
                    |w| {
                        if matches!(self.tool, Tool::Move | Tool::Copy) {
                            w.a
                        } else {
                            w.b
                        }
                    },
                );
                if target.point == point {
                    target
                } else {
                    SnapTarget::new(point)
                }
            });
        // During placement report the actual point that a click would commit.
        let coordinates = cursor.map_or_else(String::new, |cursor| {
            let [x, y] = marker.map_or_else(
                || self.world(cursor).map(f64::from),
                |target| target.point.map(f64::from),
            );
            format!("X {:>8.3}   Y {:>8.3}", x / 1000., y / 1000.)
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
        // A selected wall gets a temporary dimension unless already annotated.
        if let Some(i) = selected
            && matches!(self.tool, Tool::Select | Tool::Length)
            && !dimensions.iter().any(|d| d.wall_index(&walls) == Some(i))
        {
            dimensions.push(Dimension::wall(&walls[i]));
        }
        let chain_hint = if let Tool::Chain { placing } = self.tool {
            let point = cursor.map(|c| self.snap_target(c));
            let (candidate, placement) = if placing {
                (None, point.map(|p| p.point))
            } else {
                (point, None)
            };
            dimensions.extend(self.chain.segments(&walls, candidate, placement));
            let step = if placing {
                "Click to place · Backspace to resume picking"
            } else if self.chain.len() == 0 {
                "Pick first point"
            } else if self.chain.len() == 1 {
                "Pick second point to set direction"
            } else if point.is_some_and(|p| !self.chain.accepts(p.point)) {
                "Pick a different point on the line · Enter to place"
            } else {
                "Add point · Backspace to remove last · Enter to place"
            };
            Some(format!("Chain · {} references · {step}", self.chain.len()))
        } else {
            None
        };
        let live = if self.measuring() {
            self.pending
                .map(|d| cursor.map_or(d, |c| d.placed(&walls, self.snap(c))))
                .or_else(|| {
                    let target = self.snap_target(cursor?);
                    Dimension::measured(&walls, [self.start?, target])
                })
        } else {
            None
        };
        if let Some(d) = live
            && self.editor.plan.project.levels[level]
                .equality(d.id)
                .is_some_and(|g| g.formula.is_some())
        {
            self.editor.plan.project.levels[level].offset_row(d, &mut dimensions);
        } else if let Some(mut d) = live {
            dimensions.retain(|old| old.id != d.id);
            d.id = 0;
            dimensions.extend(d.wall_segments(&walls, self.wall_references.unwrap_or_default()));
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
                        "{}   ·   {} {:+.3} m   ·   {}",
                        g.label(),
                        if g.horizontal { "Y" } else { "X" },
                        g.coordinate as f32 / 1000.,
                        if occupied {
                            "Already occupied"
                        } else {
                            "Click to place"
                        }
                    )
                },
            );
            if let Tool::Grid(_, Some(grid)) = self.tool {
                let n = self
                    .editor
                    .plan
                    .project
                    .locks
                    .iter()
                    .filter(|c| c.grid == grid)
                    .count();
                if n > 0 {
                    return format!(
                        "Grid {label} · Moving {n} locked elements across levels · Esc to cancel"
                    );
                }
            }
            format!("Grid {label}   ·   R rotates   ·   Esc to finish")
        });
        let saved_sections = self.editor.plan.project.sections.clone();
        let guide = if let Tool::Section(side) = self.tool {
            Some(side)
        } else {
            None
        };
        let column_preview = cursor.and_then(|at| self.candidate_column(self.snap(at)));
        let badges = self.lock_badges();
        let dimension_badges = self.dimension_badges(&badges);
        let hovered_lock = cursor
            .and_then(|at| badges.iter().find(|b| b.bounds.contains(&at)))
            .map(|b| b.lock);
        let alignment = self.align_preview(cursor);
        let hint = if let Some((d, _)) = dimension_badges
            .iter()
            .find(|(_, b)| cursor.is_some_and(|at| b.contains(&at)))
        {
            format!(
                "Click to {} dimension #{}",
                if d.locked_squared.is_some() {
                    "unlock"
                } else {
                    "lock"
                },
                d.id
            )
        } else if let Some(d) = cursor.and_then(|at| self.dimension_at(at)) {
            if let Some(g) = self.editor.plan.project.levels[level].equality(d.id) {
                format!("EQ · Click to resize all {} gaps", g.spans.len())
            } else if d.locked_squared.is_some() {
                "Unlock this dimension in Annotate to edit it".into()
            } else if d.wall_index(self.editor.walls()).is_some() {
                "Click to set wall length".into()
            } else {
                if d.half_wall() {
                    "Click to set half length · Wall start stays fixed"
                } else {
                    "Click to set wall spacing"
                }
                .into()
            }
        } else if let Some(lock) = hovered_lock
            && self.tool == Tool::Select
        {
            format!(
                "Grid {} · Click to inspect element #{} and unlock in Properties",
                lock.grid.label(),
                lock.target
            )
        } else if let Some(a) = &alignment {
            a.hint.clone()
        } else if let Some(c) = &hover {
            c.hint(&self.editor.plan.project, self.orientation.is_bottom())
        } else if building.is_some() && self.orientation.is_bottom() {
            "Bottom view   ·   Click to select   ·   Drag to pan".into()
        } else if self.tool == Tool::Preview
            && (!self.multi.is_empty() || self.selected_id().is_some())
        {
            "Ctrl / ⌘ to add   ·   Shift to remove   ·   Esc to deselect".into()
        } else if let Tool::PadBatch { grids } = self.tool {
            match self.pad_points() {
                Ok(points) => format!(
                    "{} positions · Click {} to toggle · Enter to place · Esc to cancel",
                    points.len(),
                    if grids { "grid lines" } else { "columns" }
                ),
                Err(e) => e.into(),
            }
        } else if let Tool::PadTransform { copy } = self.tool {
            format!(
                "{} footing · Pick centre · Esc to cancel",
                if copy { "Copy" } else { "Move" }
            )
        } else if self.tool == Tool::Footing {
            "Pick a centre or column · Esc to finish".into()
        } else if self.editor.plan.footing.is_some() {
            "Footing · Change dimensions in Properties · Delete to remove".into()
        } else if let Tool::Beam(start) = self.tool {
            start.map_or_else(
                || "Beam · Pick the first column".into(),
                |id| format!("Beam from C{id} · Pick another column · Esc to finish"),
            )
        } else if self.editor.plan.beam.is_some() {
            "Beam · Edit section in Properties · Delete to remove".into()
        } else if let Tool::Column(mode) = self.tool {
            let action = match mode {
                Placement::New => "Place column",
                Placement::Move => "Move column",
                Placement::Copy => "Copy column",
            };
            format!("{action} · Pick centre or grid intersection · Esc to finish")
        } else if self.editor.plan.column.is_some() {
            "Column · M move · C copy · R rotate · Delete to remove".into()
        } else if let Some(text) = grid_hint
            .or(offset_hint)
            .or(split_hint)
            .or(target_hint)
            .or(length_hint)
        {
            text
        } else if let Some(side) = guide {
            let label = marker.map_or_else(
                || format!("From {}", side.name()),
                |p| Section::at(side, p.point).label(),
            );
            format!("{label}   ·   Click to cut section   ·   Esc to cancel")
        } else if let Some(cut) = self.cut {
            let name = self
                .editor
                .plan
                .project
                .section_id(cut)
                .map_or_else(|| "Temporary section".into(), |id| format!("Section S{id}"));
            format!(
                "{name}   ·   {}   ·   Cut in white   ·   Esc for plan",
                cut.label()
            )
        } else if self.tool == Tool::Stair {
            if self.stair_gap().is_none() {
                "Stair · Requires a level above, 0.3–20 m higher".into()
            } else if self.start.is_some() {
                "Pick the up direction · Run follows tread depth · Esc cancels".into()
            } else {
                "Stair · Pick the centre of the first riser".into()
            }
        } else if self.tool == Tool::Roof {
            if let Some((a, c)) = self.start.zip(cursor) {
                let b = self.snap(c);
                format!(
                    "Opposite corner · {} × {} mm · Esc cancels",
                    a.point[0].abs_diff(b[0]),
                    a.point[1].abs_diff(b[1])
                )
            } else {
                "Roof · Pick two opposite corners or use the wall extents".into()
            }
        } else if let Some(hint) = chain_hint {
            hint
        } else if self.measuring() {
            if let Some(d) = live {
                let distance = d.length(&walls).unwrap_or_default();
                let step = if d.id != 0 {
                    "Click to move dimension"
                } else if self
                    .wall_references
                    .is_some_and(|mode| mode != WallReferences::Overall)
                {
                    "Click to place opening dimensions"
                } else if self.pending.is_some() {
                    "Click to place dimension"
                } else {
                    "Pick second point"
                };
                format!("{distance:.3} m   ·   {step}   ·   Esc to cancel")
            } else if self.start.is_some() {
                "Pick a different second point".into()
            } else {
                "Pick first point   ·   Snap to wall ends, midpoints or grid".into()
            }
        } else if let Some(rooms) = rooms.as_ref().filter(|_| show_labels) {
            if rooms.is_empty() {
                "No closed wall boundaries on this level".to_string()
            } else {
                "Click inside a room   ·   Areas use wall centrelines   ·   Esc to exit".to_string()
            }
        } else if let Tool::Place(kind) = self.tool {
            match candidate {
                Some((_, _, offset, true)) => format!(
                    "{kind:?}   ·   {offset} mm from start   ·   Click to place   ·   Esc to finish"
                ),
                Some(_) => {
                    format!("{kind:?}   ·   Doesn't fit here   ·   Pick a clear span of wall")
                }
                None => format!("{kind:?}   ·   Click a wall to place it   ·   Esc to finish"),
            }
        } else if let Some(direction) = self.direction {
            format!("{} elevation   ·   Esc for plan", direction.name())
        } else if self.tool == Tool::Preview {
            "Click to select   ·   Drag to orbit   ·   Middle drag to pan   ·   Esc for plan".into()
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
                "Set end point   ·   {:.3} m   ·   Esc to cancel",
                preview.as_ref().map_or(0., Wall::length)
            )
        } else if let Some(w) = &preview {
            format!(
                "Finish wall   {:.3} m   ·   {:.1}°   ·   Esc to end",
                w.length(),
                w.angle()
            )
        } else if self.tool == Tool::Wall {
            format!(
                "Pick wall point   ·   {} mm step   ·   Esc to end",
                self.step_mm
            )
        } else {
            self.idle_hint()
        };

        let hovered_wall = self.hovered().and_then(|pick| match pick {
            Pick::Wall(i) => Some(i),
            _ => None,
        });
        let area = bounds;
        let uncovered = self.visible().right();
        let mut drawing = Drawing::default();
        let window = &mut drawing;
        let paint = move |window: &mut Drawing| {
            if let Some(scene) = elevation {
                window.rect(area, rgb(0x090909));
                scene.paint(window, camera.origin(area), camera.scale, level);
                return;
            }
            if let Some(building) = building {
                window.rect(area, rgb(0x090909));
                building.paint(
                    window,
                    camera.origin(area),
                    camera.scale,
                    crate::axon::Display {
                        active: level,
                        selected: &self.selected_ids(),
                        hover: hover.as_ref().map(|c| c.hit.1),
                        style: self.visual_style,
                    },
                );
                self.paint_box(window);
                if let Some(Navigation::BoxPick(start, end, mode)) = self.drag {
                    let a = start.min(end);
                    let b = start.max(end);
                    let path = rune::shape::Path::new().polygon([
                        a.to_array(),
                        [b.x, a.y],
                        b.to_array(),
                        [a.x, b.y],
                    ]);
                    window.path(path.clone(), Some(3.), rgb(0x090909));
                    window.path(path, Some(1.5), rgb(0xffffff));
                    let action = if matches!(mode, selection::Mode::Add) {
                        "Add"
                    } else {
                        "Remove"
                    };
                    let kind = if start.x <= end.x {
                        "inside"
                    } else {
                        "crossing"
                    };
                    window.label(
                        format!("{action} · {kind}"),
                        a + point(5., 5.),
                        12.,
                        rgb(0xffffff),
                    );
                }
                if let (Some(c), Some(at)) = (hover, cursor) {
                    let label = c.label(&self.editor.plan.project);
                    let w = Drawing::label_width(&label, 12.) + 16.;
                    let x = (at.x + 16.).min(uncovered - w - 4.).max(4.);
                    let y = if at.y + 48. > area.bottom() {
                        at.y - 34.
                    } else {
                        at.y + 18.
                    };
                    let origin = point(x, y);
                    window.rect(
                        Bounds {
                            origin,
                            size: size(w, 24.),
                        },
                        rgb(0xffffff),
                    );
                    window.label(label, origin + point(8., 4.), 12., rgb(0x090909));
                }
                return;
            }
            paint_grid(window, area, camera, self.step_mm);
            self.paint_underlay(window, camera.origin(area), camera.scale);
            self.paint_reference(window, area);
            if let Some(rooms) = rooms {
                for (index, room) in rooms.iter().enumerate() {
                    let mut fill = rune::shape::Path::new();
                    for ring in &room.rings {
                        let at = |p: [f64; 2]| {
                            camera.origin(area)
                                + point(p[0] as f32, -p[1] as f32) * (camera.scale / 1000.)
                        };
                        fill = fill.move_to((at(ring[0])).to_array());
                        for &p in &ring[1..] {
                            fill = fill.line_to((at(p)).to_array());
                        }
                        fill = fill.close();
                    }
                    window.path(
                        fill,
                        None,
                        rgb(if !show_labels {
                            0x323232
                        } else if picked == Some(index) {
                            0x505050
                        } else {
                            [0x252525, 0x333333, 0x414141][index % 3]
                        }),
                    );
                    if !show_labels {
                        continue;
                    }
                    let ([x, y], radius) = room.label;
                    let clearance = radius as f32 * camera.scale / 1000.;
                    if clearance > 18. {
                        let center = camera.origin(area)
                            + point(x as f32, -y as f32) * (camera.scale / 1000.);
                        for (text, dy, size) in [
                            (room_titles[index].clone(), -18., 12.),
                            (format!("{:.2} m²", room.area), 0., 15.),
                        ] {
                            let ink = rgb(0xf7f7f7);
                            let font = size;
                            let label_width = Drawing::label_width(&text, font);
                            if label_width < clearance * 1.65 {
                                window.label(
                                    text,
                                    center + point(label_width * (-0.5), dy),
                                    font,
                                    ink,
                                );
                            }
                        }
                    }
                }
            }
            let screen = |[x, y]: XY| {
                camera.origin(area) + point(x as f32, -y as f32) * (camera.scale / 1000.)
            };
            let mut draw = |w: &Wall, color, active: bool, host: bool| {
                let a = screen(w.a);
                let b = screen(w.b);
                let half = (camera.scale * w.width as f32 / 2000.).max(1.);
                let [ux, uy] = w.unit();
                let normal = point(half * uy, half * ux);
                let band = |window: &mut Drawing, from: Point, to: Point, shade| {
                    let mut path = rune::shape::Path::new();
                    path = path.move_to((from - normal).to_array());
                    path = path.line_to((to - normal).to_array());
                    path = path.line_to((to + normal).to_array());
                    path = path.line_to((from + normal).to_array());
                    path = path.close();
                    window.path(path, None, rgb(shade));
                };
                band(window, a, b, color);
                if let Some(k) = w.wall_type
                    && half >= 4.
                {
                    for offset in &interfaces[k] {
                        let delta = normal * (-2. * offset / f32::from(w.width));
                        let mut seam = rune::shape::Path::new();
                        seam = seam.move_to((a + delta).to_array());
                        seam = seam.line_to((b + delta).to_array());
                        window.path(seam, Some(1.), rgb(0x535353));
                    }
                }
                let offset_point =
                    |offset: i32| a + (b - a) * (offset as f32 / (w.length() * 1000.));
                let mut cut = |width: i32,
                               offset: i32,
                               shade,
                               door: Option<&crate::model::Insert>| {
                    let gap = width as f32 * camera.scale / 1000.;
                    let center = offset_point(offset);
                    let radius = point(gap * ux, gap * (-uy)) * 0.5;
                    band(window, center - radius, center + radius, shade);
                    if let Some(o) = door.filter(|_| gap >= 6.) {
                        let along = (b - a) * (width as f32 / (w.length() * 1000.));
                        let leaf = point(-along.y, along.x) * if o.swing_left { -1. } else { 1. };
                        let closed = along * if o.hinge_at_end { -1. } else { 1. };
                        let hinge = center - closed * 0.5;
                        let mut outline = rune::shape::Path::new();
                        outline = outline.move_to((hinge).to_array());
                        outline = outline.line_to((hinge + leaf).to_array());
                        for step in 1..=32 {
                            let (s, c) =
                                (std::f32::consts::FRAC_PI_2 * step as f32 / 32.).sin_cos();
                            outline = outline.line_to((hinge + leaf * c + closed * s).to_array());
                        }
                        window.path(outline, Some(1.5), rgb(color));
                    }
                };
                for o in &w.inserts {
                    cut(
                        o.width,
                        o.offset,
                        if o.kind == Opening::Door {
                            0x090909
                        } else {
                            0x707070
                        },
                        (o.kind == Opening::Door).then_some(o),
                    );
                }
                if host || active {
                    if let Some((_, kind, offset, valid)) = candidate.filter(|_| host)
                        && (0..=(w.length() * 1000.) as i32).contains(&offset)
                    {
                        cut(kind.width(), offset, 0x090909, None);
                        let center = offset_point(offset);
                        let radius = point(ux, -uy) * (kind.width() as f32 * camera.scale / 2000.);
                        let cross = point(uy, ux) * (half + 4.);
                        let mut outline = rune::shape::Path::new()
                            .move_to((center - radius - cross).to_array())
                            .line_to((center - radius + cross).to_array())
                            .line_to((center + radius + cross).to_array())
                            .line_to((center + radius - cross).to_array())
                            .close();
                        if !valid {
                            outline = outline
                                .move_to((center - radius - cross).to_array())
                                .line_to((center + radius + cross).to_array())
                                .move_to((center - radius + cross).to_array())
                                .line_to((center + radius - cross).to_array());
                        }
                        window.path(outline, Some(1.5), rgb(0xffffff));
                    }
                    if active {
                        window.rect(
                            Bounds {
                                origin: a - point(4., 4.),
                                size: size(8., 8.),
                            },
                            rgb(0xffffff),
                        );
                    }
                }
            };
            for (i, w) in walls.iter().enumerate() {
                let active = changed
                    .as_ref()
                    .map_or(selected == Some(i), |flags| flags[i]);
                draw(
                    w,
                    if target_state == Some((i, true)) {
                        0xffffff
                    } else if target_state == Some((i, false)) {
                        0x575757
                    } else if active {
                        0xffffff
                    } else if hovered_wall == Some(i) {
                        0xdcdcdc
                    } else {
                        0xb7b7b7
                    },
                    active,
                    candidate.is_some_and(|(host, ..)| host == i),
                );
            }
            if let Some(w) = preview {
                draw(&w, 0xffffff, false, false);
            }
            if let Some([a, b]) = offset_span {
                let length = f64::from(b[0] - a[0]).hypot(f64::from(b[1] - a[1])) / 1000.;
                let ends = [screen(a), screen(b)];
                crate::dimensions::paint(window, ends, 22., true, Default::default());
                crate::dimensions::paint_label(window, ends, 22., format!("{length:.3} m"), true);
            }
            self.paint_stairs(window, camera.origin(area), camera.scale, cursor);
            self.paint_roofs(window, camera.origin(area), camera.scale, cursor);
            self.paint_pads(window, camera.origin(area), camera.scale, cursor);
            self.paint_beams(window, camera.origin(area), camera.scale, cursor);
            self.paint_columns(window, camera.origin(area), camera.scale, column_preview);
            let floor = &self.editor.plan.project.levels[level];
            for &dim in &dimensions {
                if let Some(ends) = dim.points(&walls) {
                    crate::dimensions::paint(
                        window,
                        ends.map(screen),
                        dim.offset as f32 * camera.scale / 1000.,
                        dim.id == 0,
                        floor.witnesses(dim),
                    );
                }
            }
            for dim in dimensions {
                if let Some((ends, text)) = floor.annotation(dim, &walls) {
                    crate::dimensions::paint_label(
                        window,
                        ends.map(screen),
                        dim.label_offset(camera.scale, &walls),
                        text,
                        dim.id == 0,
                    );
                }
            }
            for (i, g) in grids.into_iter().enumerate() {
                let active = matches!(self.tool, Tool::PadBatch { grids: true })
                    && self.pad_targets.get(i) == Some(&true)
                    || hovered_lock.is_some_and(|c| c.grid == g)
                    || badges
                        .iter()
                        .any(|b| b.lock.grid == g && self.selected_id() == Some(b.lock.target));
                g.paint(window, area, screen([g.coordinate; 2]), active);
            }
            if let Some(g) = grid_cursor {
                g.paint(window, area, screen([g.coordinate; 2]), true);
            }
            for section in saved_sections {
                let a = section.cut.coordinate;
                let anchor = screen([a, a]);
                section.cut.paint_marker(window, area, anchor, section.id);
            }
            if let Some(a) = alignment {
                a.paint(window, area, camera);
            }
            if let Some((p, valid)) = split_mark {
                let center = screen(p);
                for (r, c) in [
                    (7., 0x181818),
                    (5., if valid { 0xffffff } else { 0x575757 }),
                ] {
                    window.rect(
                        Bounds {
                            origin: center - point(r, r),
                            size: size(2. * r, 2. * r),
                        },
                        rgb(c),
                    );
                }
            }
            if let Some(SnapTarget { point: p, midpoint }) = marker {
                if let Some(side) = guide {
                    let at = screen(p);
                    let line = if side.horizontal() {
                        Bounds {
                            origin: point(area.origin.x, at.y),
                            size: size(area.size.width, 2.),
                        }
                    } else {
                        Bounds {
                            origin: point(at.x, area.origin.y),
                            size: size(2., area.size.height),
                        }
                    };
                    window.rect(line, rgb(0xffffff));
                }
                if midpoint.is_some() {
                    let at = screen(p);
                    let triangle = rune::shape::Path::new().polygon([
                        [at.x, at.y - 8.],
                        [at.x + 8., at.y + 6.],
                        [at.x - 8., at.y + 6.],
                    ]);
                    window.path(triangle.clone(), None, rgb(0x090909));
                    window.path(triangle, Some(2.), rgb(0xffffff));
                } else {
                    window.rect(
                        Bounds {
                            origin: screen(p) - point(4., 4.),
                            size: size(8., 8.),
                        },
                        rgb(0xffffff),
                    );
                }
            }
            self.paint_locks(window, &badges);
            for (d, b) in dimension_badges {
                constraints::paint_badge(
                    window,
                    b,
                    d.locked_squared.is_some(),
                    cursor.is_some_and(|at| b.contains(&at)),
                );
            }
        };
        paint(window);
        (drawing.element(), hint, coordinates)
    }
}
mod ribbon;
pub use ribbon::{keyboard, view};
fn paint_grid(window: &mut Drawing, bounds: Bounds, camera: Camera, step_mm: i32) {
    window.rect(bounds, rgb(0x090909));
    let origin = camera.origin(bounds);

    // Keep every visible line on a selectable multiple of the drawing step.
    let spacing_mm = INITIAL_SCALE * 1000. / camera.scale;
    let mut interval = 1;
    let step = loop {
        if let Some(mm) = [interval, 2 * interval, 5 * interval]
            .into_iter()
            .find(|&mm| mm >= spacing_mm.ceil() as i32 && mm % step_mm == 0)
        {
            break camera.scale * mm as f32 / 1000.;
        }
        interval *= 10;
    };
    let first_x = (origin.x - bounds.left()).rem_euclid(step);
    let first_y = (origin.y - bounds.top()).rem_euclid(step);
    let vertical = |x| Bounds {
        origin: point(x, bounds.top()),
        size: size(1.0, bounds.size.height),
    };
    let horizontal = |y| Bounds {
        origin: point(bounds.left(), y),
        size: size(bounds.size.width, 1.0),
    };

    for column in 0..(bounds.size.width / step).ceil() as u32 {
        window.rect(
            vertical(bounds.left() + first_x + column as f32 * step),
            rgb(0x202020),
        );
    }
    for row in 0..(bounds.size.height / step).ceil() as u32 {
        window.rect(
            horizontal(bounds.top() + first_y + row as f32 * step),
            rgb(0x202020),
        );
    }
    if origin.x >= bounds.left() && origin.x < bounds.right() {
        window.rect(vertical(origin.x), rgb(0x606060));
    }
    if origin.y >= bounds.top() && origin.y < bounds.bottom() {
        window.rect(horizontal(origin.y), rgb(0x606060));
    }
}

fn snap_point(
    p: [f32; 2],
    scale: f32,
    targets: impl IntoIterator<Item = SnapTarget>,
    axes: &[Grid],
    anchor: Option<XY>,
    step_mm: i32,
) -> SnapTarget {
    let constrain = |q| anchor.map_or(q, |a| Wall::orthogonal(a, q));
    let grid = constrain(p.map(|v| {
        ((v / step_mm as f32).round() as i32)
            .saturating_mul(step_mm)
            .clamp(-10_000_000, 10_000_000)
    }));
    let distance = |q: XY| (p[0] - q[0] as f32).hypot(p[1] - q[1] as f32);
    targets
        .into_iter()
        .filter(|&q| {
            Some(q.point) != anchor
                && constrain(q.point) == q.point
                && distance(q.point) * scale <= 8000.
        })
        .min_by(|&a, &b| distance(a.point).total_cmp(&distance(b.point)))
        .unwrap_or_else(|| {
            let mut result = grid;
            for k in 0..2 {
                if anchor.is_some_and(|a| grid[k] == a[k]) {
                    continue;
                }
                let distance = |g: &Grid| (p[k] - g.coordinate as f32).abs();
                if let Some(near) = axes
                    .iter()
                    .filter(|g| g.axis() == k && distance(g) * scale <= 7000.)
                    .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                {
                    result[k] = near.coordinate;
                }
            }
            SnapTarget::new(result)
        })
}

#[test]
fn endpoint_attraction_respects_pixel_tolerance_and_axis_lock() {
    let w = [Wall::between([0, 0], [3000, 4000]).unwrap()];
    assert_eq!(
        snap_point(
            [3100., 3900.],
            32.,
            [w[0].a, w[0].b].map(SnapTarget::new),
            &[],
            None,
            100
        )
        .point,
        [3000, 4000]
    );
    assert_eq!(
        snap_point(
            [3100., 3900.],
            128.,
            [w[0].a, w[0].b].map(SnapTarget::new),
            &[],
            None,
            100
        )
        .point,
        [3100, 3900]
    );
    assert_eq!(
        snap_point(
            [3100., 3900.],
            32.,
            [w[0].a, w[0].b].map(SnapTarget::new),
            &[],
            Some([0, 0]),
            100
        )
        .point,
        [0, 3900]
    );
    assert_eq!(
        snap_point(
            [3100., 3900.],
            32.,
            [w[0].a, w[0].b].map(SnapTarget::new),
            &[],
            Some([3000, 0]),
            100
        )
        .point,
        [3000, 4000]
    );
}

#[test]
fn grid_attraction_respects_zoom_endpoint_priority_and_ortho() {
    let axes = [
        Grid {
            horizontal: false,
            number: 1,
            coordinate: 2000,
        },
        Grid {
            horizontal: true,
            number: 1,
            coordinate: 4000,
        },
    ];
    let p = [2100., 3900.];
    assert_eq!(snap_point(p, 32., [], &axes, None, 100).point, [2000, 4000]);
    assert_eq!(
        snap_point(p, 128., [], &axes, None, 100).point,
        [2100, 3900]
    );
    assert_eq!(
        snap_point(p, 32., [], &axes, Some([2200, 0]), 100).point,
        [2200, 4000]
    );
    let w = [Wall::between([2200, 3900], [5000, 3900]).unwrap()];
    assert_eq!(
        snap_point(
            p,
            32.,
            [w[0].a, w[0].b].map(SnapTarget::new),
            &axes,
            None,
            100
        )
        .point,
        [2200, 3900]
    );
}
