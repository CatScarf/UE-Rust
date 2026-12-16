#[path = "niagara_array_pos_dbg_baker_vol_ndc_asset_events.rs"]
mod niagara_array_pos_dbg_baker_vol_ndc_asset_events;
use std::collections::BTreeMap;

use niagara::niagara_data_channel_variable_impl::FNiagaraDataChannelVariableImpl;
use niagara::niagara_message_store_impl::{
    FNiagaraMessageSourceAndStore, FNiagaraMessageStoreImpl, FNiagaraStoredMessage,
};
use niagara::niagara_script_runtime_compiled_data::FNiagaraScriptRuntimeCompiledData;
use niagara::niagara_script_runtime_cooked_data_impl::{
    FNiagaraCookedBoundParameter, FNiagaraScriptRuntimeCookedDataImpl,
};
use niagara::niagara_solo_reason_enum_impl::{
    SOLO_REASON_FORCE_SOLO, SOLO_REASON_NONE, SOLO_REASON_SIM_CACHE, lex_to_string_solo_reason,
};
use niagara::niagara_validation_rule_impl::{
    ENiagaraValidationContentScope, UNiagaraValidationRuleImpl,
};

/// Execute unit tests for Batch 65 validation rule, message store, cooked data, NDC variable, and solo reason formatting.
pub fn run() -> Result<(), String> {
    test_validation_rule()?;
    test_message_store()?;
    test_cooked_data()?;
    test_ndc_variable()?;
    test_solo_reason_lex()?;
    niagara_array_pos_dbg_baker_vol_ndc_asset_events::run()?;
    Ok(())
}

/// Verify engine/plugin content scope filtering and transient package exception.
fn test_validation_rule() -> Result<(), String> {
    let mut rule = UNiagaraValidationRuleImpl::default();
    let plugins = ["/Niagara", "/ControlRig"];
    if rule.should_run("/Engine/FX/NS_Default", &plugins)
        || rule.should_run("/Niagara/DefaultAssets/NS_Test", &plugins)
        || !rule.should_run("/Engine/Transient", &plugins)
        || !rule.should_run("/Game/VFX/NS_Fire", &plugins)
    {
        return Err("ValidationRule content scope check mismatch".to_string());
    }
    rule.scope = ENiagaraValidationContentScope::AllContent;
    if !rule.should_run("/Engine/FX/NS_Default", &plugins) {
        return Err("AllContent scope should run on engine assets".to_string());
    }
    rule.enabled = false;
    if rule.should_run("/Game/VFX/NS_Fire", &plugins) {
        return Err("Disabled validation rule should not run".to_string());
    }
    Ok(())
}

/// Verify FNiagaraMessageStore deduplication, dismissal, and weak source store resolution.
fn test_message_store() -> Result<(), String> {
    let mut store = FNiagaraMessageStoreImpl::default();
    let key = [1, 2, 3, 4];
    let msg = FNiagaraStoredMessage {
        class_name: "Warn".to_string(),
        message_text: "Unused parameter".to_string(),
        severity: 1,
    };
    if !store.add_message(key, msg.clone()) || store.add_message(key, msg.clone()) {
        return Err("MessageStore AddMessage deduplication mismatch".to_string());
    }
    store.dismiss_message(key);
    if !store.is_message_dismissed(key) || !store.has_dismissed_messages() {
        return Err("MessageStore dismissal mismatch".to_string());
    }
    store.set_messages(BTreeMap::new());
    if store.has_dismissed_messages() || !store.get_messages().is_empty() {
        return Err("MessageStore SetMessages should reset dismissals".to_string());
    }
    let pair = FNiagaraMessageSourceAndStore {
        source_id: None,
        store_id: 77,
    };
    if pair.get_store_id().is_some() {
        return Err("Dead source must return None store".to_string());
    }
    Ok(())
}

/// Verify cooked script rapid-iteration binding bounds validation.
fn test_cooked_data() -> Result<(), String> {
    let mut cooked = FNiagaraScriptRuntimeCookedDataImpl::default();
    cooked.init(
        FNiagaraScriptRuntimeCompiledData::default(),
        vec![0u8; 16],
        vec![FNiagaraCookedBoundParameter {
            parameter_name: "Rate".to_string(),
            size_in_bytes: 4,
            src_offset: 8,
            dest_offset: 12,
        }],
    );
    if !cooked.validate_with_script(12) || cooked.validate_with_script(11) {
        return Err("CookedData rapid-iteration bounds validation mismatch".to_string());
    }
    Ok(())
}

/// Verify NDC allowed type checks and SWC -> LWC load fixup.
fn test_ndc_variable() -> Result<(), String> {
    if FNiagaraDataChannelVariableImpl::is_allowed_type("Half", false, false)
        || FNiagaraDataChannelVariableImpl::is_allowed_type("Float", true, false)
        || !FNiagaraDataChannelVariableImpl::is_allowed_type("Vec3", false, false)
    {
        return Err("DataChannelVariable IsAllowedType mismatch".to_string());
    }
    let mut var = FNiagaraDataChannelVariableImpl {
        name: "Pos".to_string(),
        type_name: "Vec3".to_string(),
    };
    var.fixup_loaded_type();
    if var.type_name != "FVector"
        || FNiagaraDataChannelVariableImpl::to_data_channel_type("Float") != "Double"
    {
        return Err("DataChannelVariable SWC->LWC fixup mismatch".to_string());
    }
    Ok(())
}

/// Verify ENiagaraSoloReason LexToString pipe formatting and unknown hex suffix.
fn test_solo_reason_lex() -> Result<(), String> {
    if lex_to_string_solo_reason(SOLO_REASON_NONE) != "None" {
        return Err("SoloReason None mismatch".to_string());
    }
    let s = lex_to_string_solo_reason(SOLO_REASON_FORCE_SOLO | SOLO_REASON_SIM_CACHE | 0x0080);
    if s != "ForceSolo|SimCache|Unknown(0x0080)" {
        return Err(format!("SoloReason LexToString mismatch: {s}"));
    }
    Ok(())
}
