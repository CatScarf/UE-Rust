use renderer::{FRenderTimings, FSceneRenderer};
use ue_engine::material_compiler::FMaterialProgram;
use ue_engine::material_input::{FMaterialInputs, FMaterialResource};
use ue_engine::{EReflectionMethod, FSceneView, UWorld, mesh};

/// Construct a tilted conductor and a red emissive card in the reflected direction.
fn scene(roughness: f32) -> Result<UWorld, String> {
    let mut world = UWorld::default();
    world.partition = Some(Default::default());
    let mut components = Vec::new();
    for (name, edge, metal) in [
        (
            "Mirror",
            [[-12., -12. * 3f32.sqrt()], [12., 12. * 3f32.sqrt()]],
            true,
        ),
        ("Emitter", [[18., 25.], [76., 25.]], false),
    ] {
        let [[x0, y0], [x1, y1]] = edge;
        let quad = mesh::FMeshDescription {
            colors: Vec::new(),
            positions: vec![[x0, y0, -48.], [x1, y1, -48.], [x1, y1, 48.], [x0, y0, 48.]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            normals: vec![],
            tangents: vec![],
            extra_uvs: Vec::new(),
            uv0: vec![],
            materials: vec![],
            polygon_groups: vec![],
        };
        let mut shape = mesh::FStaticMeshInstance::source(
            name.into(),
            &quad,
            ue_core::transform::FTransform::identity(),
        )
        .map_err(|e| format!("Build {name} card: {e}"))?;
        world.spawn_box(name, shape.center, shape.size.map(|s| s.max(1.)));
        shape.surface = Some(Ok(FMaterialResource {
            inputs: FMaterialInputs {
                base_color: [1.; 3],
                metallic: f32::from(metal),
                roughness,
                specular: 0.5,
            },
            two_sided: false,
            sky_terms: 0,
            cast_ray_traced_shadows: true,
            program: (!metal).then(|| {
                std::sync::Arc::new(FMaterialProgram {
                    instructions: vec![[0., 2., 0., 0.]],
                    emissive_output: Some(0),
                    ..Default::default()
                })
            }),
        }));
        components.push(Some(shape));
    }
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Source,
        components,
        unresolved: vec![],
    });
    Ok(world)
}

/// Read the center of the mirror while holding all scene lights and probe GI disabled.
fn sample(
    renderer: &mut FSceneRenderer,
    world: &UWorld,
    view: &FSceneView,
) -> Result<[u8; 3], String> {
    let mut stats = FRenderTimings::default();
    let frame = renderer
        .render_timed(
            std::slice::from_ref(view),
            world,
            (64, 64),
            &[0; 64 * 64 * 4],
            true,
            &mut stats,
        )
        .map_err(|e| format!("Render mirror: {e}"))?
        .ok_or("No reflection readback")?;
    if !stats.deferred || stats.raster_triangles < 2 {
        return Err(format!(
            "Missing reflection cards: {:?}",
            stats.base_pass_fallback
        ));
    }
    let i = 4 * (32 * 64 + 32);
    Ok([frame[i + 2], frame[i + 1], frame[i]])
}

