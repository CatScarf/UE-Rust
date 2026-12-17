use crate::Options;
use application_core::{Event, FWindowsApplication};
use slate_core::FSlateWindowElementList;
use slate_rhi_renderer::FSlateRHIRenderer;
use ue_engine::{FSceneView, UWorld};

/// Present a possessed pawn or an orbiting spectator in the runtime viewport.
pub fn run(
    mut world: UWorld,
    mut options: Options,
    settings: ue_engine::FPostProcessSettings,
    mut player: Option<crate::player::FLocalPlayer<'_>>,
) -> Result<(), String> {
    if let Some(local) = &mut player {
        local
            .prepare_character()
            .map_err(|e| format!("Load runtime mesh: {e}"))?;
    }
    let app = FWindowsApplication::with_title("UE-Rust | UnrealGame")
        .map_err(|e| format!("Game window creation failed: {e}"))?;
    let window = &app.window;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let shaders = render_core::shader::FShaderMap::load(&root)
        .map_err(|e| format!("Game shaders missing: {e}"))?;
    let backend = d3d12_rhi::FD3D12DynamicRHI::new(window, &shaders)
        .map_err(|e| format!("D3D12 runtime initialization failed: {e}"))?;
    let mut scene = renderer::FSceneRenderer::new(Box::new(backend));
    scene.quality = ue_engine::scalability::FQualityLevels::load(options.project.as_deref(), false)
        .map_err(|e| format!("Load runtime scalability settings: {e}"))?;
    let mut slate = FSlateRHIRenderer::default();
    let (center, extent) = world.frame(None).ok_or("No visible actors")?;
    let (mut yaw, mut pitch, mut zoom) = (0.62_f32, 0.63_f32, 1_f32);
    let mut drag = None;
    let mut viewport = ue_engine::FSceneViewport::new(window);
    let mut capture_on_activate = true;
    let result = app
        .run(|event| {
            if let Some(local) = &mut player {
                if viewport.lost_focus() || matches!(event, Event::Blur) {
                    capture_on_activate = matches!(event, Event::Blur) || !window.focused();
                    local.blur();
                    viewport
                        .on_focus_lost()
                        .map_err(|e| format!("Runtime focus: {e}"))?;
                }
                if !local.show_cursor()
                    && !viewport.captured()
                    && !options.exit_after_frame
                    && window.focused()
                    && ((capture_on_activate && matches!(event, Event::Paint))
                        || matches!(
                            event,
                            Event::Button(true, ..)
                                | Event::RightButton(true, ..)
                                | Event::MiddleButton(true, ..)
                        ))
                {
                    let (w, h) = window
                        .size()
                        .map_err(|e| format!("Runtime capture extent: {e}"))?;
                    if w > 0 && h > 0 {
                        capture_on_activate = false;
                        viewport
                            .acquire_focus_and_capture((w / 2) as i32, (h / 2) as i32)
                            .map_err(|e| format!("Runtime pointer: {e}"))?;
                    }
                }
                if local
                    .viewport_input(&viewport, &event)
                    .map_err(|e| format!("Runtime player input: {e}"))?
                {
                    return Ok(true);
                }
            }
            match event {
                Event::Paint => {
                    let (w, h) = window
                        .size()
                        .map_err(|e| format!("Runtime size failed: {e}"))?;
                    if w == 0 || h == 0 {
                        return Ok(true);
                    }
                    let mut list = FSlateWindowElementList::new(w as i32, h as i32);
                    list.viewport(list.bounds);
                    let mut view = FSceneView::orbit(list.bounds, yaw, pitch, zoom);
                    view.near_clip_plane = world
                        .near_clip_plane
                        .unwrap_or(FSceneView::DEFAULT_NEAR_CLIP_PLANE);
                    view.grid = false;
                    if let Some(local) = &mut player {
                        let pose = local
                            .tick(&world)
                            .map_err(|e| format!("Game player: {e}"))?;
                        local
                            .publish(&mut world)
                            .map_err(|e| format!("Game publication: {e}"))?;
                        view.post_process =
                            world.post_process_settings(pose.cam_position, settings.clone());
                        local.configure_view(&mut view, pose);
                        local.set_view(&view);
                        window
                            .set_hand_cursor(local.hand_cursor())
                            .map_err(|e| format!("Game cursor: {e}"))?;
                    } else {
                        view.frame(center, extent);
                        view.post_process =
                            world.post_process_settings(view.origin, settings.clone());
                    }
                    if let Some(local) = &mut player {
                        let viewport = list.bounds;
                        local
                            .draw_hud(&mut list, viewport)
                            .map_err(|e| format!("Runtime HUD: {e}"))?;
                        let character = local
                            .draw_character(&world, &view)
                            .map_err(|e| format!("Runtime character: {e}"))?;
                        scene
                            .backend
                            .set_mesh_preview(character)
                            .map_err(|e| format!("Stage runtime mesh: {e}"))?;
                    }
                    let ui = slate
                        .draw(&list)
                        .map_err(|e| format!("Runtime viewport failed: {e}"))?;
                    let frame = scene
                        .render(&view, &world, (w, h), ui, options.capture.is_some())
                        .map_err(|e| format!("Game render failed: {e}"))?;
                    if let Some(path) = options.capture.take() {
                        slate
                            .capture(&path, &frame.ok_or("Missing runtime readback")?)
                            .map_err(|e| format!("Game capture failed: {e}"))?;
                        tracing::info!(?path, w, h, dpi = window.dpi(), "Saved game viewport");
                    }
                    if player.is_some() && window.focused() && !options.exit_after_frame {
                        window
                            .invalidate()
                            .map_err(|e| format!("Schedule next player frame: {e}"))?;
                    }
                    return Ok(!options.exit_after_frame);
                }
                Event::Button(true, x, y, _) | Event::DoubleClick(x, y, _) if player.is_none() => {
                    window
                        .capture()
                        .map_err(|e| format!("Game pointer capture failed: {e}"))?;
                    drag = Some((x, y));
                }
                Event::Button(false, ..) | Event::Blur if player.is_none() => {
                    drag = None;
                    if window.has_capture() {
                        window
                            .release_capture()
                            .map_err(|e| format!("Game capture release failed: {e}"))?;
                    }
                }
                Event::Pointer(x, y) if player.is_none() && window.has_capture() => {
                    if let Some((a, b)) = drag.replace((x, y)) {
                        yaw += (x - a) as f32 * 0.008;
                        pitch = (pitch + (y - b) as f32 * 0.008).clamp(-1.54, 1.54);
                    }
                }
                Event::Wheel(n, ..) => zoom = (zoom * 1.12_f32.powf(n)).clamp(0.1, 20.),
                Event::Key(27) => return Ok(false),
                Event::Key(key) | Event::ControlKey(key) => {
                    if let Some(local) = &mut player {
                        local.keyboard(key, true)
                    }
                }
                Event::KeyUp(key) => {
                    if let Some(local) = &mut player {
                        local.keyboard(key, false)
                    }
                }
                _ => {}
            }
            Ok(true)
        })
        .map_err(|e| format!("Game window stopped: {e}"));
    viewport
        .on_focus_lost()
        .map_err(|e| format!("Close game viewport: {e}"))?;
    result
}
