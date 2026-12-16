#[path = "niagara_variant_bind_if_rt_common_simcache_fl_rw_utils.rs"]
mod niagara_variant_bind_if_rt_common_simcache_fl_rw_utils;
use std::collections::BTreeMap;

use niagara::niagara_debug_hud as hud;
use niagara::niagara_gpu_profiler::FNiagaraGpuProfiler;
use niagara::niagara_gpu_profiler_interface::{
    FNiagaraGpuProfileEvent, FNiagaraGpuProfilerInterface,
};

/// Execute unit tests for NiagaraGPUProfilerInterface, NiagaraGPUProfiler, and NiagaraDebugHud.
pub fn run() -> Result<(), String> {
    test_gpu_profiler_ring_buffer_and_stats()?;
    test_debug_hud_commands_and_wildcard_filters()?;
    niagara_variant_bind_if_rt_common_simcache_fl_rw_utils::run()?;
    Ok(())
}

/// Verify FNiagaraGpuProfiler ring buffer, scoped/allocated dispatches, and perf/editor stats.
fn test_gpu_profiler_ring_buffer_and_stats() -> Result<(), String> {
    let mut iface = FNiagaraGpuProfilerInterface::default();
    let mut listener = iface.create_listener();
    listener.set_enabled(true);
    if iface.active_reader_count() != 1 {
        return Err("GPU profiler listener did not increment reader count".to_string());
    }

    let mut profiler = FNiagaraGpuProfiler::new(0x1234);
    let mut query_times = BTreeMap::new();

    profiler.begin_frame(&mut iface, |q| query_times.get(&q).copied());
    let ev1 = FNiagaraGpuProfileEvent::for_sim_stage(Some(10), Some(20), "Update", true, true);
    let start1 = profiler
        .begin_dispatch(ev1)
        .ok_or_else(|| "begin_dispatch returned None".to_string())?;
    let end1 = profiler
        .end_dispatch()
        .ok_or_else(|| "end_dispatch returned None".to_string())?;
    let ev2 = FNiagaraGpuProfileEvent::for_stateless(Some(10), false);
    let q2 = profiler.allocate_dispatch_queries(ev2);
    let frame_end = profiler
        .end_frame()
        .ok_or_else(|| "end_frame returned None".to_string())?;

    // Frame not ready yet -> 0 processed.
    if profiler.begin_frame(&mut iface, |q| query_times.get(&q).copied()) != 0 {
        return Err("Profiler processed incomplete frame".to_string());
    }

    query_times.insert(start1, 100);
    query_times.insert(end1, 250);
    if let (Some(s2), Some(e2)) = (q2.start_query_id, q2.end_query_id) {
        query_times.insert(s2, 300);
        query_times.insert(e2, 380);
    }
    query_times.insert(frame_end, 400);

    let processed = profiler.begin_frame(&mut iface, |q| query_times.get(&q).copied());
    if processed != 1 || iface.posted_frames.len() != 1 {
        return Err("Profiler did not process completed frame".to_string());
    }
    let frame = &iface.posted_frames[0];
    if frame.total_dispatches != 2 || frame.total_duration_microseconds != 230 {
        return Err(format!("GPU frame totals mismatch: {frame:?}"));
    }
    let comp_stats = iface.component_perf_stats[&10];
    if comp_stats.num_instances != 1 || comp_stats.total_microseconds != 230 {
        return Err(format!("Component GPU stats mismatch: {comp_stats:?}"));
    }
    if iface.emitter_editor_stats[&20]
        .stage_microseconds
        .get("GPU_Stage_Update")
        != Some(&150)
    {
        return Err("Emitter editor GPU stage stat mismatch".to_string());
    }
    drop(listener);
    if iface.active_reader_count() != 0 {
        return Err("Dropping listener did not decrement reader count".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDebugHud console command parsing, quick toggle, wildcard filtering, and perf graph.
fn test_debug_hud_commands_and_wildcard_filters() -> Result<(), String> {
    let mut debug_hud = hud::FNiagaraDebugHud::default();
    debug_hud.execute_quick_toggle(Some(3));
    if !debug_hud.settings.hud_enabled
        || !debug_hud.settings.overview_enabled
        || debug_hud.settings.overview_mode != hud::ENiagaraDebugHudOverviewMode::Performance
    {
        return Err("DebugHud quick toggle mode 3 mismatch".to_string());
    }
    let unknown = debug_hud.execute_console_args(&[
        "SystemFilter=NS_Fire*",
        "EffectTypeFilter=ET_Explosion*",
        "OverviewLocation=64,96",
        "ParticleVariables=Particles.Pos*,Particles.Age",
        "MaxParticlesToDisplay=32",
        "UnknownFlag=1",
    ]);
    if unknown != vec!["UnknownFlag=1".to_string()]
        || debug_hud.settings.overview_location != [64.0, 96.0]
        || debug_hud.settings.max_particles_to_display != 32
        || !debug_hud.settings.use_max_particles_to_display
    {
        return Err("DebugHud console args parse mismatch".to_string());
    }

    let matching = hud::FDebugHudSystemSummary {
        system_name: "NS_Fireball_01".to_string(),
        effect_type_name: Some("ET_Explosions".to_string()),
        ..Default::default()
    };
    let rejected = hud::FDebugHudSystemSummary {
        system_name: "NS_Rain".to_string(),
        effect_type_name: Some("ET_Weather".to_string()),
        ..Default::default()
    };
    if !debug_hud.passes_filters(&matching) || debug_hud.passes_filters(&rejected) {
        return Err("DebugHud wildcard filter evaluation mismatch".to_string());
    }

    let matched_vars = hud::FNiagaraDebugHud::match_watched_variables(
        &["Particles.Position", "Particles.Velocity", "Particles.Age"],
        &debug_hud.settings.particle_variables,
    );
    if matched_vars != vec!["Particles.Position", "Particles.Age"] {
        return Err(format!("DebugHud watched vars mismatch: {matched_vars:?}"));
    }
    debug_hud.record_perf_sample(100.0, 50.0, 200.0);
    if debug_hud.perf_graph_history.len() != 1 {
        return Err("DebugHud perf graph sample missing".to_string());
    }
    Ok(())
}
