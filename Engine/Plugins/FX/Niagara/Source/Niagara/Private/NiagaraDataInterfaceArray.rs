use crate::niagara_data_interface_array_impl::{
    FNDIArraySimCacheDataFrame, FNiagaraDataInterfaceArrayImplInternal,
};
use crate::niagara_data_interface_utilities::{
    FNiagaraDIParameterStoreView, FNiagaraUtilityScriptView, for_each_gpu_function,
};
use hashbrown::HashMap;

/// GPU synchronization mode matching `ENiagaraGpuSyncMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraGpuSyncMode {
    #[default]
    None,
    SyncCpuToGpu,
    SyncGpuToCpu,
    SyncBoth,
}

/// Sub-slice deduplicated SimCache buffer matching `UNDIArraySimCacheData` in `NiagaraDataInterfaceArray.cpp`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FArraySimCacheStorage {
    pub cpu_frame_data: Vec<FNDIArraySimCacheDataFrame>,
    pub gpu_frame_data: Vec<FNDIArraySimCacheDataFrame>,
    pub buffer_data: Vec<u8>,
}

impl FArraySimCacheStorage {
    /// Locate an identical byte slice anywhere inside `buffer_data` or append it (`UNDIArraySimCacheData::FindOrAddData`).
    pub fn find_or_add_data(&mut self, array_data: &[u8]) -> usize {
        if array_data.is_empty() {
            return 0;
        }
        if self.buffer_data.len() >= array_data.len() {
            let last = self.buffer_data.len() - array_data.len();
            for i in 0..=last {
                if &self.buffer_data[i..i + array_data.len()] == array_data {
                    return i;
                }
            }
        }
        let new_offset = self.buffer_data.len();
        self.buffer_data.extend_from_slice(array_data);
        new_offset
    }
}

/// Feedback error produced by `UNiagaraDataInterfaceArray::GetFeedback`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FArrayFeedbackError {
    pub summary: String,
    pub message: String,
}

/// Base array data interface matching UE `UNiagaraDataInterfaceArray`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceArrayBase {
    pub gpu_sync_mode: ENiagaraGpuSyncMode,
    pub max_elements: i32,
    pub render_data_dirty: bool,
}

impl UNiagaraDataInterfaceArrayBase {
    /// Mark render data dirty matching `MarkRenderDataDirty` called from `PostInitProperties`/`PostLoad`.
    pub fn mark_render_data_dirty(&mut self) {
        self.render_data_dirty = true;
    }

