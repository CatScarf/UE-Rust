#[path = "niagara_crash_sm_uv_gpu_dispatch_transient_versioned.rs"]
mod niagara_crash_sm_uv_gpu_dispatch_transient_versioned;
use niagara::niagara_data_interface_skeletal_mesh_uv_mapping::{
    FSkelMeshUvLodData, FSkeletalMeshUvMapping,
};
use niagara::niagara_mesh_uv_mapping::{FMeshUvMapping, FMeshUvMappingUsage};
use niagara::niagara_render_graph_utils::{
    FNiagaraPooledRWBuffer, FNiagaraPooledRWTexture, FPooledTextureDesc,
};
use niagara::niagara_scene_component_utils as sc_utils;
use niagara::niagara_system_instance_controller_access::{
    FDeferredNiagaraVariableValue, FNiagaraSystemInstanceControllerAccess,
};
use ue_core::transform::FTransform;

/// Execute unit tests for ControllerAccess, MeshUvMapping, SkelMeshUvMapping, RenderGraphUtils, and SceneComponentUtils.
pub fn run() -> Result<(), String> {
    test_controller_access()?;
    test_mesh_and_skel_uv_mapping()?;
    test_render_graph_utils()?;
    test_scene_component_utils()?;
    Ok(())
}

/// Verify FNiagaraSystemInstanceControllerAccess init guard, release, and deferred variable overrides.
fn test_controller_access() -> Result<(), String> {
    let mut ctrl = FNiagaraSystemInstanceControllerAccess::create();
    if !FNiagaraSystemInstanceControllerAccess::initialize(
        &mut ctrl,
        "NS_Beam",
        FTransform::identity(),
        [0.0, 0.0, 0.0],
    ) {
        return Err("ControllerAccess initialize failed on fresh controller".to_string());
    }
    if FNiagaraSystemInstanceControllerAccess::initialize(
        &mut ctrl,
        "NS_Beam",
        FTransform::identity(),
        [0.0, 0.0, 0.0],
    ) {
        return Err("ControllerAccess allowed double-initialize without release".to_string());
    }
    FNiagaraSystemInstanceControllerAccess::set_variable_deferred_double(&mut ctrl, "Speed", 4.5);
    if ctrl.deferred_variables.get("Speed") != Some(&FDeferredNiagaraVariableValue::Float(4.5)) {
        return Err("ControllerAccess deferred double->float override mismatch".to_string());
    }
    FNiagaraSystemInstanceControllerAccess::release(&mut ctrl);
    if ctrl.has_active_instance || !ctrl.deferred_variables.is_empty() {
        return Err("ControllerAccess release did not clear state".to_string());
    }
    Ok(())
}

