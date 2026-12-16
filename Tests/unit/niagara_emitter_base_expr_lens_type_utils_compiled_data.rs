#[path = "niagara_stateless_exec_ndc_layout_global_systrack_syscol.rs"]
mod niagara_stateless_exec_ndc_layout_global_systrack_syscol;
use niagara::compiled_data::FNiagaraVariableBase;
use niagara::niagara_emitter_base::{
    FNiagaraSystemAttributeQueryHost, FVersionedNiagaraEmitterBase, UNiagaraEmitterBase,
};
use niagara::niagara_lens_effect_base::ANiagaraLensEffectBase;
use niagara::niagara_runtime_type_utilities::{
    ENiagaraRuntimePropertyKind, ENiagaraRuntimeTypeCodec, FNiagaraRuntimeTypeConverter,
    FNiagaraRuntimeTypeUtilities,
};
use niagara::niagara_script_runtime_compiled_data::{
    FNiagaraResolvedUObjectInfo, FNiagaraScriptDataInterfaceCompileInfo,
    FNiagaraScriptRuntimeCompiledData, FNiagaraScriptUObjectCompileInfo,
    FNiagaraScriptVmValidationView,
};
use niagara::niagara_script_runtime_transient_data::FNiagaraScriptResolvedDataInterfaceInfo;
use niagara::niagara_stateless_expression::FNiagaraStatelessExpressionNode;

/// Execute unit tests for Batch 59 Niagara emitter base, stateless expression, lens effect, runtime type utils, and compiled data.
pub fn run() -> Result<(), String> {
    test_emitter_base()?;
    test_stateless_expression()?;
    test_lens_effect_base()?;
    test_runtime_type_utilities()?;
    test_script_runtime_compiled_data()?;
    niagara_stateless_exec_ndc_layout_global_systrack_syscol::run()?;
    Ok(())
}

/// Verify versioned weak ref conversion, unique emitter renaming, and system attribute queries.
fn test_emitter_base() -> Result<(), String> {
    let strong = FVersionedNiagaraEmitterBase {
        emitter_id: Some(7),
        version: [1, 2, 3, 4],
    };
    let weak = strong.to_weak_ptr();
    let dead = FVersionedNiagaraEmitterBase::from_weak(weak, false);
    if dead.emitter_id.is_some() || dead.version != [0; 4] {
        return Err("Dead weak emitter reference should clear version".to_string());
    }
    let mut emitter = UNiagaraEmitterBase {
        unique_emitter_name: "Sparks".to_string(),
        object_name: "Sparks_0".to_string(),
        is_asset: true,
        needs_post_load: false,
        name_change_history: Vec::new(),
    };
    if emitter.set_unique_emitter_name("Sparks")
        || !emitter.set_unique_emitter_name("Embers")
        || emitter.get_unique_emitter_name() != "Embers"
        || emitter.object_name != "Embers"
    {
        return Err("Unique emitter rename mismatch".to_string());
    }
    let host = FNiagaraSystemAttributeQueryHost {
        needs_post_load: false,
        system_attributes: vec![("System.Age".to_string(), "Float".to_string())],
        user_variables: vec!["User.Scale".to_string()],
    };
    let sys_var = FNiagaraVariableBase {
        name: "System.Age".to_string(),
        type_name: "Float".to_string(),
        layout_info: Default::default(),
    };
    let user_var = FNiagaraVariableBase {
        name: "User.Scale".to_string(),
        type_name: "Float".to_string(),
        layout_info: Default::default(),
    };
    if emitter
        .can_obtain_system_attribute(Some(&host), &sys_var)
        .as_deref()
        != Some("Float")
        || !emitter.can_obtain_user_variable(Some(&host), &user_var)
    {
        return Err("EmitterBase system attribute/user variable lookup failed".to_string());
    }
    Ok(())
}

/// Verify recursive stateless expression binding traversal and rename.
fn test_stateless_expression() -> Result<(), String> {
    let mut expr = FNiagaraStatelessExpressionNode::Composite {
        output_type: "Vec3".to_string(),
        children: vec![
            FNiagaraStatelessExpressionNode::Binding {
                output_type: "Float".to_string(),
                binding_name: "User.Speed".to_string(),
            },
            FNiagaraStatelessExpressionNode::Constant {
                output_type: "Float".to_string(),
            },
            FNiagaraStatelessExpressionNode::Composite {
                output_type: "Float".to_string(),
                children: vec![FNiagaraStatelessExpressionNode::Binding {
                    output_type: "Float".to_string(),
                    binding_name: "User.Speed".to_string(),
                }],
            },
        ],
    };
    let mut found = Vec::new();
    expr.for_each_binding(&mut |v| found.push(v.name));
    if found != vec!["User.Speed".to_string(), "User.Speed".to_string()] {
        return Err(format!("ForEachBinding mismatch: {found:?}"));
    }
    let replaced = expr.replace_binding_name("User.Speed", "User.VelocityScale");
    if replaced != 2 {
        return Err(format!("Expected 2 replacements, got {replaced}"));
    }
    found.clear();
    expr.for_each_binding(&mut |v| found.push(v.name));
    if found
        != vec![
            "User.VelocityScale".to_string(),
            "User.VelocityScale".to_string(),
        ]
    {
        return Err("ReplaceBindingName did not update nested bindings".to_string());
    }
    Ok(())
}

