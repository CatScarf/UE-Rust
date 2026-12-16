#[path = "landscape.rs"]
mod landscape;
#[path = "procedural_mesh.rs"]
mod procedural_mesh;
use asset_registry::{FAssetData, FAssetDataTagMap, FAssetRegistry};
use level_editor::{Action, SLevelEditor};
use ue_engine::partition::{FWorldPartitionActorDesc, UWorldPartition};

/// Validate capsule rings and caps after a non-uniform scale and a quarter turn.
fn capsule_shape() -> Result<(), String> {
    use ue_core::transform::{FQuat, FTransform};
    let shape = ue_engine::capsule::UCapsuleComponent::player_start(0, &[])
        .map_err(|e| format!("PlayerStart defaults: {e}"))?;
    let pose = FTransform {
        translation: [20., 0., 0.],
        rotation: FQuat::from_rotator([90., 0., 0.]),
        scale: [2., -1., 4.],
    };
    let mut lines = Vec::new();
    shape.wire(pose, |a, b| lines.push((a, b)));
    assert_eq!(lines.len(), 68);
    let mut extents = [0_f32; 3];
    for point in lines.iter().flat_map(|&(a, b)| [a, b]) {
        for i in 0..3 {
            extents[i] = extents[i].max((point[i] - pose.translation[i] as f32).abs());
        }
    }
    assert_eq!(extents, [92., 40., 40.]);
    let light = ue_engine::local_light::ULocalLightComponent::from_fields(0, true, &[])
        .map_err(|e| format!("Spotlight defaults: {e}"))?;
    let mut edges = 0;
    light.wire(pose, |_, b, _| {
        let distance = ((b[0] - 20.).powi(2) + b[1].powi(2) + b[2].powi(2)).sqrt();
        assert!((distance - 1000.).abs() < 0.001);
        edges += 1;
    });
    assert_eq!(edges, 84);
    let mut light = light;
    light.units = ue_engine::local_light::ELightUnits::Lumens;
    light.intensity = 4. * std::f32::consts::PI;
    assert!(light.compute_light_brightness() > 10000.);
    light.cone_angles = None;
    assert!((light.compute_light_brightness() - 10000.).abs() < 0.01);
    Ok(())
}

/// Focus a non-rendering descriptor by editor bounds, then by its root transform.
fn focus_descriptor() -> Result<(), String> {
    let mut actor = FWorldPartitionActorDesc::decode(&descriptor(1, 0), "Marker")
        .map_err(|e| format!("Decode focus descriptor: {e}"))?;
    actor.class = "PlayerStart".into();
    let transforms = UWorldPartition::resolve(std::slice::from_ref(&actor))
        .map_err(|e| format!("Resolve focus transform: {e}"))?;
    let mut world = ue_engine::UWorld::default();
    world.partition = Some(UWorldPartition {
        actors: vec![actor],
        transforms,
        ..Default::default()
    });
    world
        .set_runtime_bounds(true)
        .map_err(|e| format!("Set runtime bounds: {e}"))?;
    world.actors[0].visible = false;
    world.actors[0].size = [0.; 3];
    assert!(world.frame(None).is_none());
    assert_eq!(
        world.frame(Some(0)),
        Some(([100., 200., 40.], [100., 40., 80.]))
    );
    world
        .partition
        .as_mut()
        .ok_or("Lost focus descriptor")?
        .actors[0]
        .editor = None;
    assert_eq!(world.frame(Some(0)), Some(([100., 200., 0.], [0.; 3])));
    sprite_transform(world).map_err(|e| format!("Sprite transform: {e}"))
}

/// Edit a sprite without mesh data and restore the light direction through undo and redo.
fn sprite_transform(mut world: ue_engine::UWorld) -> Result<(), String> {
    use ue_engine::directional_light::UDirectionalLightComponent;
    use ue_engine::mesh::{EMeshView, FStaticMeshScene};
    world.geometry = Some(FStaticMeshScene {
        mode: EMeshView::Source,
        components: vec![None],
        unresolved: Vec::new(),
    });
    let mut editor = SLevelEditor::new("Sprite".into());
    editor.world = world;
    editor.select_actor(None);
    for (w, h) in [(960, 540), (1920, 1080)] {
        let frame = editor.paint(w, h, ue_core::FIntPoint { x: 0, y: 0 });
        let panel = editor
            .panel_content(w, h, level_editor::Panel::Details)
            .ok_or("Missing Details panel")?;
        let clip = frame
            .draw
            .elements
            .iter()
            .find_map(|(clip, element)| {
                let slate_core::FSlateDrawElement::Font(_, _, font, _) = element else {
                    return None;
                };
                (*font == slate_core::font::FSlateFontInfo::HINT).then_some(clip)
            })
            .ok_or("Missing selection tip")?;
        assert_eq!(clip.min.y, panel.min.y + 4 + 24);
        assert!((clip.min.x + clip.max.x - panel.min.x - panel.max.x - 10).abs() <= 1);
        assert!(clip.max.x <= panel.max.x);
    }
    editor.select_actor(Some(0));
    let pointer = ue_core::FIntPoint { x: 0, y: 0 };
    let frame = editor.paint(1280, 720, pointer);
    let lock = frame
        .anchor(Action::LockDetails)
        .ok_or("Missing actor lock")?;
    assert!(frame.at(lock.min) == Some(Action::LockDetails));
    editor.execute(Action::LockDetails);
    editor.select_actor(None);
    let pinned = editor.paint(1280, 720, pointer);
    assert!(pinned.anchor(Action::Scrub(0, 0)).is_some());
    assert_eq!(pinned.anchor(Action::LockDetails), Some(lock));
    editor.begin_axis();
    editor.scrub(0, 0, 15);
    editor.end_axis();
    assert_eq!(editor.world.pivot(0), [115., 200., 0.]);
    assert!(editor.selected.is_none());
    editor.numeric.begin(144);
    assert!(!editor.numeric.drag(2, 1.5));
    assert!(editor.numeric.clicked());
    assert!(!editor.numeric.drag(-3, 1.5));
    assert!(!editor.numeric.clicked());
    assert!(editor.numeric.drag(1, 1.5));
    editor.edit_number(0, 0);
    for c in "-7.625".chars() {
        editor.character(c);
    }
    assert!(editor.search_key(13));
    assert_eq!(editor.world.pivot(0), [-7.625, 200., 0.]);
    editor.character('8');
    assert!(editor.search_key(27));
    assert_eq!(editor.world.pivot(0), [-7.625, 200., 0.]);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.pivot(0), [115., 200., 0.]);
    editor.edit_number(0, 0);
    for ch in "+=sqrt(25)*2".chars() {
        editor.character(ch);
    }
    editor.blur();
    assert_eq!(editor.world.pivot(0), [125., 200., 0.]);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.pivot(0), [115., 200., 0.]);
    for bad in ["NaN", "inf", "1e300", "not a value", "/=0"] {
        editor.edit_number(0, 0);
        for c in bad.chars() {
            editor.character(c);
        }
        editor.blur();
        assert_eq!(editor.world.pivot(0), [115., 200., 0.]);
    }
    editor.execute(Action::LockDetails);
    let empty = editor.paint(1280, 720, pointer);
    assert!(empty.anchor(Action::LockDetails).is_none());
    assert!(empty.anchor(Action::Scrub(0, 0)).is_none());
    editor.select_actor(Some(0));
    assert!(!editor.world.has_bounds(0));
    editor.execute(Action::Undo);
    assert_eq!(editor.world.pivot(0), [100., 200., 0.]);
    let partition = editor
        .world
        .partition
        .as_mut()
        .ok_or("Missing sprite partition")?;
    partition.actors[0].class = "DirectionalLight".into();
    let light = UDirectionalLightComponent::from_fields(&[], 0, partition.transforms[0].rotation)
        .map_err(|e| format!("Create sprite light: {e}"))?;
    let original_intensity = light.intensity;
    partition.lights.push(light);
    editor.begin_axis();
    editor.scrub(1, 2, 90);
    editor.end_axis();
    let direction = |editor: &SLevelEditor| {
        editor
            .world
            .partition
            .as_ref()
            .and_then(|p| p.lights.first())
            .map(|l| l.direction)
            .ok_or("Missing light direction")
    };
    let rotated = direction(&editor).map_err(|e| format!("Rotate light: {e}"))?;
    assert!((rotated[1] + 1.).abs() < 1e-5);
    editor.execute(Action::Undo);
    assert_eq!(direction(&editor), Ok([-1., 0., 0.]));
    editor.execute(Action::Redo);
    assert_eq!(direction(&editor), Ok(rotated));
    editor.scrub(3, 0, 3);
    editor.end_axis();
    let intensity =
        |editor: &SLevelEditor| Some(editor.world.partition.as_ref()?.lights.first()?.intensity);
    assert_eq!(intensity(&editor), Some(original_intensity + 3.));
    editor.execute(Action::Undo);
    assert_eq!(intensity(&editor), Some(original_intensity));
    assert_eq!(direction(&editor), Ok(rotated));
    let p = editor
        .world
        .partition
        .as_mut()
        .ok_or("Missing light partition")?;
    p.lights.clear();
    let sky = ue_engine::sky_light::USkyLightComponent::from_fields(&[], 0)
        .map_err(|e| format!("Create editable sky light: {e}"))?;
    let original_sky = sky.intensity;
    p.sky_lights.push(sky);
    editor.edit_number(3, 0);
    for ch in "2.5".chars() {
        editor.character(ch);
    }
    editor.blur();
    let sky_intensity = |editor: &SLevelEditor| {
        Some(
            editor
                .world
                .partition
                .as_ref()?
                .sky_lights
                .first()?
                .intensity,
        )
    };
    assert_eq!(sky_intensity(&editor), Some(2.5));
    editor.execute(Action::Undo);
    assert_eq!(sky_intensity(&editor), Some(original_sky));
    let p = editor
        .world
        .partition
        .as_mut()
        .ok_or("Missing sky partition")?;
    p.sky_lights.clear();
    p.local_lights.push(
        ue_engine::local_light::ULocalLightComponent::from_fields(0, true, &[])
            .map_err(|e| format!("Create editable spotlight: {e}"))?,
    );
    let angles = |editor: &SLevelEditor| {
        editor
            .world
            .partition
            .as_ref()
            .and_then(|p| p.local_lights.first()?.cone_angles)
    };
    editor.edit_number(3, 4);
    for ch in "60".chars() {
        editor.character(ch);
    }
    editor.blur();
    assert_eq!(angles(&editor), Some([60., 60.]));
    editor.scrub(3, 5, -10);
    editor.scrub(3, 5, -10);
    assert_eq!(angles(&editor), Some([40., 40.]));
    editor.end_axis();
    editor.execute(Action::Undo);
    assert_eq!(angles(&editor), Some([60., 60.]));
    editor.execute(Action::Undo);
    assert_eq!(angles(&editor), Some([0., 44.]));
    for focused in [true, true, false] {
        assert!(editor.cycle_console());
        assert_eq!(editor.editing(Action::Console), focused);
    }
    editor.execute(Action::DetailSearch);
    assert!(!editor.cycle_console());
    Ok(())
}

