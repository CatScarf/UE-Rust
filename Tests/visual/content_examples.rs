use std::path::Path;
use ue_engine::{FSceneView, UWorld};

mod advanced;
mod audio_ui;
mod blueprint;
mod camera;
mod communication;
mod enhanced;
mod landscape;
mod mouse;
mod overview;
mod paper2d;
mod procedural;
mod splines;
mod world_streaming;

/// Check the saved instance values against the registers submitted by each display section.
fn display_parameters(world: &UWorld) -> Result<(), String> {
    let level = world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .ok_or("Missing saved level")?;
    let geometry = world.geometry.as_ref().ok_or("Missing display geometry")?;
    let mut colors = std::collections::BTreeSet::new();
    for mesh in geometry.components.iter().flatten() {
        for section in mesh.sections() {
            let Some(id) = section.dynamic_material else {
                continue;
            };
            let instance = level
                .material_instances
                .get(&id)
                .ok_or_else(|| format!("Missing saved MID {id}"))?;
            if instance.parent.as_deref() != Some("/Game/Global/DemoRoom/Materials/M_Display") {
                continue;
            }
            let Some(ue_engine::materials::FMaterialParameterValue::Vector([r, g, b, _])) =
                ue_engine::materials::UMaterialInstance::resolve(
                    std::slice::from_ref(instance),
                    "Colour",
                    true,
                )
            else {
                continue;
            };
            let shader = section
                .surface
                .as_ref()
                .and_then(|s| s.as_ref().ok())
                .and_then(|s| s.program.as_ref())
                .ok_or("No display shader")?;
            let binding = shader
                .parameters
                .iter()
                .find(|b| {
                    b.name.eq_ignore_ascii_case("Colour")
                        && b.source == ue_engine::material_compiler::EMaterialParameterSource::Rgb
                })
                .ok_or("Missing display colour binding")?;
            let rgb = [*r, *g, *b];
            if shader.instructions[binding.register][1..] != rgb {
                return Err(format!("Display MID {id} lost its saved colour"));
            }
            colors.insert(rgb.map(f32::to_bits));
        }
    }
    if colors.len() < 2 {
        return Err("Expected distinct saved display colours".into());
    }
    Ok(())
}

/// Identify loose example maps without confusing ordinary project or fixture inputs.
pub(super) fn is_example_map(map: &Path) -> bool {
    map.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("umap"))
        && map
            .ancestors()
            .find(|parent| parent.file_name().is_some_and(|name| name == "Content"))
            .is_some_and(|content| {
                map.starts_with(content.join("Maps"))
                    && content.join("Maps/ExampleProjectWelcome.umap").is_file()
            })
}

/// Derive the package from the mounted content root so sublevels retain their directory names.
pub(super) fn focused(map: &Path) -> Result<(), String> {
    let content = map
        .ancestors()
        .find(|parent| parent.file_name().is_some_and(|name| name == "Content"))
        .ok_or("Missing map content directory")?;
    let relative = map
        .strip_prefix(content)
        .map_err(|e| format!("Resolve example mount: {e}"))?
        .with_extension("");
    if relative
        .components()
        .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(format!("Invalid game package {}", relative.display()));
    }
    let package = format!(
        "/Game/{}",
        relative
            .to_str()
            .ok_or("Non-Unicode package name")?
            .replace('\\', "/")
    );
    let path = package.as_str();
    let folder = content.parent().ok_or("Missing project directory")?;
    let mut project = None;
    for entry in std::fs::read_dir(folder).map_err(|e| format!("List example project: {e}"))? {
        let path = entry
            .map_err(|e| format!("Read project entry: {e}"))?
            .path();
        if path.extension().is_some_and(|ext| ext == "uproject") {
            project = Some(path);
            break;
        }
    }
    let (mut world, settings) =
        ue_launch::load_world(&project.ok_or("No project descriptor")?, Some(path))
            .map_err(|e| format!("Open {path}: {e}"))?;
    if path == WELCOME {
        display_parameters(&world).map_err(|e| format!("Welcome instances: {e}"))?;
        let engine = std::env::var_os("UE_ENGINE_DIR").ok_or("Missing engine mount")?;
        let partition = world.partition.as_mut().ok_or("Missing camera partition")?;
        ue_engine::camera_component::UCameraProxyMeshComponent::register(partition, |name| {
            let path = name
                .strip_prefix("/Engine/")
                .ok_or_else(|| format!("Unexpected editor package {name}"))?;
            Ok(Some(
                Path::new(&engine)
                    .join("Content")
                    .join(path)
                    .with_extension("uasset"),
            ))
        })
        .map_err(|e| format!("Register editor proxies: {e}"))?;
    }
    if path == landscape::MAP {
        landscape::run(&world).map_err(|e| format!("Landscape: {e}"))?
    } else if path == enhanced::MAP {
        enhanced::run(content, &mut world).map_err(|e| format!("Enhanced input: {e}"))?
    } else if path == procedural::MAP {
        procedural::run(content, &mut world).map_err(|e| format!("Procedural meshes: {e}"))?
    } else if path == mouse::MAP {
        mouse::run(content, &mut world).map_err(|e| format!("Mouse: {e}"))?
    } else if path == advanced::MAP {
        advanced::run(content, &mut world).map_err(|e| format!("Advanced: {e}"))?
    } else if path == communication::MAP {
        communication::run(content, &mut world).map_err(|e| format!("Communication: {e}"))?
    } else if path == overview::MAP {
        overview::run(content, &mut world).map_err(|e| format!("Overview events: {e}"))?
    } else if path == splines::MAP {
        splines::run(content, &mut world).map_err(|e| format!("Spline components: {e}"))?
    } else if path == paper2d::MAP {
        paper2d::run(content, &world).map_err(|e| format!("Paper2D showcase: {e}"))?
    } else if matches!(
        path,
        audio_ui::AUDIO_MAP
            | audio_ui::UMG_MAP
            | audio_ui::SLATE_POST_MAP
            | audio_ui::COMMON_UI_MAP
    ) {
        audio_ui::run(content, &world, path).map_err(|e| format!("Audio/UI showcase: {e}"))?
    } else if path == world_streaming::RENDER_TO_TARGET_MAP {
        world_streaming::run_render_to_target(content, &mut world)
            .map_err(|e| format!("RenderToTarget showcase: {e}"))?;
    } else if matches!(
        path,
        world_streaming::LEVEL_STREAMING_MAP
            | world_streaming::DATA_LAYERS_MAP
            | world_streaming::WP_STREAMING_MAP
    ) {
        let reg = asset_registry::FAssetRegistry::scan(content)
            .map_err(|e| format!("Scan streaming registry: {e}"))?;
        if path == world_streaming::LEVEL_STREAMING_MAP {
            let config =
                ue_core::config::FConfigFile::read(&folder.join("Config/DefaultEngine.ini"))
                    .map_err(|e| format!("Streaming config: {e}"))?;
            world_streaming::run_level_streaming(content, &reg.assets, Some(&config), &mut world)
                .map_err(|e| format!("Level_Streaming showcase: {e}"))?;
        } else if path == world_streaming::DATA_LAYERS_MAP {
            world_streaming::run_data_layers(content, &reg.assets, &mut world)
                .map_err(|e| format!("Level_DataLayers showcase: {e}"))?;
        } else {
            world_streaming::run_world_partition(content, &reg.assets, &mut world)
                .map_err(|e| format!("Level_WorldPartitionStreaming showcase: {e}"))?;
        }
    }
    check_bindings(&world, path).map_err(|e| format!("Map geometry: {e}"))?;
    let bytes = std::fs::read(map).map_err(|e| format!("Read saved camera: {e}"))?;
    world.editor_views = ue_engine::FLevelViewportInfo::read(&bytes)
        .map_err(|e| format!("Read map cameras: {e}"))?;
    if path == WELCOME {
        camera_proxies(&world).map_err(|e| format!("Welcome visualization: {e}"))?;
    }
    render_map(&world, path, settings).map_err(|e| format!("Render {path}: {e}"))
}

