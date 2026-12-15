use super::FVMExternalFunction;
use super::bridge;
use super::types::FVecReg;
use super::types::FVectorVMExecCache;
use super::types::FVectorVMExecContext;
use super::types::FVectorVMExecInternal;
use super::types::FVectorVMExtFunctionData;
use super::types::FVectorVMRuntimeContext;
use super::types::FVectorVMState;
use super::{EVectorVMOp, EVectorVMOpCategory};
use super::{
    FDataSetMeta, FVMUserPtr, FVectorVMConstantTable, FVectorVMExternalFunctionContext,
    FVectorVMRandomStream,
};
use super::{op_category, op_from_u8, op_num_inputs, op_num_outputs};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

type FCellMap = BTreeMap<u16, (Rc<RefCell<Vec<u32>>>, bool)>;

const VVM_FLAG_HAS_RAND_INSTRUCTION: u32 = 1 << 3;
const VVM_FLAG_DATA_MAP_CACHE_SETUP: u32 = 1 << 4;
const VVM_FLAG_DATA_MAP_CACHE_FAILED: u32 = 1 << 5;
const VVM_PAGE_SIZE_IN_KB: u32 = 64;
const VVM_MAX_CHUNKS_PER_BATCH: usize = 4;
const VVM_CHUNK_FIXED_OVERHEAD_SIZE: usize = 512;
const VVM_BATCH_STATE_ALIGNED_SIZE: usize = 256;
const VVM_DEFAULT_EPSILON: f32 = 1.0e-8;

/// Whether AllocVectorVMState should verify frozen context data first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EContextDataVerification {
    Verify,
    AlreadyVerified,
}

/// Allocate executable VM state from frozen context data.
pub fn alloc_vector_vm_state(
    context_data: &[u8],
    verification: EContextDataVerification,
) -> Result<Box<FVectorVMState>, String> {
    if context_data.is_empty() {
        return Err("no context data".into());
    }
    if verification == EContextDataVerification::Verify {
        bridge::verify_context_data(context_data)?;
    }
    let mut runtime = FVectorVMRuntimeContext::default();
    bridge::thaw_runtime_context(context_data, &mut runtime)?;
    let num_ptr_regs = runtime.num_temp_registers as usize
        + runtime.num_consts_remapped as usize
        + runtime.num_inputs_remapped as usize * 2
        + runtime.num_output_instructions as usize;
    let chunk_local_output_idx_num_bytes = runtime.max_output_data_set as usize * 4;
    let chunk_local_num_output_num_bytes = runtime.max_output_data_set as usize * 4;
    let chunk_local_output_mask_idx_num_bytes = runtime.max_output_data_set as usize * 8;
    let ext_fn_decode_bytes =
        9 * runtime.max_ext_fn_registers as usize + 16 * runtime.num_dummy_regs_req as usize;
    let reg_ptr_table_bytes = 9 * num_ptr_regs;
    let batch_overhead_size = align64(VVM_BATCH_STATE_ALIGNED_SIZE)
        + chunk_local_output_idx_num_bytes
        + chunk_local_num_output_num_bytes
        + chunk_local_output_mask_idx_num_bytes
        + ext_fn_decode_bytes
        + reg_ptr_table_bytes
        + VVM_CHUNK_FIXED_OVERHEAD_SIZE;
    let state = FVectorVMState {
        bytecode: runtime.output_bytecode.clone(),
        constant_buffers: vec![
            FVecReg::default();
            runtime.num_consts_remapped as usize
                + runtime.num_no_advance_inputs as usize
        ],
        ext_function_table: runtime
            .ext_fn_table
            .iter()
            .map(|entry| FVectorVMExtFunctionData {
                function: None,
                num_inputs: entry.num_inputs,
                num_outputs: entry.num_outputs,
            })
            .collect(),
        num_output_per_data_set: vec![0; runtime.max_output_data_set as usize],
        const_remap_table: runtime.const_remap.clone(),
        input_remap_table: runtime.input_remap_table.clone(),
        input_data_set_offsets: runtime.input_data_set_offsets.clone(),
        output_remap_data_set_idx: runtime.output_remap_data_set_idx.clone(),
        output_remap_data_type: runtime.output_remap_data_type.clone(),
        output_remap_dst: runtime.output_remap_dst.clone(),
        const_map_cache_idx: vec![0; runtime.num_consts_remapped as usize],
        const_map_cache_src: vec![0; runtime.num_consts_remapped as usize],
        input_map_cache_idx: vec![0; runtime.num_inputs_remapped as usize],
        input_map_cache_src: vec![0; runtime.num_inputs_remapped as usize],
        num_instances_exec_cached: -1,
        flags: runtime.flags & !(VVM_FLAG_DATA_MAP_CACHE_SETUP | VVM_FLAG_DATA_MAP_CACHE_FAILED),
        num_ext_functions: runtime.num_ext_fns,
        max_ext_fn_registers: runtime.max_ext_fn_registers,
        num_temp_registers: runtime.num_temp_registers,
        num_const_buffers: u32::from(runtime.num_consts_remapped),
        num_input_buffers: u32::from(runtime.num_inputs_remapped),
        num_input_data_sets: u32::from(runtime.num_input_data_sets),
        num_outputs_remapped: u32::from(runtime.num_outputs_remapped),
        num_output_buffers: u32::from(runtime.num_output_instructions),
        max_output_data_set: runtime.max_output_data_set,
        num_dummy_regs_required: runtime.num_dummy_regs_req,
        batch_overhead_size: batch_overhead_size as u32,
        chunk_local_data_output_idx_num_bytes: chunk_local_output_idx_num_bytes as u32,
        chunk_local_num_output_num_bytes: chunk_local_num_output_num_bytes as u32,
        chunk_local_output_mask_idx_num_bytes: chunk_local_output_mask_idx_num_bytes as u32,
        optimizer_hash_id: runtime.optimize_hash_id,
        exec_ctx_cache: super::types::FVectorVMExecCache::default(),
        ..FVectorVMState::default()
    };
    Ok(Box::new(state))
}

/// Release a VM state previously allocated by AllocVectorVMState.
pub fn free_vector_vm_state(_state: Box<FVectorVMState>) {}

/// Align a size up to 64 bytes.
fn align64(value: usize) -> usize {
    (value + 63) & !63
}

/// Align a loop count up to four loops.
fn align_loops(value: usize) -> usize {
    (value + VVM_MAX_CHUNKS_PER_BATCH - 1) & !(VVM_MAX_CHUNKS_PER_BATCH - 1)
}

/// Build the constant and input mapping caches for the supplied tables.
fn build_map_table_caches(
    state: &mut FVectorVMState,
    data_sets: &[FDataSetMeta],
    constant_tables: &[FVectorVMConstantTable],
) -> bool {
    if constant_tables.len() > 0xFF || state.num_const_buffers > 0xFFFF {
        return false;
    }
    for index in 0..state.num_const_buffers as usize {
        let Some(&remapped) = state.const_remap_table.get(index) else {
            return false;
        };
        let remapped = u32::from(remapped);
        let mut accumulator = 0u32;
        let mut found = false;
        for (table_index, table) in constant_tables.iter().enumerate() {
            let num_dwords = table.data.len() as u32;
            if accumulator + num_dwords > remapped {
                let dword = remapped - accumulator;
                if dword >= 0xFFFF {
                    return false;
                }
                if index >= state.const_map_cache_idx.len()
                    || index >= state.const_map_cache_src.len()
                {
                    return false;
                }
                state.const_map_cache_idx[index] = table_index as u8;
                state.const_map_cache_src[index] = dword as u16;
                found = true;
                break;
            }
            accumulator = accumulator.saturating_add(num_dwords);
        }
        if !found {
            return false;
        }
    }
    if state.num_input_data_sets > 0 {
        let mut input_counter = 0usize;
        let num_input_data_sets = (state.num_input_data_sets as usize).min(data_sets.len());
        for (data_set_index, data_set) in data_sets.iter().enumerate().take(num_input_data_sets) {
            let offset_base = data_set_index * 8;
            if offset_base + 8 > state.input_data_set_offsets.len() {
                return false;
            }
            let mut offsets = [0u16; 8];
            offsets.copy_from_slice(&state.input_data_set_offsets[offset_base..offset_base + 8]);
            for type_index in 0..3 {
                let start = offsets[type_index] as usize;
                let end = offsets[type_index + 1] as usize;
                if end < start {
                    return false;
                }
                let type_offset = data_set.input_register_type_offsets[type_index];
                for remap_index in start..end {
                    let Some(&remap) = state.input_remap_table.get(remap_index) else {
                        return false;
                    };
                    if input_counter >= state.num_input_buffers as usize {
                        return false;
                    }
                    state.input_map_cache_idx[input_counter] = data_set_index as u8;
                    let src =
                        (type_offset + u32::from(remap)) as u16 | (((type_index & 2) as u16) << 13);
                    state.input_map_cache_src[input_counter] = src;
                    input_counter += 1;
                }
            }
            if offsets[7] > 0 {
                for type_index in 0..3 {
                    let start = offsets[type_index + 3] as usize;
                    let end = offsets[type_index + 4] as usize;
                    if end < start {
                        return false;
                    }
                    let type_offset = data_set.input_register_type_offsets[type_index];
                    for remap_index in start..end {
                        let Some(&remap) = state.input_remap_table.get(remap_index) else {
                            return false;
                        };
                        if input_counter >= state.num_input_buffers as usize {
                            return false;
                        }
                        state.input_map_cache_idx[input_counter] = data_set_index as u8;
                        let src = (type_offset + u32::from(remap)) as u16
                            | 0x8000
                            | (((type_index & 2) as u16) << 13);
                        state.input_map_cache_src[input_counter] = src;
                        input_counter += 1;
                    }
                }
            }
        }
        if input_counter != state.num_input_buffers as usize {
            return false;
        }
    } else if state.num_input_buffers != 0 {
        return false;
    }
    true
}