/// Verify positive-X orientation and perspective scaling against projected world coordinates.
fn check_arrow(source: &ue_engine::FSceneView) -> Result<(), String> {
    use ue_core::transform::{FQuat, FTransform};
    let mut view = source.clone();
    view.origin = [0.; 3];
    view.forward = [1., 0., 0.];
    view.right = [0., 1., 0.];
    view.up = [0., 0., 1.];
    view.focal = 500.;
    view.rect = ue_core::FIntRect::new(0, 0, 1000, 600);
    view.parallel = false;
    let mut blockers = ue_engine::UWorld::default();
    blockers.spawn_box("Occluder", [100., 0., 0.], [10., 20., 30.]);
    view.center = [500., 300.];
    let mut spans = Vec::new();
    view.visible_line(&blockers, [200., -500., 0.], [200., 500., 0.], |a, b| {
        spans.push((a, b))
    });
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].0.x, 0);
    assert!(spans[0].1.x < 450 && spans[1].0.x > 550);
    assert_eq!(spans[1].1.x, 999);
    let q = std::f64::consts::FRAC_1_SQRT_2;
    let mut arrow = ue_engine::arrow::UArrowComponent {
        transform: FTransform {
            translation: [200., 0., 0.],
            rotation: FQuat([0., 0., q, q]),
            scale: [1.; 3],
        },
        color: 0x96c8ff,
        size: 1.,
        length: 80.,
    };
    assert_eq!(arrow.view_scale(&view), 0.5);
    let mut faces = Vec::new();
    arrow.project(&view, |face| faces.push(face));
    let cone_faces = 32;
    let shaft_sides = 16;
    let cap_faces = 2 * (shaft_sides - 1);
    assert_eq!(faces.len(), cone_faces + cap_faces + 2 * shaft_sides);
    let tip = view
        .project([200., 40., 0.])
        .ok_or("Missing projected arrow tip")?;
    assert!(faces[..cone_faces].iter().all(|f| f[0] == tip));
    assert!(faces[cone_faces..].iter().all(|f| !f.contains(&tip)));
    arrow.transform.translation[0] = 800.;
    assert_eq!(arrow.view_scale(&view), 1.);
    arrow.transform.translation[0] = -200.;
    faces.clear();
    arrow.project(&view, |face| faces.push(face));
    assert!(faces.is_empty());
    view.parallel = true;
    assert_eq!(arrow.view_scale(&view), 1.);
    Ok(())
}

