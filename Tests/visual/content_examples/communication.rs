use ue_engine::{UWorld, blueprint_generated_class::FLevelScriptBindings};

pub const MAP: &str = "/Game/Maps/Blueprint/Blueprint_Communication";

/// Resolve a material through its original component and source slot identities.
fn material(world: &UWorld, component: i32) -> Result<String, String> {
    for mesh in world
        .geometry
        .as_ref()
        .ok_or("Missing material scene")?
        .components
        .iter()
        .flatten()
    {
        if let Some(&index) = mesh.component_material_slots(component, 0).first() {
            return mesh
                .binding(index)
                .and_then(|value| value.interface)
                .ok_or_else(|| format!("Missing slot on {component}"));
        }
    }
    Err(format!("No mesh component {component}"))
}

/// Drive native button events across direct references, dispatchers, interfaces and class queries.
pub fn run(content: &std::path::Path, world: &mut UWorld) -> Result<(), String> {
    let bytes = std::fs::read(content.join("Maps/Blueprint/Blueprint_Communication.umap"))
        .map_err(|e| format!("Read dispatch map: {e}"))?;
    let partition = world.partition.as_ref().ok_or("No communication world")?;
    let initial = partition.local_lights.clone();
    let mut lights = initial.clone();
    let bindings = FLevelScriptBindings::for_interaction(content, &bytes, partition)
        .map_err(|e| format!("Link actors: {e}"))?;
    let mut runtime = bindings
        .instantiate(&mut lights)
        .map_err(|e| format!("Create actors: {e}"))?;
    runtime
        .begin_play()
        .map_err(|e| format!("Startup delegates: {e}"))?;
    let original_interface =
        material(world, 535).map_err(|e| format!("Original interface: {e}"))?;
    let start = material(world, 536).map_err(|e| format!("Original logo: {e}"))?;
    let orientation = runtime
        .component_transform(536)
        .ok_or("No logo pose")?
        .rotation;
    for button in [29, 30, 31, 32, 34, 38, 37, 36] {
        for event in ["ButtonEnabled", "ButtonDisabled"] {
            let previous = runtime
                .component_transform(536)
                .ok_or("Missing pre-event logo")?
                .rotation;
            runtime
                .process_event(button, event, &[])
                .map_err(|e| format!("Button {button} {event}: {e}"))?;
            for i in 0..7 {
                runtime
                    .tick_world(world, 0.1)
                    .map_err(|e| format!("Button {button} {event} frame {i}: {e}"))?;
            }
            runtime
                .publish(world)
                .map_err(|e| format!("Button {button} scene: {e}"))?;
            let enabled = event == "ButtonEnabled";
            let intensity = |id| {
                runtime
                    .light(id)
                    .map(|v| v.intensity)
                    .ok_or_else(|| format!("Missing lamp {id}"))
            };
            match button {
                34 => {
                    let logo =
                        material(world, 536).map_err(|e| format!("Logo after {event}: {e}"))?;
                    let angle = runtime
                        .component_transform(536)
                        .ok_or("No animated logo")?
                        .rotation;
                    if enabled && (angle == orientation || !logo.ends_with("/M_UE_Logo_Doors"))
                        || !enabled && (angle != previous || !logo.ends_with("/M_Metal"))
                    {
                        return Err(format!("Dispatcher {event}: {angle:?} {logo}"));
                    }
                }
                38 => {
                    if (intensity(364).map_err(|e| format!("Direct light: {e}"))? > 0.) != enabled {
                        return Err(format!("Direct light {event}"));
                    }
                }
                37 => {
                    let pulse = (370..=375)
                        .map(intensity)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|e| format!("Pulse group: {e}"))?;
                    if pulse.iter().any(|&v| (v > 0.) != enabled)
                        || enabled && pulse.windows(2).all(|p| p[0] == p[1])
                    {
                        return Err(format!("Pulse group {event}: {pulse:?}"));
                    }
                }
                36 => {
                    let logo = material(world, 535).map_err(|e| format!("Interface logo: {e}"))?;
                    let suffix = if enabled {
                        "/M_UE_Logo_Doors"
                    } else {
                        "/2DWaterfallMaterial_Inst"
                    };
                    if !logo.ends_with(suffix)
                        || (intensity(362)? > 0.) != enabled
                        || (intensity(369)? > 0.) != enabled
                    {
                        return Err(format!("Interface {event}: {logo}"));
                    }
                }
                _ => {
                    let (battery, bulb, lamp) =
                        [(26, 63, 367), (28, 64, 368), (25, 61, 365), (27, 62, 366)]
                            [(button - 29) as usize];
                    let value = runtime.actor_property(battery, "Electricity value");
                    let power = runtime.actor_property(bulb, "Electricity supplied");
                    if enabled && (value.is_none() || power != value)
                        || !enabled && !matches!(power, Some(core_uobject::frame::Value::Float(0.)))
                        || (intensity(lamp)? > 0.) != enabled
                    {
                        return Err(format!(
                            "Battery {battery} {event}: source={value:?} lamp={power:?}"
                        ));
                    }
                }
            }
        }
    }
    ignite(world, &mut runtime).map_err(|e| format!("Wood sphere: {e}"))?;
    steam(content, world, &runtime).map_err(|e| format!("Steam emitter: {e}"))?;
    quench(content, world, &mut runtime).map_err(|e| format!("Quench burning sphere: {e}"))?;
    moving_light(world).map_err(|e| format!("Moving volume light: {e}"))?;
    runtime
        .reset_components(&initial)
        .map_err(|e| format!("Reset communication: {e}"))?;
    runtime
        .publish(world)
        .map_err(|e| format!("Restore communication: {e}"))?;
    if material(world, 536).map_err(|e| format!("Restored logo: {e}"))? != start
        || material(world, 535).map_err(|e| format!("Restored interface: {e}"))?
            != original_interface
    {
        return Err("Stale logo override".into());
    }
    eprintln!(
        "Communication 8 button cycles, 4 battery contacts, 6 pulsing lights, both material slots restored"
    );
    Ok(())
}

