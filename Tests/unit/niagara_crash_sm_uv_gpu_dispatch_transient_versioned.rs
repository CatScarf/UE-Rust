#[path = "niagara_stateless_param_simcache_cap_vec_track_npc_resolver.rs"]
mod niagara_stateless_param_simcache_cap_vec_track_npc_resolver;
use niagara::niagara_crash_reporter_handler::{
    ENiagaraCrashReporterThread, FNiagaraCrashReporterHandler, FNiagaraCrashReporterScope,
};
use niagara::niagara_data_interface_static_mesh_uv_mapping::{
    FStaticMeshUvLodData, FStaticMeshUvMapping,
};
use niagara::niagara_gpu_compute_dispatch_interface::{
    ENiagaraGpuTextureDimension, ENiagaraSystemBlackTexture, FNiagaraGpuComputeDispatchInterface,
};
use niagara::niagara_script_runtime_transient_data::{
    FNiagaraScriptExternalFunctionBindingInfo, FNiagaraScriptResolvedDataInterfaceInfo,
    FNiagaraScriptRuntimeTransientData,
};
use niagara::niagara_uv_quad_tree::FNiagaraUvBox2D;
use niagara::niagara_versioned_object::{
    ENiagaraPythonUpdateScriptReference, FNiagaraVersionedObject,
};

/// Execute unit tests for Batch 57 Niagara runtime support modules.
pub fn run() -> Result<(), String> {
    test_crash_reporter_handler()?;
    test_static_mesh_uv_mapping()?;
    test_gpu_compute_dispatch_interface()?;
    test_script_runtime_transient_data()?;
    test_versioned_object()?;
    niagara_stateless_param_simcache_cap_vec_track_npc_resolver::run()?;
    Ok(())
}

/// Verify per-thread crash reporter stack push/pop, nullptr fallback, and scope enabled capture.
fn test_crash_reporter_handler() -> Result<(), String> {
    let mut handler = FNiagaraCrashReporterHandler::default();
    let disabled_scope = FNiagaraCrashReporterScope::enter(
        &mut handler,
        10,
        ENiagaraCrashReporterThread::Game,
        Some("Ignored"),
    );
    if !handler.current_info.is_empty() {
        return Err("Disabled crash reporter scope should not push".to_string());
    }
    disabled_scope.exit(&mut handler);

    handler.enabled = true;
    let s1 = FNiagaraCrashReporterScope::enter(
        &mut handler,
        10,
        ENiagaraCrashReporterThread::Game,
        Some("NS_Fire"),
    );
    let s2 = FNiagaraCrashReporterScope::enter(
        &mut handler,
        20,
        ENiagaraCrashReporterThread::Render,
        None,
    );
    let expected = "GameThread(10) NS_Fire\nRenderThread(20) nullptr\n";
    if handler.current_info != expected {
        return Err(format!(
            "Crash reporter info mismatch: got {:?}",
            handler.current_info
        ));
    }
    s2.exit(&mut handler);
    if handler.current_info != "GameThread(10) NS_Fire\n" {
        return Err("Crash reporter pop mismatch".to_string());
    }
    s1.exit(&mut handler);
    if !handler.current_info.is_empty() {
        return Err("Crash reporter final pop should clear info".to_string());
    }
    Ok(())
}

/// Verify static mesh UV quadtree validation, point/overlap queries, and box barycentric query.
fn test_static_mesh_uv_mapping() -> Result<(), String> {
    let lod = FStaticMeshUvLodData {
        allow_cpu_access: true,
        num_tex_coords: 2,
        indices: vec![0, 1, 2, 0, 2, 3],
        uvs: vec![
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            vec![[0.0, 0.0], [0.5, 0.0], [0.5, 0.5], [0.0, 0.5]],
        ],
    };
    if !FStaticMeshUvMapping::is_valid_mesh_object(Some(&lod), 1)
        || FStaticMeshUvMapping::is_valid_mesh_object(Some(&lod), 2)
    {
        return Err("StaticMeshUvMapping validation mismatch".to_string());
    }
    let mut mapping = FStaticMeshUvMapping::new(42, 0, 0);
    if !mapping.matches(42, 0, 0) || mapping.matches(99, 0, 0) {
        return Err("StaticMeshUvMapping matches check failed".to_string());
    }
    mapping.build_quad_tree(&lod);
    let hits = mapping.find_overlapping_triangles(&lod, [0.75, 0.25], 1e-4);
    if hits != vec![0] {
        return Err(format!("Expected triangle 0 hit, got {hits:?}"));
    }
    let Some((tri, bary)) = mapping.find_first_triangle(&lod, [0.25, 0.75], 1e-4) else {
        return Err("Expected triangle 1 hit".to_string());
    };
    if tri != 1 || (bary[0] + bary[1] + bary[2] - 1.0).abs() > 1e-6 {
        return Err("StaticMeshUvMapping first triangle barycentric mismatch".to_string());
    }
    let box_hit =
        mapping.find_first_triangle_in_box(&lod, FNiagaraUvBox2D::new([0.6, 0.1], [0.9, 0.4]));
    if box_hit.map(|(t, _)| t) != Some(0) {
        return Err("StaticMeshUvMapping box query mismatch".to_string());
    }
    Ok(())
}