/// Encode fixture bytes independently from the engine decoder.
fn encode(bytes: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    for chunk in bytes.chunks(3) {
        let mut word = [0; 4];
        word[1..=chunk.len()].copy_from_slice(chunk);
        let value = u32::from_be_bytes(word);
        for i in 0..4 {
            result.push(if i <= chunk.len() {
                alphabet[((value >> (18 - i * 6)) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    result
}

/// Append an ASCII FString with its terminator.
fn string(bytes: &mut Vec<u8>, s: &str) {
    bytes.extend(((s.len() + 1) as i32).to_le_bytes());
    bytes.extend(s.as_bytes());
    bytes.push(0);
}

/// Construct a versioned actor record with a nonzero pivot offset and optional parent.
fn descriptor(id: u32, parent: u32) -> String {
    description(id, parent, 0)
}

/// Encode an actor with the persistent folder identifier after the transform flags.
fn description(id: u32, parent: u32, folder: u32) -> String {
    let mut data = Vec::new();
    for value in [
        4u32, 0x697dd581, 0xe64f41ab, 0xaa4a51ec, 0xbeb7b628, 88, 0xd89b5e42, 0x24bd4d46,
        0x8412aca8, 0xdf641779, 28, 0x5b4c06b7, 0x24634af8, 0x805bbf70, 0xcdf5d0dd, 11, 0x601d1886,
        0xac644f84, 0xaa16d3de, 0x0deac7d6, 177, 0,
    ] {
        data.extend(value.to_le_bytes());
    }
    for field in ["None", "None", "/Script/Engine", "StaticMeshActor"] {
        string(&mut data, field);
    }
    data.extend(id.to_le_bytes());
    data.extend([0; 12]);
    for v in [0f64, 0., 0., 1., 100., 200., 0., 1., 1., 1.] {
        data.extend(v.to_le_bytes());
    }
    for height in [60., 40.] {
        for v in [0f64, 0., height, 0., 0., 0., 1., 50., 20., 40.] {
            data.extend(v.to_le_bytes());
        }
        data.extend(1u32.to_le_bytes());
    }
    data.extend([0; 18]);
    string(&mut data, "None");
    data.extend(parent.to_le_bytes());
    data.extend([0; 12]);
    data.extend(folder.to_le_bytes());
    data.extend([0; 12]);
    encode(&data)
}

/// Build an in-memory package entry for the native registry path.
fn asset(path: &str, class: &str) -> FAssetData {
    FAssetData {
        path: path.into(),
        package_name: path.into(),
        class: class.into(),
        name: path.rsplit('/').next().unwrap_or_default().into(),
        records: vec![],
        thumbnail: None,
        names: 0,
        imports: 0,
        exports: 0,
    }
}

/// Layer native viewport settings and persist both rotation families without altering other keys.
fn grid_settings() -> Result<(), String> {
    use level_editor::ULevelEditorViewportSettings as Settings;
    use ue_core::config::FConfigFile;
    let parse = |body: &str| {
        FConfigFile::parse(
            format!("[/Script/UnrealEd.LevelEditorViewportSettings]\n{body}").as_bytes(),
        )
        .map_err(|e| format!("Parse grid layer: {e}"))
    };
    let base = parse(
        ".DecimalGridSizes=1\n.DecimalGridSizes=5\n.DecimalGridSizes=10\nRotGridEnabled=False",
    )
    .map_err(|e| format!("Base: {e}"))?;
    let project=parse("-DecimalGridSizes=5\n+DecimalGridSizes=10\n+DecimalGridSizes=20\nCurrentPosGridSize=99\n!CommonRotGridSizes=ClearArray\n.CommonRotGridSizes=25").map_err(|e|format!("Overrides: {e}"))?;
    let cameras=parse(r#"EditorViews=(("/Game/Maps/One.One",(LevelViewportsInfo=((),(CamUpdated=True),(),(CamPosition=(X=16.25,Y=-7,Z=42),CamRotation=(Yaw=90,Pitch=-15))))),("/Game/Maps/Two.Two",(LevelViewportsInfo=(()))))"#)
        .map_err(|e|format!("Camera settings: {e}"))?;
    let mut settings =
        Settings::from_layers(&[base, project, cameras]).map_err(|e| format!("Load grids: {e}"))?;
    let views = settings
        .editor_views("/Game/Maps/one", "One")
        .ok_or("Missing world views")?;
    let pose = views[3].ok_or("Perspective camera not restored")?;
    assert_eq!(pose.cam_position, [16.25, -7., 42.]);
    assert_eq!(pose.cam_rotation, [-15., 90., 0.]);
    assert!(settings.editor_views("/Game/Other/One", "One").is_none());
    assert_eq!(settings.sizes[0], [1., 10., 20.]);
    assert_eq!(settings.indices, [2, 0, 3]);
    assert!(!settings.enabled[1]);
    settings.select(3, 2);
    let mut user = parse(
        "MouseScrollCameraSpeed=7\nbCenterZoomAroundCursor=False\nMinimumOrthographicZoom=50\nbUsePowerOf2SnapSize=True\nGridEnabled=False\nScalingGridSizes=3\nScalingGridSizes=0.75",
    )
    .map_err(|e| format!("User: {e}"))?;
    settings
        .write_grid(1, &mut user)
        .map_err(|e| format!("Save rotation: {e}"))?;
    let mut loaded = Settings::from_layers(std::slice::from_ref(&user))
        .map_err(|e| format!("Restore grid: {e}"))?;
    assert_eq!(loaded.dolly_distance(), 512.);
    assert_eq!(loaded.minimum_orthographic_zoom, 50.);
    assert!(!loaded.center_zoom_around_cursor);
    assert_eq!(loaded.sizes[0][loaded.indices[0]], 4.);
    assert_eq!(loaded.sizes[2], [3., 0.75]);
    assert_eq!(loaded.enabled, [false, true, true]);
    assert_eq!(loaded.sizes[loaded.list(1)][loaded.indices[1]], 11.25);
    loaded.select(1, 7);
    loaded
        .write_grid(1, &mut user)
        .map_err(|e| format!("Save common angles: {e}"))?;
    let common = Settings::from_layers(&[user]).map_err(|e| format!("Reload angles: {e}"))?;
    assert_eq!(common.list(1), 1);
    assert_eq!(common.sizes[1][common.indices[1]], 120.);
    let bad = parse("ScalingGridSizes=NaN").map_err(|e| format!("Invalid layer: {e}"))?;
    assert!(Settings::from_layers(&[bad]).is_err());
    Ok(())
}

/// Check hierarchy composition, failed references and editor state restoration.
pub fn run() -> Result<(), String> {
    landscape::run().map_err(|e| format!("Heightfield: {e}"))?;
    procedural_mesh::run().map_err(|e| format!("Procedural mesh clipping: {e}"))?;
    map_defaults().map_err(|e| format!("Map defaults: {e}"))?;
    grid_settings().map_err(|e| format!("Snap grids: {e}"))?;
    sort_outliner().map_err(|e| format!("Outliner ordering: {e}"))?;
    folders().map_err(|e| format!("Folder tree failed: {e}"))?;
    capsule_shape().map_err(|e| format!("Navigation capsule: {e}"))?;
    focus_descriptor().map_err(|e| format!("Descriptor focus: {e}"))?;
    let read = |id, parent| FWorldPartitionActorDesc::decode(&descriptor(id, parent), "Box");
    let mut list = vec![read(2, 1).map_err(|e| format!("Child failed: {e}"))?];
    assert!(UWorldPartition::resolve(&list).is_err());
    list.push(read(1, 0).map_err(|e| format!("Parent failed: {e}"))?);
    let resolved = UWorldPartition::resolve(&list)
        .map_err(|e| format!("Attachment resolution failed: {e}"))?;
    assert_eq!(resolved[0].translation, [200., 400., 0.]);
    list[1].parent = list[0].guid;
    assert!(UWorldPartition::resolve(&list).is_err());
    assert!(FWorldPartitionActorDesc::decode("AAAA", "Object").is_err());
    let mut external = asset("/Game/__ExternalActors__/Demo/Q/Z/A", "StaticMeshActor");
    external.records.push(FAssetDataTagMap {
        object_path: "/Game/Demo.Demo:PersistentLevel.Box".into(),
        class_path: "/Script/Engine.StaticMeshActor".into(),
        tags: [("ActorMetaData".into(), descriptor(1, 0))].into(),
    });
    let mut editor = SLevelEditor::new("Test".into());
    editor.set_content(
        "Example".into(),
        FAssetRegistry {
            assets: vec![
                external,
                asset("/Game/Demo", "World"),
                asset("/Game/Local", "StaticMesh"),
                asset("/Game/Painted", "MaterialInstanceConstant"),
            ],
            errors: vec![],
        },
        None,
    );
    editor.execute(Action::Spawn(1));
    let saved = editor.selected;
    let contents = editor.paint(1920, 1080, Default::default());
    assert!(contents.anchor(Action::FolderTile(1)).is_none());
    assert!(contents.anchor(Action::Asset(0)).is_some());
    editor.execute(Action::Asset(0));
    assert_eq!(editor.world.actors.len(), 1);
    assert_eq!(editor.world.actors[0].location, [100., 200., 40.]);
    let cursor = ue_core::FIntPoint { x: 0, y: 0 };
    editor.execute(Action::ContentDrawer);
    editor.tick_drawer(std::time::Instant::now() + std::time::Duration::from_secs(1));
    assert!(editor.editing(Action::Search));
    editor.character('z');
    let drawer = editor.paint(1920, 1080, cursor);
    assert!(drawer.anchor(Action::DockInLayout).is_some());
    editor.execute(Action::ContentDrawer);
    assert!(
        editor
            .paint(1920, 1080, cursor)
            .anchor(Action::Asset(0))
            .is_some()
    );
    editor.execute(Action::ContentDrawer);
    editor.execute(Action::DockInLayout);
    assert!(
        editor
            .paint(1920, 1080, cursor)
            .anchor(Action::Asset(0))
            .is_none()
    );
    editor.execute(Action::ClearSearch);
    let toolbar = editor.paint(1920, 1080, cursor);
    let browse = toolbar
        .anchor(Action::BrowseLevel)
        .ok_or("Missing browse level command")?;
    editor.execute(Action::Search);
    editor.character('z');
    assert!(
        editor
            .paint(1920, 1080, cursor)
            .anchor(Action::Asset(0))
            .is_none()
    );
    editor.execute(Action::Drawer);
    editor.execute(toolbar.at(browse.min).ok_or("Browse level hit failed")?);
    let browser = editor.paint(1920, 1080, cursor);
    assert!(browser.anchor(Action::Asset(0)).is_some());
    editor.execute(Action::BrowseLevel);
    assert!(
        editor
            .paint(1920, 1080, cursor)
            .anchor(Action::Asset(0))
            .is_some()
    );
    assert_eq!(editor.world.map_package.as_deref(), Some("/Game/Demo"));
    let canvas = editor.paint(1920, 1080, ue_core::FIntPoint { x: 0, y: 0 });
    for (w, h) in [(960, 540), (1280, 720), (1920, 1080)] {
        let frame = editor.paint(w, h, ue_core::FIntPoint { x: 0, y: 0 });
        let scene = editor.view(w, h).rect;
        let tool = frame
            .anchor(Action::Widget(level_editor::EWidgetMode::Translate))
            .ok_or("Missing transform toolbar after resize")?;
        let view_bar = slate::FToolBarStyle::VIEWPORT;
        assert_eq!(tool.max.y + view_bar.background.bottom, scene.min.y);
        assert!(tool.min.x >= scene.min.x && tool.max.x <= scene.max.x);
        assert!(frame.at(tool.min) == Some(Action::Widget(level_editor::EWidgetMode::Translate)));
        let content = editor
            .panel(w, h, level_editor::Panel::Content)
            .ok_or("Browser lost on resize")?;
        assert!(scene.max.y <= content.min.y);
    }
    let mut previous = 0;
    for action in [
        Action::Widget(level_editor::EWidgetMode::Select),
        Action::Widget(level_editor::EWidgetMode::Translate),
        Action::Widget(level_editor::EWidgetMode::Rotate),
        Action::Widget(level_editor::EWidgetMode::Scale),
        Action::Snap(0),
        Action::Menu(17),
        Action::Snap(1),
    ] {
        let rect = canvas.anchor(action).ok_or("Missing viewport control")?;
        assert!(rect.min.x >= previous && rect.width() > 0);
        previous = rect.max.x;
        assert!(canvas.at(rect.min) == Some(action));
    }
    check_viewport_layout(&mut editor).map_err(|e| format!("Viewport layout: {e}"))?;
    assert!(canvas.anchor(Action::Menu(27)).is_none());
    assert!(canvas.anchor(Action::SpeedReset).is_none());
    let origin = ue_core::FIntPoint { x: 0, y: 0 };
    editor.flight_speed(-43.);
    assert!(
        editor
            .paint(1920, 1080, origin)
            .anchor(Action::SpeedReset)
            .is_none()
    );
    editor.flight_speed(-1.);
    let slow = editor.paint(1920, 1080, origin);
    let reset = slow
        .anchor(Action::SpeedReset)
        .ok_or("Missing low speed warning")?;
    assert!(slow.at(reset.min) == Some(Action::SpeedReset));
    editor.execute(Action::Projection(level_editor::ELevelViewportType::Top));
    let ortho = editor.paint(1920, 1080, origin);
    assert!(ortho.anchor(Action::Menu(15)).is_none());
    assert!(ortho.anchor(Action::SpeedReset).is_none());
    editor.execute(Action::Projection(
        level_editor::ELevelViewportType::Perspective,
    ));
    editor.execute(Action::SpeedReset);
    assert_eq!(editor.camera_speed(), 1.);
    assert!(
        editor
            .paint(1920, 1080, origin)
            .anchor(Action::SpeedReset)
            .is_none()
    );
    let narrow = editor.paint(800, 720, ue_core::FIntPoint { x: 0, y: 0 });
    let expand = narrow
        .anchor(Action::Menu(27))
        .ok_or("Missing toolbar wrap button")?;
    let lock = narrow
        .anchor(Action::ToggleRealtime)
        .ok_or("Clipped realtime warning")?;
    assert!(lock.max.x <= expand.min.x && expand.max.x <= editor.view(800, 720).rect.max.x);
    assert!(narrow.at(expand.min) == Some(Action::Menu(27)));
    editor.open_menu(27, Some(expand));
    let overflow = editor.paint(800, 720, expand.min);
    let snap = [Action::Snap(2), Action::Snap(1), Action::Snap(0)]
        .into_iter()
        .find(|&a| narrow.anchor(a).is_none())
        .ok_or("Expected a hidden snapping toggle")?;
    let item = overflow
        .anchor(snap)
        .ok_or("Hidden toggle absent from wrap menu")?;
    assert!(overflow.at(item.min) == Some(snap));
    editor.execute(snap);
    editor.execute(snap);
    assert!(editor.paint(800, 720, expand.min).anchor(snap).is_none());
    let warning = canvas
        .anchor(Action::ToggleRealtime)
        .ok_or("Missing realtime warning")?;
    assert!(canvas.at(warning.min) == Some(Action::ToggleRealtime));
    editor.execute(Action::ToggleRealtime);
    editor.execute(Action::ResetView);
    assert!(editor.realtime());
    let running = editor.paint(1920, 1080, warning.min);
    assert!(running.anchor(Action::ToggleRealtime).is_none());
    editor.execute(Action::Menu(25));
    let menu = editor.paint(1920, 1080, warning.min);
    let toggle = menu
        .anchor(Action::ToggleRealtime)
        .ok_or("Missing realtime menu entry")?;
    editor.execute(menu.at(toggle.min).ok_or("Realtime toggle not clickable")?);
    assert!(!editor.realtime());
    editor.execute(Action::Menu(25));
    let perf = editor.paint(1920, 1080, warning.min);
    let scale = perf
        .anchor(Action::SubMenu(28))
        .ok_or("Missing resolution submenu")?;
    editor.execute(perf.at(scale.min).ok_or("Missing resolution target")?);
    let preview = editor.paint(1920, 1080, warning.min);
    let custom = preview
        .anchor(Action::ToggleScreenPercentage)
        .ok_or("Missing custom resolution toggle")?;
    assert!(preview.anchor(Action::ScreenPercentage).is_none());
    editor.execute(preview.at(custom.min).ok_or("Cannot toggle resolution")?);
    let input = editor.paint(1920, 1080, warning.min);
    let spin = input
        .anchor(Action::ScreenPercentage)
        .ok_or("Missing screen percentage spin box")?;
    assert!(input.at(spin.min) == Some(Action::ScreenPercentage));
    let native = editor.view(1920, 1080);
    let dpi = slate_core::FSlateLayoutTransform::new(144)
        .map_err(|e| format!("Scale viewport test: {e}"))?;
    let mut display = native.clone();
    display.rect = dpi.rect(display.rect);
    editor.configure_resolution(&mut display, dpi.scale());
    let initial = (display
        .resolution_fraction
        .ok_or("No initial automatic scale")?
        * 100.)
        .round() as i32;
    editor.begin_resolution_drag(input.draw.bounds, dpi);
    editor.adjust_screen_percentage(50 - initial);
    editor.execute(Action::ResetView);
    let scaled = editor.view(1920, 1080);
    assert_eq!(scaled.screen_percentage, 50);
    assert_eq!(
        scaled.primary_extent(),
        native.primary_extent().map(|v| v.div_ceil(2))
    );
    assert_eq!(scaled.center, native.center);
    editor.execute(Action::MeshEdges);
    assert_eq!(
        editor.view(1920, 1080).primary_extent(),
        native.primary_extent()
    );
    editor.execute(Action::MeshEdges);
    editor.adjust_screen_percentage(i32::MAX);
    assert_eq!(editor.view(1920, 1080).screen_percentage, 200);
    editor.adjust_screen_percentage(i32::MIN);
    assert_eq!(editor.view(1920, 1080).screen_percentage, 25);
    editor.execute(Action::ToggleScreenPercentage);
    assert_eq!(editor.view(1920, 1080).screen_percentage, 100);
    editor.set_remote_session(true, &[]);
    editor.execute(Action::ToggleRealtime);
    assert!(!editor.realtime() && editor.realtime_overridden());
    let locked = editor.paint(1920, 1080, warning.min);
    assert!(locked.anchor(Action::ToggleRealtime).is_none());
    editor.execute(Action::Menu(25));
    let menu = editor.paint(1920, 1080, warning.min);
    assert!(menu.anchor(Action::ToggleRealtime).is_none());
    let unlock = menu
        .anchor(Action::DisableRealtimeOverride)
        .ok_or("Missing remote override command")?;
    editor.execute(menu.at(unlock.min).ok_or("Cannot remove remote override")?);
    assert!(!editor.realtime_overridden() && !editor.realtime());
    editor.execute(Action::ToggleRealtime);
    editor.set_remote_session(true, &[]);
    editor.execute(Action::ResetView);
    assert!(!editor.realtime());
    let preference = ue_core::config::FConfigFile::parse(b"[/Script/UnrealEd.EditorPerformanceSettings]\nbDisableRealtimeViewportsInRemoteSessions=False\n")
        .map_err(|e|format!("Parse remote desktop preference: {e}"))?;
    editor.set_remote_session(true, &[preference]);
    assert!(editor.realtime());
    editor.set_remote_session(false, &[]);
    editor.execute(Action::ToggleRealtime);
    let origin = canvas
        .anchor(Action::Menu(11))
        .ok_or("Missing geometry menu")?;
    editor.open_menu(11, Some(origin));
    let p = ue_core::FIntPoint {
        x: origin.min.x.min(1920 - 205) + 8,
        y: origin.max.y + 38,
    };
    assert!(editor.paint(1920, 1080, p).at(p) == Some(Action::SwitchBounds));
    editor.execute(Action::SwitchBounds);
    assert_eq!(editor.world.actors[0].location, [100., 200., 60.]);
    editor.execute(Action::SwitchBounds);
    let sprite = ue_engine::billboard::UBillboardComponent {
        owner: 0,
        scale: 0.5,
        sprite: std::sync::Arc::new(ue_core::thumbnail::FObjectThumbnail {
            width: 128,
            height: 128,
            encoding: ue_core::thumbnail::EThumbnailPayload::Png,
            swap_red_blue: false,
            compressed: Vec::new(),
        }),
    };
    let mut probe = editor.view(1920, 1080);
    probe.perspective(
        ue_engine::FLevelViewportInfo {
            cam_position: [-100., 200., 60.],
            cam_rotation: [-0.3_f32.atan().to_degrees(), 0., 0.],
        },
        1.,
    );
    assert!(sprite.project(&probe, &editor.world).is_none());
    assert!(sprite.project_bounds(&probe, &editor.world).is_some());
    editor.execute(Action::Toggle(0));
    check_arrow(&probe).map_err(|e| format!("Arrow projection: {e}"))?;
    let (_, rect) = sprite
        .project(&probe, &editor.world)
        .ok_or("Billboard not revealed after hiding occluder")?;
    assert!(
        rect.contains(
            probe
                .project([100., 200., 0.])
                .ok_or("Sprite pivot behind view")?
        )
    );
    editor.execute(Action::Toggle(0));
    editor.execute(Action::Select(0));
    editor.execute(Action::FrameSelection);
    editor.execute(Action::ToggleMaximize);
    assert!(editor.double_click_outliner(Action::Select(0)));
    let panes = editor.views(1920, 1080);
    assert_eq!(panes.len(), 4);
    let (center, _) = editor
        .world
        .frame_actors([0])
        .ok_or("Missing actor bounds")?;
    for pane in panes {
        let pixel = pane
            .project(center)
            .ok_or("Missing double-click projection")?;
        assert!((pixel.x * 2 - pane.rect.min.x - pane.rect.max.x).abs() <= 2);
        assert!((pixel.y * 2 - pane.rect.min.y - pane.rect.max.y).abs() <= 2);
    }
    editor.execute(Action::ToggleMaximize);
    let view = editor.view(1920, 1080);
    let pixel = view
        .project([100., 200., 40.])
        .ok_or("Missing actor projection")?;
    assert_eq!(view.pick(&editor.world, pixel), Some(0));
    editor.execute(Action::BranchVisibility(level_editor::Item::Actor(0)));
    assert_eq!(view.pick(&editor.world, pixel), None);
    let mut game = view.clone();
    game.editor = false;
    assert_eq!(game.pick(&editor.world, pixel), Some(0));
    editor.execute(Action::Undo);
    editor.execute(Action::Move(0, 20));
    editor.execute(Action::Remove);
    assert_eq!(editor.world.actors[0].location, [100., 200., 40.]);
    editor.execute(Action::Toggle(0));
    assert_eq!(view.pick(&editor.world, pixel), None);
    let sky = ue_engine::sky_atmosphere::USkyAtmosphereComponent::from_fields(&[], 0)
        .map_err(|e| format!("Sky setup failed: {e}"))?;
    editor
        .world
        .partition
        .as_mut()
        .ok_or("Missing sky partition")?
        .atmospheres
        .push(sky);
    let atmosphere = Action::DetailCategory(level_editor::EDetailCategory::Atmosphere);
    let canvas = editor.paint(1920, 1080, pixel);
    let header = canvas
        .anchor(atmosphere)
        .ok_or("Missing atmosphere category")?;
    let checkbox = canvas
        .anchor(Action::Toggle(0))
        .ok_or("Missing atmosphere visibility")?;
    assert!(checkbox.min.y >= header.max.y);
    editor.execute(atmosphere);
    assert!(editor.paint(1920, 1080, pixel).at(checkbox.min) != Some(Action::Toggle(0)));
    editor.execute(atmosphere);
    assert!(editor.paint(1920, 1080, pixel).at(checkbox.min) == Some(Action::Toggle(0)));
    assert_eq!(editor.world.visibility(0), Some(true));
    editor.execute(Action::Toggle(0));
    assert_eq!(editor.world.visibility(0), Some(false));
    editor.execute(Action::Toggle(0));
    assert_eq!(editor.world.visibility(0), Some(true));
    assert!(!editor.world.actors[0].visible);
    editor
        .world
        .partition
        .as_mut()
        .ok_or("Lost sky partition")?
        .atmospheres
        .clear();
    collision(&mut editor).map_err(|e| format!("Collision view failed: {e}"))?;
    editor.execute(Action::ReturnToLevel);
    assert_eq!(editor.selected, saved);
    assert_eq!(editor.world.actors.len(), 3);
    Ok(())
}

/// Switch the active camera, resize a column and restore the perspective pane.
fn check_viewport_layout(editor: &mut SLevelEditor) -> Result<(), String> {
    use ue_core::{FIntPoint as Point, FIntRect as Rect};
    let b = Rect::new(0, 0, 1920, 1080);
    let before = editor.view(1920, 1080);
    let toggle = Action::ToggleMaximize;
    let button = editor
        .paint(1920, 1080, b.min)
        .anchor(toggle)
        .ok_or("Missing viewport toggle")?;
    assert!(editor.paint(1920, 1080, button.min).at(button.min) == Some(toggle));
    let sizing = Action::Menu(29);
    let origin = editor
        .paint(1920, 1080, b.min)
        .anchor(sizing)
        .ok_or("Missing viewport sizing")?;
    assert!(origin.max.x < button.min.x);
    editor.execute(sizing);
    let popup = editor.paint(1920, 1080, origin.min);
    use level_editor::EViewportConfig as Layout;
    for config in [
        Layout::OnePane,
        Layout::TwoPanesHoriz,
        Layout::TwoPanesVert,
        Layout::FourPanes2x2,
    ] {
        let pick = Action::ViewportConfig(config);
        let r = popup.anchor(pick).ok_or("Missing viewport layout button")?;
        assert!(popup.at(r.min) == Some(pick));
    }
    let restore = popup.anchor(toggle).ok_or("Missing restore command")?;
    assert!(restore.min.y >= origin.max.y && popup.at(restore.min) == Some(toggle));
    let immersive = popup
        .anchor(Action::Preview)
        .ok_or("Missing immersive command")?;
    assert!(immersive.min.y >= origin.max.y && popup.at(immersive.min) == Some(Action::Preview));
    editor.execute(toggle);
    let views = editor.views(1920, 1080);
    assert_eq!(views.len(), 4);
    assert!(!views[0].parallel && views[1..].iter().all(|v| v.parallel));
    assert!(
        views[1..]
            .iter()
            .all(|v| v.mode == ue_engine::EViewModeIndex::Unlit)
    );
    editor.execute(Action::Preview);
    assert!(editor.immersive());
    let overlay = editor.views(1920, 1080);
    assert_eq!(overlay.len(), 1);
    assert_eq!(
        overlay[0].rect,
        Rect::new(0, slate::FToolBarStyle::VIEWPORT.row_height(), 1920, 1080)
    );
    assert_eq!(overlay[0].forward, views[0].forward);
    let full = editor.paint(1920, 1080, b.min);
    assert!(full.anchor(sizing).is_some() && full.anchor(toggle).is_some());
    assert!(full.anchor(Action::Resize(3)).is_none());
    editor.execute(toggle);
    assert!(!editor.preview);
    assert!(
        editor
            .views(1920, 1080)
            .iter()
            .map(|v| v.rect)
            .eq(views.iter().map(|v| v.rect))
    );
    let top = views[1].rect;
    assert!(top.max.x < views[0].rect.min.x && top.max.y < views[2].rect.min.y);
    assert_eq!(views[3].rect.min.x, views[0].rect.min.x);
    editor.focus_viewport(b, top.min);
    assert_eq!(editor.view(1920, 1080).forward, views[1].forward);
    editor.execute(Action::Menu(7));
    editor.execute(Action::SubMenu(33));
    let movement = editor.paint(1920, 1080, top.min);
    assert!(movement.anchor(Action::OrthoZoomToCursor).is_some());
    assert!(movement.anchor(Action::LinkOrthographicViewports).is_some());
    editor.execute(Action::LinkOrthographicViewports);
    editor.zoom(&views[1], Some(top.min), 1.);
    let linked = editor.views(1920, 1080);
    assert_eq!(linked[0].origin, views[0].origin);
    assert_eq!(linked[0].focal, views[0].focal);
    assert!(linked[1..].iter().all(|v| v.focal == linked[1].focal));
    editor.orbit(&linked[1], 21, 35);
    let panned = editor.views(1920, 1080);
    for (old, new) in linked[1..].iter().zip(&panned[1..]) {
        for axis in 0..3 {
            let distance =
                (-21. * linked[1].right[axis] + 35. * linked[1].up[axis]) / linked[1].focal;
            assert!((new.origin[axis] - old.origin[axis] - distance).abs() < 0.01);
        }
    }
    editor.execute(Action::LinkOrthographicViewports);
    editor.execute(Action::OrthoZoomToCursor);
    editor.zoom(&panned[1], Some(top.min), -1.);
    let separate = editor.views(1920, 1080);
    assert_eq!(separate[2].focal, panned[2].focal);
    assert_ne!(separate[1].focal, separate[2].focal);
    editor.execute(Action::OrthoZoomToCursor);
    let frame = editor.paint(1920, 1080, top.min);
    let indicators: Vec<_> = frame
        .draw
        .elements
        .iter()
        .filter_map(|(_, element)| match element {
            slate_core::FSlateDrawElement::Gradient(rect, _) => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(indicators.len(), 1);
    assert_eq!(indicators[0].min, top.min);
    assert_eq!(indicators[0].width(), top.width());
    let handle = Point {
        x: top.max.x + 1,
        y: top.min.y,
    };
    let resize = Action::Resize(3);
    assert!(editor.paint(1920, 1080, handle).at(handle) == Some(resize));
    editor.begin_dock(b, handle, resize);
    editor.drag_dock(
        b,
        Point {
            x: handle.x + 60,
            ..handle
        },
    );
    assert_eq!(editor.view(1920, 1080).rect.width(), top.width() + 60);
    editor.cancel_dock();
    assert_eq!(editor.view(1920, 1080).rect, top);
    editor.execute(toggle);
    assert!(editor.view(1920, 1080).parallel);
    assert_eq!(editor.views(1920, 1080).len(), 1);
    editor.execute(toggle);
    editor.focus_viewport(b, views[0].rect.min);
    editor.execute(toggle);
    let after = editor.view(1920, 1080);
    assert_eq!(after.rect, before.rect);
    assert_eq!(after.origin, before.origin);
    assert_eq!(after.forward, before.forward);
    Ok(())
}

/// Exercise the clipped inspector with the same wheel and capture path as the desktop.
fn check_detail_scroll(editor: &mut SLevelEditor) -> Result<(), String> {
    use ue_core::{FIntPoint as Point, FIntRect as Rect};
    let b = Rect::new(0, 0, 1280, 800);
    let panel = editor
        .panel(b.width(), b.height(), level_editor::Panel::Details)
        .ok_or("No details well")?;
    let p = Point {
        x: panel.min.x + 40,
        y: panel.min.y + 90,
    };
    let transform = Action::DetailCategory(level_editor::EDetailCategory::WorldTransform);
    let header = |e: &SLevelEditor| e.paint(b.width(), b.height(), p).anchor(transform);
    let first = header(editor).ok_or("Missing transform header")?;
    let initial = editor.paint(b.width(), b.height(), p);
    assert!(!editor.scroll_panel(&initial, b.min, -1.));
    let fixed = initial
        .anchor(Action::DetailSearch)
        .ok_or("Missing search field")?;
    assert!(!editor.scroll_panel(&initial, fixed.min, -1.));
    let field = Action::Scrub(1, 0);
    let before = initial.anchor(field).ok_or("Missing rotation field")?;
    assert!(editor.scroll_panel(&initial, before.min, -1.));
    let moved = editor
        .paint(b.width(), b.height(), p)
        .anchor(field)
        .ok_or("Scrolled beyond rotation field")?;
    assert_eq!(before.min.y - moved.min.y, 32);
    let canvas = editor.paint(b.width(), b.height(), p);
    let track = canvas
        .anchor(Action::ScrollBar(level_editor::Panel::Details))
        .ok_or("No scroll track")?;
    assert!(track.min.y >= fixed.max.y + 6);
    assert_eq!(canvas.anchor(Action::DetailSearch), Some(fixed));
    let end = Point {
        x: track.min.x,
        y: track.max.y - 1,
    };
    assert!(canvas.at(end) == Some(Action::ScrollBar(level_editor::Panel::Details)));
    let grab = editor
        .begin_panel_scroll(&canvas, level_editor::Panel::Details, end)
        .ok_or("Scroll capture failed")?;
    editor.drag_panel_scroll(&canvas, b.max.y + 100, grab);
    assert!(header(editor).is_none());
    let bottom = editor.paint(b.width(), b.height(), p);
    assert!(
        bottom
            .anchor(Action::DetailCategory(
                level_editor::EDetailCategory::WorldPartition
            ))
            .is_some()
    );
    editor.drag_panel_scroll(&canvas, 0, grab);
    assert_eq!(header(editor), Some(first));
    Ok(())
}

/// Resolve a PIE map prefix before the global fallback and honor explicit world overrides.
fn map_defaults() -> Result<(), String> {
    use ue_engine::game_mode_base::{AGameModeBase, FGameClass};
    let config = ue_core::config::FConfigFile::parse(
        br#"[/Script/EngineSettings.GameMapsSettings]
GlobalDefaultGameMode=/Game/Base.Base_C
+GameModeMapPrefixes=(Name="Demo_",GameMode="/Game/Demo.Demo_C")
[/Script/Engine.PhysicsSettings]
DefaultGravityZ=-500
"#,
    )
    .map_err(|e| format!("Test map settings: {e}"))?;
    let mut world = ue_engine::UWorld::default();
    let mode = |w: &ue_engine::UWorld| AGameModeBase::class_for_map(&config, w).map(|c| c.name);
    assert_eq!(mode(&world), Ok("Base_C".into()));
    world.map_name = Some("UEDPIE_2_Demo_Tower".into());
    assert_eq!(mode(&world), Ok("Demo_C".into()));
    assert_eq!(world.settings.gravity_z(&config), Ok(-500.));
    world.settings.default_game_mode =
        Some(FGameClass::parse("/Game/Map.Map_C").map_err(|e| format!("Test class: {e}"))?);
    world.settings.global_gravity_z = Some(0.);
    assert_eq!(mode(&world), Ok("Map_C".into()));
    assert_eq!(world.settings.gravity_z(&config), Ok(0.));
    Ok(())
}

/// Exercise a filtered slot through Slate without touching a package on disk.
fn check_slot_picker(editor: &mut SLevelEditor) -> Result<(), String> {
    use ue_engine::{mesh, static_material::FStaticMaterial};
    let scene = editor.world.geometry.as_mut().ok_or("Missing test scene")?;
    let pose = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing test partition")?
        .transforms[0];
    let description = mesh::FMeshDescription {
        colors: Vec::new(),
        positions: vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
        triangles: vec![[0, 1, 2]],
        materials: vec!["Trim".into()],
        polygon_groups: vec![0],
        normals: vec![],
        tangents: Vec::new(),
        extra_uvs: Vec::new(),
        uv0: vec![],
    };
    let mut shape = mesh::FStaticMeshInstance::source("/Game/Local".into(), &description, pose)
        .map_err(|e| format!("Build slot mesh: {e}"))?;
    let slots = ["Base", "Trim"].map(|name| FStaticMaterial {
        name: name.into(),
        imported_name: name.into(),
        interface: None,
    });
    shape
        .bind_sections(&slots, &[None, Some("/Game/Painted".into())], None, |_| {
            Err("No test shader".into())
        })
        .map_err(|e| format!("Bind slot mesh: {e}"))?;
    let original = scene.components[0].replace(shape);
    scene.mode = mesh::EMeshView::Source;
    editor.execute(Action::DetailSearch);
    for ch in "trim".chars() {
        editor.character(ch);
    }
    let paint = |e: &SLevelEditor| e.paint(1920, 1080, Default::default());
    let panel = paint(editor);
    assert!(panel.anchor(Action::PickMaterial(0)).is_none());
    let combo = panel
        .anchor(Action::PickMaterial(1))
        .ok_or("Missing slot dropdown")?;
    editor.execute(panel.at(combo.min).ok_or("Inactive slot dropdown")?);
    let id = editor
        .assets()
        .iter()
        .position(|a| a.name == "Painted")
        .ok_or("No material")?;
    let menu = paint(editor);
    assert!(menu.anchor(Action::AssignMaterial(id)).is_some());
    assert!(menu.anchor(Action::AssignMaterial(0)).is_none());
    editor.character('z');
    assert!(paint(editor).anchor(Action::AssignMaterial(id)).is_none());
    editor.execute(Action::Dismiss);
    let mut drag = level_editor::FAssetDragDropOp::begin(editor, id, Default::default())
        .ok_or("Material drag failed")?;
    assert!(!drag.move_to(ue_core::FIntPoint { x: 1, y: 1 }));
    assert!(drag.move_to(combo.min));
    let mut decorated = paint(editor);
    drag.paint(editor, &mut decorated, combo.min);
    assert!(decorated.at(combo.min) == Some(Action::PickMaterial(1)));
    drag.finish(editor, &decorated, combo.min, false);
    assert!(paint(editor).anchor(Action::ResetMaterial(1)).is_some());
    let reset = panel
        .anchor(Action::ResetMaterial(1))
        .ok_or("Missing slot reset")?;
    editor.execute(panel.at(reset.min).ok_or("Inactive slot reset")?);
    assert!(paint(editor).anchor(Action::ResetMaterial(1)).is_none());
    editor.execute(Action::Undo);
    assert!(paint(editor).anchor(Action::ResetMaterial(1)).is_some());
    editor.execute(Action::ClearDetailSearch);
    let scene = editor.world.geometry.as_mut().ok_or("Lost test scene")?;
    scene.components[0] = original;
    scene.mode = mesh::EMeshView::Collision;
    Ok(())
}

/// Install native shape geometry and verify that leaving the mode restores bounds.
fn collision(editor: &mut SLevelEditor) -> Result<(), String> {
    use ue_engine::{
        body::UBodySetup,
        box_elem::FKBoxElem,
        mesh::{FStaticMeshInstance, FStaticMeshScene},
    };
    let shape = FKBoxElem {
        center: [0., 0., 10.],
        dimensions: [20., 40., 20.],
        rotation: ue_core::transform::FQuat([0., 0., 0., 1.]),
    };
    let body = UBodySetup {
        hulls: vec![shape.hull()],
        ..Default::default()
    };
    let transform = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing partition")?
        .transforms[0];
    let mut mesh = FStaticMeshInstance::build("/Game/Local".into(), &body, transform)
        .map_err(|e| format!("Build failed: {e}"))?;
    use ue_engine::scene_component::{EComponentMobility as Mobility, USceneComponent};
    mesh.as_mut().ok_or("Missing test mesh")?.root = Some(USceneComponent {
        name: "MeshRoot".into(),
        mobility: Mobility::Static,
    });
    let scene = FStaticMeshScene {
        mode: ue_engine::mesh::EMeshView::Collision,
        components: vec![mesh],
        unresolved: vec![],
    };
    assert_eq!(scene.triangles(), 12);
    editor
        .world
        .show_geometry(scene)
        .map_err(|e| format!("Install failed: {e}"))?;
    editor.execute(Action::ResetView);
    let view = editor.view(1920, 1080);
    assert_eq!(editor.world.actors[0].location, [100., 200., 10.]);
    let pixel = view
        .project([100., 200., 10.])
        .ok_or("Collision center hidden")?;
    assert_eq!(view.pick(&editor.world, pixel), Some(0));
    editor.execute(Action::Projection(level_editor::ELevelViewportType::Top));
    editor.orbit(&editor.view(1920, 1080), 81, 64);
    let top = editor.view(1920, 1080);
    let pixel = top
        .project([100., 200., 10.])
        .ok_or("Parallel mesh center hidden")?;
    assert_eq!(top.pick(&editor.world, pixel), Some(0));
    editor.execute(Action::Select(0));
    let panel = editor
        .panel(1920, 1080, level_editor::Panel::Details)
        .ok_or("Missing details")?;
    let field = editor
        .paint(1920, 1080, panel.min)
        .anchor(Action::Scrub(0, 0))
        .ok_or("Missing X location field")?
        .min;
    use level_editor::EDetailCategory as Category;
    let transform = Action::DetailCategory(Category::WorldTransform);
    let rendering = Action::DetailCategory(Category::Rendering);
    let mesh = Action::DetailCategory(Category::Mesh);
    let initial = editor.paint(1920, 1080, field);
    let header = initial
        .anchor(transform)
        .ok_or("Missing world transform header")?;
    assert!(initial.at(header.min) == Some(transform));
    let arrow = ue_core::FIntPoint {
        x: header.min.x + 10,
        y: header.min.y + header.height() / 2,
    };
    let hover = editor.paint(1920, 1080, arrow);
    assert!(hover.icon_tip().is_some_and(|t| t.owner == Some(transform)));
    assert!(hover.at(arrow) == Some(transform));
    let original = initial.anchor(mesh).ok_or("Missing static mesh category")?;
    use level_editor::{EDetailAction as D, EDetailMenu as M, EPropertySection as Section};
    let add = Action::Detail(D::Menu(M::Add));
    let target = initial.anchor(add).ok_or("Missing Add Component")?;
    editor.execute(initial.at(target.min).ok_or("Missing Add binding")?);
    let popup = editor.paint(1920, 1080, field);
    let scene = popup
        .anchor(Action::Detail(D::AddScene))
        .ok_or("Missing Scene Component entry")?;
    editor.execute(popup.at(scene.min).ok_or("Missing component command")?);
    assert_eq!(editor.world.instance_components[&0].len(), 1);
    editor.execute(Action::Undo);
    assert!(!editor.world.instance_components.contains_key(&0));
    editor.execute(Action::Detail(D::Section(Section::Rendering)));
    let subset = editor.paint(1920, 1080, field);
    assert!(subset.anchor(transform).is_none() && subset.anchor(rendering).is_some());
    editor.execute(Action::Detail(D::Section(Section::All)));
    let reset = initial
        .anchor(Action::Detail(D::Reset(0)))
        .ok_or("Missing location reset")?;
    editor.execute(initial.at(reset.min).ok_or("Missing reset binding")?);
    assert_eq!(editor.world.pivot(0), [0.; 3]);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.actors[0].location, [100., 200., 10.]);
    let mobility = Action::Mobility(Mobility::Movable);
    let button = initial.anchor(mobility).ok_or("Missing mobility control")?;
    editor.execute(initial.at(button.min).ok_or("Missing mobility binding")?);
    assert_eq!(editor.world.roots[&0].mobility, Mobility::Movable);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.roots[&0].mobility, Mobility::Static);
    editor.execute(Action::Redo);
    assert_eq!(editor.world.roots[&0].mobility, Mobility::Movable);
    editor.execute(Action::Undo);
    editor.execute(Action::ToggleComponentTree);
    let folded = editor
        .paint(1920, 1080, field)
        .anchor(transform)
        .ok_or("Missing folded component tree")?;
    assert!(folded.min.y < header.min.y);
    editor.execute(Action::ToggleComponentTree);
    let id = editor
        .assets()
        .iter()
        .position(|a| a.package_name == "/Game/Local")
        .ok_or("Missing mesh package")?;
    check_slot_picker(editor).map_err(|e| format!("Material picker: {e}"))?;
    let reference = Action::PropertyAsset(id);
    let preview = initial.anchor(reference).ok_or("Missing mesh preview")?;
    let hovered = editor.paint(1920, 1080, preview.min);
    assert!(
        hovered
            .icon_tip()
            .is_some_and(|tip| tip.owner == Some(reference))
    );
    assert!(hovered.at(preview.min) == Some(reference));
    check_detail_scroll(editor).map_err(|e| format!("Inspector scrolling: {e}"))?;
    let visible = initial
        .anchor(Action::Toggle(0))
        .ok_or("Missing visibility checkbox")?;
    assert!(panel.contains(visible.min));
    editor.execute(transform);
    let collapsed = editor.paint(1920, 1080, field);
    assert!(collapsed.anchor(Action::Scrub(0, 0)).is_none());
    assert!(collapsed.anchor(Action::PreserveScaleRatio).is_none());
    assert!(collapsed.at(field) == Some(mesh));
    let search = collapsed
        .anchor(Action::DetailSearch)
        .ok_or("Missing search field")?;
    assert!(collapsed.at(search.min) == Some(Action::DetailSearch));
    editor.execute(Action::DetailSearch);
    for ch in "WoRLd  sCaLe".chars() {
        editor.character(ch);
    }
    let results = editor.paint(1920, 1080, field);
    assert!(results.at(field) == Some(Action::Scrub(2, 0)));
    assert!(results.anchor(Action::Scrub(0, 0)).is_none());
    assert!(results.anchor(rendering).is_none());
    assert!(results.anchor(mesh).is_none());
    assert!(results.anchor(Action::PreserveScaleRatio).is_some());
    let original_size = editor.world.actors[0].size;
    let Some(Action::Scrub(property, axis)) = results.at(field) else {
        return Err("Filtered property lost its binding".into());
    };
    editor.begin_axis();
    editor.scrub(property, axis, 25);
    editor.end_axis();
    assert!(editor.world.actors[0].size[0] > original_size[0]);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.actors[0].size, original_size);
    editor.execute(Action::DetailSearch);
    assert!(editor.search_key(27));
    assert!(!editor.search_key(27));
    assert!(editor.paint(1920, 1080, field).at(field) == Some(mesh));
    editor.execute(mesh);
    let compact = editor.paint(1920, 1080, field);
    assert!(compact.at(visible.min) != Some(Action::Toggle(0)));
    let compact_rendering = compact
        .anchor(rendering)
        .ok_or("Lost rendering while folding mesh")?;
    assert_eq!(compact_rendering.min.y, header.max.y + header.height());
    editor.execute(transform);
    let partial = editor.paint(1920, 1080, field);
    assert!(partial.at(visible.min) != Some(Action::Toggle(0)));
    assert!(partial.at(field) == Some(Action::Scrub(0, 0)));
    editor.execute(mesh);
    let restored = editor.paint(1920, 1080, field);
    assert_eq!(restored.anchor(mesh), Some(original));
    assert!(restored.at(visible.min) == Some(Action::Toggle(0)));
    assert!(restored.at(field) == Some(Action::Scrub(0, 0)));
    editor.begin_axis();
    let badge_count = |e: &SLevelEditor, key: &str| {
        let expected = slate_core::app_style::FAppStyle::brush(key);
        e.paint(1920,1080,field).draw.elements.iter().filter(|(_,element)|
        matches!(element,slate_core::FSlateDrawElement::Brush(_,brush,_) if Some(*brush)==expected)).count()
    };
    let dirty = |e: &SLevelEditor| badge_count(e, "Icons.DirtyBadge");
    assert_eq!(dirty(editor), 1);
    assert_eq!(badge_count(editor, "Icons.SaveableBadge"), 1);
    editor.scrub(0, 0, 15);
    assert_eq!(dirty(editor), 2);
    assert_eq!(badge_count(editor, "Icons.SaveableBadge"), 0);
    editor.end_axis();
    assert_eq!(editor.world.actors[0].location, [115., 200., 10.]);
    editor.execute(Action::Undo);
    assert_eq!(dirty(editor), 1);
    editor.execute(Action::Redo);
    assert_eq!(dirty(editor), 2);
    editor.begin_axis();
    editor.scrub(0, 1, 5);
    editor.abort_tracking();
    assert_eq!(dirty(editor), 2);
    editor.execute(Action::Undo);
    assert_eq!(dirty(editor), 1);
    editor.begin_axis();
    for _ in 0..12 {
        editor.scrub(1, 1, 10);
    }
    editor.end_axis();
    let partition = editor.world.partition.as_ref().ok_or("Missing rotation")?;
    let forward = partition.transforms[0].rotation.rotate([1., 0., 0.]);
    assert!((forward[0] + 0.5).abs() < 1e-9);
    editor.execute(Action::Undo);
    for pitch in [-90., -45., 30., 90.] {
        let q = ue_core::transform::FQuat::from_rotator([pitch, 32., -50.]);
        let restored = ue_core::transform::FQuat::from_rotator(q.rotator());
        let v = [2., 4., 8.];
        assert!(
            q.rotate(v)
                .into_iter()
                .zip(restored.rotate(v))
                .all(|(a, b)| (a - b).abs() < 1e-9)
        );
    }
    let lock = restored
        .anchor(Action::PreserveScaleRatio)
        .ok_or("Missing scale lock")?
        .min;
    assert!(editor.paint(1920, 1080, lock).at(lock) == Some(Action::PreserveScaleRatio));
    let size = editor.world.actors[0].size;
    editor.begin_axis();
    editor.scrub(2, 0, 100);
    editor.end_axis();
    editor.execute(Action::PreserveScaleRatio);
    editor.begin_axis();
    editor.scrub(2, 0, 50);
    editor.scrub(2, 0, 50);
    editor.end_axis();
    assert_eq!(
        editor.world.actors[0].size,
        [size[0] * 3., size[1] * 1.5, size[2] * 1.5]
    );
    editor.execute(Action::Undo);
    editor.execute(Action::Undo);
    editor.execute(Action::PreserveScaleRatio);
    assert_eq!(editor.world.actors[0].size, size);
    let dx = (top.focal * 20.).round() as i32;
    group_drag(editor, &body, dx).map_err(|e| format!("Group drag: {e}"))?;
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, dx / 2, 0);
    editor.drag_axis(1920, 1080, 1, dx - dx / 2, 0);
    editor.end_axis();
    assert_eq!(editor.world.actors[0].location, [100., 220., 10.]);
    assert!(editor.world.modified);
    let moved = top.project([100., 220., 10.]).ok_or("Moved mesh hidden")?;
    assert_eq!(top.pick(&editor.world, moved), Some(0));
    editor.execute(Action::Undo);
    assert!(!editor.world.modified);
    assert_eq!(editor.world.actors[0].location, [100., 200., 10.]);
    assert_eq!(top.pick(&editor.world, pixel), Some(0));
    editor.begin_axis();
    editor.scrub(2, 1, 50);
    editor.abort_tracking();
    assert!(!editor.world.modified);
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, -dx, 0);
    editor.abort_tracking();
    assert_eq!(editor.world.actors[0].location, [100., 200., 10.]);
    assert!(!editor.world.modified);
    editor.begin_axis();
    editor.end_axis();
    editor.execute(Action::Redo);
    assert_eq!(editor.world.actors[0].location, [100., 220., 10.]);
    editor.execute(Action::Undo);
    let size = editor.world.actors[0].size;
    editor.execute(Action::Widget(level_editor::EWidgetMode::Scale));
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, 25, 0);
    assert!(editor.world.actors[0].size[1] > size[1]);
    editor.end_axis();
    editor.execute(Action::Redo);
    assert_eq!(editor.world.actors[0].location, [100., 200., 10.]);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.actors[0].size, size);
    assert!(!editor.world.modified);
    editor.execute(Action::Widget(level_editor::EWidgetMode::Translate));
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, dx, 0);
    editor.execute(Action::Collision);
    assert!(editor.world.geometry.is_none());
    assert_eq!(editor.world.actors[0].location, [100., 220., 40.]);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.actors[0].location, [100., 200., 40.]);
    Ok(())
}
/// Keep alignment independent of selection, actor scaling and camera resets.
fn grid_alignment(e: &mut SLevelEditor) -> Result<(), String> {
    let canvas = |e: &SLevelEditor| e.paint(1920, 1080, ue_core::FIntPoint { x: 0, y: 0 });
    e.select_actor(Some(0));
    e.execute(Action::Menu(21));
    let menu = canvas(e);
    for command in [
        Action::SnapSurface,
        Action::Snap(0),
        Action::Snap(1),
        Action::Snap(2),
        Action::ToggleGridAlignment,
    ] {
        let cell = menu.anchor(command).ok_or("Missing snapping toggle")?;
        assert!(menu.at(cell.min) == Some(command));
    }
    let arrow = menu
        .anchor(Action::SubMenu(18))
        .ok_or("Missing rotation submenu")?;
    e.execute(menu.at(arrow.min).ok_or("Rotation submenu not clickable")?);
    let child = canvas(e);
    assert_eq!(child.anchor(Action::SubMenu(18)), Some(arrow));
    let common = child
        .anchor(Action::SnapSize(1, 0))
        .ok_or("Missing common angles")?;
    let divided = child
        .anchor(Action::SnapSize(3, 0))
        .ok_or("Missing divided angles")?;
    assert!(common.min.x >= arrow.max.x && divided.min.x >= common.max.x);
    assert_eq!(common.min.y, divided.min.y);
    assert!(child.at(common.min) == Some(Action::SnapSize(1, 0)));
    assert!(child.at(arrow.min) == Some(Action::SubMenu(18)));
    let location = child
        .anchor(Action::SubMenu(17))
        .ok_or("Missing location submenu")?;
    e.execute(child.at(location.min).ok_or("Parent lost input")?);
    let switched = canvas(e);
    assert!(switched.anchor(Action::SnapSize(3, 0)).is_none());
    assert!(switched.anchor(Action::SnapSize(0, 8)).is_some());
    e.execute(Action::Menu(13));
    assert!(canvas(e).anchor(Action::PickGridActor).is_some());
    e.execute(Action::PickGridActor);
    e.click_viewport(None, false, false);
    assert_eq!(e.selected, Some(0));
    e.click_viewport(Some(1), false, false);
    assert_eq!(e.selected, Some(0));
    let pose = e
        .view(1920, 1080)
        .grid_transform
        .ok_or("Missing grid offset")?;
    assert_eq!(pose.translation, [100., 280., 0.]);
    assert_eq!(pose.scale, [1.; 3]);
    e.execute(Action::ToggleGridAlignment);
    assert!(e.view(1920, 1080).grid_transform.is_none());
    e.execute(Action::ToggleGridAlignment);
    assert_eq!(
        e.view(1920, 1080)
            .grid_transform
            .ok_or("Offset discarded")?
            .translation,
        pose.translation
    );
    e.execute(Action::ToggleGridAlignment);
    e.execute(Action::PickGridActor);
    e.execute(Action::Dismiss);
    e.click_viewport(Some(1), false, false);
    assert_eq!(e.selected, Some(1));
    assert!(e.view(1920, 1080).grid_transform.is_none());
    assert!(!e.world.modified);
    Ok(())
}

