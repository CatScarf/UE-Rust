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
        colors: Vec::new(),
        positions,
        triangles,
        normals: vec![],
        tangents: vec![],
        extra_uvs: Vec::new(),
        uv0: vec![],
        polygon_groups: vec![],
        materials: vec![],
    }
}

/// Exercise smooth islands and vertex storage on a shared-index plane outside the draw timing.
pub(super) fn measure_build() -> Result<(), String> {
    let mut source = plane(32);
    let begin = std::time::Instant::now();
    static_mesh_description::FStaticMeshOperations::recompute_normals(
        &mut source,
        &Default::default(),
        true,
    )
    .map_err(|e| format!("Build weighted plane: {e}"))?;
    let smooth = begin.elapsed();
    if source.normals.len() != source.triangles.len()
        || source.normals.as_flattened().iter().any(|n| n[1] < 0.9999)
    {
        return Err("Invalid shared normals in mesh build".into());
    }
    let encode = std::time::Instant::now();
    nanite_builder::FNormalEncoding::new(-1).build(&mut source.normals);
    let packed = encode.elapsed();
    let position_start = std::time::Instant::now();
    let grid = nanite_builder::FPositionGrid::from_leaves(
        &source.positions,
        source
            .triangles
            .chunks(nanite_builder::FPositionGrid::MAX_TRIANGLES),
        i32::MIN,
    )
    .map_err(|e| format!("Build shared plane grid: {e}"))?;
    grid.apply(&mut source.positions);
    let positions = position_start.elapsed();
    if source.positions[32] != [0., 0., 32.] || grid.precision() != 4 {
        return Err("Unexpected plane position quantization".into());
    }
    if source.normals.as_flattened().iter().any(|n| n[1] < 0.9999) {
        return Err("Normal packing changed plane direction".into());
    }
    eprintln!(
        "Mesh build triangles={} smooth={smooth:?} octahedral={packed:?} grid={positions:?}",
        source.triangles.len()
    );
    Ok(())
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
    if renderer.backend.supports_base_pass() {
        indexed(renderer, size, world, view, &slate)
            .map_err(|e| format!("Indexed residency: {e}"))?;
    }
    Ok(())
}

/// Verify 16-bit index reuse and frustum rejection without re-uploading the grid.
fn indexed(
    renderer: &mut FSceneRenderer,
    size: (u32, u32),
    mut world: UWorld,
    mut view: FSceneView,
    slate: &[u8],
) -> Result<(), String> {
    world.partition = Some(Default::default());
    view.surface_override = Some(ue_engine::material_input::FMaterialInputs {
        base_color: [0.5; 3],
        metallic: 0.,
        roughness: 1.,
        specular: 0.5,
    });
    view.center = [32.; 2];
    view.focal = 64.;
    let mut bytes = 0;
    for (frame, origin) in [
        [0., -512., 0.],
        [0., -512., 0.],
        [0., -12., 0.],
        [0., -12., 100.],
    ]
    .into_iter()
    .enumerate()
    {
        view.origin = origin;
        let mut stats = FRenderTimings::default();
        renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                size,
                slate,
                false,
                &mut stats,
            )
            .map_err(|e| format!("Indexed frame {frame}: {e}"))?;
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("No geometry profile")?;
        if !stats.deferred
            || stats.gbuffer_triangles != 8 * 2048
            || stats.gbuffer_vertices > 8 * 2048
        {
            return Err(format!(
                "Grid indices lost reuse: {} vertices for {} triangles, {:?}",
                stats.gbuffer_vertices, stats.gbuffer_triangles, stats.base_pass_fallback
            ));
        }
        if frame == 0 {
            bytes = gpu.geometry_upload_bytes;
            let expected = stats.gbuffer_vertices * 56 + stats.gbuffer_triangles * 6;
            if bytes != expected {
                return Err(format!("Expected {expected} indexed bytes, copied {bytes}"));
            }
        } else if gpu.geometry_upload_bytes != 0 {
            return Err(format!("Repeated static upload {gpu:?}"));
        }
        let visible = stats.raster_triangles;
        let valid = match frame {
            0 | 1 => visible == stats.gbuffer_triangles,
            2 => visible > 0 && visible < 2 * 2048,
            _ => visible == 0,
        };
        if !valid {
            return Err(format!(
                "Indexed frame {frame} submitted {visible} triangles"
            ));
        }
        eprintln!(
            "Scene residency indexed frame={frame} vertices={} visible={visible} draws={} bytes={bytes} transferred={} base={:?}",
            stats.gbuffer_vertices, stats.raster_draws, gpu.geometry_upload_bytes, gpu.base_pass
        );
    }
    local_shadows(renderer, size, world, view, slate)
        .map_err(|e| format!("Local shadow cache: {e}"))
}

