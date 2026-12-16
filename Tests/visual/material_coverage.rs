use ue_engine::material_compiler::{EBlendMode, FMaterialProgram};
use ue_engine::{ESceneTextureId, EViewModeIndex, FSceneView, UWorld};

/// Read the center pixel of the depth-overlap fixture and report rasterized triangle count.
fn center(
    renderer: &mut renderer::FSceneRenderer,
    view: &FSceneView,
    world: &UWorld,
) -> Result<([u8; 3], usize), String> {
    let mut stats = renderer::FRenderTimings::default();
    let pixels = renderer
        .render_timed(
            std::slice::from_ref(view),
            world,
            (64, 64),
            &[0; 64 * 64 * 4],
            true,
            &mut stats,
        )
        .map_err(|e| format!("Render coverage: {e}"))?
        .ok_or("Missing coverage readback")?;
    let index = 4 * (32 * 64 + 32);
    Ok((
        [pixels[index + 2], pixels[index + 1], pixels[index]],
        stats.gbuffer_triangles,
    ))
}

/// Bind the front triangle without changing depth or the material behind it.
fn bind(world: &mut UWorld, program: FMaterialProgram) -> Result<(), String> {
    let surface = world
        .geometry
        .as_mut()
        .and_then(|s| s.components.first_mut())
        .and_then(Option::as_mut)
        .and_then(|mesh| mesh.surface.as_mut())
        .ok_or("Missing foreground surface")?
        .as_mut()
        .map_err(|e| format!("Foreground material: {e}"))?;
    surface.program = Some(std::sync::Arc::new(program));
    Ok(())
}