/// Per-execution XORWOW state and external-function random stream.
struct FRandState {
    state: [[u32; 4]; 5],
    counters: [u32; 4],
    stream: FVectorVMRandomStream,
}

impl FRandState {
    /// Seed the xorwow state for a batch.
    fn seed(&mut self) {
        let mut pcg_state = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as u64)
            .unwrap_or(0)
            | 1;
        let pcg_inc = pcg_state ^ 0xCAFE_F00D_D15E_A5E5u64 | 1;
        pcg_state ^= pcg_state << 32;
        for state_slot in &mut self.state {
            let mut values = [0u32; 4];
            for value in &mut values {
                let old_state = pcg_state;
                pcg_state = old_state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(pcg_inc);
                let xor_shifted = (((old_state >> 18) ^ old_state) >> 27) as u32;
                let rot = (old_state >> 59) as u32;
                *value = (xor_shifted >> rot) | (xor_shifted << ((0u32.wrapping_sub(rot)) & 31));
            }
            *state_slot = values;
        }
        self.counters = [
            pcg_inc as u32,
            (pcg_inc >> 32) as u32,
            pcg_state as u32,
            (pcg_state >> 32) as u32,
        ];
        self.stream.generate_new_seed();
    }

    /// Advance the vector XORWOW state and return four 32-bit results.
    fn step(&mut self) -> [u32; 4] {
        let t = self.state[4];
        let s = self.state[0];
        self.state[4] = self.state[3];
        self.state[3] = self.state[2];
        self.state[2] = self.state[1];
        self.state[1] = s;
        let mut result = [0u32; 4];
        for lane in 0..4 {
            let mut value = t[lane];
            value ^= value >> 2;
            value ^= value << 1;
            value ^= s[lane] ^ (s[lane] ^ (s[lane] << 4));
            self.state[0][lane] = value;
            self.counters[lane] = self.counters[lane].wrapping_add(362437);
            result[lane] = value.wrapping_add(self.counters[lane]);
        }
        result
    }

    /// Advance the state and multiply the random fraction by each input lane.
    fn next_random(&mut self, input: [u32; 4]) -> [u32; 4] {
        let random = self.step();
        let mut output = [0u32; 4];
        for lane in 0..4 {
            let fraction = f32::from_bits(0x3F80_0000 | (random[lane] >> 9)) - 1.0;
            output[lane] = (fraction * f32::from_bits(input[lane])).to_bits();
        }
        output
    }
}

/// Inclusive input-register mapping decoded from the state caches.
struct FInputInfo {
    data_set: usize,
    component: usize,
    no_advance: bool,
    slot: usize,
}

/// Execution state for one chunk of instances.
struct FChunk<'a> {
    state: &'a mut FVectorVMState,
    data_sets: &'a mut [FDataSetMeta],
    user_ptr_table: &'a [FVMUserPtr],
    no_advance_slots: &'a [Option<usize>],
    start_instance: i32,
    num_instances: usize,
    num_loops: usize,
    temp_registers: Vec<Vec<u32>>,
    output_origin: Vec<i32>,
    chunk_local_output_count: Vec<usize>,
    starting_output_idx: Vec<i32>,
    output_masks: Vec<Vec<u8>>,
    rand_state: &'a mut FRandState,
    rand_counters: Rc<RefCell<Vec<i32>>>,
}

/// Convert float bits to an integer using truncation and the x86 out-of-range value.
fn f2i_bits(value: f32) -> u32 {
    if !(value > -2147483648.0f32 && value < 2147483648.0f32) {
        return 0x8000_0000;
    }
    (value as i32) as u32
}

/// Convert a boolean condition into a full-width bit mask.
fn bool_mask(value: bool) -> u32 {
    if value { 0xFFFF_FFFF } else { 0 }
}

/// Bitwise select between two 32-bit values.
fn select_bits(mask: u32, when_true: u32, when_false: u32) -> u32 {
    (mask & when_true) | (!mask & when_false)
}

/// Guarded float division matching VectorSelect(|b| > Epsilon, a / b, 0).
fn div_guard(a: f32, b: f32) -> f32 {
    if b.abs() > VVM_DEFAULT_EPSILON {
        a / b
    } else {
        0.0
    }
}

/// Guarded reciprocal matching VectorSelect(|a| > Epsilon, 1 / a, 0).
fn rcp_guard(a: f32) -> f32 {
    if a.abs() > VVM_DEFAULT_EPSILON {
        1.0 / a
    } else {
        0.0
    }
}

/// Guarded reciprocal square root matching VectorSelect(a > Epsilon, rsq(a), 0).
fn rsq_guard(a: f32) -> f32 {
    if a > VVM_DEFAULT_EPSILON {
        1.0 / a.sqrt()
    } else {
        0.0
    }
}

/// Guarded square root matching VectorSelect(a > Epsilon, sqrt(a), 0).
fn sqrt_guard(a: f32) -> f32 {
    if a > VVM_DEFAULT_EPSILON {
        a.sqrt()
    } else {
        0.0
    }
}

/// Guarded power matching VectorSelect(a > Epsilon, pow(a, b), 0).
fn pow_guard(a: f32, b: f32) -> f32 {
    if a > VVM_DEFAULT_EPSILON {
        a.powf(b)
    } else {
        0.0
    }
}

/// Vector acos implementation using atan2 and a guarded square root.
fn acos_impl(a: f32) -> f32 {
    let s = (1.0 - a) * (1.0 + a);
    let root = if s > VVM_DEFAULT_EPSILON {
        s.sqrt()
    } else {
        0.0
    };
    root.atan2(a)
}

/// Convert an IEEE half value to float bits.
fn f16_to_f32_bits(bits: u16) -> u32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = u32::from((bits >> 10) & 0x1F);
    let mantissa = u32::from(bits & 0x03FF);
    if exponent == 0 {
        if mantissa == 0 {
            return sign;
        }
        let mut shifted = mantissa;
        let mut exp = -14i32;
        while shifted & 0x400 == 0 {
            shifted <<= 1;
            exp -= 1;
        }
        shifted &= 0x03FF;
        let exp_bits = ((exp + 127) as u32) << 23;
        return sign | exp_bits | (shifted << 13);
    }
    if exponent == 0x1F {
        return sign | 0x7F80_0000 | (mantissa << 13);
    }
    let exp_bits = (exponent + 112) << 23;
    sign | exp_bits | (mantissa << 13)
}

