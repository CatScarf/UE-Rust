use crate::FNiagaraRendererSprites;
use crate::data_set_accessor::FNiagaraDataSetReaderFloat;
use crate::dataset::FNiagaraDataBuffer;
use crate::ribbon_props as rprops;
use rhi::{FRHIMeshBatch, FRHIMeshSection, FSimpleElementVertex};
use smallvec::SmallVec;
use std::{collections::BTreeMap, path::Path};
use ue_engine::FSceneView;

const NIAGARA_RIBBON_MIN_SEGMENT_LENGTH: f32 = 1.0e-4;
const NIAGARA_RIBBON_MAX_TESSELLATION: i32 = 16;
const NIAGARA_RIBBON_DEFAULT_TESSELLATION_ANGLE: f32 = 15.0 * core::f32::consts::PI / 180.0;
const NIAGARA_RIBBON_DEFAULT_SCREEN_PERCENT: f32 = 0.0025;
const NIAGARA_RIBBON_MIN_DISPLACEMENT_ERROR: f32 = 0.5;

/// One control point along an immediate-mode Niagara ribbon trail.
#[derive(Clone, Copy)]
pub struct FRibbonPoint {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub width: f32,
    pub time: f32,
}

/// Immediate-mode ribbon trails grouped by material path.
pub type FRibbonBatches = BTreeMap<String, Vec<Vec<FRibbonPoint>>>;

/// Custom cross-section profile input matching `FNiagaraRibbonShapePoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonShapePoint {
    pub position: [f32; 2],
    pub normal: [f32; 2],
    pub texture_v: f32,
}

/// Packed ribbon slice vertex matching `FNiagaraRibbonShapeGeometryData::FVertex`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonShapeVertex {
    pub position: [f32; 2],
    pub normal: [f32; 2],
    pub texture_v: f32,
}

/// Cross-section topology and bit-packing metadata matching `FNiagaraRibbonShapeGeometryData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonShapeGeometryData {
    pub slice_triangle_to_vertex_ids: SmallVec<[u32; 32]>,
    pub slice_vertex_data: Vec<FNiagaraRibbonShapeVertex>,
    pub shape: rprops::ENiagaraRibbonShapeMode,
    pub triangles_per_segment: i32,
    pub num_vertices_in_slice: i32,
    pub bits_needed_for_shape: u32,
    pub bit_mask_for_shape: u32,
    pub b_disable_backface_culling: bool,
    pub b_should_flip_normal_to_view: bool,
}

/// GPU/CPU per-ribbon UV lookup entry matching `FRibbonMultiRibbonInfoBufferEntry`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FRibbonMultiRibbonInfoBufferEntry {
    pub u0_scale: f32,
    pub u0_offset: f32,
    pub u0_distribution_scaler: f32,
    pub u1_scale: f32,
    pub u1_offset: f32,
    pub u1_distribution_scaler: f32,
    pub first_particle_id: i32,
    pub last_particle_id: i32,
}

impl Default for FRibbonMultiRibbonInfoBufferEntry {
    fn default() -> Self {
        Self {
            u0_scale: 1.0,
            u0_offset: 0.0,
            u0_distribution_scaler: 1.0,
            u1_scale: 1.0,
            u1_offset: 0.0,
            u1_distribution_scaler: 1.0,
            first_particle_id: -1,
            last_particle_id: -1,
        }
    }
}

/// Per-ribbon draw-order and UV metadata matching `FRibbonMultiRibbonInfo`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FRibbonMultiRibbonInfo {
    pub start_pos: [f32; 3],
    pub end_pos: [f32; 3],
    pub base_segment_data_index: usize,
    pub num_segment_data_indices: usize,
    pub buffer_entry: FRibbonMultiRibbonInfoBufferEntry,
}

impl FRibbonMultiRibbonInfo {
    /// Determine whether segment order should invert to honor `draw_direction` from `view_dir`.
    pub fn use_invert_order(
        &self,
        view_direction: [f32; 3],
        view_origin: [f32; 3],
        draw_direction: rprops::ENiagaraRibbonDrawDirection,
    ) -> bool {
        let start_dist = dot3(view_direction, sub3(self.start_pos, view_origin));
        let end_dist = dot3(view_direction, sub3(self.end_pos, view_origin));
        (start_dist >= end_dist
            && draw_direction == rprops::ENiagaraRibbonDrawDirection::BackToFront)
            || (start_dist < end_dist
                && draw_direction == rprops::ENiagaraRibbonDrawDirection::FrontToBack)
    }
}

