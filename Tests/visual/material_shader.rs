use super::{Channel, FSceneView};
use ue_engine::material_compiler::FMaterialProgram;

/// Exercise the material compiler with two projection axes, normal weights and a varying world tint.
pub(super) fn run(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
) -> Result<(), String> {
    let mut world = super::scene().map_err(|e| format!("Build material scene: {e}"))?;
    let mut program = FMaterialProgram::default();
    let texture = program
        .append_texture(
            2,
            2,
            &[
                [0, 0, 255, 255],
                [0, 255, 0, 255],
                [255, 0, 0, 255],
                [0, 255, 255, 255],
            ],
            false,
        )
        .map_err(|e| format!("Projection texture: {e}"))? as f32;
    let mask = program
        .append_texture(1, 1, &[[0, 0, 0, 128]], false)
        .map_err(|e| format!("Opacity channel: {e}"))? as f32;
    let normal = program
        .append_texture(1, 1, &[[0, 128, 128, 255]], false)
        .map_err(|e| format!("Normal map: {e}"))? as f32;
    program.instructions = vec![
        [1., 0., 0., 0.],
        [0., 80., 80., 80.],
        [7., 0., 1., 0.],
        [3., 2., 0., 2.],
        [0., 0.25, 0.25, 0.25],
        [4., 3., 4., 0.],
        [11., 5., 0., texture],
        [3., 2., 1., 2.],
        [11., 7., 0., texture],
        [2., 0., 0., 0.],
        [8., 9., 0., 0.],
        [3., 10., 1., 1.],
        [10., 8., 6., 11.],
        [9., 12., 0., 0.],
        [11., 5., 4., mask],
        [6., 13., 14., 0.],
        [14., 5., 0., normal],
    ];
    program.color = 15;
    program.normal_output = Some(16);
    program.world_space_normal = true;
    program.metallic_output = Some(6);
    program.specular = 0.25;
    program.roughness_output = Some(14);
    let surface = world
        .geometry
        .as_mut()
        .and_then(|s| s.components.first_mut())
        .and_then(Option::as_mut)
        .and_then(|mesh| mesh.surface.as_mut())
        .ok_or("Missing triangle surface")?
        .as_mut()
        .map_err(|e| format!("Invalid surface: {e}"))?;
    surface.program = Some(std::sync::Arc::new(program));
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    view.buffer = Channel::BaseColor;
    let slate = [0; 64 * 64 * 4];
    view.center = [32.5, 32.5];
    view.focal = 1200.;
    for offset in [0_i32, 5, -5] {
        view.origin[0] = offset as f32;
        let mut stats = renderer::FRenderTimings::default();
        let image = renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                (64, 64),
                &slate,
                true,
                &mut stats,
            )
            .map_err(|e| format!("Projected grid at {offset}: {e}"))?
            .ok_or("Missing grid readback")?;
        if stats.gbuffer_views != 1 || stats.gbuffer_triangles != 2 {
            return Err("Material avoided raster path".into());
        }
        for (x, rgb) in [(0, [188u8, 0, 0]), (20, [137, 137, 0])] {
            let start = 4 * (32 * 64 + (32 + x - offset) as usize);
            let actual = [image[start + 2], image[start + 1], image[start]];
            if actual.iter().zip(rgb).any(|(a, b)| a.abs_diff(b) > 1) {
                return Err(format!(
                    "Translated world x={x} camera={offset}: {actual:?} expected {rgb:?}"
                ));
            }
        }
    }
    view.origin[0] = 0.;
    for (channel, expected) in [
        (Channel::WorldNormal, [128u8, 128, 255]),
        (Channel::Metallic, [255; 3]),
        (Channel::Specular, [137; 3]),
        (Channel::Roughness, [188; 3]),
    ] {
        view.buffer = channel;
        let mut stats = renderer::FRenderTimings::default();
        let pixels = renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                (64, 64),
                &slate,
                true,
                &mut stats,
            )
            .map_err(|e| format!("Raster {channel:?}: {e}"))?
            .ok_or("No material channel")?;
        let i = 4 * (32 * 64 + 32);
        let actual = [pixels[i + 2], pixels[i + 1], pixels[i]];
        if stats.gbuffer_views != 1 || actual.iter().zip(expected).any(|(a, b)| a.abs_diff(b) > 1) {
            return Err(format!(
                "Graph {channel:?}: {actual:?}, expected {expected:?}, views={}",
                stats.gbuffer_views
            ));
        }
    }
    eprintln!(
        "World projection: three camera positions, three textures, world normal and packed surface properties passed"
    );
    Ok(())
}

