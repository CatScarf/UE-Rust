#[path = "../Private/DumpGPU.rs"]
pub mod dump_gpu;
#[path = "HZB.rs"]
pub mod hzb;
#[path = "RenderTransform.rs"]
mod transform;
pub use transform::FCompressedTransform;
#[path = "PackedVector.rs"]
mod packed;
pub use packed::FFloat3Packed;
#[path = "GlobalShader.rs"]
pub mod global;
#[path = "ShaderCore.rs"]
pub mod shader;
#[path = "VertexFactory.rs"]
pub mod vertex;
#[derive(Default)]
pub struct FShaderParameters {
    data: Vec<u8>,
    revision: std::sync::OnceLock<std::sync::Arc<()>>,
}

impl FShaderParameters {
    /// Write one 16-byte vector in GPU storage-buffer order.
    pub fn push(&mut self, xyz: [f32; 3], w: f32) {
        self.revision.take();
        for n in xyz.into_iter().chain([w]) {
            self.data.extend_from_slice(&n.to_le_bytes());
        }
    }

    /// Identify a completed block until the next write, even if its allocation is recycled.
    pub fn revision(&self) -> std::sync::Weak<()> {
        std::sync::Arc::downgrade(self.revision.get_or_init(|| std::sync::Arc::new(())))
    }

    /// Keep integer traversal addresses exact above the float mantissa limit.
    pub fn push_geometry(&mut self, first: u32, count: u32, stride: u32, edges: bool) {
        self.revision.take();
        self.data.extend_from_slice(&first.to_le_bytes());
        self.data.extend_from_slice(&count.to_le_bytes());
        self.data.extend_from_slice(&(stride as f32).to_le_bytes());
        self.data.extend_from_slice(&f32::from(edges).to_le_bytes());
    }

    /// Store a signed FPackedNormal beside a position or triangle edge without a float conversion.
    pub fn push_vertex(&mut self, xyz: [f32; 3], normal: [f32; 3]) {
        self.revision.take();
        for n in xyz {
            self.data.extend_from_slice(&n.to_le_bytes());
        }
        let packed = normal.map(|v| (v.mul_add(127., 0.5).floor().clamp(-128., 127.) as i8) as u8);
        self.data.extend_from_slice(&packed);
        self.data.push(127);
    }

    /// Append previously packed shader rows without decoding their bit patterns.
    pub fn append_rows(&mut self, other: &Self) {
        self.revision.take();
        self.data.extend_from_slice(other.bytes());
    }

    /// Append material float4 rows without converting the packed texels through arithmetic.
    pub fn append_vectors(&mut self, rows: &[[f32; 4]]) {
        self.revision.take();
        let offset = self.data.len();
        self.data.resize(offset + std::mem::size_of_val(rows), 0);
        let (dest, _) = self.data[offset..].as_chunks_mut::<4>();
        for (bytes, word) in dest.iter_mut().zip(rows.as_flattened()) {
            *bytes = word.to_le_bytes();
        }
    }

    /// Rewind the upload after the previous submission releases the byte slice.
    pub fn reset(&mut self) {
        self.revision.take();
        self.data.clear();
    }

    /// Expose the contiguous upload without transmuting Rust types.
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }
}
