use crate::niagara_stateless_common::ENiagaraCoordinateSpace;
use crate::niagara_stateless_draw_debug_context::FNiagaraStatelessDrawDebugContext;
use ue_core::transform::FQuat;

/// Shader parameters packed by `UNiagaraStatelessModule_RotateAroundPoint::SetShaderParameters`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FRotateAroundPointShaderParams {
    pub rate_scale_rad: f32,
    pub rate_bias_rad: f32,
    pub radius_scale: f32,
    pub radius_bias: f32,
    pub initial_phase_scale: f32,
    pub initial_phase_bias: f32,
    pub center_scale: [f32; 3],
    pub center_bias: [f32; 3],
    pub rotation_axis_scale_turns: [f32; 3],
    pub rotation_axis_bias_turns: [f32; 3],
}

/// Stateless orbit rotation module matching UE `UNiagaraStatelessModule_RotateAroundPoint`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleRotateAroundPoint {
    pub enabled: bool,
    pub rate_deg_min: f32,
    pub rate_deg_max: f32,
    pub radius_min: f32,
    pub radius_max: f32,
    pub initial_phase_min: f32,
    pub initial_phase_max: f32,
    pub center_space: ENiagaraCoordinateSpace,
    pub center_min: [f32; 3],
    pub center_max: [f32; 3],
    pub rotation_space: ENiagaraCoordinateSpace,
    pub rotation_axis_deg_min: [f32; 3],
    pub rotation_axis_deg_max: [f32; 3],
}

impl Default for UNiagaraStatelessModuleRotateAroundPoint {
    /// Construct a default orbit module with 360 deg/s rate and 100 unit radius.
    fn default() -> Self {
        Self {
            enabled: true,
            rate_deg_min: 360.0,
            rate_deg_max: 360.0,
            radius_min: 100.0,
            radius_max: 100.0,
            initial_phase_min: 0.0,
            initial_phase_max: 0.0,
            center_space: ENiagaraCoordinateSpace::Simulation,
            center_min: [0.0; 3],
            center_max: [0.0; 3],
            rotation_space: ENiagaraCoordinateSpace::Simulation,
            rotation_axis_deg_min: [0.0; 3],
            rotation_axis_deg_max: [0.0; 3],
        }
    }
}

impl UNiagaraStatelessModuleRotateAroundPoint {
    /// Pack shader parameters converting rate to radians and axis to turns (`SetShaderParameters`).
    pub fn build_shader_parameters(&self) -> FRotateAroundPointShaderParams {
        FRotateAroundPointShaderParams {
            rate_scale_rad: (self.rate_deg_max - self.rate_deg_min).to_radians(),
            rate_bias_rad: self.rate_deg_min.to_radians(),
            radius_scale: self.radius_max - self.radius_min,
            radius_bias: self.radius_min,
            initial_phase_scale: self.initial_phase_max - self.initial_phase_min,
            initial_phase_bias: self.initial_phase_min,
            center_scale: [
                self.center_max[0] - self.center_min[0],
                self.center_max[1] - self.center_min[1],
                self.center_max[2] - self.center_min[2],
            ],
            center_bias: self.center_min,
            rotation_axis_scale_turns: [
                (self.rotation_axis_deg_max[0] - self.rotation_axis_deg_min[0]) / 360.0,
                (self.rotation_axis_deg_max[1] - self.rotation_axis_deg_min[1]) / 360.0,
                (self.rotation_axis_deg_max[2] - self.rotation_axis_deg_min[2]) / 360.0,
            ],
            rotation_axis_bias_turns: [
                self.rotation_axis_deg_min[0] / 360.0,
                self.rotation_axis_deg_min[1] / 360.0,
                self.rotation_axis_deg_min[2] / 360.0,
            ],
        }
    }

    /// Compute orbital offset matching `NSMRotateAroundPointPrivate::CalculatePosition`.
    pub fn calculate_position(
        age: f32,
        rotation_rate_rad: f32,
        rotation_radius: f32,
        initial_phase: f32,
        rotation: FQuat,
    ) -> [f32; 3] {
        let t = initial_phase + age * rotation_rate_rad;
        let offset = [
            f64::from(t.cos() * rotation_radius),
            f64::from(t.sin() * rotation_radius),
            0.0,
        ];
        let rotated = rotation.rotate(offset);
        [rotated[0] as f32, rotated[1] as f32, rotated[2] as f32]
    }

    /// Add orbital displacement to `positions` and `previous_positions` matching `ParticleSimulate`.
    pub fn simulate_particles(
        &self,
        normalized_ages: &[f32],
        previous_normalized_ages: &[f32],
        positions: &mut [[f32; 3]],
        previous_positions: &mut [[f32; 3]],
        rand_unit: f32,
    ) {
        if !self.enabled {
            return;
        }
        let p = self.build_shader_parameters();
        let r = rand_unit.clamp(0.0, 1.0);
        let rate = p.rate_bias_rad + r * p.rate_scale_rad;
        let radius = p.radius_bias + r * p.radius_scale;
        let phase = p.initial_phase_bias + r * p.initial_phase_scale;
        let center = [
            p.center_bias[0] + r * p.center_scale[0],
            p.center_bias[1] + r * p.center_scale[1],
            p.center_bias[2] + r * p.center_scale[2],
        ];
        let rot_deg = [
            f64::from((p.rotation_axis_bias_turns[0] + r * p.rotation_axis_scale_turns[0]) * 360.0),
            f64::from((p.rotation_axis_bias_turns[1] + r * p.rotation_axis_scale_turns[1]) * 360.0),
            f64::from((p.rotation_axis_bias_turns[2] + r * p.rotation_axis_scale_turns[2]) * 360.0),
        ];
        let quat = FQuat::from_rotator(rot_deg);

        let count = normalized_ages
            .len()
            .min(previous_normalized_ages.len())
            .min(positions.len())
            .min(previous_positions.len());
        for i in 0..count {
            let cur_off = Self::calculate_position(normalized_ages[i], rate, radius, phase, quat);
            let prev_off =
                Self::calculate_position(previous_normalized_ages[i], rate, radius, phase, quat);
            for a in 0..3 {
                positions[i][a] += center[a] + cur_off[a];
                previous_positions[i][a] += center[a] + prev_off[a];
            }
        }
    }

    /// Emit debug orbit ring into `draw_debug_context` matching `DrawDebug`.
    pub fn draw_debug(&self, ctx: &mut FNiagaraStatelessDrawDebugContext) {
        let rot = ctx.transform_rotation(
            self.rotation_space,
            FQuat::from_rotator([
                f64::from(self.rotation_axis_deg_min[0]),
                f64::from(self.rotation_axis_deg_min[1]),
                f64::from(self.rotation_axis_deg_min[2]),
            ]),
        );
        let avg_center = [
            (self.center_min[0] + self.center_max[0]) * 0.5,
            (self.center_min[1] + self.center_max[1]) * 0.5,
            (self.center_min[2] + self.center_max[2]) * 0.5,
        ];
        let world_pos = ctx.transform_position(self.center_space, avg_center);
        ctx.draw_ring(
            world_pos,
            rot,
            [1.0, 1.0, 1.0],
            self.radius_min,
            self.radius_max,
            0.0,
            [255, 255, 0, 255],
        );
    }
}
