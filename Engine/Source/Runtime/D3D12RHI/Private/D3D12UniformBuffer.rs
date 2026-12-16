use super::*;

#[derive(Clone)]
pub(super) struct FD3D12UniformBuffer {
    resource: ID3D12Resource,
}

impl FD3D12UniformBuffer {
    /// Allocate a fence-retained root CBV with aligned storage for one material.
    pub(super) fn material(
        rhi: &FD3D12DynamicRHI,
        values: &[[f32; 4]],
    ) -> Result<Option<Self>, String> {
        if values.is_empty() {
            return Ok(None);
        }
        if values.len() > 4096 {
            return Err(format!("Material has {} uniform vectors", values.len()));
        }
        let mut bytes = Vec::with_capacity(values.len() * 16);
        for vector in values {
            for value in vector {
                if !value.is_finite() {
                    return Err("Invalid material constant".into());
                }
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        let size = bytes
            .len()
            .next_multiple_of(D3D12_CONSTANT_BUFFER_DATA_PLACEMENT_ALIGNMENT as usize);
        bytes.resize(size, 0);
        let resource = rhi
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate material constants: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&resource, &[(0, &bytes)])
            .map_err(|e| format!("Upload material constants: {e}"))?;
        Ok(Some(Self { resource }))
    }

    /// Bind the retained constant buffer at the pixel-stage material root descriptor.
    pub(super) fn bind(&self, list: &ID3D12GraphicsCommandList) {
        #[allow(unsafe_code)]
        // SAFETY: The aligned upload resource stays alive with the material through the submission fence.
        unsafe {
            list.SetGraphicsRootConstantBufferView(3, self.resource.GetGPUVirtualAddress());
        }
    }
}

/// Retain one aligned camera record per active combination of page and facing.
pub(super) struct FD3D12CardViewBuffer {
    resource: ID3D12Resource,
    slots: Vec<[Option<FCardViewIndex>; 3]>,
}

#[derive(Clone, Copy)]
#[repr(transparent)]
struct FCardViewIndex(u32);

/// Match the view and card pass constant buffers without a per-scalar upload loop.
#[repr(C, align(256))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FCardViewConstants {
    view: [[f32; 4]; 12],
    padding: [[f32; 4]; 4],
}

const _: () = assert!(
    std::mem::size_of::<FCardViewConstants>()
        == D3D12_CONSTANT_BUFFER_DATA_PLACEMENT_ALIGNMENT as usize
);

impl FD3D12CardViewBuffer {
    /// Deduplicate cameras within a page while preserving draw order across facing variants.
    pub(super) fn card_views(
        rhi: &FD3D12DynamicRHI,
        pages: &[rhi::FRHICardPage],
    ) -> Result<Self, String> {
        if pages.is_empty() {
            return Err("No card views for upload".into());
        }
        let mut slots = Vec::with_capacity(pages.len());
        let mut constants = Vec::with_capacity(pages.len());
        for page in pages {
            if !page.view.as_flattened().iter().all(|v| v.is_finite()) {
                return Err(format!("Invalid camera for Lumen page {}", page.page_index));
            }
            let mut indices = [None; 3];
            for draw in &page.sections {
                let facing = draw.facing();
                let index = &mut indices[facing as usize];
                if index.is_some() {
                    continue;
                }
                let entry =
                    u32::try_from(constants.len()).map_err(|e| format!("Card view index: {e}"))?;
                *index = Some(FCardViewIndex(entry));
                let mut view = page.view;
                view[11][1] = facing.determinant();
                constants.push(FCardViewConstants {
                    view,
                    padding: [[0.; 4]; 4],
                });
            }
            slots.push(indices);
        }
        // A copy-only frame can reproject pages without issuing a geometry draw.
        if constants.is_empty() {
            constants.push(bytemuck::Zeroable::zeroed());
        }
        let bytes = bytemuck::cast_slice(&constants);
        let size = bytes.len();
        let resource = rhi
            .buffer(size, D3D12_HEAP_TYPE_UPLOAD)
            .map_err(|e| format!("Allocate page cameras: {e}"))?;
        FD3D12DynamicRHI::upload_regions(&resource, &[(0, bytes)])
            .map_err(|e| format!("Upload card view constants: {e}"))?;
        Ok(Self { resource, slots })
    }

    /// Select the aligned pixel camera for this page in submission order.
    pub(super) fn bind_card(
        &self,
        list: &ID3D12GraphicsCommandList,
        page: usize,
        facing: rhi::ECardMaterialFacing,
    ) -> Result<(), String> {
        let FCardViewIndex(index) = self
            .slots
            .get(page)
            .and_then(|row| row[facing as usize])
            .ok_or_else(|| format!("Missing {facing:?} camera for card page {page}"))?;
        let offset = u64::from(index)
            .checked_mul(u64::from(D3D12_CONSTANT_BUFFER_DATA_PLACEMENT_ALIGNMENT))
            .ok_or("Card camera offset overflow")?;
        #[allow(unsafe_code)]
        // SAFETY: The root CBV addresses one complete aligned record within the retained upload.
        unsafe {
            if offset >= self.resource.GetDesc().Width {
                return Err(format!("Invalid card camera index {index}"));
            }
            list.SetGraphicsRootConstantBufferView(
                2,
                self.resource.GetGPUVirtualAddress() + offset,
            );
        }
        Ok(())
    }
}