/// Verify system black textures, SRVs, empty UAV pool, and default buffer SRVs.
fn test_gpu_compute_dispatch_interface() -> Result<(), String> {
    let mut dispatch = FNiagaraGpuComputeDispatchInterface::new(15, 3);
    if dispatch.get_black_texture(ENiagaraGpuTextureDimension::Texture3D)
        != ENiagaraSystemBlackTexture::VolumetricBlack
    {
        return Err("Black texture 3D mapping mismatch".to_string());
    }
    let srv = dispatch.get_black_texture_srv(ENiagaraGpuTextureDimension::TextureCubeArray);
    if srv.resource_name != "SystemTextures.CubeArrayBlack" || srv.is_uav {
        return Err("Black texture SRV mismatch".to_string());
    }
    let tex_uav =
        dispatch.get_empty_texture_uav("PF_FloatRGBA", ENiagaraGpuTextureDimension::Texture2D);
    let buf_uav = dispatch.get_empty_buffer_uav("PF_R32_UINT");
    let buf_srv = dispatch.get_empty_buffer_srv("PF_R32_FLOAT");
    if !tex_uav.is_uav
        || !buf_uav.is_buffer
        || buf_srv.is_uav
        || dispatch.empty_uav_pool_requests != 2
        || dispatch.default_buffer_srv_requests != 1
    {
        return Err("GpuComputeDispatchInterface resource view mismatch".to_string());
    }
    Ok(())
}

/// Verify VM external function binding resolution, UserPtrIdx filtering, and warning counters.
fn test_script_runtime_transient_data() -> Result<(), String> {
    let resolved = vec![
        FNiagaraScriptResolvedDataInterfaceInfo {
            name: "CurveA".to_string(),
            compile_name: "CurveA_Compile".to_string(),
            resolved_source_path: "/Game/CurveA".to_string(),
            user_ptr_idx: -1,
        },
        FNiagaraScriptResolvedDataInterfaceInfo {
            name: "UserDI".to_string(),
            compile_name: "UserDI_Compile".to_string(),
            resolved_source_path: "/Game/UserDI".to_string(),
            user_ptr_idx: 0,
        },
        FNiagaraScriptResolvedDataInterfaceInfo {
            name: "NullDI".to_string(),
            compile_name: "NullDI_Compile".to_string(),
            resolved_source_path: "/Game/NullDI".to_string(),
            user_ptr_idx: -1,
        },
    ];
    let funcs = vec![
        FNiagaraScriptExternalFunctionBindingInfo {
            name: "Sample".to_string(),
            owner_name: "CurveA_Compile".to_string(),
            num_outputs: 1,
        },
        FNiagaraScriptExternalFunctionBindingInfo {
            name: "ReadUser".to_string(),
            owner_name: "UserDI_Compile".to_string(),
            num_outputs: 1,
        },
        FNiagaraScriptExternalFunctionBindingInfo {
            name: "Missing".to_string(),
            owner_name: "NullDI_Compile".to_string(),
            num_outputs: 1,
        },
    ];
    let mut owned = FNiagaraScriptRuntimeTransientData::new_owned(
        vec![
            Some("DICurveA".to_string()),
            Some("DIUser".to_string()),
            None,
        ],
        &resolved,
        &funcs,
        false,
    );
    if owned.called_vm_external_function_bindings.len() != 3
        || owned.called_vm_external_function_bindings[0].data_interface_slot != Some(0)
        || owned.called_vm_external_function_bindings[1]
            .data_interface_slot
            .is_some()
        || owned.null_di_warning_count != 1
        || owned.mismatch_warning_count != 0
    {
        return Err("ScriptRuntimeTransientData binding mismatch".to_string());
    }
    owned.release();
    if owned.parameter_store_bound {
        return Err("Owned parameter store should unbind on release".to_string());
    }
    let mut cooked = FNiagaraScriptRuntimeTransientData::new_cooked(
        vec![Some("DICurveA".to_string())],
        &resolved,
        &funcs,
    );
    cooked.release();
    if !cooked.parameter_store_bound || cooked.mismatch_warning_count != 1 {
        return Err("Cooked ScriptRuntimeTransientData behavior mismatch".to_string());
    }
    Ok(())
}

/// Verify asset version lifecycle, sorting, metadata accessors, exposure, and disable pruning.
fn test_versioned_object() -> Result<(), String> {
    let mut obj = FNiagaraVersionedObject::default();
    obj.enable_versioning();
    if !obj.is_versioning_enabled() || obj.get_all_available_versions().len() != 1 {
        return Err("EnableVersioning should create initial 1.0 version".to_string());
    }
    let v2 = obj.add_new_version(2, 0);
    let v1_5 = obj.add_new_version(1, 5);
    if let Some(acc) = obj.get_version_data_accessor_mut(v2) {
        acc.version_change_description = "Improved noise".to_string();
        acc.update_script_execution_type = ENiagaraPythonUpdateScriptReference::DirectTextEntry;
        acc.python_update_script = "upgrade(args)".to_string();
    }
    let sorted = obj.get_all_available_versions();
    if sorted.len() != 3 || (sorted[1].major_version, sorted[1].minor_version) != (1, 5) {
        return Err("Version sorting mismatch".to_string());
    }
    if !obj.expose_version(v2) || obj.get_exposed_version().map(|v| v.major_version) != Some(2) {
        return Err("ExposeVersion mismatch".to_string());
    }
    if !obj.delete_version(v1_5) {
        return Err("DeleteVersion failed".to_string());
    }
    obj.disable_versioning(v2);
    if obj.is_versioning_enabled() || obj.get_all_available_versions().len() != 1 {
        return Err("DisableVersioning prune mismatch".to_string());
    }
    Ok(())
}
