use std::path::Path;
use ue_engine::{
    UWorld, blueprint_generated_class::FLevelScriptBindings, mesh::FStaticMeshInstance,
};

/// Look up the render proxy using the persistent level actor slot.
pub(super) fn mesh(world: &UWorld, slot: usize) -> Result<&FStaticMeshInstance, String> {
    world
        .geometry
        .as_ref()
        .and_then(|g| g.components.get(slot))
        .and_then(Option::as_ref)
        .ok_or_else(|| format!("Missing animated mesh {slot}"))
}

/// Exercise the actual looping float tracks, impact event and game-to-editor restoration.
pub fn run(
    content: &Path,
    world: &mut UWorld,
    renderer: &mut renderer::FSceneRenderer,
    settings: ue_engine::FPostProcessSettings,
) -> Result<(), String> {
    let partition = world.partition.as_ref().ok_or("Missing animation level")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Missing persistent animation data")?;
    let slot = level
        .actor_exports
        .iter()
        .position(|id| *id == 35)
        .ok_or("Missing placed ball")?;
    let parent = partition.transforms[slot];
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bytes = std::fs::read(content.join("Maps/ExampleProjectWelcome.umap"))
        .map_err(|e| format!("Read animated map: {e}"))?;
    let bindings = FLevelScriptBindings::for_interaction(content, &bytes, partition)
        .map_err(|e| format!("Bind animation actors: {e}"))?;
    super::slider::run(&bindings, &initial, world, renderer, settings.clone())
        .map_err(|e| format!("Slider test: {e}"))?;
    super::pressure::run(&bindings, &initial).map_err(|e| format!("Pressure test: {e}"))?;
    let mut runtime = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create animation runtime: {e}"))?;
    let base = mesh(world, slot)
        .map_err(|e| format!("Initial mesh: {e}"))?
        .faces()
        .to_vec();
    let mut last_image = None;
    let mut impacts = 0;
    let mut last = 0;
    for (step, dt) in [1.46, 0.08, 0.5, 0.96, 0.1, 1.4].into_iter().enumerate() {
        let previous = runtime
            .component_transform(287)
            .ok_or("Missing Ball component")?;
        runtime
            .tick(dt)
            .map_err(|e| format!("Ball tick {step}: {e}"))?;
        let pose = runtime
            .component_transform(287)
            .ok_or("Lost animated component")?;
        let relative = pose.relative_to(parent);
        let spawns = runtime.particle_spawns();
        if spawns.len() != usize::from(matches!(step, 1 | 5)) {
            return Err(format!("Unexpected event count {} at {step}", spawns.len()));
        }
        for spawn in spawns {
            if spawn.serial <= last
                || !spawn.auto_activate
                || !spawn.auto_destroy
                || !spawn.system.ends_with("/P_Impact_Ripple")
                || spawn.transform.translation != previous.translation
            {
                return Err(format!(
                    "Incorrect emitter {} at {:?}",
                    spawn.system, spawn.transform.translation
                ));
            }
            impacts += 1;
            last = spawn.serial;
        }
        if (step == 1 && (relative.scale[2] - 0.2).abs() > 0.001)
            || (step == 3 && (relative.translation[2] - 500.).abs() > 0.01)
        {
            return Err(format!(
                "Animation sample {step}: {:?} {:?}",
                relative.translation, relative.scale
            ));
        }
        runtime
            .publish(world)
            .map_err(|e| format!("Publish animation {step}: {e}"))?;
        match (step, world.mesh_particles.as_slice()) {
            (1 | 5, [p])
                if p.relative_time == 0.
                    && p.pose.translation == previous.translation
                    && p.color == [0., 1., 2., 1.]
                    && p.light.is_some_and(|l| {
                        (l.radius - 60.).abs() < 0.01 && l.color == [0., 800., 1600.]
                    }) => {}
            (2, [p])
                if p.relative_time == 0.5
                    && p.color[3] > 0.4
                    && p.color[3] < 0.5
                    && p.light.is_some_and(|l| l.radius > 400. && l.radius < 500.) =>
            {
                eprintln!(
                    "Welcome Timeline particle {} {} age={} alpha={} scale={:?}",
                    p.mesh, p.material, p.relative_time, p.color[3], p.pose.scale
                );
            }
            (0 | 3 | 4, []) => {}
            (_, rows) => {
                return Err(format!(
                    "Particle samples {step}: {:?}",
                    rows.iter()
                        .map(|p| (
                            p.relative_time,
                            p.color,
                            p.pose.scale,
                            p.light.map(|l| (l.radius, l.color))
                        ))
                        .collect::<Vec<_>>()
                ));
            }
        }
        if step <= 3 {
            let frame = draw(renderer, world, parent.translation, settings.clone(), step)
                .map_err(|e| format!("Particle frame {step}: {e}"))?;
            if last_image.as_ref() == Some(&frame) {
                return Err(format!("Unchanged animation frame {step}"));
            }
            last_image = Some(frame);
        }
        let live = mesh(world, slot).map_err(|e| format!("Animated mesh: {e}"))?;
        let revision = live.position_revision();
        if live.faces() == base || live.faces().len() != base.len() {
            return Err(format!("Missing geometry update {step}"));
        }
        runtime
            .publish(world)
            .map_err(|e| format!("Republish animation: {e}"))?;
        if mesh(world, slot)
            .map_err(|e| format!("Republished mesh: {e}"))?
            .position_revision()
            != revision
        {
            return Err("Unchanged pose invalidated geometry".into());
        }
    }
    runtime
        .reset_components(&initial)
        .map_err(|e| format!("Reset animation: {e}"))?;
    runtime
        .publish(world)
        .map_err(|e| format!("Restore animation: {e}"))?;
    if !world.mesh_particles.is_empty() {
        return Err("Particle survived EndPlay".into());
    }
    if mesh(world, slot)
        .map_err(|e| format!("Restored proxy: {e}"))?
        .faces()
        != base
    {
        return Err("Ball did not reset".into());
    }
    eprintln!(
        "Welcome Timeline impacts={impacts} triangles={} restored",
        base.len()
    );
    Ok(())
}