/// Exclude the drag set from projection and preserve an absolute surface offset.
fn surface_drag(e: &mut SLevelEditor, dx: i32) -> Result<(), String> {
    e.select_actor(Some(0));
    let view = e.view(1920, 1080);
    let center = view
        .project(e.world.pivot(0))
        .ok_or("Missing projected pivot")?;
    assert!(e.paint(1920, 1080, center).at(center) == Some(Action::ScreenDrag));
    assert!(view.placement_surface(&e.world, center).is_none());
    e.select_actor(Some(1));
    let (_, normal) = e
        .view(1920, 1080)
        .placement_surface(&e.world, center)
        .ok_or("Missing placement surface")?;
    assert_eq!(normal, [0., 0., 1.]);
    e.adjust_surface_offset(5);
    e.begin_axis();
    e.drag_screen(1920, 1080, -4 * dx, 0);
    assert!((e.world.pivot(1)[2] - 25.).abs() < 0.01);
    e.drag_screen(1920, 1080, dx / 2, 0);
    assert!((e.world.pivot(1)[2] - 25.).abs() < 0.01);
    e.abort_tracking();
    assert_eq!(e.world.pivot(1), [100., 280., 0.]);
    e.begin_axis();
    e.drag_axis(1920, 1080, 1, -4 * dx, 0);
    assert_eq!(e.world.pivot(1)[2], 0.);
    e.abort_tracking();
    let floor = e
        .world
        .geometry
        .as_mut()
        .and_then(|s| s.components[0].as_mut())
        .ok_or("Missing floor")?;
    let ramp = ue_engine::mesh::FMeshDescription {
        colors: Vec::new(),
        positions: vec![[60., 160., 0.], [140., 160., 40.], [100., 240., 20.]],
        triangles: vec![[0, 1, 2]],
        normals: Vec::new(),
        tangents: Vec::new(),
        extra_uvs: Vec::new(),
        uv0: Vec::new(),
        materials: Vec::new(),
        polygon_groups: Vec::new(),
    };
    let pose = ue_core::transform::FTransform {
        translation: [0.; 3],
        rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
        scale: [1.; 3],
    };
    let slope = ue_engine::mesh::FStaticMeshInstance::source("Ramp".into(), &ramp, pose)
        .map_err(|e| format!("Build sloping surface: {e}"))?;
    let original = std::mem::replace(floor, slope);
    for rotate in [true, false] {
        e.begin_axis();
        e.drag_screen(1920, 1080, -4 * dx, 0);
        let pose = e
            .world
            .partition
            .as_ref()
            .ok_or("Missing placed mesh")?
            .transforms[1];
        let up = pose.rotation.rotate([0., 0., 1.]);
        if rotate {
            assert!((up[0] + 1. / 5_f64.sqrt()).abs() < 1e-6);
            assert!((up[2] - 2. / 5_f64.sqrt()).abs() < 1e-6);
        } else {
            assert_eq!(up, [0., 0., 1.]);
        }
        e.abort_tracking();
        e.execute(Action::RotateToNormal);
    }
    *e.world
        .geometry
        .as_mut()
        .and_then(|s| s.components[0].as_mut())
        .ok_or("Lost floor")? = original;
    e.adjust_surface_offset(-5);
    e.execute(Action::SnapSurface);
    assert!(!e.world.modified);
    Ok(())
}

