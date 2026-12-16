#[path = "material_coverage.rs"]
mod coverage;
#[path = "directional_shadows.rs"]
mod directional_shadows;
#[path = "view_family.rs"]
mod family;
#[path = "local_lights.rs"]
mod local_lights;
#[path = "lumen_reflections.rs"]
mod lumen_reflections;
#[path = "material_shader.rs"]
mod material_shader;
#[path = "static_mesh.rs"]
mod static_mesh;
use ue_engine::{ESceneTextureId as Channel, FSceneView, UWorld, material_input, mesh};

/// Place two constant-material triangles at distinct distances from the editor camera.
fn scene() -> Result<UWorld, String> {
    scene_with_basis(None, None)
}

/// Supply explicit imported tangent axes for normal-map readback.
fn scene_with_basis(
    basis: Option<[f32; 4]>,
    normals: Option<mesh::Triangle>,
) -> Result<UWorld, String> {
    let mut world = UWorld::default();
    let mut components = Vec::new();
    for (name, y, color) in [("Near", 0., [0.25, 0.5, 1.]), ("Far", 100., [1., 0., 0.])] {
        world.spawn_box(name, [0., y, 0.], [120., 1., 120.]);
        let description = mesh::FMeshDescription {
            colors: Vec::new(),
            positions: vec![[-60., y, -60.], [60., y, -60.], [0., y, 60.]],
            triangles: vec![[0, 1, 2]],
            normals: normals.into_iter().collect(),
            tangents: basis.map(|t| vec![[t; 3]]).unwrap_or_default(),
            materials: vec![],
            polygon_groups: vec![],
            extra_uvs: Vec::new(),
            uv0: vec![[[0.125, 0.25]; 3]],
        };
        let transform = ue_core::transform::FTransform {
            translation: [0.; 3],
            rotation: ue_core::transform::FQuat::from_rotator([0.; 3]),
            scale: [1.; 3],
        };
        let mut shape = mesh::FStaticMeshInstance::source(name.into(), &description, transform)
            .map_err(|e| format!("Build {name} triangle: {e}"))?;
        shape.surface = Some(Ok(material_input::FMaterialResource {
            two_sided: false,
            sky_terms: 0,
            cast_ray_traced_shadows: true,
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

/// Keep depth-tested and occluded outlines in the deferred pass during selection changes.
fn selection(renderer: &mut renderer::FSceneRenderer, camera: &FSceneView) -> Result<(), String> {
    let mut world = scene().map_err(|e| format!("Selection fixture: {e}"))?;
    world.partition = Some(Default::default());
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::Lit;
    view.post_process.lumen_gi = false;
    view.grid = false;
    view.origin = [0., -200., 0.];
    view.focal = 80.;
    let mut samples = Vec::new();
    for selected in [None, Some(0), Some(1), None] {
        view.selected = selected;
        let mut stats = renderer::FRenderTimings::default();
        let image = renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                (64, 64),
                &[0; 64 * 64 * 4],
                true,
                &mut stats,
            )
            .map_err(|e| format!("Render selection {selected:?}: {e}"))?
            .ok_or("Missing outline readback")?;
        if !stats.deferred || stats.gbuffer_triangles != 2 {
            return Err(format!(
                "Selection {selected:?} changed base pass: {:?}",
                stats.base_pass_fallback
            ));
        }
        let reds = image
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[2])
            .collect::<Vec<_>>();
        samples.push(reds);
    }
    let peak = |i: usize| samples[i].iter().copied().max().unwrap_or_default();
    let center = 32 * 64 + 32;
    if samples[0] != samples[3]
        || peak(1) <= peak(2)
        || peak(2) <= peak(0)
        || samples[1][center] != samples[0][center]
    {
        return Err(format!(
            "Unexpected selection visibility {:?}, center {}",
            [peak(0), peak(1), peak(2), peak(3)],
            samples[1][center]
        ));
    }
    Ok(())
}

/// Verify depth ownership, attachment format conversions and channel selection on the adapter.
pub fn run(renderer: &mut renderer::FSceneRenderer, camera: &FSceneView) -> Result<(), String> {
    // Isolate material, transmission and light comparisons from frame-dependent exposure.
    let mut fixed = camera.clone();
    fixed.post_process.auto_exposure_min_brightness = 1.;
    fixed.post_process.auto_exposure_max_brightness = 1.;
    // Keep neighboring emitters out of single-pixel material and light assertions.
    fixed.post_process.bloom_intensity = 0.;
    let camera = &fixed;
    lumen_reflections::run(renderer, camera).map_err(|e| format!("Screen reflections: {e}"))?;
    selection(renderer, camera).map_err(|e| format!("Deferred outline: {e}"))?;
    local_lights::run(renderer, camera).map_err(|e| format!("Local lights: {e}"))?;
    directional_shadows::run(renderer, camera).map_err(|e| format!("Directional shadows: {e}"))?;
    coverage::run(renderer, camera).map_err(|e| format!("Material coverage: {e}"))?;
    static_mesh::run(renderer, camera).map_err(|e| format!("Static mesh sections: {e}"))?;
    material_shader::run(renderer, camera).map_err(|e| format!("Generated materials: {e}"))?;
    material_shader::smooth(renderer, camera).map_err(|e| format!("Smooth normals: {e}"))?;
    material_shader::tangent(renderer, camera).map_err(|e| format!("Tangent normals: {e}"))?;
    let mut world = scene().map_err(|e| format!("GBuffer test world: {e}"))?;
    family::run(renderer, &world, camera).map_err(|e| format!("View family: {e}"))?;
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
    textured(renderer, &mut world, &mut view, &slate)
        .map_err(|e| format!("Textured GBuffer: {e}"))?;
    view.buffer = Channel::WorldNormal;
    let mut fallback = renderer::FRenderTimings::default();
    renderer
        .render_timed(
            std::slice::from_ref(&view),
            &world,
            (64, 64),
            &slate,
            false,
            &mut fallback,
        )
        .map_err(|e| format!("Programmable normal: {e}"))?;
    assert_eq!(fallback.gbuffer_triangles, 0);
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

/// Test independent UV transforms, sRGB filtering, color tint and linear mask channel routing.
fn textured(
    renderer: &mut renderer::FSceneRenderer,
    world: &mut UWorld,
    view: &mut FSceneView,
    slate: &[u8],
) -> Result<(), String> {
    use ue_engine::material_compiler::FMaterialProgram;
    let mut program = FMaterialProgram::default();
    let color = program
        .append_texture(
            2,
            2,
            &[
                [64, 128, 255, 0],
                [0, 255, 0, 255],
                [0, 0, 255, 255],
                [255, 0, 0, 255],
            ],
            true,
        )
        .map_err(|e| format!("Color texture: {e}"))?;
    let mask = program
        .append_texture(2, 2, &[[0; 4], [192, 32, 64, 128], [0; 4], [0; 4]], false)
        .map_err(|e| format!("Mask texture: {e}"))?;
    program.instructions = vec![
        [12., 2., 1., 0.],
        [11., 0., 0., color as f32],
        [0., 0.5, 1., 1.],
        [6., 1., 2., 0.],
        [0., -0.5, 0., 0.],
        [4., 0., 4., 0.],
        [11., 5., 3., mask as f32],
        [11., 5., 4., mask as f32],
    ];
    program.normal_output = Some(1);
    program.color = 3;
    program.metallic_output = Some(6);
    program.roughness_output = Some(7);
    program.specular = 0.25;
    world.actors[0].visible = true;
    let surface = world
        .geometry
        .as_mut()
        .and_then(|s| s.components.first_mut())
        .and_then(Option::as_mut)
        .and_then(|m| m.surface.as_mut())
        .ok_or("No test surface")?
        .as_mut()
        .map_err(|e| format!("Material: {e}"))?;
    surface.program = Some(std::sync::Arc::new(program));
    for (channel, expected) in [
        (Channel::BaseColor, [188_u8, 128, 64]),
        (Channel::Metallic, [225; 3]),
        (Channel::Roughness, [188; 3]),
        (Channel::Specular, [137; 3]),
    ] {
        view.buffer = channel;
        let mut timing = renderer::FRenderTimings::default();
        let frame = renderer
            .render_timed(
                std::slice::from_ref(view),
                world,
                (64, 64),
                slate,
                true,
                &mut timing,
            )
            .map_err(|e| format!("Draw {channel:?}: {e}"))?
            .ok_or("No textured readback")?;
        let i = 4 * (32 * 64 + 32);
        let rgb = [frame[i + 2], frame[i + 1], frame[i]];
        if timing.gbuffer_triangles != 2 || rgb.iter().zip(expected).any(|(a, b)| a.abs_diff(b) > 1)
        {
            return Err(format!(
                "Hardware {channel:?}: read {rgb:?}, expected {expected:?}, triangles {}",
                timing.gbuffer_triangles
            ));
        }
    }
    Ok(())
}
