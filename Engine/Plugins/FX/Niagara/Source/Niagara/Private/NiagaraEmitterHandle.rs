use crate::niagara_platform_set::FNiagaraPlatformSet;
use crate::niagara_types::create_stable_version_guid;
use hashbrown::HashSet;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};

static PRUNE_SYSTEM_SCRIPTS_ON_COOK: AtomicI32 = AtomicI32::new(1);
static NEXT_HANDLE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Execution mode for a system emitter handle matching UE `ENiagaraEmitterMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ENiagaraEmitterMode {
    #[default]
    Standard,
    Stateless,
}

/// Event handler script reference returned by `FNiagaraEmitterHandle::GetEventHandlers`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraEventHandlerHandle {
    pub script_name: String,
    pub source_event_name: String,
    pub valid: bool,
}

/// Renderer entry attached to an emitter handle for enabled-renderer iteration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FEmitterRendererEntry {
    pub renderer_name: String,
    pub b_is_enabled: bool,
}

/// Versioned standard emitter descriptor bound by `FNiagaraEmitterHandle`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FVersionedNiagaraEmitterBinding {
    pub emitter_name: String,
    pub unique_emitter_name: String,
    pub version_guid: u128,
    pub versioning_enabled: bool,
    pub parent_emitter_name: Option<String>,
    pub platform_set: FNiagaraPlatformSet,
    pub renderers: Vec<FEmitterRendererEntry>,
    pub event_handlers: Vec<FNiagaraEventHandlerHandle>,
    pub scripts_synchronized: bool,
    pub compile_results_invalidated: bool,
}

/// Stateless emitter descriptor bound by `FNiagaraEmitterHandle`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FStatelessEmitterBinding {
    pub unique_emitter_name: String,
    pub platform_set: FNiagaraPlatformSet,
    pub renderers: Vec<FEmitterRendererEntry>,
    pub cached_from_compiled_data: bool,
}

/// System-owned emitter reference matching UE `FNiagaraEmitterHandle`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraEmitterHandle {
    name: String,
    id: u128,
    id_name: String,
    b_is_enabled: bool,
    emitter_mode: ENiagaraEmitterMode,
    b_isolated: bool,
    b_debug_show_bounds: bool,
    versioned_instance: Option<FVersionedNiagaraEmitterBinding>,
    stateless_emitter: Option<FStatelessEmitterBinding>,
    mode_change_count: u32,
}

impl Default for FNiagaraEmitterHandle {
    /// Construct an invalid default emitter handle (`id = 0`, `b_is_enabled = true`) matching `FNiagaraEmitterHandle()`.
    fn default() -> Self {
        Self {
            name: String::new(),
            id: 0,
            id_name: String::new(),
            b_is_enabled: true,
            emitter_mode: ENiagaraEmitterMode::Standard,
            b_isolated: false,
            b_debug_show_bounds: false,
            versioned_instance: None,
            stateless_emitter: None,
            mode_change_count: 0,
        }
    }
}

impl FNiagaraEmitterHandle {
    /// Return an invalid handle matching `FNiagaraEmitterHandle::InvalidHandle`.
    pub fn invalid() -> Self {
        Self::default()
    }

    /// Construct a valid standard-mode emitter handle with a unique GUID and `IdName`.
    pub fn new_standard(emitter: FVersionedNiagaraEmitterBinding) -> Self {
        let name = emitter.unique_emitter_name.clone();
        let id = allocate_handle_guid(&name);
        let id_name = format!("{id:032X}");
        Self {
            name,
            id,
            id_name,
            b_is_enabled: true,
            emitter_mode: ENiagaraEmitterMode::Standard,
            b_isolated: false,
            b_debug_show_bounds: false,
            versioned_instance: Some(emitter),
            stateless_emitter: None,
            mode_change_count: 0,
        }
    }

    /// Construct a valid stateless-mode emitter handle with a unique GUID and `IdName`.
    pub fn new_stateless(emitter: FStatelessEmitterBinding) -> Self {
        let name = emitter.unique_emitter_name.clone();
        let id = allocate_handle_guid(&name);
        let id_name = format!("{id:032X}");
        Self {
            name,
            id,
            id_name,
            b_is_enabled: true,
            emitter_mode: ENiagaraEmitterMode::Stateless,
            b_isolated: false,
            b_debug_show_bounds: false,
            versioned_instance: None,
            stateless_emitter: Some(emitter),
            mode_change_count: 0,
        }
    }

    /// Configure `fx.Niagara.CookOut.PruneSystemScripts` CVar state.
    pub fn set_prune_system_scripts_on_cook(enabled: bool) {
        PRUNE_SYSTEM_SCRIPTS_ON_COOK.store(i32::from(enabled), Ordering::Release);
    }

    /// Return true when this handle carries a non-zero GUID matching `IsValid`.
    pub fn is_valid(&self) -> bool {
        self.id != 0
    }

    /// Return the unique handle GUID matching `GetId`.
    pub fn get_id(&self) -> u128 {
        self.id
    }

    /// Return the stringified handle GUID matching `GetIdName`.
    pub fn get_id_name(&self) -> &str {
        &self.id_name
    }

    /// Return the display name of this emitter within its owning system matching `GetName`.
    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// Sanitize and deduplicate `in_name` against `sibling_handles` matching `SetName`.
    pub fn set_name(&mut self, in_name: &str, sibling_handles: &[FNiagaraEmitterHandle]) -> bool {
        let sanitized = sanitize_object_name(in_name);
        if sanitized == self.name {
            return false;
        }
        let mut other_names: HashSet<&str> = HashSet::new();
        for other in sibling_handles {
            if other.id != self.id {
                other_names.insert(other.name.as_str());
            }
        }
        let unique = make_unique_name(&sanitized, &other_names);
        self.name = unique.clone();
        if let Some(stateless) = self.stateless_emitter.as_mut() {
            stateless.unique_emitter_name = unique.clone();
        }
        if let Some(standard) = self.versioned_instance.as_mut() {
            let changed = standard.unique_emitter_name != unique;
            standard.unique_emitter_name = unique;
            if changed {
                standard.scripts_synchronized = false;
            }
        }
        true
    }

    /// Return whether this emitter is enabled matching `GetIsEnabled`.
    pub fn get_is_enabled(&self) -> bool {
        self.b_is_enabled
    }

    /// Toggle emitter enabled state, returning `(changed, should_request_compile)` matching `SetIsEnabled`.
    pub fn set_is_enabled(
        &mut self,
        b_in_is_enabled: bool,
        b_recompile_if_changed: bool,
    ) -> (bool, bool) {
        if self.b_is_enabled == b_in_is_enabled {
            return (false, false);
        }
        self.b_is_enabled = b_in_is_enabled;
        if let Some(standard) = self.versioned_instance.as_mut() {
            standard.compile_results_invalidated = true;
            standard.scripts_synchronized = false;
        }
        (true, b_recompile_if_changed)
    }

    /// Return whether scalability allows this emitter to simulate matching `IsAllowedByScalability`.
    pub fn is_allowed_by_scalability(&self) -> bool {
        self.get_platform_set()
            .is_some_and(FNiagaraPlatformSet::is_active)
    }

    /// Return whether this emitter is enabled on `quality_level` matching `IsEnabledOnEffectQualityLevel`.
    pub fn is_enabled_on_effect_quality_level(&self, quality_level: i32) -> bool {
        self.get_platform_set()
            .is_some_and(|ps| ps.is_effect_quality_enabled(quality_level))
    }

    /// Evaluate cook-time platform pruning eligibility matching `IsEnabledForTargetPlatform`.
    pub fn is_enabled_for_target_platform(
        &self,
        has_target_platform: bool,
        platform_prunes_emitters: bool,
        multi_product_cook: bool,
        platform_needs_load: bool,
    ) -> bool {
        if !self.b_is_enabled {
            return false;
        }
        if !has_target_platform
            || !platform_prunes_emitters
            || PRUNE_SYSTEM_SCRIPTS_ON_COOK.load(Ordering::Acquire) == 0
        {
            return true;
        }
        if multi_product_cook {
            return true;
        }
        match self.emitter_mode {
            ENiagaraEmitterMode::Stateless => {
                self.stateless_emitter.is_some() && platform_needs_load
            }
            ENiagaraEmitterMode::Standard => {
                self.versioned_instance.is_some() && platform_needs_load
            }
        }
    }

    /// Return the active platform set for the current emitter mode matching `GetPlatformSet`.
    pub fn get_platform_set(&self) -> Option<&FNiagaraPlatformSet> {
        match self.emitter_mode {
            ENiagaraEmitterMode::Standard => {
                self.versioned_instance.as_ref().map(|e| &e.platform_set)
            }
            ENiagaraEmitterMode::Stateless => {
                self.stateless_emitter.as_ref().map(|e| &e.platform_set)
            }
        }
    }

    /// Return whether this handle is isolated in the editor matching `IsIsolated`.
    pub fn is_isolated(&self) -> bool {
        self.b_isolated
    }

    /// Update editor isolation state matching `SetIsolated`.
    pub fn set_isolated(&mut self, b_in_isolated: bool) {
        self.b_isolated = b_in_isolated;
    }

    /// Return whether debug bounds rendering is enabled matching `GetDebugShowBounds`.
    pub fn get_debug_show_bounds(&self) -> bool {
        self.b_debug_show_bounds
    }

    /// Update debug bounds rendering flag matching `SetDebugShowBounds`.
    pub fn set_debug_show_bounds(&mut self, b_show_bounds: bool) {
        self.b_debug_show_bounds = b_show_bounds;
    }

    /// Return the current emitter mode matching `GetEmitterMode`.
    pub fn get_emitter_mode(&self) -> ENiagaraEmitterMode {
        self.emitter_mode
    }

    /// Switch between `Standard` and `Stateless` modes, lazily creating a stateless emitter matching `SetEmitterMode`.
    pub fn set_emitter_mode(&mut self, mode: ENiagaraEmitterMode) -> bool {
        if self.emitter_mode == mode {
            return false;
        }
        self.emitter_mode = mode;
        if mode == ENiagaraEmitterMode::Stateless && self.stateless_emitter.is_none() {
            self.stateless_emitter = Some(FStatelessEmitterBinding {
                unique_emitter_name: self.name.clone(),
                platform_set: FNiagaraPlatformSet::default(),
                renderers: Vec::new(),
                cached_from_compiled_data: true,
            });
        }
        self.mode_change_count = self.mode_change_count.saturating_add(1);
        true
    }

    /// Return the standard emitter binding matching `GetInstance`.
    pub fn get_instance(&self) -> Option<&FVersionedNiagaraEmitterBinding> {
        self.versioned_instance.as_ref()
    }

    /// Replace the standard emitter binding matching `SetInstance`.
    pub fn set_instance(&mut self, versioned: Option<FVersionedNiagaraEmitterBinding>) {
        self.versioned_instance = versioned;
    }

    /// Update the version GUID of the standard emitter binding matching `SetInstanceVersion`.
    pub fn set_instance_version(&mut self, in_version: u128) {
        if let Some(standard) = self.versioned_instance.as_mut() {
            standard.version_guid = in_version;
        }
    }

    /// Return active standard emitter data only when in `Standard` mode matching `GetEmitterData`.
    pub fn get_emitter_data(&self) -> Option<&FVersionedNiagaraEmitterBinding> {
        if self.emitter_mode == ENiagaraEmitterMode::Standard {
            self.versioned_instance.as_ref()
        } else {
            None
        }
    }

    /// Return valid event handler handles for standard emitters matching `GetEventHandlers`.
    pub fn get_event_handlers(&self) -> Vec<FNiagaraEventHandlerHandle> {
        let Some(data) = self.get_emitter_data() else {
            return Vec::new();
        };
        data.event_handlers
            .iter()
            .filter(|h| h.valid && !h.script_name.is_empty())
            .cloned()
            .collect()
    }

    /// Return the unique instance name for scripts and parameter stores matching `GetUniqueInstanceName`.
    pub fn get_unique_instance_name(&self) -> &str {
        if let Some(standard) = self.versioned_instance.as_ref() {
            return &standard.unique_emitter_name;
        }
        if let Some(stateless) = self.stateless_emitter.as_ref() {
            return &stateless.unique_emitter_name;
        }
        ""
    }

    /// Invoke `delegate` for every enabled renderer with its original index matching `ForEachEnabledRendererWithIndex`.
    pub fn for_each_enabled_renderer_with_index<F>(&self, mut delegate: F)
    where
        F: FnMut(&FEmitterRendererEntry, usize),
    {
        let renderers: &[FEmitterRendererEntry] = match self.emitter_mode {
            ENiagaraEmitterMode::Standard => self
                .versioned_instance
                .as_ref()
                .map(|e| e.renderers.as_slice())
                .unwrap_or(&[]),
            ENiagaraEmitterMode::Stateless => self
                .stateless_emitter
                .as_ref()
                .map(|e| e.renderers.as_slice())
                .unwrap_or(&[]),
        };
        for (idx, renderer) in renderers.iter().enumerate() {
            if renderer.b_is_enabled {
                delegate(renderer, idx);
            }
        }
    }

    /// Return true when this emitter is enabled and has unsynchronized compilable scripts matching `NeedsRecompile`.
    pub fn needs_recompile(&self) -> bool {
        if !self.b_is_enabled {
            return false;
        }
        self.versioned_instance
            .as_ref()
            .is_some_and(|e| !e.scripts_synchronized)
    }

    /// Return true when this handle directly or via inheritance uses `emitter_name` matching `UsesEmitter`.
    pub fn uses_emitter(
        &self,
        emitter_name: &str,
        version_guid: Option<u128>,
        versioning_enabled: bool,
    ) -> bool {
        let Some(inst) = self.versioned_instance.as_ref() else {
            return false;
        };
        let inherits = inst.parent_emitter_name.as_deref() == Some(emitter_name);
        if versioning_enabled {
            let exact = inst.emitter_name == emitter_name
                && version_guid.is_some_and(|g| g == inst.version_guid);
            exact || inherits
        } else {
            inst.emitter_name == emitter_name || inherits
        }
    }

    /// Clear standard emitter reference matching `ClearEmitter`.
    pub fn clear_emitter(&mut self) {
        self.versioned_instance = None;
    }

    /// Return how many times `set_emitter_mode` changed mode on this handle.
    pub fn mode_change_count(&self) -> u32 {
        self.mode_change_count
    }
}

/// Allocate a deterministic non-zero 128-bit GUID for a new emitter handle.
fn allocate_handle_guid(seed: &str) -> u128 {
    let seq = NEXT_HANDLE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let key = format!("{seed}#{seq}");
    let guid = create_stable_version_guid(&key);
    if guid == 0 {
        u128::from(seq.max(1))
    } else {
        guid
    }
}

/// Sanitize an object/package name by replacing non-alphanumeric characters with underscores.
fn sanitize_object_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "Emitter".to_string()
    } else {
        out
    }
}

/// Append a numeric suffix when `base` collides with any name in `existing`.
fn make_unique_name(base: &str, existing: &HashSet<&str>) -> String {
    if !existing.contains(base) {
        return base.to_string();
    }
    let mut suffix = 1u32;
    loop {
        let candidate = format!("{base}{suffix:03}");
        if !existing.contains(candidate.as_str()) {
            return candidate;
        }
        suffix = suffix.saturating_add(1);
    }
}
