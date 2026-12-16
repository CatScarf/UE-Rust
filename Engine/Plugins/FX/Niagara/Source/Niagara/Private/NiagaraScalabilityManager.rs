use hashbrown::HashMap;

use crate::niagara_effect_type as effect;

/// Default update periods matching UE 6 `GScalabilityUpdateTime_{High,Medium,Low}`.
pub const SCALABILITY_UPDATE_TIME_HIGH: f32 = 0.25;
pub const SCALABILITY_UPDATE_TIME_MEDIUM: f32 = 0.5;
pub const SCALABILITY_UPDATE_TIME_LOW: f32 = 1.0;

/// Default maximum updates per frame matching UE 6 `GScalabilityMaxUpdatesPerFrame = 50`.
pub const DEFAULT_MAX_SCALABILITY_UPDATES_PER_FRAME: usize = 50;

/// Stable handle for a managed system instance registered with `FNiagaraScalabilityManager`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FNiagaraScalabilityHandle(pub u64);

/// Per-system live counters maintained by `FNiagaraScalabilityManager`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraScalabilitySystemCounts {
    pub instance_count: u16,
    pub cull_proxy_count: u16,
    pub flags: effect::FNiagaraScalabilitySystemData,
}

/// Action emitted when an instance transitions between culled and active states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FNiagaraScalabilityTransition {
    pub handle: FNiagaraScalabilityHandle,
    pub b_now_culled: bool,
    pub cull_reaction: effect::ENiagaraCullReaction,
}

/// Live entry managed by `FNiagaraScalabilityManager`.
#[derive(Clone, Copy, Debug)]
struct FManagedInstanceRecord {
    handle: FNiagaraScalabilityHandle,
    system_id: u64,
    entry: effect::FNiagaraScalabilityManagedEntry,
    b_requires_update: bool,
}

/// Return the update cadence in seconds for `frequency`.
pub fn scalability_update_period(frequency: effect::ENiagaraScalabilityUpdateFrequency) -> f32 {
    match frequency {
        effect::ENiagaraScalabilityUpdateFrequency::High => SCALABILITY_UPDATE_TIME_HIGH,
        effect::ENiagaraScalabilityUpdateFrequency::Medium => SCALABILITY_UPDATE_TIME_MEDIUM,
        effect::ENiagaraScalabilityUpdateFrequency::Low => SCALABILITY_UPDATE_TIME_LOW,
        effect::ENiagaraScalabilityUpdateFrequency::SpawnOnly
        | effect::ENiagaraScalabilityUpdateFrequency::Continuous => 0.0,
    }
}

/// Compute per-frame scalability evaluation cap matching UE 6 `GetMaxUpdatesPerFrame`.
pub fn max_scalability_updates_per_frame(
    frequency: effect::ENiagaraScalabilityUpdateFrequency,
    items_remaining: usize,
    delta_seconds: f32,
    max_per_frame: usize,
) -> usize {
    if max_per_frame == 0 || frequency == effect::ENiagaraScalabilityUpdateFrequency::Continuous {
        return items_remaining;
    }
    let period = scalability_update_period(frequency);
    let mut update_count = items_remaining;
    if period > 1e-4 && delta_seconds < period {
        let scaled = ((items_remaining as f32) * delta_seconds.max(0.0) / period).ceil() as usize;
        update_count = scaled.min(items_remaining);
    }
    update_count.min(max_per_frame)
}

/// Per-EffectType scalability culling and significance manager matching UE 6 `FNiagaraScalabilityManager`.
#[derive(Clone, Debug)]
pub struct FNiagaraScalabilityManager {
    pub effect_type: effect::UNiagaraEffectType,
    pub last_update_time: f64,
    pub max_updates_per_frame: usize,
    pub b_refresh_owner_allows_scalability: bool,
    entries: Vec<FManagedInstanceRecord>,
    states: Vec<effect::FNiagaraScalabilityState>,
    handle_to_index: HashMap<FNiagaraScalabilityHandle, usize>,
    system_data_map: HashMap<u64, usize>,
    system_data: Vec<FNiagaraScalabilitySystemCounts>,
    next_handle_id: u64,
}

impl Default for FNiagaraScalabilityManager {
    /// Construct a scalability manager with default effect type settings.
    fn default() -> Self {
        Self::new(effect::UNiagaraEffectType::default())
    }
}

impl FNiagaraScalabilityManager {
    /// Construct a scalability manager bound to `effect_type`.
    pub fn new(effect_type: effect::UNiagaraEffectType) -> Self {
        Self {
            effect_type,
            last_update_time: 0.0,
            max_updates_per_frame: DEFAULT_MAX_SCALABILITY_UPDATES_PER_FRAME,
            b_refresh_owner_allows_scalability: false,
            entries: Vec::new(),
            states: Vec::new(),
            handle_to_index: HashMap::new(),
            system_data_map: HashMap::new(),
            system_data: Vec::new(),
            next_handle_id: 1,
        }
    }

