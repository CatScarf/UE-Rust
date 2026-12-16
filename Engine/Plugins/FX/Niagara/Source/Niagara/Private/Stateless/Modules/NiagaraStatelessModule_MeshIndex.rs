use crate::niagara_stateless_emitter_data_build_context::FNiagaraStatelessEmitterDataBuildContext;

/// Top bit flagging a runtime parameter offset in `MeshIndex` built data.
pub const MESH_INDEX_PARAM_BIT: u32 = 0x8000_0000;

/// Selection mode matching UE `ENSMMeshIndexSelectionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENSMMeshIndexSelectionMode {
    #[default]
    Range,
    Weighted,
    Array,
}

/// Weighted mesh index entry matching `FNiagaraStatelessMeshIndexWeight`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraStatelessMeshIndexWeight {
    pub mesh_index: i32,
    pub weight: f32,
}

/// Built runtime state matching `NSMMeshIndexPrivate::FModuleBuiltData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FMeshIndexBuiltData {
    pub index_bits: u32,
    pub table_offset_words: i32,
    pub table_num_elements: i32,
    pub static_table: Vec<f32>,
    pub array_values: Vec<i32>,
    pub lookup_unique_id: bool,
}

/// Stateless mesh index module matching UE `UNiagaraStatelessModule_MeshIndex`.
#[derive(Clone, Debug)]
pub struct UNiagaraStatelessModuleMeshIndex {
    pub enabled: bool,
    pub selection_mode: ENSMMeshIndexSelectionMode,
    pub range_min: i32,
    pub range_max: i32,
    pub parameter_offset: Option<u32>,
    pub mesh_index_weights: Vec<FNiagaraStatelessMeshIndexWeight>,
    pub array_values: Vec<i32>,
    pub lookup_unique_id: bool,
}

impl Default for UNiagaraStatelessModuleMeshIndex {
    /// Construct an enabled single-index mesh module defaulting to index `0`.
    fn default() -> Self {
        Self {
            enabled: true,
            selection_mode: ENSMMeshIndexSelectionMode::Range,
            range_min: 0,
            range_max: 0,
            parameter_offset: None,
            mesh_index_weights: Vec::new(),
            array_values: Vec::new(),
            lookup_unique_id: false,
        }
    }
}

impl UNiagaraStatelessModuleMeshIndex {
    /// Build alias table or range parameters matching `BuildEmitterData`.
    pub fn build_emitter_data(
        &self,
        build_context: &mut FNiagaraStatelessEmitterDataBuildContext,
    ) -> Result<FMeshIndexBuiltData, String> {
        let mut built = FMeshIndexBuiltData {
            table_offset_words: -1,
            ..Default::default()
        };
        if !self.enabled {
            return Ok(built);
        }

        match self.selection_mode {
            ENSMMeshIndexSelectionMode::Weighted => {
                build_weighted_data(build_context, &self.mesh_index_weights, &mut built)?;
            }
            ENSMMeshIndexSelectionMode::Array => {
                built.table_num_elements = -1;
                built.array_values = self.array_values.clone();
                built.lookup_unique_id = self.lookup_unique_id;
            }
            ENSMMeshIndexSelectionMode::Range => {
                if let Some(param_off) = self.parameter_offset {
                    built.index_bits = param_off | MESH_INDEX_PARAM_BIT;
                } else {
                    build_range_data(self.range_min, self.range_max, &mut built);
                }
            }
        }
        Ok(built)
    }

    /// Evaluate mesh indices for a batch of particles matching `NSMMeshIndexPrivate::ParticleSimulate`.
    pub fn simulate_particles(
        built: &FMeshIndexBuiltData,
        normalized_ages: &[f32],
        unique_ids: &[i32],
        random_pairs: &[[f32; 2]],
        param_int_value: i32,
    ) -> Vec<i32> {
        let count = normalized_ages
            .len()
            .min(unique_ids.len())
            .min(random_pairs.len());
        let is_param = (built.index_bits & MESH_INDEX_PARAM_BIT) != 0;
        let base_index = if is_param {
            param_int_value
        } else {
            (built.index_bits & !MESH_INDEX_PARAM_BIT) as i32
        };

        let mut out = Vec::with_capacity(count);
        if built.table_num_elements < 0 {
            let n = built.array_values.len();
            for i in 0..count {
                if n == 0 {
                    out.push(0);
                    continue;
                }
                let idx = if built.lookup_unique_id {
                    (unique_ids[i].max(0) as usize) % n
                } else {
                    ((normalized_ages[i].clamp(0.0, 0.999_999) * (n as f32)).floor() as usize)
                        .min(n - 1)
                };
                out.push(built.array_values[idx]);
            }
        } else if built.table_num_elements > 0 {
            let cols = built.table_num_elements as usize;
            for rand in random_pairs.iter().take(count) {
                let col = ((rand[0].clamp(0.0, 0.999_999) * (cols as f32)) as usize).min(cols - 1);
                let selected =
                    if built.table_offset_words >= 0 && built.static_table.len() >= cols * 3 {
                        let prob = built.static_table[col * 3];
                        let pick = if rand[1] >= prob { 2 } else { 1 };
                        built.static_table[col * 3 + pick] as i32
                    } else {
                        base_index + (col as i32)
                    };
                out.push(selected);
            }
        } else {
            out.resize(count, base_index);
        }
        out
    }

