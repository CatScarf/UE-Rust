use std::collections::BTreeMap;

/// Capturable parameter entry mirroring `FNiagaraVariableWithOffset` in a parameter store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FSimCacheDebugParameter {
    pub name: String,
    pub type_name: String,
    pub is_data_interface: bool,
    pub is_uobject: bool,
    pub offset: i32,
    pub data: Vec<u8>,
}

impl FSimCacheDebugParameter {
    /// Return whether this parameter should be captured matching `ShouldCaptureParameter`.
    pub fn should_capture(&self) -> bool {
        !self.name.is_empty()
            && !self.type_name.is_empty()
            && !self.is_data_interface
            && !self.is_uobject
            && self.offset >= 0
    }
}

/// Snapshot of a parameter store captured by `UNiagaraSimCacheDebugData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FSimCacheDebugParameterStore {
    pub parameters: Vec<FSimCacheDebugParameter>,
}

impl FSimCacheDebugParameterStore {
    /// Return true if any parameter passes `should_capture` matching `HasCapturableParameters`.
    pub fn has_capturable_parameters(&self) -> bool {
        self.parameters.iter().any(|p| p.should_capture())
    }

    /// Compute deterministic FNV-1a hash over capturable parameters matching `GetParameterStoreHash`.
    pub fn compute_hash(&self) -> u32 {
        let mut hash: u32 = 2_166_136_261;
        for p in &self.parameters {
            if !p.should_capture() {
                continue;
            }
            for b in p.name.as_bytes() {
                hash ^= u32::from(*b);
                hash = hash.wrapping_mul(16_777_619);
            }
            for b in p.type_name.as_bytes() {
                hash ^= u32::from(*b);
                hash = hash.wrapping_mul(16_777_619);
            }
            for b in &p.data {
                hash ^= u32::from(*b);
                hash = hash.wrapping_mul(16_777_619);
            }
        }
        hash
    }

    /// Compare a pooled filtered store against a raw source store matching `IsPooledStoreEqualTo`.
    pub fn is_pooled_equal_to(&self, source_store: &Self) -> bool {
        let mut pooled_idx = 0usize;
        for src in &source_store.parameters {
            if !src.should_capture() {
                continue;
            }
            let Some(pooled) = self.parameters.get(pooled_idx) else {
                return false;
            };
            pooled_idx += 1;
            if pooled.name != src.name
                || pooled.type_name != src.type_name
                || pooled.data != src.data
            {
                return false;
            }
        }
        pooled_idx == self.parameters.len()
    }

    /// Copy only capturable parameters into a compacted store matching `CopyParameters`.
    pub fn copy_capturable(&self) -> Self {
        let mut out = Vec::new();
        let mut next_offset = 0i32;
        for src in &self.parameters {
            if !src.should_capture() {
                continue;
            }
            let len = src.data.len() as i32;
            out.push(FSimCacheDebugParameter {
                name: src.name.clone(),
                type_name: src.type_name.clone(),
                is_data_interface: false,
                is_uobject: false,
                offset: next_offset,
                data: src.data.clone(),
            });
            next_offset += len;
        }
        Self { parameters: out }
    }
}

/// Per-frame lookup table of captured store names to deduplicated pool indices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraSimCacheDebugDataFrame {
    pub parameter_store_indices: BTreeMap<String, usize>,
}

/// Emitter parameter stores provided when capturing a frame.
#[derive(Clone, Debug, Default)]
pub struct FSimCacheEmitterDebugCaptureInput {
    pub emitter_name: String,
    pub renderer_bindings: FSimCacheDebugParameterStore,
    pub gpu_context: Option<FSimCacheDebugParameterStore>,
    pub spawn_context: Option<FSimCacheDebugParameterStore>,
    pub update_context: Option<FSimCacheDebugParameterStore>,
}

/// System-wide input stores captured during `UNiagaraSimCacheDebugData::CaptureFrame`.
#[derive(Clone, Debug, Default)]
pub struct FSimCacheSystemDebugCaptureInput {
    pub override_parameters: Option<FSimCacheDebugParameterStore>,
    pub instance_parameters: FSimCacheDebugParameterStore,
    pub system_spawn: Option<FSimCacheDebugParameterStore>,
    pub system_update: Option<FSimCacheDebugParameterStore>,
    pub static_variables: Option<FSimCacheDebugParameterStore>,
    pub emitters: Vec<FSimCacheEmitterDebugCaptureInput>,
}

