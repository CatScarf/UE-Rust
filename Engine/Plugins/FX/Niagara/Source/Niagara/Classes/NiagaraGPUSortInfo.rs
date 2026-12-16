use crate::renderer_properties::ENiagaraRendererSortPrecision;

/// Determines how particles are sorted prior to rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSortMode {
    #[default]
    None = 0,
    ViewDepth = 1,
    ViewDistance = 2,
    CustomAscending = 3,
    CustomDecending = 4,
}

/// Bitflags describing key generation, sort scheduling, value encoding, and precision.
pub struct EGPUSortFlags;

impl EGPUSortFlags {
    pub const NONE: u32 = 0;
    pub const KEY_GEN_AFTER_PRE_RENDER: u32 = 1 << 0;
    pub const KEY_GEN_AFTER_POST_RENDER: u32 = 1 << 1;
    pub const KEY_GEN_LOCATION_MASK: u32 = 0x3;
    pub const SORT_AFTER_PRE_RENDER: u32 = 1 << 2;
    pub const SORT_AFTER_POST_RENDER: u32 = 1 << 3;
    pub const SORT_LOCATION_MASK: u32 = 0xC;
    pub const VALUES_AS_INT32: u32 = 1 << 4;
    pub const VALUES_AS_UINT32: u32 = 1 << 5;
    pub const VALUES_AS_HALF: u32 = 1 << 6;
    pub const VALUES_AS_FLOAT: u32 = 1 << 7;
    pub const VALUE_ENCODING_MASK: u32 = 0xF0;
    pub const HIGH_PRECISION_KEYS: u32 = 1 << 8;
    pub const ANY_KEY_PRECISION: u32 = 0;
    pub const LOW_PRECISION_KEYS: u32 = 1 << 9;
    pub const KEY_PRECISION_MASK: u32 = 0x300;
}

/// CPU/GPU sorting and culling parameters matching `FNiagaraGPUSortInfo`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraGPUSortInfo {
    pub particle_count: i32,
    pub sort_mode: ENiagaraSortMode,
    pub sort_attribute_offset: i32,
    pub cull_position_attribute_offset: i32,
    pub cull_orientation_attribute_offset: i32,
    pub cull_scale_attribute_offset: i32,
    pub renderer_vis_tag_attribute_offset: i32,
    pub mesh_index_attribute_offset: i32,
    pub mesh_index: i32,
    pub renderer_visibility: i32,
    pub view_origin: [f32; 3],
    pub view_direction: [f32; 3],
    pub local_to_world: [[f32; 4]; 4],
    pub culling_world_space_offset: [f32; 3],
    pub local_bsphere_center: [f32; 3],
    pub local_bsphere_radius: f32,
    pub b_enable_culling: bool,
    pub b_enable_frustum_culling: bool,
    pub b_enable_distance_culling: bool,
    pub distance_culling_range: [f32; 2],
    pub b_set_segments: bool,
    pub sort_flags: u32,
}

impl Default for FNiagaraGPUSortInfo {
    /// Construct invalid default sort parameters matching `FNiagaraGPUSortInfo`.
    fn default() -> Self {
        Self {
            particle_count: 0,
            sort_mode: ENiagaraSortMode::None,
            sort_attribute_offset: -1,
            cull_position_attribute_offset: -1,
            cull_orientation_attribute_offset: -1,
            cull_scale_attribute_offset: -1,
            renderer_vis_tag_attribute_offset: -1,
            mesh_index_attribute_offset: -1,
            mesh_index: 0,
            renderer_visibility: 0,
            view_origin: [0.0, 0.0, 0.0],
            view_direction: [1.0, 0.0, 0.0],
            local_to_world: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            culling_world_space_offset: [0.0, 0.0, 0.0],
            local_bsphere_center: [0.0, 0.0, 0.0],
            local_bsphere_radius: 0.0,
            b_enable_culling: false,
            b_enable_frustum_culling: false,
            b_enable_distance_culling: false,
            distance_culling_range: [0.0, 1.0e12],
            b_set_segments: false,
            sort_flags: EGPUSortFlags::NONE,
        }
    }
}

impl FNiagaraGPUSortInfo {
    /// Apply renderer sort precision preference to `sort_flags`.
    pub fn set_sort_precision(&mut self, precision: ENiagaraRendererSortPrecision) {
        self.sort_flags &= !EGPUSortFlags::KEY_PRECISION_MASK;
        match precision {
            ENiagaraRendererSortPrecision::Low => {
                self.sort_flags |= EGPUSortFlags::LOW_PRECISION_KEYS;
            }
            ENiagaraRendererSortPrecision::High => {
                self.sort_flags |= EGPUSortFlags::HIGH_PRECISION_KEYS;
            }
            ENiagaraRendererSortPrecision::Default => {}
        }
    }

    /// Return whether low-precision 16-bit sort keys are requested.
    pub fn use_low_precision_keys(&self) -> bool {
        (self.sort_flags & EGPUSortFlags::LOW_PRECISION_KEYS) != 0
    }
}
