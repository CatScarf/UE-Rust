mod animation;
mod audio;
mod base_pass;
mod distance_field;
mod landscape;
mod lumen_reflections;
mod material_texture;
mod movement;
mod niagara;
mod persona;
mod ray_tracing_scene;
mod render_graph;
mod rig_vm;
mod scene_upload;
mod skinning;
mod sound_cue;
mod third_person;
mod translucent_lighting;
mod wireframe;
use renderer::{FRenderTimings, FSceneRenderer};
use std::{path::PathBuf, time::Duration};

/// Reject an invalid or exceeded same-scene reference when one has been supplied.
fn compare_reference(median: Duration) -> Result<(), String> {
    let Some(input) = std::env::args_os()
        .nth(2)
        .or_else(|| std::env::var_os("UE_REFERENCE_GPU_MS"))
    else {
        eprintln!("GPU reference unavailable, reporting measurement only");
        return Ok(());
    };
    let ms = input
        .to_str()
        .ok_or("Invalid GPU reference encoding")?
        .parse::<f64>()
        .map_err(|e| format!("Parse reference GPU milliseconds: {e}"))?;
    if !ms.is_finite() || ms <= 0. {
        return Err(format!("Invalid UE GPU reference {ms}"));
    }
    let ratio = median.as_secs_f64() * 1000. / ms;
    eprintln!("GPU time relative to reference: {ratio:.3}x");
    if ratio > 2. {
        return Err(format!(
            "GPU median {median:?} exceeds twice the reference {ms} ms"
        ));
    }
    Ok(())
}

