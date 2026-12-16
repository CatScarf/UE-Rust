use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo};
use crate::data_set_accessor::{FNiagaraDataSetAccessor, FNiagaraDataSetAccessorInt32};
use crate::renderer_properties as props;

/// Facing orientation rule for ribbon cross-sections matching `ENiagaraRibbonFacingMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRibbonFacingMode {
    #[default]
    Screen = 0,
    Custom = 1,
    CustomSideVector = 2,
}

/// UV scrolling offset rule at leading and trailing ribbon ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRibbonUVEdgeMode {
    #[default]
    SmoothTransition = 0,
    Locked = 1,
}

/// U-coordinate distribution along ribbon length matching `ENiagaraRibbonUVDistributionMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRibbonUVDistributionMode {
    #[default]
    ScaledUniformly = 0,
    ScaledUsingRibbonSegmentLength = 1,
    TiledOverRibbonLength = 2,
    TiledFromStartOverRibbonLength = 3,
}

/// Segment draw order for translucent ribbon sorting matching `ENiagaraRibbonDrawDirection`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRibbonDrawDirection {
    #[default]
    FrontToBack = 0,
    BackToFront = 1,
}

/// Cross-section geometry shape matching `ENiagaraRibbonShapeMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRibbonShapeMode {
    #[default]
    Plane = 0,
    MultiPlane = 1,
    Tube = 2,
    Custom = 3,
}

/// Curve tessellation selection matching `ENiagaraRibbonTessellationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRibbonTessellationMode {
    #[default]
    Automatic = 0,
    Custom = 1,
    Disabled = 2,
}

/// Vertex-factory attribute slot indices matching `ENiagaraRibbonVFLayout::Type`.
pub struct ENiagaraRibbonVFLayout;

impl ENiagaraRibbonVFLayout {
    pub const POSITION: usize = 0;
    pub const VELOCITY: usize = 1;
    pub const COLOR: usize = 2;
    pub const WIDTH: usize = 3;
    pub const TWIST: usize = 4;
    pub const FACING: usize = 5;
    pub const NORMALIZED_AGE: usize = 6;
    pub const MATERIAL_RANDOM: usize = 7;
    pub const DISTANCE_FROM_START: usize = 8;
    pub const U0_OVERRIDE: usize = 9;
    pub const V0_RANGE_OVERRIDE: usize = 10;
    pub const U1_OVERRIDE: usize = 11;
    pub const V1_RANGE_OVERRIDE: usize = 12;
    pub const MATERIAL_PARAM0: usize = 13;
    pub const MATERIAL_PARAM1: usize = 14;
    pub const MATERIAL_PARAM2: usize = 15;
    pub const MATERIAL_PARAM3: usize = 16;
    pub const PREV_POSITION: usize = 17;
    pub const PREV_RIBBON_WIDTH: usize = 18;
    pub const PREV_RIBBON_FACING: usize = 19;
    pub const PREV_RIBBON_TWIST: usize = 20;
    pub const NUM: usize = 21;
}

/// UV mapping parameters for one ribbon texture coordinate channel matching `FNiagaraRibbonUVSettings`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraRibbonUVSettings {
    pub leading_edge_mode: ENiagaraRibbonUVEdgeMode,
    pub trailing_edge_mode: ENiagaraRibbonUVEdgeMode,
    pub distribution_mode: ENiagaraRibbonUVDistributionMode,
    pub tiling_length: f32,
    pub offset: [f32; 2],
    pub scale: [f32; 2],
    pub b_enable_per_particle_u_override: bool,
    pub b_enable_per_particle_v_range_override: bool,
}

impl Default for FNiagaraRibbonUVSettings {
    fn default() -> Self {
        Self {
            leading_edge_mode: ENiagaraRibbonUVEdgeMode::SmoothTransition,
            trailing_edge_mode: ENiagaraRibbonUVEdgeMode::SmoothTransition,
            distribution_mode: ENiagaraRibbonUVDistributionMode::ScaledUniformly,
            tiling_length: 100.0,
            offset: [0.0, 0.0],
            scale: [1.0, 1.0],
            b_enable_per_particle_u_override: false,
            b_enable_per_particle_v_range_override: false,
        }
    }
}

