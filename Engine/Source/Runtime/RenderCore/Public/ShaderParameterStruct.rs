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

    /// Store a signed FPackedNormal beside a position or triangle edge without a float conversion.
    pub fn push_vertex(&mut self, xyz: [f32; 3], normal: [f32; 3]) {
        for n in xyz {
            self.data.extend_from_slice(&n.to_le_bytes());
        }
        let packed = normal.map(|v| (v.mul_add(127., 0.5).floor().clamp(-128., 127.) as i8) as u8);
        self.data.extend_from_slice(&packed);
        self.data.push(127);
    }

    /// Append previously packed shader rows without decoding their bit patterns.
    pub fn append_rows(&mut self, other: &Self) {
        self.data.extend_from_slice(other.bytes());
    }

    /// Append material float4 rows without converting the packed texels through arithmetic.
    pub fn append_vectors(&mut self, rows: &[[f32; 4]]) {
        let offset = self.data.len();
        self.data.resize(offset + std::mem::size_of_val(rows), 0);
        let (dest, _) = self.data[offset..].as_chunks_mut::<4>();
        for (bytes, word) in dest.iter_mut().zip(rows.as_flattened()) {
            *bytes = word.to_le_bytes();
        }
    }

    /// Rewind the upload after the previous submission releases the byte slice.
    pub fn reset(&mut self) {
        self.data.clear();
    }

    /// Expose the contiguous upload without transmuting Rust types.
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
}
