use hashbrown::HashMap;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

const QUALITY_LEVEL_UNSET: i32 = -1;

static CVAR_QUALITY_LEVEL: AtomicI32 = AtomicI32::new(3);
static QUALITY_LEVEL_OVERRIDE: AtomicI32 = AtomicI32::new(QUALITY_LEVEL_UNSET);
static LAST_DIRTIED_FRAME: AtomicU32 = AtomicU32::new(1);

/// Selection state for a device profile at one quality level matching `ENiagaraPlatformSelectionState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraPlatformSelectionState {
    #[default]
    Default,
    Enabled,
    Disabled,
}

/// Runtime evaluation state for a platform set matching `ENiagaraPlatformSetState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraPlatformSetState {
    #[default]
    Disabled,
    Enabled,
    Active,
    Unknown,
}

/// How a CVar condition pass or fail affects platform-set state matching `ENiagaraCVarConditionResponse`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraCVarConditionResponse {
    #[default]
    None,
    Enable,
    Disable,
}

/// Mode for redirecting a device profile reference matching `ENiagaraDeviceProfileRedirectMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraDeviceProfileRedirectMode {
    #[default]
    CVar,
    DeviceProfile,
}

/// Per-device-profile quality-level override bitmasks matching `FNiagaraDeviceProfileStateEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraDeviceProfileStateEntry {
    pub profile_name: String,
    pub quality_level_mask: u32,
    pub set_quality_level_mask: u32,
}

impl FNiagaraDeviceProfileStateEntry {
    /// Return the explicit selection state at `quality_level` (`Default`, `Enabled`, or `Disabled`).
    pub fn get_state(&self, quality_level: i32) -> ENiagaraPlatformSelectionState {
        let ql_mask = FNiagaraPlatformSet::create_quality_level_mask(quality_level) as u32;
        if (ql_mask & self.set_quality_level_mask) == 0 {
            ENiagaraPlatformSelectionState::Default
        } else if (ql_mask & self.quality_level_mask) != 0 {
            ENiagaraPlatformSelectionState::Enabled
        } else {
            ENiagaraPlatformSelectionState::Disabled
        }
    }

    /// Update the selection state bitmasks for `quality_level`.
    pub fn set_state(&mut self, quality_level: i32, state: ENiagaraPlatformSelectionState) {
        let ql_mask = FNiagaraPlatformSet::create_quality_level_mask(quality_level) as u32;
        match state {
            ENiagaraPlatformSelectionState::Default => {
                self.set_quality_level_mask &= !ql_mask;
                self.quality_level_mask &= !ql_mask;
            }
            ENiagaraPlatformSelectionState::Enabled => {
                self.set_quality_level_mask |= ql_mask;
                self.quality_level_mask |= ql_mask;
            }
            ENiagaraPlatformSelectionState::Disabled => {
                self.set_quality_level_mask |= ql_mask;
                self.quality_level_mask &= !ql_mask;
            }
        }
    }

    /// Return true when no quality level overrides are set on this profile entry.
    pub fn all_defaulted(&self) -> bool {
        self.set_quality_level_mask == 0
    }
}

/// Typed console variable value stored in the Niagara CVar registry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FNiagaraCVarValue {
    Bool(bool),
    Int(i32),
    Float(f32),
}

fn cvar_registry() -> &'static Mutex<HashMap<String, FNiagaraCVarValue>> {
    static REG: OnceLock<Mutex<HashMap<String, FNiagaraCVarValue>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Condition testing a console variable value or numeric range matching `FNiagaraPlatformSetCVarCondition`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraPlatformSetCVarCondition {
    pub cvar_name: String,
    pub pass_response: ENiagaraCVarConditionResponse,
    pub fail_response: ENiagaraCVarConditionResponse,
    pub value: bool,
    pub min_int: i32,
    pub max_int: i32,
    pub min_float: f32,
    pub max_float: f32,
    pub b_use_min_int: bool,
    pub b_use_max_int: bool,
    pub b_use_min_float: bool,
    pub b_use_max_float: bool,
}

impl Default for FNiagaraPlatformSetCVarCondition {
    /// Initialize default CVar condition matching UE 6 `FNiagaraPlatformSetCVarCondition`.
    fn default() -> Self {
        Self {
            cvar_name: String::new(),
            pass_response: ENiagaraCVarConditionResponse::None,
            fail_response: ENiagaraCVarConditionResponse::Disable,
            value: true,
            min_int: 1,
            max_int: 1,
            min_float: 1.0,
            max_float: 1.0,
            b_use_min_int: false,
            b_use_max_int: false,
            b_use_min_float: false,
            b_use_max_float: false,
        }
    }
}

