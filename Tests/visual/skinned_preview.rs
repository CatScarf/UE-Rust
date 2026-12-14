use rhi::{FRHIMeshPreview, FSimpleElementVertex};
use slate_core::{FSlateWindowElementList, Rect};

/// Verify depth order, overlay clipping and release of a posed mesh on a real backbuffer.
pub fn run(shaders: &render_core::shader::FShaderMap) -> Result<(), String> {
    let device = d3d12_rhi::FD3D12DynamicRHI::offscreen((32, 24), shaders)
        .map_err(|e| format!("Mesh device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(device));
    let mut slate = slate_rhi_renderer::FSlateRHIRenderer::default();
    let world = ue_engine::UWorld::default();
    let mut vertices = Vec::new();
    for (z, color) in [(0.8, [255; 4]), (0.2, [0, 0, 0, 255])] {
        for [x, y] in [[-1., -1.], [-1., 1.], [1., -1.], [1., 1.]] {
            vertices.push(FSimpleElementVertex {
                position: [x, y, z],
                uv: [0.; 2],
                color,
                id: [0; 4],
            });
        }
    }
    let vertices: std::sync::Arc<[_]> = vertices.into();
    let indices: std::sync::Arc<[u32]> = [0, 1, 2, 1, 3, 2, 4, 5, 6, 5, 7, 6].into();
    let mut blockers = vertices[..4].to_vec();
    for v in &mut blockers {
        v.position[0] = v.position[0] * 0.5 - 0.5;
        v.position[2] = 0.95;
    }
    let depth = rhi::FRHIMeshDepth {
        vertices: blockers.into(),
        indices: indices[..6].into(),
        transform: std::array::from_fn(|i| std::array::from_fn(|j| if i == j { 1. } else { 0. })),
    };
    for (enabled, occluded) in [(true, false), (true, true), (true, true), (false, false)] {
        let mut list = FSlateWindowElementList::new(32, 24);
        list.fill(list.bounds, 0x181818);
        list.fill(Rect::new(4, 4, 28, 20), 0x303030);
        list.fill(Rect::new(16, 8, 30, 14), 0x909090);
        let request = enabled.then(|| FRHIMeshPreview {
            scene_depth: occluded.then(|| depth.clone()),
            rect: [4, 4, 28, 20],
            regions: Vec::new(),
            vertices: vertices.clone(),
            indices: indices.clone(),
            transform: std::array::from_fn(|i| {
                std::array::from_fn(|j| if i == j { 1. } else { 0. })
            }),
        });
        slate
            .stage_mesh(&list, renderer.backend.as_mut(), request)
            .map_err(|e| format!("Stage test mesh: {e}"))?;
        let ui = slate
            .draw_window(list)
            .map_err(|e| format!("Prepare mesh layers: {e}"))?;
        let out = renderer
            .render_timed(
                &[],
                &world,
                (32, 24),
                ui,
                true,
                &mut renderer::FRenderTimings::default(),
            )
            .map_err(|e| format!("Draw test mesh: {e}"))?
            .ok_or("No mesh capture")?;
        for y in 0..24 {
            for x in 0..32 {
                let offset = (y * 32 + x) * 4;
                let mesh = enabled
                    && (!occluded || x >= 16)
                    && (4..28).contains(&x)
                    && (4..20).contains(&y)
                    && !((16..30).contains(&x) && (8..14).contains(&y));
                let expected = if mesh { 255 } else { ui[offset] };
                if out[offset].abs_diff(expected) > 1 {
                    return Err(format!(
                        "Mesh enabled={enabled} at {x},{y}: {} vs {expected}",
                        out[offset]
                    ));
                }
            }
        }
    }
    Ok(())
}
