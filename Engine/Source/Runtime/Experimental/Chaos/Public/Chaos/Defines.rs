/// Convert megapascals into the solver unit of kilograms per centimeter second squared.
pub fn mega_pascal_to_kg_per_cm_s2(mega_pascals: f32) -> f32 {
    mega_pascals * 10000.
}

/// Material strength limits used by the cluster stress solver.
#[derive(Clone, Copy, Debug)]
pub struct FChaosPhysicsMaterialStrength {
    pub tensile_strength: f32,
    pub compression_strength: f32,
    pub shear_strength: f32,
}

impl Default for FChaosPhysicsMaterialStrength {
    /// Construct concrete-like default strengths on the solver scale.
    fn default() -> Self {
        Self {
            tensile_strength: mega_pascal_to_kg_per_cm_s2(2.),
            compression_strength: mega_pascal_to_kg_per_cm_s2(20.),
            shear_strength: mega_pascal_to_kg_per_cm_s2(6.),
        }
    }
}
