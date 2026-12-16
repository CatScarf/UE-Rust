use crate::data_set_accessor::load_half;
use crate::dataset::FNiagaraDataBuffer;
use crate::gpu_sort_info::{ENiagaraSortMode, FNiagaraGPUSortInfo};
use crate::renderer_properties::{FNiagaraRendererLayout, FNiagaraRendererVariableInfo};
use bumpalo::Bump;

/// Default instance count above which `sort_and_cull_indices` switches to radix sort.
pub const NIAGARA_RADIX_SORT_THRESHOLD: i32 = 400;

/// Bit-flipped sortable key pair matching `FParticleOrderAsUint`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FParticleOrderAsUint {
    pub order_as_uint: u32,
    pub index: i32,
}

impl FParticleOrderAsUint {
    /// Encode a 32-bit float sort key into a monotonically comparable unsigned integer.
    pub fn set_as_uint(
        &mut self,
        index: i32,
        in_order: f32,
        b_strictly_positive: bool,
        b_ascending: bool,
    ) {
        const SORT_KEY_SIGN_BIT: u32 = 0x8000_0000;
        let raw_bits = in_order.to_bits();
        let transformed = if b_strictly_positive || in_order >= 0.0 {
            raw_bits | SORT_KEY_SIGN_BIT
        } else {
            !raw_bits
        };
        self.order_as_uint = if b_ascending {
            transformed
        } else {
            !transformed
        };
        self.index = index;
    }

    /// Encode a 16-bit half-float sort key into a monotonically comparable unsigned integer.
    pub fn set_half_as_uint(
        &mut self,
        index: i32,
        half_bits: u16,
        b_strictly_positive: bool,
        b_ascending: bool,
    ) {
        const SORT_KEY_SIGN_BIT: u32 = 0x8000;
        let is_negative = (half_bits & 0x8000) != 0;
        let raw_bits = u32::from(half_bits);
        let transformed = if b_strictly_positive || !is_negative {
            raw_bits | SORT_KEY_SIGN_BIT
        } else {
            !raw_bits
        };
        self.order_as_uint = if b_ascending {
            transformed & 0xFFFF
        } else {
            (!transformed) & 0xFFFF
        };
        self.index = index;
    }
}

/// CPU-packed vertex-factory data buffers produced by `FNiagaraRenderer::transfer_data_to_gpu`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FParticleRenderData {
    pub float_data: Vec<f32>,
    pub half_data: Vec<u16>,
    pub int_data: Vec<i32>,
    pub float_stride_elements: usize,
    pub half_stride_elements: usize,
    pub int_stride_elements: usize,
}

/// Stable 4-pass LSD radix sort over `FParticleOrderAsUint::order_as_uint`.
pub fn radix_sort_32(
    dst: &mut [FParticleOrderAsUint],
    src: &mut [FParticleOrderAsUint],
    scratch: &Bump,
) {
    let n = src.len().min(dst.len());
    if n == 0 {
        return;
    }
    let tmp = scratch.alloc_slice_fill_copy(n, FParticleOrderAsUint::default());
    let mut read_from_src = true;
    for pass in 0..4u32 {
        let shift = pass * 8;
        let (in_slice, out_slice): (&[FParticleOrderAsUint], &mut [FParticleOrderAsUint]) =
            if read_from_src {
                (&src[..n], &mut tmp[..n])
            } else {
                (&tmp[..n], &mut src[..n])
            };
        let mut counts = [0usize; 256];
        for item in in_slice {
            let bucket = ((item.order_as_uint >> shift) & 0xFF) as usize;
            counts[bucket] += 1;
        }
        let mut offsets = [0usize; 256];
        let mut running = 0usize;
        for (bucket, &count) in counts.iter().enumerate() {
            offsets[bucket] = running;
            running += count;
        }
        for &item in in_slice {
            let bucket = ((item.order_as_uint >> shift) & 0xFF) as usize;
            out_slice[offsets[bucket]] = item;
            offsets[bucket] += 1;
        }
        read_from_src = !read_from_src;
    }
    dst[..n].copy_from_slice(&src[..n]);
}

/// Core particle sorting, culling, and CPU attribute upload helpers matching `FNiagaraRenderer`.
pub struct FNiagaraRenderer;