/// Trigger an external damage event between ticks and follow its one-shot effect to destruction.
fn quench(
    content: &std::path::Path,
    world: &mut UWorld,
    runtime: &mut ue_engine::blueprint_generated_class::FLevelScriptRuntime<'_>,
) -> Result<(), String> {
    use core_uobject::frame::Value;
    runtime
        .process_event(
            76,
            "Elemental damage",
            &[Value::Double(-1.), Value::Double(1.)],
        )
        .map_err(|e| format!("Water damage: {e}"))?;
    runtime
        .tick_world(world, 0.)
        .map_err(|e| format!("Publish puff: {e}"))?;
    let request = runtime
        .particle_spawns()
        .iter()
        .find(|r| r.system.ends_with("/P_Steam_Puff"))
        .ok_or("Missing steam request")?;
    let serial = request.serial;
    let location = request.transform.translation;
    if !matches!(runtime.particle_event(serial,"K2_GetComponentLocation",&mut []).map_err(|e|format!("Puff location: {e}"))?,Value::Vector(v) if v==location)
    {
        return Err("Mismatched puff transform".into());
    }
    let count = runtime
        .spawned_sprites(serial)
        .ok_or("Steam expired on activation")?
        .iter()
        .map(|b| b.particles.len())
        .sum::<usize>();
    if !(4..=10).contains(&count) {
        return Err(format!("Unexpected puff count {count}"));
    }
    runtime
        .tick_world(world, 0.)
        .map_err(|e| format!("Paused puff: {e}"))?;
    if runtime.particle_spawns().iter().any(|r| r.serial == serial)
        || runtime
            .spawned_sprites(serial)
            .ok_or("Lost paused puff")?
            .iter()
            .map(|b| b.particles.len())
            .sum::<usize>()
            != count
    {
        return Err("Replayed puff".into());
    }
    for i in 0..32 {
        runtime
            .tick_world(world, 0.05)
            .map_err(|e| format!("Water frame {i}: {e}"))?;
        if i == 4 {
            draw_water(content, runtime, count).map_err(|e| format!("Water readback: {e}"))?;
            runtime
                .particle_event(serial, "Deactivate", &mut [])
                .map_err(|e| format!("Deactivate puff: {e}"))?;
            if !matches!(
                runtime
                    .particle_event(serial, "IsActive", &mut [])
                    .map_err(|e| format!("Puff activity: {e}"))?,
                Value::Bool(false)
            ) {
                return Err("Puff still active".into());
            }
        }
    }
    if runtime.spawned_sprites(serial).is_some()
        || runtime.particle_event(serial, "IsActive", &mut []).is_ok()
    {
        return Err("Expired puff still registered".into());
    }
    Ok(())
}

