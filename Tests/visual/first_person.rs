use renderer::FSceneRenderer;
use slate_core::FSlateWindowElementList;
use ue_engine::{FSceneView, UWorld};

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
        if !matches!(i, 35 | 74 | 90) {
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
        view.post_process = world.post_process_settings(view.origin, settings);
        let mesh = player
            .draw_character(&world, &view)
            .map_err(|e| format!("Deform pawn: {e}"))?
            .ok_or("Owner mesh outside player view")?;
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
