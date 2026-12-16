#[path = "niagara_emitter_state_ndc_ctx_msg_base_precompile_bool_arr.rs"]
mod niagara_emitter_state_ndc_ctx_msg_base_precompile_bool_arr;
use niagara::niagara_baker_output::UNiagaraBakerOutput;
use niagara::niagara_baker_output_sim_cache::UNiagaraBakerOutputSimCache;
use niagara::niagara_baker_output_static_mesh::UNiagaraBakerOutputStaticMesh;
use niagara::niagara_compile_hash_visitor::FNiagaraCompileHashVisitor;
use niagara::niagara_data_manager_static_mesh::UNiagaraDataManagerStaticMesh;
use niagara::niagara_shared_data_utilities::get_or_create_shared_data_static_mesh;
use niagara::niagara_stateless_module_common::{
    FNiagaraStatelessSystemScaleBuildData, FStatelessPhysicsBuildData, direction_to_quat,
};

/// Execute unit tests for Batch 67 compile hash visitor, shared data utils, stateless common, and baker SM/SimCache.
pub fn run() -> Result<(), String> {
    test_compile_hash_visitor()?;
    test_shared_data_utilities()?;
    test_stateless_module_common()?;
    test_baker_static_mesh_and_sim_cache()?;
    niagara_emitter_state_ndc_ctx_msg_base_precompile_bool_arr::run()?;
    Ok(())
}

/// Verify FNiagaraCompileHashVisitor path sanitization and deterministic hash updates.
fn test_compile_hash_visitor() -> Result<(), String> {
    let mut visitor = FNiagaraCompileHashVisitor {
        log_compile_id_generation: true,
        ..Default::default()
    };
    let h0 = visitor.hash_state;
    visitor.update_shader_file("/Plugin/FX/Niagara.ush", "ABCDEF1234");
    if visitor.hash_state == h0
        || visitor.values[0].property_keys != vec!["_Plugin_FX_Niagara_ush".to_string()]
        || visitor.values[0].property_values != vec!["ABCDEF1234".to_string()]
    {
        return Err("CompileHashVisitor UpdateShaderFile mismatch".to_string());
    }
    Ok(())
}

/// Verify GetOrCreateSharedData_StaticMesh registration with UNiagaraDataManagerStaticMesh.
fn test_shared_data_utilities() -> Result<(), String> {
    let mut mgr = UNiagaraDataManagerStaticMesh::default();
    let reg = get_or_create_shared_data_static_mesh(&mut mgr, 500, 11, &[1, 2, 1]);
    if reg.shared_data.component_id != 500
        || reg.shared_data.primitive_id != 11
        || reg.registered_referencing_components != vec![1, 2]
    {
        return Err("SharedDataUtilities static mesh registration mismatch".to_string());
    }
    Ok(())
}

/// Verify DirectionToQuat for +Z, -Z antiparallel PI-around-Y, and +X orthogonal directions.
fn test_stateless_module_common() -> Result<(), String> {
    if FNiagaraStatelessSystemScaleBuildData::get_name() != "NiagaraStatelessSystemScaleBuildData"
        || FStatelessPhysicsBuildData::get_name() != "FPhysicsBuildData"
    {
        return Err("Stateless build data names mismatch".to_string());
    }
    let q_z = direction_to_quat([0.0, 0.0, 1.0]);
    if (q_z[3] - 1.0).abs() > 1e-5 {
        return Err(format!(
            "+Z direction should yield identity quat, got {q_z:?}"
        ));
    }
    let q_neg_z = direction_to_quat([0.0, 0.0, -1.0]);
    if (q_neg_z[1] - 1.0).abs() > 1e-5 || q_neg_z[3].abs() > 1e-5 {
        return Err(format!(
            "-Z direction should yield PI around Y, got {q_neg_z:?}"
        ));
    }
    let q_x = direction_to_quat([1.0, 0.0, 0.0]);
    let norm = (q_x[0] * q_x[0] + q_x[1] * q_x[1] + q_x[2] * q_x[2] + q_x[3] * q_x[3]).sqrt();
    if (norm - 1.0).abs() > 1e-5 {
        return Err(format!("+X direction quat not normalized: {q_x:?}"));
    }
    Ok(())
}

/// Verify StaticMesh and SimCache baker outputs equality and MakeOutputName.
fn test_baker_static_mesh_and_sim_cache() -> Result<(), String> {
    let sm = UNiagaraBakerOutputStaticMesh {
        base: UNiagaraBakerOutput::new("Debris"),
        name_number: 4,
    };
    let sc = UNiagaraBakerOutputSimCache {
        base: UNiagaraBakerOutput::new("Cache"),
        name_number: 7,
    };
    if !sm.equals(&sm)
        || sm.make_output_name() != "StaticMesh_4"
        || !sc.equals(&sc)
        || sc.make_output_name() != "SimCache_7"
    {
        return Err("Baker StaticMesh/SimCache output mismatch".to_string());
    }
    Ok(())
}