/// CPU-generated sorted ribbon geometry buffers matching `FNiagaraRibbonCPUGeneratedVertexData`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonCPUGeneratedVertexData {
    pub segment_data: Vec<u32>,
    pub sorted_indices: Vec<u32>,
    pub tangent_and_distances: Vec<[f32; 4]>,
    pub multi_ribbon_indices: Vec<u32>,
    pub ribbon_info_lookup: Vec<FRibbonMultiRibbonInfo>,
    pub total_segment_length: f32,
    pub average_segment_length: f32,
    pub average_segment_angle: f32,
    pub average_twist_angle: f32,
    pub average_width: f32,
}

/// Smoothed curvature metrics driving adaptive ribbon tessellation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonTessellationSmoothingData {
    pub tessellation_angle: f32,
    pub tessellation_curvature: f32,
    pub tessellation_twist_angle: f32,
    pub tessellation_twist_curvature: f32,
    pub tessellation_total_segment_length: f32,
}

/// Index bit packing configuration matching `FNiagaraIndexGenerationInput`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraIndexGenerationInput {
    pub sub_segment_count: u32,
    pub segment_bit_shift: u32,
    pub segment_bit_mask: u32,
    pub sub_segment_bit_shift: u32,
    pub sub_segment_bit_mask: u32,
    pub shape_bit_mask: u32,
    pub total_bit_count: u32,
}

/// Compute minimum bit count required to encode `count` distinct indices.
pub fn calculate_bits_for_range(count: i32) -> u32 {
    if count <= 1 {
        1
    } else {
        32 - ((count - 1) as u32).leading_zeros()
    }
}

/// Build an inclusive bit mask covering `bits` low-order bits.
pub fn calculate_bit_mask(bits: u32) -> u32 {
    if bits >= 32 {
        u32::MAX
    } else {
        (1u32 << bits) - 1
    }
}

/// Ribbon vertex/index/shape generator matching `FNiagaraRendererRibbons`.
pub struct FNiagaraRendererRibbons;

impl FNiagaraRendererRibbons {
    /// Generate planar cross-section geometry matching `GenerateShapeStatePlane`.
    pub fn generate_shape_state_plane(
        state: &mut FNiagaraRibbonShapeGeometryData,
        width_segmentation_count: i32,
        b_use_material_backface_culling: bool,
    ) {
        let segs = width_segmentation_count.max(1);
        state.shape = rprops::ENiagaraRibbonShapeMode::Plane;
        state.b_disable_backface_culling = !b_use_material_backface_culling;
        state.b_should_flip_normal_to_view = false;
        state.triangles_per_segment = 2 * segs;
        state.num_vertices_in_slice = segs + 1;
        state.bits_needed_for_shape = calculate_bits_for_range(state.num_vertices_in_slice);
        state.bit_mask_for_shape = calculate_bit_mask(state.bits_needed_for_shape);
        state.slice_vertex_data.clear();
        state.slice_triangle_to_vertex_ids.clear();

        let denom = segs as f32;
        for v in 0..=segs {
            let t = v as f32 / denom;
            state.slice_vertex_data.push(FNiagaraRibbonShapeVertex {
                position: [t - 0.5, 0.0],
                normal: [0.0, 1.0],
                texture_v: t,
            });
        }
        for edge in 0..segs as u32 {
            state.slice_triangle_to_vertex_ids.push(edge);
            state.slice_triangle_to_vertex_ids.push(edge + 1);
        }
    }

    /// Generate intersecting multi-plane geometry matching `GenerateShapeStateMultiPlane`.
    pub fn generate_shape_state_multi_plane(
        state: &mut FNiagaraRibbonShapeGeometryData,
        multi_plane_count: i32,
        width_segmentation_count: i32,
        b_enable_accurate_geometry: bool,
        b_use_material_backface_culling: bool,
    ) {
        let planes = multi_plane_count.max(1);
        let segs = width_segmentation_count.max(1);
        let sides = if b_enable_accurate_geometry { 2 } else { 1 };
        state.shape = rprops::ENiagaraRibbonShapeMode::MultiPlane;
        state.b_disable_backface_culling =
            !b_enable_accurate_geometry && !b_use_material_backface_culling;
        state.b_should_flip_normal_to_view = !b_enable_accurate_geometry;
        state.triangles_per_segment = 2 * planes * segs * sides;
        state.num_vertices_in_slice = planes * (segs + 1) * sides;
        state.bits_needed_for_shape = calculate_bits_for_range(state.num_vertices_in_slice);
        state.bit_mask_for_shape = calculate_bit_mask(state.bits_needed_for_shape);
        state.slice_vertex_data.clear();
        state.slice_triangle_to_vertex_ids.clear();

        let denom = segs as f32;
        for &normal_y in if b_enable_accurate_geometry {
            &[1.0f32, -1.0][..]
        } else {
            &[1.0f32][..]
        } {
            for plane_idx in 0..planes {
                let angle_deg = (plane_idx as f32 / planes as f32) * 180.0;
                for v in 0..=segs {
                    let t = v as f32 / denom;
                    state.slice_vertex_data.push(FNiagaraRibbonShapeVertex {
                        position: rotate_2d_deg([t - 0.5, 0.0], angle_deg),
                        normal: rotate_2d_deg([0.0, normal_y], angle_deg),
                        texture_v: t,
                    });
                }
            }
        }

        let front_verts = (planes * (segs + 1)) as u32;
        for plane_idx in 0..planes as u32 {
            let base = plane_idx * (segs as u32 + 1);
            for v in 0..segs as u32 {
                state.slice_triangle_to_vertex_ids.push(base + v);
                state.slice_triangle_to_vertex_ids.push(base + v + 1);
            }
            if b_enable_accurate_geometry {
                for v in 0..segs as u32 {
                    state
                        .slice_triangle_to_vertex_ids
                        .push(front_verts + base + v + 1);
                    state
                        .slice_triangle_to_vertex_ids
                        .push(front_verts + base + v);
                }
            }
        }
    }

