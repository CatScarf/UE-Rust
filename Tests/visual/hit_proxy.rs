use ue_engine::{FSceneView, UWorld};

/// Compare cropped hardware identifiers with mesh and analytic intersections.
pub fn run(
    renderer: &mut renderer::FSceneRenderer,
    view: &FSceneView,
    grid: &UWorld,
) -> Result<(), String> {
    let pick = |r: &mut renderer::FSceneRenderer, world: &UWorld, rect| {
        r.actors_in_hit_proxy(view, world, rect)
            .map_err(|e| format!("Select {rect:?}: {e}"))
    };
    let point = ue_core::FIntPoint { x: 37, y: 39 };
    let expected = view
        .pick(grid, point)
        .ok_or("Expected a grid triangle under the cursor")?;
    let one = pick(renderer, grid, [37, 39, 38, 40]).map_err(|e| format!("Grid pixel: {e}"))?;
    assert_eq!(one, [expected]);
    let mut world = UWorld::default();
    world.spawn_box("Front", [0., -100., 0.], [36., 40., 36.]);
    world.spawn_box("Behind", [0., 150., 0.], [48., 40., 48.]);
    world.spawn_box("Right", [38., 0., 0.], [12., 10., 12.]);
    let center = [29, 25, 38, 39];
    let hits = pick(renderer, &world, center).map_err(|e| format!("Occlusion: {e}"))?;
    assert_eq!(hits, [0]);
    let all = pick(renderer, &world, [-10, -20, 100, 99])
        .map_err(|e| format!("Clipped rectangle: {e}"))?;
    assert_eq!(all, [0, 1, 2]);
    world.actors[0].visible = false;
    let rear = pick(renderer, &world, center).map_err(|e| format!("Hidden front: {e}"))?;
    assert_eq!(rear, [1]);
    let clear =
        pick(renderer, &world, [0, 0, 4, 7]).map_err(|e| format!("Empty selection: {e}"))?;
    assert!(clear.is_empty());
    Ok(())
}
