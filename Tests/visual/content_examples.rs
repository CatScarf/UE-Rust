use std::path::Path;
use ue_engine::{FSceneView, UWorld};

const WELCOME: &str = "/Game/Maps/ExampleProjectWelcome";

/// Recognize the packaged example map even when the launcher renames the descriptor.
pub fn matches_project(path: &Path) -> Result<bool, String> {
    let folder = path.parent().ok_or("Missing project directory")?;
    folder
        .join("Content/Maps/ExampleProjectWelcome.umap")
        .try_exists()
        .map_err(|e| format!("Inspect example content: {e}"))
}

/// Open the official content project and compare its startup actors across editor and runtime.
pub fn run(project: &Path) -> Result<(), String> {
    let mut editor = level_editor::SLevelEditor::new("Content Examples".into());
    let start = std::time::Instant::now();
    editor
        .open_project(project, None)
        .map_err(|e| format!("Open welcome map: {e}"))?;
    if let Some(issue) = editor.package_errors().first() {
        return Err(format!("Project registry: {issue}"));
    }
    if editor.world.map_package.as_deref() != Some(WELCOME) {
        return Err(format!(
            "Unexpected startup map {:?}",
            editor.world.map_package
        ));
    }
    let assets = editor.assets();
    if let Some(level) = editor
        .world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
    {
        let components: Vec<_> = level.attached.values().flatten().collect();
        let instances: usize = components.iter().map(|c| c.instances.len()).sum();
        eprintln!(
            "Welcome components={} instances={instances} errors={} first={:?}",
            components.len(),
            level.component_errors.len(),
            level.component_errors.first()
        );
        if instances == 0 || !level.component_errors.is_empty() {
            return Err(format!(
                "Constructed mesh data: {:?}",
                level.component_errors.first()
            ));
        }
    }
    let mut failures = Vec::new();
    let mut maps = 0;
    let mut actors = 0;
    for map in assets.iter().filter(|asset| {
        asset.class == "World"
            && asset
                .path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("umap"))
    }) {
        maps += 1;
        if map.package_name == WELCOME {
            actors += editor.world.actors.len();
            continue;
        }
        match UWorld::bounds(assets, map) {
            Ok(Some(world)) => actors += world.actors.len(),
            Ok(None) => {}
            Err(error) => failures.push(format!("{}: {error}", map.name)),
        }
    }
    eprintln!(
        "Examples packages={} maps={maps} actors={actors} failures={} elapsed={:?}",
        assets.len(),
        failures.len(),
        start.elapsed()
    );
    for failure in failures.iter().take(6) {
        eprintln!("Map failure {failure}");
    }
    if editor.world.geometry.is_none() {
        editor
            .toggle_mesh(ue_engine::mesh::EMeshView::Source)
            .map_err(|e| format!("Welcome geometry: {e}"))?;
    }
    let (mut game, settings) =
        ue_launch::load_world(project, None).map_err(|e| format!("Launch welcome: {e}"))?;
    let scene = game.geometry.as_ref().ok_or("No welcome geometry")?;
    let preview = editor.world.geometry.as_ref().ok_or("No editor geometry")?;
    if game.actors.len() != editor.world.actors.len() || scene.triangles() != preview.triangles() {
        return Err("Editor and runtime loaded different welcome scenes".into());
    }
    eprintln!(
        "Welcome actors={} drawable={} triangles={} unresolved={}",
        game.actors.len(),
        scene.components.iter().flatten().count(),
        scene.triangles(),
        scene.unresolved.len(),
    );
    if let Some(error) = scene.unresolved.first() {
        return Err(format!("Welcome geometry: {error}"));
    }
    let partition = game.partition.as_ref().ok_or("Missing welcome level")?;
    let level = partition
        .persistent_level
        .as_ref()
        .ok_or("Welcome actor exports not loaded")?;
    if !level
        .attached
        .keys()
        .any(|&i| scene.components[i].is_some() && game.actors[i].visible)
    {
        return Err("No visible constructed meshes in welcome scene".into());
    }
    let mut materials = std::collections::BTreeMap::new();
    for mesh in scene.components.iter().flatten() {
        for section in mesh.sections() {
            let path = section.material.as_deref().unwrap_or("<missing>");
            let status = match &section.surface {
                Some(Ok(surface))
                    if surface
                        .program
                        .as_ref()
                        .is_some_and(|p| p.emissive_output.is_some()) =>
                {
                    "emissive"
                }
                Some(Ok(surface)) if surface.program.is_some() => "graph",
                Some(Ok(_)) => "uniform",
                Some(Err(e)) => e.rsplit(": ").next().unwrap_or(e.as_str()),
                None => "unassigned",
            };
            *materials.entry((path, status)).or_insert(0usize) += section.triangles().len();
        }
    }
    let mut rows: Vec<_> = materials.into_iter().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1));
    for ((path, status), count) in &rows {
        eprintln!("Welcome section {count} {path} {status}");
    }
    let pose = editor
        .world
        .perspective_view()
        .ok_or("Missing saved welcome camera")?;
    let mut ready = 0usize;
    let mut emissive = 0usize;
    for ((_, status), triangles) in &rows {
        if matches!(*status, "uniform" | "graph" | "emissive") {
            ready += triangles;
        }
        if *status == "emissive" {
            emissive += triangles;
        }
    }
    eprintln!(
        "Welcome material triangles {ready}/{} emissive={emissive}",
        scene.triangles()
    );
    if emissive == 0 || ready < scene.triangles() * 99 / 100 {
        return Err("Missing emissive graph or welcome shader coverage below 99%".into());
    }
    render(&mut game, settings, pose).map_err(|e| format!("Draw welcome: {e}"))?;
    if !failures.is_empty() {
        return Err(format!(
            "{} maps failed, first: {}",
            failures.len(),
            failures[0]
        ));
    }
    Ok(())
}

