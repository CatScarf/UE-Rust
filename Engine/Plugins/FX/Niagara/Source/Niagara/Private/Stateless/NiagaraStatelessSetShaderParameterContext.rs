/// Coordinate space for stateless shader parameter transforms (`ENiagaraCoordinateSpace`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraStatelessCoordSpace {
    #[default]
    Simulation,
    World,
    Local,
}

/// Vector3 range matching `FNiagaraStatelessRangeVector3` (`Min`, `Max`, `ParameterOffset`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraStatelessRangeVector3 {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub parameter_offset: i32,
}

impl FNiagaraStatelessRangeVector3 {
    /// Create a constant vector3 range with `ParameterOffset = INDEX_NONE (-1)`.
    pub fn constant(min: [f32; 3], max: [f32; 3]) -> Self {
        Self {
            min,
            max,
            parameter_offset: -1,
        }
    }

    /// Return `Max - Min` scale span matching `Range.GetScale()`.
    pub fn get_scale(&self) -> [f32; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

/// Space transform matrix/offset descriptor matching `FNiagaraStatelessSpaceTransforms`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FNiagaraStatelessSpaceTransforms {
    pub local_to_sim_scale: [f32; 3],
    pub local_to_sim_translation: [f32; 3],
    pub local_to_sim_euler_deg: [f32; 3],
    pub world_to_sim_scale: [f32; 3],
    pub world_to_sim_translation: [f32; 3],
    pub world_to_sim_euler_deg: [f32; 3],
}

impl Default for FNiagaraStatelessSpaceTransforms {
    /// Create identity local/world-to-simulation transforms.
    fn default() -> Self {
        Self {
            local_to_sim_scale: [1.0, 1.0, 1.0],
            local_to_sim_translation: [0.0, 0.0, 0.0],
            local_to_sim_euler_deg: [0.0, 0.0, 0.0],
            world_to_sim_scale: [1.0, 1.0, 1.0],
            world_to_sim_translation: [0.0, 0.0, 0.0],
            world_to_sim_euler_deg: [0.0, 0.0, 0.0],
        }
    }
}

impl FNiagaraStatelessSpaceTransforms {
    /// Transform direction vector with scale from `space` into simulation space (`TransformVector`).
    pub fn transform_vector(&self, space: ENiagaraStatelessCoordSpace, v: [f32; 3]) -> [f32; 3] {
        let s = match space {
            ENiagaraStatelessCoordSpace::Simulation => [1.0, 1.0, 1.0],
            ENiagaraStatelessCoordSpace::Local => self.local_to_sim_scale,
            ENiagaraStatelessCoordSpace::World => self.world_to_sim_scale,
        };
        [v[0] * s[0], v[1] * s[1], v[2] * s[2]]
    }

    /// Transform direction vector without scale matching `TransformVectorNoScale`.
    pub fn transform_vector_no_scale(
        &self,
        space: ENiagaraStatelessCoordSpace,
        v: [f32; 3],
    ) -> [f32; 3] {
        let _ = space;
        v
    }

    /// Transform position from `space` into simulation space (`TransformPosition`).
    pub fn transform_position(&self, space: ENiagaraStatelessCoordSpace, p: [f32; 3]) -> [f32; 3] {
        let scaled = self.transform_vector(space, p);
        let t = match space {
            ENiagaraStatelessCoordSpace::Simulation => [0.0, 0.0, 0.0],
            ENiagaraStatelessCoordSpace::Local => self.local_to_sim_translation,
            ENiagaraStatelessCoordSpace::World => self.world_to_sim_translation,
        };
        [scaled[0] + t[0], scaled[1] + t[1], scaled[2] + t[2]]
    }

    /// Transform Euler rotation degrees from `space` into simulation space (`TransformRotation`).
    pub fn transform_rotation_euler(
        &self,
        space: ENiagaraStatelessCoordSpace,
        euler_deg: [f32; 3],
    ) -> [f32; 3] {
        let off = match space {
            ENiagaraStatelessCoordSpace::Simulation => [0.0, 0.0, 0.0],
            ENiagaraStatelessCoordSpace::Local => self.local_to_sim_euler_deg,
            ENiagaraStatelessCoordSpace::World => self.world_to_sim_euler_deg,
        };
        [
            euler_deg[0] + off[0],
            euler_deg[1] + off[1],
            euler_deg[2] + off[2],
        ]
    }
}

/// Shader parameter struct member metadata validated by `ValidateIncludeStructType`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FStatelessShaderStructMember {
    pub name: String,
    pub offset: u32,
    pub is_included_struct: bool,
    pub struct_type_name: Option<String>,
    pub layout_hash: u64,
}

/// Stateless shader parameter packer matching UE `FNiagaraStatelessSetShaderParameterContext`.
#[derive(Clone, Debug, Default)]
pub struct FNiagaraStatelessSetShaderParameterContext {
    pub space_transforms: FNiagaraStatelessSpaceTransforms,
    pub renderer_parameter_data: Vec<u8>,
    pub built_data: Vec<u8>,
    pub shared_built_data: Vec<u8>,
    pub shared_built_data_offsets: Vec<(String, u32)>,
    pub shader_parameters: Vec<u8>,
    pub parameter_offset: usize,
    pub metadata_members: Vec<FStatelessShaderStructMember>,
}