/// Measure six point-light faces alongside a moving spotlight without re-uploading geometry.
fn local_shadows(
    renderer: &mut FSceneRenderer,
    size: (u32, u32),
    mut world: UWorld,
    mut view: FSceneView,
    slate: &[u8],
) -> Result<(), String> {
    use ue_engine::local_light::ULocalLightComponent;
    let partition = world
        .partition
        .as_mut()
        .ok_or("Missing grid light partition")?;
    for (owner, spot) in [false, true].into_iter().enumerate() {
        let mut light = ULocalLightComponent::from_fields(owner, spot, &[])
            .map_err(|e| format!("Grid light: {e}"))?;
        light.intensity = 500.;
        light.attenuation_radius = 128.;
        partition.local_lights.push(light);
        let mut pose = FTransform::identity();
        pose.translation = [if spot { 16. } else { -16. }, -64., 0.];
        pose.rotation = ue_core::transform::FQuat::from_rotator([0., 90., 0.]);
        partition.transforms.push(pose);
    }
    for (frame, expected) in [0, 7, 6, 7].into_iter().enumerate() {
        view.origin = [frame as f32, -128., 0.];
        if frame == 2 {
            let scene = world.partition.as_mut().ok_or("Lost grid partition")?;
            scene.transforms[1].translation[0] += 4.;
        }
        let mut stats = FRenderTimings::default();
        renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                size,
                slate,
                false,
                &mut stats,
            )
            .map_err(|e| format!("Grid shadows frame {frame}: {e}"))?;
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("No local shadow profile")?;
        if stats.shadow_faces != 7
            || stats.shadow_triangles == 0
            || gpu.shadow_faces != 7
            || gpu.cached_shadow_faces != expected
            || gpu.shadow_depth.is_zero() != (expected == 7)
            || gpu.geometry_upload_bytes != 0
        {
            return Err(format!("Local shadow frame {frame}: {gpu:?}"));
        }
        eprintln!(
            "Scene residency shadows frame={frame} cached={expected}/7 triangles={} depth={:?}",
            stats.shadow_triangles, gpu.shadow_depth
        );
    }
    cascade_cache(renderer, size, &mut world, &mut view, slate)
        .map_err(|e| format!("Cascade cache: {e}"))
}

/// Check that a sub-texel camera pan reuses static cascades while a sun rotation redraws them.
fn cascade_cache(
    renderer: &mut FSceneRenderer,
    size: (u32, u32),
    world: &mut UWorld,
    view: &mut FSceneView,
    slate: &[u8],
) -> Result<(), String> {
    let partition = world
        .partition
        .as_mut()
        .ok_or("Missing sunlight partition")?;
    let mut light = ue_engine::directional_light::UDirectionalLightComponent::from_fields(
        &[],
        0,
        ue_core::transform::FQuat::from_rotator([0.; 3]),
    )
    .map_err(|e| format!("Create grid sun: {e}"))?;
    light.movable = true;
    light.direction = [0., -1., 0.];
    light.dynamic_shadow_distance_movable_light = 1000.;
    light.cascade_distribution_exponent = 1.;
    partition.lights.push(light);
    for (frame, expected) in [0, 11, 7].into_iter().enumerate() {
        view.origin = [frame as f32 * 0.001, -128., 0.];
        if frame == 2 {
            let scene = world.partition.as_mut().ok_or("Lost sun partition")?;
            scene.lights[0].direction = [0.6, -0.8, 0.];
        }
        let mut stats = FRenderTimings::default();
        renderer
            .render_timed(
                std::slice::from_ref(view),
                world,
                size,
                slate,
                false,
                &mut stats,
            )
            .map_err(|e| format!("Cascade profile frame {frame}: {e}"))?;
        let gpu = renderer.backend.gpu_timings().ok_or("No cascade timing")?;
        eprintln!(
            "Cascade residency frame={frame} shadow_faces={} cached={} depth={:?} casters={}",
            gpu.shadow_faces, gpu.cached_shadow_faces, gpu.shadow_depth, stats.shadow_triangles
        );
        if gpu.shadow_faces != 11
            || gpu.cached_shadow_faces != expected
            || gpu.geometry_upload_bytes != 0
            || gpu.shadow_depth.is_zero() != (expected == 11)
        {
            return Err(format!(
                "Unexpected shadow cache after pan or rotation: {gpu:?}"
            ));
        }
    }
    Ok(())
}
