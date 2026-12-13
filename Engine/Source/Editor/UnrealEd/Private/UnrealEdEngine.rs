use application_core::{Event, FWindowsApplication, FWindowsWindow};
use level_editor::{Action, Canvas, SLevelEditor};
use slate_core::Point;
use slate_rhi_renderer::FSlateRHIRenderer;
use std::{env, path::PathBuf};

#[derive(Default)]
struct Options {
    capture: Option<PathBuf>,
    project: Option<PathBuf>,
    map: Option<String>,
    actor: Option<String>,
    exit_after_frame: bool,
    diagnostic: bool,
    collision: bool,
}

impl Options {
    /// Read explicit backend and visual regression settings.
    fn parse() -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--dx12" => {}
                "--collision" => options.collision = true,
                "--map" if options.map.is_none() => {
                    options.map = Some(args.next().ok_or("Missing map package")?)
                }
                "--select-actor" if options.actor.is_none() => {
                    options.actor = Some(args.next().ok_or("Missing actor label")?)
                }
                "--project" if options.project.is_none() => {
                    options.project =
                        Some(PathBuf::from(args.next().ok_or("Missing project path")?))
                }
                "--capture" | "--dump-frame" => {
                    if options.capture.is_some() {
                        return Err("Multiple capture paths".into());
                    }
                    options.diagnostic = arg == "--dump-frame";
                    options.capture = Some(PathBuf::from(args.next().ok_or("Missing PNG path")?));
                }
                "--exit-after-frame" => options.exit_after_frame = true,
                _ => return Err(format!("Unknown editor argument {arg}")),
            }
        }
        if options.map.is_some() && options.project.is_none() {
            return Err("--map requires a project".into());
        }
        Ok(options)
    }
}

struct EditorWindow {
    renderer: FSlateRHIRenderer,
    editor: SLevelEditor,
    canvas: Canvas,
    pointer: Point,
    dragging: bool,
    axis: Option<usize>,
    anchor: Option<Point>,
    scene: renderer::FSceneRenderer,
}

