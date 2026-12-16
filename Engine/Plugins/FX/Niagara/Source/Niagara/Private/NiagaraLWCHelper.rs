use crate::compiled_data::FNiagaraDataSetCompiledData;
use crate::dataset::FNiagaraDataSet;

/// Prefix prepended to interpolated previous-frame parameters matching `INTERPOLATED_PARAMETER_PREFIX`.
pub const INTERPOLATED_PARAMETER_PREFIX: &str = "Previous.";

/// Default maximum position attributes shifted per compute dispatch (`FNiagaraLWCTileShiftPositionsCS::MaxPositions`).
pub const LWC_MAX_POSITIONS_PER_JOB: usize = 16;

/// Single GPU tile-shift dispatch descriptor matching `FNiagaraLWCTileShiftPositionsCS::FParameters`.
#[derive(Clone, Debug, PartialEq)]
pub struct FLWCGpuRebaseJob {
    pub float_buffer_stride_floats: u32,
    pub num_instances: u32,
    pub count_buffer_offset: u32,
    pub tile_shift: [f32; 3],
    pub position_component_offsets: Vec<u32>,
}

/// Shift all `"Position"` attributes of one instance in `dataset` by `tile_shift` (`RebaseDataSet(iInstance)`).
pub fn rebase_data_set_instance(
    tile_shift: [f32; 3],
    dataset: &mut FNiagaraDataSet,
    instance: usize,
) {
    let compiled = dataset.get_compiled_data().clone();
    let Some(buf) = dataset.get_current_data_mut() else {
        return;
    };
    if instance >= buf.get_num_instances() as usize {
        return;
    }
    let count = compiled
        .variables
        .len()
        .min(compiled.variable_layouts.len());
    for i in 0..count {
        if compiled.variables[i].type_name != "Position" {
            continue;
        }
        let layout = &compiled.variable_layouts[i];
        if layout.get_num_float_components() != 3 {
            continue;
        }
        let base = layout.get_float_component_start() as usize;
        for (axis, &delta) in tile_shift.iter().enumerate() {
            if let Some(comp) = buf.get_float_component_mut(base + axis) {
                let val = f32::from_bits(comp[instance]) + delta;
                comp[instance] = val.to_bits();
            }
        }
    }
}

/// Shift all `"Position"` attributes for every live instance in `dataset` (`RebaseDataSet`).
pub fn rebase_data_set(tile_shift: [f32; 3], dataset: &mut FNiagaraDataSet) {
    let compiled = dataset.get_compiled_data().clone();
    let Some(buf) = dataset.get_current_data_mut() else {
        return;
    };
    let num_instances = buf.get_num_instances() as usize;
    if num_instances == 0 {
        return;
    }
    let count = compiled
        .variables
        .len()
        .min(compiled.variable_layouts.len());
    for i in 0..count {
        if compiled.variables[i].type_name != "Position" {
            continue;
        }
        let layout = &compiled.variable_layouts[i];
        if layout.get_num_float_components() != 3 {
            continue;
        }
        let base = layout.get_float_component_start() as usize;
        for (axis, &delta) in tile_shift.iter().enumerate() {
            if let Some(comp) = buf.get_float_component_mut(base + axis) {
                for word in comp.iter_mut().take(num_instances) {
                    let val = f32::from_bits(*word) + delta;
                    *word = val.to_bits();
                }
            }
        }
    }
}

/// Chunk GPU `"Position"` attribute offsets into compute jobs matching `RebaseGPUEmitters`.
pub fn build_gpu_rebase_jobs(
    tile_shift: [f32; 3],
    compiled: &FNiagaraDataSetCompiledData,
    float_buffer_stride_floats: u32,
    num_instances: u32,
    count_buffer_offset: u32,
    max_positions_per_job: usize,
) -> Vec<FLWCGpuRebaseJob> {
    if num_instances == 0 || count_buffer_offset == u32::MAX || max_positions_per_job == 0 {
        return Vec::new();
    }
    let count = compiled
        .variables
        .len()
        .min(compiled.variable_layouts.len());
    let mut offsets = Vec::new();
    for i in 0..count {
        if compiled.variables[i].type_name == "Position"
            && compiled.variable_layouts[i].get_num_float_components() == 3
        {
            offsets.push(compiled.variable_layouts[i].get_float_component_start());
        }
    }
    offsets
        .chunks(max_positions_per_job)
        .map(|chunk| FLWCGpuRebaseJob {
            float_buffer_stride_floats,
            num_instances,
            count_buffer_offset,
            tile_shift,
            position_component_offsets: chunk.to_vec(),
        })
        .collect()
}

/// Named parameter offset entry inspected by `rebase_interpolated_position_parameters`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FParamOffsetEntry {
    pub name: String,
    pub offset_bytes: usize,
    pub size_bytes: usize,
}

/// Shift `"Previous.<Name>"` 12-byte position/Vec3 entries in a parameter store (`RebaseInterpolatedPositionParameters`).
pub fn rebase_interpolated_position_parameters(
    tile_shift: [f32; 3],
    position_names: &[&str],
    entries: &[FParamOffsetEntry],
    param_data: &mut [u8],
) -> usize {
    if position_names.is_empty() {
        return 0;
    }
    let prev_names: Vec<String> = position_names
        .iter()
        .map(|n| format!("{INTERPOLATED_PARAMETER_PREFIX}{n}"))
        .collect();
    let mut rebased = 0usize;
    for prev_name in &prev_names {
        if let Some(entry) = entries
            .iter()
            .find(|e| e.name == *prev_name && e.size_bytes == 12)
            && entry.offset_bytes + 12 <= param_data.len()
        {
            for (axis, &delta) in tile_shift.iter().enumerate() {
                let off = entry.offset_bytes + axis * 4;
                let cur = f32::from_le_bytes([
                    param_data[off],
                    param_data[off + 1],
                    param_data[off + 2],
                    param_data[off + 3],
                ]);
                param_data[off..off + 4].copy_from_slice(&(cur + delta).to_le_bytes());
            }
            rebased += 1;
        }
    }
    rebased
}
