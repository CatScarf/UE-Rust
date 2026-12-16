use crate::niagara_stateless_noise_lut::FNoiseLUT;
use std::f32::consts::{PI, TAU};

/// Default CVar `fx.NiagaraStateless.SolveVelocities.Noise.FrequencyNormalize`.
pub const DEFAULT_FREQUENCY_NORMALIZE: f32 = 50.0;
/// Default CVar `fx.NiagaraStateless.SolveVelocities.Noise.FrequencyLUTNormalize`.
pub const DEFAULT_FREQUENCY_LUT_NORMALIZE: f32 = 0.1;
/// UE `UE_KINDA_SMALL_NUMBER` constant.
const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

/// Shader/simulation parameter block matching `NiagaraStateless::FSolveVelocitiesAndForcesModule_ShaderParameters`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSolveVelocitiesAndForcesParameters {
    pub mass_scale: f32,
    pub mass_bias: f32,
    pub drag_scale: f32,
    pub drag_bias: f32,
    pub velocity_scale: [f32; 3],
    pub velocity_bias: [f32; 3],
    pub wind_scale: [f32; 3],
    pub wind_bias: [f32; 3],
    pub acceleration_scale: [f32; 3],
    pub acceleration_bias: [f32; 3],
    pub gravity_scale: [f32; 3],
    pub gravity_bias: [f32; 3],
    pub owner_velocity_scale: [f32; 3],
    pub owner_acceleration_scale: [f32; 3],
    pub cone_velocity_enabled: bool,
    pub cone_quat: [f32; 4],
    pub cone_angle_scale: f32,
    pub cone_angle_bias: f32,
    pub cone_velocity_scale: f32,
    pub cone_velocity_bias: f32,
    pub cone_velocity_falloff: f32,
    pub point_velocity_enabled: bool,
    pub point_origin: [f32; 3],
    pub point_velocity_scale: f32,
    pub point_velocity_bias: f32,
    pub noise_enabled: bool,
    pub noise_strength: f32,
    pub noise_frequency: f32,
    pub noise_field_offset_scale: [f32; 3],
    pub noise_field_offset_bias: [f32; 3],
    pub noise_lut_normalize: f32,
    pub noise_lut_row_mask: u32,
    pub noise_lut_row_width: u32,
}

impl Default for FSolveVelocitiesAndForcesParameters {
    /// Construct neutral parameters with mass=1, drag=0, and unit owner scale.
    fn default() -> Self {
        let lut = FNoiseLUT::get_global_lut();
        Self {
            mass_scale: 0.0,
            mass_bias: 1.0,
            drag_scale: 0.0,
            drag_bias: 0.0,
            velocity_scale: [0.0; 3],
            velocity_bias: [0.0; 3],
            wind_scale: [0.0; 3],
            wind_bias: [0.0; 3],
            acceleration_scale: [0.0; 3],
            acceleration_bias: [0.0; 3],
            gravity_scale: [0.0; 3],
            gravity_bias: [0.0; 3],
            owner_velocity_scale: [1.0, 1.0, 1.0],
            owner_acceleration_scale: [1.0, 1.0, 1.0],
            cone_velocity_enabled: false,
            cone_quat: [0.0, 0.0, 0.0, 1.0],
            cone_angle_scale: 0.0,
            cone_angle_bias: 0.0,
            cone_velocity_scale: 0.0,
            cone_velocity_bias: 0.0,
            cone_velocity_falloff: 0.0,
            point_velocity_enabled: false,
            point_origin: [0.0; 3],
            point_velocity_scale: 0.0,
            point_velocity_bias: 0.0,
            noise_enabled: false,
            noise_strength: 0.0,
            noise_frequency: 1.0 / DEFAULT_FREQUENCY_NORMALIZE,
            noise_field_offset_scale: [0.0; 3],
            noise_field_offset_bias: [0.0; 3],
            noise_lut_normalize: (1.0 / DEFAULT_FREQUENCY_NORMALIZE)
                * DEFAULT_FREQUENCY_LUT_NORMALIZE,
            noise_lut_row_mask: lut.get_num_rows().saturating_sub(1),
            noise_lut_row_width: lut.get_row_width(),
        }
    }
}