    /// Generate cylindrical tube cross-section geometry matching `GenerateShapeStateTube`.
    pub fn generate_shape_state_tube(
        state: &mut FNiagaraRibbonShapeGeometryData,
        tube_subdivisions: i32,
        b_use_material_backface_culling: bool,
    ) {
        let subs = tube_subdivisions.max(3);
        state.shape = rprops::ENiagaraRibbonShapeMode::Tube;
        state.b_disable_backface_culling = !b_use_material_backface_culling;
        state.b_should_flip_normal_to_view = false;
        state.triangles_per_segment = 2 * subs;
        state.num_vertices_in_slice = subs + 1;
        state.bits_needed_for_shape = calculate_bits_for_range(state.num_vertices_in_slice);
        state.bit_mask_for_shape = calculate_bit_mask(state.bits_needed_for_shape);
        state.slice_vertex_data.clear();
        state.slice_triangle_to_vertex_ids.clear();

        let denom = subs as f32;
        for v in 0..=subs {
            let t = v as f32 / denom;
            let angle_deg = t * -360.0;
            state.slice_vertex_data.push(FNiagaraRibbonShapeVertex {
                position: rotate_2d_deg([-0.5, 0.0], angle_deg),
                normal: rotate_2d_deg([-1.0, 0.0], angle_deg),
                texture_v: t,
            });
        }
        for edge in 0..subs as u32 {
            state.slice_triangle_to_vertex_ids.push(edge);
            state.slice_triangle_to_vertex_ids.push(edge + 1);
        }
    }

    /// Generate custom authored ribbon cross-section geometry matching `GenerateShapeStateCustom`.
    pub fn generate_shape_state_custom(
        state: &mut FNiagaraRibbonShapeGeometryData,
        custom_vertices: &[FNiagaraRibbonShapePoint],
        b_use_material_backface_culling: bool,
        b_closed: bool,
    ) {
        let num_verts = custom_vertices.len();
        if num_verts < 2 {
            Self::generate_shape_state_plane(state, 1, b_use_material_backface_culling);
            return;
        }
        let num_slice_verts = if b_closed { num_verts + 1 } else { num_verts };
        let num_edges = if b_closed { num_verts } else { num_verts - 1 };

        state.shape = rprops::ENiagaraRibbonShapeMode::Custom;
        state.b_disable_backface_culling = !b_use_material_backface_culling;
        state.b_should_flip_normal_to_view = false;
        state.triangles_per_segment = 2 * num_edges as i32;
        state.num_vertices_in_slice = num_slice_verts as i32;
        state.bits_needed_for_shape = calculate_bits_for_range(state.num_vertices_in_slice);
        state.bit_mask_for_shape = calculate_bit_mask(state.bits_needed_for_shape);
        state.slice_vertex_data.clear();
        state.slice_triangle_to_vertex_ids.clear();

        let has_custom_uv = custom_vertices.iter().any(|v| v.texture_v.abs() > 1.0e-6);
        let uv_denom = if b_closed {
            num_verts as f32
        } else {
            (num_verts - 1).max(1) as f32
        };
        for vertex_id in 0..num_slice_verts {
            let src = custom_vertices[vertex_id % num_verts];
            let pos = src.position;
            let normal = if len_sq2(src.normal) <= 1.0e-12 {
                safe_norm2(pos)
            } else {
                src.normal
            };
            let tex_v = if has_custom_uv {
                src.texture_v
            } else {
                vertex_id as f32 / uv_denom
            };
            state.slice_vertex_data.push(FNiagaraRibbonShapeVertex {
                position: pos,
                normal,
                texture_v: tex_v,
            });
        }
        for edge in 0..num_edges as u32 {
            state.slice_triangle_to_vertex_ids.push(edge);
            state.slice_triangle_to_vertex_ids.push(edge + 1);
        }
    }

