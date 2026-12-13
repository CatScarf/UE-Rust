#[path = "LevelEditorToolBar.rs"]
mod toolbar;
#[path = "SLevelViewport.rs"]
mod viewport;

use slate::{BACKGROUND, SCanvas};
use slate_core::{Point, Rect};
use ue_engine::UWorld;
use viewport::Camera;

pub type Canvas = SCanvas<Action>;

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Select(usize),
    Toggle(usize),
    Spawn(usize),
    Remove,
    Duplicate,
    Move(usize, i32),
    Axis(usize),
    Drawer,
    ResetView,
    Grid,
    Lighting,
    Orbit,
    Menu(usize),
    Dismiss,
    Exit,
    Sidebar,
    New,
    Preview,
    Maximize,
    Minimize,
    DragWindow,
    OutlinerScroll(i32),
    Asset(usize),
    Page(usize),
    Shapes(bool),
}

pub struct SLevelEditor {
    pub world: UWorld,
    pub selected: Option<usize>,
    camera: Camera,
    drawer: bool,
    sidebar: bool,
    menu: Option<usize>,
    pub preview: bool,
    scroll: usize,
    pub backend: String,
    project: Option<String>,
    registry: asset_registry::FAssetRegistry,
    asset: Option<usize>,
    page: usize,
    shapes: bool,
}

impl SLevelEditor {
    /// Open a new editable scene with the content drawer visible.
    pub fn new(backend: String) -> Self {
        Self {
            world: UWorld::basic(),
            selected: Some(1),
            camera: Camera::default(),
            drawer: true,
            sidebar: true,
            menu: None,
            preview: false,
            scroll: 0,
            backend,
            project: None,
            registry: Default::default(),
            asset: None,
            page: 0,
            shapes: true,
        }
    }