/// Verify moving meshes, sorted particle transparency and source-buffer residency together.
fn draw(
    renderer: &mut renderer::FSceneRenderer,
    world: &UWorld,
    origin: [f64; 3],
    settings: ue_engine::FPostProcessSettings,
    step: usize,
) -> Result<Vec<u8>, String> {
    let mut view = ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), 0., 0., 1.);
    let [x, y, z] = origin;
    view.perspective(
        ue_engine::FLevelViewportInfo {
            cam_position: [x - 210., y, z + 115.].map(|v| v as f32),
            cam_rotation: [-20., 0., 0.],
        },
        1.,
    );
    view.grid = false;
    view.editor = false;
    view.post_process = world.post_process_settings(view.origin, settings);
    let mut stats = renderer::FRenderTimings::default();
    let image = renderer
        .render_timed(
            &[view],
            world,
            (320, 180),
            &vec![0; 320 * 180 * 4],
            true,
            &mut stats,
        )
        .map_err(|e| format!("Draw particles: {e}"))?
        .ok_or("Missing particle readback")?;
    let gpu = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing particle counters")?;
    let triangles = world
        .mesh_particles
        .iter()
        .map(|p| p.render_data.mesh.triangles.len())
        .sum::<usize>();
    let lights = world
        .mesh_particles
        .iter()
        .filter(|p| p.light.is_some())
        .count();
    eprintln!(
        "Welcome Timeline draw={step} deferred={} transient={} particles={} lights={} uploads={}",
        stats.deferred,
        stats.dynamic_triangles,
        stats.particle_triangles,
        stats.local_lights,
        gpu.geometry_upload_bytes
    );
    if !stats.deferred
        || stats.dynamic_triangles <= triangles
        || stats.particle_triangles != triangles
        || stats.local_lights != lights
        || (step > 0 && gpu.geometry_upload_bytes >= 1_048_576)
    {
        return Err(format!(
            "Particle geometry or residency mismatch: {:?}",
            stats.base_pass_fallback
        ));
    }
    Ok(image)
}
