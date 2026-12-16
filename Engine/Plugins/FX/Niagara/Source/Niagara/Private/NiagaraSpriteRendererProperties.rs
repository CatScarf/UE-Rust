use crate::compiled_data::{FNiagaraDataSetCompiledData, FNiagaraTypeLayoutInfo};
use crate::gpu_sort_info::ENiagaraSortMode;
use crate::renderer_properties as props;

/// How sprite quads orient around their tangent/alignment axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpriteAlignment {
    #[default]
    Unaligned = 0,
    VelocityAligned = 1,
    CustomAlignment = 2,
    Automatic = 3,
}

/// How sprite quads face the camera or world vectors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpriteFacingMode {
    #[default]
    FaceCamera = 0,
    FaceCameraPlane = 1,
    CustomFacingVector = 2,
    FaceCameraPosition = 3,
    FaceCameraDistanceBlend = 4,
    Automatic = 5,
}

/// Shading normal generation mode for sprite particles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpriteNormalsMode {
    #[default]
    CameraFacing = 0,
    Spherical = 1,
    Cylindrical = 2,
}

/// Sub-pixel coverage handling for small sprites.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraRendererPixelCoverageMode {
    #[default]
    Automatic = 0,
    Disabled = 1,
    Enabled = 2,
    EnabledRGBA = 3,
    EnabledRGB = 4,
    EnabledA = 5,
}

/// Sub-UV bounding polygon cutout mode matching `ENiagaraSpriteCutoutMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraSpriteCutoutMode {
    #[default]
    None = 0,
    Texture = 1,
    Material = 2,
    Custom = 3,
}

/// Vertex-factory attribute slot indices matching `ENiagaraSpriteVFLayout::Type`.
pub struct ENiagaraSpriteVFLayout;

impl ENiagaraSpriteVFLayout {
    pub const POSITION: usize = 0;
    pub const VELOCITY: usize = 1;
    pub const COLOR: usize = 2;
    pub const ROTATION: usize = 3;
    pub const SIZE: usize = 4;
    pub const FACING: usize = 5;
    pub const ALIGNMENT: usize = 6;
    pub const SUB_IMAGE: usize = 7;
    pub const CAMERA_OFFSET: usize = 8;
    pub const UV_SCALE: usize = 9;
    pub const PIVOT_OFFSET: usize = 10;
    pub const NORMALIZED_AGE: usize = 11;
    pub const MATERIAL_RANDOM: usize = 12;
    pub const CUSTOM_SORTING: usize = 13;
    pub const MATERIAL_PARAM0: usize = 14;
    pub const MATERIAL_PARAM1: usize = 15;
    pub const MATERIAL_PARAM2: usize = 16;
    pub const MATERIAL_PARAM3: usize = 17;
    pub const NUM_DEFAULT: usize = 18;
    pub const PREV_POSITION: usize = 18;
    pub const PREV_VELOCITY: usize = 19;
    pub const PREV_ROTATION: usize = 20;
    pub const PREV_SIZE: usize = 21;
    pub const PREV_FACING: usize = 22;
    pub const PREV_ALIGNMENT: usize = 23;
    pub const PREV_CAMERA_OFFSET: usize = 24;
    pub const PREV_PIVOT_OFFSET: usize = 25;
    pub const NUM_MAX: usize = 26;
}

