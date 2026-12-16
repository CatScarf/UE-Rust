use ue_core::transform::FQuat;

const KINDA_SMALL_NUMBER: f32 = 1.0e-4;

/// Initial mesh orientation mode matching UE `ENSMInitialMeshOrientationMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENSMInitialMeshOrientationMode {
    #[default]
    None,
    Random,
    OrientToAxis,
}

/// Resolved rotation scale/bias in turns matching `ResolveRotationScaleBias`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FInitialMeshOrientationScaleBias {
    pub rotation_scale_turns: [f32; 3],
    pub rotation_bias_turns: [f32; 3],
}

/// Stateless initial mesh orientation module matching UE `UNiagaraStatelessModule_InitialMeshOrientation`.
#[derive(Clone, Copy, Debug)]
pub struct UNiagaraStatelessModuleInitialMeshOrientation {
    pub enabled: bool,
    pub mode: ENSMInitialMeshOrientationMode,
    pub rotation_deg_min: [f32; 3],
    pub rotation_deg_max: [f32; 3],
    pub orientation_vector: [f32; 3],
    pub mesh_axis_to_orient: [f32; 3],
}

impl Default for UNiagaraStatelessModuleInitialMeshOrientation {
    /// Construct a default initial mesh orientation module.
    fn default() -> Self {
        Self {
            enabled: true,
            mode: ENSMInitialMeshOrientationMode::None,
            rotation_deg_min: [0.0; 3],
            rotation_deg_max: [0.0; 3],
            orientation_vector: [1.0, 0.0, 0.0],
            mesh_axis_to_orient: [1.0, 0.0, 0.0],
        }
    }
}

impl UNiagaraStatelessModuleInitialMeshOrientation {
    /// Resolve rotation scale and bias in normalized turns matching `ResolveRotationScaleBias`.
    pub fn resolve_rotation_scale_bias(&self) -> FInitialMeshOrientationScaleBias {
        if !self.enabled {
            return FInitialMeshOrientationScaleBias::default();
        }
        let (min_deg, max_deg) = match self.mode {
            ENSMInitialMeshOrientationMode::Random => ([0.0; 3], [360.0; 3]),
            ENSMInitialMeshOrientationMode::None | ENSMInitialMeshOrientationMode::OrientToAxis => {
                (self.rotation_deg_min, self.rotation_deg_max)
            }
        };
        let scale = [
            max_deg[0] - min_deg[0],
            max_deg[1] - min_deg[1],
            max_deg[2] - min_deg[2],
        ];
        let mut bias = min_deg;
        if self.mode == ENSMInitialMeshOrientationMode::OrientToAxis {
            let from = safe_normal(self.mesh_axis_to_orient, [1.0, 0.0, 0.0]);
            let to = safe_normal(self.orientation_vector, [1.0, 0.0, 0.0]);
            let q = find_between_unit_vectors(from, to);
            let [pitch, yaw, roll] = q.rotator();
            // UE maps (Roll, Pitch, Yaw) onto (X, Y, Z) of the shader rotator vector.
            bias[0] += roll as f32;
            bias[1] += pitch as f32;
            bias[2] += yaw as f32;
        }
        FInitialMeshOrientationScaleBias {
            rotation_scale_turns: [scale[0] / 360.0, scale[1] / 360.0, scale[2] / 360.0],
            rotation_bias_turns: [bias[0] / 360.0, bias[1] / 360.0, bias[2] / 360.0],
        }
    }

    /// Evaluate initial mesh quaternions for a batch of particles matching `ParticleSimulate`.
    pub fn simulate_particles(&self, random_triples: &[[f32; 3]]) -> Vec<FQuat> {
        let sb = self.resolve_rotation_scale_bias();
        random_triples
            .iter()
            .map(|r| {
                let roll = f64::from(
                    (sb.rotation_bias_turns[0] + r[0] * sb.rotation_scale_turns[0]) * 360.0,
                );
                let pitch = f64::from(
                    (sb.rotation_bias_turns[1] + r[1] * sb.rotation_scale_turns[1]) * 360.0,
                );
                let yaw = f64::from(
                    (sb.rotation_bias_turns[2] + r[2] * sb.rotation_scale_turns[2]) * 360.0,
                );
                FQuat::from_rotator([pitch, yaw, roll])
            })
            .collect()
    }

    /// Migrate legacy `RandomRotationRange_DEPRECATED` into `rotation_deg_max` matching `PostLoad`.
    pub fn post_load_migrate_v1(&mut self, random_rotation_range_deprecated: [f32; 3]) {
        for a in 0..3 {
            self.rotation_deg_max[a] += random_rotation_range_deprecated[a];
        }
    }
}

/// Normalize `v` or fall back to `default_axis` when near zero.
fn safe_normal(v: [f32; 3], default_axis: [f32; 3]) -> [f64; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq > KINDA_SMALL_NUMBER * KINDA_SMALL_NUMBER {
        let inv = 1.0 / f64::from(len_sq.sqrt());
        [
            f64::from(v[0]) * inv,
            f64::from(v[1]) * inv,
            f64::from(v[2]) * inv,
        ]
    } else {
        [
            f64::from(default_axis[0]),
            f64::from(default_axis[1]),
            f64::from(default_axis[2]),
        ]
    }
}

/// Shortest-arc quaternion mapping unit vector `a` to unit vector `b` matching `FQuat::FindBetweenVectors`.
fn find_between_unit_vectors(a: [f64; 3], b: [f64; 3]) -> FQuat {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    if dot > 0.999_999 {
        return FQuat([0.0, 0.0, 0.0, 1.0]);
    }
    if dot < -0.999_999 {
        let ortho = if a[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let cx = a[1] * ortho[2] - a[2] * ortho[1];
        let cy = a[2] * ortho[0] - a[0] * ortho[2];
        let cz = a[0] * ortho[1] - a[1] * ortho[0];
        let len = (cx * cx + cy * cy + cz * cz).sqrt().max(1.0e-8);
        return FQuat([cx / len, cy / len, cz / len, 0.0]);
    }
    let cx = a[1] * b[2] - a[2] * b[1];
    let cy = a[2] * b[0] - a[0] * b[2];
    let cz = a[0] * b[1] - a[1] * b[0];
    let w = 1.0 + dot;
    let len = (cx * cx + cy * cy + cz * cz + w * w).sqrt().max(1.0e-8);
    FQuat([cx / len, cy / len, cz / len, w / len])
}
