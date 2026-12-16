mod niagara_scene_proxy_render_data_and_textures;
use niagara::niagara_data_interface as di_base;
use niagara::niagara_data_interface_console_variable::UNiagaraDataInterfaceConsoleVariable;
use niagara::niagara_data_interface_mesh_renderer_info::{
    FMeshRendererPropertiesSnapshot, UNiagaraDataInterfaceMeshRendererInfo,
};
use niagara::niagara_data_interface_occlusion::UNiagaraDataInterfaceOcclusion;
use niagara::niagara_data_interface_sprite_renderer_info::{
    FSpriteRendererPropertiesSnapshot, UNiagaraDataInterfaceSpriteRendererInfo,
};
use niagara::niagara_platform_set::{FNiagaraCVarValue, FNiagaraPlatformSet};
use niagara::renderer_properties::ENiagaraRendererSourceDataMode;
use niagara::sprite_props::{ENiagaraSpriteAlignment, ENiagaraSpriteFacingMode};

/// Execute unit tests for DI base, console variable DI, mesh/sprite renderer info DIs, and occlusion DI.
pub fn run() -> Result<(), String> {
    test_di_base()?;
    test_console_variable_di()?;
    test_mesh_and_sprite_renderer_info_dis()?;
    test_occlusion_di()?;
    niagara_scene_proxy_render_data_and_textures::run()?;
    Ok(())
}

/// Verify FNDIStageTickHandler dedup, MakeObjectNameForParameter CRC32, validation, and shader binding queries.
fn test_di_base() -> Result<(), String> {
    let mut handler = di_base::FNDIStageTickHandler::default();
    handler.init(
        "ParticleUpdate",
        &[
            di_base::FNDIStageTickCandidate {
                data_interface_id: 10,
                instance_data_index: 0,
                has_pre_stage_tick: true,
                has_post_stage_tick: false,
            },
            di_base::FNDIStageTickCandidate {
                data_interface_id: 10, // duplicate DI instance
                instance_data_index: 0,
                has_pre_stage_tick: true,
                has_post_stage_tick: true,
            },
            di_base::FNDIStageTickCandidate {
                data_interface_id: 20,
                instance_data_index: 3,
                has_pre_stage_tick: false,
                has_post_stage_tick: true,
            },
        ],
    );
    let mut pre = Vec::new();
    let mut post = Vec::new();
    handler.pre_stage_tick(|i| pre.push(i));
    handler.post_stage_tick(|i| post.push(i));
    if pre != vec![0] || post != vec![3] {
        return Err(format!(
            "Stage tick dedup mismatch: pre={pre:?} post={post:?}"
        ));
    }

    let simple = di_base::UNiagaraDataInterfaceBase::make_object_name_for_parameter(
        "NiagaraDataInterfaceCurve",
        "User.MyCurve",
    );
    if simple != "NiagaraDataInterfaceCurve_User_MyCurve" {
        return Err(format!("Unexpected simple DI object name: {simple}"));
    }
    let hashed = di_base::UNiagaraDataInterfaceBase::make_object_name_for_parameter(
        "NiagaraDataInterfaceCurve",
        "User.My Curve!",
    );
    if !hashed.starts_with("NiagaraDataInterfaceCurve_User_My_Curve__") || hashed.len() != 49 {
        return Err(format!("Unexpected CRC-suffixed DI object name: {hashed}"));
    }

    let available = vec![di_base::FNiagaraDIFunctionSig {
        name: "Sample".to_string(),
        input_types: vec!["Float".to_string()],
        output_types: vec!["Float".to_string()],
    }];
    if di_base::UNiagaraDataInterfaceBase::validate_function(
        &available,
        &di_base::FNiagaraDIFunctionSig {
            name: "Sample".to_string(),
            input_types: vec!["Int".to_string()],
            output_types: vec!["Float".to_string()],
        },
    ) != di_base::ENDIFunctionValidationResult::ParameterMismatch
    {
        return Err("Expected ParameterMismatch validation result".to_string());
    }
    if di_base::UNiagaraDataInterfaceBase::validate_function(
        &available,
        &di_base::FNiagaraDIFunctionSig {
            name: "Unknown".to_string(),
            input_types: Vec::new(),
            output_types: Vec::new(),
        },
    ) != di_base::ENDIFunctionValidationResult::UnknownFunction
    {
        return Err("Expected UnknownFunction validation result".to_string());
    }

    let ctx = di_base::FNiagaraDISetShaderParametersContext {
        resource_offsets: vec![16, 48],
        parameter_ranges: vec![di_base::FShaderParamBindingRange {
            byte_offset: 8,
            byte_size: 4,
        }],
        struct_includes: vec![di_base::FNiagaraDIStructIncludeInfo {
            struct_name: "FMyDIParams".to_string(),
            parameter_offset: 32,
        }],
        ..Default::default()
    };
    if !ctx.is_resource_bound(16)
        || !ctx.is_parameter_bound(10)
        || ctx.is_parameter_bound(12)
        || !ctx.is_struct_bound(12, 8)
        || ctx.get_parameter_included_struct("FMyDIParams") != Some(32)
    {
        return Err("SetShaderParametersContext query mismatch".to_string());
    }
    Ok(())
}

