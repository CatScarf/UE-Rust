use renderer::FSceneRenderer;
use slate_core::FSlateWindowElementList;
use ue_engine::{FSceneView, UWorld};

#[path = "material_drop.rs"]
mod material_drop;

const SIZE: (u32, u32) = (640, 360);

/// Compare game passes with identical cameras, material resources, depth and Slate composition.
fn capture(
    scene: &mut FSceneRenderer,
    world: &UWorld,
    view: &FSceneView,
    ui: &[u8],
    draw: Option<rhi::FRHIMeshPreview>,
) -> Result<Vec<u8>, String> {
    scene
        .backend
        .set_mesh_preview(draw)
        .map_err(|e| format!("Submit player: {e}"))?;
    let frame = scene
        .render(view, world, SIZE, ui, true)
        .map_err(|e| format!("Game readback: {e}"))?
        .ok_or("No player image")?;
    if frame.len() != SIZE.0 as usize * SIZE.1 as usize * 4 {
        return Err(format!("Unexpected readback size {}", frame.len()));
    }
    Ok(frame)
}

/// Locate owner pixels independently of background motion and post-process exposure.
fn silhouette(background: &[u8], frame: &[u8]) -> Vec<bool> {
    background
        .as_chunks::<4>()
        .0
        .iter()
        .zip(frame.as_chunks::<4>().0)
        .map(|(a, b)| a[..3] != b[..3])
        .collect()
}

