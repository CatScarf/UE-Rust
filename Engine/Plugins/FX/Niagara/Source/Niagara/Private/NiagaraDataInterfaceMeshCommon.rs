use crate::vector_vm::FVectorVMRandomStream;

/// Coordinate on a mesh triangle with barycentric weights.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMeshTriCoordinate {
    pub tri: i32,
    pub bary_coord: [f32; 3],
}

impl Default for FMeshTriCoordinate {
    /// Create an invalid mesh triangle coordinate.
    fn default() -> Self {
        Self {
            tri: -1,
            bary_coord: [0.0; 3],
        }
    }
}

impl FMeshTriCoordinate {
    /// Create a mesh triangle coordinate from a triangle index and weights.
    pub fn new(tri: i32, bary_coord: [f32; 3]) -> Self {
        Self { tri, bary_coord }
    }
}

/// Generate a uniformly distributed random barycentric coordinate.
pub fn random_barycentric_coord(rg: &mut FVectorVMRandomStream) -> [f32; 3] {
    let r0 = rg.get_fraction();
    let r1 = rg.get_fraction();
    let sqrt0 = r0.sqrt();
    [1.0 - sqrt0, sqrt0 * (1.0 - r1), r1 * sqrt0]
}

/// Interpolate one scalar value using barycentric weights.
pub fn barycentric_interpolate_scalar(bary: [f32; 3], v0: f32, v1: f32, v2: f32) -> f32 {
    v0 * bary[0] + v1 * bary[1] + v2 * bary[2]
}

/// Interpolate an array of components using barycentric weights.
pub fn barycentric_interpolate<const N: usize>(
    bary: [f32; 3],
    v0: [f32; N],
    v1: [f32; N],
    v2: [f32; N],
) -> [f32; N] {
    let mut out = [0.0; N];
    for (index, value) in out.iter_mut().enumerate() {
        *value = v0[index] * bary[0] + v1[index] * bary[1] + v2[index] * bary[2];
    }
    out
}
