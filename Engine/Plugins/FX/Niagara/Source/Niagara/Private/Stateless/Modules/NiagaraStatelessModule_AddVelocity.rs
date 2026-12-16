use crate::niagara_stateless_common::ENiagaraCoordinateSpace;
use crate::niagara_stateless_draw_debug_context::FNiagaraStatelessDrawDebugContext;
use ue_core::transform::FQuat;

/// Velocity emission mode matching UE `ENSM_VelocityType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENSMVelocityType {
    #[default]
    Linear,
    FromPoint,
    InCone,
}

/// Cone orientation specification matching UE `ENSM_ConeRotationType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENSMConeRotationType {
    #[default]
    Rotation,
    Direction,
}

/// Transient physics velocity accumulator matching `NiagaraStateless::FPhysicsBuildData` velocity fields.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FStatelessPhysicsVelocityBuildData {
    pub linear_velocity_space: ENiagaraCoordinateSpace,
    pub linear_velocity_min: [f32; 3],
    pub linear_velocity_max: [f32; 3],
    pub linear_velocity_scale: [f32; 2],
    pub has_point_velocity: bool,
    pub point_space: ENiagaraCoordinateSpace,
    pub point_velocity_range: [f32; 2],
    pub point_velocity_scale: [f32; 2],
    pub point_origin: [f32; 3],
    pub has_cone_velocity: bool,
    pub cone_space: ENiagaraCoordinateSpace,
    pub use_cone_rotator: bool,
    pub cone_rotator_deg: [f32; 3],
    pub cone_direction: [f32; 3],
    pub cone_velocity_range: [f32; 2],
    pub cone_velocity_scale: [f32; 2],
    pub cone_outer_angle: f32,
    pub cone_inner_angle: f32,
    pub cone_velocity_falloff: f32,
}

/// Stateless initial velocity module matching UE `UNiagaraStatelessModule_AddVelocity`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleAddVelocity {
    pub enabled: bool,
    pub velocity_type: ENSMVelocityType,
    pub coordinate_space: ENiagaraCoordinateSpace,
    pub linear_velocity_min: [f32; 3],
    pub linear_velocity_max: [f32; 3],
    pub linear_velocity_scale: [f32; 2],
    pub point_velocity_range: [f32; 2],
    pub point_velocity_scale: [f32; 2],
    pub point_origin: [f32; 3],
    pub cone_rotation_type: ENSMConeRotationType,
    pub cone_rotation_deg: [f32; 3],
    pub cone_direction: [f32; 3],
    pub cone_velocity_range: [f32; 2],
    pub cone_velocity_scale: [f32; 2],
    pub cone_angle: f32,
    pub inner_cone: f32,
    pub speed_falloff_enabled: bool,
    pub speed_falloff_from_cone_axis: f32,
}

impl Default for UNiagaraStatelessModuleAddVelocity {
    /// Construct a default linear AddVelocity module.
    fn default() -> Self {
        Self {
            enabled: true,
            velocity_type: ENSMVelocityType::Linear,
            coordinate_space: ENiagaraCoordinateSpace::Simulation,
            linear_velocity_min: [0.0; 3],
            linear_velocity_max: [0.0; 3],
            linear_velocity_scale: [1.0, 1.0],
            point_velocity_range: [0.0, 0.0],
            point_velocity_scale: [1.0, 1.0],
            point_origin: [0.0; 3],
            cone_rotation_type: ENSMConeRotationType::Rotation,
            cone_rotation_deg: [0.0; 3],
            cone_direction: [0.0, 0.0, 1.0],
            cone_velocity_range: [0.0, 0.0],
            cone_velocity_scale: [1.0, 1.0],
            cone_angle: 45.0,
            inner_cone: 0.0,
            speed_falloff_enabled: false,
            speed_falloff_from_cone_axis: 0.0,
        }
    }
}

