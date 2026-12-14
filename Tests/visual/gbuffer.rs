use ue_engine::{ESceneTextureId as Channel, FSceneView, UWorld, material_input, mesh};

/// Place two constant-material triangles at distinct distances from the editor camera.
fn scene() -> Result<UWorld, String> {
    let mut world = UWorld::default();
    let mut components = Vec::new();
    for (name, y, color) in [("Near", 0., [0.25, 0.5, 1.]), ("Far", 100., [1., 0., 0.])] {
        world.spawn_box(name, [0., y, 0.], [120., 1., 120.]);
        let description = mesh::FMeshDescription {
            positions: vec![[-60., y, -60.], [60., y, -60.], [0., y, 60.]],
            triangles: vec![[0, 1, 2]],
            normals: vec![],
            materials: vec![],
            uv0: vec![],
        };
        let transform = ue_core::transform::FTransform {
            translation: [0.; 3],
            rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
            scale: [1.; 3],
        };
        let mut shape = mesh::FStaticMeshInstance::source(name.into(), &description, transform)
            .map_err(|e| format!("Build {name} triangle: {e}"))?;
        shape.surface = Some(Ok(material_input::FMaterialResource {
            sky_terms: 0,
            program: None,
            inputs: material_input::FMaterialInputs {
                base_color: color,
                metallic: 0.25,
                specular: 0.5,
                roughness: 0.75,
            },
        }));
        components.push(Some(shape));
    }
    world.geometry = Some(mesh::FStaticMeshScene {
        mode: mesh::EMeshView::Source,
        components,
        unresolved: vec![],
    });
    Ok(world)
}

/// Verify depth ownership, attachment format conversions and channel selection on the adapter.
pub fn run(renderer: &mut renderer::FSceneRenderer, camera: &FSceneView) -> Result<(), String> {
    let mut world = scene().map_err(|e| format!("GBuffer test world: {e}"))?;
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    let mut slate = vec![0; 64 * 64 * 4];
    slate[..4].copy_from_slice(&[9, 19, 29, 255]);
    for (channel, rgb) in [
        (Channel::WorldNormal, [128u8, 0, 128]),
        (Channel::Metallic, [137; 3]),
        (Channel::Specular, [188; 3]),
        (Channel::Roughness, [225; 3]),
        (Channel::BaseColor, [137, 188, 255]),
        (Channel::BaseColor, [255, 0, 0]),
    ] {
        if rgb == [255, 0, 0] {
            world.actors[0].visible = false;
        }
        view.buffer = channel;
        let mut timing = renderer::FRenderTimings::default();
        let frame = renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                (64, 64),
                &slate,
                true,
                &mut timing,
            )
            .map_err(|e| format!("Render GBuffer {channel:?}: {e}"))?
            .ok_or("Missing GBuffer readback")?;
        assert_eq!(
            timing.gbuffer_triangles,
            1 + usize::from(world.actors[0].visible)
        );
        assert_eq!(&frame[..4], &[9, 19, 29, 255]);
        let i = 4 * (32 * 64 + 32);
        let sample = [frame[i + 2], frame[i + 1], frame[i]];
        if sample.into_iter().zip(rgb).any(|(a, b)| a.abs_diff(b) > 1) {
            return Err(format!("{channel:?}: expected {rgb:?}, read {sample:?}"));
        }
    }
    let mut dynamic = view.clone();
    dynamic.preview_program = Some(std::sync::Arc::new(
        ue_engine::material_compiler::FMaterialProgram {
            instructions: vec![[0., 0.1, 0.3, 0.5]],
            ..Default::default()
        },
    ));
    let mut timing = renderer::FRenderTimings::default();
    renderer
        .render_timed(&[dynamic], &world, (64, 64), &slate, false, &mut timing)
        .map_err(|e| format!("Switch to programmable material: {e}"))?;
    assert_eq!(timing.gbuffer_triangles, 0);
    Ok(())
}