/// Exercise saved component attachment, hit selection and game-view isolation.
fn camera_proxies(world: &UWorld) -> Result<(), String> {
    let partition = world.partition.as_ref().ok_or("Missing partition")?;
    let level = partition.persistent_level.as_ref().ok_or("Missing level")?;
    let hidden: Vec<_> = partition
        .actors
        .iter()
        .filter(|a| level.unlisted_actors.contains(&a.guid))
        .map(|a| &a.label)
        .collect();
    let folders: Vec<_> = partition.folders.values().map(|f| &f.label).collect();
    if partition.actors.len().checked_sub(hidden.len()) != Some(33)
        || !partition.folders.values().any(|folder| {
            folder.label == "Lighting"
                && partition
                    .actors
                    .iter()
                    .any(|actor| actor.folder == folder.guid)
        })
    {
        return Err(format!(
            "Welcome Outliner excluded={hidden:?} folders={folders:?}"
        ));
    }
    for &owner in level.arrows.keys() {
        if matches!(
            partition.actors[owner].class.as_str(),
            "PlayerStart" | "SkyAtmosphere" | "DirectionalLight"
        ) {
            return Err(format!(
                "Duplicate native arrow on {}",
                partition.actors[owner].label
            ));
        }
    }
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 1280, 720), 0., 0., 1.);
    view.perspective(world.perspective_view().ok_or("Missing saved camera")?, 1.);
    view.editor = true;
    view.show_cameras = true;
    let camera = view
        .camera_proxies(world)
        .find(|proxy| partition.actors[proxy.owner].class == "BP_StartupLocation_C")
        .ok_or_else(|| {
            format!(
                "Missing startup proxy for {:?}, arrows {:?}",
                level.camera_attachments,
                level.arrows.keys()
            )
        })?;
    let arrows = level
        .arrows
        .get(&camera.owner)
        .ok_or("Missing startup arrow")?;
    let mut faces = 0;
    for arrow in arrows {
        let transform = partition.transforms[camera.owner];
        let mut valid = true;
        arrow.mesh(transform, &view, |face| {
            valid &= face.iter().all(|v| {
                let length_squared = v.normal.iter().map(|n| n * n).sum::<f32>();
                v.position.iter().all(|p| p.is_finite()) && (length_squared - 1.).abs() < 1e-5
            });
        });
        if !valid {
            return Err("Invalid editor arrow tangent basis".into());
        }
        arrow.project(transform, &view, |_| faces += 1);
    }
    let (center, _) = camera.mesh.render_bounds();
    let point = view
        .project(center)
        .ok_or("Startup camera behind viewport")?;
    let hit = view.trace(world, point);
    if faces == 0 || hit.map(|(i, _)| i) != Some(camera.owner) {
        return Err(format!(
            "Startup proxy owner={} center={center:?} point={point:?} hit={hit:?} arrow faces={faces}",
            camera.owner
        ));
    }
    eprintln!(
        "Startup proxy triangles={} arrow faces={faces} point={point:?}",
        camera.mesh.faces().len()
    );
    let owner = camera.owner;
    view.show_cameras = false;
    if view.camera_proxies(world).next().is_some()
        || view.trace(world, point).is_some_and(|(i, _)| i == owner)
    {
        return Err("Startup camera remained selectable with camera visualization disabled".into());
    }
    Ok(())
}

