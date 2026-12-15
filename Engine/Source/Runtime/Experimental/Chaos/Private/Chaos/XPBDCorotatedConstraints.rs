use ue_core::transform::FVector;

use crate::blended_xpbd_corotated_constraints::FBlendedXPBDCorotatedTetrahedralConstraints;

/// Corotated tetrahedral XPBD constraints parameterized by mesh material values.
#[derive(Clone, Debug)]
pub struct FXPBDCorotatedTetrahedralConstraints {
    inner: FBlendedXPBDCorotatedTetrahedralConstraints,
    e_mesh: f64,
    nu_mesh: f64,
}

impl FXPBDCorotatedTetrahedralConstraints {
    /// Construct corotated constraints from tetrahedra and mesh material parameters.
    pub fn new(
        particle_offset: usize,
        particle_count: usize,
        constraints: Vec<[usize; 4]>,
        rest_positions: Vec<[FVector; 4]>,
        e_mesh: f64,
        nu_mesh: f64,
    ) -> Result<Self, String> {
        if !e_mesh.is_finite() || e_mesh <= 0. || !nu_mesh.is_finite() {
            return Err("Corotated material parameters must be finite and valid".into());
        }
        if !(-1. ..0.5).contains(&nu_mesh) {
            return Err(format!("Invalid Poisson ratio {nu_mesh}"));
        }
        let inner = FBlendedXPBDCorotatedTetrahedralConstraints::new(
            particle_offset,
            particle_count,
            constraints,
            rest_positions,
        )?;
        Ok(Self {
            inner,
            e_mesh,
            nu_mesh,
        })
    }

    /// Return the configured Young's modulus.
    pub fn get_e_mesh(&self) -> f64 {
        self.e_mesh
    }

    /// Return the configured Poisson ratio.
    pub fn get_nu_mesh(&self) -> f64 {
        self.nu_mesh
    }

    /// Borrow the tetrahedral constraints.
    pub fn get_constraints(&self) -> &[[usize; 4]] {
        self.inner.get_constraints()
    }

    /// Return the corotated stiffness fraction.
    pub fn get_stiffness(&self) -> f64 {
        self.inner.get_stiffness()
    }

    /// Replace the corotated stiffness fraction.
    pub fn set_properties(&mut self, stiffness: f64) -> Result<(), String> {
        self.inner.set_properties(stiffness, 1.)
    }

    /// Reset rest positions from the current particle positions.
    pub fn reset_rest_positions(&mut self, positions: &[FVector]) -> Result<(), String> {
        self.inner.reset_rest_positions(positions)
    }

    /// Apply corotated tetrahedral projections to the particle positions.
    pub fn apply(
        &self,
        positions: &mut [FVector],
        inverse_masses: &[f64],
        dt: f64,
        iterations: usize,
    ) -> Result<(), String> {
        self.inner.apply(positions, inverse_masses, dt, iterations)
    }
}