/// Convert float bits to IEEE half using round-to-nearest-even.
fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exponent = ((bits >> 23) & 0xFF) as i32;
    let mantissa = bits & 0x007F_FFFF;
    if exponent == 0xFF {
        let nan = if mantissa != 0 { 0x0200 } else { 0 };
        return sign | 0x7C00 | nan;
    }
    let exp = exponent - 127 + 15;
    if exp >= 0x1F {
        return sign | 0x7C00;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let mantissa_with_hidden = mantissa | 0x0080_0000;
        let shift = (14 - exp) as u32;
        let mut half = mantissa_with_hidden >> shift;
        let remainder_mask = (1u32 << shift) - 1;
        let remainder = mantissa_with_hidden & remainder_mask;
        let halfway = 1u32 << (shift - 1);
        if remainder > halfway || (remainder == halfway && (half & 1) != 0) {
            half += 1;
        }
        return sign | half as u16;
    }
    let mut half = ((exp as u32) << 10) | (mantissa >> 13);
    let remainder = mantissa & 0x1FFF;
    if remainder > 0x1000 || (remainder == 0x1000 && (half & 1) != 0) {
        half += 1;
    }
    if half & 0x7C00 == 0x7C00 {
        return sign | 0x7C00;
    }
    sign | half as u16
}

impl FChunk<'_> {
    /// Return the register table ranges for temps, inputs and outputs.
    fn register_ranges(&self) -> (usize, usize, usize, usize) {
        let num_temps = self.state.num_temp_registers as usize;
        let const_base = num_temps;
        let input_base = const_base + self.state.num_const_buffers as usize;
        let input_end = input_base + self.state.num_input_buffers as usize;
        let output_base = input_end + self.state.num_input_buffers as usize;
        (const_base, input_base, input_end, output_base)
    }

    /// Decode one input-register mapping from the state caches.
    fn input_info(&self, input_index: usize) -> Option<FInputInfo> {
        let data_set = *self.state.input_map_cache_idx.get(input_index)? as usize;
        let src = *self.state.input_map_cache_src.get(input_index)?;
        let no_advance = src & 0x8000 != 0;
        let component = (src & 0x3FFF) as usize;
        let slot = self
            .no_advance_slots
            .get(input_index)
            .and_then(|value| *value)
            .unwrap_or(0);
        Some(FInputInfo {
            data_set,
            component,
            no_advance,
            slot,
        })
    }

    /// Return whether a register holds one value for all instances.
    fn is_uniform_register(&self, reg: u16) -> bool {
        let (const_base, input_base, input_end, _) = self.register_ranges();
        let reg = reg as usize;
        if reg < const_base {
            return false;
        }
        if reg < input_base {
            return true;
        }
        if reg < input_end {
            return self
                .input_info(reg - input_base)
                .is_some_and(|info| info.no_advance);
        }
        false
    }

    /// Read one register lane for a chunk-local instance.
    fn read_register(&self, reg: u16, local: usize) -> u32 {
        let (const_base, input_base, input_end, output_base) = self.register_ranges();
        let reg = reg as usize;
        if reg < const_base {
            return self
                .temp_registers
                .get(reg)
                .and_then(|values| values.get(local))
                .copied()
                .unwrap_or(0);
        }
        if reg < input_base {
            let const_index = reg - const_base;
            return self
                .state
                .constant_buffers
                .get(const_index)
                .map(|value| value.words[0])
                .unwrap_or(0);
        }
        if reg < input_end {
            let Some(info) = self.input_info(reg - input_base) else {
                return 0;
            };
            if info.no_advance {
                return self
                    .state
                    .constant_buffers
                    .get(self.state.num_const_buffers as usize + info.slot)
                    .map(|value| value.words[0])
                    .unwrap_or(0);
            }
            let Some(data_set) = self.data_sets.get(info.data_set) else {
                return 0;
            };
            let index = data_set.instance_offset + self.start_instance + local as i32;
            if index < 0 {
                return 0;
            }
            return data_set
                .input_registers
                .get(info.component)
                .and_then(|values| values.get(index as usize))
                .copied()
                .unwrap_or(0);
        }
        if reg < output_base || reg >= output_base + self.state.num_output_buffers as usize {
            return 0;
        }
        let output_index = reg - output_base;
        let Some(&data_set_index) = self.state.output_remap_data_set_idx.get(output_index) else {
            return 0;
        };
        let Some(&data_type) = self.state.output_remap_data_type.get(output_index) else {
            return 0;
        };
        let Some(&destination) = self.state.output_remap_dst.get(output_index) else {
            return 0;
        };
        if destination == 0xFFFF {
            return 0;
        }
        let data_set_index = data_set_index as usize;
        let Some(data_set) = self.data_sets.get(data_set_index) else {
            return 0;
        };
        let component = data_set.output_register_type_offsets[data_type as usize] as usize
            + destination as usize;
        let origin = self.output_origin.get(data_set_index).copied().unwrap_or(0);
        let index = origin + local as i32;
        if index < 0 {
            return 0;
        }
        data_set
            .output_registers
            .get(component)
            .and_then(|values| values.get(index as usize))
            .copied()
            .unwrap_or(0)
    }

    /// Write one register lane for a chunk-local instance.
    fn write_register(&mut self, reg: u16, local: usize, value: u32) {
        let (const_base, _input_base, _input_end, output_base) = self.register_ranges();
        let reg = reg as usize;
        if reg < const_base {
            if let Some(values) = self.temp_registers.get_mut(reg)
                && let Some(slot) = values.get_mut(local)
            {
                *slot = value;
            }
            return;
        }
        if reg < output_base || reg >= output_base + self.state.num_output_buffers as usize {
            return;
        }
        let output_index = reg - output_base;
        let Some(&data_set_index) = self.state.output_remap_data_set_idx.get(output_index) else {
            return;
        };
        let Some(&data_type) = self.state.output_remap_data_type.get(output_index) else {
            return;
        };
        let Some(&destination) = self.state.output_remap_dst.get(output_index) else {
            return;
        };
        if destination == 0xFFFF {
            return;
        }
        let data_set_index = data_set_index as usize;
        let origin = self.output_origin.get(data_set_index).copied().unwrap_or(0);
        let index = origin + local as i32;
        if index < 0 {
            return;
        }
        let Some(data_set) = self.data_sets.get_mut(data_set_index) else {
            return;
        };
        let component = data_set.output_register_type_offsets[data_type as usize] as usize
            + destination as usize;
        if let Some(values) = data_set.output_registers.get_mut(component)
            && let Some(slot) = values.get_mut(index as usize)
        {
            *slot = value;
        }
    }

    /// Resolve an output register to its data set and component index.
    fn output_component(&self, reg: u16) -> Option<(usize, usize)> {
        let (_, _, _, output_base) = self.register_ranges();
        let reg = reg as usize;
        if reg < output_base || reg >= output_base + self.state.num_output_buffers as usize {
            return None;
        }
        let output_index = reg - output_base;
        let data_set_index = *self.state.output_remap_data_set_idx.get(output_index)? as usize;
        let data_type = *self.state.output_remap_data_type.get(output_index)? as usize;
        let destination = *self.state.output_remap_dst.get(output_index)?;
        if destination == 0xFFFF {
            return None;
        }
        let data_set = self.data_sets.get(data_set_index)?;
        Some((
            data_set_index,
            data_set.output_register_type_offsets[data_type] as usize + destination as usize,
        ))
    }

    /// Apply an acquireindex mask for one output data set.
    fn acquire_index(&mut self, keep_reg: u16, data_set_index: u8) {
        let data_set_index = data_set_index as usize;
        if data_set_index >= self.state.max_output_data_set as usize {
            return;
        }
        let num_loops = self.num_loops;
        let num_instances = self.num_instances;
        let mut kept_total = 0usize;
        for loop_index in 0..num_loops {
            let mut mask = 0u8;
            for lane in 0..4 {
                let local = loop_index * 4 + lane;
                if local >= num_instances {
                    break;
                }
                let value = self.read_register(keep_reg, local);
                if value & 0x8000_0000 != 0 {
                    mask |= 1 << lane;
                }
            }
            if let Some(masks) = self.output_masks.get_mut(data_set_index)
                && let Some(slot) = masks.get_mut(loop_index)
            {
                *slot = mask;
            }
            kept_total += mask.count_ones() as usize;
        }
        let instance_offset = self
            .data_sets
            .get(data_set_index)
            .map(|data_set| data_set.instance_offset)
            .unwrap_or(0);
        let previous = self.state.num_output_per_data_set[data_set_index];
        if let Some(starting) = self.starting_output_idx.get_mut(data_set_index) {
            *starting = instance_offset + previous;
        }
        self.state.num_output_per_data_set[data_set_index] = previous + kept_total as i32;
        if let Some(count) = self.chunk_local_output_count.get_mut(data_set_index) {
            *count += kept_total;
        }
    }

    /// Write instance indices for exec_index or exec_indexf.
    fn exec_index(&mut self, output_reg: u16, as_float: bool) {
        let num_loops = self.num_loops;
        for local in 0..num_loops * 4 {
            let index = self.start_instance + local as i32;
            let value = if as_float {
                (index as f32).to_bits()
            } else {
                index as u32
            };
            self.write_register(output_reg, local, value);
        }
    }

    /// Update persistent IDs after a masked output pass.
    fn exec_update_id(&mut self, id_reg: u16, _tag_reg: u16, data_set_index: u8) {
        let data_set_index = data_set_index as usize;
        if data_set_index >= self.state.max_output_data_set as usize {
            return;
        }
        let num_instances = self.num_instances;
        let ids_values: Vec<u32> = (0..num_instances)
            .map(|local| self.read_register(id_reg, local))
            .collect();
        let starting = self
            .starting_output_idx
            .get(data_set_index)
            .copied()
            .unwrap_or(0);
        let masks = self
            .output_masks
            .get(data_set_index)
            .cloned()
            .unwrap_or_default();
        let kept_count = self
            .chunk_local_output_count
            .get(data_set_index)
            .copied()
            .unwrap_or(0);
        let Some(ids) = self
            .data_sets
            .get_mut(data_set_index)
            .and_then(|data_set| data_set.id_tables.as_mut())
        else {
            return;
        };
        let num_freed = num_instances.saturating_sub(kept_count);
        let num_free_before = ids.num_free_ids.max(0) as usize;
        ids.num_free_ids = ids.num_free_ids.saturating_add(num_freed as i32);
        let mut kept_so_far = 0usize;
        let mut freed_so_far = 0usize;
        let mut max_id = -1i32;
        for (local, value) in ids_values.iter().enumerate() {
            let mask = masks.get(local / 4).copied().unwrap_or(0);
            let kept = mask & (1 << (local % 4)) != 0;
            let id = *value as i32;
            if kept {
                if id >= 0 && (id as usize) < ids.id_table.len() {
                    ids.id_table[id as usize] = starting + kept_so_far as i32;
                }
                if id > max_id {
                    max_id = id;
                }
                kept_so_far += 1;
            } else if let Some(slot) = ids.free_id_table.get_mut(num_free_before + freed_so_far) {
                *slot = id;
                freed_so_far += 1;
            }
        }
        if max_id != -1 {
            ids.max_used_id = ids.max_used_id.max(max_id);
        }
    }

    /// Pop free IDs for the spawned instances of this chunk.
    fn exec_acquire_id(&mut self, id_reg: u16, tag_reg: u16, data_set_index: u8) {
        let data_set_index = data_set_index as usize;
        if data_set_index >= self.state.max_output_data_set as usize {
            return;
        }
        let num_instances = self.num_instances;
        let mut popped = Vec::with_capacity(num_instances);
        {
            let Some(ids) = self
                .data_sets
                .get_mut(data_set_index)
                .and_then(|data_set| data_set.id_tables.as_mut())
            else {
                return;
            };
            if ids.num_free_ids < num_instances as i32 {
                return;
            }
            let old_free = ids.num_free_ids.max(0) as usize;
            for index in 0..num_instances {
                let slot = old_free.saturating_sub(index + 1);
                popped.push(ids.free_id_table.get(slot).copied().unwrap_or(0));
            }
            ids.num_free_ids -= num_instances as i32;
            let start_spawned = ids.num_spawned_ids.saturating_add(num_instances as i32);
            let capacity = ids.free_id_table.len();
            let start_slot = capacity.saturating_sub(start_spawned.max(0) as usize);
            for (index, value) in popped.iter().enumerate() {
                if let Some(slot) = ids.free_id_table.get_mut(start_slot + index) {
                    *slot = *value;
                }
            }
            ids.num_spawned_ids = start_spawned;
        }
        let tag = self
            .data_sets
            .get(data_set_index)
            .and_then(|data_set| data_set.id_tables.as_ref())
            .map(|ids| ids.id_acquire_tag)
            .unwrap_or(0);
        for (local, value) in popped.iter().enumerate() {
            self.write_register(id_reg, local, *value as u32);
            self.write_register(tag_reg, local, tag as u32);
        }
    }

    /// Convert one output value for the requested outputdata opcode.
    fn convert_output_value(op: EVectorVMOp, value: u32) -> u32 {
        match op {
            EVectorVMOp::outputdata_half => u32::from(f32_to_f16_bits(f32::from_bits(value))),
            EVectorVMOp::outputdata_float_from_half => f16_to_f32_bits((value & 0xFFFF) as u16),
            EVectorVMOp::outputdata_half_from_half => value & 0xFFFF,
            _ => value,
        }
    }

    /// Compact and write one outputdata instruction's destination registers.
    fn exec_output_data(
        &mut self,
        op: EVectorVMOp,
        mask_data_set: usize,
        sources: &[u16],
        destinations: &[u16],
    ) {
        if mask_data_set >= self.state.max_output_data_set as usize || self.num_instances == 0 {
            return;
        }
        let kept_total = self
            .chunk_local_output_count
            .get(mask_data_set)
            .copied()
            .unwrap_or(0);
        if kept_total == 0 {
            return;
        }
        let masks = self
            .output_masks
            .get(mask_data_set)
            .cloned()
            .unwrap_or_default();
        let num_instances = self.num_instances;
        for (source, destination) in sources.iter().zip(destinations.iter()) {
            let Some((destination_set, destination_component)) =
                self.output_component(*destination)
            else {
                continue;
            };
            let source_component = self.output_component(*source);
            let same_memory = source_component == Some((destination_set, destination_component));
            let uniform = self.is_uniform_register(*source);
            let uniform_value = if uniform {
                Self::convert_output_value(op, self.read_register(*source, 0))
            } else {
                0
            };
            let mut values = if uniform {
                Vec::new()
            } else {
                (0..num_instances)
                    .map(|local| Self::convert_output_value(op, self.read_register(*source, local)))
                    .collect()
            };
            let origin = self
                .output_origin
                .get(destination_set)
                .copied()
                .unwrap_or(0)
                .max(0) as usize;
            let Some(destination_buffer) = self
                .data_sets
                .get_mut(destination_set)
                .and_then(|data_set| data_set.output_registers.get_mut(destination_component))
            else {
                continue;
            };
            if kept_total == num_instances {
                if uniform {
                    for index in 0..num_instances {
                        if let Some(slot) = destination_buffer.get_mut(origin + index) {
                            *slot = uniform_value;
                        }
                    }
                } else if !same_memory {
                    for (index, value) in values.iter_mut().enumerate() {
                        if let Some(slot) = destination_buffer.get_mut(origin + index) {
                            *slot = *value;
                        }
                    }
                }
            } else {
                let mut output_index = 0usize;
                for local in 0..num_instances {
                    let mask = masks.get(local / 4).copied().unwrap_or(0);
                    if mask & (1 << (local % 4)) == 0 {
                        continue;
                    }
                    let value = if uniform {
                        uniform_value
                    } else {
                        values.get(local).copied().unwrap_or(0)
                    };
                    if let Some(slot) = destination_buffer.get_mut(origin + output_index) {
                        *slot = value;
                    }
                    output_index += 1;
                }
            }
        }
    }
}