mod player;
mod pressure;
mod slider;
mod timeline;
mod widget;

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
    let folder = project.parent().ok_or("Missing Content Examples root")?;
    let mask =
        folder.join("Content/ExampleContent/Blueprint_Communication/Textures/T_Lightbulb_M.uasset");
    let bytes = std::fs::read(&mask).map_err(|e| format!("Read {}: {e}", mask.display()))?;
    let (source, srgb) = ue_engine::materials::texture::UTexture2D::source_with_gamma(&bytes)
        .map_err(|e| format!("Light bulb mask: {e}"))?;
    if srgb || source.width != 512 || source.height != 512 {
        return Err("Invalid light bulb mask metadata".into());
    }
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
    display_parameters(&editor.world).map_err(|e| format!("Welcome instances: {e}"))?;
    camera_proxies(&editor.world).map_err(|e| format!("Editor visualization: {e}"))?;
    let scripts = blueprint::run(
        &folder.join("Content"),
        editor
            .world
            .partition
            .as_ref()
            .ok_or("No welcome partition")?,
    )
    .map_err(|e| format!("Welcome Blueprint: {e}"))?;
    let assets = editor.assets();
    if let Some(level) = editor
        .world
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
    {
        let components: Vec<_> = level.attached.values().flatten().collect();
        if let Some(partition) = &editor.world.partition {
            let bulb = partition
                .local_lights
                .iter()
                .find(|l| l.component_name.as_deref() == Some("Light"))
                .ok_or("Missing Blueprint bulb")?;
            if bulb.intensity != 0.
                || bulb.attenuation_radius != 350.
                || (bulb.relative.translation[2] - 42.).abs() > 0.001
            {
                return Err(format!("Lost bulb archetype {bulb:?}"));
            }
            for light in &partition.local_lights {
                eprintln!(
                    "Welcome light {:?} intensity={} local={:?} energy={:?}",
                    light.component_name,
                    light.intensity,
                    light.relative.translation,
                    light.radiance()
                );
            }
        }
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
    let mut label_count = 0;
    let mut label_errors = std::collections::BTreeMap::new();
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
            Ok(Some(world)) => {
                actors += world.actors.len();
                if let Some(level) = world
                    .partition
                    .as_ref()
                    .and_then(|p| p.persistent_level.as_ref())
                {
                    label_count += level.text.values().map(Vec::len).sum::<usize>();
                    for error in &level.component_errors {
                        if let Some((_, reason)) = error.split_once(": Text ") {
                            *label_errors.entry(reason.to_owned()).or_insert(0usize) += 1;
                        }
                    }
                }
            }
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
    eprintln!(
        "Text secondary maps components={label_count} errors={:?}",
        label_errors.iter().take(4).collect::<Vec<_>>()
    );
    if !label_errors.is_empty() {
        return Err(format!(
            "Unsupported map labels: {:?}",
            label_errors.first_key_value()
        ));
    }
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
    camera::run(project, &game).map_err(|e| format!("Welcome Player start: {e}"))?;
    player::run(project, &mut game, &scripts).map_err(|e| format!("Welcome Player: {e}"))?;
    if game
        .partition
        .as_ref()
        .and_then(|p| p.persistent_level.as_ref())
        .is_some_and(|l| !l.camera_proxies.is_empty())
    {
        return Err("Runtime constructed editor camera meshes".into());
    }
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
    let mut text_sections = 0;
    let mut glyphs = 0;
    let mut masked = 0;
    let mut additive = 0;
    use ue_engine::material_compiler::EBlendMode;
    for mesh in scene.components.iter().flatten() {
        for section in mesh.sections() {
            let path = section.material.as_deref().unwrap_or("<missing>");
            if let Some(Ok(resource)) = &section.surface
                && let Some(program) = &resource.program
            {
                match program.blend {
                    EBlendMode::Masked { .. } if program.opacity_output.is_some() => {
                        if path == "/Engine/EngineMaterials/DefaultTextMaterialOpaque"
                            && !program.textures.is_empty()
                        {
                            if text_sections == 0 {
                                validate_atlas(program)?;
                            }
                            text_sections += 1;
                            glyphs += section.triangles().len() / 2;
                        }
                        masked += section.triangles().len()
                    }
                    EBlendMode::Additive
                        if program.opacity_output.is_some()
                            && program.emissive_output.is_some() =>
                    {
                        additive += section.triangles().len()
                    }
                    _ => {}
                }
            }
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
    eprintln!("Welcome blend modes masked={masked} additive={additive}");
    let labels: Vec<_> = level.text.values().flatten().collect();
    eprintln!(
        "Text labels={} sections={text_sections} glyphs={glyphs}",
        labels.len()
    );
    if !labels.iter().any(|l| l.text() == Some("'viewmode unlit'"))
        || text_sections != labels.len()
        || glyphs == 0
    {
        return Err("Missing formatted text or masked font pages in welcome scene".into());
    }
    if masked == 0 || additive == 0 || emissive == 0 || ready != scene.triangles() {
        return Err("Incomplete welcome material bindings or optical outputs".into());
    }
    render(
        &mut game,
        settings.clone(),
        pose,
        &scripts,
        &folder.join("Content"),
    )
    .map_err(|e| format!("Draw welcome: {e}"))?;
    drop(game);
    let config = ue_core::config::FConfigFile::read(&folder.join("Config/DefaultEngine.ini"))
        .map_err(|e| format!("Map config: {e}"))?;
    for path in [
        landscape::MAP,
        enhanced::MAP,
        procedural::MAP,
        mouse::MAP,
        advanced::MAP,
        overview::MAP,
        splines::MAP,
        "/Game/Maps/Material/Material_Instances",
        communication::MAP,
        paper2d::MAP,
        audio_ui::AUDIO_MAP,
        audio_ui::SLATE_POST_MAP,
        audio_ui::UMG_MAP,
        audio_ui::COMMON_UI_MAP,
        world_streaming::RENDER_TO_TARGET_MAP,
        world_streaming::LEVEL_STREAMING_MAP,
        world_streaming::DATA_LAYERS_MAP,
        world_streaming::WP_STREAMING_MAP,
    ] {
        let mut level = ue_launch::load_map(folder, editor.assets(), path, Some(&config))
            .map_err(|e| format!("Load {path}: {e}"))?;
        if path == landscape::MAP {
            landscape::run(&level).map_err(|e| format!("Terrain: {e}"))?
        }
        if path == enhanced::MAP {
            enhanced::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Enhanced input: {e}"))?
        }
        if path == procedural::MAP {
            procedural::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Procedural scene: {e}"))?
        }
        if path == mouse::MAP {
            mouse::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Mouse scripts: {e}"))?
        }
        if path == advanced::MAP {
            advanced::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Advanced scripts: {e}"))?
        }
        if path == splines::MAP {
            splines::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Spline example: {e}"))?
        }
        if path == overview::MAP {
            overview::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Overview scripts: {e}"))?;
        }
        if path == paper2d::MAP {
            paper2d::run(&folder.join("Content"), &level)
                .map_err(|e| format!("Paper2D showcase: {e}"))?;
        }
        if matches!(
            path,
            audio_ui::AUDIO_MAP
                | audio_ui::SLATE_POST_MAP
                | audio_ui::UMG_MAP
                | audio_ui::COMMON_UI_MAP
        ) {
            audio_ui::run(&folder.join("Content"), &level, path)
                .map_err(|e| format!("Audio/UI showcase: {e}"))?;
        }
        let content_dir = folder.join("Content");
        if path == world_streaming::RENDER_TO_TARGET_MAP {
            world_streaming::run_render_to_target(&content_dir, &mut level)
                .map_err(|e| format!("RenderToTarget showcase: {e}"))?;
        } else if path == world_streaming::LEVEL_STREAMING_MAP {
            world_streaming::run_level_streaming(
                &content_dir,
                editor.assets(),
                Some(&config),
                &mut level,
            )
            .map_err(|e| format!("Level_Streaming showcase: {e}"))?;
        } else if path == world_streaming::DATA_LAYERS_MAP {
            world_streaming::run_data_layers(&content_dir, editor.assets(), &mut level)
                .map_err(|e| format!("Level_DataLayers showcase: {e}"))?;
        } else if path == world_streaming::WP_STREAMING_MAP {
            world_streaming::run_world_partition(&content_dir, editor.assets(), &mut level)
                .map_err(|e| format!("Level_WorldPartitionStreaming showcase: {e}"))?;
        }
        check_bindings(&level, path).map_err(|e| format!("Map bindings: {e}"))?;
        if path == communication::MAP {
            communication::run(&folder.join("Content"), &mut level)
                .map_err(|e| format!("Communication examples: {e}"))?;
            deformation(&mut level).map_err(|e| format!("Material replacement on {path}: {e}"))?;
        }
        let asset = editor
            .assets()
            .iter()
            .find(|a| a.package_name == path && a.class == "World")
            .ok_or("Missing map asset")?;
        let bytes =
            std::fs::read(&asset.path).map_err(|e| format!("Read camera for {path}: {e}"))?;
        level.editor_views = ue_engine::FLevelViewportInfo::read(&bytes)
            .map_err(|e| format!("Map cameras {path}: {e}"))?;
        render_map(&level, path, settings.clone())
            .map_err(|e| format!("Map rendering {path}: {e}"))?;
    }
    if !failures.is_empty() {
        return Err(format!(
            "{} maps failed, first: {}",
            failures.len(),
            failures[0]
        ));
    }
    Ok(())
}

/// Exercise a real material swap and verify that render data remains separate from collision.
fn deformation(world: &mut UWorld) -> Result<(), String> {
    let scene = world
        .geometry
        .as_mut()
        .ok_or("Missing constructed geometry")?;
    let mesh = scene
        .components
        .iter_mut()
        .flatten()
        .find(|m| m.is_displaced())
        .ok_or("Missing displaced surface")?;
    let index = mesh
        .sections()
        .iter()
        .find_map(|s| {
            let program = s.surface.as_ref()?.as_ref().ok()?.program.as_ref()?;
            program.vertex_shader.as_ref()?;
            s.material_index
        })
        .ok_or("No displaced slot")?;
    let initial = mesh.binding(index).ok_or("Missing original slot")?;
    let revision = mesh.position_revision();
    let source = mesh.faces().to_vec();
    let rendered = mesh.render_faces().to_vec();
    let changed = source.iter().zip(&rendered).filter(|(a, b)| a != b).count();
    eprintln!("Map geometry offset triangles={changed}/{}", source.len());
    let mut clear = initial.clone();
    clear.surface = None;
    clear.material = None;
    clear.interface = None;
    mesh.set_material(index, &clear)
        .map_err(|e| format!("Detach displacement: {e}"))?;
    if mesh.render_faces() != source || mesh.position_revision() == revision {
        return Err("Stale displaced positions after detaching material".into());
    }
    mesh.set_material(index, &initial)
        .map_err(|e| format!("Restore displacement: {e}"))?;
    if mesh.render_faces() != rendered || mesh.faces() != source || !mesh.is_displaced() {
        return Err("Vertex deformation changed source geometry or failed to restore".into());
    }
    Ok(())
}

/// Require all loaded mesh sections to resolve their original materials.
fn check_bindings(level: &ue_engine::UWorld, path: &str) -> Result<(), String> {
    let scene = level.geometry.as_ref().ok_or("Missing map geometry")?;
    let mut missing = std::collections::BTreeMap::new();
    let mut ready = 0;
    for mesh in scene.components.iter().flatten() {
        for section in mesh.sections() {
            match &section.surface {
                Some(Ok(_)) => ready += section.triangles().len(),
                Some(Err(e)) => {
                    *missing.entry(e.as_str()).or_insert(0usize) += section.triangles().len()
                }
                None => *missing.entry("no surface").or_insert(0usize) += section.triangles().len(),
            }
        }
    }
    eprintln!(
        "Map coverage {path} actors={} ready={ready}/{} unresolved={}",
        level.actors.len(),
        scene.triangles(),
        scene.unresolved.len()
    );
    for issue in scene.unresolved.iter().take(3) {
        eprintln!("Map geometry {issue}");
    }
    let mut errors: Vec<_> = missing.into_iter().collect();
    errors.sort_by_key(|row| std::cmp::Reverse(row.1));
    for (error, count) in errors.iter().take(12) {
        eprintln!("Map material {count} {error}");
    }
    if (ready == 0 && !level.is_brush_or_lighting_sublevel())
        || !scene.unresolved.is_empty()
        || ready != scene.triangles()
    {
        return Err(format!(
            "Incomplete scene bindings on {path}: {ready}/{}",
            scene.triangles()
        ));
    }
    Ok(())
}

/// Exercise full scene addressing with the map's own saved editor perspective.
fn render_map(
    world: &UWorld,
    path: &str,
    settings: ue_engine::FPostProcessSettings,
) -> Result<(), String> {
    let pose = match world.perspective_view() {
        Some(pose) => pose,
        None if world.is_brush_or_lighting_sublevel() => return Ok(()),
        None => return Err("Missing saved perspective".into()),
    };
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), 0., 0.3, 1.);
    view.perspective(pose, 1.);
    view.editor = path == WELCOME;
    view.show_cameras = view.editor;
    view.grid = false;
    view.post_process = world.post_process_settings(view.origin, settings.clone());
    let shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Scene shaders: {e}"))?;
    let extent = (320, 180);
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(extent, &shaders)
        .map_err(|e| format!("Map device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(backend));
    renderer.backend.set_gpu_timing(true);
    renderer
        .set_game_time(Some(0.))
        .map_err(|e| format!("Pause material animation: {e}"))?;
    let mut stats = renderer::FRenderTimings::default();
    let slate = vec![0; 320 * 180 * 4];
    let pixels = renderer
        .render_timed(
            std::slice::from_ref(&view),
            world,
            extent,
            &slate,
            true,
            &mut stats,
        )
        .map_err(|e| format!("Render map view: {e}"))?
        .ok_or("Missing map readback")?;
    if pixels.len() != 320 * 180 * 4
        || (!world.is_brush_or_lighting_sublevel()
            && pixels
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[..3] == pixels[..3]))
    {
        return Err("Empty map image".into());
    }
    if path == WELCOME {
        let proxy = view
            .camera_proxies(world)
            .find(|p| {
                world
                    .partition
                    .as_ref()
                    .is_some_and(|part| part.actors[p.owner].class == "BP_StartupLocation_C")
            })
            .ok_or("No camera draw")?;
        let point = view
            .project(proxy.mesh.render_bounds().0)
            .ok_or("No camera projection")?;
        if !view.rect.contains(point) {
            return Err(format!("Camera center is outside the viewport: {point:?}"));
        }
        let offset = (point.y as usize * extent.0 as usize + point.x as usize) * 4;
        let texel = pixels
            .get(offset..offset + 3)
            .ok_or("Camera sample outside view")?;
        eprintln!("Camera proxy readback {texel:?}");
        if texel.iter().min() == texel.iter().max() {
            return Err("Camera mesh was not shaded".into());
        }
    }
    let cold = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing initial frame profile")?;
    eprintln!(
        "Map coverage {path} bytes={} textures={} evicted={} cold={} geometry={} vertices={} submit={:?}",
        stats.scene_bytes,
        stats.resident_textures,
        stats.evicted_mips,
        cold.scene_upload_bytes,
        cold.geometry_upload_bytes,
        stats.gbuffer_vertices,
        stats.submission
    );
    let mut moved = pose;
    moved.cam_rotation[1] += 12.;
    view.perspective(moved, 1.);
    let second = renderer
        .render_timed(
            std::slice::from_ref(&view),
            world,
            extent,
            &slate,
            true,
            &mut stats,
        )
        .map_err(|e| format!("Move map camera: {e}"))?
        .ok_or("Missing second map readback")?;
    let gpu = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing moved camera profile")?;
    eprintln!(
        "Map coverage {path} deferred={} raster={} visible={} draws={} moved={} geometry={} scene={:?} submit={:?} base={:?} gather={:?} primary={:?} reflections={:?}",
        stats.deferred,
        stats.gbuffer_triangles,
        stats.raster_triangles,
        stats.raster_draws,
        gpu.scene_upload_bytes,
        gpu.geometry_upload_bytes,
        stats.scene,
        stats.submission,
        gpu.base_pass,
        gpu.gather,
        gpu.primary,
        gpu.reflections
    );
    report_probes(path, &gpu).map_err(|e| format!("Map probes: {e}"))?;
    if world.is_brush_or_lighting_sublevel() && stats.gbuffer_triangles == 0 {
        return Ok(());
    }
    if !stats.deferred
        || stats.gbuffer_triangles == 0
        || cold.geometry_upload_bytes == 0
        || gpu.geometry_upload_bytes != 0
        || stats.gbuffer_vertices >= 3 * (stats.gbuffer_triangles + stats.translucent_triangles)
        || stats.raster_triangles == 0
        || pixels == second
        || gpu.scene_upload_bytes == 0
        || gpu.scene_upload_bytes >= cold.scene_upload_bytes
    {
        return Err(format!(
            "Camera update failed to retain resident geometry on {path}"
        ));
    }
    let animated = view
        .primitives(world)
        .filter_map(|entry| entry.mesh)
        .flat_map(|shape| shape.batches(false))
        .any(|batch| batch.vertex_time_key([0., 0.]) != batch.vertex_time_key([0.25, 0.]));
    if animated {
        renderer
            .set_game_time(Some(0.25))
            .map_err(|e| format!("Advance vertex clock: {e}"))?;
        renderer
            .render_timed(&[view], world, extent, &slate, true, &mut stats)
            .map_err(|e| format!("Render animated geometry: {e}"))?
            .ok_or("Missing animated readback")?;
        let next = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing animated vertex profile")?;
        eprintln!(
            "Map animation {path} triangles={} geometry={}",
            stats.dynamic_triangles, next.geometry_upload_bytes
        );
        if stats.dynamic_triangles == 0
            || next.geometry_upload_bytes == 0
            || next.geometry_upload_bytes >= cold.geometry_upload_bytes
        {
            return Err(format!(
                "Animation did not isolate the changing vertex stream on {path}"
            ));
        }
    }
    if path == "/Game/Maps/Level/Level_PostProcessing" {
        post_processing_stands(world, &mut renderer, pose, &settings, &slate)?;
    } else if path == "/Game/Maps/Level/Level_Volumes" {
        volumes_stands(world)?;
    }
    Ok(())
}

/// Measure mean sRGB8 channel delta between two equal-sized RGBA captures.
fn mean_delta(a: &[u8], b: &[u8]) -> f64 {
    let diff: u64 = a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .map(|(x, y)| {
            x[..3]
                .iter()
                .zip(&y[..3])
                .map(|(&u, &v)| u.abs_diff(v) as u64)
                .sum::<u64>()
        })
        .sum();
    diff as f64 / (a.len() as f64 * 0.75)
}

/// Render baseline-off vs active-on post-process stand frames and assert a visible GPU delta.
fn measure_stand_delta(
    label: &str,
    world: &UWorld,
    renderer: &mut renderer::FSceneRenderer,
    view: &mut FSceneView,
    off_pp: ue_engine::FPostProcessSettings,
    on_pp: ue_engine::FPostProcessSettings,
    slate: &[u8],
) -> Result<(), String> {
    let mut stats = renderer::FRenderTimings::default();
    view.post_process = off_pp;
    let a = renderer
        .render_timed(
            std::slice::from_ref(view),
            world,
            (320, 180),
            slate,
            true,
            &mut stats,
        )?
        .ok_or("Missing baseline stand frame")?;
    view.post_process = on_pp;
    let b = renderer
        .render_timed(
            std::slice::from_ref(view),
            world,
            (320, 180),
            slate,
            true,
            &mut stats,
        )?
        .ok_or("Missing active stand frame")?;
    let mae = mean_delta(&a, &b);
    eprintln!(
        "PP stand {label} origin={:?} mae_srgb8={mae:.3}",
        view.origin
    );
    if mae < 0.05 {
        return Err(format!(
            "Stand {label} produced near-zero GPU change ({mae:.4})"
        ));
    }
    Ok(())
}

/// Measure camera-motion frame delta between motion-blur disabled and enabled across identical hops.
fn measure_motion_blur_delta(
    world: &UWorld,
    renderer: &mut renderer::FSceneRenderer,
    cam: ue_engine::FLevelViewportInfo,
    active_pp: ue_engine::FPostProcessSettings,
    slate: &[u8],
) -> Result<(), String> {
    let mut moved = cam;
    moved.cam_rotation[1] += 8.0;
    moved.cam_position[0] += 80.0;
    let mut v0 = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), 0., 0.3, 1.);
    v0.perspective(cam, 1.);
    v0.grid = false;
    v0.editor = false;
    v0.realtime_update = true;
    let mut v1 = v0.clone();
    v1.perspective(moved, 1.);
    let mut off_pp = active_pp.clone();
    off_pp.motion_blur_amount = 0.0;
    let mut stats = renderer::FRenderTimings::default();
    v0.post_process = off_pp.clone();
    v1.post_process = off_pp;
    let _ = renderer.render_timed(&[v0.clone()], world, (320, 180), slate, true, &mut stats)?;
    let a = renderer
        .render_timed(&[v1.clone()], world, (320, 180), slate, true, &mut stats)?
        .ok_or("Missing motion blur baseline frame")?;
    v0.post_process = active_pp.clone();
    v1.post_process = active_pp;
    let _ = renderer.render_timed(&[v0], world, (320, 180), slate, true, &mut stats)?;
    let b = renderer
        .render_timed(&[v1], world, (320, 180), slate, true, &mut stats)?
        .ok_or("Missing active motion blur frame")?;
    let mae = mean_delta(&a, &b);
    eprintln!(
        "PP stand motion_blur origin={:?} mae_srgb8={mae:.3}",
        cam.cam_position
    );
    if mae < 0.05 {
        return Err(format!(
            "Stand motion_blur produced near-zero GPU change ({mae:.4})"
        ));
    }
    Ok(())
}