/// Move two instances and verify rollback, replay and multi-object property controls.
fn group_drag(
    editor: &mut SLevelEditor,
    body: &ue_engine::body::UBodySetup,
    dx: i32,
) -> Result<(), String> {
    use ue_engine::mesh::FStaticMeshInstance;
    let p = editor.world.partition.as_mut().ok_or("Missing test map")?;
    let mut pose = p.transforms[0];
    pose.translation[1] += 80.;
    p.transforms.push(pose);
    p.actors.push(
        FWorldPartitionActorDesc::decode(&descriptor(2, 0), "Second")
            .map_err(|e| format!("Decode second actor: {e}"))?,
    );
    let mut second = editor.world.actors[0].clone();
    second.location[1] += 80.;
    editor.world.actors.push(second);
    let mesh = FStaticMeshInstance::build("/Game/Second".into(), body, pose)
        .map_err(|e| format!("Build second mesh: {e}"))?;
    editor
        .world
        .geometry
        .as_mut()
        .ok_or("Missing test geometry")?
        .components
        .push(mesh);
    editor.select_actor(Some(1));
    editor.execute(Action::LockDetails);
    editor.select_actor(Some(0));
    let original = editor.world.actors[0].label.clone();
    assert!(editor.search_key(113));
    assert!(editor.editing(Action::OutlinerName));
    assert!(!editor.editing(Action::ActorName));
    let tree = editor.paint(1920, 1080, ue_core::FIntPoint { x: 0, y: 0 });
    let bounds = tree
        .anchor(Action::OutlinerName)
        .ok_or("Missing inline outliner editor")?;
    assert!(tree.at(bounds.min) == Some(Action::OutlinerName));
    editor.character('x');
    assert!(editor.search_key(27));
    assert_eq!(editor.world.actors[0].label, original);
    assert!(editor.search_key(113));
    editor.character('雪');
    assert!(editor.search_key(13));
    assert_eq!(editor.world.actors[0].label, "雪");
    assert_eq!(editor.world.actors[1].label, original);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.actors[0].label, original);
    editor.execute(Action::LockDetails);
    grid_alignment(editor).map_err(|e| format!("Grid alignment: {e}"))?;
    surface_drag(editor, dx).map_err(|e| format!("Snap to surface: {e}"))?;
    editor.select_actor(Some(1));
    editor.click_viewport(Some(0), true, false);
    let frame = editor.paint(1920, 1080, ue_core::FIntPoint { x: 0, y: 0 });
    assert!(frame.anchor(Action::Scrub(0, 0)).is_none());
    assert!(
        frame
            .anchor(Action::DetailCategory(level_editor::EDetailCategory::Mesh))
            .is_none()
    );
    let positions = |e: &SLevelEditor| [0, 1].map(|i| e.world.actors[i].location[1]);
    let name = frame
        .anchor(Action::ActorName)
        .ok_or("No actor label field")?;
    assert!(!editor.search_key(113));
    let original = [0, 1].map(|i| editor.world.actors[i].label.clone());
    for invalid in ["  ", " nOnE ", &"😀".repeat(512)] {
        assert!(ue_engine::actor_editor_utils::validate_actor_label(invalid).is_err());
    }
    editor.execute(frame.at(name.min).ok_or("Missing rename hit")?);
    assert!(editor.search_key(113));
    for ch in "  Shared 名称  ".chars() {
        editor.character(ch);
    }
    assert!(editor.search_key(13));
    assert_eq!(editor.unsaved_packages(), 2);
    for i in [0, 1] {
        assert_eq!(editor.world.actors[i].label, "Shared 名称");
        assert_eq!(
            editor
                .world
                .partition
                .as_ref()
                .ok_or("Missing renamed world")?
                .actors[i]
                .label,
            "Shared 名称"
        );
    }
    editor.execute(Action::Undo);
    assert_eq!(editor.unsaved_packages(), 0);
    assert_eq!(
        [0, 1].map(|i| editor.world.actors[i].label.clone()),
        original
    );
    editor.execute(Action::Redo);
    assert_eq!(editor.world.actors[0].label, "Shared 名称");
    editor.execute(Action::Undo);
    editor.execute(Action::ActorName);
    assert!(editor.search_key(113));
    editor.character('a');
    assert!(editor.search_key(27));
    assert_eq!(editor.unsaved_packages(), 0);
    let y = frame
        .anchor(Action::EditNumber(0, 1))
        .ok_or("Missing mixed location field")?;
    editor.execute(frame.at(y.min).ok_or("Mixed location hit test failed")?);
    assert!(editor.numeric.number().is_none());
    editor.blur();
    assert_eq!(editor.unsaved_packages(), 0);
    editor.execute(Action::EditNumber(0, 1));
    for ch in "-12.5".chars() {
        editor.character(ch);
    }
    assert!(editor.search_key(13));
    assert_eq!(positions(editor), [-12.5, -12.5]);
    assert_eq!(editor.numeric.number(), Some(-12.5));
    assert_eq!(editor.unsaved_packages(), 2);
    editor.execute(Action::Undo);
    assert_eq!(positions(editor), [200., 280.]);
    assert_eq!(editor.unsaved_packages(), 0);
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, dx, 0);
    editor.end_axis();
    assert_eq!(positions(editor), [220., 300.]);
    assert_eq!(editor.unsaved_packages(), 2);
    editor.execute(Action::Undo);
    assert_eq!(positions(editor), [200., 280.]);
    assert_eq!(editor.unsaved_packages(), 0);
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, -dx, 0);
    editor.abort_tracking();
    assert_eq!(positions(editor), [200., 280.]);
    assert_eq!(editor.unsaved_packages(), 0);
    editor.execute(Action::Redo);
    assert_eq!(positions(editor), [220., 300.]);
    assert_eq!(editor.unsaved_packages(), 2);
    editor.execute(Action::Undo);
    editor.execute(Action::Widget(level_editor::EWidgetMode::Scale));
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, 25, 0);
    assert!(positions(editor)[1] > 280.);
    editor.abort_tracking();
    editor.execute(Action::Widget(level_editor::EWidgetMode::Rotate));
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 0, 0, 90);
    assert!(positions(editor)[1] < 210.);
    editor.abort_tracking();
    editor.execute(Action::Widget(level_editor::EWidgetMode::Translate));
    let scene = editor.world.geometry.as_mut().ok_or("Lost geometry")?;
    let faces = scene.components[0]
        .as_ref()
        .ok_or("Missing primary mesh")?
        .faces()
        .to_vec();
    scene.components[1] = None;
    editor.begin_axis();
    editor.drag_axis(1920, 1080, 1, dx, 0);
    editor.end_axis();
    assert_eq!(positions(editor), [200., 280.]);
    assert_eq!(editor.unsaved_packages(), 0);
    assert!(!editor.world.modified);
    let scene = editor
        .world
        .geometry
        .as_mut()
        .ok_or("Lost geometry after rollback")?;
    assert_eq!(
        scene.components[0]
            .as_ref()
            .ok_or("Lost primary mesh")?
            .faces(),
        faces
    );
    scene.components.pop();
    let p = editor.world.partition.as_mut().ok_or("Lost test map")?;
    p.transforms.pop();
    p.actors.pop();
    editor.world.actors.pop();
    editor.select_actor(Some(0));
    Ok(())
}

