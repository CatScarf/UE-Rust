#[path = "niagara_mid_mpc_task_priority_array_mesh_gpu_proxy.rs"]
mod niagara_mid_mpc_task_priority_array_mesh_gpu_proxy;
use niagara::compiled_data::{
    ENiagaraSimTarget, FNiagaraDataSetCompiledData, FNiagaraVariableBase,
    FNiagaraVariableLayoutInfo,
};
use niagara::dataset::FNiagaraDataSet;
use niagara::niagara_component_leak_detector as leak_det;
use niagara::niagara_data_interface_emitter_binding as em_bind;
use niagara::niagara_data_interface_grid2d_collection_reader as g2d_reader;
use niagara::niagara_data_manager_static_mesh as sm_mgr;
use niagara::niagara_lwc_helper as lwc;
use std::sync::Arc;

/// Execute unit tests for LWCHelper, EmitterBinding, StaticMesh DataManager, Grid2DReader, and LeakDetector.
pub fn run() -> Result<(), String> {
    test_lwc_helper()?;
    test_emitter_binding()?;
    test_static_mesh_data_manager()?;
    test_grid2d_collection_reader()?;
    test_component_leak_detector()?;
    niagara_mid_mpc_task_priority_array_mesh_gpu_proxy::run()?;
    Ok(())
}

/// Verify LWC CPU DataSet rebasing, GPU job chunking, and interpolated Previous parameter rebasing.
fn test_lwc_helper() -> Result<(), String> {
    let mut cd = FNiagaraDataSetCompiledData::new();
    cd.sim_target = ENiagaraSimTarget::CPUSim;
    cd.variables.push(FNiagaraVariableBase {
        name: "Position".to_string(),
        type_name: "Position".to_string(),
        ..Default::default()
    });
    let mut l0 = FNiagaraVariableLayoutInfo::default();
    l0.layout_info.float_components = 3;
    l0.set_float_component_start(0)?;
    cd.variable_layouts.push(l0);
    cd.total_float_components = 3;

    let mut ds = FNiagaraDataSet::new();
    ds.init(Some(Arc::new(cd.clone())), 2);
    {
        let buf = ds.begin_simulate(true)?;
        buf.allocate(2, false);
        buf.set_num_instances(2);
        for axis in 0..3 {
            if let Some(comp) = buf.get_float_component_mut(axis) {
                comp[0] = (10.0f32 + axis as f32).to_bits();
                comp[1] = (20.0f32 + axis as f32).to_bits();
            }
        }
    }
    ds.end_simulate(true)?;

    lwc::rebase_data_set_instance([1.0, 2.0, 3.0], &mut ds, 0);
    lwc::rebase_data_set([100.0, 0.0, -10.0], &mut ds);
    let cur = ds
        .get_current_data()
        .ok_or_else(|| "Missing current dataset after rebase".to_string())?;
    let x0 = f32::from_bits(cur.get_float_component(0).map_or(0, |s| s[0]));
    let z1 = f32::from_bits(cur.get_float_component(2).map_or(0, |s| s[1]));
    if (x0 - 111.0).abs() > 1e-4 || (z1 - 12.0).abs() > 1e-4 {
        return Err(format!("LWC DataSet rebase mismatch: x0={x0} z1={z1}"));
    }

    let jobs = lwc::build_gpu_rebase_jobs([1.0, 2.0, 3.0], &cd, 32, 2, 0, 1);
    if jobs.len() != 1 || jobs[0].position_component_offsets != vec![0] {
        return Err(format!("GPU LWC rebase jobs mismatch: {jobs:?}"));
    }

    let mut store = vec![0u8; 12];
    store[0..4].copy_from_slice(&5.0f32.to_le_bytes());
    let n = lwc::rebase_interpolated_position_parameters(
        [10.0, 20.0, 30.0],
        &["User.Origin"],
        &[lwc::FParamOffsetEntry {
            name: "Previous.User.Origin".to_string(),
            offset_bytes: 0,
            size_bytes: 12,
        }],
        &mut store,
    );
    let shifted_x = f32::from_le_bytes([store[0], store[1], store[2], store[3]]);
    if n != 1 || (shifted_x - 15.0).abs() > 1e-4 {
        return Err(format!(
            "Interpolated param rebase mismatch: n={n} x={shifted_x}"
        ));
    }
    Ok(())
}

/// Verify FNiagaraDataInterfaceEmitterBinding Self, system-script fallback, and case-insensitive Other lookup.
fn test_emitter_binding() -> Result<(), String> {
    let candidates = vec![
        em_bind::FEmitterBindingCandidate {
            emitter_id: 1,
            unique_emitter_name: "Sparks".to_string(),
            is_enabled: true,
        },
        em_bind::FEmitterBindingCandidate {
            emitter_id: 2,
            unique_emitter_name: "Smoke".to_string(),
            is_enabled: true,
        },
    ];
    let resolved_dis = vec![em_bind::FResolvedDISourceEmitter {
        data_interface_id: 77,
        compile_name: "Emitter.MyDI".to_string(),
        resolved_source_emitter_name: "Smoke".to_string(),
        owner_emitter_id: None,
    }];
    let self_bind = em_bind::FNiagaraDataInterfaceEmitterBinding {
        binding_mode: em_bind::ENiagaraDataInterfaceEmitterBindingMode::SelfEmitter,
        emitter_name: String::new(),
    };
    if self_bind.resolve_unique_name(77, None, &candidates, &resolved_dis) != "Smoke"
        || self_bind.resolve_unique_name(99, None, &candidates, &resolved_dis) != "Self"
    {
        return Err("Self emitter binding resolution mismatch".to_string());
    }
    let other_bind = em_bind::FNiagaraDataInterfaceEmitterBinding {
        binding_mode: em_bind::ENiagaraDataInterfaceEmitterBindingMode::Other,
        emitter_name: "sparks".to_string(),
    };
    if other_bind
        .resolve(77, None, &candidates, &resolved_dis)
        .map(|c| c.emitter_id)
        != Some(1)
    {
        return Err("Case-insensitive Other emitter binding failed".to_string());
    }
    Ok(())
}