/// Clip a green editor sprite where it intersects a tilted card at the pivot.
fn billboard(renderer: &mut FSceneRenderer, view: &FSceneView) -> Result<(), String> {
    use ue_engine::billboard::{FSpriteSceneProxy, UBillboardComponent};
    let mut world = scene(0.02).map_err(|e| format!("Build billboard occluder: {e}"))?;
    let partition = world.partition.as_mut().ok_or("No billboard partition")?;
    let relative = ue_core::transform::FTransform::identity();
    partition.transforms.push(relative);
    partition
        .actors
        .push(ue_engine::partition::FWorldPartitionActorDesc {
            guid: [1; 4],
            class: "SkyAtmosphere".into(),
            label: "Sky".into(),
            relative,
            runtime: None,
            editor: None,
            parent: [0; 4],
            folder: [0; 4],
            absolute: [false; 3],
            is_spatially_loaded: true,
            runtime_grid: None,
            data_layers: Vec::new(),
        });
    let mut program = FMaterialProgram::default();
    let pixels = vec![[0, 255, 0, 255]; 64 * 64];
    program
        .append_texture(64, 64, &pixels, true)
        .map_err(|e| format!("Make sprite mips: {e}"))?;
    let image = ue_core::thumbnail::FObjectThumbnail {
        width: 64,
        height: 64,
        encoding: ue_core::thumbnail::EThumbnailPayload::Bgra8,
        swap_red_blue: false,
        compressed: pixels.into_flattened(),
    };
    world.editor_sprites.push(FSpriteSceneProxy {
        component: UBillboardComponent {
            owner: 0,
            sprite: std::sync::Arc::new(image),
            scale: 12.,
        },
        mips: program.textures,
    });
    let mut camera = view.clone();
    camera.editor = true;
    camera.sprite_visibility = Some([true; 4]);
    camera.focal = 480.;
    camera.post_process.reflection_method = EReflectionMethod::None;
    let mut stats = FRenderTimings::default();
    let frame = renderer
        .render_timed(
            std::slice::from_ref(&camera),
            &world,
            (64, 64),
            &[0; 64 * 64 * 4],
            true,
            &mut stats,
        )
        .map_err(|e| format!("Render billboard: {e}"))?
        .ok_or("No billboard readback")?;
    let green = |x: usize| {
        let p = 4 * (32 * 64 + x);
        frame[p + 1] > 240 && frame[p] < 10 && frame[p + 2] < 10
    };
    let mut covered = 0;
    for x in [24, 40] {
        let visible = world.editor_sprites[0].component.visible_at(
            &camera,
            &world,
            ue_core::FIntPoint { x: x as i32, y: 32 },
            200.,
        );
        if green(x) != visible {
            return Err(format!(
                "Sprite depth mismatch at {x}: visible={visible}, green={}",
                green(x)
            ));
        }
        covered += usize::from(visible);
    }
    if !stats.deferred || covered != 1 {
        return Err(format!(
            "Expected a partially visible billboard, got {covered} samples"
        ));
    }
    Ok(())
}