/// Build a nested actor folder tag set with an independently configurable parent.
fn folder(id: u32, parent: u32, expanded: bool) -> FAssetData {
    let mut a = asset(
        &format!("/Game/__ExternalObjects__/Demo/Q/{id}"),
        "ActorFolder",
    );
    a.records.push(FAssetDataTagMap {
        object_path: format!("Folder{id}"),
        class_path: "/Script/Engine.ActorFolder".into(),
        tags: [
            ("FolderGuid".into(), format!("{id:08X}{:024X}", 0)),
            ("ParentFolderGuid".into(), format!("{parent:08X}{:024X}", 0)),
            ("FolderLabel".into(), format!("Folder{id}")),
            (
                "FolderInitiallyExpanded".into(),
                u8::from(expanded).to_string(),
            ),
            ("FolderIsDeleted".into(), "0".into()),
        ]
        .into(),
    });
    a
}

/// Toggle both headers and confirm that only siblings reorder, retaining their actor identities.
fn sort_outliner() -> Result<(), String> {
    use level_editor::EOutlinerColumn;
    use ue_core::FIntPoint as Point;
    let mut assets = vec![asset("/Game/Demo", "World"), folder(1, 0, true)];
    for (id, label, parent) in [(1, "Cube10", 0), (2, "Cube2", 0), (3, "Child", 2)] {
        let mut a = asset(
            &format!("/Game/__ExternalActors__/Demo/A/{id}"),
            "StaticMeshActor",
        );
        a.records.push(FAssetDataTagMap {
            object_path: format!("/Game/Demo.Demo:PersistentLevel.{label}"),
            class_path: "/Script/Engine.StaticMeshActor".into(),
            tags: [("ActorMetaData".into(), description(id, parent, 1))].into(),
        });
        assets.push(a);
    }
    let mut e = SLevelEditor::new("Tree".into());
    e.set_content(
        "Demo".into(),
        FAssetRegistry {
            assets,
            errors: vec![],
        },
        None,
    );
    e.execute(Action::Asset(0));
    let play = Action::Menu(SLevelEditor::PLAY_MENU);
    let toolbar = e.paint(1920, 1080, Point::default());
    let anchor = toolbar
        .anchor(play)
        .ok_or("Missing play toolbar in map session")?;
    assert_ne!(
        anchor,
        toolbar
            .anchor(Action::Menu(SLevelEditor::HELP_MENU))
            .ok_or("Missing Help menu")?
    );
    e.open_menu(SLevelEditor::PLAY_MENU, Some(anchor));
    let menu = e.paint(1920, 1080, Point::default());
    assert!(menu.anchor(Action::PlayLocation(true)).is_some());
    assert!(menu.anchor(Action::Shortcuts).is_none());
    e.execute(Action::PlayLocation(true));
    let start = e.play_start(1920, 1080).ok_or("Missing viewport start")?;
    assert_eq!(start.cam_position, e.view(1920, 1080).origin);
    let index = |name: &str| {
        e.world
            .actors
            .iter()
            .position(|a| a.label == name)
            .ok_or_else(|| format!("Missing {name}"))
    };
    let small = index("Cube2")?;
    let large = index("Cube10")?;
    let child = index("Child")?;
    e.select_actor(Some(small));
    e.execute(Action::ToggleSelectedHierarchyVisibility);
    assert_eq!(e.world.editor_visibility(child), Some(false));
    assert_eq!(e.world.editor_visibility(large), Some(true));
    e.execute(Action::ShowSelectedHierarchy);
    assert_eq!(e.world.editor_visibility(child), Some(true));
    e.click_viewport(Some(large), true, false);
    let eye = |i| level_editor::Item::Actor(i);
    let drag = e.change_eye(eye(small), None);
    assert_eq!(e.world.editor_visibility(large), Some(false));
    e.change_eye(eye(child), drag);
    assert_eq!(e.world.editor_visibility(child), Some(false));
    e.execute(Action::Undo);
    assert!(
        [small, large, child]
            .into_iter()
            .all(|i| e.world.editor_visibility(i) == Some(true))
    );
    assert!(!e.world.modified);
    e.select_actor(None);
    let canvas = |e: &SLevelEditor| e.paint(1920, 1080, Point { x: 0, y: 0 });
    let order = |e: &SLevelEditor| -> Result<Vec<usize>, String> {
        let ui = canvas(e);
        let mut rows = Vec::new();
        for id in [small, large, child] {
            let rect = ui.anchor(Action::Select(id)).ok_or("Actor not displayed")?;
            rows.push((rect.min.y, id));
        }
        rows.sort();
        Ok(rows.into_iter().map(|(_, id)| id).collect())
    };
    let label = Action::SortOutliner(EOutlinerColumn::Label);
    let ty = Action::SortOutliner(EOutlinerColumn::Type);
    let ui = canvas(&e);
    let bounds = ui.draw.bounds;
    let left = ui.anchor(label).ok_or("Missing label")?;
    let right = ui.anchor(ty).ok_or("Missing type")?;
    assert!((left.width() * 2 - right.width() * 5).abs() <= 4);
    let start = Point {
        x: right.min.x + 1,
        y: right.min.y,
    };
    let grip = ui.at(start).ok_or("Missing column grip")?;
    assert!(matches!(grip, Action::ResizeColumn(_)));
    let moved = Point {
        x: start.x - 30,
        ..start
    };
    e.begin_dock(bounds, start, grip);
    e.drag_dock(bounds, moved);
    assert_eq!(
        canvas(&e).anchor(ty).ok_or("Dragged type")?.width(),
        right.width() + 30
    );
    e.cancel_dock();
    assert_eq!(
        canvas(&e).anchor(ty).ok_or("Cancelled type")?.width(),
        right.width()
    );
    e.begin_dock(bounds, start, grip);
    e.end_dock(
        bounds,
        Point {
            x: bounds.max.x,
            ..start
        },
    );
    assert_eq!(canvas(&e).anchor(ty).ok_or("Clamped type")?.width(), 20);
    let click = |e: &mut SLevelEditor, column| -> Result<(), String> {
        let ui = canvas(e);
        let action = Action::SortOutliner(column);
        let header = ui.anchor(action).ok_or("Missing sortable column")?;
        assert!(
            ui.at(Point {
                x: header.min.x + header.width() / 2,
                y: header.min.y
            }) == Some(action)
        );
        e.execute(action);
        Ok(())
    };
    assert_eq!(
        order(&e).map_err(|e| format!("Initial sort: {e}"))?,
        [small, child, large]
    );
    click(&mut e, EOutlinerColumn::Label).map_err(|e| format!("Reverse: {e}"))?;
    assert_eq!(
        order(&e).map_err(|e| format!("Reversed sort: {e}"))?,
        [large, small, child]
    );
    click(&mut e, EOutlinerColumn::Label).map_err(|e| format!("Restore: {e}"))?;
    assert_eq!(
        order(&e).map_err(|e| format!("Restored sort: {e}"))?,
        [small, child, large]
    );
    click(&mut e, EOutlinerColumn::Type).map_err(|e| format!("Type: {e}"))?;
    assert_eq!(
        order(&e).map_err(|e| format!("Stable type sort: {e}"))?,
        [small, child, large]
    );
    let option = |e: &mut SLevelEditor, action| -> Result<(), String> {
        let settings = Action::Menu(31);
        let button = canvas(e)
            .anchor(settings)
            .ok_or("Missing Outliner settings")?;
        assert!(canvas(e).at(button.min) == Some(settings));
        e.execute(settings);
        let menu = canvas(e);
        let entry = menu.anchor(action).ok_or("Missing Outliner option")?;
        let collapse = menu
            .anchor(Action::ExpandHierarchy(false))
            .ok_or("Missing collapse command")?;
        let selected = menu
            .anchor(Action::SelectedOnly)
            .ok_or("Missing selection filter")?;
        assert_eq!(collapse.min.x, selected.min.x);
        assert!(collapse.max.y < selected.min.y);
        assert!(menu.at(entry.min) == Some(action));
        e.execute(action);
        Ok(())
    };
    option(&mut e, Action::ExpandHierarchy(false)).map_err(|e| format!("Collapse: {e}"))?;
    assert!(canvas(&e).anchor(Action::Select(small)).is_none());
    e.execute(Action::Collapse);
    assert!(canvas(&e).anchor(Action::Select(small)).is_none());
    option(&mut e, Action::ExpandHierarchy(true)).map_err(|e| format!("Expand: {e}"))?;
    assert_eq!(
        order(&e).map_err(|e| format!("Expanded: {e}"))?,
        [small, child, large]
    );
    e.execute(Action::Select(child));
    option(&mut e, Action::SelectedOnly).map_err(|e| format!("Only selected: {e}"))?;
    let filtered = canvas(&e);
    assert!(filtered.anchor(Action::Select(large)).is_none());
    assert!(filtered.anchor(Action::Select(small)).is_some());
    assert!(filtered.anchor(Action::Select(child)).is_some());
    e.execute(Action::SelectNone);
    assert!(canvas(&e).anchor(Action::Select(child)).is_none());
    option(&mut e, Action::SelectedOnly).map_err(|e| format!("All actors: {e}"))?;
    let query = |editor: &mut SLevelEditor, s: &str| {
        editor.execute(Action::ClearOutliner);
        for ch in s.chars() {
            editor.character(ch);
        }
        assert!(editor.search_key(13));
    };
    query(&mut e, "Child");
    assert_eq!(e.selected, Some(child));
    assert!(!e.view(1920, 1080).is_selected(small));
    query(&mut e, "Cube");
    let result = e.view(1920, 1080);
    assert!(result.is_selected(small) && result.is_selected(large) && !result.is_selected(child));
    query(&mut e, "");
    assert_eq!(
        e.view(1920, 1080).additional_selected,
        result.additional_selected
    );
    query(&mut e, "没有匹配");
    assert!(e.selected.is_none());
    Ok(())
}

