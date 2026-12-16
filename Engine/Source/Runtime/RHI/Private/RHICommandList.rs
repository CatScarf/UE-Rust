use render_core::FShaderParameters;
use std::{ops::Range, sync::Arc};

pub enum FRHIScenePart<'a> {
    Parameters(Range<usize>),
    Geometry(&'a FShaderParameters),
    Mips {
        allocation: &'a Arc<Vec<[f32; 4]>>,
        rows: Range<usize>,
    },
}

pub struct FRHIRayTracingGeometry<'a> {
    pub source: &'a FShaderParameters,
    pub user_data: u32,
    pub instance_masks: Arc<[u8]>,
    pub stride: usize,
}

#[derive(Clone)]
pub struct FRHIExternalImage {
    pub name: &'static str,
    pub extent: [u32; 2],
    pub texels: Arc<Vec<[f32; 3]>>,
}

#[derive(Default)]
pub struct FRHISceneLayout<'a> {
    pub primitive_labels: Vec<(&'a str, &'a str)>,
    pub external_images: Vec<FRHIExternalImage>,
    pub ray_geometry: Vec<FRHIRayTracingGeometry<'a>>,
    parts: Vec<FRHIScenePart<'a>>,
    header_bytes: usize,
    bytes: usize,
}

impl<'a> FRHISceneLayout<'a> {
    /// Keep the copy order identical to the shader's view-relative row addressing.
    pub fn parts(&self) -> &[FRHIScenePart<'a>] {
        &self.parts
    }

    /// Report the byte address of the next view's first parameter.
    pub fn byte_count(&self) -> usize {
        self.bytes
    }

    /// Bound the joined shader resource by its byte-addressable range.
    fn advance(&mut self, length: usize) -> Result<(), String> {
        if length == 0 || !length.is_multiple_of(16) {
            return Err(format!("Invalid scene span {length}"));
        }
        let end = self
            .bytes
            .checked_add(length)
            .ok_or("Scene length overflow")?;
        if end > u32::MAX as usize {
            return Err(format!("Scene byte address overflow at {end}"));
        }
        self.bytes = end;
        Ok(())
    }

    /// Reference the just-written view header within the frame's small dynamic byte stream.
    pub fn parameters(&mut self, source: &FShaderParameters) -> Result<(), String> {
        let end = source.bytes().len();
        let len = end
            .checked_sub(self.header_bytes)
            .ok_or("Parameters rewound during a view family")?;
        self.advance(len)
            .map_err(|e| format!("Parameter rows: {e}"))?;
        self.parts
            .push(FRHIScenePart::Parameters(self.header_bytes..end));
        self.header_bytes = end;
        Ok(())
    }

    /// Preserve immutable BVH and triangle arrays at their original addresses.
    pub fn geometry(&mut self, source: &'a FShaderParameters) -> Result<(), String> {
        self.advance(source.bytes().len())
            .map_err(|e| format!("Geometry rows: {e}"))?;
        self.parts.push(FRHIScenePart::Geometry(source));
        Ok(())
    }

    /// Bind a validated packed mip tail without touching texels on the render thread.
    pub fn texture(
        &mut self,
        allocation: &'a Arc<Vec<[f32; 4]>>,
        rows: Range<usize>,
    ) -> Result<(), String> {
        let bytes = allocation
            .get(rows.clone())
            .map(std::mem::size_of_val)
            .ok_or_else(|| format!("Texture rows {rows:?} exceed {}", allocation.len()))?;
        self.advance(bytes)
            .map_err(|e| format!("Texture span: {e}"))?;
        self.parts.push(FRHIScenePart::Mips { allocation, rows });
        Ok(())
    }
}
