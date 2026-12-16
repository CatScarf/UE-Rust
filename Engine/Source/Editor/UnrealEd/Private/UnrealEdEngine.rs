#[path = "DragTool_FrustumSelect.rs"]
mod drag_tool;
#[path = "PlayLevel.rs"]
mod play_level;
use application_core::{Event, FWindowsApplication, FWindowsWindow};
use drag_tool::FDragToolActorFrustumSelect;
use level_editor::{Action, Canvas, EPersonaAction, Panel, SLevelEditor};
use slate_core::{FSlateLayoutTransform, Point};
use slate_rhi_renderer::FSlateRHIRenderer;
use std::{env, path::PathBuf};
use ue_engine::mesh::EMeshView;

use render_core::dump_gpu::{FCaptureClock, FCaptureStability};

#[derive(Default)]
struct Options {
    dump_gpu: Option<PathBuf>,
    dump_frame: Option<std::num::NonZeroU64>,
    dump_step: Option<FCaptureClock>,
    stability: Option<FCaptureStability>,
    capture: Option<PathBuf>,
    on_f9: Option<PathBuf>,
    project: Option<PathBuf>,
    map: Option<String>,
    actor: Option<String>,
    asset: Option<String>,
    exit_after_frame: bool,
    diagnostic: bool,
    play_in_editor: bool,
    mode: Option<EMeshView>,
}