/// Render the possessed pawn through the default map and inspect movement without saving captures.
pub fn run(project: &std::path::Path) -> Result<(), String> {
    let (world, settings) =
        ue_launch::load_world(project, None).map_err(|e| format!("Load game: {e}"))?;
    let mut assets = ue_launch::FPlayerAssets::from_project(project, &world)
        .map_err(|e| format!("Spawn pawn: {e}"))?;
    if project.file_stem().is_some_and(|s| s == "TP_TopDownBP") {
        material_drop::run(project).map_err(|e| format!("Drop a mounted material: {e}"))?;
    }
    let mut player = assets.bind().map_err(|e| format!("Bind game input: {e}"))?;
    player
        .prepare_character()
        .map_err(|e| format!("Prepare owner resources: {e}"))?;
    let mut shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Game shaders: {e}"))?;
    let material = FSceneRenderer::primary_material(&world)
        .map_err(|e| format!("Select world shader: {e}"))?
        .map(|(shader, _)| shader);
    if let Some(shader) = &material {
        shaders.compute = shader_format_d3d::material_shader(&ubt::root(), &shader.source())
            .map_err(|e| format!("Build game material: {e}"))?;
    }
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(SIZE, &shaders)
        .map_err(|e| format!("Game device: {e}"))?;
    let mut renderer = FSceneRenderer::new(Box::new(backend)).with_material(material);
    let mut slate = slate_rhi_renderer::FSlateRHIRenderer::default();
    let mut list = FSlateWindowElementList::new(SIZE.0 as i32, SIZE.1 as i32);
    list.viewport(list.bounds);
    let ui = slate
        .draw(&list)
        .map_err(|e| format!("Viewport layer: {e}"))?;
    let mut previous: Option<Vec<bool>> = None;
    for i in 0..=90 {
        if i == 40 {
            if player.show_cursor() {
                player.pointer(ue_core::FIntPoint { x: 425, y: 180 });
                player.keyboard(1, true)
            } else {
                player.keyboard(87, true)
            }
        }
        if player.show_cursor() && i == 43 {
            player.keyboard(1, false)
        }
        if player.show_cursor() && i == 76 {
            player.pointer(ue_core::FIntPoint { x: 210, y: 180 });
            player.keyboard(1, true)
        }
        if player.spring_arm().is_none() && i < 30 {
            player.mouse(0, -16)
        }
        let pose = player
            .tick_delta(&world, 1. / 60.)
            .map_err(|e| format!("Tick pawn {i}: {e}"))?;
        if player.show_cursor() {
            let mut projection = FSceneView::orbit(list.bounds, 0., 0., 1.);
            projection.perspective(pose, player.camera_zoom());
            player.set_view(&projection);
        }
        if !(matches!(i, 35 | 74 | 90) || i == 44 && player.show_cursor()) {
            continue;
        }
        if player.spring_arm().is_none() && pose.cam_rotation[0].to_radians().sin() >= 0. {
            return Err(format!(
                "Mouse look failed to lower camera: {:?}",
                pose.cam_rotation
            ));
        }
        let mut view = FSceneView::orbit(list.bounds, 0., 0., 1.);
        view.grid = false;
        view.perspective(pose, player.camera_zoom());
        view.post_process = world.post_process_settings(view.origin, settings.clone());
        let mesh = player
            .draw_character(&world, &view)
            .map_err(|e| format!("Deform pawn: {e}"))?
            .ok_or("Owner mesh outside player view")?;
        let coverage = if player.show_cursor() && i == 44 {
            let last = mesh.sections.last().ok_or("Missing burst")?;
            let texture = last.texture.as_ref().ok_or("Untextured burst")?;
            let rhi::ERHIMeshBlend::Masked(clip) = last.blend else {
                return Err("Missing burst coverage mask".into());
            };
            let pixels = texture.levels.first().ok_or("Missing coverage mip")?;
            let alpha = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|c| f32::from(c[3]) / 255. >= clip)
                .count();
            if alpha == 0 || alpha == pixels.len() / 4 {
                return Err(format!("Degenerate coverage {alpha}"));
            }
            eprintln!(
                "Niagara masked triangles={} extent={:?} opaque={alpha}",
                last.count / 3,
                texture.extent
            );
            let hidden = std::mem::take(&mut player.effects);
            let plain = player
                .draw_character(&world, &view)
                .map_err(|e| format!("Character pass: {e}"))?;
            player.effects = hidden;
            let plain = capture(&mut renderer, &world, &view, ui, plain)
                .map_err(|e| format!("Without effects: {e}"))?;
            let mut opaque = player
                .draw_character(&world, &view)
                .map_err(|e| format!("Full coverage: {e}"))?
                .ok_or("No emitter")?;
            let sections =
                std::sync::Arc::get_mut(&mut opaque.sections).ok_or("Shared test sections")?;
            sections.last_mut().ok_or("No particle section")?.blend = rhi::ERHIMeshBlend::Opaque;
            let opaque = capture(&mut renderer, &world, &view, ui, Some(opaque))
                .map_err(|e| format!("Opaque effect: {e}"))?;
            Some((plain, opaque))
        } else {
            None
        };
        let geometry = (mesh.vertices.len(), mesh.indices.len() / 3);
        let mut expanded = view.clone();
        expanded.focal *= 0.125;
        let mut reference = player
            .draw_character(&world, &expanded)
            .map_err(|e| format!("Conservative draw: {e}"))?
            .ok_or("Missing conservative draw")?;
        if reference.indices.len() < mesh.indices.len() {
            return Err("Expanded frustum discarded visible triangles".into());
        }
        let total = reference.indices.len() / 3;
        reference.transform = mesh.transform;
        if let (Some(from), Some(to)) = (&mesh.scene_depth, &mut reference.scene_depth) {
            to.transform = from.transform
        }
        let background = capture(&mut renderer, &world, &view, ui, None)
            .map_err(|e| format!("Map pass: {e}"))?;
        let frame = capture(&mut renderer, &world, &view, ui, Some(mesh))
            .map_err(|e| format!("Player pass: {e}"))?;
        if let Some((plain, opaque)) = coverage {
            let changed = silhouette(&plain, &frame)
                .into_iter()
                .filter(|v| *v)
                .count();
            if changed == 0 {
                return Err("Invisible particle draw".into());
            }
            let total = silhouette(&plain, &opaque)
                .into_iter()
                .filter(|v| *v)
                .count();
            if changed >= total {
                return Err(format!("Mask did not reduce coverage {changed}/{total}"));
            }
            eprintln!("Niagara visible pixels={changed} unmasked={total}");
        }
        let expected = capture(&mut renderer, &world, &view, ui, Some(reference))
            .map_err(|e| format!("Conservative pass: {e}"))?;
        let difference = expected
            .as_chunks::<4>()
            .0
            .iter()
            .zip(frame.as_chunks::<4>().0)
            .filter(|(a, b)| a != b)
            .count();
        if difference != 0 {
            return Err(format!(
                "Frustum mismatch at {i}: {difference} pixels, {geometry:?} of {total} triangles"
            ));
        }
        if i == 90 && player.show_cursor() {
            let content = project
                .parent()
                .ok_or("Missing project directory")?
                .join("Content");
            let mut location = player.movement_state().0.position;
            location[1] += 120.;
            let request = ue_engine::pawn::controller::FSystemSpawnRequest {
                system: "/Niagara/DefaultAssets/Templates/Systems/FountainLightweight".into(),
                location,
                rotation: [0.; 3],
                scale: [1.; 3],
                auto_destroy: true,
                auto_activate: true,
            };
            player
                .effects
                .tick(&content, &[request], 0.)
                .map_err(|e| format!("Spawn fountain: {e}"))?;
            player
                .effects
                .tick(&content, &[], 0.5)
                .map_err(|e| format!("Tick fountain: {e}"))?;
            let draw = player
                .draw_character(&world, &view)
                .map_err(|e| format!("Draw fountain: {e}"))?
                .ok_or("Missing sprite stream")?;
            let batch = draw.sections.last().ok_or("No sprite batch")?;
            if batch.blend != rhi::ERHIMeshBlend::Additive || batch.count != 45 * 6 {
                return Err(format!(
                    "Sprite batch {:?} count {}",
                    batch.blend, batch.count
                ));
            }
            let texture = batch.texture.as_ref().ok_or("Missing sprite mask")?;
            let base = texture.levels.first().ok_or("Missing sprite mip")?;
            let side = texture.extent[0] as usize;
            if base[3] >= base[((side / 2) * side + side / 2) * 4 + 3] {
                return Err(format!("Expected radial falloff at {side}"));
            }
            let image = capture(&mut renderer, &world, &view, ui, Some(draw))
                .map_err(|e| format!("Sprite composite: {e}"))?;
            let mut brighter = 0;
            for (a, b) in frame
                .as_chunks::<4>()
                .0
                .iter()
                .zip(image.as_chunks::<4>().0)
            {
                if (0..3).any(|c| b[c] < a[c]) {
                    return Err(format!("Additive sprite darkened {a:?} to {b:?}"));
                }
                if a[..3] != b[..3] {
                    brighter += 1
                }
            }
            if brighter == 0 {
                return Err("Invisible fountain".into());
            }
            for p in player.effects.sprites.values_mut().flatten() {
                for (v, origin) in p.position.iter_mut().zip(view.origin) {
                    *v = origin + (*v - origin) * 2.;
                }
                p.size = p.size.map(|v| v * 2.);
            }
            let behind = player
                .draw_character(&world, &view)
                .map_err(|e| format!("Project below ground: {e}"))?;
            let hidden = capture(&mut renderer, &world, &view, ui, behind)
                .map_err(|e| format!("Occluded sprites: {e}"))?;
            let leaked = silhouette(&frame, &hidden)
                .into_iter()
                .filter(|v| *v)
                .count();
            if leaked != 0 {
                return Err(format!("Sprites visible through floor: {leaked}"));
            }
            eprintln!(
                "Niagara additive sprites=45 mask={side} brighter={brighter} behind={leaked}"
            );
        }
        let visible = silhouette(&background, &frame);
        let pixels = visible.iter().filter(|&&v| v).count();
        if pixels == 0 || pixels == visible.len() {
            return Err(format!(
                "Invalid player coverage {pixels} at {i}, geometry={geometry:?}"
            ));
        }
        if previous.as_ref() == Some(&visible) {
            return Err(format!("Stationary owner silhouette at frame {i}"));
        }
        previous = Some(visible);
        eprintln!(
            "Player frame {i} geometry={geometry:?} coverage={pixels} expanded={total} delta={difference}"
        );
    }
    Ok(())
}