/// Verify FMeshUvMapping refcounted CPU/GPU quadtree build and FSkeletalMeshUvMapping barycentric hit.
fn test_mesh_and_skel_uv_mapping() -> Result<(), String> {
    let lod = FSkelMeshUvLodData {
        allow_cpu_access: true,
        num_tex_coords: 1,
        indices: vec![0, 1, 2],
        uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]],
    };
    if !FSkeletalMeshUvMapping::is_valid_mesh_object(Some(&lod), 0)
        || FSkeletalMeshUvMapping::is_valid_mesh_object(Some(&lod), 1)
    {
        return Err("SkelMeshUvMapping validation mismatch".to_string());
    }
    let mut skel_uv = FSkeletalMeshUvMapping::new(42, 0, 0);
    skel_uv.build_quad_tree(&lod);
    let (tri, bary) = skel_uv
        .find_first_triangle(&lod, [0.25, 0.25], 1e-4)
        .ok_or_else(|| "SkelMeshUvMapping missed triangle at (0.25, 0.25)".to_string())?;
    if tri != 0 || (bary[0] - 0.5).abs() > 1e-5 || (bary[1] - 0.25).abs() > 1e-5 {
        return Err(format!(
            "SkelMeshUvMapping barycentric mismatch: tri={tri} bary={bary:?}"
        ));
    }

    let mut mapping = FMeshUvMapping::new(0, 0);
    let gpu_usage = FMeshUvMappingUsage {
        requires_cpu_access: false,
        requires_gpu_access: true,
    };
    mapping.register_user(gpu_usage, |m| {
        m.insert_triangle_uvs(0, [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    });
    if !mapping.is_used() || mapping.frozen_quad_tree_proxy.is_none() {
        return Err("MeshUvMapping did not build GPU quadtree proxy".to_string());
    }
    mapping.unregister_user(gpu_usage);
    if !mapping.can_be_destroyed() || mapping.frozen_quad_tree_proxy.is_some() {
        return Err("MeshUvMapping did not release resources on zero refcount".to_string());
    }
    Ok(())
}

/// Verify FNiagaraPooledRWBuffer and FNiagaraPooledRWTexture lifecycle and 3D copy validation.
fn test_render_graph_utils() -> Result<(), String> {
    let mut buf = FNiagaraPooledRWBuffer::default();
    buf.initialize("GridBuffer", "PF_R32_FLOAT", 4, 256);
    if !buf.is_valid()
        || buf.num_bytes != 1024
        || !buf.get_or_create_srv()
        || !buf.get_or_create_uav()
    {
        return Err("PooledRWBuffer init/SRV/UAV mismatch".to_string());
    }
    buf.end_graph_usage();
    if buf.transient_srv_created || buf.transient_uav_created {
        return Err("PooledRWBuffer EndGraphUsage did not clear transient flags".to_string());
    }

    let desc = FPooledTextureDesc {
        is_texture_3d: true,
        format: "PF_FloatRGBA".to_string(),
        extent: [16, 16],
        depth: 16,
        num_mips: 1,
        array_size: 1,
        bytes_per_pixel: 8,
    };
    let mut tex = FNiagaraPooledRWTexture::default();
    tex.initialize("VolumeTex", desc.clone());
    if !tex.copy_to_texture(&desc) || tex.copy_pass_count != 1 {
        return Err("PooledRWTexture CopyToTexture failed on matching 3D desc".to_string());
    }
    Ok(())
}

/// Verify FNiagaraActorSceneComponentUtils parent recursion and StaticMesh resolution.
fn test_scene_component_utils() -> Result<(), String> {
    let parent_actor = sc_utils::FNiagaraSceneActorDesc {
        actor_id: 1,
        is_static_mesh_actor: false,
        root_static_mesh_component: None,
        components: vec![sc_utils::FNiagaraSceneStaticMeshNode {
            component_id: 101,
            static_mesh_id: Some(9001),
            primitive_scene_id: 7,
            component_to_world: FTransform {
                translation: [1.0, 2.0, 3.0],
                ..FTransform::identity()
            },
            instance_transforms: vec![FTransform::identity()],
            physics_linear_velocity: [10.0, 0.0, 0.0],
            lod_override_color_counts: vec![24],
        }],
        parent_actor_id: None,
    };
    let child_actor = sc_utils::FNiagaraSceneActorDesc {
        actor_id: 2,
        is_static_mesh_actor: false,
        root_static_mesh_component: None,
        components: Vec::new(),
        parent_actor_id: Some(1),
    };
    let all = [parent_actor.clone(), child_actor.clone()];
    let no_rec = sc_utils::FNiagaraActorSceneComponentUtils::resolve_static_mesh_from_object(
        sc_utils::FStaticMeshResolveSource::Actor(&child_actor, &all),
        false,
    );
    let with_rec = sc_utils::FNiagaraActorSceneComponentUtils::resolve_static_mesh_from_object(
        sc_utils::FStaticMeshResolveSource::Actor(&child_actor, &all),
        true,
    );
    if no_rec.static_mesh_id.is_some() || with_rec.static_mesh_id != Some(9001) {
        return Err("SceneComponentUtils parent recursion resolution mismatch".to_string());
    }
    niagara_crash_sm_uv_gpu_dispatch_transient_versioned::run()?;
    Ok(())
}
