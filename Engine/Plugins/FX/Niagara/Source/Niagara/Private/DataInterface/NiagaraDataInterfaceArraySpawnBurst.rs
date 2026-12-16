use crate::niagara_data_interface::FNiagaraDIFunctionSig;

/// VM function name matching `NiagaraDataInterfaceArraySpawnBurstPrivate::NAME_ProcessSpawnsInfos`.
pub const NAME_PROCESS_SPAWNS_INFOS: &str = "ProcessSpawnsInfos";

/// One spawn burst entry matching UE `FNiagaraArraySpawnBurstEntry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraArraySpawnBurstEntry {
    pub spawn_count: i32,
    pub spawn_count_max: i32,
    pub spawn_time: f32,
    pub spawn_probability_enabled: bool,
    pub spawn_probability: f32,
    pub spawn_group: i32,
    pub spawn_count_max_enabled: bool,
}

impl Default for FNiagaraArraySpawnBurstEntry {
    /// Construct a default spawn burst entry with probability `1.0`.
    fn default() -> Self {
        Self {
            spawn_count: 0,
            spawn_count_max: 0,
            spawn_time: 0.0,
            spawn_probability_enabled: false,
            spawn_probability: 1.0,
            spawn_group: 0,
            spawn_count_max_enabled: false,
        }
    }
}

impl FNiagaraArraySpawnBurstEntry {
    /// Compare two spawn burst entries matching `FNDIArrayImplHelper<FNiagaraArraySpawnBurstEntry>::IsNearlyEqual`.
    pub fn is_nearly_equal(&self, other: &Self, tolerance: f32) -> bool {
        self.spawn_count == other.spawn_count
            && self.spawn_count_max == other.spawn_count_max
            && (self.spawn_time - other.spawn_time).abs() <= tolerance
            && self.spawn_probability_enabled == other.spawn_probability_enabled
            && (self.spawn_probability - other.spawn_probability).abs() <= tolerance
            && self.spawn_group == other.spawn_group
            && self.spawn_count_max_enabled == other.spawn_count_max_enabled
    }
}

/// Spawn info record emitted to a stateful emitter matching `FNiagaraSpawnInfo`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraSpawnBurstOutputInfo {
    pub count: i32,
    pub interp_start_dt: f32,
    pub interval_dt: f32,
    pub spawn_group: i32,
}

/// Output summary from one `VMProcessSpawnsInfos` evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FProcessSpawnsInfosResult {
    pub did_spawn: bool,
    pub has_remaining_spawn_infos: bool,
}

/// CPU-only spawn burst array data interface matching UE `UNiagaraDataInterfaceArraySpawnBurst`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceArraySpawnBurst {
    pub spawn_data: Vec<FNiagaraArraySpawnBurstEntry>,
}

impl UNiagaraDataInterfaceArraySpawnBurst {
    /// Return the `ProcessSpawnsInfos` function signature matching `GetFunctionsInternal`.
    pub fn get_process_spawns_infos_signature() -> FNiagaraDIFunctionSig {
        FNiagaraDIFunctionSig {
            name: NAME_PROCESS_SPAWNS_INFOS.to_string(),
            input_types: vec![
                "ArraySpawnBurst".into(),
                "Bool".into(),
                "Float".into(),
                "Float".into(),
                "Float".into(),
                "NiagaraEmitterID".into(),
                "NiagaraRandInfo".into(),
            ],
            output_types: vec!["Bool".into(), "Bool".into()],
        }
    }

    /// Replace the spawn burst entries matching `SetNiagaraArraySpawnBurst`.
    pub fn set_array_data(&mut self, entries: Vec<FNiagaraArraySpawnBurstEntry>) {
        self.spawn_data = entries;
    }

    /// Evaluate burst entries for `[current_time - delta_time, current_time)` matching `VMProcessSpawnsInfos`.
    pub fn vm_process_spawns_infos<R>(
        &self,
        execute: bool,
        current_time: f32,
        delta_time: f32,
        spawn_count_scale: f32,
        mut rand_unit: R,
        out_spawn_infos: &mut Vec<FNiagaraSpawnBurstOutputInfo>,
    ) -> FProcessSpawnsInfosResult
    where
        R: FnMut() -> f32,
    {
        if !execute {
            return FProcessSpawnsInfosResult::default();
        }
        let previous_time = current_time - delta_time;
        let mut did_spawn = false;
        let mut has_remaining_spawn_infos = false;

        for entry in &self.spawn_data {
            let relative_time = entry.spawn_time - previous_time;
            if relative_time < 0.0 {
                has_remaining_spawn_infos = true;
            }
            if relative_time < 0.0 || relative_time >= delta_time {
                continue;
            }
            let should_spawn =
                !entry.spawn_probability_enabled || (rand_unit() < entry.spawn_probability);
            if !should_spawn {
                continue;
            }
            let mut spawn_count = entry.spawn_count;
            if entry.spawn_count_max_enabled {
                let extra_range = (entry.spawn_count_max - entry.spawn_count).max(0);
                let extra = ((rand_unit().clamp(0.0, 0.999_999)) * ((extra_range + 1) as f32))
                    .floor() as i32;
                spawn_count += extra.min(extra_range);
            }
            if spawn_count <= 0 {
                continue;
            }
            spawn_count = ((spawn_count as f32) * spawn_count_scale).floor() as i32;
            spawn_count = spawn_count.max(1);

            out_spawn_infos.push(FNiagaraSpawnBurstOutputInfo {
                count: spawn_count,
                interp_start_dt: relative_time,
                interval_dt: 0.0,
                spawn_group: entry.spawn_group,
            });
            did_spawn = true;
        }

        FProcessSpawnsInfosResult {
            did_spawn,
            has_remaining_spawn_infos,
        }
    }
}
