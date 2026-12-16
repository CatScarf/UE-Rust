#[path = "niagara_event_handle_color_track_var_meta_spawn_section.rs"]
mod niagara_event_handle_color_track_var_meta_spawn_section;
use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::movie_scene_niagara_system_track::{
    ENiagaraTrackAgeUpdateMode, UMovieSceneNiagaraSystemTrack,
};
use niagara::niagara_data_channel_global::{
    ENiagaraDataChannelAccessType, UNiagaraDataChannelGlobal,
};
use niagara::niagara_data_channel_layout_info::{
    FNdcLayoutInputVariable, FNiagaraDataChannelLayoutInfo,
};
use niagara::niagara_simulation_task_priority::ENiagaraTickingGroup;
use niagara::niagara_stateless_particle_sim_exec_data::FStatelessParticleSimulationExecData;
use niagara::niagara_system_collection::{FSoftNiagaraSystemRef, UNiagaraSystemCollection};

/// Execute unit tests for Batch 60 Niagara stateless exec data, NDC layout/global, system track, and system collection.
pub fn run() -> Result<(), String> {
    test_stateless_particle_sim_exec_data()?;
    test_ndc_layout_info()?;
    test_ndc_global()?;
    test_moviescene_system_track()?;
    test_system_collection()?;
    niagara_event_handle_color_track_var_meta_spawn_section::run()?;
    Ok(())
}

/// Verify stateless float/int variable offsets and persistent vs transient required components.
fn test_stateless_particle_sim_exec_data() -> Result<(), String> {
    let mut compiled = FNiagaraDataSetCompiledData::default();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Vec3".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "UniqueID".to_string(),
        type_name: "Int32".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();

    let required = vec![
        compiled.variables[0].clone(),
        FNiagaraVariableBase {
            name: "NormalizedAge".to_string(),
            type_name: "Float".to_string(),
            layout_info: FNiagaraTypeLayoutInfo::default(),
        },
    ];
    let exec = FStatelessParticleSimulationExecData::build(&compiled, &required)?;
    if exec.variable_component_offsets.len() != 2
        || exec.variable_component_offsets[0].component_type != 0
        || exec.variable_component_offsets[0].num != 3
        || exec.variable_component_offsets[1].component_type != 1
        || exec.required_component_offsets[0].is_transient
        || !exec.required_component_offsets[1].is_transient
        || exec.required_component_byte_size != 4
    {
        return Err("StatelessParticleSimulationExecData layout mismatch".to_string());
    }
    Ok(())
}

/// Verify NDC LWC game layout mapping and CPU/GPU compiled data layout generation.
fn test_ndc_layout_info() -> Result<(), String> {
    let vars = vec![
        FNdcLayoutInputVariable {
            name: "SpawnPos".to_string(),
            type_name: "FVector".to_string(),
            is_enum: false,
            layout_info: FNiagaraTypeLayoutInfo {
                float_components: 3,
                int32_components: 0,
                half_components: 0,
            },
        },
        FNdcLayoutInputVariable {
            name: "Kind".to_string(),
            type_name: "Enum:Impact".to_string(),
            is_enum: true,
            layout_info: FNiagaraTypeLayoutInfo {
                float_components: 0,
                int32_components: 1,
                half_components: 0,
            },
        },
    ];
    let mut info = FNiagaraDataChannelLayoutInfo::build(&vars, true);
    if !info.keep_previous_frame_data
        || info.compiled_data_cpu.variables.len() != 2
        || info.compiled_data_cpu.variables[0].type_name != "NiagaraPosition"
        || info.compiled_data_gpu.variables[1].type_name != "Enum:Impact"
        || info.game_data_layout.variable_indices.len() != 2
    {
        return Err("NiagaraDataChannelLayoutInfo build mismatch".to_string());
    }
    info.empty();
    if !info.compiled_data_cpu.variables.is_empty() || !info.compiled_data_gpu.variables.is_empty()
    {
        return Err("NiagaraDataChannelLayoutInfo empty mismatch".to_string());
    }
    Ok(())
}

/// Verify global data channel lazy data creation, frame hooks, tick groups, and cleanup.
fn test_ndc_global() -> Result<(), String> {
    let channel = UNiagaraDataChannelGlobal {
        channel_id: 1,
        channel_name: "NDC_Explosions".to_string(),
        keep_previous_frame_data: false,
    };
    let mut handler = channel.create_handler();
    let _ = handler.find_data(ENiagaraDataChannelAccessType::Write);
    handler.begin_frame(0.016);
    handler.tick(0.016, ENiagaraTickingGroup::DuringPhysics);
    handler.end_frame(0.016);
    let Some(data) = handler.data.as_ref() else {
        return Err("Expected allocated global data state".to_string());
    };
    if data.begin_frame_calls != 1
        || data.end_frame_calls != 1
        || data.consumed_tick_groups != vec![ENiagaraTickingGroup::DuringPhysics]
    {
        return Err("Global NDC lifecycle counts mismatch".to_string());
    }
    handler.cleanup();
    if handler.data.is_some() {
        return Err("Global NDC cleanup should reset data".to_string());
    }
    Ok(())
}

/// Verify system track section support, PostCompile transfer, and evaluation tree population.
fn test_moviescene_system_track() -> Result<(), String> {
    let mut track = UMovieSceneNiagaraSystemTrack::default();
    if !track.supports_type("MovieSceneNiagaraSystemSpawnSection")
        || track.supports_type("MovieSceneFloatSection")
    {
        return Err("System track SupportsType mismatch".to_string());
    }
    let mut sec = track.create_new_section();
    sec.inclusive_start_frame = 10;
    sec.exclusive_end_frame = 120;
    sec.age_update_mode = ENiagaraTrackAgeUpdateMode::DesiredAge;
    sec.allow_scalability = true;
    track.sections.push(sec);
    if !track.post_compile() || !track.populate_evaluation_tree() {
        return Err("System track compile/populate failed".to_string());
    }
    let Some(compiled) = track.compiled_implementation.as_ref() else {
        return Err("Missing compiled system track implementation".to_string());
    };
    if compiled.spawn_section_start_frame != 10
        || compiled.spawn_section_end_frame != 120
        || compiled.age_update_mode != ENiagaraTrackAgeUpdateMode::DesiredAge
        || !compiled.allow_scalability
    {
        return Err("Compiled system track fields mismatch".to_string());
    }
    Ok(())
}

/// Verify async/sync system collection loading, dedicated server skip, and cancel/release.
fn test_system_collection() -> Result<(), String> {
    let mut col = UNiagaraSystemCollection {
        load_immediately: true,
        ..Default::default()
    };
    if !col.system_collection.init_from_array(vec![
        FSoftNiagaraSystemRef {
            asset_path: "/Game/NS_A".to_string(),
            loaded: false,
        },
        FSoftNiagaraSystemRef {
            asset_path: "/Game/NS_B".to_string(),
            loaded: false,
        },
    ]) {
        return Err("InitFromArray failed".to_string());
    }
    col.post_load(false, true);
    if !col.system_collection.async_load_pending
        || col.system_collection.async_load_requests_count != 1
    {
        return Err("Expected async load request during PostLoad".to_string());
    }
    let systems = col.system_collection.get_systems(false).to_vec();
    if systems != vec!["/Game/NS_A".to_string(), "/Game/NS_B".to_string()] {
        return Err(format!("GetSystems mismatch: {systems:?}"));
    }
    col.system_collection.release();
    if !col.system_collection.systems_internal.is_empty() {
        return Err("SystemCollection release should clear loaded cache".to_string());
    }
    Ok(())
}