    /// Initialize shape geometry from `UNiagaraRibbonRendererProperties`.
    pub fn initialize_shape(
        props: &rprops::UNiagaraRibbonRendererProperties,
    ) -> FNiagaraRibbonShapeGeometryData {
        let mut state = FNiagaraRibbonShapeGeometryData::default();
        match props.shape {
            rprops::ENiagaraRibbonShapeMode::Custom if props.custom_vertices.len() > 2 => {
                let pts: SmallVec<[FNiagaraRibbonShapePoint; 16]> = props
                    .custom_vertices
                    .iter()
                    .map(|v| FNiagaraRibbonShapePoint {
                        position: v.position,
                        normal: v.normal,
                        texture_v: v.texture_v,
                    })
                    .collect();
                Self::generate_shape_state_custom(
                    &mut state,
                    &pts,
                    props.b_use_material_backface_culling,
                    props.b_custom_shape_closed,
                );
            }
            rprops::ENiagaraRibbonShapeMode::Tube => Self::generate_shape_state_tube(
                &mut state,
                props.tube_subdivisions,
                props.b_use_material_backface_culling,
            ),
            rprops::ENiagaraRibbonShapeMode::MultiPlane => Self::generate_shape_state_multi_plane(
                &mut state,
                props.multi_plane_count,
                props.width_segmentation_count,
                props.b_enable_accurate_geometry,
                props.b_use_material_backface_culling,
            ),
            _ => Self::generate_shape_state_plane(
                &mut state,
                props.width_segmentation_count,
                props.b_use_material_backface_culling,
            ),
        }
        state
    }

    /// Compute `(u_scale, u_offset, u_distribution_scaler)` matching `CalculateUVScaleAndOffsets`.
    #[allow(clippy::too_many_arguments)]
    pub fn calculate_uv_scale_and_offsets(
        uv_settings: &rprops::FNiagaraRibbonUVSettings,
        sorted_indices: &[u32],
        tangents_and_distances: &[[f32; 4]],
        age_reader: &FNiagaraDataSetReaderFloat<'_, f32>,
        start_index: usize,
        end_index: usize,
        num_segments: usize,
        total_length: f32,
    ) -> (f32, f32, f32) {
        let leading_offset = match uv_settings.leading_edge_mode {
            rprops::ENiagaraRibbonUVEdgeMode::SmoothTransition => {
                let first = age_reader.get_safe(sorted_indices[start_index] as usize, 0.0);
                let second = age_reader.get_safe(sorted_indices[start_index + 1] as usize, 0.0);
                let dt = second - first;
                if dt > 0.0 && first < dt {
                    (dt - first) / dt
                } else {
                    0.0
                }
            }
            rprops::ENiagaraRibbonUVEdgeMode::Locked => 0.0,
        };
        let trailing_offset = match uv_settings.trailing_edge_mode {
            rprops::ENiagaraRibbonUVEdgeMode::SmoothTransition => {
                let prev = age_reader.get_safe(sorted_indices[end_index - 1] as usize, 0.0);
                let last = age_reader.get_safe(sorted_indices[end_index] as usize, 0.0);
                let dt = last - prev;
                if dt > 0.0 && (1.0 - last) < dt {
                    (dt - (1.0 - last)) / dt
                } else {
                    0.0
                }
            }
            rprops::ENiagaraRibbonUVEdgeMode::Locked => 0.0,
        };

        let segs_f = num_segments as f32;
        let (calc_scale, calc_offset, dist_scaler) = match uv_settings.distribution_mode {
            rprops::ENiagaraRibbonUVDistributionMode::ScaledUniformly => {
                let avail = segs_f - (leading_offset + trailing_offset);
                let sc = segs_f / avail.max(1.0e-6);
                (sc, -((leading_offset / segs_f) * sc), 1.0 / segs_f)
            }
            rprops::ENiagaraRibbonUVDistributionMode::ScaledUsingRibbonSegmentLength => {
                let second_d = tangents_and_distances[start_index + 1][3];
                let lead_d = second_d * leading_offset;
                let prev_d = tangents_and_distances[end_index - 1][3];
                let last_d = tangents_and_distances[end_index][3];
                let trail_d = (last_d - prev_d) * trailing_offset;
                let avail = total_length - (lead_d + trail_d);
                let sc = total_length / avail.max(1.0e-6);
                (
                    sc,
                    -((lead_d / total_length.max(1.0e-6)) * sc),
                    1.0 / total_length.max(1.0e-6),
                )
            }
            rprops::ENiagaraRibbonUVDistributionMode::TiledOverRibbonLength => {
                let second_d = tangents_and_distances[start_index + 1][3];
                let lead_d = second_d * leading_offset;
                let tile = uv_settings.tiling_length.max(1.0e-6);
                (
                    total_length / tile,
                    -(lead_d / tile),
                    1.0 / total_length.max(1.0e-6),
                )
            }
            rprops::ENiagaraRibbonUVDistributionMode::TiledFromStartOverRibbonLength => {
                let tile = uv_settings.tiling_length.max(1.0e-6);
                (total_length / tile, 0.0, 1.0 / total_length.max(1.0e-6))
            }
        };
        let u_scale = calc_scale * uv_settings.scale[0];
        let u_offset = calc_offset * uv_settings.scale[0] + uv_settings.offset[0];
        (u_scale, u_offset, dist_scaler)
    }