/// Build a centered stand view inside the volume bounds for post-process feature validation.
fn stand_view(
    vol: &ue_engine::post_process_volume::APostProcessVolume,
    pose: ue_engine::FLevelViewportInfo,
) -> Result<(ue_engine::FLevelViewportInfo, FSceneView), String> {
    let mut cam = pose;
    cam.cam_position = vol
        .bounds
        .as_ref()
        .ok_or("Missing bounds")?
        .center
        .map(|c| c as f32);
    let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), 0., 0.3, 1.);
    view.perspective(cam, 1.);
    view.grid = false;
    view.editor = false;
    Ok((cam, view))
}

/// Verify white balance, 2D LUT grading, CA, dirt mask, cubemap, lens flares, motion blur, and blendables.
/// Locate a bounded post-processing showcase volume matching stand index `find`.
fn find_stand_volume<'a>(
    volumes: &'a [ue_engine::post_process_volume::APostProcessVolume],
    label: &str,
    find: u8,
) -> Result<&'a ue_engine::post_process_volume::APostProcessVolume, String> {
    use ue_engine::post_process_volume::{EPostProcessCubeOverride, EPostProcessTextureOverride};
    volumes
        .iter()
        .find(|v| match find {
            0 => {
                v.bounds.is_some()
                    && v.overrides.white_temp.is_some()
                    && v.overrides.scene_color_tint.is_some()
            }
            1 => {
                v.bounds.is_some()
                    && matches!(
                        v.overrides.color_grading_lut,
                        Some(EPostProcessTextureOverride::Loaded(_))
                    )
            }
            2 => v.bounds.is_some() && v.overrides.scene_fringe_intensity.is_some_and(|s| s > 1.),
            3 => {
                v.bounds.is_some()
                    && v.overrides
                        .bloom_dirt_mask_intensity
                        .is_some_and(|s| s > 10.)
                    && matches!(
                        v.overrides.bloom_dirt_mask,
                        Some(EPostProcessTextureOverride::Loaded(_))
                    )
            }
            4 => {
                v.bounds.is_some()
                    && v.overrides
                        .ambient_cubemap_intensity
                        .is_some_and(|i| i > 0.)
                    && matches!(
                        v.overrides.ambient_cubemap,
                        Some(EPostProcessCubeOverride::Loaded(_))
                    )
            }
            _ => v.bounds.is_some() && v.overrides.lens_flare_intensity.is_some_and(|i| i > 0.),
        })
        .ok_or_else(|| format!("Missing {label} stand volume"))
}