impl EditorWindow {
    /// Bind the compiled global shaders to the native viewport.
    fn open(window: &FWindowsWindow, options: &Options) -> Result<Self, String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let shaders = render_core::shader::FShaderMap::load(&root)
            .map_err(|e| format!("Missing shader map: {e}"))?;
        let backend = d3d12_rhi::FD3D12DynamicRHI::new(window, &shaders)
            .map_err(|e| format!("Native D3D12 failed: {e}"))?;
        let mut editor = SLevelEditor::new("D3D12".into());
        if let Some(path) = &options.project {
            editor
                .open_project(path, options.map.as_deref())
                .map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
            tracing::info!(?path,count=editor.assets().len(),map=?editor.world.map_name,actors=editor.world.actors.len(),"Indexed project packages");
        }
        if options.collision {
            editor
                .toggle_collision()
                .map_err(|e| format!("Collision mode failed: {e}"))?;
            if let Some(scene) = &editor.world.collision {
                tracing::info!(triangles=scene.triangles(),unresolved=?scene.unresolved,"Loaded simple collision");
            }
        }
        if let Some(label) = &options.actor {
            let i = editor
                .world
                .actors
                .iter()
                .position(|a| a.label == *label)
                .ok_or_else(|| format!("Unknown actor {label}"))?;
            editor.select_actor(Some(i));
        }
        let pointer = Point { x: -1, y: -1 };
        let canvas = editor.paint(1920, 1080, pointer);
        tracing::info!(dpi = window.dpi(), "Native Win32 and D3D12 initialized");
        Ok(Self {
            renderer: FSlateRHIRenderer::default(),
            editor,
            canvas,
            pointer,
            dragging: false,
            axis: None,
            anchor: None,
            scene: renderer::FSceneRenderer {
                backend: Box::new(backend),
            },
        })
    }

    /// Submit one native frame and save the GPU readback when requested.
    fn render(&mut self, window: &FWindowsWindow, options: &mut Options) -> Result<bool, String> {
        let (w, h) = window
            .size()
            .map_err(|e| format!("Failed to query target size: {e}"))?;
        if w == 0 || h == 0 {
            return Ok(true);
        }
        self.canvas = self.editor.paint(w as i32, h as i32, self.pointer);
        let ui = self
            .renderer
            .draw(&self.canvas.draw)
            .map_err(|e| format!("Slate draw failed: {e}"))?;
        let view = self.editor.view(w as i32, h as i32);
        let result = self
            .scene
            .render(
                &view,
                &self.editor.world,
                (w, h),
                ui,
                options.capture.is_some(),
            )
            .map_err(|e| format!("Render failed: {e}"))?;
        if let Some(path) = options.capture.take() {
            if (w, h) != (1920, 1080) || (!options.diagnostic && window.dpi() != 96) {
                return Err(format!(
                    "Expected 1920x1080 at 96 DPI, got {w}x{h} at {}",
                    window.dpi()
                ));
            }
            self.renderer
                .capture(&path, &result.ok_or("Missing readback")?)
                .map_err(|e| format!("Capture failed: {e}"))?;
            tracing::info!(?path, w, h, "Saved D3D12 backbuffer");
        }
        Ok(!options.exit_after_frame)
    }

    /// Route editing gestures and caption controls through the Win32 event loop.
    fn event(
        &mut self,
        window: &FWindowsWindow,
        options: &mut Options,
        event: Event,
    ) -> Result<bool, String> {
        match event {
            Event::Paint => return self.render(window, options),
            Event::Button(true, x, y) => {
                self.pointer = Point { x, y };
                match self.canvas.at(self.pointer) {
                    Some(Action::Exit) => return Ok(false),
                    Some(Action::Maximize) => window.maximize(),
                    Some(Action::Minimize) => window.minimize(),
                    Some(Action::DragWindow) => window.drag(),
                    Some(Action::Orbit) => {
                        self.anchor = Some(self.pointer);
                        self.dragging = false;
                    }
                    Some(Action::Axis(axis)) => self.axis = Some(axis),
                    Some(action) => self.editor.execute(action),
                    None => self.editor.execute(Action::Dismiss),
                }
            }
            Event::Button(false, _, _) => {
                if let Some(p) = self.anchor.take()
                    && !self.dragging
                    && !self.editor.preview
                {
                    let b = self.canvas.draw.bounds;
                    let view = self.editor.view(b.width(), b.height());
                    self.editor.select_actor(view.pick(&self.editor.world, p));
                }
                self.axis = None;
                self.dragging = false;
            }
            Event::Pointer(x, y) => {
                let dx = x - self.pointer.x;
                let dy = y - self.pointer.y;
                if let Some(axis) = self.axis {
                    let b = self.canvas.draw.bounds;
                    self.editor.drag_axis(b.width(), b.height(), axis, dx, dy);
                } else if let Some(a) = self.anchor {
                    self.dragging |= (x - a.x).abs() + (y - a.y).abs() > 3;
                    if self.dragging {
                        self.editor.orbit(dx, dy);
                    }
                }
                self.pointer = Point { x, y };
            }
            Event::Wheel(n) => {
                let bounds = self.canvas.draw.bounds;
                let view = self.editor.view(bounds.width(), bounds.height());
                if view.rect.contains(self.pointer) {
                    self.editor.zoom(n);
                } else if self.pointer.x >= view.rect.max.x + 4
                    && self.pointer.y >= 98
                    && self.pointer.y < 98 + ((bounds.height() - 132) * 2 / 5).max(180)
                {
                    self.editor
                        .execute(Action::OutlinerScroll((-n.signum() * 3.) as i32));
                }
            }
            Event::Key(27) if self.editor.preview => self.editor.execute(Action::Preview),
            Event::Key(27) => self.editor.execute(Action::Dismiss),
            Event::Key(70) => self.editor.execute(Action::FrameSelection),
            Event::Key(46) => self.editor.execute(Action::Remove),
            Event::Key(122) => self.editor.execute(Action::Preview),
            Event::Key(_) => {}
            Event::Blur => {
                self.anchor = None;
                self.dragging = false;
                self.axis = None;
            }
        }
        Ok(true)
    }
}

/// Initialize native platform services and run the editor on the UI thread.
fn main() -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_ansi(false)
        .try_init()
        .map_err(|e| format!("Tracing initialization failed: {e}"))?;
    let mut options = Options::parse().map_err(|e| format!("Editor options failed: {e}"))?;
    let app =
        FWindowsApplication::new().map_err(|e| format!("Win32 initialization failed: {e}"))?;
    let mut editor = EditorWindow::open(&app.window, &options)
        .map_err(|e| format!("Editor startup failed: {e}"))?;
    app.run(|event| editor.event(&app.window, &mut options, event))
        .map_err(|e| format!("Editor stopped: {e}"))
}
