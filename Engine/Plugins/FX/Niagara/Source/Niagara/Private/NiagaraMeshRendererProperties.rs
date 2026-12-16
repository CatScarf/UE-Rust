use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo};
use crate::gpu_sort_info::ENiagaraSortMode;
use crate::renderer_properties as props;

/// Orientation behavior for instanced mesh particles matching `ENiagaraMeshFacingMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMeshFacingMode {
    #[default]
    Default = 0,
    Velocity = 1,
    CameraPosition = 2,
    CameraPlane = 3,
}

/// Space in which a mesh particle pivot offset is interpreted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMeshPivotOffsetSpace {
    #[default]
    Mesh = 0,
    Simulation = 1,
    World = 2,
    Local = 3,
}

/// Reference coordinate space for mesh locked-axis orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMeshLockedAxisSpace {
    #[default]
    Simulation = 0,
    World = 1,
    Local = 2,
}

/// Mesh LOD selection strategy matching `ENiagaraMeshLODMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraMeshLODMode {
    #[default]
    LODLevel = 0,
    LODBias = 1,
    ByComponentBounds = 2,
    PerParticle = 3,
}

/// Vertex-factory attribute slot indices matching `ENiagaraMeshVFLayout::Type`.
pub struct ENiagaraMeshVFLayout;

impl ENiagaraMeshVFLayout {
    pub const POSITION: usize = 0;
    pub const VELOCITY: usize = 1;
    pub const COLOR: usize = 2;
    pub const SCALE: usize = 3;
    pub const ROTATION: usize = 4;
    pub const MATERIAL_RANDOM: usize = 5;
    pub const NORMALIZED_AGE: usize = 6;
    pub const CUSTOM_SORTING: usize = 7;
    pub const SUB_IMAGE: usize = 8;
    pub const CAMERA_OFFSET: usize = 9;
    pub const DYNAMIC_PARAM0: usize = 10;
    pub const DYNAMIC_PARAM1: usize = 11;
    pub const DYNAMIC_PARAM2: usize = 12;
    pub const DYNAMIC_PARAM3: usize = 13;
    pub const NUM_DEFAULT: usize = 14;
    pub const PREV_POSITION: usize = 14;
    pub const PREV_SCALE: usize = 15;
    pub const PREV_ROTATION: usize = 16;
    pub const PREV_CAMERA_OFFSET: usize = 17;
    pub const PREV_VELOCITY: usize = 18;
    pub const NUM_MAX: usize = 19;
}

/// One mesh entry bound in `UNiagaraMeshRendererProperties::meshes`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraMeshRendererMeshProperties {
    pub mesh_asset: String,
    pub lod_mode: ENiagaraMeshLODMode,
    pub lod_level: i32,
    pub lod_bias: i32,
    pub lod_distance_factor: f32,
    pub b_use_lod_range: bool,
    pub lod_range_min: i32,
    pub lod_range_max: i32,
    pub scale: [f32; 3],
    pub rotation: [f32; 3],
    pub pivot_offset: [f32; 3],
    pub pivot_offset_space: ENiagaraMeshPivotOffsetSpace,
}

impl Default for FNiagaraMeshRendererMeshProperties {
    fn default() -> Self {
        Self {
            mesh_asset: String::new(),
            lod_mode: ENiagaraMeshLODMode::LODLevel,
            lod_level: 0,
            lod_bias: 0,
            lod_distance_factor: 1.0,
            b_use_lod_range: false,
            lod_range_min: 0,
            lod_range_max: 0,
            scale: [1.0, 1.0, 1.0],
            rotation: [0.0, 0.0, 0.0],
            pivot_offset: [0.0, 0.0, 0.0],
            pivot_offset_space: ENiagaraMeshPivotOffsetSpace::Mesh,
        }
    }
}