    /// Generate sorted multi-ribbon segments, tangents, distances, and UV entries from a buffer.
    pub fn generate_vertex_buffer_from_buffer(
        props: &rprops::UNiagaraRibbonRendererProperties,
        buffer: &FNiagaraDataBuffer,
    ) -> FNiagaraRibbonCPUGeneratedVertexData {
        let num = buffer.get_num_instances() as usize;
        let mut output = FNiagaraRibbonCPUGeneratedVertexData::default();
        if num < 2 || !props.position_accessor.is_valid() {
            return output;
        }
        let vis_reader = props.visibility_tag_accessor.get_reader(Some(buffer));
        let mut grouped: BTreeMap<(i32, i32), Vec<u32>> = BTreeMap::new();
        let full_id_reader = props.ribbon_full_id_accessor.get_reader(Some(buffer));
        let simple_id_reader = props.ribbon_id_accessor.get_reader(Some(buffer));
        for i in 0..num {
            if vis_reader.is_valid() && vis_reader.get_safe(i, 0) != 0 {
                continue;
            }
            let key = if full_id_reader.is_valid() {
                let id = full_id_reader.get_safe(i, [0, 0]);
                (id[0], id[1])
            } else if simple_id_reader.is_valid() {
                (simple_id_reader.get_safe(i, 0), 0)
            } else {
                (0, 0)
            };
            grouped.entry(key).or_default().push(i as u32);
        }
        if props.max_num_ribbons > 0 {
            while grouped.len() > props.max_num_ribbons as usize {
                if let Some(&last_key) = grouped.keys().next_back() {
                    grouped.remove(&last_key);
                }
            }
        }

        let pos_reader = props.position_accessor.get_reader(Some(buffer));
        let age_reader = props.normalized_age_accessor.get_reader(Some(buffer));
        let link_f_reader = props.link_order_float_accessor.get_reader(Some(buffer));
        let link_i_reader = props.link_order_int32_accessor.get_reader(Some(buffer));
        let want_tess = props.tessellation_mode != rprops::ENiagaraRibbonTessellationMode::Disabled;

        output
            .ribbon_info_lookup
            .resize(grouped.len(), FRibbonMultiRibbonInfo::default());
        for (ribbon_idx, (_, mut indices)) in grouped.into_iter().enumerate() {
            indices.sort_by(|&a, &b| {
                if link_i_reader.is_valid() {
                    link_i_reader
                        .get_safe(a as usize, 0)
                        .cmp(&link_i_reader.get_safe(b as usize, 0))
                } else {
                    let ka = link_f_reader.get_safe(a as usize, 0.0);
                    let kb = link_f_reader.get_safe(b as usize, 0.0);
                    ka.total_cmp(&kb)
                }
            });
            build_ribbon_part(
                props,
                &pos_reader,
                &age_reader,
                &indices,
                ribbon_idx,
                want_tess,
                &mut output,
            );
        }
        output
    }

