use ue_core::transform::{FQuat, FTransform};
use ue_engine::static_material::FStaticMaterial;
use ue_engine::{ESceneTextureId, FSceneView, UWorld, material_input, mesh};

/// Build one actor with noncontiguous triangle groups and an overridden imported slot.
fn scene() -> Result<UWorld, String> {
    let mut world = UWorld::default();
    world.spawn_box("Two materials", [0.; 3], [120., 1., 120.]);
    let description = mesh::FMeshDescription {
        colors: Vec::new(),
        positions: vec![
            [-60., 0., -60.],
            [0., 0., -60.],
            [0., 0., 60.],
            [-60., 0., 60.],
            [60., 0., -60.],
            [60., 0., 60.],
        ],
        triangles: vec![[0, 1, 2], [1, 4, 5], [0, 2, 3], [1, 5, 2]],
        polygon_groups: vec![1, 0, 1, 0],
        materials: vec!["ImportedRight".into(), "ImportedLeft".into()],
        normals: vec![],
        tangents: Vec::new(),
        extra_uvs: Vec::new(),
        uv0: vec![],
    };
    let pose = FTransform {
        translation: [0.; 3],
        rotation: FQuat::from_rotator([0.; 3]),
        scale: [1.; 3],
    };
    let mut shape = mesh::FStaticMeshInstance::source("Plane".into(), &description, pose)
        .map_err(|e| format!("Make plane: {e}"))?;
    let slots = ["Left", "Right"].map(|name| FStaticMaterial {
        name: format!("Renamed{name}"),
        imported_name: format!("Imported{name}"),
        interface: Some(format!("/Game/{name}")),
    });
    shape
        .bind_sections(
            &slots,
            &[None, Some("/Game/Override".into())],
            None,
            |path| {
                let base_color = match path {
                    "/Game/Left" => [1., 0., 0.],
                    "/Game/Override" => [0., 1., 0.],
                    _ => return Err(format!("Wrong material {path}")),
                };
                Ok(material_input::FMaterialResource {
                    two_sided: false,
                    sky_terms: 0,
                    cast_ray_traced_shadows: true,
                    program: None,
                    inputs: material_input::FMaterialInputs {
                        base_color,
                        metallic: 0.,
                        roughness: 0.5,
                        specular: 0.5,
                    },
                })
            },
        )
        .map_err(|e| format!("Bind test slots: {e}"))?;
    if shape.sections().len() != 2
        || shape.sections()[0].triangles() != [1, 3]
        || shape.sections()[1].triangles() != [0, 2]
    {
        return Err("Incorrect polygon group membership".into());
    }
    for batch in shape.batches(false) {
        if batch.geometry().bytes().len() != batch.layout().0 * 16 {
            return Err("Section layout mismatch".into());
        }
    }
    let mut moved = pose;
    moved.translation[0] = 25.;
    shape
        .transform(pose, moved)
        .map_err(|e| format!("Offset test mesh: {e}"))?;
    for batch in shape.batches(false) {
        batch.geometry();
    }
    shape
        .transform(moved, pose)
        .map_err(|e| format!("Restore test mesh: {e}"))?;
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Source,
        components: vec![Some(shape)],
        unresolved: vec![],
    });
    Ok(world)
}