/// Verify mask rejection on both paths and additive radiance without GBuffer ownership.
pub(super) fn run(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
) -> Result<(), String> {
    renderer.backend.set_gpu_timing(true);
    let bounce = emissive_bounce(renderer, camera);
    renderer.backend.set_gpu_timing(false);
    bounce.map_err(|e| format!("Probe emission: {e}"))?;
    let mut world = super::scene().map_err(|e| format!("Coverage world: {e}"))?;
    let mut view = camera.clone();
    view.mode = EViewModeIndex::VisualizeBuffer;
    view.buffer = ESceneTextureId::MaterialAO;
    let ao = FMaterialProgram {
        instructions: vec![[0., 1., 0., 0.], [0., 0.25, 0.25, 0.25]],
        ambient_occlusion: Some(1),
        ..Default::default()
    };
    bind(&mut world, ao).map_err(|e| format!("Occlusion binding: {e}"))?;
    for hardware in [false, true] {
        renderer.set_hardware_visualization(hardware);
        let (rgb, count) =
            center(renderer, &view, &world).map_err(|e| format!("Occlusion pixel: {e}"))?;
        if count != usize::from(hardware) * 2 || rgb.into_iter().any(|c| c.abs_diff(137) > 2) {
            return Err(format!(
                "Material AO hardware={hardware} triangles={count} rgb={rgb:?}"
            ));
        }
    }
    view.buffer = ESceneTextureId::BaseColor;
    animated(renderer, &view, &mut world).map_err(|e| format!("Material clock: {e}"))?;
    for (alpha, expected) in [(0, [255, 0, 0]), (255, [0, 255, 0])] {
        let mut program = FMaterialProgram {
            instructions: vec![[0., 0., 1., 0.], [12., 1., 1., 0.], [11., 1., 4., 0.]],
            opacity_output: Some(2),
            blend: EBlendMode::Masked { clip: 0.5 },
            ..Default::default()
        };
        program
            .append_texture(1, 1, &[[0, 0, 0, alpha]], false)
            .map_err(|e| format!("Coverage alpha: {e}"))?;
        bind(&mut world, program).map_err(|e| format!("Mask binding: {e}"))?;
        for hardware in [false, true] {
            renderer.set_hardware_visualization(hardware);
            let (rgb, triangles) =
                center(renderer, &view, &world).map_err(|e| format!("Alpha {alpha}: {e}"))?;
            if triangles != usize::from(hardware) * 2
                || rgb.iter().zip(expected).any(|(&a, b)| a.abs_diff(b) > 2)
            {
                return Err(format!(
                    "Alpha {alpha}, hardware={hardware}: {rgb:?}, triangles={triangles}"
                ));
            }
        }
    }
    let glass = |blend| FMaterialProgram {
        instructions: vec![[0., 0., 0., 0.], [0., 0., 0., 1.], [0., 0.5, 0.5, 0.5]],
        blend,
        opacity_output: Some(2),
        emissive_output: Some(1),
        ..Default::default()
    };
    bind(&mut world, glass(EBlendMode::Additive)).map_err(|e| format!("Additive binding: {e}"))?;
    let (rgb, triangles) =
        center(renderer, &view, &world).map_err(|e| format!("Read opaque depth: {e}"))?;
    if triangles != 1 || rgb != [255, 0, 0] {
        return Err(format!("Additive material wrote depth: {rgb:?}"));
    }
    view.mode = EViewModeIndex::Lit;
    view.post_process.lumen_gi = false;
    world.partition = Some(Default::default());
    let rear = world
        .geometry
        .as_mut()
        .and_then(|s| s.components.get_mut(1))
        .and_then(Option::as_mut)
        .and_then(|m| m.surface.as_mut())
        .ok_or("Missing rear material")?
        .as_mut()
        .map_err(|e| format!("Invalid rear material: {e}"))?;
    rear.program = Some(std::sync::Arc::new(FMaterialProgram {
        instructions: vec![[0., 1., 0., 0.]],
        emissive_output: Some(0),
        ..Default::default()
    }));
    let (lit, count) =
        center(renderer, &view, &world).map_err(|e| format!("Read additive light: {e}"))?;
    world.actors[0].visible = false;
    let (back, _) = center(renderer, &view, &world).map_err(|e| format!("Read background: {e}"))?;
    if count != 1 || back[0] == 0 || lit[2] <= back[2] || lit[0].abs_diff(back[0]) > 2 {
        return Err(format!("Invalid additive blend {back:?} -> {lit:?}"));
    }
    world.actors[0].visible = true;
    let front = glass(EBlendMode::Translucent);
    bind(&mut world, front).map_err(|e| format!("Transparent material: {e}"))?;
    let (mixed, _) =
        center(renderer, &view, &world).map_err(|e| format!("Alpha compositing: {e}"))?;
    if mixed[0] >= back[0] || mixed[2] <= back[2] {
        return Err(format!("Invalid transmission {back:?} -> {mixed:?}"));
    }
    let scene = world
        .geometry
        .as_mut()
        .ok_or("Missing translucent test geometry")?;
    let (near, far) = scene.components.split_at_mut(1);
    let foreground = near[0].as_mut().ok_or("Missing foreground")?;
    let background = far[0].as_mut().ok_or("Missing background")?;
    std::mem::swap(&mut foreground.surface, &mut background.surface);
    let (occluded, count) =
        center(renderer, &view, &world).map_err(|e| format!("Occluded transmission: {e}"))?;
    if count != 1 || occluded != back {
        return Err(format!(
            "Opaque depth leaked background {occluded:?} vs {back:?}"
        ));
    }
    Ok(())
}

/// Compare the same periodic signal across the hardware pass and the material interpreter.
fn animated(
    renderer: &mut renderer::FSceneRenderer,
    view: &FSceneView,
    world: &mut UWorld,
) -> Result<(), String> {
    let program = FMaterialProgram {
        instructions: vec![[29., 0., 2., 0.], [30., 0., 0., 0.]],
        color: 1,
        ..Default::default()
    };
    bind(world, program).map_err(|e| format!("Time program: {e}"))?;
    for (time, expected) in [(0., 0u8), (std::f32::consts::FRAC_PI_2, 255), (2., 0)] {
        renderer
            .set_game_time(Some(time))
            .map_err(|e| format!("Set material time: {e}"))?;
        for hardware in [false, true] {
            renderer.set_hardware_visualization(hardware);
            let (rgb, count) =
                center(renderer, view, world).map_err(|e| format!("Frame at {time}: {e}"))?;
            if count != usize::from(hardware) * 2
                || rgb.into_iter().any(|v| v.abs_diff(expected) > 2)
            {
                return Err(format!(
                    "Material time {time} hardware={hardware} triangles={count} rgb={rgb:?}"
                ));
            }
        }
    }
    renderer
        .set_game_time(None)
        .map_err(|e| format!("Restore material time: {e}"))
}