/// Require per-pixel normalization at a point where three distinct corner normals interpolate.
pub(super) fn smooth(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
) -> Result<(), String> {
    let world = super::scene_with_basis(
        None,
        Some([[-0.8, -0.6, 0.], [0.8, -0.6, 0.], [0., -1., 0.]]),
    )
    .map_err(|e| format!("Smooth triangle: {e}"))?;
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    view.buffer = Channel::WorldNormal;
    view.center = [32.5, 32.5];
    let mut stats = renderer::FRenderTimings::default();
    let pixels = renderer
        .render_timed(
            &[view],
            &world,
            (64, 64),
            &[0; 64 * 64 * 4],
            true,
            &mut stats,
        )
        .map_err(|e| format!("Draw smooth normals: {e}"))?
        .ok_or("Missing smooth readback")?;
    let i = 4 * (32 * 64 + 32);
    let rgb = [pixels[i + 2], pixels[i + 1], pixels[i]];
    if stats.gbuffer_triangles != 2
        || rgb
            .iter()
            .zip([128, 0, 128])
            .any(|(x, y)| x.abs_diff(y) > 1)
    {
        return Err(format!(
            "Interpolated center: {rgb:?}, triangles {}",
            stats.gbuffer_triangles
        ));
    }
    Ok(())
}

/// Compare the native tangent transform against mirrored and reversed UV bases.
pub(super) fn tangent(
    renderer: &mut renderer::FSceneRenderer,
    camera: &FSceneView,
) -> Result<(), String> {
    use ue_core::transform::{FQuat, FTransform};
    let mut view = camera.clone();
    view.mode = ue_engine::EViewModeIndex::VisualizeBuffer;
    view.buffer = Channel::WorldNormal;
    let mut program = FMaterialProgram::default();
    let texture = program
        .append_texture(1, 1, &[[128, 255, 128, 255]], false)
        .map_err(|e| format!("Import normal map: {e}"))?;
    program.instructions = vec![
        [1., 0., 0., 0.],
        [13., 0., 0., 0.],
        [7., 0., 1., 0.],
        [14., 2., 0., texture as f32],
    ];
    program.normal_output = Some(3);
    program.world_space_normal = false;
    let program = std::sync::Arc::new(program);
    for (sign, mirror, blue) in [(1., 1., 255u8), (-1., 1., 0), (1., -1., 255)] {
        let mut world = super::scene_with_basis(Some([1., 0., 0., sign]), Some([[0., -1., 0.]; 3]))
            .map_err(|e| format!("Create triangle basis: {e}"))?;
        let mesh = world
            .geometry
            .as_mut()
            .and_then(|s| s.components.first_mut())
            .and_then(Option::as_mut)
            .ok_or("Missing tangent mesh")?;
        let pose = FTransform {
            rotation: FQuat::from_rotator([0.; 3]),
            translation: [0.; 3],
            scale: [1.; 3],
        };
        mesh.transform(
            pose,
            FTransform {
                scale: [mirror, 1., 1.],
                ..pose
            },
        )
        .map_err(|e| format!("Reflect tangent axes: {e}"))?;
        let basis = mesh.tangent_frame(0).ok_or("Lost transformed basis")?;
        assert_eq!(basis[0][3], sign * mirror as f32);
        mesh.surface
            .as_mut()
            .ok_or("Missing surface")?
            .as_mut()
            .map_err(|e| format!("Read surface: {e}"))?
            .program = Some(program.clone());
        let mut stats = renderer::FRenderTimings::default();
        let pixels = renderer
            .render_timed(
                std::slice::from_ref(&view),
                &world,
                (64, 64),
                &[0; 64 * 64 * 4],
                true,
                &mut stats,
            )
            .map_err(|e| format!("Draw tangent frame: {e}"))?
            .ok_or("Missing tangent readback")?;
        let i = 4 * (32 * 64 + 32);
        let rgb = [pixels[i + 2], pixels[i + 1], pixels[i]];
        if stats.gbuffer_triangles != 2
            || rgb
                .iter()
                .zip([128, 128, blue])
                .any(|(x, y)| x.abs_diff(y) > 2)
        {
            return Err(format!(
                "Tangent sign={sign} mirror={mirror}: {rgb:?}, triangles {}",
                stats.gbuffer_triangles
            ));
        }
    }
    Ok(())
}