    /// Return the number of registered system instances.
    pub fn num_registered_entries(&self) -> usize {
        self.entries.len()
    }

    /// Return whether `handle` is currently registered with this manager.
    pub fn owns_handle(&self, handle: FNiagaraScalabilityHandle) -> bool {
        self.handle_to_index.contains_key(&handle)
    }

    /// Return the current scalability state of `handle`.
    pub fn get_state(
        &self,
        handle: FNiagaraScalabilityHandle,
    ) -> Option<effect::FNiagaraScalabilityState> {
        let &idx = self.handle_to_index.get(&handle)?;
        self.states.get(idx).copied()
    }

    /// Trigger a full refresh when view targets or local player ownership changes.
    pub fn on_refresh_owner_allows_scalability(&mut self) {
        self.b_refresh_owner_allows_scalability = true;
    }

    /// Register a new system instance and return its scalability manager handle.
    pub fn register(
        &mut self,
        system_id: u64,
        entry: effect::FNiagaraScalabilityManagedEntry,
    ) -> FNiagaraScalabilityHandle {
        let handle = FNiagaraScalabilityHandle(self.next_handle_id);
        self.next_handle_id += 1;

        let sys_idx = self.ensure_system_data(system_id);
        let entry_idx = self.entries.len();
        self.entries.push(FManagedInstanceRecord {
            handle,
            system_id,
            entry,
            b_requires_update: true,
        });
        let mut state = effect::FNiagaraScalabilityState {
            system_data_index: sys_idx,
            b_dirty: true,
            ..Default::default()
        };
        state.b_previous_culled = false;
        self.states.push(state);
        self.handle_to_index.insert(handle, entry_idx);
        self.effect_type.b_new_systems_since_last_scalability_update = true;
        handle
    }

    /// Update live distance/age/visibility inputs for an already registered handle.
    pub fn update_entry_inputs(
        &mut self,
        handle: FNiagaraScalabilityHandle,
        entry: effect::FNiagaraScalabilityManagedEntry,
    ) -> bool {
        let Some(&idx) = self.handle_to_index.get(&handle) else {
            return false;
        };
        self.entries[idx].entry = entry;
        true
    }

    /// Unregister `handle` using swap-remove while updating the swapped handle's index.
    pub fn unregister(&mut self, handle: FNiagaraScalabilityHandle) -> bool {
        let Some(idx) = self.handle_to_index.remove(&handle) else {
            return false;
        };
        self.entries.swap_remove(idx);
        self.states.swap_remove(idx);
        if let Some(swapped) = self.entries.get(idx) {
            self.handle_to_index.insert(swapped.handle, idx);
        }
        true
    }

