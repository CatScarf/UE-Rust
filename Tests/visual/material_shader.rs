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
    ];
    program.color = 15;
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
    eprintln!(
        "World projection: three camera positions, two textures, three samples and normal blend passed"
    );
    Ok(())
}