/// Disable the showcase property associated with stand index `find` for A/B diffing.
fn disable_stand_override(pp: &mut ue_engine::FPostProcessSettings, find: u8) {
    match find {
        0 => {
            pp.white_temp = 6500.;
            pp.scene_color_tint = [1.; 3];
        }
        1 => pp.color_grading_lut = None,
        2 => pp.scene_fringe_intensity = 0.,
        3 => pp.bloom_dirt_mask = None,
        4 => pp.contributing_cubemaps.clear(),
        _ => pp.lens_flare_intensity = 0.,
    }
}

/// Verify pixel impact across all weighted blendable post-process material stands.
fn check_blendable_stands(
    world: &UWorld,
    volumes: &[ue_engine::post_process_volume::APostProcessVolume],
    renderer: &mut renderer::FSceneRenderer,
    pose: ue_engine::FLevelViewportInfo,
    base_settings: &ue_engine::FPostProcessSettings,
    slate: &[u8],
) -> Result<(), String> {
    let blendables: Vec<_> = volumes
        .iter()
        .filter(|v| {
            v.bounds.is_some()
                && v.overrides
                    .weighted_blendables
                    .iter()
                    .any(|b| b.program.is_some() && b.weight > 0.)
        })
        .collect();
    if blendables.is_empty() {
        return Err("Missing weighted blendable stand volumes".into());
    }
    for (idx, vol) in blendables.into_iter().enumerate() {
        let (_, mut view) = stand_view(vol, pose)?;
        let active_pp = world.post_process_settings(view.origin, base_settings.clone());
        let mut off_pp = active_pp.clone();
        off_pp.weighted_blendables.clear();
        measure_stand_delta(
            &format!("blendable_{idx}"),
            world,
            renderer,
            &mut view,
            off_pp,
            active_pp,
            slate,
        )?;
    }
    Ok(())
}