impl FNiagaraPlatformSetCVarCondition {
    /// Check a boolean CVar value against `self.value`.
    pub fn check_bool(&self, cvar_value: bool) -> bool {
        cvar_value == self.value
    }

    /// Check an integer CVar value against enabled min/max bounds.
    pub fn check_int(&self, cvar_value: i32) -> bool {
        (!self.b_use_min_int || cvar_value >= self.min_int)
            && (!self.b_use_max_int || cvar_value <= self.max_int)
    }

    /// Check a float CVar value against enabled min/max bounds.
    pub fn check_float(&self, cvar_value: f32) -> bool {
        (!self.b_use_min_float || cvar_value >= self.min_float)
            && (!self.b_use_max_float || cvar_value <= self.max_float)
    }

    /// Evaluate this condition against the registered CVar store.
    pub fn evaluate(&self) -> Option<bool> {
        let val = FNiagaraPlatformSet::get_cvar(&self.cvar_name)?;
        Some(match val {
            FNiagaraCVarValue::Bool(b) => self.check_bool(b),
            FNiagaraCVarValue::Int(i) => self.check_int(i),
            FNiagaraCVarValue::Float(f) => self.check_float(f),
        })
    }
}

/// Device profile redirect rule matching `FNiagaraPlatformSetRedirect`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraPlatformSetRedirect {
    pub profile_names: Vec<String>,
    pub mode: ENiagaraDeviceProfileRedirectMode,
    pub redirect_profile_name: String,
    pub cvar_condition_enabled: FNiagaraPlatformSetCVarCondition,
    pub cvar_condition_disabled: FNiagaraPlatformSetCVarCondition,
}

/// Conflict report entry between two platform sets matching `FNiagaraPlatformSetConflictEntry`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraPlatformSetConflictEntry {
    pub profile_name: String,
    pub quality_level_mask: i32,
}

/// Pairwise conflict report matching `FNiagaraPlatformSetConflictInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraPlatformSetConflictInfo {
    pub set_a_index: i32,
    pub set_b_index: i32,
    pub conflicts: Vec<FNiagaraPlatformSetConflictEntry>,
}

/// Result of evaluating whether a platform set is active matching `FNiagaraPlatformSetEnabledState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraPlatformSetEnabledState {
    pub b_is_active: bool,
    pub b_can_be_active: bool,
}

impl Default for FNiagaraPlatformSetEnabledState {
    fn default() -> Self {
        Self {
            b_is_active: true,
            b_can_be_active: true,
        }
    }
}

/// Quality-level, device-profile, and CVar activation filter matching `FNiagaraPlatformSet`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraPlatformSet {
    pub device_profile_states: Vec<FNiagaraDeviceProfileStateEntry>,
    pub cvar_conditions: Vec<FNiagaraPlatformSetCVarCondition>,
    pub quality_level_mask: i32,
}

impl Default for FNiagaraPlatformSet {
    /// Default to all quality levels enabled (`INDEX_NONE` = `-1` all-ones mask).
    fn default() -> Self {
        Self {
            device_profile_states: Vec::new(),
            cvar_conditions: Vec::new(),
            quality_level_mask: -1,
        }
    }
}

impl FNiagaraPlatformSet {
    /// Construct a platform set matching the explicit `quality_level_mask`.
    pub fn with_quality_mask(quality_level_mask: i32) -> Self {
        Self {
            device_profile_states: Vec::new(),
            cvar_conditions: Vec::new(),
            quality_level_mask,
        }
    }

    /// Return the lowest set quality level index from `ql_mask`, or `-1` when empty.
    pub fn quality_level_from_mask(mut ql_mask: i32) -> i32 {
        let mut ql = 0;
        while ql_mask != 0 {
            if (ql_mask & 1) != 0 {
                return ql;
            }
            ql += 1;
            ql_mask = ((ql_mask as u32) >> 1) as i32;
        }
        -1
    }

    /// Convert a quality level index into its single-bit mask (`-1` stays `-1`).
    pub fn create_quality_level_mask(ql: i32) -> i32 {
        if !(0..31).contains(&ql) { -1 } else { 1 << ql }
    }

