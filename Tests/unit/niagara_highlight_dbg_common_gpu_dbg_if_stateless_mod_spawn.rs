#[path = "niagara_val_rule_msg_store_cooked_ndc_var_solo_lex.rs"]
mod niagara_val_rule_msg_store_cooked_ndc_var_solo_lex;
use niagara::niagara_debugger_common::{
    FNiagaraDebugHudFilterSettingsData, FNiagaraDebugHudVariable,
};
use niagara::niagara_gpu_compute_debug_interface::FNiagaraGpuComputeDebugInterface;
use niagara::niagara_script_highlight::FNiagaraScriptHighlight;
use niagara::niagara_stateless_module::UNiagaraStatelessModule;
use niagara::niagara_stateless_spawn_info::{
    ENiagaraStatelessSpawnInfoType, FNiagaraStatelessSpawnInfo, FStatelessSpawnDistributionRange,
};

/// Execute unit tests for Batch 64 Niagara highlight, debugger common, GPU compute debug interface, stateless module, and spawn info.
pub fn run() -> Result<(), String> {
    test_script_highlight()?;
    test_debugger_common()?;
    test_gpu_compute_debug_interface()?;
    test_stateless_module()?;
    test_stateless_spawn_info()?;
    niagara_val_rule_msg_store_cooked_ndc_var_solo_lex::run()?;
    Ok(())
}

/// Verify highlight validity and condensed JSON roundtrip.
fn test_script_highlight() -> Result<(), String> {
    let empty = FNiagaraScriptHighlight::default();
    if empty.is_valid() {
        return Err("Default transparent highlight should be invalid".to_string());
    }
    let items = vec![
        FNiagaraScriptHighlight {
            color: [1.0, 0.25, 0.0, 1.0],
            display_name: "HotPath".to_string(),
        },
        FNiagaraScriptHighlight {
            color: [0.0, 0.5, 1.0, 1.0],
            display_name: "Collision".to_string(),
        },
    ];
    if !items[0].is_valid() {
        return Err("Non-transparent highlight with name should be valid".to_string());
    }
    let json = FNiagaraScriptHighlight::array_to_json(&items);
    let parsed = FNiagaraScriptHighlight::json_to_array(&json);
    if parsed != items {
        return Err(format!("Highlight JSON roundtrip mismatch: {parsed:?}"));
    }
    Ok(())
}

/// Verify debug HUD wildcard defaults and comma-separated variable string roundtrip.
fn test_debugger_common() -> Result<(), String> {
    let settings = FNiagaraDebugHudFilterSettingsData::default();
    if settings.actor_filter != "*"
        || settings.component_filter != "*"
        || settings.system_filter != "*"
        || settings.effect_type_filter != "*"
        || settings.emitter_filter != "*"
    {
        return Err("DebugHUD default filters must all be wildcard *".to_string());
    }
    let vars = vec![
        FNiagaraDebugHudVariable {
            enabled: true,
            name: "Position".to_string(),
        },
        FNiagaraDebugHudVariable {
            enabled: false,
            name: "Disabled".to_string(),
        },
        FNiagaraDebugHudVariable {
            enabled: true,
            name: "Velocity".to_string(),
        },
    ];
    let joined = FNiagaraDebugHudVariable::build_variable_string(&vars);
    if joined != "Position,Velocity" {
        return Err(format!("Expected Position,Velocity got {joined}"));
    }
    let mut parsed = Vec::new();
    FNiagaraDebugHudVariable::init_from_string(&joined, &mut parsed);
    if parsed.len() != 2 || !parsed[0].enabled || parsed[1].name != "Velocity" {
        return Err("DebugHUDVariable InitFromString mismatch".to_string());
    }
    Ok(())
}

/// Verify GPU compute debug forwarding for plain, 2D attribute, and 4D attribute textures.
fn test_gpu_compute_debug_interface() -> Result<(), String> {
    let mut disabled = FNiagaraGpuComputeDebugInterface::new(false);
    disabled.add_texture(1, "Src", "Tex", [0.0, 1.0]);
    if disabled.sink.is_some() {
        return Err("Disabled debug interface should have no sink".to_string());
    }
    let mut dbg = FNiagaraGpuComputeDebugInterface::new(true);
    dbg.add_texture(10, "RT", "Tex0", [0.0, 1.0]);
    dbg.add_attribute_texture_2d(10, "Grid2D", "Tex1", [4, 2], [0, 1, 2, -1], [0.0, 2.0]);
    dbg.add_attribute_texture_4d(10, "Grid3D", "Tex2", [2, 2, 2, 1], [0, 1, 2, 3], [0.0, 5.0]);
    let Some(sink) = dbg.sink.as_ref() else {
        return Err("Enabled debug interface missing sink".to_string());
    };
    if sink.entries.len() != 3 || sink.entries[1].num_texture_attributes != Some([4, 2, 1, 1]) {
        return Err("GpuComputeDebugInterface entry forwarding mismatch".to_string());
    }
    Ok(())
}

/// Verify stateless module enabled/CDO check and CanEditChange rules.
fn test_stateless_module() -> Result<(), String> {
    let mut m = UNiagaraStatelessModule {
        module_enabled: false,
        can_disable_module: true,
        can_debug_draw: true,
        ..Default::default()
    };
    if m.is_module_enabled()
        || !m.can_edit_change(Some("bModuleEnabled"))
        || m.can_edit_change(Some("Scale"))
    {
        return Err("Disabled module CanEditChange mismatch".to_string());
    }
    m.module_enabled = true;
    if !m.is_module_enabled() || !m.can_edit_change(Some("bDebugDrawEnabled")) {
        return Err("Enabled module CanEditChange mismatch".to_string());
    }
    m.is_class_default_object = true;
    if m.is_module_enabled() {
        return Err("CDO module must not report enabled".to_string());
    }
    Ok(())
}

/// Verify stateless burst and rate spawn validity checks against loop duration.
fn test_stateless_spawn_info() -> Result<(), String> {
    let mut burst = FNiagaraStatelessSpawnInfo::default();
    if !burst.is_valid(Some(1.0)) {
        return Err("Default burst at t=0 should be valid for loop_duration=1.0".to_string());
    }
    burst.spawn_time = FStatelessSpawnDistributionRange {
        min: 1.5,
        max: 2.0,
        is_binding: false,
        is_expression: false,
    };
    if burst.is_valid(Some(1.0)) {
        return Err("Burst starting after loop duration must be invalid".to_string());
    }
    let rate = FNiagaraStatelessSpawnInfo {
        enabled: true,
        spawn_type: ENiagaraStatelessSpawnInfoType::Rate,
        rate: FStatelessSpawnDistributionRange {
            min: 0.0,
            max: 10.0,
            is_binding: false,
            is_expression: false,
        },
        ..Default::default()
    };
    if !rate.is_valid(None) {
        return Err("Positive rate spawn info should be valid".to_string());
    }
    Ok(())
}
