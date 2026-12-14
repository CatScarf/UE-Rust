use renderer::FTranslucencyLightingVolume;
use ue_engine::{FSceneView, UWorld};

/// Exercise repeated trilinear sampling across both cascades with the active map's lights.
pub fn measure(world: &UWorld, view: &FSceneView) -> Result<(), String> {
    let mut volume =
        FTranslucencyLightingVolume::new(world, view).map_err(|e| format!("Create volume: {e}"))?;
    let normal = view.forward.map(|v| -v);
    let positions: Vec<_> = (0..512)
        .map(|i| {
            let distance = 32. + i as f32 * 8.;
            std::array::from_fn(|k| {
                view.origin[k]
                    + view.forward[k] * distance
                    + view.right[k] * ((i % 8) as f32 - 3.5) * 16.
            })
        })
        .collect();
    let evaluate = |grid: &mut FTranslucencyLightingVolume| {
        let mut sum = [0_f32; 3];
        for &position in &positions {
            let value = grid.sample(position, normal, 1.);
            for (s, v) in sum.iter_mut().zip(value) {
                *s += v
            }
        }
        sum
    };
    let start = std::time::Instant::now();
    let reference = evaluate(&mut volume);
    let cold = start.elapsed();
    let cells = volume.resident_cells();
    let start = std::time::Instant::now();
    for _ in 0..4 {
        if evaluate(&mut volume) != reference || volume.resident_cells() != cells {
            return Err("Stable translucent draws did not reuse their light samples".into());
        }
    }
    let warm = start.elapsed() / 4;
    if cells.contains(&0) || reference.iter().any(|v| !v.is_finite() || *v < 0.) {
        return Err(format!(
            "Invalid volume: {cells:?} cells, diffuse {reference:?}"
        ));
    }
    eprintln!("Translucency volume 512 samples {cells:?} cells cold={cold:?} warm={warm:?}");
    Ok(())
}