/// Mesh renderer configuration matching `UNiagaraMeshRendererProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraMeshRendererProperties {
    pub sort_order_hint: i32,
    pub motion_vector_setting: props::ENiagaraRendererMotionVectorSetting,
    pub b_is_enabled: bool,
    pub meshes: Vec<FNiagaraMeshRendererMeshProperties>,
    pub source_mode: props::ENiagaraRendererSourceDataMode,
    pub sort_mode: ENiagaraSortMode,
    pub sort_precision: props::ENiagaraRendererSortPrecision,
    pub gpu_translucent_latency: props::ENiagaraRendererGpuTranslucentLatency,
    pub b_override_materials: bool,
    pub b_sort_only_when_translucent: bool,
    pub b_sub_image_blend: bool,
    pub b_enable_frustum_culling: bool,
    pub b_enable_camera_distance_culling: bool,
    pub b_locked_axis_enable: bool,
    pub b_cast_shadows: bool,
    pub b_use_scale_with_tangent_basis: bool,
    pub sub_image_size: [f32; 2],
    pub locked_axis: [f32; 3],
    pub mesh_bounds_scale: [f32; 3],
    pub facing_mode: ENiagaraMeshFacingMode,
    pub locked_axis_space: ENiagaraMeshLockedAxisSpace,
    pub min_camera_distance: f32,
    pub max_camera_distance: f32,
    pub renderer_visibility: u32,
    pub material_param_valid_mask: u32,
    pub position_binding: props::FNiagaraVariableAttributeBinding,
    pub color_binding: props::FNiagaraVariableAttributeBinding,
    pub velocity_binding: props::FNiagaraVariableAttributeBinding,
    pub sub_image_index_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material1_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material2_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material3_binding: props::FNiagaraVariableAttributeBinding,
    pub mesh_orientation_binding: props::FNiagaraVariableAttributeBinding,
    pub scale_binding: props::FNiagaraVariableAttributeBinding,
    pub material_random_binding: props::FNiagaraVariableAttributeBinding,
    pub normalized_age_binding: props::FNiagaraVariableAttributeBinding,
    pub camera_offset_binding: props::FNiagaraVariableAttributeBinding,
    pub renderer_visibility_tag_binding: props::FNiagaraVariableAttributeBinding,
    pub mesh_index_binding: props::FNiagaraVariableAttributeBinding,
    pub custom_sorting_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_position_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_scale_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_mesh_orientation_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_camera_offset_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_velocity_binding: props::FNiagaraVariableAttributeBinding,
    pub renderer_layout_with_custom_sorting: props::FNiagaraRendererLayout,
    pub renderer_layout_without_custom_sorting: props::FNiagaraRendererLayout,
}

impl Default for UNiagaraMeshRendererProperties {
    fn default() -> Self {
        let mut out = Self {
            sort_order_hint: 0,
            motion_vector_setting: props::ENiagaraRendererMotionVectorSetting::AutoDetect,
            b_is_enabled: true,
            meshes: Vec::new(),
            source_mode: props::ENiagaraRendererSourceDataMode::Particles,
            sort_mode: ENiagaraSortMode::None,
            sort_precision: props::ENiagaraRendererSortPrecision::Default,
            gpu_translucent_latency: props::ENiagaraRendererGpuTranslucentLatency::ProjectDefault,
            b_override_materials: false,
            b_sort_only_when_translucent: false,
            b_sub_image_blend: false,
            b_enable_frustum_culling: false,
            b_enable_camera_distance_culling: false,
            b_locked_axis_enable: false,
            b_cast_shadows: true,
            b_use_scale_with_tangent_basis: false,
            sub_image_size: [1.0, 1.0],
            locked_axis: [0.0, 0.0, 1.0],
            mesh_bounds_scale: [1.0, 1.0, 1.0],
            facing_mode: ENiagaraMeshFacingMode::Default,
            locked_axis_space: ENiagaraMeshLockedAxisSpace::Simulation,
            min_camera_distance: 0.0,
            max_camera_distance: 1000.0,
            renderer_visibility: 0,
            material_param_valid_mask: 0,
            position_binding: props::FNiagaraVariableAttributeBinding::default(),
            color_binding: props::FNiagaraVariableAttributeBinding::default(),
            velocity_binding: props::FNiagaraVariableAttributeBinding::default(),
            sub_image_index_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material1_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material2_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material3_binding: props::FNiagaraVariableAttributeBinding::default(),
            mesh_orientation_binding: props::FNiagaraVariableAttributeBinding::default(),
            scale_binding: props::FNiagaraVariableAttributeBinding::default(),
            material_random_binding: props::FNiagaraVariableAttributeBinding::default(),
            normalized_age_binding: props::FNiagaraVariableAttributeBinding::default(),
            camera_offset_binding: props::FNiagaraVariableAttributeBinding::default(),
            renderer_visibility_tag_binding: props::FNiagaraVariableAttributeBinding::default(),
            mesh_index_binding: props::FNiagaraVariableAttributeBinding::default(),
            custom_sorting_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_position_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_scale_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_mesh_orientation_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_camera_offset_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_velocity_binding: props::FNiagaraVariableAttributeBinding::default(),
            renderer_layout_with_custom_sorting: props::FNiagaraRendererLayout::default(),
            renderer_layout_without_custom_sorting: props::FNiagaraRendererLayout::default(),
        };
        out.init_bindings();
        out
    }
}

impl UNiagaraMeshRendererProperties {
    /// Return whether previous-frame motion-vector bindings are needed.
    pub fn needs_precise_motion_vectors(&self) -> bool {
        matches!(
            self.motion_vector_setting,
            props::ENiagaraRendererMotionVectorSetting::Precise
                | props::ENiagaraRendererMotionVectorSetting::AutoDetect
        )
    }