/// Switch quality on a stationary camera and verify that incompatible direction grids never alias.
fn gather_quality(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
    world: &UWorld,
) -> Result<(), String> {
    let mut view = camera.clone();
    let mut counts = Vec::new();
    for (quality, width, spacing) in [(0.25, 4, 16), (2., 16, 16), (6., 16, 8), (1., 8, 16)] {
        view.post_process.lumen_final_gather_quality = quality;
        let (rgb, _) =
            center(renderer, &view, world).map_err(|e| format!("Gather quality {quality}: {e}"))?;
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing quality profile")?;
        if gpu.probe_history
            || gpu.reused_probes != 0
            || gpu.gather.is_zero()
            || rgb[0] == 0
            || gpu.probe_resolution.direction_width() != width
            || gpu.probe_resolution.spacing() != spacing
        {
            return Err(format!(
                "Quality {quality} did not rebuild the atlas: {gpu:?} {rgb:?}"
            ));
        }
        counts.push(gpu.visible_probes);
    }
    if counts[2] != counts[3] * 4 || counts[0] != counts[3] || counts[1] != counts[3] {
        return Err(format!("Unexpected final gather density {counts:?}"));
    }
    eprintln!("Gather quality receivers={counts:?}");
    Ok(())
}

/// Fit a receiver between uniform probe centers and compare its indirect light on and off.
fn narrow_receiver(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
    world: &mut UWorld,
) -> Result<(), String> {
    let mut view = camera.clone();
    view.focal = 768.;
    // Phase zero samples tile origins. Center the strip halfway between two uniform columns.
    let spacing = rhi::ERHIProbeResolution::Standard.spacing();
    let columns = 64 / spacing - 1;
    view.resolution_fraction = Some((columns * spacing) as f32 / 64.);
    let plane = ue_engine::mesh::FMeshDescription {
        colors: Vec::new(),
        positions: vec![
            [-1.2, 0., -60.],
            [1.2, 0., -60.],
            [1.2, 0., 60.],
            [-1.2, 0., 60.],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        normals: Vec::new(),
        tangents: Vec::new(),
        materials: Vec::new(),
        polygon_groups: Vec::new(),
        extra_uvs: Vec::new(),
        uv0: Vec::new(),
    };
    let mut strip = ue_engine::mesh::FStaticMeshInstance::source(
        "Strip".into(),
        &plane,
        ue_core::transform::FTransform::identity(),
    )
    .map_err(|e| format!("Build narrow strip: {e}"))?;
    let scene = world.geometry.as_mut().ok_or("Missing receiver geometry")?;
    let mut original = scene.components[0].take().ok_or("Missing receiver")?;
    strip.surface = original.surface.take();
    scene.components[0] = Some(strip);
    let (lit, _) =
        center(renderer, &view, world).map_err(|e| format!("Light narrow strip: {e}"))?;
    let stats = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing strip stats")?;
    if stats.adaptive_probes == 0
        || stats.visible_probes != stats.adaptive_probes
        || stats.probe_history
    {
        return Err(format!(
            "Expected only newly allocated adaptive probes: {stats:?}"
        ));
    }
    view.post_process.lumen_gi = false;
    let (dark, _) =
        center(renderer, &view, world).map_err(|e| format!("Disable strip lighting: {e}"))?;
    eprintln!(
        "Adaptive strip receivers={} on={lit:?} off={dark:?}",
        stats.adaptive_probes
    );
    if lit[0] <= dark[0] {
        return Err("Indirect light did not reach the narrow strip".into());
    }
    let scene = world.geometry.as_mut().ok_or("Lost receiver geometry")?;
    original.surface = scene.components[0]
        .as_mut()
        .ok_or("Lost strip")?
        .surface
        .take();
    scene.components[0] = Some(original);
    Ok(())
}

/// Prove secondary emissive hits reach a diffuse receiver without direct light.
fn emissive_bounce(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
) -> Result<(), String> {
    let mut world = super::scene().map_err(|e| format!("Bounce scene: {e}"))?;
    let mut view = camera.clone();
    view.mode = EViewModeIndex::Lit;
    world.partition = Some(Default::default());
    view.post_process.lumen_gi = true;
    view.origin = [0., -200., 0.];
    let plane = ue_engine::mesh::FMeshDescription {
        colors: Vec::new(),
        positions: vec![
            [-200., -240., -50.],
            [200., -240., -50.],
            [200., 40., -50.],
            [-200., 40., -50.],
        ],
        triangles: vec![[0, 1, 2], [0, 2, 3]],
        normals: Vec::new(),
        tangents: Vec::new(),
        materials: Vec::new(),
        polygon_groups: Vec::new(),
        extra_uvs: Vec::new(),
        uv0: Vec::new(),
    };
    let mut shape = ue_engine::mesh::FStaticMeshInstance::source(
        "Emitter".into(),
        &plane,
        ue_core::transform::FTransform::identity(),
    )
    .map_err(|e| format!("Emitter geometry: {e}"))?;
    world.actors[1].location = shape.center;
    world.actors[1].size = shape.size.map(|x| x.max(1.));
    let scene = world.geometry.as_mut().ok_or("Missing probe geometry")?;
    let surface = scene.components[1]
        .as_mut()
        .ok_or("Missing source material")?
        .surface
        .take();
    shape.surface = surface;
    scene.components[1] = Some(shape);
    let mut reds = Vec::new();
    for power in [0., 16., 0.] {
        let resource = world
            .geometry
            .as_mut()
            .and_then(|scene| scene.components[1].as_mut())
            .and_then(|mesh| mesh.surface.as_mut())
            .ok_or("Emitter has no surface")?
            .as_mut()
            .map_err(|e| format!("Emitter surface: {e}"))?;
        resource.program = Some(std::sync::Arc::new(FMaterialProgram {
            instructions: vec![[0.; 4], [0., power, 0., 0.]],
            emissive_output: Some(1),
            ..Default::default()
        }));
        let (rgb, triangles) = center(renderer, &view, &world)
            .map_err(|e| format!("Indirect lighting power {power}: {e}"))?;
        if triangles != 3 {
            return Err(format!(
                "Expected three deferred probe triangles, got {triangles}"
            ));
        }
        reds.push(rgb[0]);
        let sample = |renderer: &renderer::FSceneRenderer| {
            renderer
                .backend
                .gpu_timings()
                .is_some_and(|gpu| gpu.probe_history)
        };
        if sample(renderer)
            || renderer
                .backend
                .gpu_timings()
                .is_some_and(|gpu| gpu.screen_trace_history)
        {
            return Err(format!("Retained stale radiance at power {power}"));
        }
        if power > 0. {
            let mut reused = 0;
            for step in 1..=5 {
                view.origin[0] = step as f32 * 0.25;
                let (moving, _) = center(renderer, &view, &world)
                    .map_err(|e| format!("Reproject emissive fixture {step}: {e}"))?;
                let gpu = renderer
                    .backend
                    .gpu_timings()
                    .ok_or("Missing probe counters")?;
                reused += gpu.reused_probes;
                if !gpu.screen_trace_history {
                    return Err(format!(
                        "Missing screen trace history at camera step {step}"
                    ));
                }
                if !sample(renderer) || moving[0] <= reds[0] || gpu.oldest_probe > 3 {
                    return Err(format!("Lost moving probe history at {step}: {moving:?}"));
                }
            }
            if reused == 0 {
                return Err("No rays reused on the moving receiver".into());
            }
            let (idle, _) =
                center(renderer, &view, &world).map_err(|e| format!("Idle probe view: {e}"))?;
            if sample(renderer)
                || renderer
                    .backend
                    .gpu_timings()
                    .is_some_and(|gpu| gpu.screen_trace_history)
                || idle[0] <= reds[0]
            {
                return Err(format!("Unexpected stationary gather: {idle:?}"));
            }
            let original = view.resolution_fraction;
            view.resolution_fraction = Some(0.75);
            center(renderer, &view, &world).map_err(|e| format!("Resize probe atlas: {e}"))?;
            if sample(renderer)
                || renderer
                    .backend
                    .gpu_timings()
                    .is_some_and(|gpu| gpu.screen_trace_history)
            {
                return Err("Sampled stale atlas after resolution change".into());
            }
            view.resolution_fraction = original;
            view.origin[0] = 0.;
            gather_quality(renderer, &view, &world)
                .map_err(|e| format!("Probe resolution: {e}"))?;
            narrow_receiver(renderer, &view, &mut world)
                .map_err(|e| format!("Adaptive receiver: {e}"))?;
        }
    }
    if reds[0] != reds[2] || reds[1] <= reds[0] {
        return Err(format!("Invalid emissive response {reds:?}"));
    }
    Ok(())
}
