use crate::Options;
use application_core::{Event, FWindowsApplication};
use slate_core::FSlateWindowElementList;
use slate_rhi_renderer::FSlateRHIRenderer;
use ue_engine::{FSceneView, UWorld};

/// Present a possessed pawn or an orbiting spectator in the runtime viewport.
pub fn run(
    world: UWorld,
    mut options: Options,
    settings: ue_engine::FPostProcessSettings,
    mut player: Option<crate::player::FLocalPlayer<'_>>,
) -> Result<(), String> {
    let app = FWindowsApplication::with_title("UE-Rust | UnrealGame")
        .map_err(|e| format!("Game window creation failed: {e}"))?;
    let window = &app.window;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let shaders = render_core::shader::FShaderMap::load(&root)
        .map_err(|e| format!("Game shaders missing: {e}"))?;
    let backend = d3d12_rhi::FD3D12DynamicRHI::new(window, &shaders)
        .map_err(|e| format!("D3D12 runtime initialization failed: {e}"))?;
    let mut scene = renderer::FSceneRenderer::new(Box::new(backend));
    let mut slate = FSlateRHIRenderer::default();
    let (center, extent) = world.frame(None).ok_or("No visible actors")?;
    let (mut yaw, mut pitch, mut zoom) = (0.62_f32, 0.63_f32, 1_f32);
    let mut drag = None;
    app.run(|event| {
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
                view.post_process = settings;
                view.grid = false;
                if let Some(local) = &mut player {
                    let pose = local
                        .tick(&world)
                        .map_err(|e| format!("Game player: {e}"))?;
                    view.perspective(pose, 1.);
                } else {
                    view.frame(center, extent);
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
            Event::Button(true, x, y, _) | Event::DoubleClick(x, y, _) => {
                window
                    .capture()
                    .map_err(|e| format!("Game pointer capture failed: {e}"))?;
                drag = Some((x, y));
            }
            Event::Button(false, ..) | Event::Blur => {
                if matches!(event, Event::Blur)
                    && let Some(local) = &mut player
                {
                    local.blur()
                }
                drag = None;
                if window.has_capture() {
                    window
                        .release_capture()
                        .map_err(|e| format!("Game capture release failed: {e}"))?;
                }
            }
            Event::Pointer(x, y) if window.has_capture() => {
                if let Some((a, b)) = drag.replace((x, y)) {
                    if let Some(local) = &mut player {
                        local.mouse(x - a, y - b)
                    } else {
                        yaw += (x - a) as f32 * 0.008;
                        pitch = (pitch + (y - b) as f32 * 0.008).clamp(-1.54, 1.54);
                    }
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
    .map_err(|e| format!("Game window stopped: {e}"))
}