impl FNiagaraRenderer {
    /// Pack required float, half, and int32 attributes from a CPU simulation buffer.
    pub fn transfer_data_to_gpu(
        renderer_layout: &FNiagaraRendererLayout,
        int_components: &[u32],
        src_data: &FNiagaraDataBuffer,
    ) -> FParticleRenderData {
        let num_instances = src_data.get_num_instances() as usize;
        let total_floats = renderer_layout.get_total_float_components_rt() as usize;
        let total_halves = renderer_layout.get_total_half_components_rt() as usize;
        let total_ints = int_components.len();

        let mut out = FParticleRenderData {
            float_data: vec![0.0; total_floats * num_instances],
            half_data: vec![0; total_halves * num_instances],
            int_data: vec![0; total_ints * num_instances],
            float_stride_elements: if total_floats > 0 { num_instances } else { 0 },
            half_stride_elements: if total_halves > 0 { num_instances } else { 0 },
            int_stride_elements: if total_ints > 0 { num_instances } else { 0 },
        };

        for info in renderer_layout.get_vf_variables_rt() {
            let gpu_offset = info.get_raw_gpu_offset();
            if gpu_offset < 0 || !info.should_upload() {
                continue;
            }
            copy_var_components(info, gpu_offset as usize, num_instances, src_data, &mut out);
        }

        for (slot, &int_comp) in int_components.iter().enumerate() {
            let Some(src_slice) = src_data.get_int32_component(int_comp as usize) else {
                continue;
            };
            let dst_base = out.int_stride_elements * slot;
            for idx in 0..num_instances.min(src_slice.len()) {
                out.int_data[dst_base + idx] = src_slice[idx] as i32;
            }
        }
        out
    }

    /// Sort particles without visibility culling using a pre-resolved variable info slot.
    pub fn sort_indices(
        sort_info: &FNiagaraGPUSortInfo,
        sort_variable: &FNiagaraRendererVariableInfo,
        buffer: &FNiagaraDataBuffer,
        radix_sort_threshold: i32,
    ) -> Vec<i32> {
        let mut adjusted = sort_info.clone();
        adjusted.b_enable_culling = false;
        adjusted.sort_attribute_offset = sort_variable.get_encoded_dataset_offset();
        Self::sort_and_cull_indices(&adjusted, buffer, radix_sort_threshold)
    }

    /// Filter visible particles and sort their instance indices per `FNiagaraGPUSortInfo`.
    pub fn sort_and_cull_indices(
        sort_info: &FNiagaraGPUSortInfo,
        buffer: &FNiagaraDataBuffer,
        radix_sort_threshold: i32,
    ) -> Vec<i32> {
        let num_instances = buffer.get_num_instances() as usize;
        if num_instances == 0 {
            return Vec::new();
        }
        let cull = SortCullState::new(sort_info, buffer);
        if sort_info.sort_mode != ENiagaraSortMode::None && sort_info.sort_attribute_offset != -1 {
            let scratch = Bump::new();
            let order =
                scratch.alloc_slice_fill_copy(num_instances, FParticleOrderAsUint::default());
            let out_count = build_particle_order(sort_info, buffer, &cull, order);
            let active = &mut order[..out_count];
            let use_radix = radix_sort_threshold != -1 && (out_count as i32) > radix_sort_threshold;
            if !use_radix {
                active.sort_by_key(|entry| entry.order_as_uint);
                return active.iter().map(|entry| entry.index).collect();
            }
            let sorted = scratch.alloc_slice_fill_copy(out_count, FParticleOrderAsUint::default());
            radix_sort_32(sorted, active, &scratch);
            return sorted.iter().map(|entry| entry.index).collect();
        }
        if sort_info.b_enable_culling {
            return (0..num_instances)
                .filter(|&i| cull.is_visible(i))
                .map(|i| i as i32)
                .collect();
        }
        Vec::new()
    }

    /// Compute normalized macro UV projection parameters matching `CalcMacroUVParameters`.
    pub fn calc_macro_uv_parameters(
        view_proj: &[[f32; 4]; 4],
        view_right: [f32; 3],
        view_up: [f32; 3],
        macro_uv_position: [f32; 3],
        macro_uv_radius: f32,
    ) -> [f32; 4] {
        let mut params = [0.0f32, 0.0, 1.0, 1.0];
        if macro_uv_radius <= 0.0 {
            return params;
        }
        let center_clip = transform_point4(view_proj, macro_uv_position);
        let obj_ndc_x = center_clip[0] / center_clip[3].max(1.0e-5);
        let obj_ndc_y = center_clip[1] / center_clip[3].max(1.0e-5);
        let right_pos = [
            macro_uv_position[0] + macro_uv_radius * view_right[0],
            macro_uv_position[1] + macro_uv_radius * view_right[1],
            macro_uv_position[2] + macro_uv_radius * view_right[2],
        ];
        let up_pos = [
            macro_uv_position[0] + macro_uv_radius * view_up[0],
            macro_uv_position[1] + macro_uv_radius * view_up[1],
            macro_uv_position[2] + macro_uv_radius * view_up[2],
        ];
        let right_clip = transform_point4(view_proj, right_pos);
        let up_clip = transform_point4(view_proj, up_pos);
        let right_ndc_x = right_clip[0] / right_clip[3].max(1.0e-4);
        let up_ndc_y = up_clip[1] / up_clip[3].max(1.0e-4);
        const WORLD_MAX: f32 = 2_097_152.0;
        let dx = (right_ndc_x - obj_ndc_x).min(WORLD_MAX);
        let dy = (up_ndc_y - obj_ndc_y).min(WORLD_MAX);
        params[0] = obj_ndc_x;
        params[1] = obj_ndc_y;
        if dx != 0.0 && dy != 0.0 && dx.is_finite() && dy.is_finite() {
            params[2] = 1.0 / dx;
            params[3] = -1.0 / dy;
        }
        params
    }
}