/// Output kinematics computed for one stateless particle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FSolvedParticleKinematics {
    pub position: [f32; 3],
    pub previous_position: [f32; 3],
    pub velocity: [f32; 3],
    pub previous_velocity: [f32; 3],
}

/// Analytically integrate displacement under linear drag, wind, and constant acceleration matching `IntegratePosition`.
pub fn integrate_position(
    age: f32,
    drag: f32,
    velocity: [f32; 3],
    wind: [f32; 3],
    acceleration: [f32; 3],
) -> [f32; 3] {
    if drag > KINDA_SMALL_NUMBER {
        let inv_drag = 1.0 / drag;
        let lambda_age = (1.0 - (-(age * drag)).exp()) * inv_drag;
        let mut out = [0.0f32; 3];
        for c in 0..3 {
            let terminal = acceleration[c] * inv_drag + wind[c];
            let int_vel = velocity[c] - terminal;
            out[c] = int_vel * lambda_age + terminal * age;
        }
        return out;
    }
    let half_t2 = 0.5 * age * age;
    [
        age * (velocity[0] + wind[0]) + half_t2 * acceleration[0],
        age * (velocity[1] + wind[1]) + half_t2 * acceleration[1],
        age * (velocity[2] + wind[2]) + half_t2 * acceleration[2],
    ]
}

/// Evaluate bilinear curl-noise LUT displacement matching `EvaluateNoise`.
pub fn evaluate_noise(
    noise_lut: &[[f32; 3]],
    params: &FSolveVelocitiesAndForcesParameters,
    lifetime: f32,
    normalized_age: f32,
    noise_field_offset: [f32; 3],
    position: &mut [f32; 3],
) {
    if noise_lut.is_empty() || params.noise_lut_row_width < 2 {
        return;
    }
    let sample_pos = [
        (position[0] + noise_field_offset[0]) * params.noise_frequency,
        (position[1] + noise_field_offset[1]) * params.noise_frequency,
        (position[2] + noise_field_offset[2]) * params.noise_frequency,
    ];
    let f_row = sample_pos[0].abs() * (1.0 / 8.0)
        + sample_pos[1].abs() * (2.0 / 8.0)
        + sample_pos[2].abs() * (5.0 / 8.0);
    let row_a = (f_row.abs().floor() as u32) & params.noise_lut_row_mask;
    let row_b = (row_a + 1) & params.noise_lut_row_mask;

    let total_distance = lifetime * params.noise_strength;
    let max_col = (params.noise_lut_row_width - 1) as f32;
    let end_column = (total_distance * params.noise_lut_normalize).clamp(1.0, max_col);

    let f_col = normalized_age * end_column;
    let col_a = (f_col.floor().max(0.0) as u32).min(params.noise_lut_row_width - 1);
    let col_b = (col_a + 1).min(params.noise_lut_row_width - 1);

    let w = params.noise_lut_row_width as usize;
    let v_a0 = noise_lut
        .get(row_a as usize * w + col_a as usize)
        .copied()
        .unwrap_or([0.0; 3]);
    let v_a1 = noise_lut
        .get(row_b as usize * w + col_a as usize)
        .copied()
        .unwrap_or([0.0; 3]);
    let v_b0 = noise_lut
        .get(row_a as usize * w + col_b as usize)
        .copied()
        .unwrap_or([0.0; 3]);
    let v_b1 = noise_lut
        .get(row_b as usize * w + col_b as usize)
        .copied()
        .unwrap_or([0.0; 3]);

    let frac_row = f_row - f_row.floor();
    let frac_col = f_col - f_col.floor();
    let scale = total_distance / end_column;
    for c in 0..3 {
        let a = v_a0[c] + (v_a1[c] - v_a0[c]) * frac_row;
        let b = v_b0[c] + (v_b1[c] - v_b0[c]) * frac_row;
        position[c] += (a + (b - a) * frac_col) * scale;
    }
}

/// Stateless velocity and force solver matching `UNiagaraStatelessModule_SolveVelocitiesAndForces`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraStatelessModuleSolveVelocitiesAndForces {
    pub parameters: FSolveVelocitiesAndForcesParameters,
}

