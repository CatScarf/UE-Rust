/// Bitmask constants matching UE `ENiagaraSoloReason`.
pub const SOLO_REASON_NONE: u16 = 0;
pub const SOLO_REASON_FORCE_SOLO: u16 = 1 << 0;
pub const SOLO_REASON_SIM_CACHE: u16 = 1 << 1;
pub const SOLO_REASON_FIXED_TICK_DELTA: u16 = 1 << 2;
pub const SOLO_REASON_PARAMETER_COLLECTION_OVERRIDES: u16 = 1 << 3;
pub const SOLO_REASON_AWAITING_ACTIVATION: u16 = 1 << 4;

/// Format `ENiagaraSoloReason` bitmask matching UE `LexToString(ENiagaraSoloReason)`.
pub fn lex_to_string_solo_reason(reasons: u16) -> String {
    if reasons == SOLO_REASON_NONE {
        return "None".to_string();
    }
    const KNOWN: &[(u16, &str)] = &[
        (SOLO_REASON_FORCE_SOLO, "ForceSolo"),
        (SOLO_REASON_SIM_CACHE, "SimCache"),
        (SOLO_REASON_FIXED_TICK_DELTA, "FixedTickDelta"),
        (
            SOLO_REASON_PARAMETER_COLLECTION_OVERRIDES,
            "ParameterCollectionOverrides",
        ),
        (SOLO_REASON_AWAITING_ACTIVATION, "AwaitingActivation"),
    ];
    let mut unknown = reasons;
    let mut out = String::new();
    for &(flag, label) in KNOWN {
        if (reasons & flag) != 0 {
            if !out.is_empty() {
                out.push('|');
            }
            out.push_str(label);
            unknown &= !flag;
        }
    }
    if unknown != 0 {
        if !out.is_empty() {
            out.push('|');
        }
        out.push_str(&format!("Unknown(0x{unknown:04x})"));
    }
    out
}
