#[path = "niagara_ctrl_access_uv_mapping_rg_scene_utils.rs"]
mod niagara_ctrl_access_uv_mapping_rg_scene_utils;
use std::collections::BTreeMap;

use niagara::niagara_asset_tag_definitions as tag_def;
use niagara::niagara_data_channel_reference as ndc_ref;
use niagara::niagara_scalability_settings as scal;
use niagara::niagara_settings as nset;
use niagara::niagara_sim_stage_execution_data as stage_exec;

/// Execute unit tests for ScalabilitySettings, AssetTagDefinitions, SimStageExecutionData, DataChannelReference, and Settings.
pub fn run() -> Result<(), String> {
    test_scalability_readiness_settings()?;
    test_asset_tag_definitions()?;
    test_sim_stage_execution_data()?;
    test_data_channel_reference()?;
    test_niagara_settings()?;
    niagara_ctrl_access_uv_mapping_rg_scene_utils::run()?;
    Ok(())
}

/// Verify UNiagaraSystemReadinessSettings parent fallback, cycle rejection, and PSO priority boost.
fn test_scalability_readiness_settings() -> Result<(), String> {
    let mut parent = scal::UNiagaraSystemReadinessSettings {
        asset_id: 1,
        parent_id: None,
        profiles: BTreeMap::new(),
    };
    parent.profiles.insert(
        scal::TAG_SCALABILITY_PROFILE_CRITICAL.to_string(),
        scal::FNiagaraReadinessSettingsProfile {
            pso_precache: scal::FNiagaraSystemPsoPrecacheSettings {
                precache_priority_boost: scal::ENiagaraSystemPsoPrecachingPriorityBoost::Highest,
            },
            scalability_updates: 0,
        },
    );
    let mut child = scal::UNiagaraSystemReadinessSettings {
        asset_id: 2,
        parent_id: Some(1),
        profiles: BTreeMap::new(),
    };
    let mut assets = BTreeMap::new();
    assets.insert(1, parent);
    let found = child
        .find_profile(scal::TAG_SCALABILITY_PROFILE_CRITICAL, &assets)
        .ok_or_else(|| "ReadinessSettings did not resolve parent profile".to_string())?;
    if found.pso_precache.get_priority_boost(false) != scal::EPsoPrecachePriority::Highest
        || found.pso_precache.get_priority_boost(true) != scal::EPsoPrecachePriority::High
    {
        return Err("PSO precache priority boost CVar clamping mismatch".to_string());
    }
    child.parent_id = Some(2); // self-cycle
    if child.validate_parent_chain(&assets) || child.parent_id.is_some() {
        return Err("ReadinessSettings did not break circular parent chain".to_string());
    }
    Ok(())
}

/// Verify FNiagaraAssetTagDefinition flags, GUID formatting, and registry tag insertion.
fn test_asset_tag_definitions() -> Result<(), String> {
    let def = tag_def::FNiagaraAssetTagDefinition {
        asset_tag: "VFX.Combat".to_string(),
        asset_flags: tag_def::ASSET_FLAG_SYSTEMS | tag_def::ASSET_FLAG_EMITTERS,
        description: "Combat effects".to_string(),
        display_type: tag_def::ENiagaraAssetTagDefinitionImportance::Primary,
        color: [1.0, 0.2, 0.2, 1.0],
        tag_guid: [0x1234_5678, 0x9ABC_DEF0, 0x1122_3344, 0x5566_7788],
    };
    if !def.is_valid()
        || def.get_supported_classes() != vec!["UNiagaraEmitter", "UNiagaraSystem"]
        || def.get_guid_as_string() != "12345678-9ABC-DEF0-1122-334455667788"
    {
        return Err("AssetTagDefinition metadata/GUID mismatch".to_string());
    }
    let tag_ref = tag_def::FNiagaraAssetTagDefinitionReference::from_definition(&def);
    let mut reg_tags = BTreeMap::new();
    tag_ref.add_tag_to_asset_registry_tags(&mut reg_tags);
    if !def.does_asset_data_contain_tag(&reg_tags) {
        return Err("AssetTagDefinitionReference did not register tag".to_string());
    }
    Ok(())
}