/// Invalidate stationary output when only reflection settings change.
pub(super) fn run(renderer: &mut FSceneRenderer, camera: &FSceneView) -> Result<(), String> {
    let mut world = scene(0.02).map_err(|e| format!("Reflection geometry: {e}"))?;
    let mut view = camera.clone();
    view.origin = [0., -200., 0.];
    view.center = [32.5, 32.5];
    view.focal = 96.;
    view.grid = false;
    view.mode = ue_engine::EViewModeIndex::Lit;
    view.post_process.lumen_gi = false;
    billboard(renderer, &view).map_err(|e| format!("Occluded sprite: {e}"))?;
    let mut pixels = Vec::new();
    for (method, limit, enabled) in [
        (EReflectionMethod::None, 0.4, true),
        (EReflectionMethod::Lumen, 0.4, true),
        (EReflectionMethod::Lumen, 0.01, true),
        (EReflectionMethod::Lumen, 0.4, false),
        (EReflectionMethod::ScreenSpace, 0.4, false),
    ] {
        view.post_process.reflection_method = method;
        view.post_process.lumen_max_roughness_to_trace_reflections = limit;
        view.post_process.lumen_reflections_screen_traces = enabled;
        let color = sample(renderer, &world, &view)
            .map_err(|e| format!("Trace {method:?} with roughness {limit}: {e}"))?;
        pixels.push(color);
    }
    eprintln!("Reflection samples {pixels:?}");
    if pixels[1][0] <= pixels[0][0]
        || pixels[1][0] <= pixels[1][1]
        || pixels[2] != pixels[0]
        || pixels[3][0] <= pixels[3][1]
        || pixels[4] != pixels[1]
    {
        return Err(format!("Invalid reflected color {pixels:?}"));
    }
    // Narrow the frustum until the emitter is outside it but still visible in the mirror.
    view.focal = 480.;
    let screen = sample(renderer, &world, &view).map_err(|e| format!("Offscreen SSR: {e}"))?;
    view.post_process.reflection_method = EReflectionMethod::Lumen;
    view.post_process.lumen_reflections_screen_traces = true;
    let rough_world = scene(0.3).map_err(|e| format!("Build glossy mirror: {e}"))?;
    let glossy = sample(renderer, &rough_world, &view)
        .map_err(|e| format!("Reconstruct glossy reflection: {e}"))?;
    if glossy[0] <= glossy[1] {
        return Err(format!("No glossy reflection {glossy:?}"));
    }
    let scene = sample(renderer, &world, &view).map_err(|e| format!("Offscreen Lumen: {e}"))?;
    view.post_process.lumen_hardware_ray_tracing = true;
    let accelerated =
        sample(renderer, &world, &view).map_err(|e| format!("Inline reflection query: {e}"))?;
    let hardware = renderer
        .backend
        .gpu_timings()
        .is_some_and(|gpu| gpu.hardware_ray_tracing);
    eprintln!("Offscreen reflection hardware={hardware} color={accelerated:?}");
    if accelerated != scene {
        return Err(format!(
            "Inline reflection {accelerated:?} differs from hierarchy {scene:?}"
        ));
    }
    let distance = view.post_process.lumen_max_trace_distance;
    view.post_process.lumen_max_trace_distance = 1.;
    let limited =
        sample(renderer, &world, &view).map_err(|e| format!("Short reflection ray: {e}"))?;
    if scene == glossy || scene[0] <= screen[0] || scene[0] <= scene[1] || limited != screen {
        return Err(format!(
            "Offscreen screen={screen:?} scene={scene:?} limited={limited:?}"
        ));
    }
    eprintln!(
        "Offscreen reflection screen={screen:?} scene={scene:?} limited={limited:?} glossy={glossy:?}"
    );
    view.post_process.lumen_max_trace_distance = distance;
    view.post_process.lumen_reflection_quality = 0.25;
    let reduced =
        sample(renderer, &world, &view).map_err(|e| format!("Reduced reflection: {e}"))?;
    if reduced[0] <= reduced[1] {
        return Err(format!("No reconstructed reflection {reduced:?}"));
    }
    view.post_process.lumen_reflection_quality = 1.;
    view.focal = 96.;
    view.resolution_fraction = Some(0.75);
    view.origin[1] = -210.;
    let moved =
        sample(renderer, &world, &view).map_err(|e| format!("Scaled viewport reflection: {e}"))?;
    if moved[0] <= moved[1] {
        return Err(format!("Lost scaled reflection {moved:?}"));
    }
    let geometry = world.geometry.as_mut().ok_or("No mirror geometry")?;
    let mut transform = ue_core::transform::FTransform::identity();
    transform.scale = [512.; 3];
    for (actor, instance) in world.actors.iter_mut().zip(&mut geometry.components) {
        let shape = instance.as_mut().ok_or("Missing mirror card")?;
        shape
            .transform(ue_core::transform::FTransform::identity(), transform)
            .map_err(|e| format!("Scale mirror scene: {e}"))?;
        actor.location = shape.center;
        actor.size = shape.size.map(|x| x.max(1.));
    }
    view.origin[1] *= 512.;
    // Compare with the same projected emitter footprint, resolution and bloom chain.
    let mut control = view.clone();
    control.post_process.reflection_method = EReflectionMethod::None;
    let baseline = sample(renderer, &world, &control)
        .map_err(|e| format!("Meter the scaled emitter without reflections: {e}"))?;
    let clipped =
        sample(renderer, &world, &view).map_err(|e| format!("Trace distance cutoff: {e}"))?;
    eprintln!("Distant mirror control={baseline:?} limited={clipped:?}");
    if clipped != baseline {
        return Err(format!(
            "Distant reflector ignored trace range: {clipped:?} vs {baseline:?}"
        ));
    }
    // A closer part of the mirror still sees the emitter and contributes to the bloom chain.
    let mut bloom = view.clone();
    bloom.post_process.bloom_intensity = ue_engine::FPostProcessSettings::default().bloom_intensity;
    let glow = sample(renderer, &world, &bloom)
        .map_err(|e| format!("Bloom on the clipped mirror: {e}"))?;
    if glow[0] <= clipped[0] || glow[0] <= glow[1] {
        return Err(format!(
            "Missing emissive bloom on the mirror: {glow:?} vs {clipped:?}"
        ));
    }
    // Increase the trace range along with the scene to retain the original ray segment.
    view.post_process.lumen_max_trace_distance = distance * 512.;
    let distant =
        sample(renderer, &world, &view).map_err(|e| format!("Long-range scene depth: {e}"))?;
    eprintln!("Reflection samples scaled={moved:?} distant={distant:?}");
    if distant[0] <= distant[1] || distant[0] <= baseline[0] {
        return Err(format!("Lost long-range reflection {distant:?}"));
    }
    Ok(())
}