    /// Return a mask with the lowest `num_quality_levels` bits set.
    pub fn get_full_quality_level_mask(num_quality_levels: i32) -> i32 {
        if num_quality_levels <= 0 {
            0
        } else if num_quality_levels >= 31 {
            -1
        } else {
            (1 << num_quality_levels) - 1
        }
    }

    /// Return the effective active Niagara quality level (override if set, else CVar).
    pub fn get_quality_level() -> i32 {
        let ov = QUALITY_LEVEL_OVERRIDE.load(Ordering::Acquire);
        if ov != QUALITY_LEVEL_UNSET {
            ov
        } else {
            CVAR_QUALITY_LEVEL.load(Ordering::Acquire)
        }
    }

    /// Update the `fx.Niagara.QualityLevel` CVar value and dirty cached evaluations.
    pub fn set_cvar_quality_level(quality_level: i32) {
        CVAR_QUALITY_LEVEL.store(quality_level, Ordering::Release);
        Self::invalidate_cached_data();
    }

    /// Override the Niagara quality level (`SetNiagaraQualityLevelOverride`).
    pub fn set_niagara_quality_level_override(override_ql: i32) {
        QUALITY_LEVEL_OVERRIDE.store(override_ql, Ordering::Release);
        Self::invalidate_cached_data();
    }

    /// Clear any active Niagara quality level override (`ClearNiagaraQualityLevelOverride`).
    pub fn clear_niagara_quality_level_override() {
        QUALITY_LEVEL_OVERRIDE.store(QUALITY_LEVEL_UNSET, Ordering::Release);
        Self::invalidate_cached_data();
    }

    /// Register or update a CVar in the Niagara platform-set CVar table.
    pub fn set_cvar(name: impl Into<String>, value: FNiagaraCVarValue) {
        cvar_registry()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(name.into(), value);
        Self::invalidate_cached_data();
    }

    /// Remove a CVar from the Niagara platform-set CVar table.
    pub fn remove_cvar(name: &str) {
        cvar_registry()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(name);
        Self::invalidate_cached_data();
    }

    /// Look up a registered CVar value by name.
    pub fn get_cvar(name: &str) -> Option<FNiagaraCVarValue> {
        cvar_registry()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(name)
            .copied()
    }

    /// Bump the global invalidation counter (`InvalidateCachedData`).
    pub fn invalidate_cached_data() {
        LAST_DIRTIED_FRAME.fetch_add(1, Ordering::AcqRel);
    }

    /// Return the current invalidation generation counter.
    pub fn get_last_dirtied_frame() -> u32 {
        LAST_DIRTIED_FRAME.load(Ordering::Acquire)
    }

    /// Return whether this platform set is active at the current quality level and CVars.
    pub fn is_active(&self) -> bool {
        self.is_enabled(None, Self::get_quality_level()).b_is_active
    }

    /// Return whether `effect_quality` is enabled in `quality_level_mask`.
    pub fn is_effect_quality_enabled(&self, effect_quality: i32) -> bool {
        let mask = Self::create_quality_level_mask(effect_quality);
        (self.quality_level_mask & mask) != 0
    }

    /// Return whether `quality_level` is enabled by the mask or any device profile override.
    pub fn is_enabled_for_quality_level(&self, quality_level: i32) -> bool {
        if self.is_effect_quality_enabled(quality_level) {
            return true;
        }
        self.device_profile_states
            .iter()
            .any(|e| e.get_state(quality_level) == ENiagaraPlatformSelectionState::Enabled)
    }

    /// Toggle a single quality level bit in `quality_level_mask`.
    pub fn set_enabled_for_effect_quality(&mut self, effect_quality: i32, b_enabled: bool) {
        let mask = Self::create_quality_level_mask(effect_quality);
        if b_enabled {
            self.quality_level_mask |= mask;
        } else {
            self.quality_level_mask &= !mask;
        }
    }

    /// Set the selection state for `profile_name` at `quality_level`.
    pub fn set_device_profile_state(
        &mut self,
        profile_name: &str,
        quality_level: i32,
        new_state: ENiagaraPlatformSelectionState,
    ) {
        if let Some(entry) = self
            .device_profile_states
            .iter_mut()
            .find(|e| e.profile_name == profile_name)
        {
            entry.set_state(quality_level, new_state);
            if entry.all_defaulted() {
                self.device_profile_states
                    .retain(|e| e.profile_name != profile_name);
            }
        } else if new_state != ENiagaraPlatformSelectionState::Default {
            let mut entry = FNiagaraDeviceProfileStateEntry {
                profile_name: profile_name.to_string(),
                quality_level_mask: 0,
                set_quality_level_mask: 0,
            };
            entry.set_state(quality_level, new_state);
            self.device_profile_states.push(entry);
        }
    }