/// Verify FNiagaraSimStageExecutionData loop grouping and overlap fallback to linear.
fn test_sim_stage_execution_data() -> Result<(), String> {
    let stages = vec![
        "Particles".to_string(),
        "Advect".to_string(),
        "Pressure".to_string(),
        "Project".to_string(),
    ];
    let mut exec = stage_exec::FNiagaraSimStageExecutionData::default();
    let valid = exec.build(
        &stages,
        &[stage_exec::FNiagaraSimStageExecutionLoopEditorData {
            enabled: true,
            num_loops_binding_name: "Emitter.SolverIters".to_string(),
            num_loops: 4,
            stage_name_start: "Pressure".to_string(),
            stage_name_end: "Project".to_string(),
        }],
    );
    if !valid
        || exec.execution_loops.len() != 2
        || exec.execution_loops[0].end_stage_index != 1
        || exec.execution_loops[1].num_loops != 4
        || exec.execution_loops[1].start_stage_index != 2
        || exec.execution_loops[1].end_stage_index != 3
    {
        return Err(format!(
            "SimStageExecutionData valid build mismatch: {exec:?}"
        ));
    }

    // Overlapping loops must fail and fall back to a single linear range 0..=3.
    let overlap_ok = exec.build(
        &stages,
        &[
            stage_exec::FNiagaraSimStageExecutionLoopEditorData {
                enabled: true,
                num_loops_binding_name: String::new(),
                num_loops: 2,
                stage_name_start: "Advect".to_string(),
                stage_name_end: "Pressure".to_string(),
            },
            stage_exec::FNiagaraSimStageExecutionLoopEditorData {
                enabled: true,
                num_loops_binding_name: String::new(),
                num_loops: 3,
                stage_name_start: "Pressure".to_string(),
                stage_name_end: "Project".to_string(),
            },
        ],
    );
    if overlap_ok || exec.execution_loops.len() != 1 || exec.execution_loops[0].end_stage_index != 3
    {
        return Err("SimStageExecutionData overlap fallback mismatch".to_string());
    }
    Ok(())
}

/// Verify FNiagaraDataChannelReference transfers matching properties when schema changes.
fn test_data_channel_reference() -> Result<(), String> {
    let schema_a = ndc_ref::FDataChannelSchemaInfo {
        asset_id: 1,
        expected_context_type: "FNDCAccessContext_A".to_string(),
        expected_properties: vec![("Location".to_string(), "FVector".to_string())],
    };
    let schema_b = ndc_ref::FDataChannelSchemaInfo {
        asset_id: 2,
        expected_context_type: "FNDCAccessContext_B".to_string(),
        expected_properties: vec![
            ("Location".to_string(), "FVector".to_string()),
            ("Radius".to_string(), "float".to_string()),
        ],
    };
    let mut dc_ref = ndc_ref::FNiagaraDataChannelReference {
        custom_access_context: true,
        ..Default::default()
    };
    dc_ref.set_data_channel(Some(&schema_a));
    dc_ref.access_context.properties.insert(
        "Location".to_string(),
        ("FVector".to_string(), vec![1, 2, 3]),
    );
    dc_ref.set_data_channel(Some(&schema_b));
    if dc_ref.access_context.struct_type != "FNDCAccessContext_B"
        || dc_ref.access_context.properties.get("Location")
            != Some(&("FVector".to_string(), vec![1, 2, 3]))
    {
        return Err("DataChannelReference property transfer mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraSettings defaults, enum registration, and deprecated Verify compilation mode fixup.
fn test_niagara_settings() -> Result<(), String> {
    let mut settings = nset::UNiagaraSettings {
        compilation_mode: nset::ENiagaraCompilationMode::Verify,
        ..Default::default()
    };
    if settings.get_category_name() != "Plugins"
        || !settings.fixup_deprecated_compilation_mode()
        || settings.compilation_mode != nset::ENiagaraCompilationMode::AsyncTasks
        || !settings.add_enum_parameter_type("EMyCustomEnum")
        || settings.add_enum_parameter_type("EMyCustomEnum")
        || settings.sim_cache_max_cpu_memory_volumetrics != 5000
    {
        return Err("UNiagaraSettings defaults/fixup/enum registration mismatch".to_string());
    }
    Ok(())
}
