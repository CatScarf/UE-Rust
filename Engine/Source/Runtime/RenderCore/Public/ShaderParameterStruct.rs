extern crate self as render_core;
pub use render_core_macros::FShaderParameters;
#[path = "RenderGraphAllocator.rs"]
pub mod render_graph_allocator;
#[path = "RenderGraphBuilder.rs"]
pub mod render_graph_builder;
#[path = "RenderGraphDefinitions.rs"]
pub mod render_graph_definitions;
#[path = "RenderGraphParameter.rs"]
pub mod render_graph_parameter;
#[path = "RenderGraphPass.rs"]
pub mod render_graph_pass;
#[path = "RenderGraphResources.rs"]
pub mod render_graph_resources;
#[path = "RenderGraphValidation.rs"]
pub mod render_graph_validation;

pub trait FShaderParameterStruct: bytemuck::Pod + bytemuck::Zeroable {
    /// Borrow the complete register block without allocating upload scratch.
    fn parameter_bytes(&self) -> &[u8] {
        bytemuck::bytes_of(self)
    }
}

#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, FShaderParameters)]
pub struct FShaderParameterRow {
    pub words: [u32; 4],
}

impl FShaderParameterRow {
    /// Convert each lane to GPU byte order without changing its bit representation.
    pub fn new(words: [u32; 4]) -> Self {
        Self {
            words: words.map(u32::to_le),
        }
    }
}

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
    /// Append a validated register block in one contiguous copy.
    pub fn append<T: FShaderParameterStruct>(&mut self, value: &T) {
        self.revision.take();
        self.data.extend_from_slice(value.parameter_bytes());
    }
    /// Write one 16-byte vector in GPU storage-buffer order.
    pub fn push(&mut self, xyz: [f32; 3], w: f32) {
        let [x, y, z] = xyz;
        self.append(&FShaderParameterRow::new([x, y, z, w].map(f32::to_bits)));
    }

    /// Identify a completed block until the next write, even if its allocation is recycled.
    pub fn revision(&self) -> std::sync::Weak<()> {
        std::sync::Arc::downgrade(self.revision.get_or_init(|| std::sync::Arc::new(())))
    }

    /// Keep integer traversal addresses exact above the float mantissa limit.
    pub fn push_geometry(&mut self, first: u32, count: u32, stride: u32, edges: bool) {
        self.append(&FShaderParameterRow::new([
            first,
            count,
            (stride as f32).to_bits(),
            f32::from(edges).to_bits(),
        ]));
    }

    /// Store a signed FPackedNormal beside a position or triangle edge without a float conversion.
    pub fn push_vertex(&mut self, xyz: [f32; 3], normal: [f32; 3]) {
        let [x, y, z] = xyz.map(f32::to_bits);
        let packed = normal.map(|v| (v.mul_add(127., 0.5).floor().clamp(-128., 127.) as i8) as u8);
        let [a, b, c] = packed;
        self.append(&FShaderParameterRow::new([
            x,
            y,
            z,
            u32::from_le_bytes([a, b, c, 127]),
        ]));
    }

    /// Append previously packed shader rows without decoding their bit patterns.
    pub fn append_rows(&mut self, other: &Self) {
        self.revision.take();
        self.data.extend_from_slice(other.bytes());
    }

    /// Append material float4 rows without converting the packed texels through arithmetic.
    pub fn append_vectors(&mut self, rows: &[[f32; 4]]) {
        self.revision.take();
        #[cfg(target_endian = "little")]
        self.data.extend_from_slice(bytemuck::cast_slice(rows));
        #[cfg(target_endian = "big")]
        for row in rows {
            self.append(&FShaderParameterRow::new(row.map(f32::to_bits)));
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