/// Sprite renderer configuration matching `UNiagaraSpriteRendererProperties`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraSpriteRendererProperties {
    pub sort_order_hint: i32,
    pub motion_vector_setting: props::ENiagaraRendererMotionVectorSetting,
    pub b_is_enabled: bool,
    pub alignment: ENiagaraSpriteAlignment,
    pub facing_mode: ENiagaraSpriteFacingMode,
    pub sort_mode: ENiagaraSortMode,
    pub source_mode: props::ENiagaraRendererSourceDataMode,
    pub sort_precision: props::ENiagaraRendererSortPrecision,
    pub gpu_translucent_latency: props::ENiagaraRendererGpuTranslucentLatency,
    pub normals_mode: ENiagaraSpriteNormalsMode,
    pub normals_sphere_offset: [f32; 3],
    pub normals_cylinder_direction: [f32; 3],
    pub sub_image_size: [f32; 2],
    pub pivot_in_uv_space: [f32; 2],
    pub macro_uv_radius: f32,
    pub min_facing_camera_blend_distance: f32,
    pub max_facing_camera_blend_distance: f32,
    pub b_sub_image_blend: bool,
    pub b_remove_hmd_roll_in_vr: bool,
    pub b_sort_only_when_translucent: bool,
    pub b_enable_camera_distance_culling: bool,
    pub b_cast_shadows: bool,
    pub min_camera_distance: f32,
    pub max_camera_distance: f32,
    pub pixel_coverage_mode: ENiagaraRendererPixelCoverageMode,
    pub pixel_coverage_blend: f32,
    pub renderer_visibility: i32,
    pub cutout_mode: ENiagaraSpriteCutoutMode,
    pub cutout_custom_vertices: Vec<[f32; 2]>,
    pub material_param_valid_mask: u32,
    pub position_binding: props::FNiagaraVariableAttributeBinding,
    pub color_binding: props::FNiagaraVariableAttributeBinding,
    pub velocity_binding: props::FNiagaraVariableAttributeBinding,
    pub sprite_rotation_binding: props::FNiagaraVariableAttributeBinding,
    pub sprite_size_binding: props::FNiagaraVariableAttributeBinding,
    pub sprite_facing_binding: props::FNiagaraVariableAttributeBinding,
    pub sprite_alignment_binding: props::FNiagaraVariableAttributeBinding,
    pub sub_image_index_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material1_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material2_binding: props::FNiagaraVariableAttributeBinding,
    pub dynamic_material3_binding: props::FNiagaraVariableAttributeBinding,
    pub camera_offset_binding: props::FNiagaraVariableAttributeBinding,
    pub uv_scale_binding: props::FNiagaraVariableAttributeBinding,
    pub pivot_offset_binding: props::FNiagaraVariableAttributeBinding,
    pub material_random_binding: props::FNiagaraVariableAttributeBinding,
    pub custom_sorting_binding: props::FNiagaraVariableAttributeBinding,
    pub normalized_age_binding: props::FNiagaraVariableAttributeBinding,
    pub renderer_visibility_tag_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_position_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_velocity_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_sprite_rotation_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_sprite_size_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_sprite_facing_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_sprite_alignment_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_camera_offset_binding: props::FNiagaraVariableAttributeBinding,
    pub prev_pivot_offset_binding: props::FNiagaraVariableAttributeBinding,
    pub renderer_layout_with_custom_sort: props::FNiagaraRendererLayout,
    pub renderer_layout_without_custom_sort: props::FNiagaraRendererLayout,
}