impl FChunk<'_> {
    /// Invoke one external function with copied operand cells that preserve aliasing.
    fn exec_external(&mut self, function_index: usize, operands: &[u16], num_inputs: usize) {
        let Some(entry) = self.state.ext_function_table.get(function_index) else {
            return;
        };
        let Some(function) = entry.function.clone() else {
            return;
        };
        let mut cell_map: FCellMap = BTreeMap::new();
        let mut register_data = Vec::with_capacity(operands.len());
        let mut reg_inc = Vec::with_capacity(operands.len());
        for operand in operands {
            if *operand == 0xFFFF {
                register_data.push(Rc::new(RefCell::new(vec![0])));
                reg_inc.push(false);
                continue;
            }
            if let Some((cell, advance)) = cell_map.get(operand) {
                register_data.push(cell.clone());
                reg_inc.push(*advance);
                continue;
            }
            let uniform = self.is_uniform_register(*operand);
            let len = if uniform { 1 } else { self.num_loops * 4 };
            let mut values = Vec::with_capacity(len);
            for local in 0..len {
                values.push(self.read_register(*operand, local));
            }
            let cell = Rc::new(RefCell::new(values));
            cell_map.insert(*operand, (cell.clone(), !uniform));
            register_data.push(cell);
            reg_inc.push(!uniform);
        }
        let mut context = FVectorVMExternalFunctionContext::new(
            register_data.clone(),
            reg_inc,
            self.start_instance,
            self.num_instances,
            self.user_ptr_table.to_vec(),
            self.rand_state.stream,
            self.rand_counters.clone(),
        );
        function(&mut context);
        self.rand_state.stream = context.rand_stream;
        drop(context);
        for operand in operands.iter().skip(num_inputs) {
            if *operand == 0xFFFF {
                continue;
            }
            let Some((cell, _advance)) = cell_map.get(operand) else {
                continue;
            };
            for local in 0..self.num_loops * 4 {
                let value = {
                    let data = cell.borrow();
                    data.get(local).copied().unwrap_or(0)
                };
                self.write_register(*operand, local, value);
            }
        }
    }

    /// Execute one Op-category instruction over every loop and lane.
    fn exec_alu(&mut self, op: EVectorVMOp, inputs: &[u16], outputs: &[u16]) {
        let num_inputs = inputs.len().min(5);
        let num_outputs = outputs.len().min(2);
        match op {
            EVectorVMOp::random => {
                self.exec_random_op(inputs, outputs, false, false);
                return;
            }
            EVectorVMOp::randomi => {
                self.exec_random_op(inputs, outputs, true, false);
                return;
            }
            EVectorVMOp::random_add => {
                self.exec_random_add_op(inputs, outputs[0]);
                return;
            }
            EVectorVMOp::random_2x => {
                self.exec_random_op(inputs, outputs, false, true);
                return;
            }
            EVectorVMOp::sin_cos => {
                self.exec_sin_cos_op(inputs[0], outputs[0], outputs[1]);
                return;
            }
            _ => {}
        }
        let num_loops = self.num_loops;
        for loop_index in 0..num_loops {
            for lane in 0..4 {
                let local = loop_index * 4 + lane;
                let mut input_values = [0u32; 5];
                for index in 0..num_inputs {
                    input_values[index] = self.read_register(inputs[index], local);
                }
                let mut output_values = [0u32; 2];
                let global_lane = self.start_instance + local as i32;
                eval_op_lane(
                    op,
                    &input_values[..num_inputs],
                    &mut output_values[..num_outputs],
                    global_lane,
                );
                for index in 0..num_outputs {
                    self.write_register(outputs[index], local, output_values[index]);
                }
            }
        }
    }

    /// Execute random, randomi or random_2x for one instruction.
    fn exec_random_op(
        &mut self,
        inputs: &[u16],
        outputs: &[u16],
        integer_output: bool,
        two_outputs: bool,
    ) {
        let num_loops = self.num_loops;
        for loop_index in 0..num_loops {
            let mut input_values = [0u32; 4];
            let mut second_output = [0u32; 4];
            for (lane, value) in input_values.iter_mut().enumerate() {
                *value = self.read_register(inputs[0], loop_index * 4 + lane);
            }
            let first = self.rand_state.next_random(input_values);
            if two_outputs {
                second_output = self.rand_state.next_random(input_values);
            }
            for lane in 0..4 {
                let local = loop_index * 4 + lane;
                let value = if integer_output {
                    f2i_bits(f32::from_bits(first[lane]))
                } else {
                    first[lane]
                };
                self.write_register(outputs[0], local, value);
                if two_outputs {
                    let second = if integer_output {
                        f2i_bits(f32::from_bits(second_output[lane]))
                    } else {
                        second_output[lane]
                    };
                    if let Some(other) = outputs.get(1) {
                        self.write_register(*other, local, second);
                    }
                }
            }
        }
    }

    /// Execute random_add over its scale and additive inputs.
    fn exec_random_add_op(&mut self, inputs: &[u16], output: u16) {
        let num_loops = self.num_loops;
        for loop_index in 0..num_loops {
            let mut scale = [0u32; 4];
            let mut addend = [0u32; 4];
            for lane in 0..4 {
                let local = loop_index * 4 + lane;
                scale[lane] = self.read_register(inputs[0], local);
                addend[lane] = self.read_register(inputs[1], local);
            }
            let random = self.rand_state.next_random(scale);
            for lane in 0..4 {
                let local = loop_index * 4 + lane;
                let value = f32::from_bits(random[lane]) + f32::from_bits(addend[lane]);
                self.write_register(output, local, value.to_bits());
            }
        }
    }

    /// Execute sin_cos using the same sin/cos functions as the standalone ops.
    fn exec_sin_cos_op(&mut self, input: u16, sin_output: u16, cos_output: u16) {
        let num_loops = self.num_loops;
        for local in 0..num_loops * 4 {
            let value = f32::from_bits(self.read_register(input, local));
            self.write_register(sin_output, local, value.sin().to_bits());
            self.write_register(cos_output, local, value.cos().to_bits());
        }
    }
}