/// Render and assert non-zero GPU pixel deltas on every Level_PostProcessing showcase stand.
fn post_processing_stands(
    world: &UWorld,
    renderer: &mut renderer::FSceneRenderer,
    pose: ue_engine::FLevelViewportInfo,
    base_settings: &ue_engine::FPostProcessSettings,
    slate: &[u8],
) -> Result<(), String> {
    let volumes = &world
        .partition
        .as_ref()
        .ok_or("Missing partition")?
        .post_process_volumes;
    for (label, find) in [
        ("white_balance", 0u8),
        ("lut_night", 1),
        ("chromatic_aberration", 2),
        ("bloom_dirt_mask", 3),
        ("ambient_cubemap", 4),
        ("lens_flares", 5),
    ] {
        let vol = find_stand_volume(volumes, label, find)?;
        let (_, mut view) = stand_view(vol, pose)?;
        let active_pp = world.post_process_settings(view.origin, base_settings.clone());
        if find == 2 && active_pp.color_grading_lut.is_some() {
            return Err("PostProcessVolume3 leaked LUT from neighboring stand".into());
        }
        let mut off_pp = active_pp.clone();
        disable_stand_override(&mut off_pp, find);
        measure_stand_delta(label, world, renderer, &mut view, off_pp, active_pp, slate)?;
    }
    let mb_vol = volumes
        .iter()
        .find(|v| v.bounds.is_some() && v.overrides.motion_blur_amount.is_some_and(|a| a > 0.))
        .ok_or("Missing motion_blur stand volume")?;
    let (mb_cam, mb_view) = stand_view(mb_vol, pose)?;
    let mb_pp = world.post_process_settings(mb_view.origin, base_settings.clone());
    measure_motion_blur_delta(world, renderer, mb_cam, mb_pp, slate)?;
    check_blendable_stands(world, volumes, renderer, pose, base_settings, slate)
}