impl FNiagaraStatelessSetShaderParameterContext {
    /// Read a little-endian `[f32; 3]` renderer parameter at `offset` or fall back to `default`.
    pub fn get_renderer_parameter_vec3(&self, offset: i32, default: [f32; 3]) -> [f32; 3] {
        if offset < 0 {
            return default;
        }
        let start = offset as usize;
        if start + 12 > self.renderer_parameter_data.len() {
            return default;
        }
        let b = &self.renderer_parameter_data[start..start + 12];
        let x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let y = f32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        let z = f32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        [x, y, z]
    }

    /// Transform a vector3 range into `(scale, bias)` (`TransformVectorRangeToScaleBias`).
    pub fn transform_vector_range_to_scale_bias(
        &self,
        range: &FNiagaraStatelessRangeVector3,
        source_space: ENiagaraStatelessCoordSpace,
    ) -> ([f32; 3], [f32; 3]) {
        if range.parameter_offset == -1 {
            let scale = self
                .space_transforms
                .transform_vector(source_space, range.get_scale());
            let bias = self
                .space_transforms
                .transform_vector(source_space, range.min);
            (scale, bias)
        } else {
            let v = self.get_renderer_parameter_vec3(range.parameter_offset, range.min);
            (
                [0.0, 0.0, 0.0],
                self.space_transforms.transform_vector(source_space, v),
            )
        }
    }

    /// Transform a vector3 range without scale (`TransformVectorNoScaleRangeToScaleBias`).
    pub fn transform_vector_no_scale_range_to_scale_bias(
        &self,
        range: &FNiagaraStatelessRangeVector3,
        source_space: ENiagaraStatelessCoordSpace,
    ) -> ([f32; 3], [f32; 3]) {
        if range.parameter_offset == -1 {
            let scale = self
                .space_transforms
                .transform_vector_no_scale(source_space, range.get_scale());
            let bias = self
                .space_transforms
                .transform_vector_no_scale(source_space, range.min);
            (scale, bias)
        } else {
            let v = self.get_renderer_parameter_vec3(range.parameter_offset, range.min);
            (
                [0.0, 0.0, 0.0],
                self.space_transforms
                    .transform_vector_no_scale(source_space, v),
            )
        }
    }

    /// Transform a position range into `(scale, bias)` (`TransformPositionRangeToScaleBias`).
    pub fn transform_position_range_to_scale_bias(
        &self,
        range: &FNiagaraStatelessRangeVector3,
        source_space: ENiagaraStatelessCoordSpace,
    ) -> ([f32; 3], [f32; 3]) {
        if range.parameter_offset == -1 {
            let scale = self
                .space_transforms
                .transform_vector(source_space, range.get_scale());
            let bias = self
                .space_transforms
                .transform_position(source_space, range.min);
            (scale, bias)
        } else {
            let v = self.get_renderer_parameter_vec3(range.parameter_offset, range.min);
            (
                [0.0, 0.0, 0.0],
                self.space_transforms.transform_position(source_space, v),
            )
        }
    }

    /// Transform a rotation range into `(scale, bias)` (`TransformRotationRangeToScaleBias`).
    pub fn transform_rotation_range_to_scale_bias(
        &self,
        range: &FNiagaraStatelessRangeVector3,
        source_space: ENiagaraStatelessCoordSpace,
    ) -> ([f32; 3], [f32; 3]) {
        let (scale, raw_bias) = if range.parameter_offset == -1 {
            (range.get_scale(), range.min)
        } else {
            (
                [0.0, 0.0, 0.0],
                self.get_renderer_parameter_vec3(range.parameter_offset, range.min),
            )
        };
        let bias = self
            .space_transforms
            .transform_rotation_euler(source_space, raw_bias);
        (scale, bias)
    }

    /// Resolve and transform a single position value (`TransformPositionRangeToValue`).
    pub fn transform_position_range_to_value(
        &self,
        range: &FNiagaraStatelessRangeVector3,
        source_space: ENiagaraStatelessCoordSpace,
    ) -> [f32; 3] {
        let v = self.get_renderer_parameter_vec3(range.parameter_offset, range.min);
        self.space_transforms.transform_position(source_space, v)
    }

    /// Validate that an included shader struct at `struct_offset` matches `expected_layout_hash`.
    pub fn validate_include_struct_type(
        &self,
        struct_offset: u32,
        expected_type_name: &str,
        expected_layout_hash: u64,
    ) -> Result<(), String> {
        for member in &self.metadata_members {
            if member.offset != struct_offset {
                continue;
            }
            if member.is_included_struct && member.layout_hash == expected_layout_hash {
                return Ok(());
            }
            let actual = member.struct_type_name.as_deref().unwrap_or("null");
            return Err(format!(
                "Shader parameter struct member ({}) at offset ({struct_offset}) is not of type ({expected_type_name}); actual ({actual})",
                member.name
            ));
        }
        Err(format!(
            "Failed to find shader parameter struct member type ({expected_type_name}) at offset ({struct_offset})"
        ))
    }
}
