pub struct FVertexFactory {
    pub positions: [[f32; 2]; 3],
}

impl FVertexFactory {
    /// Cover the viewport with one clip-space triangle without a diagonal seam.
    pub fn fullscreen() -> Self {
        Self {
            positions: [[-1., -1.], [3., -1.], [-1., 3.]],
        }
    }

    /// Encode the position stream as root constants for the vertex stage.
    pub fn constants(&self) -> [u32; 6] {
        std::array::from_fn(|i| self.positions[i / 2][i % 2].to_bits())
    }
}