/// Draw the water component independently so flame pixels cannot hide a missing material.
fn draw_water(
    content: &std::path::Path,
    runtime: &ue_engine::blueprint_generated_class::FLevelScriptRuntime<'_>,
    puff: usize,
) -> Result<(), String> {
    let mut effects = ue_launch::FNiagaraWorldManager::default();
    effects
        .tick_level(content, runtime, 0.)
        .map_err(|e| format!("Water publication: {e}"))?;
    effects
        .sprites
        .retain(|name, _| name.ends_with("/M_raindrop"));
    let particle = effects
        .sprites
        .values()
        .flatten()
        .find(|p| p.color[3] > 0.)
        .ok_or("No live water droplets")?;
    let mut view =
        ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 640, 360), 0., 0.3, 1.);
    view.origin = std::array::from_fn(|i| particle.position[i] - view.forward[i] * 128.);
    let mut frame = rhi::FRHIMeshBatch::default();
    niagara::FNiagaraRendererSprites::default()
        .append_lit(content, &view, &effects.sprites, &mut frame, |_, _, _| {
            Err("Unexpected lit droplet".into())
        })
        .map_err(|e| format!("Water sprites: {e}"))?;
    let program = frame
        .sections
        .iter()
        .find_map(|s| s.particle.as_ref())
        .ok_or("No droplet material")?;
    let cube = program.cube.as_ref().ok_or("No reflection cube")?;
    if !program.refractive || program.auxiliary.len() != 3 || cube.levels.len() < 6 {
        return Err("Incomplete droplet samplers".into());
    }
    eprintln!(
        "Communication water puff={puff} quads={} cube={:?} faces/mips={} code={}",
        frame.indices.len() / 6,
        cube.extent,
        cube.levels.len(),
        program.constants[0][0]
    );
    draw_particles(&view, frame, "water").map_err(|e| format!("Draw droplets: {e}"))
}

/// Deliver interface damage and track spawn-only material parameters over successive frames.
fn ignite(
    world: &mut UWorld,
    runtime: &mut ue_engine::blueprint_generated_class::FLevelScriptRuntime<'_>,
) -> Result<(), String> {
    use core_uobject::frame::Value;
    runtime
        .process_event(
            76,
            "Elemental damage",
            &[Value::Double(1.), Value::Double(0.)],
        )
        .map_err(|e| format!("Ignition: {e}"))?;
    let mut live = std::collections::BTreeMap::new();
    let mut reused = 0;
    for i in 0..12 {
        runtime
            .tick_world(world, 0.05)
            .map_err(|e| format!("Fire tick {i}: {e}"))?;
        for particle in runtime
            .sprite_batches()
            .flat_map(|batch| &batch.particles)
            .filter(|p| p.atlas == [6, 6])
        {
            if let Some(old) = live.insert(particle.id, particle.dynamic) {
                if old[..2] != particle.dynamic[..2] {
                    return Err("Flame parameters changed after spawn".into());
                }
                reused += 1;
            }
        }
    }
    if reused == 0 || live.values().all(|v| v[1] == 0.) {
        return Err(format!("No sustained flames: {live:?}"));
    }
    eprintln!("Communication flames={} retained={reused}", live.len());
    Ok(())
}

/// Compare the same world receiver with the source in front, behind and outside its radius.
fn moving_light(world: &mut UWorld) -> Result<(), String> {
    let view = ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 640, 360), 0., 0., 1.);
    let point: [f32; 3] = std::array::from_fn(|i| view.origin[i] + view.forward[i] * 900.);
    let mut samples = Vec::new();
    for distance in [300., -300., 1800.] {
        world
            .sprite_lights
            .push(ue_engine::particle_system::FParticleLight {
                position: std::array::from_fn(|i| point[i] + distance * view.forward[i]),
                color: [40.; 3],
                radius: 800.,
                exponent: 2.,
            });
        let grid = renderer::FTranslucencyLightingVolume::new(world, &view);
        world.sprite_lights.pop();
        let mut grid = grid.map_err(|e| format!("Moving light at {distance}: {e}"))?;
        samples.push([
            grid.sample(point, view.forward, 1.)[0],
            grid.sample(point, view.forward, 0.)[0],
        ]);
    }
    if samples[0][0] <= samples[1][0]
        || samples[0][1] <= samples[2][1]
        || samples[1][1] <= samples[2][1]
    {
        return Err(format!("Volume light response {samples:?}"));
    }
    Ok(())
}