impl Default for UNiagaraSpriteRendererProperties {
    /// Construct UE default sprite renderer properties and standard particle bindings.
    fn default() -> Self {
        let mut props = Self {
            sort_order_hint: 0,
            motion_vector_setting: props::ENiagaraRendererMotionVectorSetting::AutoDetect,
            b_is_enabled: true,
            alignment: ENiagaraSpriteAlignment::Unaligned,
            facing_mode: ENiagaraSpriteFacingMode::FaceCamera,
            sort_mode: ENiagaraSortMode::None,
            source_mode: props::ENiagaraRendererSourceDataMode::Particles,
            sort_precision: props::ENiagaraRendererSortPrecision::Default,
            gpu_translucent_latency: props::ENiagaraRendererGpuTranslucentLatency::ProjectDefault,
            normals_mode: ENiagaraSpriteNormalsMode::CameraFacing,
            normals_sphere_offset: [0.0, 0.0, 0.0],
            normals_cylinder_direction: [0.0, 0.0, 1.0],
            sub_image_size: [1.0, 1.0],
            pivot_in_uv_space: [0.5, 0.5],
            macro_uv_radius: 0.0,
            min_facing_camera_blend_distance: 0.0,
            max_facing_camera_blend_distance: 0.0,
            b_sub_image_blend: false,
            b_remove_hmd_roll_in_vr: false,
            b_sort_only_when_translucent: true,
            b_enable_camera_distance_culling: false,
            b_cast_shadows: true,
            min_camera_distance: 0.0,
            max_camera_distance: 1000.0,
            pixel_coverage_mode: ENiagaraRendererPixelCoverageMode::Automatic,
            pixel_coverage_blend: 1.0,
            renderer_visibility: 0,
            cutout_mode: ENiagaraSpriteCutoutMode::None,
            cutout_custom_vertices: Vec::new(),
            material_param_valid_mask: 0,
            position_binding: props::FNiagaraVariableAttributeBinding::default(),
            color_binding: props::FNiagaraVariableAttributeBinding::default(),
            velocity_binding: props::FNiagaraVariableAttributeBinding::default(),
            sprite_rotation_binding: props::FNiagaraVariableAttributeBinding::default(),
            sprite_size_binding: props::FNiagaraVariableAttributeBinding::default(),
            sprite_facing_binding: props::FNiagaraVariableAttributeBinding::default(),
            sprite_alignment_binding: props::FNiagaraVariableAttributeBinding::default(),
            sub_image_index_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material1_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material2_binding: props::FNiagaraVariableAttributeBinding::default(),
            dynamic_material3_binding: props::FNiagaraVariableAttributeBinding::default(),
            camera_offset_binding: props::FNiagaraVariableAttributeBinding::default(),
            uv_scale_binding: props::FNiagaraVariableAttributeBinding::default(),
            pivot_offset_binding: props::FNiagaraVariableAttributeBinding::default(),
            material_random_binding: props::FNiagaraVariableAttributeBinding::default(),
            custom_sorting_binding: props::FNiagaraVariableAttributeBinding::default(),
            normalized_age_binding: props::FNiagaraVariableAttributeBinding::default(),
            renderer_visibility_tag_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_position_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_velocity_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_sprite_rotation_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_sprite_size_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_sprite_facing_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_sprite_alignment_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_camera_offset_binding: props::FNiagaraVariableAttributeBinding::default(),
            prev_pivot_offset_binding: props::FNiagaraVariableAttributeBinding::default(),
            renderer_layout_with_custom_sort: props::FNiagaraRendererLayout::default(),
            renderer_layout_without_custom_sort: props::FNiagaraRendererLayout::default(),
        };
        props.init_bindings();
        props
    }
}

impl UNiagaraSpriteRendererProperties {
    /// Construct unit cutout octagon vertices matching `GetDefaultCutoutOctagon`.
    pub fn get_default_cutout_octagon() -> [[f32; 2]; 8] {
        let c = 1.0f32 / (2.0 + core::f32::consts::SQRT_2);
        [
            [0.0, c],
            [c, 0.0],
            [1.0 - c, 0.0],
            [1.0, c],
            [1.0, 1.0 - c],
            [1.0 - c, 1.0],
            [c, 1.0],
            [0.0, 1.0 - c],
        ]
    }