/// Evaluate one ALU opcode for a single lane.
fn eval_op_lane(op: EVectorVMOp, inputs: &[u32], outputs: &mut [u32], global_lane: i32) {
    let a = inputs.first().copied().unwrap_or(0);
    let b = inputs.get(1).copied().unwrap_or(0);
    let c = inputs.get(2).copied().unwrap_or(0);
    let d = inputs.get(3).copied().unwrap_or(0);
    let e = inputs.get(4).copied().unwrap_or(0);
    let fa = f32::from_bits(a);
    let fb = f32::from_bits(b);
    let fc = f32::from_bits(c);
    let fd = f32::from_bits(d);
    let fe = f32::from_bits(e);
    let ia = a as i32;
    let ib = b as i32;
    let ic = c as i32;
    let out = &mut outputs[0];
    match op {
        EVectorVMOp::add => *out = (fa + fb).to_bits(),
        EVectorVMOp::sub => *out = (fa - fb).to_bits(),
        EVectorVMOp::mul => *out = (fa * fb).to_bits(),
        EVectorVMOp::div => *out = div_guard(fa, fb).to_bits(),
        EVectorVMOp::mad => *out = (fa * fb + fc).to_bits(),
        EVectorVMOp::lerp => *out = (fa + fc * (fb - fa)).to_bits(),
        EVectorVMOp::rcp => *out = rcp_guard(fa).to_bits(),
        EVectorVMOp::rsq => *out = rsq_guard(fa).to_bits(),
        EVectorVMOp::sqrt => *out = sqrt_guard(fa).to_bits(),
        EVectorVMOp::neg => *out = (0.0f32 - fa).to_bits(),
        EVectorVMOp::abs => *out = a & 0x7FFF_FFFF,
        EVectorVMOp::exp => *out = fa.exp().to_bits(),
        EVectorVMOp::exp2 => *out = fa.exp2().to_bits(),
        EVectorVMOp::log => {
            *out = if fa > 0.0 { fa.ln() } else { 0.0 }.to_bits();
        }
        EVectorVMOp::log2 => *out = fa.log2().to_bits(),
        EVectorVMOp::sin => *out = fa.sin().to_bits(),
        EVectorVMOp::cos => *out = fa.cos().to_bits(),
        EVectorVMOp::tan => *out = fa.tan().to_bits(),
        EVectorVMOp::asin => *out = fa.clamp(-1.0, 1.0).asin().to_bits(),
        EVectorVMOp::acos => *out = acos_impl(fa).to_bits(),
        EVectorVMOp::atan => *out = fa.atan().to_bits(),
        EVectorVMOp::atan2 => *out = fa.atan2(fb).to_bits(),
        EVectorVMOp::ceil => *out = fa.ceil().to_bits(),
        EVectorVMOp::floor => *out = fa.floor().to_bits(),
        EVectorVMOp::fmod => *out = (fa % fb).to_bits(),
        EVectorVMOp::frac => *out = (fa - fa.floor()).to_bits(),
        EVectorVMOp::trunc => *out = fa.trunc().to_bits(),
        EVectorVMOp::clamp => *out = fa.max(fb).min(fc).to_bits(),
        EVectorVMOp::min => *out = fa.min(fb).to_bits(),
        EVectorVMOp::max => *out = fa.max(fb).to_bits(),
        EVectorVMOp::pow => *out = pow_guard(fa, fb).to_bits(),
        EVectorVMOp::round => *out = fa.round_ties_even().to_bits(),
        EVectorVMOp::sign => {
            let value: f32 = if fa == 0.0 {
                0.0
            } else if fa > 0.0 {
                1.0
            } else {
                -1.0
            };
            *out = value.to_bits();
        }
        EVectorVMOp::step => {
            let value: f32 = if fb - fa >= 0.0 { 1.0 } else { 0.0 };
            *out = value.to_bits();
        }
        EVectorVMOp::noise | EVectorVMOp::noise2D | EVectorVMOp::noise3D => {
            *out = 0.0f32.to_bits();
        }
        EVectorVMOp::cmplt => *out = bool_mask(fa < fb),
        EVectorVMOp::cmple => *out = bool_mask(fa <= fb),
        EVectorVMOp::cmpgt => *out = bool_mask(fa > fb),
        EVectorVMOp::cmpge => *out = bool_mask(fa >= fb),
        EVectorVMOp::cmpeq => *out = bool_mask(fa == fb),
        EVectorVMOp::cmpneq => *out = bool_mask(fa != fb),
        EVectorVMOp::select => *out = select_bits(a, b, c),
        EVectorVMOp::addi => *out = a.wrapping_add(b),
        EVectorVMOp::subi => *out = a.wrapping_sub(b),
        EVectorVMOp::muli => *out = a.wrapping_mul(b),
        EVectorVMOp::divi => {
            *out = if ib == 0 {
                0
            } else if ib == -1 && ia == i32::MIN {
                i32::MAX as u32
            } else {
                (ia / ib) as u32
            };
        }
        EVectorVMOp::clampi => *out = ia.max(ib).min(ic) as u32,
        EVectorVMOp::mini => *out = ia.min(ib) as u32,
        EVectorVMOp::maxi => *out = ia.max(ib) as u32,
        EVectorVMOp::absi => *out = if ia < 0 { 0u32.wrapping_sub(a) } else { a },
        EVectorVMOp::negi => *out = 0u32.wrapping_sub(a),
        EVectorVMOp::signi => {
            *out = if ia == 0 {
                0
            } else if ia > 0 {
                1
            } else {
                0xFFFF_FFFF
            };
        }
        EVectorVMOp::cmplti => *out = bool_mask(ia < ib),
        EVectorVMOp::cmplei => *out = bool_mask(ia <= ib),
        EVectorVMOp::cmpgti => *out = bool_mask(ia > ib),
        EVectorVMOp::cmpgei => *out = bool_mask(ia >= ib),
        EVectorVMOp::cmpeqi => *out = bool_mask(ia == ib),
        EVectorVMOp::cmpneqi => *out = bool_mask(ia != ib),
        EVectorVMOp::bit_and | EVectorVMOp::logic_and => *out = a & b,
        EVectorVMOp::bit_or | EVectorVMOp::logic_or => *out = a | b,
        EVectorVMOp::bit_xor | EVectorVMOp::logic_xor => *out = a ^ b,
        EVectorVMOp::bit_not | EVectorVMOp::logic_not => *out = !a,
        EVectorVMOp::bit_lshift => *out = a << (b & 31),
        EVectorVMOp::bit_rshift => *out = ((a as i32) >> (b & 31)) as u32,
        EVectorVMOp::f2i => *out = f2i_bits(fa),
        EVectorVMOp::i2f => *out = (ia as f32).to_bits(),
        EVectorVMOp::f2b => *out = bool_mask(fa != 0.0),
        EVectorVMOp::b2f => *out = select_bits(a, 1.0f32.to_bits(), 0),
        EVectorVMOp::i2b => *out = bool_mask(ia != 0),
        EVectorVMOp::b2i => *out = a & 1,
        EVectorVMOp::half_to_float => {
            *out = f16_to_f32_bits((a & 0xFFFF) as u16);
        }
        EVectorVMOp::fasi | EVectorVMOp::iasf => *out = a,
        EVectorVMOp::exec_index_addi => *out = a.wrapping_add(global_lane as u32),
        EVectorVMOp::cmplt_select => {
            *out = select_bits(bool_mask(fa < fb), c, d);
        }
        EVectorVMOp::cmple_select => {
            *out = select_bits(bool_mask(fa <= fb), c, d);
        }
        EVectorVMOp::cmpeq_select => {
            *out = select_bits(bool_mask(fa == fb), c, d);
        }
        EVectorVMOp::cmplti_select => {
            *out = select_bits(bool_mask(ia < ib), c, d);
        }
        EVectorVMOp::cmplei_select => {
            *out = select_bits(bool_mask(ia <= ib), c, d);
        }
        EVectorVMOp::cmpeqi_select => {
            *out = select_bits(bool_mask(ia == ib), c, d);
        }
        EVectorVMOp::cmplt_logic_and => *out = bool_mask(fa < fb) & c,
        EVectorVMOp::cmple_logic_and => *out = bool_mask(fa <= fb) & c,
        EVectorVMOp::cmpgt_logic_and => *out = bool_mask(fa > fb) & c,
        EVectorVMOp::cmpge_logic_and => *out = bool_mask(fa >= fb) & c,
        EVectorVMOp::cmpeq_logic_and => *out = bool_mask(fa == fb) & c,
        EVectorVMOp::cmpne_logic_and => *out = bool_mask(fa != fb) & c,
        EVectorVMOp::cmplti_logic_and => *out = bool_mask(ia < ib) & c,
        EVectorVMOp::cmplei_logic_and => *out = bool_mask(ia <= ib) & c,
        EVectorVMOp::cmpgti_logic_and => *out = bool_mask(ia > ib) & c,
        EVectorVMOp::cmpgei_logic_and => *out = bool_mask(ia >= ib) & c,
        EVectorVMOp::cmpeqi_logic_and => *out = bool_mask(ia == ib) & c,
        EVectorVMOp::cmpnei_logic_and => *out = bool_mask(ia != ib) & c,
        EVectorVMOp::cmplt_logic_or => *out = bool_mask(fa < fb) | c,
        EVectorVMOp::cmple_logic_or => *out = bool_mask(fa <= fb) | c,
        EVectorVMOp::cmpgt_logic_or => *out = bool_mask(fa > fb) | c,
        EVectorVMOp::cmpge_logic_or => *out = bool_mask(fa >= fb) | c,
        EVectorVMOp::cmpeq_logic_or => *out = bool_mask(fa == fb) | c,
        EVectorVMOp::cmpne_logic_or => *out = bool_mask(fa != fb) | c,
        EVectorVMOp::cmplti_logic_or => *out = bool_mask(ia < ib) | c,
        EVectorVMOp::cmplei_logic_or => *out = bool_mask(ia <= ib) | c,
        EVectorVMOp::cmpgti_logic_or => *out = bool_mask(ia > ib) | c,
        EVectorVMOp::cmpgei_logic_or => *out = bool_mask(ia >= ib) | c,
        EVectorVMOp::cmpeqi_logic_or => *out = bool_mask(ia == ib) | c,
        EVectorVMOp::cmpnei_logic_or => *out = bool_mask(ia != ib) | c,
        EVectorVMOp::mad_add => *out = (fa * fb + fc + fd).to_bits(),
        EVectorVMOp::mad_sub0 => *out = (fa * fb + fc - fd).to_bits(),
        EVectorVMOp::mad_sub1 => *out = (fd - (fa * fb + fc)).to_bits(),
        EVectorVMOp::mad_mul => *out = ((fa * fb + fc) * fd).to_bits(),
        EVectorVMOp::mad_sqrt => *out = sqrt_guard(fa * fb + fc).to_bits(),
        EVectorVMOp::mad_mad0 => *out = (fd * fe + (fa * fb + fc)).to_bits(),
        EVectorVMOp::mad_mad1 => *out = ((fa * fb + fc) * fd + fe).to_bits(),
        EVectorVMOp::mul_mad0 => *out = ((fa * fb) * fc + fd).to_bits(),
        EVectorVMOp::mul_mad1 => *out = (fc * fd + fa * fb).to_bits(),
        EVectorVMOp::mul_add => *out = (fa * fb + fc).to_bits(),
        EVectorVMOp::mul_sub0 => *out = (fa * fb - fc).to_bits(),
        EVectorVMOp::mul_sub1 => *out = (fc - fa * fb).to_bits(),
        EVectorVMOp::mul_mul => *out = ((fa * fb) * fc).to_bits(),
        EVectorVMOp::mul_max => *out = (fa * fb).max(fc).to_bits(),
        EVectorVMOp::mul_2x => {
            let value = (fa * fb).to_bits();
            outputs[0] = value;
            if let Some(second) = outputs.get_mut(1) {
                *second = value;
            }
        }
        EVectorVMOp::add_mad1 => *out = (fc * fd + (fa + fb)).to_bits(),
        EVectorVMOp::add_add => *out = (fa + fb + fc).to_bits(),
        EVectorVMOp::sub_cmplt1 => *out = bool_mask(fc < (fa - fb)),
        EVectorVMOp::sub_neg => *out = (0.0f32 - (fa - fb)).to_bits(),
        EVectorVMOp::sub_mul => *out = ((fa - fb) * fc).to_bits(),
        EVectorVMOp::div_mad0 => *out = (div_guard(fa, fb) * fc + fd).to_bits(),
        EVectorVMOp::div_f2i => {
            *out = f2i_bits(div_guard(f32::from_bits(a), f32::from_bits(b)));
        }
        EVectorVMOp::div_mul => *out = (div_guard(fa, fb) * fc).to_bits(),
        EVectorVMOp::muli_addi => *out = a.wrapping_mul(b).wrapping_add(c),
        EVectorVMOp::addi_bit_rshift => {
            *out = ((a.wrapping_add(b) as i32) >> (c & 31)) as u32;
        }
        EVectorVMOp::addi_muli => *out = a.wrapping_add(b).wrapping_mul(c),
        EVectorVMOp::b2i_2x => {
            let value = a & 1;
            outputs[0] = value;
            if let Some(second) = outputs.get_mut(1) {
                *second = value;
            }
        }
        EVectorVMOp::i2f_div0 => {
            let ai = f2i_bits(fa) as i32;
            *out = div_guard(ai as f32, fb).to_bits();
        }
        EVectorVMOp::i2f_div1 => {
            let ai = f2i_bits(fa) as i32;
            *out = div_guard(fb, ai as f32).to_bits();
        }
        EVectorVMOp::i2f_mul => {
            let ai = f2i_bits(fa) as i32;
            *out = ((ai as f32) * fb).to_bits();
        }
        EVectorVMOp::i2f_mad0 => {
            let ai = f2i_bits(fa) as i32;
            *out = ((ai as f32) * fb + fc).to_bits();
        }
        EVectorVMOp::i2f_mad1 => {
            let ci = f2i_bits(fc) as i32;
            *out = (fa * fb + ci as f32).to_bits();
        }
        EVectorVMOp::f2i_select1 => {
            *out = select_bits(a, f2i_bits(f32::from_bits(b)), c);
        }
        EVectorVMOp::f2i_maxi => {
            let converted = f2i_bits(f32::from_bits(a)) as i32;
            *out = converted.max(ib) as u32;
        }
        EVectorVMOp::f2i_addi => {
            *out = f2i_bits(f32::from_bits(a)).wrapping_add(b);
        }
        EVectorVMOp::fmod_add => *out = ((fa % fb) + fc).to_bits(),
        EVectorVMOp::bit_and_i2f => {
            let ai = f2i_bits(fa) as i32;
            let bi = f2i_bits(fb) as i32;
            *out = ((ai & bi) as f32).to_bits();
        }
        EVectorVMOp::bit_rshift_bit_and => {
            *out = (((a as i32) >> (b & 31)) as u32) & c;
        }
        EVectorVMOp::neg_cmplt => *out = bool_mask((0.0f32 - fa) < fb),
        EVectorVMOp::bit_or_muli => *out = (a | b).wrapping_mul(c),
        EVectorVMOp::bit_lshift_bit_or => *out = (a << (b & 31)) | c,
        EVectorVMOp::max_f2i => {
            let maximum = f32::from_bits(a).max(f32::from_bits(b));
            *out = f2i_bits(maximum);
        }
        EVectorVMOp::select_mul => {
            *out = (f32::from_bits(select_bits(a, b, c)) * fd).to_bits();
        }
        EVectorVMOp::select_add => {
            *out = (f32::from_bits(select_bits(a, b, c)) + fd).to_bits();
        }
        _ => {}
    }
}