/// Verify UNiagaraDataManagerStaticMesh slot allocation, ref-count pruning, free-slot reuse, and 16B GPU buffer.
fn test_static_mesh_data_manager() -> Result<(), String> {
    if std::mem::size_of::<sm_mgr::FNiagaraSharedDataGPUStaticMesh>() != 16 {
        return Err("FNiagaraSharedDataGPUStaticMesh must be 16 bytes".to_string());
    }
    let mut mgr = sm_mgr::UNiagaraDataManagerStaticMesh::default();
    let h0 = mgr.get_or_create_shared_mesh_data(100, 10);
    let h1 = mgr.get_or_create_shared_mesh_data(200, 20);
    if h0.id.index != 0 || h1.id.index != 1 || mgr.num_slots != 2 {
        return Err("StaticMesh DataManager slot allocation mismatch".to_string());
    }
    mgr.rt_proxy.pre_tick(|prim| {
        Some(sm_mgr::FStaticMeshPrimitiveSceneEntry {
            distance_field_index: Some(prim as i32 * 2),
            primitive_index: prim as i32,
        })
    });
    let buf = mgr
        .rt_proxy
        .gpu_buffer
        .as_ref()
        .ok_or_else(|| "Missing GPU buffer after PreTick".to_string())?;
    if buf.len() != 2 || buf[1].distance_field_index != 40 {
        return Err(format!("StaticMesh RTProxy GPU buffer mismatch: {buf:?}"));
    }
    mgr.rt_proxy.end_frame();

    // Drop h0 -> EndFrame frees slot 0; next allocation reuses slot 0 with tag 1.
    drop(h0);
    let removed = mgr.end_frame(|_| true);
    let h2 = mgr.get_or_create_shared_mesh_data(300, 30);
    if removed != vec![10] || h2.id.index != 0 || h2.id.acquire_tag != 1 {
        return Err(format!(
            "StaticMesh slot reuse mismatch: removed={removed:?} h2={:?}",
            h2.id
        ));
    }
    drop(h1);
    drop(h2);
    Ok(())
}

/// Verify Grid2DCollectionReader indirection default, attribute mismatch warning, late bind, and filter.
fn test_grid2d_collection_reader() -> Result<(), String> {
    let mut reader = g2d_reader::UNiagaraDataInterfaceGrid2DCollectionReader {
        emitter_name: "Sim2D".to_string(),
        di_name: "Grid2D".to_string(),
        ..Default::default()
    };
    if !reader.use_indirection {
        return Err("Grid2DCollectionReader must default use_indirection=true".to_string());
    }
    let targets = vec![g2d_reader::FGrid2DCollectionTargetDescriptor {
        unique_emitter_name: "Sim2D".to_string(),
        compile_name: "Emitter.Grid2D".to_string(),
        proxy_id: 55,
        num_attributes: 2,
        instance_num_attributes: Some(4),
    }];
    reader.init_per_instance_data(1, &targets);
    if !reader.instances_gt[&1].warned_attribute_mismatch || reader.instances_rt[&1] != Some(55) {
        return Err("Grid2DCollectionReader binding or mismatch warning failed".to_string());
    }
    let mut fns = vec![
        "GetFloatValue".to_string(),
        "GetPreviousVector4Value".to_string(),
        "SetNumCells".to_string(),
    ];
    g2d_reader::UNiagaraDataInterfaceGrid2DCollectionReader::filter_reader_functions(&mut fns);
    if fns != vec!["GetFloatValue"] {
        return Err(format!("Grid2DReader function filter mismatch: {fns:?}"));
    }
    Ok(())
}

/// Verify FNiagaraComponentLeakDetector growth threshold, PostGC total leak, false-positive detection, and scalability.
fn test_component_leak_detector() -> Result<(), String> {
    let mut det = leak_det::FNiagaraComponentLeakDetector {
        config: leak_det::FLeakDetectorConfig {
            enabled: true,
            tick_delta_seconds: 1.0,
            growth_count_threshold: 2,
            ..Default::default()
        },
        ..Default::default()
    };
    let mk = |active: bool| leak_det::FLeakDetectorComponentSample {
        system_name: "NS_Leak".to_string(),
        in_target_world: true,
        free_in_pool: false,
        is_active: active,
        is_execution_active: active,
        max_system_instances_limit: 1,
    };
    det.tick(1.0, &[mk(true)]);
    det.tick(2.0, &[mk(true), mk(true)]);
    // Active grew twice (threshold=2) AND exceeded scalability limit (2 > 1) -> 2 immediate warnings.
    if det.warnings.len() != 2 {
        return Err(format!(
            "Expected 2 immediate leak/scalability warnings, got {:?}",
            det.warnings
        ));
    }
    det.report_leaks();
    // Total leak reported on PostGC -> 3rd warning.
    if det.warnings.len() != 3 {
        return Err(format!(
            "Expected PostGC total leak warning, got {:?}",
            det.warnings
        ));
    }
    // Count shrinks -> triggers immediate false-positive warning for active leak.
    det.tick(3.0, &[mk(false)]);
    if det.warnings.len() != 4 || !det.warnings[3].1.contains("invalid active component leak") {
        return Err(format!(
            "Expected false-positive leak warning, got {:?}",
            det.warnings
        ));
    }
    Ok(())
}