    /// Evaluate culling, significance ordering, and instance-count limits, returning transitions.
    pub fn update(
        &mut self,
        delta_seconds: f32,
        world_time_seconds: f64,
        global_budget_use: f32,
        b_new_only: bool,
    ) -> Vec<FNiagaraScalabilityTransition> {
        let freq = self.effect_type.update_frequency;
        if b_new_only && !self.effect_type.b_new_systems_since_last_scalability_update {
            return Vec::new();
        }
        let period = scalability_update_period(freq);
        let time_elapsed = (world_time_seconds - self.last_update_time) as f32;
        let b_process_all = !b_new_only
            && (freq == effect::ENiagaraScalabilityUpdateFrequency::Continuous
                || self.b_refresh_owner_allows_scalability
                || (freq != effect::ENiagaraScalabilityUpdateFrequency::SpawnOnly
                    && time_elapsed >= period));

        if b_process_all {
            for rec in &mut self.entries {
                rec.b_requires_update = true;
            }
            self.last_update_time = world_time_seconds;
            self.b_refresh_owner_allows_scalability = false;
        }

        let pending_count = self.entries.iter().filter(|r| r.b_requires_update).count();
        if pending_count == 0 {
            return Vec::new();
        }
        let budget = if b_new_only {
            pending_count
        } else {
            max_scalability_updates_per_frame(
                freq,
                pending_count,
                delta_seconds,
                self.max_updates_per_frame,
            )
            .max(1)
        };

        // Reset per-system counts and evaluate non-instance-count culling first
        for sys in &mut self.system_data {
            sys.instance_count = 0;
            sys.cull_proxy_count = 0;
        }

        let settings = self.effect_type.get_active_system_scalability_settings();
        let mut evaluated = 0usize;
        for (rec, state) in self.entries.iter_mut().zip(self.states.iter_mut()) {
            if !rec.b_requires_update || evaluated >= budget {
                continue;
            }
            let prev = state.b_culled;
            let mut next = self
                .effect_type
                .evaluate_culling(&rec.entry, 0, global_budget_use);
            next.system_data_index = state.system_data_index;
            next.b_previous_culled = prev;
            next.b_dirty = true;
            *state = next;
            rec.b_requires_update = false;
            evaluated += 1;
        }

        // Significance pass for global max instance count and per-system max instance count
        let needs_sig =
            settings.b_cull_max_instance_count || settings.b_cull_per_system_max_instance_count;
        if needs_sig && !self.entries.is_empty() {
            let entry_slice: Vec<effect::FNiagaraScalabilityManagedEntry> =
                self.entries.iter().map(|r| r.entry).collect();
            let sys_flags: Vec<effect::FNiagaraScalabilitySystemData> = self
                .system_data
                .iter()
                .map(|_| effect::FNiagaraScalabilitySystemData {
                    b_needs_significance_for_active_or_dirty: true,
                    b_needs_significance_for_culled: false,
                })
                .collect();
            let mut sig_indices = Vec::new();
            self.effect_type
                .significance_handler
                .calculate_significance(
                    &entry_slice,
                    &mut self.states,
                    &sys_flags,
                    &mut sig_indices,
                );
            if sig_indices.is_empty() {
                sig_indices = (0..self.entries.len()).collect();
            }
            // Sort highest significance first so closest/newest instances survive
            sig_indices.sort_by(|&a, &b| {
                self.states[b]
                    .significance
                    .total_cmp(&self.states[a].significance)
            });

            let max_eff_scale = if settings
                .budget_scaling
                .b_scale_max_instance_count_by_global_budget_use
            {
                settings
                    .budget_scaling
                    .max_instance_count_scale_by_global_budget_use
                    .evaluate(global_budget_use)
            } else {
                1.0
            };
            let max_total = ((settings.max_instances as f32) * max_eff_scale).floor() as i32;
            let mut active_total = 0i32;

            for idx in sig_indices {
                let state = &mut self.states[idx];
                if state.b_culled_by_distance
                    || state.b_culled_by_visibility
                    || state.b_culled_by_global_budget
                {
                    continue;
                }
                let sys_idx = state.system_data_index;
                let sys_count = i32::from(self.system_data[sys_idx].instance_count);
                let over_total = settings.b_cull_max_instance_count && active_total >= max_total;
                let over_sys = settings.b_cull_per_system_max_instance_count
                    && sys_count >= settings.max_system_instances;
                if over_total || over_sys {
                    state.b_culled_by_instance_count = true;
                    state.b_culled = true;
                } else {
                    state.b_culled_by_instance_count = false;
                    active_total += 1;
                    self.system_data[sys_idx].instance_count =
                        self.system_data[sys_idx].instance_count.saturating_add(1);
                }
            }
            self.effect_type.num_instances = active_total;
        } else {
            self.effect_type.num_instances =
                self.states.iter().filter(|s| !s.b_culled).count() as i32;
        }

        self.effect_type.b_new_systems_since_last_scalability_update = false;

        let mut transitions = Vec::new();
        for (rec, state) in self.entries.iter().zip(self.states.iter_mut()) {
            if state.is_dirty() {
                if state.b_culled != state.b_previous_culled || state.b_culled {
                    transitions.push(FNiagaraScalabilityTransition {
                        handle: rec.handle,
                        b_now_culled: state.b_culled,
                        cull_reaction: self.effect_type.cull_reaction,
                    });
                }
                state.b_previous_culled = state.b_culled;
                state.b_dirty = false;
            }
        }
        transitions
    }

    /// Return or allocate the per-system data slot for `system_id`.
    fn ensure_system_data(&mut self, system_id: u64) -> usize {
        if let Some(&idx) = self.system_data_map.get(&system_id) {
            return idx;
        }
        let idx = self.system_data.len();
        self.system_data
            .push(FNiagaraScalabilitySystemCounts::default());
        self.system_data_map.insert(system_id, idx);
        idx
    }

    /// Return the active instance count for `system_id`.
    pub fn system_instance_count(&self, system_id: u64) -> u16 {
        self.system_data_map
            .get(&system_id)
            .and_then(|&idx| self.system_data.get(idx))
            .map_or(0, |d| d.instance_count)
    }

    /// Return the total number of registered entries matching `system_id`.
    pub fn total_entries_for_system(&self, system_id: u64) -> usize {
        self.entries
            .iter()
            .filter(|r| r.system_id == system_id)
            .count()
    }
}