/// Follow the placed steam emitter through simulation, texture binding and vertex expansion.
fn steam(
    content: &std::path::Path,
    world: &UWorld,
    level: &ue_engine::blueprint_generated_class::FLevelScriptRuntime<'_>,
) -> Result<(), String> {
    let mut effects = ue_launch::FNiagaraWorldManager::default();
    effects
        .tick_level(content, level, 0.)
        .map_err(|e| format!("Publish steam: {e}"))?;
    let steam = effects
        .sprites
        .values()
        .flatten()
        .find(|p| p.atlas == [8, 8] && p.sub_image.fract() > 0. && p.color[3] > 0.)
        .ok_or("No interpolated steam sprite")?;
    let particle = effects
        .sprites
        .values()
        .flatten()
        .find(|p| p.atlas == [6, 6] && p.color[3] > 0.)
        .ok_or("No burning sprites")?;
    let mut view =
        ue_engine::FSceneView::orbit(ue_core::FIntRect::new(0, 0, 640, 360), 0., 0.3, 1.);
    let distance = particle
        .position
        .iter()
        .zip(steam.position)
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f32>()
        .sqrt();
    view.origin =
        std::array::from_fn(|i| particle.position[i] - view.forward[i] * distance.max(500.));
    let mut frame = rhi::FRHIMeshBatch::default();
    let mut volume = renderer::FTranslucencyLightingVolume::new(world, &view)
        .map_err(|e| format!("Steam lighting: {e}"))?;
    niagara::FNiagaraRendererSprites::default()
        .append_lit(
            content,
            &view,
            &effects.sprites,
            &mut frame,
            |position, normal, intensity| Ok(volume.sample(position, normal, intensity)),
        )
        .map_err(|e| format!("Render steam: {e}"))?;
    if !frame.sections.iter().any(|s| {
        matches!(
            s.blend,
            rhi::ERHIMeshBlend::SubUV {
                fade: Some(150.),
                translucent: true
            }
        )
    }) || !frame
        .vertices
        .iter()
        .any(|v| matches!(v.id, [7, 0 | 7, 0, 1..=255]))
    {
        return Err("Missing soft SubUV draw".into());
    }
    let programs: Vec<_> = frame
        .sections
        .iter()
        .filter_map(|s| s.particle.as_ref())
        .collect();
    if !programs.iter().any(|p| p.refractive) || !programs.iter().any(|p| !p.auxiliary.is_empty()) {
        return Err(format!(
            "Missing heat or flame pixel program: {}",
            programs.len()
        ));
    }
    if volume.resident_cells() == [0; 2] {
        return Err("Steam did not sample the lighting volume".into());
    }
    eprintln!(
        "Communication steam cells={:?} sprites={} first texture={:?}",
        volume.resident_cells(),
        frame.vertices.len() / 4,
        frame.sections[0].texture.as_ref().map(|t| t.extent)
    );
    draw_particles(&view, frame, "flames").map_err(|e| format!("Fire readback: {e}"))
}

/// Isolate the selected material quads so the opaque level and other emitters cannot mask a failed draw.
fn draw_particles(
    view: &ue_engine::FSceneView,
    frame: rhi::FRHIMeshBatch,
    label: &str,
) -> Result<(), String> {
    let world = UWorld::default();
    let mut proxy = renderer::FSkeletalMeshSceneProxy::default();
    let preview = proxy
        .draw_dynamic(None, &world, view, 10., |batch| {
            batch.vertices = frame.vertices;
            for mut section in frame.sections {
                if section
                    .particle
                    .as_ref()
                    .is_none_or(|p| p.auxiliary.is_empty())
                {
                    continue;
                }
                let start = section.first as usize;
                let end = start + section.count as usize;
                section.first = u32::try_from(batch.indices.len())
                    .map_err(|e| format!("Particle indices: {e}"))?;
                batch.indices.extend_from_slice(&frame.indices[start..end]);
                batch.sections.push(section);
            }
            Ok(())
        })
        .map_err(|e| format!("Particle projection: {e}"))?
        .ok_or("No sprite draw")?;
    let size = (view.rect.width() as u32, view.rect.height() as u32);
    let shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Sprite shaders: {e}"))?;
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(size, &shaders)
        .map_err(|e| format!("Particle device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(backend));
    let mut slate = slate_rhi_renderer::FSlateRHIRenderer::default();
    let mut list = slate_core::FSlateWindowElementList::new(view.rect.width(), view.rect.height());
    list.fill(list.bounds, 0);
    slate
        .stage_mesh(&list, renderer.backend.as_mut(), Some(preview))
        .map_err(|e| format!("Stage particles: {e}"))?;
    let ui = slate
        .draw_window(list)
        .map_err(|e| format!("Particle background: {e}"))?;
    let bytes = renderer
        .render_timed(
            &[],
            &world,
            size,
            ui,
            true,
            &mut renderer::FRenderTimings::default(),
        )
        .map_err(|e| format!("Submit particles: {e}"))?
        .ok_or("No particle frame")?;
    let lit = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[..3] != [0; 3])
        .count();
    if lit == 0 || lit == bytes.len() / 4 {
        return Err(format!("Invalid {label} coverage {lit}"));
    }
    eprintln!("Communication {label} covered {lit} pixels");
    Ok(())
}
