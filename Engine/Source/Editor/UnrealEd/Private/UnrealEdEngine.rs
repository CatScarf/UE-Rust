use application_core::winit;
use level_editor::{Action, Canvas, SLevelEditor};
use rhi::FRHIViewport;
use slate_core::Point;
use slate_rhi_renderer::FSlateRHIRenderer;
use std::{env, path::PathBuf, sync::Arc};
use winit::{application::ApplicationHandler, dpi::PhysicalSize, event, event_loop, window};

#[derive(Default)]
struct Options {
    vulkan: bool,
    capture: Option<PathBuf>,
    exit_after_frame: bool,
    diagnostic: bool,
}

impl Options {
    /// Read explicit backend and visual regression settings.
    fn parse() -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--vulkan" => options.vulkan = true,
                "--dx12" => options.vulkan = false,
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
        Ok(options)
    }
}

struct EditorWindow {
    native: Arc<window::Window>,
    viewport: FRHIViewport,
    renderer: FSlateRHIRenderer,
    editor: SLevelEditor,
    canvas: Canvas,
    pointer: Point,
    dragging: bool,
}

impl EditorWindow {
    /// Attach the editor, renderer and input routing to a physical window.
    fn open(events: &event_loop::ActiveEventLoop, options: &Options) -> Result<Self, String> {
        let native = application_core::create(
            events,
            "UE-Rust | Unreal Editor",
            PhysicalSize::new(1920, 1080),
        )
        .map_err(|e| format!("Editor startup failed: {e}"))?;

        let viewport = FRHIViewport::new(native.clone(), options.vulkan)
            .map_err(|e| format!("Failed to open editor viewport: {e}"))?;
        let backend = format!(
            "{:?}   |   {}",
            viewport.adapter.backend, viewport.adapter.name
        );
        tracing::info!(%backend, size=?native.inner_size(),dpi=native.scale_factor(),"Opened editor");
        let fonts =
            PathBuf::from(env::var_os("WINDIR").ok_or("Missing Windows directory")?).join("Fonts");
        let renderer = FSlateRHIRenderer::new(&fonts.join("segoeui.ttf"))
            .map_err(|e| format!("Failed to initialize Slate: {e}"))?;
        let pointer = Point { x: -1, y: -1 };
        let editor = SLevelEditor::new(backend);
        let canvas = editor.paint(1920, 1080, pointer);
        native.request_redraw();
        Ok(Self {
            native,
            viewport,
            renderer,
            editor,
            canvas,
            pointer,
            dragging: false,
        })
    }

    /// Paint and present one frame before saving a requested capture.
    fn render(&mut self, options: &mut Options) -> Result<(), String> {
        let size = self.native.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        self.canvas = self
            .editor
            .paint(size.width as i32, size.height as i32, self.pointer);
        self.renderer.draw(&self.canvas.draw);
        self.renderer
            .present(&self.viewport)
            .map_err(|e| format!("Failed to draw editor: {e}"))?;
        if let Some(path) = options.capture.take() {
            if size != PhysicalSize::new(1920, 1080)
                || (!options.diagnostic && self.native.scale_factor() != 1.0)
            {
                return Err(format!(
                    "Capture requires 1920x1080 at 100% DPI, got {size:?} at {}",
                    self.native.scale_factor()
                ));
            }
            self.renderer
                .capture(&path)
                .map_err(|e| format!("Failed to capture editor: {e}"))?;
            tracing::info!(
                ?path,
                diagnostic = options.diagnostic,
                "Saved presented frame"
            );
        }
        Ok(())
    }

    /// Apply native window actions or route input to the active dock.
    fn click(&mut self, events: &event_loop::ActiveEventLoop) -> Result<(), String> {
        match self.canvas.at(self.pointer) {
            Some(Action::Exit) => events.exit(),
            Some(Action::Maximize) => self.native.set_maximized(!self.native.is_maximized()),
            Some(Action::Minimize) => self.native.set_minimized(true),
            Some(Action::DragWindow) => self
                .native
                .drag_window()
                .map_err(|e| format!("Window drag failed: {e}"))?,
            Some(Action::Orbit) => self.dragging = true,
            Some(action) => self.editor.execute(action),
            None => self.editor.execute(Action::Dismiss),
        }
        Ok(())
    }

    /// Route physical pointer input, wheel motion and editing keys.
    fn input(
        &mut self,
        events: &event_loop::ActiveEventLoop,
        event: event::WindowEvent,
    ) -> Result<(), String> {
        use event::{MouseButton, MouseScrollDelta, WindowEvent};
        use winit::keyboard::{Key, NamedKey};
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(size) if size.width > 0 && size.height > 0 => {
                self.viewport.resize(size.width, size.height)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = Point {
                    x: position.x as i32,
                    y: position.y as i32,
                };
                if self.dragging {
                    self.editor
                        .orbit(p.x - self.pointer.x, p.y - self.pointer.y);
                }
                self.pointer = p;
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state.is_pressed() {
                    self.click(events)
                        .map_err(|e| format!("Click failed: {e}"))?;
                } else {
                    self.dragging = false;
                }
            }
            WindowEvent::Focused(false) => self.dragging = false,
            WindowEvent::MouseWheel { delta, .. } => self.editor.zoom(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 120.,
            }),
            WindowEvent::KeyboardInput { event, .. }
                if event.state.is_pressed() && !event.repeat =>
            {
                match event.logical_key {
                    Key::Named(NamedKey::Escape) if self.editor.preview => {
                        self.editor.execute(Action::Preview)
                    }
                    Key::Named(NamedKey::Escape) => self.editor.execute(Action::Dismiss),
                    Key::Named(NamedKey::Delete) => self.editor.execute(Action::Remove),
                    Key::Named(NamedKey::F11) => self.editor.execute(Action::Preview),
                    _ => return Ok(()),
                }
            }
            _ => return Ok(()),
        }
        self.native.request_redraw();
        Ok(())
    }
}

struct App {
    options: Options,
    window: Option<EditorWindow>,
    error: Option<String>,
}

impl ApplicationHandler for App {
    /// Create the editor only after the platform is ready.
    fn resumed(&mut self, events: &event_loop::ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match EditorWindow::open(events, &self.options) {
            Ok(window) => self.window = Some(window),
            Err(e) => {
                self.error = Some(format!("Editor initialization failed: {e}"));
                events.exit();
            }
        }
    }

    /// Propagate window failures through the application exit status.
    fn window_event(
        &mut self,
        events: &event_loop::ActiveEventLoop,
        _id: window::WindowId,
        event: event::WindowEvent,
    ) {
        let Some(window) = self.window.as_mut() else {
            return;
        };
        let result = if event == event::WindowEvent::RedrawRequested {
            let frame = window.render(&mut self.options);
            if self.options.exit_after_frame {
                events.exit();
            }
            frame
        } else {
            window.input(events, event)
        };
        if let Err(e) = result {
            self.error = Some(format!("Editor event failed: {e}"));
            events.exit();
        }
    }
}

/// Run the desktop event loop and return initialization or rendering failures.
fn main() -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_target(true)
        .try_init()
        .map_err(|e| format!("Failed to initialize tracing: {e}"))?;
    let options = Options::parse().map_err(|e| format!("Invalid editor options: {e}"))?;
    let events =
        event_loop::EventLoop::new().map_err(|e| format!("Failed to create event loop: {e}"))?;
    let mut app = App {
        options,
        window: None,
        error: None,
    };
    events
        .run_app(&mut app)
        .map_err(|e| format!("Event loop failed: {e}"))?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
