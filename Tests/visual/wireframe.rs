use ue_core::FIntRect;
use ue_engine::{EViewModeIndex, FSceneView, UWorld};

/// Verify both packed and padded FP16 targets, pane isolation and Slate occlusion.
pub fn run(
    renderer: &mut renderer::FSceneRenderer,
    view: &FSceneView,
    world: &UWorld,
) -> Result<(), String> {
    let mut first = view.clone();
    first.mode = EViewModeIndex::BrushWireframe;
    first.rect = FIntRect::new(0, 0, 64, 64);
    first.center = [32., 32.];
    first.selected = None;
    first.focal = 400.;
    let mut second = first.clone();
    second.rect = FIntRect::new(64, 0, 127, 64);
    second.center = [96., 32.];
    second.selected = Some(0);
    let mut slate = vec![0; 127 * 64 * 4];
    slate[0..4].copy_from_slice(&[11, 56, 123, 255]);
    let frame =
        |r: &mut renderer::FSceneRenderer, views: &[FSceneView]| -> Result<Vec<u8>, String> {
            r.render_timed(
                views,
                world,
                (127, 64),
                &slate,
                true,
                &mut renderer::FRenderTimings::default(),
            )
            .map_err(|e| format!("Wireframe render: {e}"))?
            .ok_or_else(|| "Missing wireframe readback".into())
        };
    let views = [first, second];
    let a = frame(renderer, &views).map_err(|e| format!("Initial wireframe: {e}"))?;
    assert_eq!(a[..4], [11, 56, 123, 255]);
    let mut lines = [0usize; 2];
    for (i, &[b, g, r, _]) in a.as_chunks::<4>().0.iter().enumerate().skip(1) {
        if r == 0 && g == 0 && b == 0 {
            continue;
        }
        let pane = usize::from(i % 127 >= 64);
        lines[pane] += 1;
        if (pane == 0 && !(b > 0 && g > 0 && r == 0)) || (pane == 1 && !(g > b && r > b)) {
            return Err(format!(
                "Unexpected wire color {r}/{g}/{b} in pane {pane} at {i}"
            ));
        }
    }
    if lines.iter().any(|&n| n == 0 || n > 512) {
        return Err(format!("Expected two sparse triangle outlines: {lines:?}"));
    }
    let b = frame(renderer, &views).map_err(|e| format!("Retained wireframe: {e}"))?;
    assert!(a == b);
    Ok(())
}