/// Exercise native folder metadata, collapsed branches, filtering and descendant visibility.
fn folders() -> Result<(), String> {
    use ue_core::FIntPoint as Point;
    assert!(
        UWorldPartition::load(&[folder(1, 2, true), folder(2, 1, false)], "/Game/Demo").is_err()
    );
    assert!(
        UWorldPartition::load(&[folder(1, 0, true), folder(1, 0, false)], "/Game/Demo").is_err()
    );
    let mut a = asset("/Game/__ExternalActors__/Demo/A/One", "StaticMeshActor");
    a.records.push(FAssetDataTagMap {
        object_path: "/Game/Demo.Demo:PersistentLevel.TestCube".into(),
        class_path: "/Script/Engine.StaticMeshActor".into(),
        tags: [("ActorMetaData".into(), description(9, 0, 2))].into(),
    });
    let mut editor = SLevelEditor::new("Test".into());
    editor.set_content(
        "Demo".into(),
        FAssetRegistry {
            assets: vec![
                asset("/Game/Demo", "World"),
                a,
                folder(2, 1, true),
                folder(1, 0, false),
            ],
            errors: vec![],
        },
        None,
    );
    editor.execute(Action::Asset(0));
    let rect = editor
        .panel(1920, 1080, level_editor::Panel::Outliner)
        .ok_or("Missing folder panel")?;
    let hit = |e: &SLevelEditor, x, row| {
        let p = Point {
            x: rect.min.x + x,
            y: rect.min.y + 117 + 21 * row,
        };
        e.paint(1920, 1080, p).at(p)
    };
    assert!(hit(&editor, 120, 2).is_none());
    let open = hit(&editor, 98, 0).ok_or("Missing folder toggle")?;
    assert!(matches!(open, Action::Branch(_)));
    let body = hit(&editor, 120, 0).ok_or("Missing folder label")?;
    assert!(matches!(body, Action::SelectFolder(_)));
    editor.execute(body);
    assert!(hit(&editor, 120, 2).is_none());
    assert!(editor.double_click_outliner(body));
    assert!(hit(&editor, 120, 2) == Some(Action::Select(0)));
    let visibility = hit(&editor, 16, 0).ok_or("Missing folder eye")?;
    let dirty = editor.unsaved_packages();
    editor.execute(visibility);
    assert_eq!(editor.world.editor_visibility(0), Some(false));
    assert!(editor.world.actors[0].visible);
    editor.execute(Action::Undo);
    assert_eq!(editor.world.editor_visibility(0), Some(true));
    editor.execute(Action::Redo);
    assert_eq!(editor.world.editor_visibility(0), Some(false));
    editor.execute(visibility);
    assert_eq!(editor.unsaved_packages(), dirty);
    assert_eq!(editor.world.editor_visibility(0), Some(true));
    assert!(editor.world.actors[0].visible);
    editor.click_expander(open, true, false);
    editor.execute(open);
    assert!(hit(&editor, 120, 2).is_none());
    editor.execute(open);
    editor.click_expander(open, true, false);
    assert!(hit(&editor, 120, 2) == Some(Action::Select(0)));
    editor.execute(open);
    editor.execute(Action::OutlinerSearch);
    for ch in "TestCube".chars() {
        editor.character(ch);
    }
    assert!(hit(&editor, 120, 2) == Some(Action::Select(0)));
    assert!(editor.search_key(13));
    assert_eq!(editor.selected, Some(0));
    editor.execute(Action::ClearOutliner);
    assert!(hit(&editor, 120, 2) == Some(Action::Select(0)));
    check_folder_edit(&mut editor).map_err(|e| format!("Folder history: {e}"))
}

