use ue_core::transform::FVector;

/// Tetrahedral volume preservation constraint.
#[derive(Clone, Debug)]
pub struct FPBDVolumeConstraint {
    indices: [usize; 4],
    rest_volume: f64,
    particle_offset: usize,
    stiffness: f64,
}

impl FPBDVolumeConstraint {
    /// Construct a tetrahedral volume constraint with a rest volume.
    pub fn new(
        particle_offset: usize,
        indices: [usize; 4],
        rest_volume: f64,
        stiffness: f64,
    ) -> Result<Self, String> {
        if !rest_volume.is_finite() || !stiffness.is_finite() {
            return Err("Volume constraint inputs must be finite".into());
        }
        Ok(Self {
            indices,
            rest_volume,
            particle_offset,
            stiffness: stiffness.clamp(0., 1.),
        })
    }

    /// Replace the volume constraint stiffness fraction.
    pub fn set_properties(&mut self, stiffness: f64) -> Result<(), String> {
        if !stiffness.is_finite() {
            return Err("Volume constraint stiffness must be finite".into());
        }
        self.stiffness = stiffness.clamp(0., 1.);
        Ok(())
    }

    /// Return the current stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.stiffness
    }

    /// Return the constrained tetrahedral particle indices.
    pub fn get_indices(&self) -> [usize; 4] {
        self.indices
    }

    /// Return the rest volume.
    pub fn get_rest_volume(&self) -> f64 {
        self.rest_volume
    }

    /// Compute the signed tetrahedron volume from four points.
    fn tetra_volume(points: &[FVector; 4]) -> f64 {
        let a: FVector = std::array::from_fn(|axis| points[1][axis] - points[0][axis]);
        let b: FVector = std::array::from_fn(|axis| points[2][axis] - points[0][axis]);
        let c: FVector = std::array::from_fn(|axis| points[3][axis] - points[0][axis]);
        let cross = [
            b[1] * c[2] - b[2] * c[1],
            b[2] * c[0] - b[0] * c[2],
            b[0] * c[1] - b[1] * c[0],
        ];
        (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]) / 6.
    }

    /// Apply volume projections to positions using finite-difference gradients.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        if !dt.is_finite() || dt <= 0. {
            return Err(format!("Invalid volume constraint time step {dt}"));
        }
        let indices: [usize; 4] =
            std::array::from_fn(|slot| self.indices[slot] + self.particle_offset);
        if indices.iter().any(|&index| index >= positions.len())
            || indices.iter().any(|&index| index >= inverse_masses.len())
        {
            return Err("Volume constraint particle indices are out of range".into());
        }
        for _ in 0..iterations {
            let points = [
                positions[indices[0]],
                positions[indices[1]],
                positions[indices[2]],
                positions[indices[3]],
            ];
            let volume = Self::tetra_volume(&points);
            let error = volume - self.rest_volume;
            let mut gradients = [[0.; 3]; 4];
            let epsilon = 1e-6;
            for slot in 0..4 {
                for axis in 0..3 {
                    let mut plus = points;
                    let mut minus = points;
                    plus[slot][axis] += epsilon;
                    minus[slot][axis] -= epsilon;
                    gradients[slot][axis] =
                        (Self::tetra_volume(&plus) - Self::tetra_volume(&minus)) / (2. * epsilon);
                }
            }
            let denominator: f64 = (0..4)
                .map(|slot| {
                    inverse_masses[indices[slot]].max(0.)
                        * (gradients[slot][0] * gradients[slot][0]
                            + gradients[slot][1] * gradients[slot][1]
                            + gradients[slot][2] * gradients[slot][2])
                })
                .sum();
            if denominator <= 1e-18 {
                continue;
            }
            let scale = error * self.stiffness / denominator;
            for slot in 0..4 {
                for axis in 0..3 {
                    positions[indices[slot]][axis] -=
                        gradients[slot][axis] * scale * inverse_masses[indices[slot]].max(0.);
                }
            }
        }
        Ok(())
    }
}