/// Verify both draw paths retain the two surfaces while culling and selection stay actor-based.
pub fn run(renderer: &mut renderer::FSceneRenderer, camera: &FSceneView) -> Result<(), String> {
    let mut world = scene().map_err(|e| format!("Build multi-section test: {e}"))?;
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    view.buffer = ESceneTextureId::BaseColor;
    let slate = vec![0; 64 * 64 * 4];
    let mut history = level_editor::UTransBuffer::default();
    let mut restored = scene().map_err(|e| format!("Prepare replay: {e}"))?;
    history
        .set_material(
            &mut world,
            &[0],
            level_editor::EMaterialTarget::Matching(1),
            None,
            None,
            |path| {
                if path != "/Game/Right" {
                    return Err(format!("Wrong reset target {path}"));
                }
                Ok(material_input::FMaterialResource {
                    two_sided: false,
                    sky_terms: 0,
                    cast_ray_traced_shadows: true,
                    program: None,
                    inputs: material_input::FMaterialInputs {
                        base_color: [0., 0., 1.],
                        metallic: 0.,
                        specular: 0.5,
                        roughness: 0.5,
                    },
                })
            },
        )
        .map_err(|e| format!("Reset slot: {e}"))?;
    if history.unsaved_packages() != 1 {
        return Err("Reset did not mark actor dirty".into());
    }
    history
        .restore_materials(
            restored
                .geometry
                .as_mut()
                .ok_or("Missing replay geometry")?,
        )
        .map_err(|e| format!("Replay reset: {e}"))?;
    world.geometry = restored.geometry;
    if history
        .set_material(
            &mut world,
            &[0],
            level_editor::EMaterialTarget::Matching(1),
            Some("/Game/Invalid"),
            None,
            |_| Err("Invalid graph".into()),
        )
        .is_ok()
    {
        return Err("Invalid assignment committed".into());
    }
    for (hardware, redo) in [
        (false, None),
        (true, Some(false)),
        (true, Some(true)),
        (false, Some(false)),
    ] {
        if let Some(direction) = redo {
            history
                .apply(&mut world, direction)
                .map_err(|e| format!("Undo material: {e}"))?;
        }
        let reset = redo != Some(false);
        if world.modified != reset {
            return Err("Material history did not restore dirty state".into());
        }
        renderer.set_hardware_visualization(hardware);
        let mut timing = renderer::FRenderTimings::default();
        let image = renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                (64, 64),
                &slate,
                true,
                &mut timing,
            )
            .map_err(|e| format!("Render sections: {e}"))?
            .ok_or("No section readback")?;
        let pixel = |x: usize| {
            let offset = 4 * (32 * 64 + x);
            [image[offset + 2], image[offset + 1], image[offset]]
        };
        let mut colors = [pixel(20), pixel(44)];
        colors.sort_unstable();
        if colors != [if reset { [0, 0, 255] } else { [0, 255, 0] }, [255, 0, 0]]
            || timing.gbuffer_triangles != if hardware { 4 } else { 0 }
        {
            return Err(format!(
                "Section colors {colors:?}, hardware {hardware}, triangles {}",
                timing.gbuffer_triangles
            ));
        }
    }
    let mut reads = 0;
    history
        .set_material(
            &mut world,
            &[0],
            level_editor::EMaterialTarget::All,
            Some("/Game/Joined"),
            None,
            |_| {
                reads += 1;
                Ok(material_input::FMaterialResource {
                    two_sided: false,
                    sky_terms: 0,
                    cast_ray_traced_shadows: true,
                    program: None,
                    inputs: material_input::FMaterialInputs {
                        base_color: [1., 1., 0.],
                        metallic: 0.,
                        roughness: 0.5,
                        specular: 0.5,
                    },
                })
            },
        )
        .map_err(|e| format!("All-slot drop: {e}"))?;
    let count = |w: &UWorld| {
        w.geometry
            .as_ref()
            .and_then(|s| s.components[0].as_ref())
            .map(|s| s.batches(false).len())
    };
    if count(&world) != Some(1) || history.unsaved_packages() != 1 || reads != 1 {
        return Err("Failed to merge slot draws".into());
    }
    for (x, slot) in [(20, 0), (44, 1)] {
        let point = ue_core::FIntPoint { x, y: 32 };
        let hit = view.material_hit(&world, point);
        if hit != Some((0, slot)) {
            return Err(format!("Expected slot {slot} at {x}, found {hit:?}"));
        }
    }
    history
        .apply(&mut world, false)
        .map_err(|e| format!("Undo all-slot drop: {e}"))?;
    if count(&world) != Some(2) || history.unsaved_packages() != 0 {
        return Err("Partial undo after all-slot drop".into());
    }
    renderer.set_hardware_visualization(true);
    Ok(())
}