/// Compute the batch and chunk sizing for an instance count.
fn compute_exec_cache(state: &FVectorVMState, num_instances: i32) -> FVectorVMExecCache {
    let page_size = (VVM_PAGE_SIZE_IN_KB as usize) << 10;
    let total_loops_required = (((num_instances.max(0) as u32) + 3) >> 2).max(1) as usize;
    let num_bytes_per_loop =
        16 * state.num_temp_registers as usize + state.max_output_data_set as usize;
    let available = page_size.saturating_sub(state.batch_overhead_size as usize);
    let total_loop_bytes = align_loops(total_loops_required) * num_bytes_per_loop;
    let (num_chunks_per_batch, max_loops_per_chunk) = if available < total_loop_bytes {
        let chunks = (total_loop_bytes + available.saturating_sub(1)) / available.max(1);
        let loops = (total_loops_required + chunks.saturating_sub(1)) / chunks.max(1);
        (chunks, loops)
    } else {
        (1, total_loops_required)
    };
    let per_batch_register_data_bytes = max_loops_per_chunk * num_bytes_per_loop;
    FVectorVMExecCache {
        num_bytes_required_per_batch: (state.batch_overhead_size as usize
            + per_batch_register_data_bytes) as u32,
        per_batch_register_data_bytes_required: per_batch_register_data_bytes as u32,
        max_chunks_per_batch: num_chunks_per_batch as u32,
        max_instances_per_chunk: (max_loops_per_chunk << 2) as u32,
    }
}

