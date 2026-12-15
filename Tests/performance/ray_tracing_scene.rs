use renderer::ray_tracing_scene::FRayTracingScene;

/// Check reuse during camera motion and invalidate the hierarchy on an instance edit.
pub fn measure() -> Result<(), String> {
    let mut world = ue_engine::UWorld::default();
    for i in 0..1024 {
        world.spawn_box(
            "Section",
            [(i % 32) as f32 * 100., (i / 32) as f32 * 100., 0.],
            [64., 64., 4.],
        );
    }
    let mut scene = FRayTracingScene::default();
    let batch: Vec<_> = world.actors.iter().collect();
    let start = std::time::Instant::now();
    if scene.update(&batch).map_err(|e| format!("Build: {e}"))?
        || scene.row_count() != batch.len() * 4 - 2
    {
        return Err("Incomplete initial ray hierarchy".into());
    }
    let build = start.elapsed();
    let start = std::time::Instant::now();
    for _ in 0..64 {
        if !scene
            .update(std::hint::black_box(&batch))
            .map_err(|e| format!("Reuse: {e}"))?
        {
            return Err("Unchanged scene rebuilt its hierarchy".into());
        }
    }
    let reuse = start.elapsed() / 64;
    world.actors[0].location[2] += 100.;
    let moved: Vec<_> = world.actors.iter().collect();
    if scene.update(&moved).map_err(|e| format!("Refresh: {e}"))? {
        return Err("Moved instance retained stale bounds".into());
    }
    eprintln!(
        "Ray scene rows={} build={build:?} reuse={reuse:?}",
        scene.row_count()
    );
    Ok(())
}
