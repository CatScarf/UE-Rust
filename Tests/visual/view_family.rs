use super::{Channel, FSceneView, UWorld};
use renderer::{FRenderTimings, FSceneRenderer};
use ue_core::FIntRect;
use ue_engine::EViewModeIndex;

const SIZE: usize = 64;

/// Read one offscreen frame, retaining actual pass counts alongside the image.
fn capture(
    renderer: &mut FSceneRenderer,
    world: &UWorld,
    views: &[FSceneView],
) -> Result<(Vec<u8>, FRenderTimings), String> {
    let mut stats = FRenderTimings::default();
    let slate = [0; SIZE * SIZE * 4];
    let pixels = renderer
        .render_timed(
            views,
            world,
            (SIZE as u32, SIZE as u32),
            &slate,
            true,
            &mut stats,
        )
        .map_err(|e| format!("Render {} views: {e}", views.len()))?
        .ok_or("Missing family pixels")?;
    Ok((pixels, stats))
}

/// Compare every pixel inside each independent scissor with a standalone draw.
fn compare(
    renderer: &mut FSceneRenderer,
    world: &UWorld,
    views: &[FSceneView],
) -> Result<(), String> {
    let mut expected = vec![0; SIZE * SIZE * 4];
    let mut expected_views = 0;
    let mut triangles = 0;
    for view in views {
        let (pixels, stats) = capture(renderer, world, std::slice::from_ref(view))
            .map_err(|e| format!("Reference pane: {e}"))?;
        expected_views += stats.gbuffer_views;
        triangles += stats.gbuffer_triangles;
        let r = view.rect;
        for y in r.min.y..r.max.y {
            let start = 4 * (y as usize * SIZE + r.min.x as usize);
            let end = start + 4 * r.width() as usize;
            expected[start..end].copy_from_slice(&pixels[start..end]);
        }
    }
    for _ in 0..2 {
        let (actual, stats) =
            capture(renderer, world, views).map_err(|e| format!("Combined panes: {e}"))?;
        if stats.gbuffer_views != expected_views
            || stats.gbuffer_triangles != triangles
            || expected_views < 2
        {
            return Err(format!(
                "Rasterized {} of {expected_views} views, {} of {triangles} triangles",
                stats.gbuffer_views, stats.gbuffer_triangles
            ));
        }
        if let Some(index) = expected
            .as_chunks::<4>()
            .0
            .iter()
            .zip(actual.as_chunks::<4>().0.iter())
            .position(|(a, b)| a != b)
        {
            let range = index * 4..index * 4 + 4;
            return Err(format!(
                "Pixel {},{} differs: {:?} vs {:?}",
                index % SIZE,
                index / SIZE,
                &expected[range.clone()],
                &actual[range]
            ));
        }
    }
    Ok(())
}

/// Exercise mixed raster, fallback and wireframe panes across resize, reorder and camera changes.
pub(super) fn run(
    renderer: &mut FSceneRenderer,
    world: &UWorld,
    camera: &FSceneView,
) -> Result<(), String> {
    let mut views = Vec::new();
    for (i, channel) in [
        Channel::BaseColor,
        Channel::Metallic,
        Channel::WorldNormal,
        Channel::Roughness,
    ]
    .into_iter()
    .enumerate()
    {
        let mut view = camera.clone();
        let x = if i % 2 == 0 { (0, 29) } else { (29, 64) };
        let y = if i < 2 { (0, 33) } else { (33, 64) };
        view.rect = FIntRect::new(x.0, y.0, x.1, y.1);
        view.center = [(x.0 + x.1) as f32 * 0.5, (y.0 + y.1) as f32 * 0.5];
        view.focal = 300.;
        view.buffer = channel;
        view.mode = EViewModeIndex::VisualizeBuffer;
        views.push(view)
    }
    compare(renderer, world, &views).map_err(|e| format!("Four channels: {e}"))?;
    views[0].mode = EViewModeIndex::BrushWireframe;
    views[2].parallel = true;
    views[2].focal = 0.2;
    views[3].origin[0] += 25.;
    compare(renderer, world, &views).map_err(|e| format!("Mixed paths: {e}"))?;
    views.rotate_left(2);
    compare(renderer, world, &views).map_err(|e| format!("Reordered paths: {e}"))?;
    eprintln!("GBuffer family four-pane, mixed and reordered pixel comparisons passed");
    let mut near = views[1].clone();
    near.origin = [0., 50., 0.];
    near.focal = 12.;
    let (_, stats) =
        capture(renderer, world, &[near]).map_err(|e| format!("Near plane culling: {e}"))?;
    if stats.culled_primitives != 1 || stats.gbuffer_triangles != 1 {
        return Err(format!(
            "Expected one visible triangle and one culled primitive: {}/{}",
            stats.gbuffer_triangles, stats.culled_primitives
        ));
    }
    Ok(())
}
