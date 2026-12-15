use ue_core::transform::FVector;

/// Result data returned from a simulation particle sweep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSimSweepParticleHit {
    pub hit_particle: Option<usize>,
    pub hit_shape: Option<usize>,
    pub hit_geometry: Option<usize>,
    pub hit_position: FVector,
    pub hit_normal: FVector,
    pub hit_face_normal: FVector,
    pub hit_distance: f64,
    pub hit_toi: f64,
    pub hit_face_index: i32,
}

impl Default for FSimSweepParticleHit {
    /// Construct an unmatched sweep hit.
    fn default() -> Self {
        Self {
            hit_particle: None,
            hit_shape: None,
            hit_geometry: None,
            hit_position: [0.; 3],
            hit_normal: [0.; 3],
            hit_face_normal: [0.; 3],
            hit_distance: 0.,
            hit_toi: 0.,
            hit_face_index: -1,
        }
    }
}

impl FSimSweepParticleHit {
    /// Construct an unmatched sweep hit.
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all hit state.
    pub fn init(&mut self) {
        *self = Self::default();
    }

    /// Report whether a particle was hit.
    pub fn is_hit(&self) -> bool {
        self.hit_particle.is_some()
    }
}