    /// Compute adaptive ribbon segment tessellation count matching `CalculateTessellationFactor`.
    pub fn calculate_tessellation_factor(
        props: &rprops::UNiagaraRibbonRendererProperties,
        smoothing: &FNiagaraRibbonTessellationSmoothingData,
        view_distance: f32,
        lod_distance_factor: f32,
    ) -> i32 {
        let mut factor = NIAGARA_RIBBON_MAX_TESSELLATION;
        let mut use_constant = false;
        let mut min_angle = NIAGARA_RIBBON_DEFAULT_TESSELLATION_ANGLE;
        let mut screen_pct = NIAGARA_RIBBON_DEFAULT_SCREEN_PERCENT;
        match props.tessellation_mode {
            rprops::ENiagaraRibbonTessellationMode::Automatic => {}
            rprops::ENiagaraRibbonTessellationMode::Custom => {
                factor = factor.min(props.tessellation_factor.max(1));
                use_constant = props.b_use_constant_factor;
                min_angle = props.tessellation_angle.to_radians();
                screen_pct = if props.b_screen_space_tessellation && !use_constant {
                    NIAGARA_RIBBON_DEFAULT_SCREEN_PERCENT
                } else {
                    0.0
                };
            }
            rprops::ENiagaraRibbonTessellationMode::Disabled => return 1,
        }
        if use_constant {
            return factor;
        }
        if factor > 1 && smoothing.tessellation_curvature > 1.0e-5 {
            let min_tess = if min_angle == 0.0 {
                factor as f32
            } else {
                (smoothing
                    .tessellation_twist_angle
                    .max(smoothing.tessellation_angle)
                    / min_angle.max(1.0e-5))
                .max(1.0)
            };
            const MAX_CURVATURE_FACTOR: f32 = 0.002;
            let disp_err = NIAGARA_RIBBON_MIN_DISPLACEMENT_ERROR
                .max(screen_pct * view_distance * lod_distance_factor);
            let mut tess = smoothing.tessellation_angle
                / MAX_CURVATURE_FACTOR.max(
                    (smoothing.tessellation_curvature
                        / (smoothing.tessellation_curvature + disp_err))
                        .clamp(-1.0, 1.0)
                        .acos(),
                );
            if smoothing.tessellation_twist_angle > 0.0
                && smoothing.tessellation_twist_curvature > 0.0
            {
                let twist_tess = smoothing.tessellation_twist_angle
                    / MAX_CURVATURE_FACTOR.max(
                        (smoothing.tessellation_twist_curvature
                            / (smoothing.tessellation_twist_curvature + disp_err))
                            .clamp(-1.0, 1.0)
                            .acos(),
                    );
                tess = tess.max(twist_tess);
            }
            return (tess.round() as i32).clamp(min_tess.round() as i32, factor);
        }
        1
    }

    /// Generate bit-packed triangle index stream matching `AppendToIndexBufferCPU`.
    pub fn append_to_index_buffer_cpu(
        gen_input: &FNiagaraIndexGenerationInput,
        shape_state: &FNiagaraRibbonShapeGeometryData,
        segment_data: &[u32],
        b_invert_order: bool,
        out_indices: &mut Vec<u32>,
    ) {
        if segment_data.is_empty() || gen_input.sub_segment_count == 0 {
            return;
        }
        let edges = &shape_state.slice_triangle_to_vertex_ids;
        let flip_idx = (edges.len() / 2).max(2).min(edges.len());
        let seg_iter: Box<dyn Iterator<Item = &u32>> = if b_invert_order {
            Box::new(segment_data.iter().rev())
        } else {
            Box::new(segment_data.iter())
        };
        for &seg_idx in seg_iter {
            for sub in 0..gen_input.sub_segment_count {
                let is_final = sub == gen_input.sub_segment_count - 1;
                let this_seg = seg_idx << gen_input.segment_bit_shift;
                let next_seg = (seg_idx + u32::from(is_final)) << gen_input.segment_bit_shift;
                let this_sub = sub << gen_input.sub_segment_bit_shift;
                let next_sub =
                    (if is_final { 0 } else { sub + 1 }) << gen_input.sub_segment_bit_shift;
                let curr = this_seg | this_sub;
                let next = next_seg | next_sub;
                let mut tri = 0usize;
                while tri < flip_idx {
                    let a = edges[tri];
                    let b = edges[tri + 1];
                    out_indices.extend([
                        curr | a,
                        curr | b,
                        next | a,
                        curr | b,
                        next | b,
                        next | a,
                    ]);
                    tri += 2;
                }
                while tri + 1 < edges.len() {
                    let a = edges[tri];
                    let b = edges[tri + 1];
                    out_indices.extend([
                        curr | a,
                        curr | b,
                        next | b,
                        curr | a,
                        next | b,
                        next | a,
                    ]);
                    tri += 2;
                }
            }
        }
    }
}

