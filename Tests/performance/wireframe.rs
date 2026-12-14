use renderer::{FRenderTimings, FSceneRenderer};
use std::time::Duration;
use ue_engine::{FSceneView, UWorld};

/// Sample moving wireframe views after resource creation and exclude all readback work.
pub fn measure(
    renderer: &mut FSceneRenderer,
    source: &FSceneView,
    world: &UWorld,
    size: (u32, u32),
    ui: &[u8],
) -> Result<(Duration, Duration), String> {
    let mut view = source.clone();
    view.mode = ue_engine::EViewModeIndex::BrushWireframe;
    let mut cpu = [Duration::ZERO; 3];
    let mut gpu = cpu;
    for i in 0..=cpu.len() {
        view.origin[0] += 1.;
        let mut timing = FRenderTimings::default();
        renderer
            .render_timed(
                std::slice::from_ref(&view),
                world,
                size,
                ui,
                false,
                &mut timing,
            )
            .map_err(|e| format!("Wireframe frame {i}: {e}"))?;
        let query = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing wireframe timestamps")?;
        if query.primary.is_zero() || !query.readback.is_zero() || query.slate_upload_bytes != 0 {
            return Err(format!("Unexpected wireframe submission {query:?}"));
        }
        if i != 0 {
            cpu[i - 1] = timing.scene;
            gpu[i - 1] = query.primary;
        }
    }
    cpu.sort_unstable();
    gpu.sort_unstable();
    Ok((cpu[1], gpu[1]))
}