/// Check that grouping, naming and restoring keep stable folder and actor identities.
fn check_folder_edit(editor: &mut SLevelEditor) -> Result<(), String> {
    let parent = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing test partition")?
        .actors[0]
        .folder;
    editor.execute(Action::CreateFolder);
    let p = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing grouped actors")?;
    let guid = p.actors[0].folder;
    assert_ne!(guid, parent);
    assert_eq!(p.folders[&guid].parent, parent);
    let original = p.folders[&guid].label.clone();
    assert_eq!(editor.unsaved_packages(), 2);
    editor.character('/');
    assert!(editor.search_key(13));
    assert!(editor.editing(Action::OutlinerName));
    let frame = editor.paint(1920, 1080, ue_core::FIntPoint::default());
    let error = slate_core::app_style::FAppStyle::brush("ErrorReporting.Box");
    assert_eq!(frame.draw.elements.iter().filter(|(_, element)|
        matches!(element, slate_core::FSlateDrawElement::Brush(rect, brush, _) if Some(*brush) == error && rect.max.x <= 1920)).count(), 2);
    assert!(editor.search_key(8));
    assert!(editor.search_key(13));
    assert!(editor.editing(Action::OutlinerName));
    for c in "Columns".chars() {
        editor.character(c);
    }
    assert!(editor.search_key(13));
    let check = |e: &SLevelEditor, label: &str| -> Result<(), String> {
        let p = e
            .world
            .partition
            .as_ref()
            .ok_or("Missing folder partition")?;
        assert_eq!(p.actors[0].folder, guid);
        assert_eq!(p.folders[&guid].label, label);
        Ok(())
    };
    check(editor, "Columns")?;
    editor.execute(Action::Undo);
    check(editor, &original)?;
    editor.execute(Action::Undo);
    let p = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing restored actors")?;
    assert_eq!(p.actors[0].folder, parent);
    assert!(!p.folders.contains_key(&guid));
    assert_eq!(editor.unsaved_packages(), 0);
    editor.execute(Action::Redo);
    editor.execute(Action::Redo);
    check(editor, "Columns")?;
    editor.execute(Action::SelectFolder(guid));
    editor.execute(Action::CreateFolder);
    assert!(editor.search_key(27));
    let p = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing nested folders")?;
    assert!(p.folders.values().any(|f| f.parent == guid));
    Ok(())
}