struct SortCullState<'a> {
    b_enable_culling: bool,
    vis_tag_slice: Option<&'a [u32]>,
    vis_value: i32,
    mesh_index_slice: Option<&'a [u32]>,
    mesh_index_value: i32,
}

impl<'a> SortCullState<'a> {
    /// Resolve per-particle visibility and mesh-index int32 streams when culling is active.
    fn new(sort_info: &FNiagaraGPUSortInfo, buffer: &'a FNiagaraDataBuffer) -> Self {
        if !sort_info.b_enable_culling {
            return Self {
                b_enable_culling: false,
                vis_tag_slice: None,
                vis_value: 0,
                mesh_index_slice: None,
                mesh_index_value: 0,
            };
        }
        let vis_tag_slice = (sort_info.renderer_vis_tag_attribute_offset >= 0)
            .then(|| {
                buffer.get_int32_component(sort_info.renderer_vis_tag_attribute_offset as usize)
            })
            .flatten();
        let mesh_index_slice = (sort_info.mesh_index_attribute_offset >= 0)
            .then(|| buffer.get_int32_component(sort_info.mesh_index_attribute_offset as usize))
            .flatten();
        Self {
            b_enable_culling: true,
            vis_tag_slice,
            vis_value: sort_info.renderer_visibility,
            mesh_index_slice,
            mesh_index_value: sort_info.mesh_index,
        }
    }

    /// Return whether instance `idx` satisfies renderer visibility and mesh index filters.
    fn is_visible(&self, idx: usize) -> bool {
        if !self.b_enable_culling {
            return true;
        }
        if let Some(vis) = self.vis_tag_slice
            && vis.get(idx).is_some_and(|&v| v as i32 != self.vis_value)
        {
            return false;
        }
        if let Some(mesh) = self.mesh_index_slice
            && mesh
                .get(idx)
                .is_some_and(|&v| v as i32 != self.mesh_index_value)
        {
            return false;
        }
        true
    }
}

/// Copy one vertex-factory variable's components into packed CPU upload buffers.
fn copy_var_components(
    info: &FNiagaraRendererVariableInfo,
    gpu_offset: usize,
    num_instances: usize,
    src_data: &FNiagaraDataBuffer,
    out: &mut FParticleRenderData,
) {
    let raw_ds = info.get_raw_dataset_offset();
    if raw_ds < 0 {
        return;
    }
    let ds_base = raw_ds as usize;
    let count = info.get_num_components().max(0) as usize;
    if info.is_half_type() {
        for c in 0..count {
            let Some(src_comp) = src_data.get_half_component(ds_base + c) else {
                continue;
            };
            let dst_base = out.half_stride_elements * (gpu_offset + c);
            for idx in 0..num_instances.min(src_comp.len()) {
                out.half_data[dst_base + idx] = (src_comp[idx] & 0xFFFF) as u16;
            }
        }
    } else {
        for c in 0..count {
            let Some(src_comp) = src_data.get_float_component(ds_base + c) else {
                continue;
            };
            let dst_base = out.float_stride_elements * (gpu_offset + c);
            for idx in 0..num_instances.min(src_comp.len()) {
                out.float_data[dst_base + idx] = f32::from_bits(src_comp[idx]);
            }
        }
    }
}