    /// Validate a project and index its local packages before changing the active browser.
    pub fn open_project(&mut self, path: &std::path::Path) -> Result<(), String> {
        if !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("uproject"))
        {
            return Err("Expected a .uproject descriptor".into());
        }
        ue_projects::FProjectDescriptor::read(path)
            .map_err(|e| format!("Project descriptor failed: {e}"))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("Invalid project filename")?;
        let dir = path.parent().ok_or("Missing project folder")?;
        let ini = dir.join("Config/DefaultEngine.ini");
        let config = if ini
            .try_exists()
            .map_err(|e| format!("Failed to check project config: {e}"))?
        {
            Some(
                ue_core::config::FConfigFile::read(&ini)
                    .map_err(|e| format!("Project settings failed: {e}"))?,
            )
        } else {
            None
        };
        let content = dir.join("Content");
        let registry = if content
            .try_exists()
            .map_err(|e| format!("Failed to locate content: {e}"))?
        {
            asset_registry::FAssetRegistry::scan(&content)
                .map_err(|e| format!("Project asset scan failed: {e}"))?
        } else {
            Default::default()
        };
        if let Some(first) = registry.errors.first() {
            return Err(format!(
                "Rejected {} project packages: {first}",
                registry.errors.len()
            ));
        }
        self.set_content(
            name.into(),
            registry,
            config.as_ref().and_then(|c| c.startup_map()),
        );
        Ok(())
    }

    /// Sort the configured startup package first without loading actors into the transient level.
    pub fn set_content(
        &mut self,
        name: String,
        mut registry: asset_registry::FAssetRegistry,
        startup: Option<&str>,
    ) {
        let target = startup.map(|s| s.split_once('.').map_or(s, |(path, _)| path));
        registry.assets.sort_by_key(|a| {
            (
                Some(a.package_name.as_str()) != target,
                a.thumbnail.is_none(),
                a.class != "World",
            )
        });
        self.project = Some(name);
        self.registry = registry;
        self.page = 0;
        self.shapes = false;
        self.asset = self
            .registry
            .assets
            .first()
            .filter(|a| Some(a.package_name.as_str()) == target)
            .map(|_| 0);
        if self.asset.is_some() {
            self.selected = None;
        }
    }

    /// Return the active project's ordered native package metadata.
    pub fn assets(&self) -> &[asset_registry::FAssetData] {
        &self.registry.assets
    }

    /// Switch from package details to a live actor selection.
    pub fn select_actor(&mut self, actor: Option<usize>) {
        self.asset = None;
        self.selected = actor.filter(|&i| i < self.world.actors.len());
    }

    /// Resolve commands against the current selection and scene.
    pub fn execute(&mut self, action: Action) {
        let open = self.menu.take();
        let row = self.selected;
        match action {
            Action::Menu(n) => self.menu = Some(n).filter(|v| Some(*v) != open),
            Action::Select(i) => self.select_actor(Some(i)),
            Action::Asset(i) => {
                if i < self.assets().len() {
                    self.asset = Some(i);
                    self.selected = None;
                }
            }
            Action::Page(i) => self.page = i,
            Action::Shapes(shapes) => self.shapes = shapes,
            Action::Toggle(i) => {
                if let Some(actor) = self.world.actors.get_mut(i) {
                    actor.visible = !actor.visible;
                }
            }
            Action::Move(axis, d) => {
                if let Some(i) = row
                    && let Some(v) = self.world.actors[i].location.get_mut(axis)
                {
                    *v += d as f32;
                }
            }
            Action::Spawn(kind) => self.spawn(kind),
            Action::Duplicate => {
                if let Some(i) = row {
                    let actor = self.world.actors[i].clone();
                    let mut p = actor.location;
                    p[0] += actor.size[0] + 15.;
                    self.selected = Some(self.world.spawn_box(&actor.label, p, actor.size));
                }
            }
            Action::Remove => {
                if let Some(i) = self.selected.take() {
                    self.world.actors.remove(i);
                    self.scroll = self.scroll.min(self.world.actors.len().saturating_sub(1));
                }
            }
            Action::Drawer => self.drawer = !self.drawer,
            Action::Sidebar => self.sidebar = !self.sidebar,
            Action::ResetView => self.camera = Camera::default(),
            Action::Grid => self.camera.grid = !self.camera.grid,
            Action::Lighting => self.camera.lit = !self.camera.lit,
            Action::New => {
                self.world = UWorld::basic();
                self.select_actor(Some(1));
                self.camera = Camera::default();
                self.scroll = 0;
            }
            Action::Preview => self.preview = !self.preview,
            Action::OutlinerScroll(delta) => {
                self.scroll = self
                    .scroll
                    .saturating_add_signed(delta as isize)
                    .min(self.world.actors.len().saturating_sub(1))
            }
            Action::Axis(_)
            | Action::Dismiss
            | Action::Orbit
            | Action::Exit
            | Action::Minimize
            | Action::Maximize
            | Action::DragWindow => {}
        }
    }

    /// Place a primitive with its bottom on the construction plane.
    fn spawn(&mut self, kind: usize) {
        self.asset = None;
        let (name, size) = match kind {
            1 => ("Column", [60., 60., 220.]),
            2 => ("Platform", [240., 160., 24.]),
            _ => ("Cube", [100., 100., 100.]),
        };
        let index = self.world.actors.len() as i32;
        let p = [
            ((index % 5) - 1) as f32 * 140.,
            (index / 5) as f32 * 160.,
            size[2] * 0.5,
        ];
        self.selected = Some(self.world.spawn_box(name, p, size));
    }

    /// Orbit the camera while keeping its elevation above the ground.
    pub fn orbit(&mut self, dx: i32, dy: i32) {
        self.camera.yaw += dx as f32 * 0.008;
        self.camera.tilt = (self.camera.tilt + dy as f32 * 0.005).clamp(0.08, 1.5);
    }

    /// Apply a bounded wheel zoom.
    pub fn zoom(&mut self, steps: f32) {
        self.camera.zoom = (self.camera.zoom * 1.12_f32.powf(steps)).clamp(0.25, 3.);
    }

    /// Share the exact dock geometry with picking and the scene renderer.
    pub fn view(&self, width: i32, height: i32) -> ue_engine::FSceneView {
        if self.preview {
            return self.camera.view(Rect::new(0, 0, width, height), None);
        }
        let right = if self.sidebar {
            width - (width / 4).clamp(330, 455)
        } else {
            width
        };
        let split = height
            - 30
            - if self.drawer {
                (height / 4).clamp(150, 300)
            } else {
                0
            };
        self.camera
            .view(Rect::new(5, 100, right - 4, split - 4), self.selected)
    }

    /// Convert screen-space movement to a constrained world-axis translation.
    pub fn drag_axis(&mut self, width: i32, height: i32, axis: usize, dx: i32, dy: i32) {
        let view = self.view(width, height);
        if let Some(i) = self.selected
            && axis < 3
        {
            let a = &mut self.world.actors[i];
            let mut end = a.location;
            end[axis] += 10.;
            if let (Some(p), Some(q)) = (view.project(a.location), view.project(end)) {
                let x = (q.x - p.x) as f32;
                let y = (q.y - p.y) as f32;
                let scale = (x * x + y * y).max(1.);
                a.location[axis] += 10. * (dx as f32 * x + dy as f32 * y) / scale;
            }
        }
    }

    /// Arrange docks, viewport and overlays from the current physical size.
    pub fn paint(&self, width: i32, height: i32, pointer: Point) -> Canvas {
        let mut ui = Canvas::new(width, height, pointer);
        ui.draw.fill(ui.draw.bounds, BACKGROUND);
        if self.preview {
            self.camera
                .paint(&mut ui, Rect::new(0, 0, width, height), &self.world, None);
            ui.draw.fill(Rect::new(12, 12, 172, 42), 0x242424);
            ui.button(
                Rect::new(12, 12, 172, 42),
                "Exit Preview   Esc",
                Action::Preview,
                false,
            );
            return ui;
        }
        let rect = self.view(width, height).rect;
        let right = rect.max.x + 4;
        let split = rect.max.y + 4;
        let bottom = height - 30;
        self.camera.paint(&mut ui, rect, &self.world, self.selected);
        self.toolbar(&mut ui, width, right);
        if self.sidebar {
            let r = Rect::new(right, 98, width - 4, bottom - 4);
            let split = r.min.y + (r.height() * 2 / 5).max(180);
            scene_outliner::SSceneOutliner {
                world: &self.world,
                selected: self.selected,
                scroll: self.scroll,
            }
            .paint(
                &mut ui,
                Rect::new(right, 98, width - 4, split),
                Action::Select,
                Action::Toggle,
                Action::OutlinerScroll,
            );
            property_editor::SDetailsView {
                asset: self.asset.and_then(|i| self.assets().get(i)),
                actor: self.selected.map(|i| (i, &self.world.actors[i])),
            }
            .paint(
                &mut ui,
                Rect::new(right, split, width - 4, bottom - 4),
                Action::Move,
                Action::Toggle,
            );
        }
        if self.drawer {
            let browser = content_browser::SContentBrowser {
                bounds: Rect::new(5, split, right - 4, bottom - 4),
            };
            if self.shapes {
                browser.paint(&mut ui, Action::Spawn, Action::Menu(6));
            }
            if let Some(project) = &self.project {
                let data = content_browser::FAssetView {
                    project,
                    assets: self.assets(),
                    selected: self.asset,
                    page: self.page,
                    shapes: self.shapes,
                };
                browser.project(&mut ui, data, Action::Asset, Action::Page, Action::Shapes);
            }
        }
        self.status(&mut ui, width, bottom);
        if let Some(n) = self.menu {
            self.popup(&mut ui, n);
        }
        ui
    }
}