/// Read back distinct camera views without writing images or modifying project files.
fn render(
    world: &mut UWorld,
    settings: ue_engine::FPostProcessSettings,
    pose: ue_engine::FLevelViewportInfo,
) -> Result<(), String> {
    let shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Welcome shaders: {e}"))?;
    let extent = (320, 180);
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(extent, &shaders)
        .map_err(|e| format!("Welcome device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(backend));
    let mut previous = None;
    let slate = vec![0; 320 * 180 * 4];
    for yaw in [0., 30., -30.] {
        let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), yaw, 0.3, 1.);
        let mut camera = pose;
        camera.cam_rotation[1] += yaw;
        view.perspective(camera, 1.);
        view.grid = false;
        view.editor = false;
        view.post_process = world.post_process_settings(view.origin, settings);
        let mut stats = renderer::FRenderTimings::default();
        let pixels = renderer
            .render_timed(
                std::slice::from_ref(&view),
                world,
                extent,
                &slate,
                true,
                &mut stats,
            )
            .map_err(|e| format!("Camera {yaw}: {e}"))?
            .ok_or("No welcome readback")?;
        eprintln!(
            "Welcome yaw={yaw} bytes={} textures={} shared={} evicted={} lights={}",
            stats.scene_bytes,
            stats.resident_textures,
            stats.shared_textures,
            stats.evicted_mips,
            world.partition.as_ref().map_or(0, |p| p.lights.len())
        );
        if stats.resident_textures == 0 || stats.shared_textures == 0 {
            return Err("Missing shared welcome material textures".into());
        }
        if pixels.len() != slate.len()
            || pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[..3] == pixels[..3])
            || previous.as_ref() == Some(&pixels)
        {
            return Err(format!("Missing scene variation at {yaw}"));
        }
        previous = Some(pixels);
    }
    let scene = world
        .geometry
        .as_ref()
        .ok_or("Missing geometry for raster pass")?;
    let mut skipped = 0;
    for (actor, component) in world.actors.iter_mut().zip(&scene.components) {
        if actor.visible
            && component
                .as_ref()
                .is_some_and(|mesh| mesh.batches(false).any(|batch| batch.resource().is_none()))
        {
            eprintln!(
                "Welcome excluded {} triangles={}",
                actor.label,
                component.as_ref().map_or(0, |m| m.faces().len())
            );
            actor.visible = false;
            skipped += 1;
        }
    }
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), 0., 0.3, 1.);
    view.perspective(pose, 1.);
    view.grid = false;
    view.editor = false;
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    use ue_engine::ESceneTextureId as Channel;
    for (name, channel) in [
        ("base", Channel::BaseColor),
        ("roughness", Channel::Roughness),
        ("normal", Channel::WorldNormal),
    ] {
        view.buffer = channel;
        let mut stats = renderer::FRenderTimings::default();
        let image = renderer
            .render_timed(
                std::slice::from_ref(&view),
                world,
                extent,
                &slate,
                true,
                &mut stats,
            )
            .map_err(|e| format!("Opaque {name}: {e}"))?
            .ok_or("Missing GBuffer readback")?;
        eprintln!(
            "Welcome opaque {name} triangles={} skipped actors={skipped}",
            stats.gbuffer_triangles
        );
        if stats.gbuffer_triangles == 0
            || image
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[..3] == image[..3])
        {
            return Err(format!("Missing opaque {name} draw"));
        }
    }
    Ok(())
}