/// Verify parsed level volumes across all classes in Level_Volumes.
fn volumes_stands(world: &UWorld) -> Result<(), String> {
    use ue_engine::volume::ELevelVolumeKind;
    let partition = world
        .partition
        .as_ref()
        .ok_or("Missing volumes partition")?;
    let mut counts = std::collections::BTreeMap::new();
    for vol in &partition.volumes {
        *counts.entry(format!("{:?}", vol.kind)).or_insert(0usize) += 1;
    }
    eprintln!("Level_Volumes classes={counts:?}");
    let cull = partition
        .volumes
        .iter()
        .find(|v| v.kind == ELevelVolumeKind::CullDistance)
        .ok_or("Missing CullDistanceVolume in Level_Volumes")?;
    let center = cull
        .bounds
        .as_ref()
        .ok_or("Missing CullDistanceVolume bounds")?
        .center
        .map(|c| c as f32);
    if cull.cull_distance_for(center, 50., 0.).is_none() {
        return Err("CullDistanceVolume returned None inside bounds".into());
    }
    Ok(())
}

/// Check the actual hardware mip data for both sides of the distance field contour.
fn validate_atlas(program: &ue_engine::material_compiler::FMaterialProgram) -> Result<(), String> {
    let bindings = program
        .texture_bindings()
        .map_err(|e| format!("Font samplers: {e}"))?;
    let [offset] = bindings.as_slice() else {
        return Err(format!("Unexpected font bindings {bindings:?}"));
    };
    let image = program
        .texture_resource(*offset)
        .map_err(|e| format!("Font texture: {e}"))?;
    let data = image.mips.first().ok_or("No font mip")?;
    let mut range = [255u8, 0u8];
    for &[r, g, b, _] in data.as_chunks::<4>().0 {
        if r != g || g != b {
            return Err("Expected grayscale distance data".into());
        }
        range = [range[0].min(r), range[1].max(r)];
    }
    eprintln!("Text atlas {:?} contour={range:?}", image.extent);
    if image.srgb || range[0] >= 128 || range[1] <= 128 {
        return Err("Invalid distance field font texture".into());
    }
    Ok(())
}