/// Execute the bytecode loop for one chunk.
impl FChunk<'_> {
    /// Run all bytecode instructions until done.
    fn run(&mut self) {
        let bytecode = self.state.bytecode.clone();
        let mut pc = 0usize;
        loop {
            if pc >= bytecode.len() {
                return;
            }
            let op_pos = pc;
            let op_byte = bytecode[pc];
            pc += 1;
            let Some(op) = op_from_u8(op_byte) else {
                return;
            };
            match op_category(op) {
                EVectorVMOpCategory::Other => return,
                EVectorVMOpCategory::Op => {
                    if matches!(op, EVectorVMOp::exec_index | EVectorVMOp::exec_indexf) {
                        if pc + 2 > bytecode.len() {
                            return;
                        }
                        let output_reg = u16::from_le_bytes([bytecode[pc], bytecode[pc + 1]]);
                        pc += 2;
                        self.exec_index(output_reg, op == EVectorVMOp::exec_indexf);
                        continue;
                    }
                    let num_inputs = op_num_inputs(op).max(0) as usize;
                    let num_outputs = op_num_outputs(op).max(0) as usize;
                    let total = num_inputs + num_outputs;
                    if pc + 2 * total > bytecode.len() {
                        return;
                    }
                    let mut inputs = Vec::with_capacity(num_inputs);
                    for index in 0..num_inputs {
                        let start = pc + index * 2;
                        inputs.push(u16::from_le_bytes([bytecode[start], bytecode[start + 1]]));
                    }
                    let mut outputs = Vec::with_capacity(num_outputs);
                    for index in 0..num_outputs {
                        let start = pc + (num_inputs + index) * 2;
                        outputs.push(u16::from_le_bytes([bytecode[start], bytecode[start + 1]]));
                    }
                    pc += 2 * total;
                    self.exec_alu(op, &inputs, &outputs);
                }
                EVectorVMOpCategory::Output => {
                    if pc + 2 > bytecode.len() {
                        return;
                    }
                    let num_outputs = bytecode[pc] as usize;
                    let data_set = bytecode[pc + 1] as usize;
                    pc += 2;
                    if pc + 4 * num_outputs > bytecode.len() {
                        return;
                    }
                    let mut sources = Vec::with_capacity(num_outputs);
                    for index in 0..num_outputs {
                        let start = pc + index * 2;
                        sources.push(u16::from_le_bytes([bytecode[start], bytecode[start + 1]]));
                    }
                    let mut destinations = Vec::with_capacity(num_outputs);
                    for index in 0..num_outputs {
                        let start = pc + 2 * num_outputs + index * 2;
                        destinations
                            .push(u16::from_le_bytes([bytecode[start], bytecode[start + 1]]));
                    }
                    pc += 4 * num_outputs;
                    self.exec_output_data(op, data_set, &sources, &destinations);
                }
                EVectorVMOpCategory::IndexGen => {
                    if pc + 3 > bytecode.len() {
                        return;
                    }
                    let keep_reg = u16::from_le_bytes([bytecode[pc], bytecode[pc + 1]]);
                    let data_set = bytecode[pc + 2];
                    pc += 3;
                    self.acquire_index(keep_reg, data_set);
                }
                EVectorVMOpCategory::ExtFnCall => {
                    if pc + 2 > bytecode.len() {
                        return;
                    }
                    let function_index =
                        u16::from_le_bytes([bytecode[pc], bytecode[pc + 1]]) as usize;
                    pc += 2;
                    let Some(entry) = self.state.ext_function_table.get(function_index) else {
                        return;
                    };
                    let num_inputs = entry.num_inputs.max(0) as usize;
                    let num_outputs = entry.num_outputs.max(0) as usize;
                    let total = num_inputs + num_outputs;
                    if pc + 2 * total > bytecode.len() {
                        return;
                    }
                    let mut operands = Vec::with_capacity(total);
                    for index in 0..total {
                        let start = pc + index * 2;
                        operands.push(u16::from_le_bytes([bytecode[start], bytecode[start + 1]]));
                    }
                    pc += 2 * total;
                    self.exec_external(function_index, &operands, num_inputs);
                }
                EVectorVMOpCategory::RWBuffer => {
                    if pc + 5 > bytecode.len() {
                        return;
                    }
                    let reg0 = u16::from_le_bytes([bytecode[pc], bytecode[pc + 1]]);
                    let reg1 = u16::from_le_bytes([bytecode[pc + 2], bytecode[pc + 3]]);
                    let data_set = bytecode[pc + 4];
                    pc += 5;
                    if op == EVectorVMOp::update_id {
                        self.exec_update_id(reg0, reg1, data_set);
                    } else {
                        self.exec_acquire_id(reg0, reg1, data_set);
                    }
                }
                _ => return,
            }
            let _ = op_pos;
        }
    }
}