impl UNiagaraStatelessModuleSolveVelocitiesAndForces {
    /// Shader template path matching `GetShaderTemplatePath`.
    pub const SHADER_TEMPLATE_PATH: &'static str = "/Plugin/FX/Niagara/Private/Stateless/Modules/NiagaraStatelessModule_SolveVelocitiesAndForces.ush";

    /// Output variable names matching `GetOutputVariables`.
    pub const OUTPUT_VARIABLES: [&'static str; 4] = [
        "Particles.Position",
        "Particles.Velocity",
        "Particles.PreviousPosition",
        "Particles.PreviousVelocity",
    ];

    /// Configure cone half-angles from inner/outer full angles in degrees matching `SetShaderParameters`.
    pub fn set_cone_angles_degrees(&mut self, inner_deg: f32, outer_deg: f32) {
        self.parameters.cone_angle_scale = (outer_deg - inner_deg) * (PI / 360.0);
        self.parameters.cone_angle_bias = inner_deg * (PI / 360.0);
    }

    /// Configure curl-noise parameters using UE frequency normalization matching `SetShaderParameters`.
    pub fn configure_noise(&mut self, strength: f32, frequency: f32) {
        let lut = FNoiseLUT::get_global_lut();
        self.parameters.noise_enabled = true;
        self.parameters.noise_strength = strength;
        self.parameters.noise_frequency = frequency / DEFAULT_FREQUENCY_NORMALIZE;
        self.parameters.noise_lut_normalize =
            (frequency / DEFAULT_FREQUENCY_NORMALIZE) * DEFAULT_FREQUENCY_LUT_NORMALIZE;
        self.parameters.noise_lut_row_mask = lut.get_num_rows().saturating_sub(1);
        self.parameters.noise_lut_row_width = lut.get_row_width();
    }

    /// Simulate one stateless particle from deterministic `seed` and age/lifetime state matching `ParticleSimulate`.
    #[allow(clippy::too_many_arguments)]
    pub fn simulate_particle(
        &self,
        seed: u32,
        initial_position: [f32; 3],
        initial_prev_position: [f32; 3],
        lifetime: f32,
        age: f32,
        prev_age: f32,
        inv_delta_time: f32,
    ) -> FSolvedParticleKinematics {
        let p = &self.parameters;
        let mass = rand_scale_bias(seed, 0, p.mass_scale, p.mass_bias);
        let drag = rand_scale_bias(seed, 1, p.drag_scale, p.drag_bias);
        let mut init_vel = rand_scale_bias_vec3(seed, 2, p.velocity_scale, p.velocity_bias);
        let mut wind = rand_scale_bias_vec3(seed, 3, p.wind_scale, p.wind_bias);

        let mass_factor = 1.0 / mass.max(KINDA_SMALL_NUMBER);
        let acc_force = rand_scale_bias_vec3(seed, 4, p.acceleration_scale, p.acceleration_bias);
        let gravity = rand_scale_bias_vec3(seed, 41, p.gravity_scale, p.gravity_bias);
        let mut accel = [
            mass_factor * acc_force[0] + gravity[0],
            mass_factor * acc_force[1] + gravity[1],
            mass_factor * acc_force[2] + gravity[2],
        ];

        let mut pos = initial_position;
        let mut prev_pos = initial_prev_position;

        if p.cone_velocity_enabled {
            let cone_angle = rand_scale_bias(seed, 5, p.cone_angle_scale, p.cone_angle_bias);
            let cone_rot = rand_float(seed, 6) * TAU;
            let (sin_ang, cos_ang) = cone_angle.sin_cos();
            let (sin_rot, cos_rot) = cone_rot.sin_cos();
            let local_dir = [sin_rot * sin_ang, cos_rot * sin_ang, cos_ang];
            let mut vel_scale =
                rand_scale_bias(seed, 7, p.cone_velocity_scale, p.cone_velocity_bias);
            if p.cone_velocity_falloff > 0.0 {
                let pf = cos_ang.clamp(0.0, 1.0).powf(p.cone_velocity_falloff * 10.0);
                vel_scale *= 1.0 + (pf - 1.0) * p.cone_velocity_falloff;
            }
            let world_dir = rotate_vec_by_quat(p.cone_quat, local_dir);
            for c in 0..3 {
                init_vel[c] += world_dir[c] * vel_scale;
            }
        }

        if p.point_velocity_enabled {
            let fallback = rand_unit_vec3(seed, 8);
            let delta = [
                pos[0] - p.point_origin[0],
                pos[1] - p.point_origin[1],
                pos[2] - p.point_origin[2],
            ];
            let dir = safe_normalize(delta, fallback);
            let vel_scale = rand_scale_bias(seed, 9, p.point_velocity_scale, p.point_velocity_bias);
            for c in 0..3 {
                init_vel[c] += dir[c] * vel_scale;
            }
        }

        if p.noise_enabled {
            let lut = FNoiseLUT::get_global_lut().get_cpu_data();
            let norm_age = if lifetime > KINDA_SMALL_NUMBER {
                age / lifetime
            } else {
                0.0
            };
            let prev_norm_age = if lifetime > KINDA_SMALL_NUMBER {
                prev_age / lifetime
            } else {
                0.0
            };
            let offset = rand_scale_bias_vec3(
                seed,
                10,
                p.noise_field_offset_scale,
                p.noise_field_offset_bias,
            );
            evaluate_noise(lut, p, lifetime, norm_age, offset, &mut pos);
            evaluate_noise(lut, p, lifetime, prev_norm_age, offset, &mut prev_pos);
        }

        for c in 0..3 {
            init_vel[c] *= p.owner_velocity_scale[c];
            wind[c] *= p.owner_acceleration_scale[c];
            accel[c] *= p.owner_acceleration_scale[c];
        }

        let disp = integrate_position(age.max(KINDA_SMALL_NUMBER), drag, init_vel, wind, accel);
        let prev_disp = integrate_position(prev_age, drag, init_vel, wind, accel);
        for c in 0..3 {
            pos[c] += disp[c];
            prev_pos[c] += prev_disp[c];
        }
        let vel = [
            (pos[0] - prev_pos[0]) * inv_delta_time,
            (pos[1] - prev_pos[1]) * inv_delta_time,
            (pos[2] - prev_pos[2]) * inv_delta_time,
        ];
        FSolvedParticleKinematics {
            position: pos,
            previous_position: prev_pos,
            velocity: vel,
            previous_velocity: vel,
        }
    }
}

