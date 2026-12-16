#[path = "niagara_di_base_cvar_renderer_info_occlusion.rs"]
mod niagara_di_base_cvar_renderer_info_occlusion;
use niagara::compiled_data::{
    ENiagaraSimTarget, FNiagaraDataSetCompiledData, FNiagaraVariableBase,
    FNiagaraVariableLayoutInfo,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_data_channel_accessor::{FNDCAccessorBase, FNDCVarAccessorBase};
use niagara::niagara_data_channel_function_library::{
    FNDCAccessContextInst, FNDCAccessContextValue, FNiagaraDataChannelWorldRegistry,
    UNiagaraDataChannelLibrary,
};
use niagara::niagara_data_channel_game_data::{
    ENDCGameDataVarType, FNDCGameDataVarDesc, FNiagaraDataChannelGameDataBuffer,
};
use niagara::niagara_renderer_volumes::{
    FNiagaraRendererVolumes, FVolumeParticleSample, calculate_voxel_resolution,
};
use niagara::niagara_volume_renderer_properties::UNiagaraVolumeRendererProperties;
use niagara::renderer_properties::ENiagaraRendererSourceDataMode;
use std::sync::Arc;

/// Execute unit tests for NDC game data, accessors, function library, and volume renderer.
pub fn run() -> Result<(), String> {
    test_ndc_game_data_lwc_roundtrip()?;
    test_ndc_accessors_and_library()?;
    test_volume_renderer_and_properties()?;
    niagara_di_base_cvar_renderer_info_occlusion::run()?;
    Ok(())
}

/// Verify LWC world<->simulation position conversion and enum->int fallback in NDC game data.
fn test_ndc_game_data_lwc_roundtrip() -> Result<(), String> {
    let mut gdata = FNiagaraDataChannelGameDataBuffer::default();
    gdata.init(
        vec![
            FNDCGameDataVarDesc {
                name: "Position".to_string(),
                var_type: ENDCGameDataVarType::Position,
            },
            FNDCGameDataVarDesc {
                name: "State".to_string(),
                var_type: ENDCGameDataVarType::Enum,
            },
            FNDCGameDataVarDesc {
                name: "Energy".to_string(),
                var_type: ENDCGameDataVarType::Double,
            },
        ],
        true,
    );
    gdata.set_num(1);
    let mut pos_bytes = [0u8; 24];
    pos_bytes[0..8].copy_from_slice(&1025.0f64.to_le_bytes());
    pos_bytes[8..16].copy_from_slice(&2050.0f64.to_le_bytes());
    pos_bytes[16..24].copy_from_slice(&3075.0f64.to_le_bytes());
    gdata
        .find_variable_buffer_mut("Position", ENDCGameDataVarType::Position)
        .ok_or_else(|| "Missing Position buffer".to_string())?
        .write_element(0, &pos_bytes);
    gdata
        .find_variable_buffer_mut("State", ENDCGameDataVarType::Int32)
        .ok_or_else(|| "Enum-as-Int32 fallback failed".to_string())?
        .write_element(0, &3i32.to_le_bytes());
    gdata
        .find_variable_buffer_mut("Energy", ENDCGameDataVarType::Double)
        .ok_or_else(|| "Missing Energy buffer".to_string())?
        .write_element(0, &42.5f64.to_le_bytes());

    let mut compiled = FNiagaraDataSetCompiledData::new();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Position".to_string(),
        ..Default::default()
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "State".to_string(),
        type_name: "Int".to_string(),
        ..Default::default()
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "Energy".to_string(),
        type_name: "Float".to_string(),
        ..Default::default()
    });
    let mut l0 = FNiagaraVariableLayoutInfo::default();
    l0.set_float_component_start(0)?;
    l0.layout_info.float_components = 3;
    let mut l1 = FNiagaraVariableLayoutInfo::default();
    l1.set_int32_component_start(0)?;
    l1.layout_info.int32_components = 1;
    let mut l2 = FNiagaraVariableLayoutInfo::default();
    l2.set_float_component_start(3)?;
    l2.layout_info.float_components = 1;
    compiled.variable_layouts = vec![l0, l1, l2];
    compiled.total_float_components = 4;
    compiled.total_int32_components = 1;
    compiled.total_half_components = 0;
    let compiled = Arc::new(compiled);

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(compiled.clone()), 2);
    {
        let buf = ds.begin_simulate(true)?;
        buf.allocate(1, false);
        gdata.write_to_data_set(&compiled, buf, 0, [1000.0, 2000.0, 3000.0]);
        let px = buf
            .get_float_component(0)
            .and_then(|c| c.first())
            .map(|&w| f32::from_bits(w))
            .unwrap_or(0.0);
        let pz = buf
            .get_float_component(2)
            .and_then(|c| c.first())
            .map(|&w| f32::from_bits(w))
            .unwrap_or(0.0);
        let en = buf
            .get_float_component(3)
            .and_then(|c| c.first())
            .map(|&w| f32::from_bits(w))
            .unwrap_or(0.0);
        let st = buf
            .get_int32_component(0)
            .and_then(|c| c.first())
            .map(|&w| w as i32)
            .unwrap_or(0);
        if (px - 25.0).abs() > 1.0e-3
            || (pz - 75.0).abs() > 1.0e-3
            || (en - 42.5).abs() > 1.0e-3
            || st != 3
        {
            return Err(format!(
                "WriteToDataSet mismatch: px={px} pz={pz} en={en} st={st}"
            ));
        }
    }
    ds.end_simulate(true)?;

    let mut roundtrip = FNiagaraDataChannelGameDataBuffer::default();
    roundtrip.init(gdata.variables.clone(), false);
    if let Some(src) = ds.get_current_data() {
        roundtrip.append_from_data_set(&compiled, src, [1000.0, 2000.0, 3000.0]);
    }
    if roundtrip.num() != 1 {
        return Err("AppendFromDataSet count mismatch".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataChannelLibrary writer/reader, frame rollover, access contexts, and subscriptions.
fn test_ndc_accessors_and_library() -> Result<(), String> {
    let mut buf = FNiagaraDataChannelGameDataBuffer::default();
    buf.init(
        vec![
            FNDCGameDataVarDesc {
                name: "ImpactPos".to_string(),
                var_type: ENDCGameDataVarType::Position,
            },
            FNDCGameDataVarDesc {
                name: "HitFlag".to_string(),
                var_type: ENDCGameDataVarType::Bool,
            },
            FNDCGameDataVarDesc {
                name: "Kind".to_string(),
                var_type: ENDCGameDataVarType::Enum,
            },
        ],
        true,
    );

    let mut registry = FNiagaraDataChannelWorldRegistry::default();
    registry.register_channel("NDC_Impacts", buf);

    let mut ctx = FNDCAccessContextInst::init("FNDCAccessContext_MapBase");
    ctx.set_single_property(
        "FNDCAccessContext_MapBase",
        "Location",
        FNDCAccessContextValue::Vector([10.0, 20.0, 30.0]),
    )?;
    if ctx
        .set_single_property(
            "FNDCAccessContext_MapBase",
            "Location",
            FNDCAccessContextValue::Int32(5),
        )
        .is_ok()
    {
        return Err("Expected type mismatch error on access context property".to_string());
    }

    let mut writer = UNiagaraDataChannelLibrary::create_data_channel_writer_with_context(
        &registry,
        "NDC_Impacts",
        &ctx,
        2,
        true,
        true,
        false,
        "UnitTest",
    )
    .ok_or_else(|| "Failed to create NDC writer".to_string())?;
    writer.write_position("ImpactPos", 0, [100.0, 200.0, 300.0]);
    writer.write_bool("HitFlag", 0, true);
    writer.write_enum("Kind", 1, 7);
    if let Some(updated) = writer.take_data() {
        registry.commit_channel("NDC_Impacts", updated);
    }

    if UNiagaraDataChannelLibrary::get_data_channel_element_count_with_context(
        &registry,
        "NDC_Impacts",
        &ctx,
        false,
    ) != 2
    {
        return Err("Expected 2 NDC elements on current frame".to_string());
    }

    // Advance frame: data should move to previous frame.
    registry.begin_frame_all();
    let reader =
        UNiagaraDataChannelLibrary::create_data_channel_reader(&registry, "NDC_Impacts", true)
            .ok_or_else(|| "Failed to create previous-frame reader".to_string())?;
    let (pos, ok_pos) = reader.read_position("ImpactPos", 0);
    let (flag, ok_flag) = reader.read_bool("HitFlag", 0);
    let (kind, ok_kind) = reader.read_enum("Kind", 1);
    if !ok_pos || !ok_flag || !ok_kind || (pos[1] - 200.0).abs() > 1.0e-5 || !flag || kind != 7 {
        return Err(format!(
            "Unexpected NDC readback: pos={pos:?} flag={flag} kind={kind}"
        ));
    }

    let tok = UNiagaraDataChannelLibrary::subscribe_to_niagara_data_channel(
        &mut registry,
        "NDC_Impacts",
        "ListenerA",
    )
    .ok_or_else(|| "Subscribe failed".to_string())?;
    if registry.subscriber_count("NDC_Impacts") != 1
        || !UNiagaraDataChannelLibrary::unsubscribe_from_niagara_data_channel(
            &mut registry,
            "NDC_Impacts",
            tok,
        )
        || registry.subscriber_count("NDC_Impacts") != 0
    {
        return Err("Subscribe/unsubscribe lifecycle mismatch".to_string());
    }

    let mut acc = FNDCAccessorBase {
        variable_accessors: vec![
            FNDCVarAccessorBase::new("ImpactPos", ENDCGameDataVarType::Position, true),
            FNDCVarAccessorBase::new("MissingVar", ENDCGameDataVarType::Double, true),
        ],
    };
    let missing = acc.init(
        registry
            .find_channel("NDC_Impacts")
            .ok_or_else(|| "Missing channel".to_string())?,
    );
    if missing != vec!["MissingVar".to_string()] || acc.variable_accessors[0].var_offset != Some(0)
    {
        return Err(format!(
            "Unexpected accessor init result: missing={missing:?}"
        ));
    }
    Ok(())
}

/// Verify volume renderer voxel resolution calculation, bounds expansion, and particle visibility filtering.
fn test_volume_renderer_and_properties() -> Result<(), String> {
    let res = calculate_voxel_resolution([200.0, 100.0, 50.0], 64);
    if res != [64, 32, 16] {
        return Err(format!("Unexpected voxel resolution: {res:?}"));
    }
    let zero_res = calculate_voxel_resolution([0.0, 0.0, 0.0], 64);
    if zero_res != [1, 1, 1] {
        return Err(format!("Zero size must clamp to [1,1,1], got {zero_res:?}"));
    }

    let props = UNiagaraVolumeRendererProperties {
        material_path: Some("/Game/M_SmokeVolume".to_string()),
        source_mode: ENiagaraRendererSourceDataMode::Particles,
        renderer_visibility: 2,
        step_factor: 1.5,
        ..Default::default()
    };
    if !props.is_sim_target_supported(ENiagaraSimTarget::CPUSim)
        || props.is_sim_target_supported(ENiagaraSimTarget::GPUComputeSim)
    {
        return Err("Particle-mode volume renderer should only support CPUSim".to_string());
    }
    let bounds = props.calculate_particle_bounds(
        &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        Some(&[[6.0, 8.0, 0.0]]),
        Some(&[[1.0, 1.0, 1.0]]),
    );
    // Half-diagonal of [6, 8, 0] is length([3, 4, 0]) = 5.0
    if !bounds.valid
        || (bounds.min[0] + 5.0).abs() > 1.0e-4
        || (bounds.max[0] - 15.0).abs() > 1.0e-4
    {
        return Err(format!("Unexpected volume bounds: {bounds:?}"));
    }

    let renderer = FNiagaraRendererVolumes::new(&props, ENiagaraSimTarget::CPUSim, true);
    let dyn_data = renderer
        .generate_dynamic_data(&props, None, 2, None, Some(64), Some([100.0, 100.0, 100.0]))
        .ok_or_else(|| "Expected volume dynamic data".to_string())?;
    let instances = renderer.collect_volume_instances(
        &dyn_data,
        &[
            FVolumeParticleSample {
                position: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 2.0],
                scale: [1.0, 1.0, 1.0],
                visibility_tag: 2,
                resolution_max_axis: 32,
                world_space_size: [100.0, 50.0, 25.0],
            },
            FVolumeParticleSample {
                position: [5.0, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                visibility_tag: 99, // filtered out
                resolution_max_axis: 32,
                world_space_size: [100.0, 100.0, 100.0],
            },
        ],
        5,
    );
    if instances.len() != 1
        || instances[0].voxel_resolution != [32, 16, 8]
        || (instances[0].instance_rotation[3] - 1.0).abs() > 1.0e-5
    {
        return Err(format!("Unexpected volume render instances: {instances:?}"));
    }
    Ok(())
}