/// Measure camera motion without DXC, pipeline initialization, presentation wait or image readback.
fn main() -> Result<(), String> {
    let start = std::time::Instant::now();
    let size = (1920, 1080);
    distance_field::measure().map_err(|e| format!("Sparse mesh field: {e}"))?;
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--distance-field")
    {
        return Ok(());
    }
    ray_tracing_scene::measure().map_err(|e| format!("Ray scene benchmark: {e}"))?;
    render_graph::run().map_err(|e| format!("Graph benchmark: {e}"))?;
    landscape::run().map_err(|e| format!("Terrain benchmark: {e}"))?;
    movement::enhanced_actions().map_err(|e| format!("Enhanced input benchmark: {e}"))?;
    movement::convex_casts().map_err(|e| format!("Chaos benchmark: {e}"))?;
    scene_upload::measure_build().map_err(|e| format!("Static mesh benchmark: {e}"))?;
    material_texture::measure().map_err(|e| format!("Material texture benchmark: {e}"))?;
    slate_core::font::FCompositeFont::initialize()
        .map_err(|e| format!("Load benchmark fonts: {e}"))?;
    let (w, h) = size;
    let project = std::env::args_os()
        .nth(1)
        .or_else(|| std::env::var_os("UE_PERFORMANCE_PROJECT"))
        .map(PathBuf::from);
    if let Some(map) = project.as_deref().filter(|p| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("umap"))
    }) {
        let median = lumen_reflections::measure(map, size)
            .map_err(|e| format!("Map lighting benchmark: {e}"))?;
        return compare_reference(median).map_err(|e| format!("Map reference: {e}"));
    }
    let mut editor = level_editor::SLevelEditor::new("D3D12".into());
    if let Some(path) = &project {
        editor
            .open_project(path, None)
            .map_err(|e| format!("Open {}: {e}", path.display()))?;
        editor
            .toggle_mesh(ue_engine::mesh::EMeshView::Source)
            .map_err(|e| format!("Load source meshes: {e}"))?;
        if let Some(engine) = std::env::var_os("UE_ENGINE_DIR") {
            sound_cue::run(std::path::Path::new(&engine)).map_err(|e| format!("SoundCue: {e}"))?;
            audio::run(std::path::Path::new(&engine)).map_err(|e| format!("SoundWave: {e}"))?;
            niagara::run(std::path::Path::new(&engine)).map_err(|e| format!("Niagara: {e}"))?;
            let defaults = PathBuf::from(engine).join("Config/Layouts/DefaultLayout.ini");
            let saved = ubt::root().join("Engine/Saved/Config/WindowsEditor/EditorLayout.ini");
            editor
                .restore_layout(&defaults, &saved)
                .map_err(|e| format!("Restore benchmark layout: {e}"))?;
        }
    }
    editor
        .apply_performance_settings(false, project.as_deref())
        .map_err(|e| format!("Apply scene settings: {e}"))?;
    let transform = slate_core::FSlateLayoutTransform::new(96)
        .map_err(|e| format!("Resolve window DPI: {e}"))?;
    let (width, height) = transform.extent(w, h);
    let mut view = editor.view(width, height);
    translucent_lighting::measure(&editor.world, &view)
        .map_err(|e| format!("Translucency benchmark: {e}"))?;
    view.rect = transform.rect(view.rect);
    editor.configure_resolution(&mut view, transform.scale());
    view.center = view.center.map(|x| x * transform.scale());
    view.focal *= transform.scale();
    let mut slate = slate_rhi_renderer::FSlateRHIRenderer::default();
    let loaded = std::time::Instant::now();
    let mut shaders = render_core::shader::FShaderMap::load(&ubt::root())
        .map_err(|e| format!("Load shader map: {e}"))?;
    if let Some(path) = &project {
        animation::run(path).map_err(|e| format!("Animation benchmark: {e}"))?;
        rig_vm::run(path).map_err(|e| format!("RigVM: {e}"))?;
        movement::run(&editor.world, path).map_err(|e| format!("Movement benchmark: {e}"))?;
    }
    let simulated = std::time::Instant::now();
    let material = FSceneRenderer::primary_material(&editor.world)
        .map_err(|e| format!("Select scene shader: {e}"))?
        .map(|(shader, _)| shader);
    if let Some(shader) = &material {
        shaders.compute = shader_format_d3d::material_shader(&ubt::root(), &shader.source())
            .map_err(|e| format!("Build benchmark material: {e}"))?;
    }
    let backend = d3d12_rhi::FD3D12DynamicRHI::offscreen(size, &shaders)
        .map_err(|e| format!("Create benchmark backend: {e}"))?;
    eprintln!(
        "GPU={} project={project:?} map={:?} output={size:?} primary={:?} actors={}",
        backend.adapter.name,
        editor.world.map_name,
        view.primary_extent(),
        editor.world.actors.len()
    );
    let ready = std::time::Instant::now();
    let mut renderer = FSceneRenderer::new(Box::new(backend)).with_material(material);
    renderer.backend.set_gpu_timing(true);
    scene_upload::measure(&mut renderer, size).map_err(|e| format!("Scene residency: {e}"))?;
    renderer
        .set_game_time(Some(0.))
        .map_err(|e| format!("Freeze benchmark clock: {e}"))?;
    let bounds = slate_core::Rect::new(0, 0, width, height);
    let mut probe_samples = [Duration::ZERO; 5];
    let mut history_frames = 0;
    let mut receivers = 0;
    let mut adaptive = 0;
    let mut reused = 0;
    let mut paint_samples = [Duration::ZERO; 5];
    let mut raster_samples = [Duration::ZERO; 5];
    let mut samples = [Duration::ZERO; 5];
    for i in 0..=samples.len() {
        if i != 0 {
            editor.navigate(bounds, 2, 0, true);
            let next = editor.view(width, height);
            if next.origin == view.origin {
                return Err(format!("Editor camera did not move on frame {i}"));
            }
            view.origin = next.origin;
        }
        let paint = std::time::Instant::now();
        let mut canvas =
            editor.paint_scaled(width, height, slate_core::Point { x: -1, y: -1 }, transform);
        let draw = transform.physical(&mut canvas.draw, w, h);
        let raster = std::time::Instant::now();
        let ui = slate
            .draw_window(draw)
            .map_err(|e| format!("Paint Slate frame {i}: {e}"))?;
        let raster_time = raster.elapsed();
        let paint_time = paint.elapsed();
        let mut timings = FRenderTimings::default();
        renderer
            .render_timed(
                std::slice::from_ref(&view),
                &editor.world,
                size,
                ui,
                false,
                &mut timings,
            )
            .map_err(|e| format!("Render moving frame {i}: {e}"))?;
        let gpu = renderer
            .backend
            .gpu_timings()
            .ok_or("Missing GPU query results")?;
        let total = gpu.upload
            + gpu.shadow_depth
            + gpu.base_pass
            + gpu.gather
            + gpu.filter
            + gpu.primary
            + gpu.reflections
            + gpu.composite;
        if total.is_zero() || gpu.composite.is_zero() || !gpu.readback.is_zero() {
            return Err(format!("Unexpected GPU sample {gpu:?}"));
        }
        if i != 0 {
            if gpu.slate_upload_bytes > ui.len()
                || gpu.scene_upload_bytes == 0
                || gpu.scene_upload_bytes > timings.scene_bytes
            {
                return Err(format!("Unexpected moving frame {i}: {gpu:?}"));
            }
            probe_samples[i - 1] = gpu.gather;
            history_frames += usize::from(gpu.probe_history);
            if gpu.oldest_probe > 3
                || gpu.reused_probes > gpu.visible_probes
                || (!gpu.probe_history && gpu.reused_probes != 0)
            {
                return Err(format!("Invalid GPU probe age distribution {gpu:?}"));
            }
            adaptive += gpu.adaptive_probes;
            receivers += gpu.visible_probes;
            reused += gpu.reused_probes;
            samples[i - 1] = total;
            paint_samples[i - 1] = paint_time;
            raster_samples[i - 1] = raster_time;
            eprintln!(
                "frame={i} slate={paint_time:?} raster={raster_time:?} repainted={} rejected_tiles={} scene={:?} gpu={gpu:?}",
                slate.repainted_pixels(),
                timings.rejected_tiles,
                timings.scene
            );
        }
    }
    let mut idle =
        editor.paint_scaled(width, height, slate_core::Point { x: -1, y: -1 }, transform);
    let stationary = std::time::Instant::now();
    let idle_ui = slate
        .draw_window(transform.physical(&mut idle.draw, w, h))
        .map_err(|e| format!("Replay stationary Slate window: {e}"))?;
    let idle_time = stationary.elapsed();
    renderer
        .render_timed(
            std::slice::from_ref(&view),
            &editor.world,
            size,
            idle_ui,
            false,
            &mut FRenderTimings::default(),
        )
        .map_err(|e| format!("Submit stationary frame: {e}"))?;
    let idle_gpu = renderer
        .backend
        .gpu_timings()
        .ok_or("Missing idle frame timings")?;
    if !idle_gpu.gather.is_zero() || !idle_gpu.filter.is_zero() || idle_gpu.probe_history {
        return Err(format!(
            "Stationary view repeated probe tracing: {idle_gpu:?}"
        ));
    }
    if receivers != 0
        && reused == 0
        && project
            .as_ref()
            .is_some_and(|path| path.file_stem().is_some_and(|stem| stem == "TP_TopDownBP"))
    {
        return Err(format!(
            "No retained probes across {history_frames} moving frames"
        ));
    }
    probe_samples.sort_unstable();
    eprintln!(
        "Probe median={:?} history_frames={history_frames}/{} reused={reused}/{receivers} adaptive={adaptive}",
        probe_samples[2],
        probe_samples.len()
    );
    if !idle_gpu.shadow_depth.is_zero() || idle_gpu.shadow_faces != idle_gpu.cached_shadow_faces {
        return Err(format!(
            "Stationary view repeated local shadows: {idle_gpu:?}"
        ));
    }
    if !idle_gpu.reflections.is_zero() {
        return Err(format!(
            "Stationary view repeated reflection trace: {idle_gpu:?}"
        ));
    }
    if idle_gpu.slate_upload_bytes != 0
        || idle_gpu.scene_upload_bytes != 0
        || idle_gpu.geometry_upload_bytes != 0
    {
        return Err(format!("Redundant stationary upload: {idle_gpu:?}"));
    }
    if renderer.backend.supports_base_pass() && editor.world.geometry.is_some() {
        base_pass::measure(&mut renderer, &view, &editor.world, size, idle_ui)
            .map_err(|e| format!("GBuffer benchmark: {e}"))?;
    }
    let wire = if render_core::global::FGlobalShader::external_root().is_some() {
        Some(
            wireframe::measure(&mut renderer, &view, &editor.world, size, idle_ui)
                .map_err(|e| format!("Wireframe benchmark: {e}"))?,
        )
    } else {
        None
    };
    if slate.repainted_pixels() != 0 {
        return Err(format!(
            "Idle window repainted {} pixels",
            slate.repainted_pixels()
        ));
    }
    paint_samples.sort_unstable();
    raster_samples.sort_unstable();
    eprintln!(
        "Slate median={:?} raster={:?} idle={:?}",
        paint_samples[2], raster_samples[2], idle_time
    );
    samples.sort_unstable();
    let median = samples[samples.len() / 2];
    eprintln!(
        "GPU median={median:?} range={:?}..{:?} wireframe_cpu_gpu={wire:?}",
        samples[0], samples[4]
    );
    let rendered = std::time::Instant::now();
    if project.is_some() {
        editor.wireframe_supported = renderer.backend.supports_texture_preview();
        persona::run(&mut editor, width, height, &mut renderer, &mut slate)
            .map_err(|e| format!("Persona preview: {e}"))?
    }
    eprintln!(
        "Phases assets={:?} shaders_and_game={:?} device={:?} viewport={:?} persona={:?}",
        loaded - start,
        simulated - loaded,
        ready - simulated,
        rendered - ready,
        rendered.elapsed()
    );
    compare_reference(median).map_err(|e| format!("Performance comparison: {e}"))
}
