use std::fmt;

/// Bitmask reasons why a Niagara system runs in solo mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ENiagaraSoloReason(pub u16);

impl ENiagaraSoloReason {
    pub const NONE: Self = Self(0);
    pub const FORCE_SOLO: Self = Self(1 << 0);
    pub const SIM_CACHE: Self = Self(1 << 1);
    pub const FIXED_TICK_DELTA: Self = Self(1 << 3);
    pub const PARAMETER_COLLECTION_OVERRIDES: Self = Self(1 << 4);
    pub const AWAITING_ACTIVATION: Self = Self(1 << 5);

    /// Return the raw bitmask value.
    pub fn bits(self) -> u16 {
        self.0
    }

    /// Return whether all bits of another reason are set.
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Return whether no reason bits are set.
    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Combine two reason masks.
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Remove bits of another reason mask.
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl fmt::Display for ENiagaraSoloReason {
    /// Format the reason using the engine LexToString rules.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&lex_to_string(*self))
    }
}

/// Convert a solo reason mask to its engine string representation.
pub fn lex_to_string(reasons: ENiagaraSoloReason) -> String {
    if reasons.is_none() {
        return "None".to_string();
    }
    let names = [
        (ENiagaraSoloReason::FORCE_SOLO, "ForceSolo"),
        (ENiagaraSoloReason::SIM_CACHE, "SimCache"),
        (ENiagaraSoloReason::FIXED_TICK_DELTA, "FixedTickDelta"),
        (
            ENiagaraSoloReason::PARAMETER_COLLECTION_OVERRIDES,
            "ParameterCollectionOverrides",
        ),
        (
            ENiagaraSoloReason::AWAITING_ACTIVATION,
            "AwaitingActivation",
        ),
    ];
    let mut builder = String::new();
    let mut unknown = reasons;
    for (reason, name) in names {
        if reasons.contains(reason) {
            if !builder.is_empty() {
                builder.push('|');
            }
            builder.push_str(name);
            unknown = unknown.without(reason);
        }
    }
    if !unknown.is_none() {
        if !builder.is_empty() {
            builder.push('|');
        }
        builder.push_str(&format!("Unknown(0x{:04x})", unknown.bits()));
    }
    builder
}
