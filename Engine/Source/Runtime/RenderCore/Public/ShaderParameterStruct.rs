#[path = "GlobalShader.rs"]
pub mod global;
#[path = "ShaderCore.rs"]
pub mod shader;
#[path = "VertexFactory.rs"]
pub mod vertex;
#[derive(Default)]
pub struct FShaderParameters {
    data: Vec<u8>,
}

impl FShaderParameters {
    /// Write one 16-byte vector in GPU storage-buffer order.
    pub fn push(&mut self, xyz: [f32; 3], w: f32) {
        for n in xyz.into_iter().chain([w]) {
            self.data.extend_from_slice(&n.to_le_bytes());
        }
    }

    /// Expose the contiguous upload without transmuting Rust types.
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
}