    /// Migrate legacy positional weights array matching `UNiagaraStatelessModule_MeshIndex::PostLoad`.
    pub fn post_load_migrate_legacy_weights(&mut self, legacy_weights: &[f32]) {
        if legacy_weights.is_empty() {
            return;
        }
        let span = i64::from(self.range_max) - i64::from(self.range_min);
        if span > 0 && span < 256 {
            self.selection_mode = ENSMMeshIndexSelectionMode::Weighted;
            self.mesh_index_weights.clear();
            for i in 0..=(span as usize) {
                let w = legacy_weights.get(i).copied().unwrap_or(0.0).max(0.0);
                self.mesh_index_weights
                    .push(FNiagaraStatelessMeshIndexWeight {
                        mesh_index: self.range_min + (i as i32),
                        weight: w,
                    });
            }
        }
    }
}

/// Build Vose alias table packed as 3 floats per column matching `BuildWeightedData`.
fn build_weighted_data(
    build_context: &mut FNiagaraStatelessEmitterDataBuildContext,
    weights: &[FNiagaraStatelessMeshIndexWeight],
    built: &mut FMeshIndexBuiltData,
) -> Result<(), String> {
    if weights.len() <= 1 {
        built.index_bits = weights.first().map_or(0, |w| w.mesh_index.max(0) as u32);
        return Ok(());
    }
    let n = weights.len();
    let mut per_entry: Vec<f32> = weights.iter().map(|w| w.weight.max(0.0)).collect();
    let mut total: f32 = per_entry.iter().sum();
    if total <= 0.0 {
        per_entry.fill(1.0);
        total = n as f32;
    }

    let mut prob = vec![0.0f32; n];
    let mut alias = vec![0usize; n];
    let mut scaled: Vec<f32> = per_entry.iter().map(|&w| w * (n as f32) / total).collect();
    let mut small = Vec::new();
    let mut large = Vec::new();
    for (i, &s) in scaled.iter().enumerate() {
        if s < 1.0 {
            small.push(i);
        } else {
            large.push(i);
        }
    }
    while !small.is_empty() && !large.is_empty() {
        if let (Some(l), Some(g)) = (small.pop(), large.pop()) {
            prob[l] = scaled[l];
            alias[l] = g;
            scaled[g] = (scaled[g] + scaled[l]) - 1.0;
            if scaled[g] < 1.0 {
                small.push(g);
            } else {
                large.push(g);
            }
        }
    }
    for g in large {
        prob[g] = 1.0;
    }
    for l in small {
        prob[l] = 1.0;
    }

    let mut static_data = Vec::with_capacity(n * 3);
    for i in 0..n {
        static_data.push(prob[i]);
        static_data.push(weights[i].mesh_index.max(0) as f32);
        static_data.push(weights[alias[i]].mesh_index.max(0) as f32);
    }
    built.index_bits = 0;
    built.table_num_elements = n as i32;
    built.table_offset_words = build_context.add_static_data_f32(&static_data)? as i32;
    built.static_table = static_data;
    Ok(())
}

/// Clamp and pack a non-negative integer range matching `BuildRangeData`.
fn build_range_data(min_val: i32, max_val: i32, built: &mut FMeshIndexBuiltData) {
    let first = min_val.min(max_val).max(0);
    let last = min_val.max(max_val).max(0);
    let num = (i64::from(last) - i64::from(first) + 1).min(i64::from(i32::MAX)) as i32;
    built.index_bits = first as u32;
    built.table_num_elements = if num > 1 { num } else { 0 };
}