    /// Compare base properties matching `UNiagaraDataInterfaceArray::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.max_elements == other.max_elements && self.gpu_sync_mode == other.gpu_sync_mode
    }

    /// Copy base properties matching `UNiagaraDataInterfaceArray::CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.max_elements = self.max_elements;
        destination.gpu_sync_mode = self.gpu_sync_mode;
        true
    }

    /// Detect GPU read-only vs GPU writer emitter conflicts matching `UNiagaraDataInterfaceArray::GetFeedback`.
    pub fn get_feedback(
        runtime_di_id: u64,
        scripts: &[FNiagaraUtilityScriptView],
        exposed_store: &FNiagaraDIParameterStoreView,
    ) -> Vec<FArrayFeedbackError> {
        let mut script_writes: HashMap<String, (String, bool)> = HashMap::new();
        for_each_gpu_function(
            runtime_di_id,
            scripts,
            exposed_store,
            |script_name, gen_fn| {
                let owner = scripts
                    .iter()
                    .find(|s| s.script_name == script_name)
                    .map_or(script_name, |s| {
                        if s.owner_name.is_empty() {
                            script_name
                        } else {
                            s.owner_name.as_str()
                        }
                    });
                let entry = script_writes
                    .entry(script_name.to_string())
                    .or_insert_with(|| (owner.to_string(), false));
                entry.1 |=
                    FNiagaraDataInterfaceArrayImplInternal::is_rw_function(&gen_fn.definition_name);
                true
            },
        );

        let mut writing_emitters: Vec<String> = Vec::new();
        let mut reading_emitters: Vec<String> = Vec::new();
        for (owner, writes) in script_writes.values() {
            let target = if *writes {
                &mut writing_emitters
            } else {
                &mut reading_emitters
            };
            if !target.contains(owner) {
                target.push(owner.clone());
            }
        }
        writing_emitters.sort();
        reading_emitters.sort();

        if !writing_emitters.is_empty() && !reading_emitters.is_empty() {
            vec![FArrayFeedbackError {
                summary: "GPU array read and write conflict".to_string(),
                message: format!(
                    "GPU emitters ({}) only read this array while GPU emitters ({}) write to it.",
                    reading_emitters.join(", "),
                    writing_emitters.join(", ")
                ),
            }]
        } else {
            Vec::new()
        }
    }

    /// Compare one CPU/GPU SimCache frame of `f32` elements matching `UNiagaraDataInterfaceArray::SimCacheCompareFrame`.
    pub fn sim_cache_compare_frame_f32(
        lhs: &FArraySimCacheStorage,
        rhs: &FArraySimCacheStorage,
        frame_index: usize,
        tolerance: Option<f32>,
    ) -> Result<(), String> {
        let has_cpu =
            frame_index < lhs.cpu_frame_data.len() || frame_index < rhs.cpu_frame_data.len();
        let has_gpu =
            frame_index < lhs.gpu_frame_data.len() || frame_index < rhs.gpu_frame_data.len();
        let cpu_valid =
            frame_index < lhs.cpu_frame_data.len() && frame_index < rhs.cpu_frame_data.len();
        let gpu_valid = !has_gpu
            || (frame_index < lhs.gpu_frame_data.len() && frame_index < rhs.gpu_frame_data.len());
        if !cpu_valid || !gpu_valid {
            return Err("FrameIndex was not valid".to_string());
        }
        let tol = tolerance.unwrap_or(1.0e-8);
        if has_cpu {
            compare_f32_frames(
                &lhs.buffer_data,
                lhs.cpu_frame_data[frame_index],
                &rhs.buffer_data,
                rhs.cpu_frame_data[frame_index],
                tol,
                "CPU",
            )?;
        }
        if has_gpu {
            compare_f32_frames(
                &lhs.buffer_data,
                lhs.gpu_frame_data[frame_index],
                &rhs.buffer_data,
                rhs.gpu_frame_data[frame_index],
                tol,
                "GPU",
            )?;
        }
        Ok(())
    }
}

/// Compare two `FNDIArraySimCacheDataFrame` records element-by-element as `f32`.
fn compare_f32_frames(
    lhs_buf: &[u8],
    lhs_frame: FNDIArraySimCacheDataFrame,
    rhs_buf: &[u8],
    rhs_frame: FNDIArraySimCacheDataFrame,
    tolerance: f32,
    sim_type: &str,
) -> Result<(), String> {
    if lhs_frame.num_elements != rhs_frame.num_elements {
        return Err(format!(
            "Element Count Mismatch ({} -> {}) for {sim_type} data",
            lhs_frame.num_elements, rhs_frame.num_elements
        ));
    }
    for i in 0..lhs_frame.num_elements as usize {
        let lo = lhs_frame.data_offset + i * 4;
        let ro = rhs_frame.data_offset + i * 4;
        let lv = read_f32_le(lhs_buf, lo)?;
        let rv = read_f32_le(rhs_buf, ro)?;
        if (lv - rv).abs() > tolerance {
            return Err(format!(
                "Element {i} Mismatch ({lv} -> {rv}) for {sim_type} data"
            ));
        }
    }
    Ok(())
}

/// Read a little-endian `f32` at `offset` or return a bounds error.
fn read_f32_le(buf: &[u8], offset: usize) -> Result<f32, String> {
    let slice = buf
        .get(offset..offset + 4)
        .ok_or_else(|| format!("SimCache buffer out of bounds at offset {offset}"))?;
    Ok(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}
