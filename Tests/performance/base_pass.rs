use renderer::{FRenderTimings, FSceneRenderer};
use std::time::Duration;
use ue_engine::{ESceneTextureId, EViewModeIndex, FSceneView, UWorld};

/// Time two moving source-mesh views without changing the original project's material bindings.
pub fn measure(
    renderer: &mut FSceneRenderer,
    source: &FSceneView,
    world: &UWorld,
    size: (u32, u32),
    ui: &[u8],
) -> Result<(), String> {
    let mut pair = [source.clone(), source.clone()];
    let r = source.rect;
    let middle = r.min.x + r.width() / 2;
    pair[0].rect.max.x = middle;
    pair[1].rect.min.x = middle;
    for (view, channel) in pair
        .iter_mut()
        .zip([ESceneTextureId::BaseColor, ESceneTextureId::Roughness])
    {
        view.mode = EViewModeIndex::VisualizeBuffer;
        view.buffer = channel;
        view.selected = None;
        view.additional_selected.clear();
        view.center[0] = (view.rect.min.x + view.rect.max.x) as f32 * 0.5;
        view.focal *= view.rect.width() as f32 / r.width() as f32;
    }
    let mut cpu = [Duration::ZERO; 3];
    let mut gpu = cpu;
    let mut stats = FRenderTimings::default();
    for i in 0..=cpu.len() {
        for view in &mut pair {
            view.origin[0] += 1.;
        }
        renderer
            .render_timed(&pair, world, size, ui, false, &mut stats)
            .map_err(|e| format!("Two-view frame {i}: {e}"))?;
        let times = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing GBuffer timestamps")?;
        if !times.readback.is_zero() || times.slate_upload_bytes != 0 {
            return Err(format!("Redundant transfer {times:?}"));
        }
        if i > 0 {
            cpu[i - 1] = stats.scene;
            gpu[i - 1] = times.primary;
        }
    }
    cpu.sort_unstable();
    gpu.sort_unstable();
    eprintln!(
        "GBuffer views={}/2 triangles={} culled={} CPU={:?} raster={:?}",
        stats.gbuffer_views, stats.gbuffer_triangles, stats.culled_primitives, cpu[1], gpu[1]
    );
    Ok(())
}