/// Check raw probe counters without introducing extra camera draws.
fn report_probes(name: &str, gpu: &rhi::FGPUTimings) -> Result<(), String> {
    eprintln!(
        "Map probes {name} visible={} adaptive={} reused={} history={} age={} gather={:?}",
        gpu.visible_probes,
        gpu.adaptive_probes,
        gpu.reused_probes,
        gpu.probe_history,
        gpu.oldest_probe,
        gpu.gather
    );
    eprintln!(
        "Map shadows {name} faces={} cached={} depth={:?}",
        gpu.shadow_faces, gpu.cached_shadow_faces, gpu.shadow_depth
    );
    if gpu.oldest_probe > 3
        || gpu.adaptive_probes > gpu.visible_probes
        || gpu.reused_probes > gpu.visible_probes
        || (!gpu.probe_history && gpu.reused_probes > 0)
    {
        return Err(format!("Invalid probe counters {gpu:?}"));
    }
    Ok(())
}

/// Read back distinct camera views without writing images or modifying project files.
fn render(
    world: &mut UWorld,
    settings: ue_engine::FPostProcessSettings,
    pose: ue_engine::FLevelViewportInfo,
    scripts: &ue_engine::blueprint_generated_class::FLevelScriptBindings,
    content: &Path,
) -> Result<(), String> {
    let shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Welcome shaders: {e}"))?;
    let extent = (320, 180);
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(extent, &shaders)
        .map_err(|e| format!("Welcome device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(backend));
    renderer.backend.set_gpu_timing(true);
    let mut previous = None;
    let slate = vec![0; 320 * 180 * 4];
    for yaw in [0., 30., -30.] {
        let mut view = FSceneView::orbit(ue_core::FIntRect::new(0, 0, 320, 180), yaw, 0.3, 1.);
        let mut camera = pose;
        camera.cam_rotation[1] += yaw;
        view.perspective(camera, 1.);
        view.grid = false;
        view.editor = false;
        view.post_process = world.post_process_settings(view.origin, settings.clone());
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
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing welcome GPU counters")?;
        if view.post_process.reflection_method == ue_engine::EReflectionMethod::Lumen
            && view.post_process.lumen_max_roughness_to_trace_reflections > 0.
            && gpu.reflections.is_zero()
        {
            return Err(format!("Welcome {yaw} omitted enabled reflection pass"));
        }
        if stats.shadow_faces < 4 || gpu.shadow_faces != stats.shadow_faces {
            return Err(format!("Missing Welcome cascades at {yaw}: {gpu:?}"));
        }
        report_probes("Welcome", &gpu).map_err(|e| format!("Welcome yaw {yaw}: {e}"))?;
        if (yaw == 0.) != (gpu.geometry_upload_bytes != 0) {
            return Err(format!("Unexpected geometry transfer at {yaw}: {gpu:?}"));
        }
        eprintln!(
            "Welcome yaw={yaw} deferred={} raster={} transparent={} visible={} geometry={} base={:?} reflections={:?} local={} interactions={} bytes={} textures={} shared={} evicted={} lights={}",
            stats.deferred,
            stats.gbuffer_triangles,
            stats.translucent_triangles,
            stats.raster_triangles,
            gpu.geometry_upload_bytes,
            gpu.base_pass,
            gpu.reflections,
            stats.local_lights,
            stats.local_light_pairs,
            stats.scene_bytes,
            stats.resident_textures,
            stats.shared_textures,
            stats.evicted_mips,
            world.partition.as_ref().map_or(0, |p| p.lights.len())
        );
        if !stats.deferred
            || stats.gbuffer_triangles == 0
            || stats.translucent_triangles == 0
            || stats.gbuffer_triangles + stats.translucent_triangles
                != world
                    .geometry
                    .as_ref()
                    .ok_or("Missing welcome mesh scene")?
                    .triangles()
        {
            return Err(format!(
                "Welcome yaw {yaw} missing hardware base pass for {:?}: {:?}",
                view.mode, stats.base_pass_fallback
            ));
        }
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
    blueprint::render(scripts, world, &mut renderer, pose, settings.clone())
        .map_err(|e| format!("Welcome hardware interaction: {e}"))?;
    timeline::run(content, world, &mut renderer, settings)
        .map_err(|e| format!("Welcome Timeline: {e}"))?;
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
            "Welcome opaque {name} triangles={}",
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