/// Deduplicated sim-cache debug parameter store archive matching `UNiagaraSimCacheDebugData`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraSimCacheDebugData {
    pub frames: Vec<FNiagaraSimCacheDebugDataFrame>,
    pub parameter_stores: Vec<FSimCacheDebugParameterStore>,
    pub parameter_store_hash_lookup: BTreeMap<u32, Vec<usize>>,
}

impl UNiagaraSimCacheDebugData {
    /// Capture all system and emitter parameter stores for `frame_number` matching `CaptureFrame`.
    pub fn capture_frame(&mut self, frame_number: usize, input: &FSimCacheSystemDebugCaptureInput) {
        if self.frames.len() <= frame_number {
            self.frames
                .resize_with(frame_number + 1, FNiagaraSimCacheDebugDataFrame::default);
        }
        if let Some(ref overrides) = input.override_parameters {
            self.add_parameter_store(frame_number, "OverrideParameters", overrides);
        }
        self.add_parameter_store(
            frame_number,
            "InstanceParameters",
            &input.instance_parameters,
        );
        if let Some(ref sys_spawn) = input.system_spawn {
            self.add_parameter_store(frame_number, "System Spawn", sys_spawn);
        }
        if let Some(ref sys_update) = input.system_update {
            self.add_parameter_store(frame_number, "System Update", sys_update);
        }
        if let Some(ref static_vars) = input.static_variables {
            self.add_parameter_store(frame_number, "Static Variables", static_vars);
        }
        for emitter in &input.emitters {
            self.add_parameter_store(
                frame_number,
                &format!("{} RendererBindings", emitter.emitter_name),
                &emitter.renderer_bindings,
            );
            if let Some(ref gpu) = emitter.gpu_context {
                self.add_parameter_store(
                    frame_number,
                    &format!("{} GPUContext", emitter.emitter_name),
                    gpu,
                );
            }
            if let Some(ref spawn) = emitter.spawn_context {
                self.add_parameter_store(
                    frame_number,
                    &format!("{} Spawn", emitter.emitter_name),
                    spawn,
                );
            }
            if let Some(ref update) = emitter.update_context {
                self.add_parameter_store(
                    frame_number,
                    &format!("{} Update", emitter.emitter_name),
                    update,
                );
            }
        }
    }

    /// Look up a captured parameter store by frame and name matching `FindParameterStore`.
    pub fn find_parameter_store(
        &self,
        frame_index: usize,
        store_name: &str,
    ) -> Option<&FSimCacheDebugParameterStore> {
        let frame = self.frames.get(frame_index)?;
        let &store_idx = frame.parameter_store_indices.get(store_name)?;
        self.parameter_stores.get(store_idx)
    }

    /// Add a parameter store to a frame if it has capturable entries (`AddParameterStore`).
    pub fn add_parameter_store(
        &mut self,
        frame_index: usize,
        store_name: &str,
        source_store: &FSimCacheDebugParameterStore,
    ) {
        if source_store.has_capturable_parameters() {
            let idx = self.find_or_add_parameter_store(source_store);
            if let Some(frame) = self.frames.get_mut(frame_index) {
                frame
                    .parameter_store_indices
                    .insert(store_name.to_string(), idx);
            }
        }
    }

    /// Deduplicate parameter stores by content hash and equality (`FindOrAddParameterStore`).
    pub fn find_or_add_parameter_store(
        &mut self,
        source_store: &FSimCacheDebugParameterStore,
    ) -> usize {
        let store_hash = source_store.compute_hash();
        if let Some(candidates) = self.parameter_store_hash_lookup.get(&store_hash) {
            for &idx in candidates {
                if self.parameter_stores[idx].is_pooled_equal_to(source_store) {
                    return idx;
                }
            }
        }
        let store_idx = self.parameter_stores.len();
        self.parameter_stores.push(source_store.copy_capturable());
        self.parameter_store_hash_lookup
            .entry(store_hash)
            .or_default()
            .push(store_idx);
        store_idx
    }
}
