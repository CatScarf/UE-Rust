use asset_registry::{FAssetData, FAssetDataTagMap, FAssetRegistry};
use level_editor::{Action, SLevelEditor};
use ue_engine::partition::{FWorldPartitionActorDesc, UWorldPartition};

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

/// Check hierarchy composition, failed references and editor state restoration.
pub fn run() -> Result<(), String> {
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
            assets: vec![external, asset("/Game/Demo", "World")],
            errors: vec![],
        },
        None,
    );
    editor.execute(Action::Spawn(1));
    let saved = editor.selected;
    editor.execute(Action::Asset(0));
    assert_eq!(editor.world.actors.len(), 1);
    assert_eq!(editor.world.actors[0].location, [100., 200., 40.]);
    let button = ue_core::FIntPoint { x: 225, y: 122 };
    for (x, action) in [
        (258, Action::Collision),
        (293, Action::SourceMesh),
        (385, Action::Menu(11)),
    ] {
        let p = ue_core::FIntPoint { x, y: 122 };
        assert!(editor.paint(1920, 1080, p).at(p) == Some(action));
    }
    assert!(editor.paint(1920, 1080, button).at(button) == Some(Action::SwitchBounds));
    editor.execute(Action::SwitchBounds);
    assert_eq!(editor.world.actors[0].location, [100., 200., 60.]);
    editor.execute(Action::SwitchBounds);
    editor.execute(Action::Select(0));
    editor.execute(Action::FrameSelection);
    let view = editor.view(1920, 1080);
    let pixel = view
        .project([100., 200., 40.])
        .ok_or("Missing actor projection")?;
    assert_eq!(view.pick(&editor.world, pixel), Some(0));
    editor.execute(Action::Move(0, 20));
    editor.execute(Action::Remove);
    assert_eq!(editor.world.actors[0].location, [100., 200., 40.]);
    editor.execute(Action::Toggle(0));
    assert_eq!(view.pick(&editor.world, pixel), None);
    collision(&mut editor).map_err(|e| format!("Collision view failed: {e}"))?;
    editor.execute(Action::ReturnToLevel);
    assert_eq!(editor.selected, saved);
    assert_eq!(editor.world.actors.len(), 3);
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
    };
    let transform = editor
        .world
        .partition
        .as_ref()
        .ok_or("Missing partition")?
        .transforms[0];
    let mesh = FStaticMeshInstance::build("/Game/Local".into(), &body, transform)
        .map_err(|e| format!("Build failed: {e}"))?;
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
    editor.orbit(81, 64);
    let top = editor.view(1920, 1080);
    let pixel = top
        .project([100., 200., 10.])
        .ok_or("Parallel mesh center hidden")?;
    assert_eq!(top.pick(&editor.world, pixel), Some(0));
    editor.execute(Action::Collision);
    assert!(editor.world.geometry.is_none());
    assert_eq!(editor.world.actors[0].location, [100., 200., 40.]);
    Ok(())
}
