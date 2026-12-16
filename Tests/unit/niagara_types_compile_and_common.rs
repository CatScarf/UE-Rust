use std::sync::Arc;

use niagara::UNiagaraSystem;
use niagara::compiled_data::{
    FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo, FNiagaraVariableBase,
};
use niagara::niagara_async_compile as async_cmp;
use niagara::niagara_common as ncommon;
use niagara::niagara_component::{FNiagaraUserParameterValue, UNiagaraComponent};
use niagara::niagara_data_interface_data_channel_common as ndc_common;
use niagara::niagara_data_interface_property_interface as prop_di;
use niagara::niagara_script::{ENiagaraScriptUsage, FNiagaraVMExecutableDataId, UNiagaraScript};
use niagara::niagara_types as ntypes;

/// Verify DataChannelCommon register packing, layout caching, and PropertyInterface reads.
fn test_data_channel_common_and_property_interface() -> Result<(), String> {
    let packed = ndc_common::FNDIDataChannelRegisterBinding::new(
        7,
        11,
        ndc_common::ENiagaraBaseTypes::Int32,
    );
    if packed.get_function_register_index() != 7
        || packed.get_dataset_register_index() != 11
        || packed.get_data_type() != ndc_common::ENiagaraBaseTypes::Int32
    {
        return Err("NDIDataChannelRegisterBinding bit packing failed".to_string());
    }

    let mut compiled = FNiagaraDataSetCompiledData::new();
    compiled.variables.push(FNiagaraVariableBase {
        name: "Pos".to_string(),
        type_name: "FVector3f".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 3,
            int32_components: 0,
            half_components: 0,
        },
    });
    compiled.variables.push(FNiagaraVariableBase {
        name: "Kind".to_string(),
        type_name: "int32".to_string(),
        layout_info: FNiagaraTypeLayoutInfo {
            float_components: 0,
            int32_components: 1,
            half_components: 0,
        },
    });
    compiled.build_layout();

    let func = ndc_common::FNDIDataChannelFunctionInfo {
        function_name: ndc_common::FN_WRITE.to_string(),
        inputs: vec![
            compiled.variables[0].clone(),
            compiled.variables[1].clone(),
            FNiagaraVariableBase {
                name: "Missing".to_string(),
                type_name: "float".to_string(),
                layout_info: FNiagaraTypeLayoutInfo::default(),
            },
        ],
        outputs: Vec::new(),
    };
    let mgr = ndc_common::FNDIDataChannelLayoutManager::get();
    mgr.reset();
    let (b1, missing1) = mgr.get_layout_info(&func, &compiled);
    let (b2, _) = mgr.get_layout_info(&func, &compiled);
    if !b1.is_valid()
        || !Arc::ptr_eq(&b1, &b2)
        || b1.num_float_components != 3
        || b1.num_int32_components != 1
        || missing1.len() != 1
    {
        return Err("NDIDataChannelLayoutManager binding or dedup failed".to_string());
    }

    let mut cdata = ndc_common::FNDIDataChannelCompiledData::default();
    let idx = cdata.add_function_info(func.clone());
    if idx != 0
        || !cdata.b_calls_write
        || cdata
            .find_function_info_index("Write", &func.inputs, &[])
            .is_none()
    {
        return Err("NDIDataChannelCompiledData tracking failed".to_string());
    }

    let pdi = prop_di::UNiagaraDataInterfacePropertyInterface {
        interface_name: "IWeather".to_string(),
        interface_path: "/Game/Weather/IWeather".to_string(),
        interface_package: "/Game/Weather".to_string(),
        exposed_variables: Vec::new(),
    };
    let mut pinst = pdi.init_per_instance_data();
    pinst.set_property("WindSpeed", FNiagaraUserParameterValue::Float(18.5));
    if !pdi.has_valid_reference()
        || !pinst.per_instance_tick()
        || pinst.read_float("WindSpeed") != (true, 18.5)
        || pinst.tick_generation() != 1
    {
        return Err("PropertyInterface DI instance read failed".to_string());
    }
    Ok(())
}

