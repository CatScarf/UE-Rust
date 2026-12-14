use renderer::{FRenderTimings, FSceneRenderer};
use ue_core::{FIntRect, transform::FTransform};
use ue_engine::{FSceneView, UWorld, mesh};

/// Generate a tessellated plane with shared vertices and predictable acceleration structure size.
fn plane(side: usize) -> mesh::FMeshDescription {
    let stride = side + 1;
    let mut positions = Vec::with_capacity(stride * stride);
    let mut triangles = Vec::with_capacity(2 * side * side);
    for i in 0..=side {
        for j in 0..=side {
            positions.push([i as f32, 0., j as f32]);
            if i < side && j < side {
                let p = i * stride + j;
                triangles.push([p, p + stride, p + 1]);
                triangles.push([p + 1, p + stride, p + stride + 1]);
            }
        }
    }
    mesh::FMeshDescription {
        positions,
        triangles,
        normals: vec![],
        tangents: vec![],
        uv0: vec![],
        polygon_groups: vec![],
        materials: vec![],
    }
}

/// Give every component a separate immutable allocation of equal byte length.
fn scene() -> Result<UWorld, String> {
    let source = plane(32);
    let mut world = UWorld::default();
    let mut components = Vec::new();
    for i in 0..8 {
        let mut pose = FTransform::identity();
        pose.translation = [f64::from(i) * 32. - 128., 0., -16.];
        let name = format!("Panel {i}");
        let shape = mesh::FStaticMeshInstance::source(name.clone(), &source, pose)
            .map_err(|e| format!("Build panel {i}: {e}"))?;
        world.spawn_box(&name, shape.center, shape.size.map(|s| s.max(1.)));
        components.push(Some(shape));
    }
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Source,
        components,
        unresolved: vec![],
    });
    Ok(world)
}

/// Measure the actual D3D12 scene copy commands separately from view setup and UI traffic.
pub fn measure(renderer: &mut FSceneRenderer, size: (u32, u32)) -> Result<(), String> {
    let mut world = scene().map_err(|e| format!("Construct upload benchmark: {e}"))?;
    let mut view = FSceneView::orbit(FIntRect::new(0, 0, 64, 64), 0., 0., 1.);
    view.grid = false;
    view.editor = false;
    view.post_process.lumen_gi = false;
    let slate = vec![0; size.0 as usize * size.1 as usize * 4];
    let mut draw = |world: &UWorld, view: &FSceneView| -> Result<_, String> {
        let mut stats = FRenderTimings::default();
        renderer
            .render_timed(
                std::slice::from_ref(view),
                world,
                size,
                &slate,
                false,
                &mut stats,
            )
            .map_err(|e| format!("Submit residency probe: {e}"))?;
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing upload counters")?;
        Ok((stats.scene_bytes, gpu.scene_upload_bytes, stats.scene))
    };
    let (total, cold, _) = draw(&world, &view).map_err(|e| format!("Initial scene: {e}"))?;
    let (_, idle, _) = draw(&world, &view).map_err(|e| format!("Stationary scene: {e}"))?;
    view.origin[0] += 5.;
    let (_, moved, elapsed) = draw(&world, &view).map_err(|e| format!("Camera movement: {e}"))?;
    let shape = world
        .geometry
        .as_mut()
        .and_then(|scene| scene.components.first_mut())
        .and_then(Option::as_mut)
        .ok_or("Missing first panel")?;
    let bytes = shape.ray_tracing_geometry().bytes().len();
    let mut target = FTransform::identity();
    target.translation[0] = 1.;
    shape
        .transform(FTransform::identity(), target)
        .map_err(|e| format!("Move first panel: {e}"))?;
    world.actors[0].location = shape.center;
    let (_, changed, _) = draw(&world, &view).map_err(|e| format!("Moved geometry: {e}"))?;
    eprintln!(
        "Scene residency total={total} cold={cold} idle={idle} camera={moved} mesh={changed} block={bytes} prepare={elapsed:?}"
    );
    if cold != total
        || idle != 0
        || moved == 0
        || moved > total - 8 * bytes
        || changed < bytes
        || changed > total - 7 * bytes
    {
        return Err(format!(
            "Unexpected scene transfer sizes {cold}/{idle}/{moved}/{changed}, block={bytes}, total={total}"
        ));
    }
    Ok(())
}