/// Authored custom cross-section vertex matching `FNiagaraRibbonShapeCustomVertex`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FNiagaraRibbonShapeCustomVertex {
    pub position: [f32; 2],
    pub normal: [f32; 2],
    pub texture_v: f32,
}

/// Ribbon renderer properties matching `UNiagaraRibbonRendererProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraRibbonRendererProperties {
    pub sort_order_hint: i32,
    pub motion_vector_setting: props::ENiagaraRendererMotionVectorSetting,
    pub b_is_enabled: bool,
    pub facing_mode: ENiagaraRibbonFacingMode,
    pub uv0_settings: FNiagaraRibbonUVSettings,
    pub uv1_settings: FNiagaraRibbonUVSettings,
    pub draw_direction: ENiagaraRibbonDrawDirection,
    pub shape: ENiagaraRibbonShapeMode,
    pub b_enable_accurate_geometry: bool,
    pub b_use_material_backface_culling: bool,
    pub b_use_geometry_normals: bool,
    pub b_use_gpu_init: bool,
    pub b_use_constant_factor: bool,
    pub b_screen_space_tessellation: bool,
    pub b_link_order_use_unique_id: bool,
    pub b_cast_shadows: bool,
    pub b_custom_shape_closed: bool,
    pub width_segmentation_count: i32,
    pub multi_plane_count: i32,
    pub tube_subdivisions: i32,
    pub custom_vertices: Vec<FNiagaraRibbonShapeCustomVertex>,
    pub tessellation_mode: ENiagaraRibbonTessellationMode,
    pub curve_tension: f32,
    pub tessellation_factor: i32,
    pub tessellation_angle: f32,
    pub max_num_ribbons: i32,
    pub material_param_valid_mask: u32,
    pub distance_from_start_is_bound: bool,
    pub u0_override_is_bound: bool,
    pub u1_override_is_bound: bool,
    pub position_binding: props::FNiagaraVariableAttributeBinding,
    pub color_binding: props::FNiagaraVariableAttributeBinding,
    pub velocity_binding: props::FNiagaraVariableAttributeBinding,
    pub normalized_age_binding: props::FNiagaraVariableAttributeBinding,
    pub ribbon_twist_binding: props::FNiagaraVariableAttributeBinding,
    pub ribbon_width_binding: props::FNiagaraVariableAttributeBinding,
    pub ribbon_facing_binding: props::FNiagaraVariableAttributeBinding,
    pub ribbon_id_binding: props::FNiagaraVariableAttributeBinding,
    pub ribbon_link_order_binding: props::FNiagaraVariableAttributeBinding,
    pub material_random_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material1_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material2_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material3_binding: props::FNiagaraVariableAttributeBinding,
    pub ribbon_uv_distance_binding: props::FNiagaraVariableAttributeBinding,
    pub u0_override_binding: props::FNiagaraVariableAttributeBinding,
    pub v0_range_override_binding: props::FNiagaraVariableAttributeBinding,
    pub u1_override_binding: props::FNiagaraVariableAttributeBinding,
    pub v1_range_override_binding: props::FNiagaraVariableAttributeBinding,
    pub renderer_visibility_tag_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_position_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_ribbon_width_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_ribbon_facing_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_ribbon_twist_binding: props::FNiagaraVariableAttributeBinding,
    pub position_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub size_accessor: FNiagaraDataSetAccessor<f32>,
    pub twist_accessor: FNiagaraDataSetAccessor<f32>,
    pub facing_accessor: FNiagaraDataSetAccessor<[f32; 3]>,
    pub normalized_age_accessor: FNiagaraDataSetAccessor<f32>,
    pub link_order_float_accessor: FNiagaraDataSetAccessor<f32>,
    pub link_order_int32_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub ribbon_id_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub ribbon_full_id_accessor: FNiagaraDataSetAccessorInt32<[i32; 2]>,
    pub visibility_tag_accessor: FNiagaraDataSetAccessorInt32<i32>,
    pub renderer_layout: props::FNiagaraRendererLayout,
}