impl UNiagaraStatelessModuleAddVelocity {
    /// Populate `physics_data` matching `UNiagaraStatelessModule_AddVelocity::BuildEmitterData`.
    pub fn build_emitter_data(
        &self,
        physics_data: &mut FStatelessPhysicsVelocityBuildData,
    ) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }
        match self.velocity_type {
            ENSMVelocityType::Linear => {
                physics_data.linear_velocity_space = self.coordinate_space;
                physics_data.linear_velocity_min = self.linear_velocity_min;
                physics_data.linear_velocity_max = self.linear_velocity_max;
                physics_data.linear_velocity_scale = self.linear_velocity_scale;
            }
            ENSMVelocityType::FromPoint => {
                if physics_data.has_point_velocity {
                    return Err("Only a single point velocity force is supported".to_string());
                }
                physics_data.has_point_velocity = true;
                physics_data.point_space = self.coordinate_space;
                physics_data.point_velocity_range = self.point_velocity_range;
                physics_data.point_velocity_scale = self.point_velocity_scale;
                physics_data.point_origin = self.point_origin;
            }
            ENSMVelocityType::InCone => {
                if physics_data.has_cone_velocity {
                    return Err("Only a single cone velocity force is supported".to_string());
                }
                physics_data.has_cone_velocity = true;
                physics_data.cone_space = self.coordinate_space;
                physics_data.use_cone_rotator =
                    self.cone_rotation_type == ENSMConeRotationType::Rotation;
                physics_data.cone_rotator_deg = if physics_data.use_cone_rotator {
                    self.cone_rotation_deg
                } else {
                    [0.0; 3]
                };
                physics_data.cone_direction = if !physics_data.use_cone_rotator {
                    self.cone_direction
                } else {
                    [0.0, 0.0, 1.0]
                };
                physics_data.cone_velocity_range = self.cone_velocity_range;
                physics_data.cone_velocity_scale = self.cone_velocity_scale;
                physics_data.cone_outer_angle = self.cone_angle;
                physics_data.cone_inner_angle = self.inner_cone;
                physics_data.cone_velocity_falloff = if self.speed_falloff_enabled {
                    self.speed_falloff_from_cone_axis.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
        }
        Ok(())
    }

    /// Emit wireframe debug velocity visuals into `ctx` matching `DrawDebug`.
    pub fn draw_debug(&self, ctx: &mut FNiagaraStatelessDrawDebugContext) {
        let world_origin = ctx.transform_position(self.coordinate_space, [0.0; 3]);
        let color = [255, 255, 255, 255];
        match self.velocity_type {
            ENSMVelocityType::Linear => {
                let min_dir = [
                    f64::from(self.linear_velocity_min[0] * self.linear_velocity_scale[0]),
                    f64::from(self.linear_velocity_min[1] * self.linear_velocity_scale[0]),
                    f64::from(self.linear_velocity_min[2] * self.linear_velocity_scale[0]),
                ];
                let max_dir = [
                    f64::from(self.linear_velocity_max[0] * self.linear_velocity_scale[1]),
                    f64::from(self.linear_velocity_max[1] * self.linear_velocity_scale[1]),
                    f64::from(self.linear_velocity_max[2] * self.linear_velocity_scale[1]),
                ];
                ctx.draw_arrow(world_origin, min_dir, color);
                let len_min =
                    (min_dir[0] * min_dir[0] + min_dir[1] * min_dir[1] + min_dir[2] * min_dir[2])
                        .sqrt();
                let len_max =
                    (max_dir[0] * max_dir[0] + max_dir[1] * max_dir[1] + max_dir[2] * max_dir[2])
                        .sqrt();
                if (len_min - len_max).abs() > 1.0e-4 {
                    ctx.draw_arrow(world_origin, max_dir, color);
                }
            }
            ENSMVelocityType::FromPoint => {
                let min_r = self.point_velocity_range[0] * self.point_velocity_scale[0];
                let max_r = self.point_velocity_range[1] * self.point_velocity_scale[1];
                let pt = ctx.transform_position(self.coordinate_space, self.point_origin);
                let id = FQuat([0.0, 0.0, 0.0, 1.0]);
                if min_r.abs() > 1.0e-4 {
                    ctx.draw_sphere(pt, id, [1.0; 3], min_r, 0x3F, color);
                }
                if (min_r - max_r).abs() > 1.0e-4 {
                    ctx.draw_sphere(pt, id, [1.0; 3], max_r, 0x3F, color);
                }
            }
            ENSMVelocityType::InCone => {
                let min_len = self.cone_velocity_range[0] * self.cone_velocity_scale[0];
                let dir = ctx.transform_vector_no_scale(self.coordinate_space, self.cone_direction);
                ctx.draw_arrow(
                    world_origin,
                    [
                        dir[0] * f64::from(min_len),
                        dir[1] * f64::from(min_len),
                        dir[2] * f64::from(min_len),
                    ],
                    color,
                );
            }
        }
    }
}