impl Options {
    /// Read explicit backend and visual regression settings.
    fn parse() -> Result<Self, String> {
        let mut options = Self::default();
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--dx12" => {}
                "--dump-gpu-stability" if options.stability.is_none() => {
                    let input = args.next().ok_or("Missing GPU stability window")?;
                    options.stability = Some(
                        FCaptureStability::parse(&input)
                            .map_err(|e| format!("Configure GPU stability: {e}"))?,
                    );
                }
                "--dump-gpu-timing" if options.dump_step.is_none() => {
                    let mut path =
                        PathBuf::from(args.next().ok_or("Missing GPU capture history path")?);
                    if path.is_dir() {
                        path = path.join("Base/ExposureHistory.json");
                    }
                    let bytes = std::fs::read(&path)
                        .map_err(|e| format!("Read GPU history {}: {e}", path.display()))?;
                    options.dump_step = Some(
                        FCaptureClock::from_history(&bytes)
                            .map_err(|e| format!("Restore timing from {}: {e}", path.display()))?,
                    );
                }
                "--dump-gpu-step" if options.dump_step.is_none() => {
                    let raw = args.next().ok_or("Missing GPU capture step in seconds")?;
                    options.dump_step = Some(
                        FCaptureClock::parse(&raw)
                            .map_err(|e| format!("Parse GPU capture time: {e}"))?,
                    );
                }
                "--dump-gpu-frame" if options.dump_frame.is_none() => {
                    let index = args.next().ok_or("Missing one-based GPU frame number")?;
                    options.dump_frame = Some(
                        index
                            .parse()
                            .map_err(|e| format!("Invalid GPU frame {index}: {e}"))?,
                    );
                }
                "--dump-gpu" if options.dump_gpu.is_none() => {
                    options.dump_gpu = Some(PathBuf::from(
                        args.next().ok_or("Missing GPU dump directory")?,
                    ));
                }
                "--play-in-editor" => options.play_in_editor = true,
                "--collision" if options.mode.is_none() => {
                    options.mode = Some(EMeshView::Collision)
                }
                "--source-mesh" if options.mode.is_none() => options.mode = Some(EMeshView::Source),
                "--map" if options.map.is_none() => {
                    options.map = Some(args.next().ok_or("Missing map package")?)
                }
                "--select-asset" if options.asset.is_none() => {
                    options.asset = Some(args.next().ok_or("Missing asset package")?)
                }
                "--select-actor" if options.actor.is_none() => {
                    options.actor = Some(args.next().ok_or("Missing actor label")?)
                }
                "--project" if options.project.is_none() => {
                    options.project =
                        Some(PathBuf::from(args.next().ok_or("Missing project path")?))
                }
                "--dump-on-f9" if options.on_f9.is_none() => {
                    options.on_f9 = Some(PathBuf::from(args.next().ok_or("Missing F9 PNG path")?))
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
        if options.dump_step.is_some() && (options.dump_gpu.is_none() || !options.exit_after_frame)
        {
            return Err("GPU capture timing requires --dump-gpu and --exit-after-frame".into());
        }
        if let Some(count) = options
            .dump_step
            .as_ref()
            .and_then(FCaptureClock::frame_count)
        {
            if let Some(requested) = options.dump_frame
                && requested.get() != count
            {
                return Err(format!(
                    "Expected {} intervals before capture frame {requested}, received {}",
                    requested.get() - 1,
                    count - 1
                ));
            }
            options.dump_frame = std::num::NonZeroU64::new(count);
        }
        if options.dump_frame.is_some() && options.dump_gpu.is_none() {
            return Err("--dump-gpu-frame requires --dump-gpu".into());
        }
        if let Some(check) = &options.stability {
            let target = options
                .dump_frame
                .ok_or("GPU stability requires a capture frame")?;
            check
                .first_frame(target.get())
                .map_err(|e| format!("Schedule GPU preflight: {e}"))?;
        }
        if let Some(path) = &options.on_f9 {
            if options.exit_after_frame || options.capture.as_ref() == Some(path) {
                return Err("F9 needs a separate path and a live window".into());
            }
            if path
                .try_exists()
                .map_err(|e| format!("Failed to inspect F9 path: {e}"))?
            {
                return Err(format!("F9 capture exists: {}", path.display()));
            }
        }
        if options.map.is_some() && options.project.is_none() {
            return Err("--map requires a project".into());
        }
        if options.asset.is_some() && (options.project.is_none() || options.actor.is_some()) {
            return Err("--select-asset requires a project and excludes --select-actor".into());
        }
        Ok(options)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Navigation {
    Look,
    Pan,
}

struct EditorWindow<'w> {
    camera_capture: ue_engine::FSceneViewport<'w>,
    zen: zen::FServiceInstanceManager,
    navigation: Option<Navigation>,
    middle_tab: Option<Action>,
    movement: Option<std::time::Instant>,
    renderer: FSlateRHIRenderer,
    editor: SLevelEditor,
    canvas: Canvas,
    pointer: Point,
    physical_pointer: Option<Point>,
    dragging: bool,
    captured: bool,
    console_key: bool,
    scroll_grab: Option<(Panel, i32)>,
    log_grab: Option<(bool, i32)>,
    text_grab: Option<Action>,
    eye_grab: Option<bool>,
    presented_frames: u64,
    slider: Option<i32>,
    axis: Option<Action>,
    anchor: Option<Point>,
    frustum: Option<FDragToolActorFrustumSelect>,
    asset_drag: Option<level_editor::FAssetDragDropOp>,
    scene: renderer::FSceneRenderer,
}

impl<'w> EditorWindow<'w> {
    /// Resolve overlay commands against the last rendered sprite resources.
    fn hit_test(&self, physical: Point) -> Option<Action> {
        self.canvas.hit_test(physical, |r, image| {
            self.renderer.sprite_hit(r, image, physical)
        })
    }

    /// Load a project with its layout, mounted content and scene preferences.
    fn load_level(window: &FWindowsWindow, options: &Options) -> Result<SLevelEditor, String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let mut editor = SLevelEditor::new("D3D12".into());
        editor.wireframe_supported = render_core::global::FGlobalShader::external_root().is_some();
        if let Some(path) = &options.project {
            editor
                .open_project(path, options.map.as_deref())
                .map_err(|e| format!("Failed to open {}: {e}", path.display()))?;
            if let Some(engine) = std::env::var_os("UE_ENGINE_DIR").filter(|s| !s.is_empty()) {
                let defaults =
                    std::path::Path::new(&engine).join("Config/Layouts/DefaultLayout.ini");
                let saved = root.join("Engine/Saved/Config/WindowsEditor/EditorLayout.ini");
                if let Err(e) = editor.restore_layout(&defaults, &saved) {
                    tracing::warn!(reason=%e,"Using built-in level layout");
                }
            }
            tracing::info!(?path,count=editor.assets().len(),map=?editor.world.map_name,actors=editor.world.actors.len(),"Indexed project packages");
        }
        editor
            .apply_performance_settings(window.is_remote_session(), options.project.as_deref())
            .map_err(|e| format!("Apply viewport settings: {e}"))?;
        tracing::info!(
            locked = editor.realtime_overridden(),
            "Applied viewport performance settings"
        );
        if let Some(mode) = options
            .mode
            .or_else(|| editor.world.partition.as_ref().map(|_| EMeshView::Source))
            .filter(|mode| {
                editor
                    .world
                    .geometry
                    .as_ref()
                    .is_none_or(|scene| scene.mode != *mode)
            })
        {
            if let Err(e) = editor.toggle_mesh(mode) {
                if options.mode.is_some() {
                    return Err(format!("Geometry mode failed: {e}"));
                }
                tracing::warn!(reason=%e,"Source models unavailable, retaining partition bounds");
            }
            if let Some(scene) = &editor.world.geometry {
                let resolved = scene
                    .components
                    .iter()
                    .flatten()
                    .filter(|c| c.resource().is_some())
                    .count();
                tracing::info!(?mode,resolved,components=scene.components.iter().flatten().count(),triangles=scene.triangles(),unresolved=?scene.unresolved,"Loaded mesh geometry");
            }
        }
        if let Some(package) = &options.asset {
            let index = editor
                .assets()
                .iter()
                .position(|asset| asset.package_name == *package)
                .ok_or_else(|| format!("Unknown project asset {package}"))?;
            editor
                .activate(index)
                .map_err(|e| format!("Failed to select {package}: {e}"))?;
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
        if let Some(path) = options.project.as_deref()
            && options.capture.is_none()
            && options.on_f9.is_none()
            && !options.exit_after_frame
        {
            editor
                .home
                .remember(path)
                .map_err(|e| format!("Update startup project: {e}"))?;
        }
        Ok(editor)
    }

    /// Consume project requests identically for pointer and keyboard activation.
    fn switch_requested_project(&mut self, window: &FWindowsWindow) {
        if let Some(path) = self.editor.home.request.take()
            && let Err(e) = self.switch_project(window, path)
        {
            tracing::warn!(reason=%e,"Project switch failed");
            self.editor.home.error = Some(e);
        }
    }

    /// Retain the current editor until the replacement project is ready.
    fn switch_project(&mut self, window: &FWindowsWindow, path: PathBuf) -> Result<(), String> {
        if self.editor.unsaved_packages() != 0 {
            return Err("Save modified packages before switching projects".into());
        }
        self.editor
            .save_layout()
            .map_err(|e| format!("Persist current project layout: {e}"))?;
        let options = Options {
            project: Some(path),
            ..Default::default()
        };
        let next =
            Self::load_level(window, &options).map_err(|e| format!("Open recent project: {e}"))?;
        self.scene.quality =
            ue_engine::scalability::FQualityLevels::load(options.project.as_deref(), true)
                .map_err(|e| format!("Switch project quality settings: {e}"))?;
        self.zen = zen::FServiceInstanceManager::new(options.project);
        self.editor = next;
        Ok(())
    }

    /// Compile the most widely used material graph for the initial scene.
    fn compile_material(
        root: &std::path::Path,
        world: &ue_engine::UWorld,
        shaders: &mut render_core::shader::FShaderMap,
    ) -> Result<Option<ue_engine::material_compiler::FMaterialShader>, String> {
        let Some((shader, instances)) = renderer::FSceneRenderer::primary_material(world)
            .map_err(|e| format!("Select primary material: {e}"))?
        else {
            return Ok(None);
        };
        shaders.compute = shader_format_d3d::material_shader(root, &shader.source())
            .map_err(|e| format!("Generate material shader: {e}"))?;
        tracing::info!(instances, "Compiled primary material");
        Ok(Some(shader))
    }

    /// Bind the compiled global shaders to the native viewport.
    fn open(window: &'w FWindowsWindow, options: &Options) -> Result<Self, String> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
        let mut shaders = render_core::shader::FShaderMap::load(&root)
            .map_err(|e| format!("Missing shader map: {e}"))?;

        let mut zen = zen::FServiceInstanceManager::new(options.project.clone());
        if let Some(Err(error)) = zen.update() {
            tracing::warn!(%error,"Zen probe unavailable");
        }
        let editor = Self::load_level(window, options)
            .map_err(|e| format!("Initialize editor session: {e}"))?;
        let material = match Self::compile_material(&root, &editor.world, &mut shaders) {
            Ok(shader) => shader,
            Err(error) => {
                tracing::warn!(%error,"Using dynamic material evaluation");
                None
            }
        };
        let backend = d3d12_rhi::FD3D12DynamicRHI::new(window, &shaders)
            .map_err(|e| format!("Native D3D12 failed: {e}"))?;
        let pointer = Point { x: -1, y: -1 };
        let (w, h) = window
            .size()
            .map_err(|e| format!("Initial client size failed: {e}"))?;
        let transform = FSlateLayoutTransform::new(window.dpi())
            .map_err(|e| format!("Initial layout failed: {e}"))?;
        let (width, height) = transform.extent(w, h);
        let canvas = editor.paint_scaled(width, height, pointer, transform);
        tracing::info!(dpi = window.dpi(), "Native Win32 and D3D12 initialized");
        Ok(Self {
            zen,
            renderer: FSlateRHIRenderer::default(),
            editor,
            canvas,
            pointer,
            physical_pointer: None,
            dragging: false,
            navigation: None,
            camera_capture: ue_engine::FSceneViewport::new(window),
            middle_tab: None,
            movement: None,
            captured: false,
            console_key: false,
            scroll_grab: None,
            log_grab: None,
            text_grab: None,
            eye_grab: None,
            presented_frames: 0,
            slider: None,
            axis: None,
            anchor: None,
            frustum: None,
            asset_drag: None,
            scene: {
                let mut scene =
                    renderer::FSceneRenderer::new(Box::new(backend)).with_material(material);
                scene.quality =
                    ue_engine::scalability::FQualityLevels::load(options.project.as_deref(), true)
                        .map_err(|e| format!("Load editor scalability settings: {e}"))?;
                scene
            },
        })
    }

    /// Submit one native frame and save the GPU readback when requested.
    fn render(
        &mut self,
        window: &FWindowsWindow,
        options: &mut Options,
        player: Option<&mut ue_launch::FLocalPlayer<'_>>,
    ) -> Result<bool, String> {
        let (w, h) = window
            .size()
            .map_err(|e| format!("Failed to query target size: {e}"))?;
        if w == 0 || h == 0 {
            return Ok(true);
        }
        let transform = FSlateLayoutTransform::new(window.dpi())
            .map_err(|e| format!("Frame layout failed: {e}"))?;
        let start = std::time::Instant::now();
        let (width, height) = transform.extent(w, h);
        self.editor.set_window_maximized(window.is_maximized());
        if let Some(result) = self.zen.update() {
            self.editor.set_zen_ready(result.is_ok());
            match result {
                Ok(()) => tracing::info!("Verified local Zen data directory"),
                Err(error) => tracing::info!(%error,"Local Zen unavailable"),
            }
        }
        self.canvas = self
            .editor
            .paint_scaled(width, height, self.pointer, transform);
        if !self.captured
            && self.navigation.is_none()
            && let Some(point) = self.physical_pointer
        {
            self.editor
                .paint_sprite_legend(&mut self.canvas, point, |rect, source| {
                    self.renderer.sprite_hit(rect, source, point)
                });
        }
        if self.dragging
            && let Some(tool) = &self.frustum
        {
            tool.paint(&mut self.canvas, self.pointer);
        }
        if let Some(drag) = &self.asset_drag {
            drag.paint(&self.editor, &mut self.canvas, self.pointer);
        }
        let transform = self.canvas.transform;
        let mut views = self.editor.views(width, height);
        for view in &mut views {
            view.realtime_update = self.editor.realtime() || self.editor.simulating;
            view.set_display_rect(transform.rect(view.rect));
            self.editor.configure_resolution(view, transform.scale());
            if let Some(preview) = &mut view.material_preview {
                preview.rect = transform.rect(preview.rect);
            }
        }
        let mut mesh = self
            .editor
            .mesh_preview(&self.canvas)
            .map_err(|e| format!("Prepare mesh preview: {e}"))?;
        let mut draw = transform.physical(&mut self.canvas.draw, w, h);
        if mesh.is_none()
            && !self.editor.simulating
            && let Some(player) = player
            && let Some(pose) = self.editor.play_camera
            && let Some(view) = views
                .iter_mut()
                .find(|v| !v.parallel && v.origin == pose.cam_position)
        {
            let viewport = view.rect;
            player.configure_view(view, pose);
            player
                .draw_hud(&mut draw, viewport)
                .map_err(|e| format!("PIE HUD: {e}"))?;
            mesh = player
                .draw_character(&self.editor.world, view)
                .map_err(|e| format!("PIE character: {e}"))?;
        }

        self.renderer
            .stage_mesh(&draw, self.scene.backend.as_mut(), mesh)
            .map_err(|e| format!("Submit mesh preview: {e}"))?;
        let ui = self
            .renderer
            .draw_window_rhi(
                draw,
                self.scene.backend.as_mut(),
                self.editor.texture_preview(),
            )
            .map_err(|e| format!("Slate draw failed: {e}"))?;
        let slate_time = start.elapsed();
        self.scene
            .backend
            .set_gpu_timing(self.editor.unit_stats.enabled);
        if let Some(clock) = &options.dump_step {
            let time = clock
                .time(self.presented_frames)
                .map_err(|e| format!("Resolve GPU capture time: {e}"))?;
            self.scene
                .set_game_time(Some(time))
                .map_err(|e| format!("Advance capture clock: {e}"))?;
        }
        let warming = options
            .dump_frame
            .is_some_and(|n| self.presented_frames + 1 < n.get());
        let checking = if let (Some(check), Some(target)) = (&options.stability, options.dump_frame)
        {
            let first = check
                .first_frame(target.get())
                .map_err(|e| format!("Resolve stability window: {e}"))?;
            let current = self.presented_frames + 1;
            if current == target.get() && !check.ready() {
                return Err("Missing presentation stability samples".into());
            }
            current >= first && current <= target.get()
        } else {
            false
        };
        if checking
            && options
                .stability
                .as_ref()
                .is_some_and(FCaptureStability::requires_history)
        {
            self.scene
                .backend
                .request_history_sample()
                .map_err(|e| format!("Request temporal measurements: {e}"))?;
        }
        if warming {
            self.scene
                .backend
                .request_temporal_update()
                .map_err(|e| format!("Advance GPU history: {e}"))?;
        } else if let Some(path) = options
            .dump_gpu
            .take()
            .or_else(|| self.editor.dump_gpu.take())
        {
            self.scene
                .backend
                .dump_gpu(path.clone())
                .map_err(|e| format!("Request GPU capture {}: {e}", path.display()))?;
            tracing::info!(directory=%path.display(),frame=self.presented_frames+1,"Capturing GPU frame");
        }
        let mut timings = renderer::FRenderTimings::default();
        let result = self
            .scene
            .render_timed(
                &views,
                &self.editor.world,
                (w, h),
                ui,
                checking || (!warming && options.capture.is_some()),
                &mut timings,
            )
            .map_err(|e| format!("Render failed: {e}"))?;
        if let Some(gpu) = self.scene.backend.gpu_timings() {
            let render_time = gpu.upload
                + gpu.base_pass
                + gpu.gather
                + gpu.filter
                + gpu.primary
                + gpu.reflections
                + gpu.composite;
            self.editor
                .unit_stats
                .record(start.elapsed(), timings.scene, render_time);
        }
        self.presented_frames += 1;
        if checking {
            let check = options
                .stability
                .as_mut()
                .ok_or("Missing GPU stability state")?;
            if check.requires_history() {
                let sample = self
                    .scene
                    .backend
                    .take_history_sample()
                    .ok_or("Missing GPU history readback")?;
                if options
                    .dump_frame
                    .is_some_and(|n| n.get() == self.presented_frames + 1)
                {
                    for (resource, channels) in sample.means() {
                        tracing::info!(
                            frame = self.presented_frames,
                            resource,
                            ?channels,
                            "Terminal GPU history"
                        );
                    }
                }
                let delta = check.observe_history(sample).map_err(|e| {
                    format!(
                        "Check temporal histories at frame {}: {e}",
                        self.presented_frames
                    )
                })?;
                tracing::info!(
                    frame = self.presented_frames,
                    ?delta,
                    "GPU history stability"
                );
            }
            let view = views
                .iter()
                .find(|v| !v.parallel)
                .ok_or("Missing primary stability view")?;
            let rect = view.rect;
            let area = [
                rect.min.x as u32,
                rect.min.y as u32,
                rect.width() as u32,
                rect.height() as u32,
            ];
            let pixels = result
                .as_deref()
                .ok_or("Missing presentation stability readback")?;
            if let Some((step, span)) = check
                .observe(pixels, [w, h], area)
                .map_err(|e| format!("Validate frame {}: {e}", self.presented_frames))?
            {
                tracing::info!(
                    frame = self.presented_frames,
                    ?area,
                    ?step,
                    ?span,
                    "GPU presentation stability"
                );
            }
        }
        if warming {
            window
                .invalidate()
                .map_err(|e| format!("Request next capture frame: {e}"))?;
            return Ok(true);
        }
        if options.diagnostic
            && (options.capture.is_some() || self.presented_frames.is_multiple_of(10))
        {
            tracing::info!(frame=self.presented_frames,primary=?views.first().map(|v|v.primary_extent()).unwrap_or_default(),slate=?slate_time,scene=?timings.scene,bytes=timings.scene_bytes,reused_culling=timings.reused_culling,rhi=?timings.submission,gpu=?self.scene.backend.gpu_timings(),readback=options.capture.is_some(),"Frame timings");
        }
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
            tracing::info!(
                ?path,
                w,
                h,
                frame = self.presented_frames,
                realtime = self.editor.realtime(),
                "Saved D3D12 backbuffer"
            );
        }
        Ok(!options.exit_after_frame)
    }

    /// Capture relative motion only after Slate resolves a viewport press.
    fn begin_navigation(&mut self, mode: Navigation, x: i32, y: i32) -> Result<(), String> {
        self.camera_capture
            .acquire_focus_and_capture(x, y)
            .map_err(|e| format!("Begin camera capture: {e}"))?;
        if self.camera_capture.captured() {
            self.navigation = Some(mode);
            self.captured = true;
            self.editor.blur();
        }
        Ok(())
    }

    /// Clear flight and raw input on button release, focus loss or mode changes.
    fn end_navigation(&mut self) -> Result<(), String> {
        if self.navigation.take().is_some() {
            self.captured = false;
        }
        self.movement = None;
        self.editor.stop_flight();
        self.camera_capture
            .on_focus_lost()
            .map_err(|e| format!("End camera capture: {e}"))
    }

    /// Share unbounded camera movement between the editor and simulation.
    fn camera_input(&mut self, event: &Event) -> Result<bool, String> {
        let Some(mode) = self.navigation else {
            return Ok(false);
        };
        if self.camera_capture.lost_focus()
            || matches!(
                event,
                Event::Blur | Event::Key(27 | 119 | 122) | Event::ShiftKey(0x70)
            )
        {
            self.end_navigation()
                .map_err(|e| format!("Cancel camera: {e}"))?;
            return Ok(false);
        }
        let pan = mode == Navigation::Pan;
        let Some(ue_engine::FCameraInput {
            delta: [dx, dy],
            wheel,
            ended,
        }) = self
            .camera_capture
            .navigation_input(event, pan)
            .map_err(|e| format!("Read camera: {e}"))?
        else {
            return Ok(false);
        };
        self.update_flight();
        let bounds = self.canvas.draw.bounds;
        if dx != 0 || dy != 0 {
            self.editor.navigate(bounds, dx, dy, pan);
        }
        if wheel != 0. {
            let view = self.editor.view(bounds.width(), bounds.height());
            if view.parallel {
                self.editor.zoom(&view, Some(self.pointer), wheel);
            } else {
                self.editor.flight_speed(wheel);
            }
        }
        if ended {
            self.end_navigation()
                .map_err(|e| format!("Finish camera: {e}"))?;
        }
        Ok(true)
    }

    /// Advance keyboard movement using the elapsed time between input or paint events.
    fn update_flight(&mut self) -> bool {
        let Some(last) = self.movement else {
            return false;
        };
        let now = std::time::Instant::now();
        let moving = self.editor.fly(
            self.canvas.draw.bounds,
            now.duration_since(last).as_secs_f32(),
        );
        self.movement = moving.then_some(now);
        moving
    }

    /// Route editing gestures and caption controls through the Win32 event loop.
    fn event(
        &mut self,
        window: &FWindowsWindow,
        options: &mut Options,
        event: Event,
    ) -> Result<bool, String> {
        if self
            .camera_input(&event)
            .map_err(|e| format!("Editor camera: {e}"))?
        {
            return Ok(true);
        }
        if self.captured
            && (!window.has_capture()
                || !window.focused()
                || matches!(event, Event::Blur | Event::Key(27 | 122)))
        {
            self.editor.cancel_dock();
            self.middle_tab = None;
            self.end_navigation()
                .map_err(|e| format!("Cancel drag: {e}"))?;
            self.captured = false;
            self.anchor = None;
            let cancel =
                (self.axis.is_some() || self.frustum.is_some() || self.asset_drag.is_some())
                    && matches!(event, Event::Key(27));
            self.asset_drag = None;
            self.frustum = None;
            if cancel && self.axis.is_some() {
                self.editor.abort_tracking();
            } else {
                self.editor.end_axis();
            }
            self.axis = None;
            self.slider = None;
            self.scroll_grab = None;
            self.log_grab = None;
            self.text_grab = None;
            self.eye_grab = None;
            self.dragging = false;
            window
                .release_capture()
                .map_err(|e| format!("Drag cancellation failed: {e}"))?;
            if cancel {
                return Ok(true);
            }
        }
        let transform = self.canvas.transform;
        match event {
            Event::Pointer(x, y) => self.physical_pointer = Some(Point { x, y }),
            Event::PointerLeave
            | Event::Blur
            | Event::Button(..)
            | Event::DoubleClick(..)
            | Event::Wheel(..)
            | Event::RightButton(..)
            | Event::MiddleButton(..) => self.physical_pointer = None,
            _ => {}
        }
        if matches!(
            event,
            Event::Blur
                | Event::Button(..)
                | Event::DoubleClick(..)
                | Event::RightButton(..)
                | Event::MiddleButton(..)
                | Event::Wheel(..)
                | Event::Key(27)
        ) {
            self.editor.show_tooltips = false;
        }
        match event {
            Event::Paint => {
                let moving = self.update_flight();
                let now = std::time::Instant::now();
                let pending = self.editor.tick_audio()
                    | self.editor.tick_menu(now)
                    | self.editor.tick_drawer(now)
                    | self
                        .editor
                        .tick_animation(now, window.focused())
                        .map_err(|e| format!("Advance preview: {e}"))?;
                let keep = self
                    .render(window, options, None)
                    .map_err(|e| format!("Viewport repaint failed: {e}"))?;
                if keep
                    && (moving || pending || (self.editor.realtime() && window.focused()))
                    && window
                        .size()
                        .map_err(|e| format!("Check viewport visibility: {e}"))?
                        .0
                        > 0
                {
                    window
                        .invalidate()
                        .map_err(|e| format!("Viewport redraw failed: {e}"))?;
                }
                return Ok(keep);
            }
            Event::MiddleButton(..)
            | Event::RightButton(..)
            | Event::DoubleClick(..)
            | Event::Button(true, ..)
                if self.asset_drag.is_some() => {}
            Event::RightButton(down, x, y) | Event::MiddleButton(down, x, y) => {
                let mode = if matches!(event, Event::RightButton(..)) {
                    Navigation::Look
                } else {
                    Navigation::Pan
                };
                self.pointer = transform.local(Point { x, y });
                if down
                    && !self.captured
                    && self.editor.drawer_pointer(
                        self.canvas.draw.bounds,
                        self.pointer,
                        self.canvas.at(self.pointer),
                    )
                {
                    return Ok(true);
                }
                let middle = matches!(event, Event::MiddleButton(..));
                if down
                    && !middle
                    && !self.captured
                    && self.canvas.at(self.pointer) == Some(Action::ProjectBadge)
                {
                    self.editor.project_badge_menu(self.pointer);
                    return Ok(true);
                }
                let tab = self.editor.tab_close_target(self.canvas.at(self.pointer));
                if !down
                    && middle
                    && let Some(pressed) = self.middle_tab.take()
                {
                    self.captured = false;
                    window
                        .release_capture()
                        .map_err(|e| format!("Release tab capture: {e}"))?;
                    if tab == Some(pressed) {
                        self.editor.execute(pressed);
                    }
                } else if down
                    && !self.captured
                    && let Some(close) = tab
                {
                    if middle {
                        window
                            .capture()
                            .map_err(|e| format!("Capture middle tab press: {e}"))?;
                        self.captured = true;
                        self.middle_tab = Some(close);
                    } else {
                        self.editor.tab_context(close, self.pointer);
                    }
                } else if down && !self.captured {
                    let b = self.canvas.draw.bounds;
                    let in_view = if self.editor.preview && !self.editor.immersive() {
                        b.contains(self.pointer)
                    } else {
                        self.hit_test(Point { x, y }) == Some(Action::Orbit)
                    };
                    if in_view {
                        self.editor.focus_viewport(b, self.pointer);
                        self.begin_navigation(mode, x, y)
                            .map_err(|e| format!("Editor navigation: {e}"))?;
                    }
                }
            }
            Event::Button(..) | Event::DoubleClick(..)
                if self.navigation.is_some() || self.middle_tab.is_some() => {}
            Event::Button(true, x, y, modifiers) | Event::DoubleClick(x, y, modifiers) => {
                let physical = Point { x, y };
                let Point { x, y } = transform.local(physical);
                self.pointer = Point { x, y };
                let pressed = self.hit_test(physical);
                let drawer =
                    self.editor
                        .drawer_pointer(self.canvas.draw.bounds, self.pointer, pressed);
                if matches!(event, Event::DoubleClick(..))
                    && let Some(action) = pressed
                    && self
                        .editor
                        .panel(
                            self.canvas.draw.bounds.width(),
                            self.canvas.draw.bounds.height(),
                            Panel::Outliner,
                        )
                        .is_some_and(|r| r.contains(self.pointer))
                    && self.editor.double_click_outliner(action)
                {
                    return Ok(true);
                }
                let text = pressed.filter(|&action| {
                    self.editor
                        .place_cursor(&self.canvas, action, x, modifiers.shift)
                });
                if let Some(action) = text
                    && self.editor.editing(action)
                {
                    window
                        .capture()
                        .map_err(|e| format!("Capture text drag: {e}"))?;
                    self.captured = true;
                    self.text_grab = Some(action);
                    return Ok(true);
                }
                let popup =
                    pressed.filter(|a| matches!(a, Action::CompleteCommand(_) | Action::Console));
                self.editor.blur();
                let b = self.canvas.draw.bounds;
                if popup.is_none() && !drawer {
                    self.editor.focus_viewport(b, self.pointer);
                }
                self.canvas =
                    self.editor
                        .paint_scaled(b.width(), b.height(), self.pointer, transform);
                let action = text.or(popup).or_else(|| self.hit_test(physical));
                if let Some(Action::Asset(id)) = action
                    && !self.captured
                    && matches!(event, Event::Button(true, ..))
                    && let Some(drag) =
                        level_editor::FAssetDragDropOp::begin(&self.editor, id, self.pointer)
                {
                    window
                        .capture()
                        .map_err(|e| format!("Capture asset tile: {e}"))?;
                    self.captured = true;
                    self.asset_drag = Some(drag);
                    return Ok(true);
                }
                if text.is_some()
                    || matches!(
                        action,
                        Some(
                            Action::BranchVisibility(_)
                                | Action::ResizeDrawer
                                | Action::Resize(_)
                                | Action::ResizeColumn(_)
                                | Action::Tab(_)
                                | Action::Orbit
                                | Action::ScreenDrag
                                | Action::SurfaceOffset
                                | Action::FieldOfView
                                | Action::ExposureStep(0)
                                | Action::ScreenPercentage
                                | Action::Axis(_)
                                | Action::Scrub(..)
                                | Action::Log(level_editor::ELogAction::Track(_))
                                | Action::ScrollBar(_)
                                | Action::Persona(
                                    EPersonaAction::Surface
                                        | EPersonaAction::Timeline
                                        | EPersonaAction::BlendInput
                                )
                                | Action::SpeedSlider
                        )
                    )
                {
                    window
                        .capture()
                        .map_err(|e| format!("Failed to begin drag: {e}"))?;
                    self.captured = true;
                    self.text_grab = text;
                }
                match action {
                    Some(
                        a @ (Action::ResizeDrawer
                        | Action::Resize(_)
                        | Action::ResizeColumn(_)
                        | Action::Tab(_)),
                    ) => self
                        .editor
                        .begin_dock(self.canvas.draw.bounds, self.pointer, a),
                    Some(Action::BranchVisibility(item)) => {
                        self.eye_grab = self.editor.change_eye(item, None);
                    }
                    Some(a @ (Action::Collapse | Action::Branch(_))) => {
                        self.editor
                            .click_expander(a, modifiers.shift, modifiers.control);
                    }
                    Some(Action::Select(i)) if modifiers.control || modifiers.shift => {
                        if self
                            .editor
                            .panel(b.width(), b.height(), Panel::Outliner)
                            .is_some_and(|rect| rect.contains(self.pointer))
                        {
                            self.editor.click_row(i, modifiers.control, modifiers.shift);
                        } else {
                            self.editor
                                .click_viewport(Some(i), modifiers.control, modifiers.shift);
                        }
                    }
                    Some(Action::DetailCategory(_)) if modifiers.shift => {}
                    Some(Action::CopyProjectName) => {
                        if let Some(project) = self.editor.project_name() {
                            window
                                .clipboard_copy(project)
                                .map_err(|e| format!("Copy project name: {e}"))?;
                        }
                        self.editor.execute(Action::Dismiss);
                    }
                    Some(Action::Exit) => return Ok(false),
                    Some(Action::Maximize) => window.maximize(),
                    Some(Action::Minimize) => window.minimize(),
                    Some(Action::DragWindow) if matches!(event, Event::DoubleClick(..)) => {
                        window.maximize()
                    }
                    Some(Action::DragWindow) => window.drag(),
                    Some(Action::Orbit) => {
                        self.frustum = if modifiers.control
                            && modifiers.alt
                            && self.scene.backend.supports_hit_proxies()
                            && !self.editor.preview
                        {
                            let b = self.canvas.draw.bounds;
                            let view = self.editor.view(b.width(), b.height());
                            FDragToolActorFrustumSelect::begin(&view, self.pointer, modifiers.shift)
                        } else {
                            None
                        };
                        self.anchor = Some(self.pointer);
                        self.dragging = false;
                    }
                    Some(Action::Log(level_editor::ELogAction::Track(horizontal))) => {
                        self.log_grab = self
                            .editor
                            .drag_log(&self.canvas, self.pointer, horizontal, None)
                            .map(|grab| (horizontal, grab));
                    }
                    Some(Action::ScrollBar(panel)) => {
                        self.scroll_grab =
                            self.editor
                                .begin_panel_scroll(&self.canvas, panel, self.pointer);
                    }
                    Some(Action::Persona(
                        op @ (EPersonaAction::Surface
                        | EPersonaAction::Timeline
                        | EPersonaAction::BlendInput),
                    )) => {
                        self.axis = Some(Action::Persona(op));
                        self.editor
                            .drag_persona(&self.canvas, op, self.pointer, self.pointer);
                    }
                    Some(Action::SpeedSlider) => {
                        self.slider = self
                            .canvas
                            .anchor(Action::SpeedSlider)
                            .map(|field| field.width());
                    }
                    Some(
                        axis @ (Action::ScreenDrag
                        | Action::SurfaceOffset
                        | Action::FieldOfView
                        | Action::ExposureStep(0)
                        | Action::ScreenPercentage
                        | Action::Axis(_)
                        | Action::Scrub(..)),
                    ) => {
                        if axis == Action::ScreenPercentage {
                            self.editor
                                .begin_resolution_drag(self.canvas.draw.bounds, transform);
                        }
                        self.editor.begin_axis();
                        if matches!(axis, Action::Scrub(..)) {
                            self.editor.numeric.begin(window.dpi());
                        }
                        self.axis = Some(axis);
                    }
                    Some(Action::PropertyAsset(i)) if matches!(event, Event::DoubleClick(..)) => {
                        self.editor.execute(Action::Asset(i))
                    }
                    Some(Action::FolderTile(i)) if matches!(event, Event::DoubleClick(..)) => {
                        self.editor.open_browser_folder(i)
                    }
                    Some(Action::Menu(n)) => self
                        .editor
                        .open_menu(n, self.canvas.anchor_at(self.pointer)),
                    Some(action) => {
                        self.editor.execute(action);
                        self.switch_requested_project(window);
                    }
                    None => self.editor.execute(Action::Dismiss),
                }
            }
            Event::Button(false, x, y, modifiers) => {
                let previous_x = self.pointer.x;
                let previous_y = self.pointer.y;
                let Point { x, y } = transform.local(Point { x, y });
                self.pointer = Point { x, y };
                if let Some(drag) = self.asset_drag.take() {
                    self.captured = false;
                    window
                        .release_capture()
                        .map_err(|e| format!("Release material drag: {e}"))?;
                    drag.finish(
                        &mut self.editor,
                        &self.canvas,
                        self.pointer,
                        modifiers.shift,
                    );
                    return Ok(true);
                }
                if self.captured {
                    if let Some(Action::Persona(op)) = self.axis {
                        self.editor.drag_persona(
                            &self.canvas,
                            op,
                            Point {
                                x: previous_x,
                                y: previous_y,
                            },
                            self.pointer,
                        );
                    } else if let Some(action) = self.text_grab {
                        if x != previous_x {
                            self.editor.place_cursor(&self.canvas, action, x, true);
                        }
                    } else {
                        self.editor.end_dock(self.canvas.draw.bounds, self.pointer);
                    }
                    self.captured = false;
                    window
                        .release_capture()
                        .map_err(|e| format!("Failed to end drag: {e}"))?;
                }
                if self.frustum.is_some()
                    && let Some(a) = self.anchor
                {
                    self.dragging |= a.x.abs_diff(x) + a.y.abs_diff(y) > 3;
                }
                if let Some(tool) = self.frustum.take()
                    && self.dragging
                {
                    let b = self.canvas.draw.bounds;
                    let view = self.editor.view(b.width(), b.height());
                    if let Err(error) =
                        tool.finish(&mut self.scene, &mut self.editor, &view, self.pointer)
                    {
                        tracing::error!(%error,"Viewport selection failed");
                    }
                }
                if let Some(p) = self.anchor.take()
                    && !self.dragging
                    && (!self.editor.preview || self.editor.immersive())
                {
                    let b = self.canvas.draw.bounds;
                    let view = self.editor.view(b.width(), b.height());
                    self.editor.click_viewport(
                        view.pick(&self.editor.world, p),
                        modifiers.control,
                        modifiers.shift,
                    );
                }
                self.editor.end_axis();
                if let Some(Action::Scrub(field, axis)) = self.axis
                    && self.editor.numeric.clicked()
                {
                    self.editor.edit_number(field, axis);
                }
                self.axis = None;
                self.slider = None;
                self.scroll_grab = None;
                self.log_grab = None;
                self.text_grab = None;
                self.eye_grab = None;
                self.dragging = false;
            }
            Event::PointerLeave => {
                self.editor.leave_pointer();
                if !self.captured {
                    self.pointer = Point { x: -1, y: -1 };
                }
            }
            Event::Pointer(x, y) => {
                let Point { x, y } = transform.local(Point { x, y });
                if let Some(drag) = &mut self.asset_drag {
                    self.pointer = Point { x, y };
                    if drag.move_to(self.pointer) {
                        self.editor.show_tooltips = false;
                    }
                    return Ok(true);
                }
                if let Some(visible) = self.eye_grab {
                    self.pointer = Point { x, y };
                    if let Some(Action::BranchVisibility(item)) = self.canvas.at(self.pointer) {
                        self.editor.change_eye(item, Some(visible));
                    }
                    return Ok(true);
                }
                if let Some(action) = self.text_grab {
                    if x != self.pointer.x {
                        self.editor.place_cursor(&self.canvas, action, x, true);
                    }
                    self.pointer = Point { x, y };
                    return Ok(true);
                }
                if self.captured {
                    self.editor
                        .drag_dock(self.canvas.draw.bounds, Point { x, y });
                }
                let dx = x - self.pointer.x;
                let dy = y - self.pointer.y;
                if let Some((horizontal, grab)) = self.log_grab {
                    self.editor
                        .drag_log(&self.canvas, Point { x, y }, horizontal, Some(grab));
                } else if let Some(grab) = self.scroll_grab {
                    self.editor.drag_panel_scroll(&self.canvas, y, grab);
                } else if let Some(width) = self.slider {
                    self.editor.slide_speed(width, dx);
                } else if let Some(Action::Persona(op)) = self.axis {
                    self.editor
                        .drag_persona(&self.canvas, op, self.pointer, Point { x, y });
                } else if self.axis == Some(Action::ScreenDrag) {
                    let b = self.canvas.draw.bounds;
                    self.editor.drag_screen(b.width(), b.height(), dx, dy);
                } else if self.axis == Some(Action::ScreenPercentage) {
                    self.editor.adjust_screen_percentage(dx);
                } else if self.axis == Some(Action::ExposureStep(0)) {
                    self.editor.adjust_exposure(dx);
                } else if self.axis == Some(Action::FieldOfView) {
                    self.editor.adjust_fov(dx);
                } else if self.axis == Some(Action::SurfaceOffset) {
                    self.editor.adjust_surface_offset(dx);
                } else if let Some(Action::Scrub(field, axis)) = self.axis {
                    if self.editor.numeric.drag(dx, transform.scale()) {
                        self.editor.scrub(field, axis, dx);
                    }
                } else if let Some(Action::Axis(axis)) = self.axis {
                    let b = self.canvas.draw.bounds;
                    self.editor.drag_axis(b.width(), b.height(), axis, dx, dy);
                } else if let Some(a) = self.anchor {
                    self.dragging |= (x - a.x).abs() + (y - a.y).abs() > 3;
                    if self.dragging && self.frustum.is_none() {
                        let bounds = self.canvas.draw.bounds;
                        let view = self.editor.view(bounds.width(), bounds.height());
                        self.editor.orbit(&view, dx, dy);
                    }
                } else {
                    self.editor.hover_menu(
                        &self.canvas,
                        Point { x, y },
                        dx,
                        std::time::Instant::now(),
                    );
                }
                self.pointer = Point { x, y };
            }
            Event::Wheel(n, x, y, _) if self.editor.home.active => {
                let p = transform.local(Point { x, y });
                let sidebar = self
                    .canvas
                    .anchor(Action::Home(level_editor::EHomeAction::Startup))
                    .is_some_and(|slot| p.x < slot.max.x);
                self.editor.home.scroll(n, sidebar);
            }
            Event::Key(key)
                if self.editor.home.active
                    && key != 120
                    && self.editor.menu_key(&self.canvas, key) => {}
            Event::Key(27) if self.editor.home.active => {
                if !self.editor.home.escape() {
                    self.editor.execute(Action::LevelTab);
                }
            }
            Event::Key(13) if self.editor.home.active => {
                self.editor
                    .execute(Action::Home(level_editor::EHomeAction::Accept));
                self.switch_requested_project(window);
            }
            Event::Key(key) if self.editor.home.active && key != 120 => self.editor.home.key(key),
            Event::ControlKey(key)
                if self.editor.home.active && !matches!(key, 65 | 67 | 86 | 88 | 89 | 90) => {}
            Event::Wheel(..) if self.frustum.is_some() => {}
            Event::Wheel(..) | Event::Key(_) | Event::ToggleDrawer if self.asset_drag.is_some() => {
            }
            Event::Wheel(n, x, y, _) if self.anchor.is_some() => {
                let cursor = transform.local(Point { x, y });
                let bounds = self.canvas.draw.bounds;
                let view = self.editor.view(bounds.width(), bounds.height());
                self.dragging |= self.anchor.is_some();
                if view.parallel {
                    self.editor.zoom(&view, Some(cursor), n);
                } else {
                    self.editor.flight_speed(n);
                }
            }
            Event::Wheel(n, x, y, modifiers) => {
                self.pointer = transform.local(Point { x, y });
                let bounds = self.canvas.draw.bounds;
                if modifiers.control
                    && self
                        .editor
                        .zoom_content(bounds, self.pointer, n, modifiers.shift)
                {
                    return Ok(true);
                }
                if self
                    .editor
                    .scroll_log(bounds, self.pointer, (-n.signum() * 3.) as i32)
                {
                    return Ok(true);
                }
                if self.editor.wheel_persona(&self.canvas, self.pointer, n)
                    || self.editor.scroll_panel(&self.canvas, self.pointer, n)
                {
                    return Ok(true);
                }
                self.editor.focus_viewport(bounds, self.pointer);
                let view = self.editor.view(bounds.width(), bounds.height());
                if view.rect.contains(self.pointer) {
                    self.editor.zoom(&view, Some(self.pointer), n);
                } else if let Some(r) =
                    self.editor
                        .panel_content(bounds.width(), bounds.height(), Panel::Content)
                    && r.contains(self.pointer)
                {
                    self.editor
                        .scroll_content(r, self.pointer, -n.signum() as i32);
                }
            }
            Event::ControlKey(key @ (67 | 86 | 88)) if !self.captured => {
                let result = if key == 86 {
                    self.editor.paste_text(|| window.clipboard_paste())
                } else {
                    self.editor
                        .copy_text(key == 88, |text| window.clipboard_copy(text))
                };
                if let Err(error) = result {
                    tracing::warn!(%error, "Text clipboard operation failed");
                }
            }
            Event::ControlKey(65) if !self.captured => self.editor.select_text(65),
            Event::ShiftNavigation(key) => self.editor.select_text(key),
            Event::ControlKey(key @ 48..=57) if !self.captured && !self.editor.search_key(key) => {
                self.editor
                    .execute(Action::SetBookmark(key - 48, self.canvas.draw.bounds));
            }
            Event::ControlKey(key @ (89 | 90))
                if !self.captured
                    && self.axis.is_none()
                    && !self.editor.restore_text(key == 89)
                    && !self.editor.home.active =>
            {
                self.editor.execute(if key == 90 {
                    Action::Undo
                } else {
                    Action::Redo
                });
            }
            Event::ControlKey(82) if !self.captured && !self.editor.search_key(82) => {
                self.editor.execute(Action::ToggleRealtime)
            }
            Event::ControlKey(72) | Event::ShiftKey(72)
                if !self.captured && !self.editor.search_key(72) =>
            {
                self.editor
                    .execute(if matches!(event, Event::ControlKey(_)) {
                        Action::ShowAll
                    } else {
                        Action::ShowSelectedHierarchy
                    });
            }
            Event::ControlKey(key @ 78..=80) if !self.captured && !self.editor.search_key(key) => {
                match key {
                    78 => self.editor.execute(Action::New),
                    79 => self
                        .editor
                        .execute(Action::Menu(SLevelEditor::LEVEL_PICKER)),
                    _ => self
                        .editor
                        .execute(Action::Menu(SLevelEditor::ASSET_PICKER)),
                }
            }
            Event::ControlKey(_) => {}
            Event::Key(_) | Event::ToggleDrawer if self.axis.is_some() => {}
            Event::ToggleDrawer => {
                if !self.editor.preview {
                    self.editor.execute(Action::ContentDrawer);
                }
            }
            Event::Key(0xc0)
                if !self.captured && !self.editor.preview && self.navigation.is_none() =>
            {
                self.console_key = self.editor.cycle_console();
            }
            Event::KeyUp(0xc0) => self.console_key = false,
            Event::Character('`' | '~') if self.console_key => {}
            Event::Character(_) if self.navigation.is_some() => {}
            Event::Character(ch) => self.editor.character(ch),
            Event::Key(key) | Event::KeyUp(key)
                if self.navigation == Some(Navigation::Look)
                    && matches!(key, 65 | 68 | 69 | 81 | 83 | 87) =>
            {
                self.update_flight();
                if self.editor.flight_key(key, matches!(event, Event::Key(_))) {
                    self.movement = Some(std::time::Instant::now());
                }
            }
            Event::KeyUp(_) => {}
            Event::Key(key) if self.editor.menu_key(&self.canvas, key) => {
                if self.editor.exit_requested {
                    return Ok(false);
                }
                self.switch_requested_project(window);
            }
            Event::Key(key)
                if !(key == 120 && options.on_f9.is_some()) && self.editor.search_key(key) => {}
            Event::Key(27) if self.editor.preview => self.editor.execute(Action::Preview),
            Event::Key(27) => self.editor.execute(Action::Dismiss),
            Event::Key(120) if options.on_f9.is_some() && options.capture.is_none() => {
                options.capture = options.on_f9.take();
                options.diagnostic = true;
            }
            Event::Key(key @ 48..=57) if !self.captured => {
                self.editor.execute(Action::JumpBookmark(key - 48))
            }
            Event::Key(key @ (81 | 87 | 69 | 82))
                if self.editor.world.geometry.is_some() && !self.captured =>
            {
                use level_editor::EWidgetMode;
                self.editor.execute(Action::Widget(match key {
                    81 => EWidgetMode::Select,
                    87 => EWidgetMode::Translate,
                    69 => EWidgetMode::Rotate,
                    _ => EWidgetMode::Scale,
                }));
            }
            Event::Key(90) if !self.captured => self.editor.execute(Action::SnapSurface),
            Event::Key(72) if !self.captured => self
                .editor
                .execute(Action::ToggleSelectedHierarchyVisibility),
            Event::Key(71) if !self.captured => self.editor.execute(Action::GameView),
            Event::Key(70) => self.editor.execute(Action::FrameSelection),
            Event::Key(key @ (107 | 109)) => {
                let bounds = self.canvas.draw.bounds;
                let view = self.editor.view(bounds.width(), bounds.height());
                if view.parallel {
                    self.editor
                        .zoom(&view, None, if key == 107 { 1. } else { -1. });
                }
            }
            Event::Key(46) => self.editor.execute(Action::Remove),
            Event::Key(122) => self.editor.execute(Action::Preview),
            Event::AltKey(0xc0)
                if !self.captured && !self.editor.preview && !self.editor.home.active =>
            {
                self.editor.execute(Action::OutputLog)
            }
            Event::AltKey(key @ (50 | 51 | 52 | 54 | 57)) if !self.captured => {
                use ue_engine::EViewModeIndex as View;
                self.editor.execute(match key {
                    50 => Action::ViewMode(View::BrushWireframe),
                    51 => Action::ViewMode(View::Unlit),
                    52 => Action::ViewMode(View::Lit),
                    54 => Action::ViewMode(View::LightingOnly),
                    _ => Action::MeshEdges,
                });
            }
            Event::AltKey(83) if !self.captured => self.editor.execute(Action::Simulate),
            Event::AltKey(80) if !self.captured => self.editor.execute(self.editor.repeat_play()),
            Event::RawMouse(_) | Event::ShiftKey(_) | Event::AltKey(_) | Event::Key(_) => {}
            Event::Blur => {
                self.console_key = false;
                self.editor.dismiss_drawers();
                self.editor.blur();
                self.anchor = None;
                self.frustum = None;
                self.dragging = false;
                self.editor.end_axis();
                if let Some(Action::Scrub(field, axis)) = self.axis
                    && self.editor.numeric.clicked()
                {
                    self.editor.edit_number(field, axis);
                }
                self.axis = None;
                self.slider = None;
                self.scroll_grab = None;
                self.log_grab = None;
                self.text_grab = None;
                self.eye_grab = None;
            }
        }
        Ok(true)
    }
}

/// Initialize native platform services and run the editor on the UI thread.
fn main() -> Result<(), String> {
    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let (device, records) = level_editor::FOutputDevice::channel();
    let writer = std::io::stdout.and(move || device.clone());
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .try_init()
        .map_err(|e| format!("Tracing initialization failed: {e}"))?;
    slate_core::font::FCompositeFont::initialize().map_err(|e| format!("Editor typefaces: {e}"))?;
    match slate_core::app_style::FAppStyle::mount_asset_icons() {
        Ok(count) => tracing::info!(count, "Indexed Starship asset brushes"),
        Err(error) => tracing::warn!(%error,"Class icon mount unavailable"),
    }
    match slate_core::FTextLocalizationManager::initialize(true) {
        Ok(manager) => {
            tracing::info!(culture=%manager.culture.name,resources=manager.resources.len(),"Loaded localization")
        }
        Err(e) => tracing::warn!(reason=%e,"Using English UI fallback"),
    }
    let mut options = Options::parse().map_err(|e| format!("Editor options failed: {e}"))?;
    let mut start_home = false;
    if options.project.is_none()
        && options.capture.is_none()
        && options.on_f9.is_none()
        && !options.exit_after_frame
        && !options.play_in_editor
    {
        (start_home, options.project) = level_editor::SHomeScreen::startup()
            .map_err(|e| format!("Read startup project: {e}"))?;
    }
    let app =
        if options.capture.is_some() || (options.exit_after_frame && options.dump_gpu.is_some()) {
            FWindowsApplication::for_capture()
        } else {
            FWindowsApplication::new()
        }
        .map_err(|e| format!("Win32 initialization failed: {e}"))?;
    let mut editor = EditorWindow::open(&app.window, &options)
        .map_err(|e| format!("Editor startup failed: {e}"))?;
    if start_home {
        editor
            .editor
            .execute(Action::Home(level_editor::EHomeAction::Navigate(
                level_editor::EHomeSection::Home,
            )));
    }
    use level_editor::EPlaySessionState;
    let drain = |editor: &mut EditorWindow| {
        for line in records.try_iter() {
            editor.editor.append_log(&line);
        }
    };
    if options.play_in_editor {
        editor.editor.execute(Action::PlayInViewport);
        if editor.editor.play_state != EPlaySessionState::Requested {
            return Err("Expected an open project viewport".into());
        }
    }
    loop {
        if editor.editor.play_state != EPlaySessionState::Requested {
            app.run(|event| {
                drain(&mut editor);
                let keep = editor
                    .event(&app.window, &mut options, event)
                    .map_err(|e| format!("Editor event: {e}"))?;
                Ok(keep && editor.editor.play_state != EPlaySessionState::Requested)
            })
            .map_err(|e| format!("Editor stopped: {e}"))?;
        }
        if editor.editor.play_state != EPlaySessionState::Requested {
            break;
        }
        match editor.play_level(&app, &mut options, drain) {
            Ok(false) => break,
            Ok(true) => {}
            Err(e) if options.play_in_editor => return Err(format!("Start PIE: {e}")),
            Err(e) => tracing::error!(reason=%e,"Play session ended"),
        }
        editor.editor.execute(Action::StopPlaySession);
        app.window
            .invalidate()
            .map_err(|e| format!("Restore editor viewport: {e}"))?;
    }
    editor
        .editor
        .save_layout()
        .map_err(|e| format!("Persist editor layout: {e}"))
}