/// Populate `particle_order` for visible instances using float or half dataset components.
fn build_particle_order(
    sort_info: &FNiagaraGPUSortInfo,
    buffer: &FNiagaraDataBuffer,
    cull: &SortCullState<'_>,
    particle_order: &mut [FParticleOrderAsUint],
) -> usize {
    let raw_offset = sort_info.sort_attribute_offset as u32;
    let var_offset = (raw_offset & !(1u32 << 31)) as usize;
    let is_half = var_offset as u32 != raw_offset;
    let num_instances = buffer.get_num_instances() as usize;

    match sort_info.sort_mode {
        ENiagaraSortMode::ViewDepth | ENiagaraSortMode::ViewDistance => build_position_sort_order(
            sort_info,
            buffer,
            cull,
            var_offset,
            is_half,
            num_instances,
            particle_order,
        ),
        ENiagaraSortMode::CustomAscending | ENiagaraSortMode::CustomDecending => {
            let ascending = sort_info.sort_mode == ENiagaraSortMode::CustomAscending;
            build_custom_sort_order(
                buffer,
                cull,
                var_offset,
                is_half,
                ascending,
                num_instances,
                particle_order,
            )
        }
        ENiagaraSortMode::None => 0,
    }
}

/// Build encoded view-depth or view-distance sort keys for visible particles.
fn build_position_sort_order(
    sort_info: &FNiagaraGPUSortInfo,
    buffer: &FNiagaraDataBuffer,
    cull: &SortCullState<'_>,
    base_comp: usize,
    is_half: bool,
    num_instances: usize,
    particle_order: &mut [FParticleOrderAsUint],
) -> usize {
    let is_depth = sort_info.sort_mode == ENiagaraSortMode::ViewDepth;
    let mut out = 0usize;
    for i in 0..num_instances {
        if !cull.is_visible(i) {
            continue;
        }
        let pos = read_vec3_component(buffer, base_comp, i, is_half);
        let dx = pos[0] - sort_info.view_origin[0];
        let dy = pos[1] - sort_info.view_origin[1];
        let dz = pos[2] - sort_info.view_origin[2];
        let key = if is_depth {
            dx * sort_info.view_direction[0]
                + dy * sort_info.view_direction[1]
                + dz * sort_info.view_direction[2]
        } else {
            dx * dx + dy * dy + dz * dz
        };
        particle_order[out].set_as_uint(i as i32, key, true, false);
        out += 1;
    }
    out
}

/// Build encoded custom-scalar sort keys in ascending or descending order.
fn build_custom_sort_order(
    buffer: &FNiagaraDataBuffer,
    cull: &SortCullState<'_>,
    comp: usize,
    is_half: bool,
    ascending: bool,
    num_instances: usize,
    particle_order: &mut [FParticleOrderAsUint],
) -> usize {
    let mut out = 0usize;
    if is_half {
        let Some(slice) = buffer.get_half_component(comp) else {
            return 0;
        };
        for (i, &bits) in slice.iter().take(num_instances).enumerate() {
            if cull.is_visible(i) {
                particle_order[out].set_half_as_uint(
                    i as i32,
                    (bits & 0xFFFF) as u16,
                    false,
                    ascending,
                );
                out += 1;
            }
        }
    } else {
        let Some(slice) = buffer.get_float_component(comp) else {
            return 0;
        };
        for (i, &word) in slice.iter().take(num_instances).enumerate() {
            if cull.is_visible(i) {
                particle_order[out].set_as_uint(i as i32, f32::from_bits(word), false, ascending);
                out += 1;
            }
        }
    }
    out
}

/// Read one 3-component float or half vector from sequential buffer streams.
fn read_vec3_component(
    buffer: &FNiagaraDataBuffer,
    base: usize,
    idx: usize,
    is_half: bool,
) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (axis, slot) in out.iter_mut().enumerate() {
        *slot = if is_half {
            buffer
                .get_half_component(base + axis)
                .and_then(|s| s.get(idx))
                .map(|&bits| load_half((bits & 0xFFFF) as u16))
                .unwrap_or(0.0)
        } else {
            buffer
                .get_float_component(base + axis)
                .and_then(|s| s.get(idx))
                .map(|&bits| f32::from_bits(bits))
                .unwrap_or(0.0)
        };
    }
    out
}

/// Multiply a 3D point with `w = 1` against a 4x4 row-major matrix.
fn transform_point4(m: &[[f32; 4]; 4], p: [f32; 3]) -> [f32; 4] {
    [
        p[0] * m[0][0] + p[1] * m[1][0] + p[2] * m[2][0] + m[3][0],
        p[0] * m[0][1] + p[1] * m[1][1] + p[2] * m[2][1] + m[3][1],
        p[0] * m[0][2] + p[1] * m[1][2] + p[2] * m[2][2] + m[3][2],
        p[0] * m[0][3] + p[1] * m[1][3] + p[2] * m[2][3] + m[3][3],
    ]
}