impl Default for UNiagaraRibbonRendererProperties {
    fn default() -> Self {
        let mut out = Self {
            sort_order_hint: 0,
            motion_vector_setting: props::ENiagaraRendererMotionVectorSetting::AutoDetect,
            b_is_enabled: true,
            facing_mode: ENiagaraRibbonFacingMode::Screen,
            uv0_settings: FNiagaraRibbonUVSettings::default(),
            uv1_settings: FNiagaraRibbonUVSettings::default(),
            draw_direction: ENiagaraRibbonDrawDirection::FrontToBack,
            shape: ENiagaraRibbonShapeMode::Plane,
            b_enable_accurate_geometry: false,
            b_use_material_backface_culling: false,
            b_use_geometry_normals: false,
            b_use_gpu_init: false,
            b_use_constant_factor: false,
            b_screen_space_tessellation: false,
            b_link_order_use_unique_id: false,
            b_cast_shadows: true,
            b_custom_shape_closed: true,
            width_segmentation_count: 1,
            multi_plane_count: 2,
            tube_subdivisions: 3,
            custom_vertices: Vec::new(),
            tessellation_mode: ENiagaraRibbonTessellationMode::Automatic,
            curve_tension: 0.0,
            tessellation_factor: 16,
            tessellation_angle: 15.0,
            max_num_ribbons: 0,
            material_param_valid_mask: 0,
            distance_from_start_is_bound: false,
            u0_override_is_bound: false,
            u1_override_is_bound: false,
            position_binding: props::FNiagaraVariableAttributeBinding::default(),
            color_binding: props::FNiagaraVariableAttributeBinding::default(),
            velocity_binding: props::FNiagaraVariableAttributeBinding::default(),
            normalized_age_binding: props::FNiagaraVariableAttributeBinding::default(),
            ribbon_twist_binding: props::FNiagaraVariableAttributeBinding::default(),
            ribbon_width_binding: props::FNiagaraVariableAttributeBinding::default(),
            ribbon_facing_binding: props::FNiagaraVariableAttributeBinding::default(),
            ribbon_id_binding: props::FNiagaraVariableAttributeBinding::default(),
            ribbon_link_order_binding: props::FNiagaraVariableAttributeBinding::default(),
            material_random_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material1_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material2_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material3_binding: props::FNiagaraVariableAttributeBinding::default(),
            ribbon_uv_distance_binding: props::FNiagaraVariableAttributeBinding::default(),
            u0_override_binding: props::FNiagaraVariableAttributeBinding::default(),
            v0_range_override_binding: props::FNiagaraVariableAttributeBinding::default(),
            u1_override_binding: props::FNiagaraVariableAttributeBinding::default(),
            v1_range_override_binding: props::FNiagaraVariableAttributeBinding::default(),
            renderer_visibility_tag_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_position_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_ribbon_width_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_ribbon_facing_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_ribbon_twist_binding: props::FNiagaraVariableAttributeBinding::default(),
            position_accessor: FNiagaraDataSetAccessor::default(),
            size_accessor: FNiagaraDataSetAccessor::default(),
            twist_accessor: FNiagaraDataSetAccessor::default(),
            facing_accessor: FNiagaraDataSetAccessor::default(),
            normalized_age_accessor: FNiagaraDataSetAccessor::default(),
            link_order_float_accessor: FNiagaraDataSetAccessor::default(),
            link_order_int32_accessor: FNiagaraDataSetAccessorInt32::default(),
            ribbon_id_accessor: FNiagaraDataSetAccessorInt32::default(),
            ribbon_full_id_accessor: FNiagaraDataSetAccessorInt32::default(),
            visibility_tag_accessor: FNiagaraDataSetAccessorInt32::default(),
            renderer_layout: props::FNiagaraRendererLayout::default(),
        };
        out.init_bindings();
        out
    }
}

