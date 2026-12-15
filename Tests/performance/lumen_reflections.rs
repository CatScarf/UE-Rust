use renderer::{FRenderTimings, FSceneRenderer};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// Locate the project and the mounted package for a saved content map.
fn resolve(map: &Path) -> Result<(PathBuf, String), String> {
    let content = map
        .ancestors()
        .find(|dir| {
            dir.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("Content"))
        })
        .ok_or("Missing map content root")?;
    let relative = map
        .strip_prefix(content)
        .map_err(|e| format!("Map package path: {e}"))?
        .with_extension("");
    let name = relative
        .to_str()
        .ok_or("Non-Unicode map path")?
        .replace('\\', "/");
    let directory = content.parent().ok_or("Missing project directory")?;
    let mut project = None;
    for entry in std::fs::read_dir(directory).map_err(|e| format!("Project directory: {e}"))? {
        let path = entry.map_err(|e| format!("Project entry: {e}"))?.path();
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("uproject"))
            && project.replace(path).is_some()
        {
            return Err(format!("Multiple projects under {}", directory.display()));
        }
    }
    Ok((project.ok_or("No project file")?, format!("/Game/{name}")))
}

/// Time the editor's saved perspective without shader compilation, presentation or readback.
pub fn measure(map: &Path, size: (u32, u32)) -> Result<Duration, String> {
    validate_brdf().map_err(|e| format!("Validate system textures: {e}"))?;
    let (project, package) = resolve(map).map_err(|e| format!("Resolve {}: {e}", map.display()))?;
    let mut editor = level_editor::SLevelEditor::new("Map".into());
    editor
        .open_project(&project, Some(&package))
        .map_err(|e| format!("Load {package}: {e}"))?;
    editor
        .apply_performance_settings(false, Some(&project))
        .map_err(|e| format!("Map settings: {e}"))?;
    if editor.world.geometry.is_none() || editor.world.perspective_view().is_none() {
        return Err(format!("No saved source view in {package}"));
    }
    let shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Load reflection shaders: {e}"))?;
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(size, &shaders)
        .map_err(|e| format!("Create map device: {e}"))?;
    eprintln!("Map adapter {:?}", backend.adapter);
    let inline_capable = backend.adapter.ray_tracing_tier >= 11;
    let mut renderer = FSceneRenderer::new(Box::new(backend));
    renderer.backend.set_gpu_timing(true);
    renderer
        .set_game_time(Some(0.))
        .map_err(|e| format!("Freeze map: {e}"))?;
    let mut view = editor.view(size.0 as i32, size.1 as i32);
    editor.configure_resolution(&mut view, 1.);
    let transform =
        slate_core::FSlateLayoutTransform::new(96).map_err(|e| format!("Map layout: {e}"))?;
    let mut slate = slate_rhi_renderer::FSlateRHIRenderer::default();
    eprintln!(
        "Project hardware tracing requested={}",
        view.post_process.lumen_hardware_ray_tracing
    );
    let quality = view.post_process.lumen_reflection_quality;
    let mut reference = Duration::ZERO;
    let origin = view.origin;
    for (index, setting) in [quality, 0.25].into_iter().enumerate() {
        view.post_process.lumen_reflection_quality = setting;
        let mut samples = [[Duration::ZERO; 3]; 3];
        for frame in 0..=3 {
            view.origin = std::array::from_fn(|i| origin[i] + view.right[i] * frame as f32);
            let mut canvas = editor.paint_scaled(
                size.0 as i32,
                size.1 as i32,
                slate_core::Point { x: -1, y: -1 },
                transform,
            );
            let draw = transform.physical(&mut canvas.draw, size.0, size.1);
            let ui = slate
                .draw_window(draw)
                .map_err(|e| format!("Map Slate frame {frame}: {e}"))?;
            let mut stats = FRenderTimings::default();
            renderer
                .render_timed(
                    std::slice::from_ref(&view),
                    &editor.world,
                    size,
                    ui,
                    false,
                    &mut stats,
                )
                .map_err(|e| format!("Lighting frame {frame}: {e}"))?;
            let gpu = renderer
                .backend
                .gpu_timings()
                .ok_or("Missing reflection timing")?;
            if !stats.deferred
                || (frame > 0 && gpu.acceleration_structure_built)
                || (frame == 0
                    && index == 0
                    && gpu.hardware_ray_tracing
                    && !gpu.acceleration_structure_built)
                || (gpu.hardware_ray_tracing
                    && (!inline_capable || !view.post_process.lumen_hardware_ray_tracing))
                || gpu.reflections.is_zero()
                || gpu.reflection_history != (frame > 0 && gpu.probe_history)
                || !gpu.readback.is_zero()
                || (frame > 0 && gpu.geometry_upload_bytes != 0)
            {
                return Err(format!("Unexpected reflection frame {gpu:?}"));
            }
            if frame == 2 {
                eprintln!("Map passes {gpu:?}");
            }
            if frame > 0 {
                let total = gpu.upload
                    + gpu.shadow_depth
                    + gpu.base_pass
                    + gpu.gather
                    + gpu.filter
                    + gpu.primary
                    + gpu.reflections
                    + gpu.composite;
                samples[0][frame - 1] = gpu.gather;
                samples[1][frame - 1] = gpu.reflections;
                samples[2][frame - 1] = total;
            }
        }
        for row in &mut samples {
            row.sort_unstable();
        }
        if index == 0 {
            reference = samples[2][1];
        }
        eprintln!(
            "Map lighting {package} primary={:?} quality={setting} probe={:?} reflection={:?} total={:?}",
            view.primary_extent(),
            samples[0][1],
            samples[1][1],
            samples[2][1]
        );
    }
    Ok(reference)
}

/// Check the split-sum limits before measuring cached lighting.
fn validate_brdf() -> Result<(), String> {
    let table = renderer::system_textures::FSystemTextures::preintegrated_gf();
    let [width, height] = rhi::FPreintegratedGF::EXTENT;
    if table.texels.len() != (width * height) as usize {
        return Err("Invalid preintegrated lookup extent".into());
    }
    let [a, b, c, d] = table.texels[width as usize - 1];
    if u16::from_le_bytes([a, b]) < 65534 || u16::from_le_bytes([c, d]) > 1 {
        return Err("Invalid normal-incidence Fresnel split".into());
    }
    Ok(())
}