    /// Query the explicit selection state for `profile_name` at `quality_level`.
    pub fn get_device_profile_state(
        &self,
        profile_name: &str,
        quality_level: i32,
    ) -> ENiagaraPlatformSelectionState {
        self.device_profile_states
            .iter()
            .find(|e| e.profile_name == profile_name)
            .map(|e| e.get_state(quality_level))
            .unwrap_or(ENiagaraPlatformSelectionState::Default)
    }

    /// Evaluate active state for an optional `profile_name`, `quality_level`, and CVar conditions.
    pub fn is_enabled(
        &self,
        profile_name: Option<&str>,
        quality_level: i32,
    ) -> FNiagaraPlatformSetEnabledState {
        let mut active = self.is_effect_quality_enabled(quality_level);
        if let Some(prof) = profile_name {
            match self.get_device_profile_state(prof, quality_level) {
                ENiagaraPlatformSelectionState::Enabled => active = true,
                ENiagaraPlatformSelectionState::Disabled => active = false,
                ENiagaraPlatformSelectionState::Default => {}
            }
        }
        for cond in &self.cvar_conditions {
            if let Some(passed) = cond.evaluate() {
                let response = if passed {
                    cond.pass_response
                } else {
                    cond.fail_response
                };
                match response {
                    ENiagaraCVarConditionResponse::Enable => active = true,
                    ENiagaraCVarConditionResponse::Disable => active = false,
                    ENiagaraCVarConditionResponse::None => {}
                }
            }
        }
        FNiagaraPlatformSetEnabledState {
            b_is_active: active,
            b_can_be_active: active,
        }
    }

    /// Apply configured redirects to `device_profile_states`, returning true if modified.
    pub fn apply_redirects(&mut self, redirects: &[FNiagaraPlatformSetRedirect]) -> bool {
        let mut modified = false;
        let mut new_states = Vec::with_capacity(self.device_profile_states.len());
        for mut entry in self.device_profile_states.drain(..) {
            if let Some(redir) = redirects
                .iter()
                .find(|r| r.profile_names.iter().any(|n| n == &entry.profile_name))
            {
                modified = true;
                match redir.mode {
                    ENiagaraDeviceProfileRedirectMode::DeviceProfile => {
                        entry.profile_name = redir.redirect_profile_name.clone();
                        new_states.push(entry);
                    }
                    ENiagaraDeviceProfileRedirectMode::CVar => {
                        let any_enabled =
                            (entry.set_quality_level_mask & entry.quality_level_mask) != 0;
                        let cond = if any_enabled {
                            redir.cvar_condition_enabled.clone()
                        } else {
                            redir.cvar_condition_disabled.clone()
                        };
                        self.cvar_conditions.push(cond);
                    }
                }
            } else {
                new_states.push(entry);
            }
        }
        self.device_profile_states = new_states;
        modified
    }

    /// Detect overlapping quality-level masks across an array of platform sets (`GatherConflicts`).
    pub fn gather_conflicts(
        platform_sets: &[&FNiagaraPlatformSet],
        num_quality_levels: i32,
        profile_names: &[&str],
    ) -> Vec<FNiagaraPlatformSetConflictInfo> {
        let mut out = Vec::new();
        for i in 0..platform_sets.len() {
            for j in (i + 1)..platform_sets.len() {
                let mut conflicts = Vec::new();
                for &prof in profile_names {
                    let mut mask = 0i32;
                    for ql in 0..num_quality_levels {
                        if platform_sets[i].is_enabled(Some(prof), ql).b_is_active
                            && platform_sets[j].is_enabled(Some(prof), ql).b_is_active
                        {
                            mask |= Self::create_quality_level_mask(ql);
                        }
                    }
                    if mask != 0 {
                        conflicts.push(FNiagaraPlatformSetConflictEntry {
                            profile_name: prof.to_string(),
                            quality_level_mask: mask,
                        });
                    }
                }
                if !conflicts.is_empty() {
                    out.push(FNiagaraPlatformSetConflictInfo {
                        set_a_index: i as i32,
                        set_b_index: j as i32,
                        conflicts,
                    });
                }
            }
        }
        out
    }
}