/// Build smoothed Hermite tangents, cumulative arc distances, and UV scales for one ribbon.
fn build_ribbon_part(
    props: &rprops::UNiagaraRibbonRendererProperties,
    pos_r: &FNiagaraDataSetReaderFloat<'_, [f32; 3]>,
    age_r: &FNiagaraDataSetReaderFloat<'_, f32>,
    indices: &[u32],
    ribbon_idx: usize,
    want_tess: bool,
    out: &mut FNiagaraRibbonCPUGeneratedVertexData,
) {
    if indices.len() < 2 {
        return;
    }
    let start_idx = out.sorted_indices.len();
    let tension = props.curve_tension.min(0.99);
    let first_pos = pos_r.get_safe(indices[0] as usize, [0.0; 3]);
    let mut curr_idx = 1usize;
    let mut curr_pos = first_pos;
    let mut prev_dir = [0.0f32; 3];
    let mut prev_len = 0.0f32;
    let mut total_dist = 0.0f32;
    while curr_idx < indices.len() {
        curr_pos = pos_r.get_safe(indices[curr_idx] as usize, [0.0; 3]);
        let delta = sub3(curr_pos, first_pos);
        let len = len3(delta);
        if len > NIAGARA_RIBBON_MIN_SEGMENT_LENGTH {
            prev_dir = scale3(delta, 1.0 / len);
            prev_len = len;
            out.sorted_indices.push(indices[0]);
            out.tangent_and_distances
                .push([prev_dir[0], prev_dir[1], prev_dir[2], 0.0]);
            out.multi_ribbon_indices.push(ribbon_idx as u32);
            break;
        }
        curr_idx += 1;
    }
    let mut next_idx = curr_idx + 1;
    while next_idx < indices.len() {
        let next_pos = pos_r.get_safe(indices[next_idx] as usize, [0.0; 3]);
        let next_delta = sub3(next_pos, curr_pos);
        let next_len = len3(next_delta);
        if next_len > NIAGARA_RIBBON_MIN_SEGMENT_LENGTH || next_idx == indices.len() - 1 {
            let next_dir = scale3(
                next_delta,
                1.0 / next_len.max(NIAGARA_RIBBON_MIN_SEGMENT_LENGTH),
            );
            let sum_dir = safe_norm3(add3(prev_dir, next_dir));
            let tangent = scale3(sum_dir, 1.0 - tension);
            total_dist += prev_len;
            out.sorted_indices.push(indices[curr_idx]);
            out.tangent_and_distances
                .push([tangent[0], tangent[1], tangent[2], total_dist]);
            out.multi_ribbon_indices.push(ribbon_idx as u32);
            out.total_segment_length += next_len;
            if want_tess {
                out.average_segment_length += next_len * next_len;
                out.average_segment_angle +=
                    next_len * dot3(prev_dir, next_dir).clamp(-1.0, 1.0).acos();
            }
            curr_idx = next_idx;
            curr_pos = next_pos;
            prev_dir = next_dir;
            prev_len = next_len;
        }
        next_idx += 1;
    }
    if prev_len > 0.0 {
        total_dist += prev_len;
        out.sorted_indices.push(indices[curr_idx]);
        out.tangent_and_distances
            .push([prev_dir[0], prev_dir[1], prev_dir[2], total_dist]);
        out.multi_ribbon_indices.push(ribbon_idx as u32);
    }
    let end_idx = out.sorted_indices.len().saturating_sub(1);
    let num_segs = end_idx.saturating_sub(start_idx);
    if num_segs == 0 {
        return;
    }
    if num_segs > 1 {
        reflect_end_tangent(&mut out.tangent_and_distances, start_idx, start_idx + 1);
        reflect_end_tangent(&mut out.tangent_and_distances, end_idx, end_idx - 1);
    }
    let base_seg = out.segment_data.len();
    for seg in start_idx..end_idx {
        out.segment_data.push(seg as u32);
    }
    let (u0_scale, u0_offset, u0_dist) = FNiagaraRendererRibbons::calculate_uv_scale_and_offsets(
        &props.uv0_settings,
        &out.sorted_indices,
        &out.tangent_and_distances,
        age_r,
        start_idx,
        end_idx,
        num_segs,
        total_dist,
    );
    let (u1_scale, u1_offset, u1_dist) = FNiagaraRendererRibbons::calculate_uv_scale_and_offsets(
        &props.uv1_settings,
        &out.sorted_indices,
        &out.tangent_and_distances,
        age_r,
        start_idx,
        end_idx,
        num_segs,
        total_dist,
    );
    let info = &mut out.ribbon_info_lookup[ribbon_idx];
    info.start_pos = first_pos;
    info.end_pos = pos_r.get_safe(indices.last().copied().unwrap_or(0) as usize, [0.0; 3]);
    info.base_segment_data_index = base_seg;
    info.num_segment_data_indices = num_segs;
    info.buffer_entry = FRibbonMultiRibbonInfoBufferEntry {
        u0_scale,
        u0_offset,
        u0_distribution_scaler: u0_dist,
        u1_scale,
        u1_offset,
        u1_distribution_scaler: u1_dist,
        first_particle_id: start_idx as i32,
        last_particle_id: end_idx as i32,
    };
}

fn reflect_end_tangent(buf: &mut [[f32; 4]], tip: usize, neighbor: usize) {
    let t = [buf[tip][0], buf[tip][1], buf[tip][2]];
    let n = [buf[neighbor][0], buf[neighbor][1], buf[neighbor][2]];
    let k = 2.0 * dot3(t, n);
    buf[tip][0] = k * t[0] - n[0];
    buf[tip][1] = k * t[1] - n[1];
    buf[tip][2] = k * t[2] - n[2];
}