/// Verify ConsoleVariable DI live CVar reads, GPU uint32 packing, and HLSL generation.
fn test_console_variable_di() -> Result<(), String> {
    FNiagaraPlatformSet::set_cvar("r.NiagaraTestFloat", FNiagaraCVarValue::Float(2.75));
    FNiagaraPlatformSet::set_cvar("r.NiagaraTestInt", FNiagaraCVarValue::Int(42));
    FNiagaraPlatformSet::set_cvar("r.NiagaraTestBool", FNiagaraCVarValue::Bool(true));

    let mut di = UNiagaraDataInterfaceConsoleVariable {
        b_used_with_gpu_script: true,
        ..Default::default()
    };
    di.init_per_instance_data(
        1,
        &[
            ("GetConsoleVariableFloat", "r.NiagaraTestFloat"),
            ("GetConsoleVariableInt", "r.NiagaraTestInt"),
            ("GetConsoleVariableBool", "r.NiagaraTestBool"),
            ("GetConsoleVariableFloat", "r.DoesNotExist"),
        ],
    );
    di.per_instance_tick(1);
    let packed = di.provide_per_instance_data_for_rt(1);
    di.consume_per_instance_data_from_gt(1, packed.clone());
    if packed.len() != 8
        || packed[0] != 1
        || (f32::from_bits(packed[1]) - 2.75).abs() > 1.0e-5
        || packed[2] != 1
        || packed[3] as i32 != 42
        || packed[4] != 1
        || packed[5] != 1
        || packed[6] != 0
    {
        return Err(format!("Unexpected packed GPU CVar buffer: {packed:?}"));
    }

    let (ok_f, off_f) = di
        .bind_vm_function(1, "GetConsoleVariableFloat", "r.NiagaraTestFloat")
        .ok_or_else(|| "Bind VM float failed".to_string())?;
    di.per_instance_tick(1);
    let (valid_f, val_f) = di.vm_get_float(1, off_f, ok_f);
    if !valid_f || (val_f - 2.75).abs() > 1.0e-5 {
        return Err(format!(
            "Unexpected VM float CVar: valid={valid_f} val={val_f}"
        ));
    }

    let mut hlsl = String::new();
    if !UNiagaraDataInterfaceConsoleVariable::get_function_hlsl(
        "CVarDI",
        "GetConsoleVariableFloat",
        "GetTestFloat",
        0,
        &mut hlsl,
    ) || !hlsl.contains("asfloat(CVarDI_ConsoleVariableData[1])")
    {
        return Err(format!("Unexpected CVar HLSL: {hlsl}"));
    }

    di.destroy_per_instance_data(1);
    FNiagaraPlatformSet::remove_cvar("r.NiagaraTestFloat");
    FNiagaraPlatformSet::remove_cvar("r.NiagaraTestInt");
    FNiagaraPlatformSet::remove_cvar("r.NiagaraTestBool");
    Ok(())
}