impl UNiagaraRibbonRendererProperties {
    /// Return whether previous-frame motion vector attributes should be packed.
    pub fn needs_precise_motion_vectors(&self) -> bool {
        matches!(
            self.motion_vector_setting,
            props::ENiagaraRendererMotionVectorSetting::Precise
                | props::ENiagaraRendererMotionVectorSetting::AutoDetect
        )
    }

    /// Populate default particle bindings matching `UNiagaraRibbonRendererProperties::InitBindings`.
    pub fn init_bindings(&mut self) {
        let f1 = FNiagaraTypeLayoutInfo {
            float_components: 1,
            ..Default::default()
        };
        let f2 = FNiagaraTypeLayoutInfo {
            float_components: 2,
            ..Default::default()
        };
        let f3 = FNiagaraTypeLayoutInfo {
            float_components: 3,
            ..Default::default()
        };
        let f4 = FNiagaraTypeLayoutInfo {
            float_components: 4,
            ..Default::default()
        };
        let i1 = FNiagaraTypeLayoutInfo {
            int32_components: 1,
            ..Default::default()
        };
        let id = FNiagaraTypeLayoutInfo {
            int32_components: 2,
            ..Default::default()
        };

        self.position_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Position", "Position", f3);
        self.color_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Color", "LinearColor", f4);
        self.velocity_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Velocity", "Vector", f3);
        self.normalized_age_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("NormalizedAge", "float", f1);
        self.ribbon_twist_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonTwist", "float", f1);
        self.ribbon_width_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonWidth", "float", f1);
        self.ribbon_facing_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonFacing", "Vector", f3);
        self.ribbon_id_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonID", "ID", id);
        self.ribbon_link_order_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonLinkOrder", "float", f1);
        self.material_random_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("MaterialRandom", "float", f1);
        self.dynamic_material_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter",
            "Vector4",
            f4,
        );
        self.dynamic_material1_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter1",
            "Vector4",
            f4,
        );
        self.dynamic_material2_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter2",
            "Vector4",
            f4,
        );
        self.dynamic_material3_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter3",
            "Vector4",
            f4,
        );
        self.ribbon_uv_distance_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonUVDistance", "float", f1);
        self.u0_override_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonU0Override", "float", f1);
        self.v0_range_override_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "RibbonV0RangeOverride",
            "Vector2D",
            f2,
        );
        self.u1_override_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("RibbonU1Override", "float", f1);
        self.v1_range_override_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "RibbonV1RangeOverride",
            "Vector2D",
            f2,
        );
        self.renderer_visibility_tag_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("VisibilityTag", "int32", i1);
        self.set_previous_bindings();
    }

    /// Derive previous-frame ribbon bindings for motion vectors.
    pub fn set_previous_bindings(&mut self) {
        let mode = props::ENiagaraRendererSourceDataMode::Particles;
        self.prev_position_binding
            .set_as_previous_value(&self.position_binding, mode);
        self.prev_ribbon_width_binding
            .set_as_previous_value(&self.ribbon_width_binding, mode);
        self.prev_ribbon_facing_binding
            .set_as_previous_value(&self.ribbon_facing_binding, mode);
        self.prev_ribbon_twist_binding
            .set_as_previous_value(&self.ribbon_twist_binding, mode);
    }

    /// Generate outward-facing 2D normals for all vertices in `custom_vertices`.
    pub fn generate_custom_shape_normals(&mut self) {
        for vertex in &mut self.custom_vertices {
            let len_sq =
                vertex.position[0] * vertex.position[0] + vertex.position[1] * vertex.position[1];
            vertex.normal = if len_sq > 1.0e-8 {
                let inv = 1.0 / len_sq.sqrt();
                [vertex.position[0] * inv, vertex.position[1] * inv]
            } else {
                [0.0, 0.0]
            };
        }
    }

    /// Generate arc-length normalized V texture coordinates for `custom_vertices`.
    pub fn generate_custom_shape_texture_v(&mut self) {
        let count = self.custom_vertices.len();
        if count == 0 {
            return;
        }
        if count == 1 {
            self.custom_vertices[0].texture_v = 0.0;
            return;
        }
        let mut cumulative = vec![0.0f32; count];
        for i in 1..count {
            let dx = self.custom_vertices[i].position[0] - self.custom_vertices[i - 1].position[0];
            let dy = self.custom_vertices[i].position[1] - self.custom_vertices[i - 1].position[1];
            cumulative[i] = cumulative[i - 1] + (dx * dx + dy * dy).sqrt();
        }
        let mut total_length = cumulative[count - 1];
        if self.b_custom_shape_closed {
            let dx =
                self.custom_vertices[0].position[0] - self.custom_vertices[count - 1].position[0];
            let dy =
                self.custom_vertices[0].position[1] - self.custom_vertices[count - 1].position[1];
            total_length += (dx * dx + dy * dy).sqrt();
        }
        let even_denom = if self.b_custom_shape_closed {
            count as f32
        } else {
            (count - 1) as f32
        };
        for (i, vertex) in self.custom_vertices.iter_mut().enumerate() {
            vertex.texture_v = if total_length > 1.0e-8 {
                cumulative[i] / total_length
            } else {
                i as f32 / even_denom
            };
        }
    }

    /// Bind ribbon dataset accessors and build `renderer_layout` from compiled metadata.
    pub fn cache_from_compiled_data(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
    ) {
        self.init_accessors(compiled_data);
        self.init_vf_layout(compiled_data);
    }

    /// Initialize CPU/shader dataset accessors from `compiled_data`.
    fn init_accessors(&mut self, compiled_data: Option<&FNiagaraDataSetCompiledData>) {
        self.link_order_float_accessor
            .init(compiled_data, self.ribbon_link_order_binding.get_name());
        self.link_order_int32_accessor.init(None, "");
        if !self.link_order_float_accessor.is_valid() {
            if self.b_link_order_use_unique_id {
                self.link_order_int32_accessor
                    .init(compiled_data, "UniqueID");
            }
            if !self.link_order_int32_accessor.is_valid() {
                self.link_order_float_accessor
                    .init(compiled_data, self.normalized_age_binding.get_name());
            }
        }
        self.normalized_age_accessor
            .init(compiled_data, self.normalized_age_binding.get_name());
        self.position_accessor
            .init(compiled_data, self.position_binding.get_name());
        self.size_accessor
            .init(compiled_data, self.ribbon_width_binding.get_name());
        self.twist_accessor
            .init(compiled_data, self.ribbon_twist_binding.get_name());
        self.facing_accessor
            .init(compiled_data, self.ribbon_facing_binding.get_name());
        self.visibility_tag_accessor.init(
            compiled_data,
            self.renderer_visibility_tag_binding.get_name(),
        );

        let mut uv_dist = FNiagaraDataSetAccessor::<f32>::default();
        uv_dist.init(compiled_data, self.ribbon_uv_distance_binding.get_name());
        self.distance_from_start_is_bound = uv_dist.is_valid();

        let mut u0 = FNiagaraDataSetAccessor::<f32>::default();
        u0.init(compiled_data, self.u0_override_binding.get_name());
        self.u0_override_is_bound = u0.is_valid();

        let mut u1 = FNiagaraDataSetAccessor::<f32>::default();
        u1.init(compiled_data, self.u1_override_binding.get_name());
        self.u1_override_is_bound = u1.is_valid();

        if self
            .ribbon_id_binding
            .get_data_set_bindable_variable()
            .type_name
            == "ID"
            || self
                .ribbon_id_binding
                .get_data_set_bindable_variable()
                .layout_info
                .int32_components
                == 2
        {
            self.ribbon_full_id_accessor
                .init(compiled_data, self.ribbon_id_binding.get_name());
            self.ribbon_id_accessor.init(None, "");
        } else {
            self.ribbon_id_accessor
                .init(compiled_data, self.ribbon_id_binding.get_name());
            self.ribbon_full_id_accessor.init(None, "");
        }
    }

    /// Populate and finalize `renderer_layout` slots for vertex-factory binding.
    fn init_vf_layout(&mut self, compiled_data: Option<&FNiagaraDataSetCompiledData>) {
        let should_do_facing = matches!(
            self.facing_mode,
            ENiagaraRibbonFacingMode::Custom | ENiagaraRibbonFacingMode::CustomSideVector
        );
        self.renderer_layout.initialize(ENiagaraRibbonVFLayout::NUM);
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.position_binding,
            ENiagaraRibbonVFLayout::POSITION,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.velocity_binding,
            ENiagaraRibbonVFLayout::VELOCITY,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.color_binding,
            ENiagaraRibbonVFLayout::COLOR,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.ribbon_width_binding,
            ENiagaraRibbonVFLayout::WIDTH,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.ribbon_twist_binding,
            ENiagaraRibbonVFLayout::TWIST,
        );
        if should_do_facing {
            self.renderer_layout.set_variable_from_binding(
                compiled_data,
                &self.ribbon_facing_binding,
                ENiagaraRibbonVFLayout::FACING,
            );
        }
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.normalized_age_binding,
            ENiagaraRibbonVFLayout::NORMALIZED_AGE,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.material_random_binding,
            ENiagaraRibbonVFLayout::MATERIAL_RANDOM,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.ribbon_uv_distance_binding,
            ENiagaraRibbonVFLayout::DISTANCE_FROM_START,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.u0_override_binding,
            ENiagaraRibbonVFLayout::U0_OVERRIDE,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.v0_range_override_binding,
            ENiagaraRibbonVFLayout::V0_RANGE_OVERRIDE,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.u1_override_binding,
            ENiagaraRibbonVFLayout::U1_OVERRIDE,
        );
        self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.v1_range_override_binding,
            ENiagaraRibbonVFLayout::V1_RANGE_OVERRIDE,
        );
        let d0 = self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material_binding,
            ENiagaraRibbonVFLayout::MATERIAL_PARAM0,
        );
        let d1 = self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material1_binding,
            ENiagaraRibbonVFLayout::MATERIAL_PARAM1,
        );
        let d2 = self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material2_binding,
            ENiagaraRibbonVFLayout::MATERIAL_PARAM2,
        );
        let d3 = self.renderer_layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material3_binding,
            ENiagaraRibbonVFLayout::MATERIAL_PARAM3,
        );
        if self.needs_precise_motion_vectors() {
            self.renderer_layout.set_variable_from_binding(
                compiled_data,
                &self.prev_position_binding,
                ENiagaraRibbonVFLayout::PREV_POSITION,
            );
            self.renderer_layout.set_variable_from_binding(
                compiled_data,
                &self.prev_ribbon_width_binding,
                ENiagaraRibbonVFLayout::PREV_RIBBON_WIDTH,
            );
            self.renderer_layout.set_variable_from_binding(
                compiled_data,
                &self.prev_ribbon_facing_binding,
                ENiagaraRibbonVFLayout::PREV_RIBBON_FACING,
            );
            self.renderer_layout.set_variable_from_binding(
                compiled_data,
                &self.prev_ribbon_twist_binding,
                ENiagaraRibbonVFLayout::PREV_RIBBON_TWIST,
            );
        }
        self.renderer_layout.finalize();
        self.material_param_valid_mask = props::get_dynamic_parameter_combined_channel_mask(
            d0.then_some(self.dynamic_material_binding.get_name()),
            d1.then_some(self.dynamic_material1_binding.get_name()),
            d2.then_some(self.dynamic_material2_binding.get_name()),
            d3.then_some(self.dynamic_material3_binding.get_name()),
        );
    }
}