    /// Populate default particle bindings matching `UNiagaraMeshRendererProperties::InitBindings`.
    pub fn init_bindings(&mut self) {
        let f1 = FNiagaraTypeLayoutInfo {
            float_components: 1,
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

        self.position_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Position", "Position", f3);
        self.color_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Color", "LinearColor", f4);
        self.velocity_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Velocity", "Vector", f3);
        self.sub_image_index_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("SubImageIndex", "float", f1);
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
        self.mesh_orientation_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("MeshOrientation", "Quat", f4);
        self.scale_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Scale", "Vector", f3);
        self.material_random_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("MaterialRandom", "float", f1);
        self.normalized_age_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("NormalizedAge", "float", f1);
        self.camera_offset_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("CameraOffset", "float", f1);
        self.renderer_visibility_tag_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("VisibilityTag", "int32", i1);
        self.mesh_index_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("MeshIndex", "int32", i1);
        self.custom_sorting_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Age", "float", f1);
        if self.meshes.is_empty() {
            self.meshes
                .push(FNiagaraMeshRendererMeshProperties::default());
        }
        self.set_previous_bindings(self.source_mode);
    }

    /// Derive previous-frame bindings for mesh motion vectors.
    pub fn set_previous_bindings(&mut self, source_mode: props::ENiagaraRendererSourceDataMode) {
        self.prev_position_binding
            .set_as_previous_value(&self.position_binding, source_mode);
        self.prev_scale_binding
            .set_as_previous_value(&self.scale_binding, source_mode);
        self.prev_mesh_orientation_binding
            .set_as_previous_value(&self.mesh_orientation_binding, source_mode);
        self.prev_camera_offset_binding
            .set_as_previous_value(&self.camera_offset_binding, source_mode);
        self.prev_velocity_binding
            .set_as_previous_value(&self.velocity_binding, source_mode);
    }

    /// Rebuild both custom-sorting and non-sorting vertex-factory layouts from `compiled_data`.
    pub fn cache_from_compiled_data(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
    ) {
        let precise_mv = self.needs_precise_motion_vectors();
        let num_vars = if precise_mv {
            ENiagaraMeshVFLayout::NUM_MAX
        } else {
            ENiagaraMeshVFLayout::NUM_DEFAULT
        };

        let mut with_sort = props::FNiagaraRendererLayout::default();
        self.populate_layout(&mut with_sort, compiled_data, num_vars, true, precise_mv);
        with_sort.finalize();
        self.renderer_layout_with_custom_sorting = with_sort;

        let mut without_sort = props::FNiagaraRendererLayout::default();
        let masks = self.populate_layout(
            &mut without_sort,
            compiled_data,
            num_vars,
            false,
            precise_mv,
        );
        without_sort.finalize();
        self.renderer_layout_without_custom_sorting = without_sort;

        self.material_param_valid_mask = props::get_dynamic_parameter_combined_channel_mask(
            masks[0].then_some(self.dynamic_material_binding.get_name()),
            masks[1].then_some(self.dynamic_material1_binding.get_name()),
            masks[2].then_some(self.dynamic_material2_binding.get_name()),
            masks[3].then_some(self.dynamic_material3_binding.get_name()),
        );
    }

    /// Populate one mesh VF layout and return dynamic-material validity flags.
    fn populate_layout(
        &self,
        layout: &mut props::FNiagaraRendererLayout,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
        num_vars: usize,
        include_custom_sort: bool,
        precise_mv: bool,
    ) -> [bool; 4] {
        layout.initialize(num_vars);
        layout.set_variable_from_binding(
            compiled_data,
            &self.position_binding,
            ENiagaraMeshVFLayout::POSITION,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.velocity_binding,
            ENiagaraMeshVFLayout::VELOCITY,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.color_binding,
            ENiagaraMeshVFLayout::COLOR,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.scale_binding,
            ENiagaraMeshVFLayout::SCALE,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.mesh_orientation_binding,
            ENiagaraMeshVFLayout::ROTATION,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.material_random_binding,
            ENiagaraMeshVFLayout::MATERIAL_RANDOM,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.normalized_age_binding,
            ENiagaraMeshVFLayout::NORMALIZED_AGE,
        );
        if include_custom_sort {
            layout.set_variable_from_binding(
                compiled_data,
                &self.custom_sorting_binding,
                ENiagaraMeshVFLayout::CUSTOM_SORTING,
            );
        }
        layout.set_variable_from_binding(
            compiled_data,
            &self.sub_image_index_binding,
            ENiagaraMeshVFLayout::SUB_IMAGE,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.camera_offset_binding,
            ENiagaraMeshVFLayout::CAMERA_OFFSET,
        );
        let d0 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material_binding,
            ENiagaraMeshVFLayout::DYNAMIC_PARAM0,
        );
        let d1 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material1_binding,
            ENiagaraMeshVFLayout::DYNAMIC_PARAM1,
        );
        let d2 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material2_binding,
            ENiagaraMeshVFLayout::DYNAMIC_PARAM2,
        );
        let d3 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material3_binding,
            ENiagaraMeshVFLayout::DYNAMIC_PARAM3,
        );
        if precise_mv {
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_position_binding,
                ENiagaraMeshVFLayout::PREV_POSITION,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_scale_binding,
                ENiagaraMeshVFLayout::PREV_SCALE,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_mesh_orientation_binding,
                ENiagaraMeshVFLayout::PREV_ROTATION,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_camera_offset_binding,
                ENiagaraMeshVFLayout::PREV_CAMERA_OFFSET,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_velocity_binding,
                ENiagaraMeshVFLayout::PREV_VELOCITY,
            );
        }
        [d0, d1, d2, d3]
    }
}