/// Verify MeshRendererInfo and SpriteRendererInfo DIs, scaled bounds, RT push, and feedback warnings.
fn test_mesh_and_sprite_renderer_info_dis() -> Result<(), String> {
    let mut mesh_di = UNiagaraDataInterfaceMeshRendererInfo::default();
    if mesh_di.get_feedback_warnings().is_empty() {
        return Err("Expected warning when no mesh renderer selected".to_string());
    }
    mesh_di.set_mesh_renderer(Some(FMeshRendererPropertiesSnapshot {
        b_is_enabled: true,
        b_contained_in_emitter: true,
        b_sub_image_blend: true,
        sub_image_size: [4.0, 4.0],
        mesh_bounds_and_scales: vec![([-1.0, -2.0, -3.0], [1.0, 2.0, 3.0], [2.0, 2.0, 2.0])],
    }));
    mesh_di.push_to_render_thread();
    if mesh_di.vm_get_num_meshes() != 1 || mesh_di.proxy.gpu_mesh_data.len() != 6 {
        return Err("MeshRendererInfo RT buffer count mismatch".to_string());
    }
    let (min_b, max_b, size) = mesh_di.vm_get_mesh_local_bounds(99);
    if min_b != [-2.0, -4.0, -6.0] || max_b != [2.0, 4.0, 6.0] || size != [4.0, 8.0, 12.0] {
        return Err(format!(
            "Unexpected mesh local bounds: min={min_b:?} max={max_b:?} size={size:?}"
        ));
    }
    let mut outs = vec!["OutMinBounds".to_string(), "OutMaxBounds".to_string()];
    let mut ver = 0u32;
    if !UNiagaraDataInterfaceMeshRendererInfo::upgrade_function_outputs(
        "GetMeshLocalBounds",
        &mut ver,
        &mut outs,
    ) || outs.len() != 3
    {
        return Err("MeshRendererInfo upgrade failed".to_string());
    }

    let mut sprite_di = UNiagaraDataInterfaceSpriteRendererInfo::default();
    if sprite_di.vm_is_valid() {
        return Err("Unbound sprite renderer DI should be invalid".to_string());
    }
    sprite_di.set_sprite_renderer(Some(FSpriteRendererPropertiesSnapshot {
        b_is_enabled: false,
        b_contained_in_emitter: true,
        source_mode: ENiagaraRendererSourceDataMode::Emitter,
        alignment: ENiagaraSpriteAlignment::VelocityAligned,
        facing_mode: ENiagaraSpriteFacingMode::FaceCameraPlane,
        b_sub_image_blend: true,
        sub_image_size: [2.0, 4.0],
    }));
    sprite_di.push_to_render_thread();
    if !sprite_di.vm_is_valid()
        || sprite_di.vm_get_alignment() != ENiagaraSpriteAlignment::VelocityAligned
        || sprite_di.vm_get_facing_mode() != ENiagaraSpriteFacingMode::FaceCameraPlane
        || sprite_di.proxy.shader_parameters_rt.b_is_valid != 1
        || sprite_di.get_feedback_warnings().is_empty()
    {
        return Err("SpriteRendererInfo state or warning mismatch".to_string());
    }
    Ok(())
}

/// Verify Occlusion DI rectangle, circle, cloud transmittance queries, and version upgrades.
fn test_occlusion_di() -> Result<(), String> {
    let di = UNiagaraDataInterfaceOcclusion {
        cloud_uv_scale: Some([0.5, 0.5]),
        cloud_uv_max: Some([0.9, 0.9]),
    };
    let params = di.set_shader_parameters(true);
    if !params.has_cloud_volumetric_texture
        || params.cloud_volumetric_texture_uv_scale != [0.5, 0.5]
    {
        return Err(format!("Unexpected occlusion shader params: {params:?}"));
    }

    // 2x2 grid centered at (0.5, 0.5) where left half (u < 0.5) is occluded.
    let (vis, sample) = UNiagaraDataInterfaceOcclusion::query_occlusion_factor_with_rectangle(
        [0.5, 0.5],
        [0.4, 0.4],
        10.0,
        2,
        |uv| if uv[0] < 0.5 { 5.0 } else { 20.0 },
    );
    if (sample - 1.0).abs() > 1.0e-5 || (vis - 0.5).abs() > 1.0e-5 {
        return Err(format!(
            "Unexpected rectangle occlusion: vis={vis} sample={sample}"
        ));
    }

    let circle = UNiagaraDataInterfaceOcclusion::query_occlusion_factor_with_circle(
        [0.5, 0.5],
        0.2,
        10.0,
        true,
        1,
        4,
        |_uv| 15.0,
    );
    if (circle.visibility_fraction - 1.0).abs() > 1.0e-5
        || (circle.depth_pass_fraction - 1.0).abs() > 1.0e-5
    {
        return Err(format!("Unexpected circle occlusion: {circle:?}"));
    }

    let cloud = UNiagaraDataInterfaceOcclusion::query_cloud_occlusion_with_circle(
        [0.5, 0.5],
        0.1,
        true,
        1,
        4,
        |_uv| (0.8, [0.5, 0.6, 0.7]),
    );
    if (cloud.visibility_fraction - 0.8).abs() > 1.0e-4
        || (cloud.atmosphere_transmittance[1] - 0.6).abs() > 1.0e-4
    {
        return Err(format!("Unexpected cloud occlusion: {cloud:?}"));
    }

    let mut ver = 1u32;
    if !UNiagaraDataInterfaceOcclusion::upgrade_function_version(
        "QueryCloudOcclusionWithCircle",
        &mut ver,
    ) || ver != 2
    {
        return Err("Occlusion DI function version upgrade failed".to_string());
    }
    Ok(())
}