/// Verify NiagaraTypes LWC conversion, struct byte conversion, and namespace helpers.
fn test_niagara_types_lwc_and_namespaces() -> Result<(), String> {
    let conv = ntypes::FNiagaraLWCConverter::new([1_000_000.0, -500_000.0, 250.0]);
    let sim = conv.convert_world_to_simulation_position([1_000_012.5, -499_995.0, 260.0]);
    let back = conv.convert_simulation_position_to_world(sim);
    if (sim[0] - 12.5).abs() > 1e-4
        || (sim[1] - 5.0).abs() > 1e-4
        || (back[0] - 1_000_012.5).abs() > 1e-3
    {
        return Err("NiagaraLWCConverter round-trip failed".to_string());
    }

    let step = ntypes::FNiagaraStructConversionStep {
        lwc_bytes: 24,
        lwc_offset: 0,
        simulation_bytes: 12,
        simulation_offset: 0,
        conversion_type: ntypes::ENiagaraStructConversionType::Vector3,
    };
    let mut lwc_bytes = Vec::with_capacity(24);
    for v in [1.5f64, -2.25f64, 3.75f64] {
        lwc_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let mut sim_bytes = vec![0u8; 12];
    let mut lwc_out = vec![0u8; 24];
    if !step.copy_to_sim(&lwc_bytes, &mut sim_bytes, 1, 24, 12)
        || !step.copy_from_sim(&sim_bytes, &mut lwc_out, 1, 12, 24)
        || lwc_out != lwc_bytes
    {
        return Err("NiagaraStructConversionStep Vector3 double<->float failed".to_string());
    }

    if ntypes::remove_root_namespace("User.Rate", "User").as_deref() != Some("Rate")
        || ntypes::replace_root_namespace("Emitter.Age", "Emitter", "System").as_deref()
            != Some("System.Age")
        || !ntypes::is_in_external_namespace("NPC.GlobalWind")
        || ntypes::is_in_external_namespace("Particles.Velocity")
        || ntypes::create_stable_version_guid("/Game/FX/NS_Fire") == 0
    {
        return Err("NiagaraTypes namespace or GUID helper failed".to_string());
    }
    Ok(())
}

/// Verify AsyncCompile DDC miss -> compile -> cache -> DDC hit and SystemUpdateContext commits.
fn test_async_compile_and_update_context() -> Result<(), String> {
    let mut ddc = async_cmp::FNiagaraDdcStore::new();
    let compile_id = FNiagaraVMExecutableDataId {
        compiler_version_id: 1,
        base_script_compile_hash: 0xDEAD_BEEF,
        script_usage_type: ENiagaraScriptUsage::ParticleUpdateScript,
        ..FNiagaraVMExecutableDataId::default()
    };
    let make_task = || {
        let pair = async_cmp::FEmitterCompiledScriptPair {
            emitter_name: "Sparks".to_string(),
            script_name: "ParticleUpdate".to_string(),
            compile_id: compile_id.clone(),
            ..async_cmp::FEmitterCompiledScriptPair::default()
        };
        let mut t = async_cmp::FNiagaraAsyncCompileTask::new("/Game/NS_Test", pair, true, true);
        t.raw_bytecode_input = vec![0u8; 32];
        t
    };

    let mut batch1 = async_cmp::FNiagaraActiveCompilationDefault::default();
    batch1.add_task(make_task());
    let done1 = batch1.query_compile_complete(&mut ddc, true);
    let mut scripts = vec![UNiagaraScript::new(
        "ParticleUpdate",
        ENiagaraScriptUsage::ParticleUpdateScript,
    )];
    let applied = batch1.apply(&mut scripts);
    if !done1
        || !batch1.validate_consistent_results()
        || applied != 1
        || !scripts[0].is_ready_to_run()
        || batch1.tasks[0].b_results_from_ddc
    {
        return Err("AsyncCompile cold compile or script apply failed".to_string());
    }

    // Second compile with same compile_id must hit the DDC cache.
    let mut batch2 = async_cmp::FNiagaraActiveCompilationDefault::default();
    batch2.add_task(make_task());
    let done2 = batch2.query_compile_complete(&mut ddc, true);
    if !done2 || !batch2.tasks[0].b_results_from_ddc {
        return Err("AsyncCompile DDC cache hit failed".to_string());
    }

    // SystemUpdateContext revision bump + component reinit + bounds calculation.
    let bounds = ncommon::FNiagaraBounds::from_positions(
        &[[-10.0, 0.0, 0.0], [10.0, 20.0, 0.0]],
        [2.0, 2.0, 2.0],
    );
    if !bounds.b_valid
        || bounds.center() != [0.0, 10.0, 0.0]
        || bounds.extents() != [12.0, 12.0, 2.0]
    {
        return Err("NiagaraBounds computation failed".to_string());
    }
    let sys = Arc::new(UNiagaraSystem::default());
    let mut comps = vec![UNiagaraComponent::with_asset(sys)];
    comps[0].activate(true);
    let mut revisions = ncommon::FNiagaraSystemRevisionMap::new();
    revisions.insert(1u64, 1u32);
    let mut uctx = ncommon::FNiagaraSystemUpdateContext::new(true, false);
    uctx.add_system_revision_bump(1);
    uctx.add_component_to_destroy_instance(0);
    uctx.add_component_to_reinit(0);
    let summary = uctx.commit_update(&mut revisions, &mut comps);
    if summary.revisions_incremented != 1
        || summary.components_destroyed_instance != 1
        || summary.components_reinitialized != 1
        || revisions.get(&1) != Some(&2)
    {
        return Err("NiagaraSystemUpdateContext commit_update failed".to_string());
    }
    Ok(())
}

/// Run all Batch 22 DataChannelCommon, PropertyInterface, Types, AsyncCompile, and Common tests.
pub fn run() -> Result<(), String> {
    test_data_channel_common_and_property_interface()?;
    test_niagara_types_lwc_and_namespaces()?;
    test_async_compile_and_update_context()?;
    niagara_islands_compare_and_shape::run()?;
    Ok(())
}

#[path = "niagara_islands_compare_and_shape.rs"]
mod niagara_islands_compare_and_shape;