/// Verify lens effect defaults, dedicated server gating, pooling, and camera unregister on EndPlay.
fn test_lens_effect_base() -> Result<(), String> {
    let mut lens = ANiagaraLensEffectBase::default();
    if (lens.get_base_fov() - 80.0).abs() > 1e-6
        || !lens.only_owner_see
        || !lens.destroy_on_system_finish
        || !lens.reset_when_triggered()
    {
        return Err("LensEffectBase default fields mismatch".to_string());
    }
    lens.emitters_to_treat_as_same
        .push("BP_BloodLens".to_string());
    if !lens.should_treat_emitter_as_same(Some("BP_BloodLens"))
        || lens.should_treat_emitter_as_same(None)
    {
        return Err("ShouldTreatEmitterAsSame mismatch".to_string());
    }
    lens.notify_will_be_pooled();
    lens.adjust_base_fov(90.0);
    lens.register_camera(Some(123));
    lens.activate_lens_effect(true);
    if lens.component_active {
        return Err("Lens effect must not activate on dedicated server".to_string());
    }
    lens.notify_retriggered(false);
    if !lens.component_active || lens.activation_reset_count != 1 {
        return Err("Lens effect client retrigger mismatch".to_string());
    }
    lens.deactivate_lens_effect();
    lens.end_play();
    if lens.component_active || !lens.removed_from_camera_manager || lens.destroy_on_system_finish {
        return Err("Lens effect teardown mismatch".to_string());
    }
    Ok(())
}

/// Verify double-to-float, Vector3d-to-Vector3f, and custom struct converter registration.
fn test_runtime_type_utilities() -> Result<(), String> {
    let mut utils = FNiagaraRuntimeTypeUtilities::default();
    let Some(vec_conv) = utils.find_type_converter_for_property(
        &ENiagaraRuntimePropertyKind::Struct("Vector".to_string()),
    ) else {
        return Err("Missing default Vector converter".to_string());
    };
    let mut src_bytes = Vec::new();
    for v in [1.5f64, -2.25f64, 4.0f64] {
        src_bytes.extend_from_slice(&v.to_le_bytes());
    }
    let Some(niagara_bytes) = vec_conv.copy_to_niagara(&src_bytes) else {
        return Err("Vector copy_to_niagara failed".to_string());
    };
    let Some(roundtrip) = vec_conv.copy_from_niagara(&niagara_bytes) else {
        return Err("Vector copy_from_niagara failed".to_string());
    };
    if niagara_bytes.len() != 12 || roundtrip != src_bytes {
        return Err("Vector converter roundtrip mismatch".to_string());
    }
    let custom = FNiagaraRuntimeTypeConverter {
        niagara_type_name: "Float".to_string(),
        codec: ENiagaraRuntimeTypeCodec::Float32Identity,
    };
    if !utils.register_struct_type_converter("CustomScalar", custom.clone())
        || utils.register_struct_type_converter("CustomScalar", custom)
        || !utils.unregister_struct_type_converter("CustomScalar")
    {
        return Err("Custom struct converter register/unregister mismatch".to_string());
    }
    Ok(())
}

/// Verify script presave validation for exact DI count and `resolved_uobjects >= uobject_infos`.
fn test_script_runtime_compiled_data() -> Result<(), String> {
    let compiled = FNiagaraScriptRuntimeCompiledData {
        resolved_data_interfaces: vec![FNiagaraScriptResolvedDataInterfaceInfo {
            name: "Curve".to_string(),
            compile_name: "Curve_0".to_string(),
            resolved_source_path: "/Game/Curve".to_string(),
            user_ptr_idx: -1,
        }],
        resolved_uobjects: vec![
            FNiagaraResolvedUObjectInfo::default(),
            FNiagaraResolvedUObjectInfo::default(),
        ],
    };
    let mut script = FNiagaraScriptVmValidationView {
        script_path: "/Game/NS_Fire".to_string(),
        data_interface_info: vec![FNiagaraScriptDataInterfaceCompileInfo {
            name: "Curve_0".to_string(),
            type_name: "NiagaraDataInterfaceCurve".to_string(),
        }],
        uobject_infos: vec![FNiagaraScriptUObjectCompileInfo::default()],
    };
    compiled.validate_with_script(&script)?;
    script
        .uobject_infos
        .push(FNiagaraScriptUObjectCompileInfo::default());
    script
        .uobject_infos
        .push(FNiagaraScriptUObjectCompileInfo::default());
    if compiled.validate_with_script(&script).is_ok() {
        return Err("Expected UObject count mismatch error".to_string());
    }
    Ok(())
}