    /// Construct default full quad cutout UVs matching `GetDefaultCutoutQuad`.
    pub fn get_default_cutout_quad() -> [[f32; 2]; 4] {
        [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    }

    /// Return whether previous-frame motion vector attributes should be packed.
    pub fn needs_precise_motion_vectors(&self) -> bool {
        matches!(
            self.motion_vector_setting,
            props::ENiagaraRendererMotionVectorSetting::Precise
                | props::ENiagaraRendererMotionVectorSetting::AutoDetect
        )
    }

    /// Populate default particle bindings matching `UNiagaraSpriteRendererProperties::InitBindings`.
    pub fn init_bindings(&mut self) {
        let layout_f1 = layout_floats(1);
        let layout_f2 = layout_floats(2);
        let layout_f3 = layout_floats(3);
        let layout_f4 = layout_floats(4);
        let layout_i1 = layout_ints(1);

        self.position_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "Position", "Position", layout_f3,
        );
        self.color_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "Color",
            "LinearColor",
            layout_f4,
        );
        self.velocity_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Velocity", "Vector", layout_f3);
        self.sprite_rotation_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "SpriteRotation",
            "float",
            layout_f1,
        );
        self.sprite_size_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "SpriteSize",
            "Vector2D",
            layout_f2,
        );
        self.sprite_facing_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "SpriteFacing",
            "Vector",
            layout_f3,
        );
        self.sprite_alignment_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "SpriteAlignment",
            "Vector",
            layout_f3,
        );
        self.sub_image_index_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "SubImageIndex",
            "float",
            layout_f1,
        );
        self.dynamic_material_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter",
            "Vector4",
            layout_f4,
        );
        self.dynamic_material1_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter1",
            "Vector4",
            layout_f4,
        );
        self.dynamic_material2_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter2",
            "Vector4",
            layout_f4,
        );
        self.dynamic_material3_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "DynamicMaterialParameter3",
            "Vector4",
            layout_f4,
        );
        self.camera_offset_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "CameraOffset",
            "float",
            layout_f1,
        );
        self.uv_scale_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("UVScale", "Vector2D", layout_f2);
        self.pivot_offset_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "PivotOffset",
            "Vector2D",
            layout_f2,
        );
        self.material_random_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "MaterialRandom",
            "float",
            layout_f1,
        );
        self.normalized_age_binding = props::FNiagaraVariableAttributeBinding::new_particle(
            "NormalizedAge",
            "float",
            layout_f1,
        );
        self.renderer_visibility_tag_binding =
            props::FNiagaraVariableAttributeBinding::new_particle(
                "VisibilityTag",
                "int32",
                layout_i1,
            );
        self.custom_sorting_binding =
            props::FNiagaraVariableAttributeBinding::new_particle("Age", "float", layout_f1);
        self.set_previous_bindings(self.source_mode);
    }

    /// Derive previous-frame motion-vector bindings from the active attribute bindings.
    pub fn set_previous_bindings(&mut self, source_mode: props::ENiagaraRendererSourceDataMode) {
        self.prev_position_binding
            .set_as_previous_value(&self.position_binding, source_mode);
        self.prev_velocity_binding
            .set_as_previous_value(&self.velocity_binding, source_mode);
        self.prev_sprite_rotation_binding
            .set_as_previous_value(&self.sprite_rotation_binding, source_mode);
        self.prev_sprite_size_binding
            .set_as_previous_value(&self.sprite_size_binding, source_mode);
        self.prev_sprite_facing_binding
            .set_as_previous_value(&self.sprite_facing_binding, source_mode);
        self.prev_sprite_alignment_binding
            .set_as_previous_value(&self.sprite_alignment_binding, source_mode);
        self.prev_camera_offset_binding
            .set_as_previous_value(&self.camera_offset_binding, source_mode);
        self.prev_pivot_offset_binding
            .set_as_previous_value(&self.pivot_offset_binding, source_mode);
    }

    /// Rebuild both custom-sort and standard vertex-factory layouts from `compiled_data`.
    pub fn cache_from_compiled_data(
        &mut self,
        compiled_data: Option<&FNiagaraDataSetCompiledData>,
    ) {
        let precise_mv = self.needs_precise_motion_vectors();
        let num_vars = if precise_mv {
            ENiagaraSpriteVFLayout::NUM_MAX
        } else {
            ENiagaraSpriteVFLayout::NUM_DEFAULT
        };

        let mut with_sort = props::FNiagaraRendererLayout::default();
        self.populate_layout(&mut with_sort, compiled_data, num_vars, true, precise_mv);
        with_sort.finalize();
        self.renderer_layout_with_custom_sort = with_sort;

        let mut without_sort = props::FNiagaraRendererLayout::default();
        let masks = self.populate_layout(
            &mut without_sort,
            compiled_data,
            num_vars,
            false,
            precise_mv,
        );
        without_sort.finalize();
        self.renderer_layout_without_custom_sort = without_sort;

        self.material_param_valid_mask = props::get_dynamic_parameter_combined_channel_mask(
            masks[0].then_some(self.dynamic_material_binding.get_name()),
            masks[1].then_some(self.dynamic_material1_binding.get_name()),
            masks[2].then_some(self.dynamic_material2_binding.get_name()),
            masks[3].then_some(self.dynamic_material3_binding.get_name()),
        );
    }

    /// Populate one sprite VF layout and return dynamic-material validity flags.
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
            ENiagaraSpriteVFLayout::POSITION,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.velocity_binding,
            ENiagaraSpriteVFLayout::VELOCITY,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.color_binding,
            ENiagaraSpriteVFLayout::COLOR,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.sprite_rotation_binding,
            ENiagaraSpriteVFLayout::ROTATION,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.sprite_size_binding,
            ENiagaraSpriteVFLayout::SIZE,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.sprite_facing_binding,
            ENiagaraSpriteVFLayout::FACING,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.sprite_alignment_binding,
            ENiagaraSpriteVFLayout::ALIGNMENT,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.sub_image_index_binding,
            ENiagaraSpriteVFLayout::SUB_IMAGE,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.camera_offset_binding,
            ENiagaraSpriteVFLayout::CAMERA_OFFSET,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.uv_scale_binding,
            ENiagaraSpriteVFLayout::UV_SCALE,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.pivot_offset_binding,
            ENiagaraSpriteVFLayout::PIVOT_OFFSET,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.normalized_age_binding,
            ENiagaraSpriteVFLayout::NORMALIZED_AGE,
        );
        layout.set_variable_from_binding(
            compiled_data,
            &self.material_random_binding,
            ENiagaraSpriteVFLayout::MATERIAL_RANDOM,
        );
        if include_custom_sort {
            layout.set_variable_from_binding(
                compiled_data,
                &self.custom_sorting_binding,
                ENiagaraSpriteVFLayout::CUSTOM_SORTING,
            );
        }
        let d0 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material_binding,
            ENiagaraSpriteVFLayout::MATERIAL_PARAM0,
        );
        let d1 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material1_binding,
            ENiagaraSpriteVFLayout::MATERIAL_PARAM1,
        );
        let d2 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material2_binding,
            ENiagaraSpriteVFLayout::MATERIAL_PARAM2,
        );
        let d3 = layout.set_variable_from_binding(
            compiled_data,
            &self.dynamic_material3_binding,
            ENiagaraSpriteVFLayout::MATERIAL_PARAM3,
        );
        if precise_mv {
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_position_binding,
                ENiagaraSpriteVFLayout::PREV_POSITION,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_velocity_binding,
                ENiagaraSpriteVFLayout::PREV_VELOCITY,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_sprite_rotation_binding,
                ENiagaraSpriteVFLayout::PREV_ROTATION,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_sprite_size_binding,
                ENiagaraSpriteVFLayout::PREV_SIZE,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_sprite_facing_binding,
                ENiagaraSpriteVFLayout::PREV_FACING,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_sprite_alignment_binding,
                ENiagaraSpriteVFLayout::PREV_ALIGNMENT,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_camera_offset_binding,
                ENiagaraSpriteVFLayout::PREV_CAMERA_OFFSET,
            );
            layout.set_variable_from_binding(
                compiled_data,
                &self.prev_pivot_offset_binding,
                ENiagaraSpriteVFLayout::PREV_PIVOT_OFFSET,
            );
        }
        [d0, d1, d2, d3]
    }
}

fn layout_floats(n: u32) -> FNiagaraTypeLayoutInfo {
    FNiagaraTypeLayoutInfo {
        float_components: n,
        ..FNiagaraTypeLayoutInfo::default()
    }
}

fn layout_ints(n: u32) -> FNiagaraTypeLayoutInfo {
    FNiagaraTypeLayoutInfo {
        int32_components: n,
        ..FNiagaraTypeLayoutInfo::default()
    }
}