/// Execute one VectorVM state over all supplied data sets and instances.
pub fn exec_vector_vm_state(exec_ctx: &mut FVectorVMExecContext<'_>) {
    let FVectorVMExecContext {
        internal,
        vvm_state,
        data_sets,
        ext_function_table,
        user_ptr_table,
        num_instances,
        constant_tables,
    } = exec_ctx;
    let state: &mut FVectorVMState = vvm_state;
    let data_sets: &mut [FDataSetMeta] = data_sets;
    let ext_functions: &[FVMExternalFunction] = ext_function_table;
    let user_ptr_table: &[FVMUserPtr] = user_ptr_table;
    let constant_tables: &[FVectorVMConstantTable] = constant_tables;
    let num_instances = *num_instances;
    if ext_functions.len() != state.num_ext_functions as usize {
        return;
    }
    for (index, function) in ext_functions.iter().enumerate() {
        if let Some(entry) = state.ext_function_table.get_mut(index) {
            entry.function = Some(function.clone());
        }
    }
    state.num_output_per_data_set.fill(0);
    if state.flags & VVM_FLAG_DATA_MAP_CACHE_SETUP == 0 {
        if state.flags & VVM_FLAG_DATA_MAP_CACHE_FAILED != 0
            || !build_map_table_caches(state, data_sets, constant_tables)
        {
            state.flags |= VVM_FLAG_DATA_MAP_CACHE_FAILED;
            return;
        }
        state.flags |= VVM_FLAG_DATA_MAP_CACHE_SETUP;
    }
    for index in 0..state.num_const_buffers as usize {
        let table_index = state.const_map_cache_idx.get(index).copied().unwrap_or(0) as usize;
        let dword = state.const_map_cache_src.get(index).copied().unwrap_or(0) as usize;
        let value = constant_tables
            .get(table_index)
            .and_then(|table| table.data.get(dword))
            .copied()
            .unwrap_or(0);
        if let Some(buffer) = state.constant_buffers.get_mut(index) {
            *buffer = FVecReg::splat(value);
        }
    }
    let num_inputs = state.num_input_buffers as usize;
    let mut no_advance_slots = vec![None; num_inputs];
    let mut no_advance_values = Vec::new();
    for (input_index, slot) in no_advance_slots.iter_mut().enumerate() {
        let src = state
            .input_map_cache_src
            .get(input_index)
            .copied()
            .unwrap_or(0);
        if src & 0x8000 == 0 {
            continue;
        }
        *slot = Some(no_advance_values.len());
        let data_set_index = state
            .input_map_cache_idx
            .get(input_index)
            .copied()
            .unwrap_or(0) as usize;
        let component = (src & 0x3FFF) as usize;
        let half = src & 0x4000 != 0;
        let raw = data_sets
            .get(data_set_index)
            .and_then(|data_set| {
                let index = data_set.instance_offset;
                if index < 0 {
                    None
                } else {
                    data_set
                        .input_registers
                        .get(component)
                        .and_then(|values| values.get(index as usize))
                        .copied()
                }
            })
            .unwrap_or(0);
        let value = if half {
            f16_to_f32_bits((raw & 0xFFFF) as u16)
        } else {
            raw
        };
        no_advance_values.push(value);
    }
    for (slot, value) in no_advance_values.iter().enumerate() {
        let buffer_index = state.num_const_buffers as usize + slot;
        if let Some(buffer) = state.constant_buffers.get_mut(buffer_index) {
            *buffer = FVecReg::splat(*value);
        }
    }
    let cache = if num_instances == state.num_instances_exec_cached {
        state.exec_ctx_cache
    } else {
        let computed = compute_exec_cache(state, num_instances);
        state.exec_ctx_cache = computed;
        state.num_instances_exec_cached = num_instances;
        computed
    };
    *internal = FVectorVMExecInternal {
        num_bytes_required_per_batch: cache.num_bytes_required_per_batch,
        per_batch_register_data_bytes_required: cache.per_batch_register_data_bytes_required,
        max_chunks_per_batch: cache.max_chunks_per_batch,
        max_instances_per_chunk: cache.max_instances_per_chunk,
    };
    if state.bytecode.is_empty() {
        return;
    }
    let mut rand_state = FRandState {
        state: [[0u32; 4]; 5],
        counters: [0u32; 4],
        stream: FVectorVMRandomStream::default(),
    };
    if state.flags & VVM_FLAG_HAS_RAND_INSTRUCTION != 0 {
        rand_state.seed();
    }
    let rand_counters = Rc::new(RefCell::new(Vec::<i32>::new()));
    let max_instances_per_chunk = internal.max_instances_per_chunk as usize;
    if max_instances_per_chunk == 0 {
        return;
    }
    let total_instances = num_instances.max(0) as usize;
    let num_chunks = total_instances.div_ceil(max_instances_per_chunk);
    for chunk_index in 0..num_chunks {
        let start_instance = (chunk_index * max_instances_per_chunk) as i32;
        let chunk_instances =
            (total_instances - chunk_index * max_instances_per_chunk).min(max_instances_per_chunk);
        if chunk_instances == 0 {
            continue;
        }
        let num_loops = ((chunk_instances + 3) & !3) >> 2;
        let max_output_data_set = state.max_output_data_set as usize;
        let mut output_origin = vec![0i32; max_output_data_set];
        for (output_index, origin) in output_origin.iter_mut().enumerate() {
            let instance_offset = data_sets
                .get(output_index)
                .map(|data_set| data_set.instance_offset)
                .unwrap_or(0);
            *origin = instance_offset
                + state
                    .num_output_per_data_set
                    .get(output_index)
                    .copied()
                    .unwrap_or(0);
        }
        let temp_registers = vec![vec![0u32; num_loops * 4]; state.num_temp_registers as usize];
        let chunk_local_output_count = vec![0usize; max_output_data_set];
        let starting_output_idx = vec![0i32; max_output_data_set];
        let output_masks = vec![vec![0u8; num_loops]; max_output_data_set];
        {
            let mut chunk = FChunk {
                state: &mut *state,
                data_sets: &mut *data_sets,
                user_ptr_table,
                no_advance_slots: &no_advance_slots,
                start_instance,
                num_instances: chunk_instances,
                num_loops,
                temp_registers,
                output_origin,
                chunk_local_output_count,
                starting_output_idx,
                output_masks,
                rand_state: &mut rand_state,
                rand_counters: rand_counters.clone(),
            };
            chunk.run();
        }
    }
    let data_set_count = (state.max_output_data_set as usize).min(data_sets.len());
    for data_set_index in 0..data_set_count {
        data_sets[data_set_index].data_set_access_index =
            state.num_output_per_data_set[data_set_index] - 1;
    }
}