/// Deterministic stateless PRNG float in `[0, 1)` keyed by `(seed, stream)`.
fn rand_float(seed: u32, stream: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9) ^ stream.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Deterministic scalar `rand * scale + bias`.
fn rand_scale_bias(seed: u32, stream: u32, scale: f32, bias: f32) -> f32 {
    rand_float(seed, stream) * scale + bias
}

/// Deterministic per-component 3D `rand * scale + bias`.
fn rand_scale_bias_vec3(seed: u32, stream: u32, scale: [f32; 3], bias: [f32; 3]) -> [f32; 3] {
    [
        rand_float(seed, stream.wrapping_mul(3)) * scale[0] + bias[0],
        rand_float(seed, stream.wrapping_mul(3).wrapping_add(1)) * scale[1] + bias[1],
        rand_float(seed, stream.wrapping_mul(3).wrapping_add(2)) * scale[2] + bias[2],
    ]
}

/// Deterministic unit 3D vector for point velocity fallback.
fn rand_unit_vec3(seed: u32, stream: u32) -> [f32; 3] {
    let z = rand_float(seed, stream * 2) * 2.0 - 1.0;
    let phi = rand_float(seed, stream * 2 + 1) * TAU;
    let r = (1.0 - z * z).max(0.0).sqrt();
    [r * phi.cos(), r * phi.sin(), z]
}

/// Normalize `v`, falling back to `fallback` when length squared is tiny.
fn safe_normalize(v: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > 1.0e-8 {
        let inv = 1.0 / len_sq.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        fallback
    }
}

/// Rotate vector `v` by unit quaternion `q = [x, y, z, w]`.
fn rotate_vec_by_quat(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let tx = 2.0 * (q[1] * v[2] - q[2] * v[1]);
    let ty = 2.0 * (q[2] * v[0] - q[0] * v[2]);
    let tz = 2.0 * (q[0] * v[1] - q[1] * v[0]);
    [
        v[0] + q[3] * tx + (q[1] * tz - q[2] * ty),
        v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
        v[2] + q[3] * tz + (q[0] * ty - q[1] * tx),
    ]
}