/// Compute a view-facing cross section perpendicular to the local trail direction.
fn side(points: &[FRibbonPoint], i: usize, center: [f32; 3], view: &FSceneView) -> [f32; 3] {
    let a = points[i.saturating_sub(1)].position;
    let b = points[(i + 1).min(points.len() - 1)].position;
    let axis: [f32; 3] = std::array::from_fn(|j| {
        let x = (j + 1) % 3;
        let y = (j + 2) % 3;
        (b[x] - a[x]) * center[y] - (b[y] - a[y]) * center[x]
    });
    let len = axis.iter().map(|x| x * x).sum::<f32>().sqrt();
    if len <= f32::EPSILON {
        view.right
    } else {
        axis.map(|x| x / len)
    }
}

/// Emit an indexed strip with normalized arc-length UVs and no links between particles.
fn strip(
    points: &[FRibbonPoint],
    view: &FSceneView,
    frame: &mut FRHIMeshBatch,
) -> Result<f32, String> {
    let length = |a: &FRibbonPoint, b: &FRibbonPoint| {
        a.position
            .iter()
            .zip(b.position)
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f32>()
            .sqrt()
    };
    let total = points.windows(2).map(|w| length(&w[0], &w[1])).sum::<f32>();
    if total <= f32::EPSILON {
        return Ok(0.);
    }
    let first = u32::try_from(frame.vertices.len()).map_err(|e| format!("Ribbon base: {e}"))?;
    let count = u32::try_from(points.len()).map_err(|e| format!("Ribbon vertices: {e}"))?;
    if count > (u32::MAX - first) / 2 {
        return Err("Ribbon index overflow".into());
    }
    let mut previous = None::<[f32; 3]>;
    let mut distance = 0.;
    let mut extent = 0_f32;
    for (i, p) in points.iter().enumerate() {
        let center = std::array::from_fn(|j| p.position[j] - view.origin[j]);
        let depth = center
            .iter()
            .zip(view.forward)
            .map(|(x, y)| x * y)
            .sum::<f32>();
        if depth > 0. {
            extent = extent.max(view.focal * total / depth);
        }
        let mut axis = side(points, i, center, view);
        if previous.is_some_and(|a| a.iter().zip(axis).map(|(x, y)| x * y).sum::<f32>() < 0.) {
            axis = axis.map(|x| -x);
        }
        previous = Some(axis);
        if i > 0 {
            distance += length(&points[i - 1], p);
        }
        for t in [0., 1.] {
            let position = std::array::from_fn(|j| center[j] + (t - 0.5) * p.width * axis[j]);
            frame.vertices.push(FSimpleElementVertex {
                position,
                uv: [distance / total, t],
                color: p.color.map(|x| (x.clamp(0., 1.) * 255.).round() as u8),
                id: [0; 4],
            });
        }
        if i > 0 {
            let base = first + (i as u32 - 1) * 2;
            frame.indices.extend([0, 1, 2, 2, 1, 3].map(|j| base + j));
        }
    }
    Ok(extent)
}

impl FNiagaraRendererSprites {
    /// Share material resources across ribbon batches using the same vertex color contract.
    pub fn append_ribbons(
        &mut self,
        content: &Path,
        view: &FSceneView,
        batches: &FRibbonBatches,
        frame: &mut FRHIMeshBatch,
    ) -> Result<(), String> {
        for (material, trails) in batches {
            let start = frame.indices.len();
            let mut extent = 0_f32;
            for trail in trails {
                extent = extent
                    .max(strip(trail, view, frame).map_err(|e| format!("Ribbon {material}: {e}"))?);
            }
            if frame.indices.len() == start {
                continue;
            }
            let (texture, blend) = self
                .resource(content, material, extent)
                .map_err(|e| format!("Ribbon material {material}: {e}"))?;
            frame.sections.push(FRHIMeshSection {
                particle: None,
                first: u32::try_from(start).map_err(|e| format!("Ribbon offset: {e}"))?,
                count: u32::try_from(frame.indices.len() - start)
                    .map_err(|e| format!("Ribbon indices: {e}"))?,
                texture: Some(texture),
                blend,
            });
        }
        Ok(())
    }
}

fn rotate_2d_deg(v: [f32; 2], angle_deg: f32) -> [f32; 2] {
    let (s, c) = angle_deg.to_radians().sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c]
}

fn len_sq2(v: [f32; 2]) -> f32 {
    v[0] * v[0] + v[1] * v[1]
}

fn safe_norm2(v: [f32; 2]) -> [f32; 2] {
    let l = len_sq2(v).sqrt();
    if l > 1.0e-6 {
        [v[0] / l, v[1] / l]
    } else {
        [0.0, 0.0]
    }
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len3(v: [f32; 3]) -> f32 {
    dot3(v, v).sqrt()
}

fn safe_norm3(v: [f32; 3]) -> [f32; 3] {
    let l = len3(v);
    if l > 1.0e-6 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 0.0, 0.0]
    }
}
