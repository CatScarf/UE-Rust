use super::{FD3D12DynamicRHI, FD3D12Texture};
use rhi::{ERHITextureComponent as Component, FRHIGBufferTexture};
use std::sync::{Arc, Weak};
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::*};

pub(super) struct FD3D12ShaderResourceView {
    _texture: FD3D12Texture,
    pub heap: ID3D12DescriptorHeap,
}

impl FD3D12ShaderResourceView {
    /// Encode the D3D12 source selectors and mandatory nonzero sentinel for four shader outputs.
    fn mapping(components: [Component; 4]) -> u32 {
        let mut bits = 1 << 12;
        for (slot, source) in components.into_iter().enumerate() {
            let selector = match source {
                Component::Red => D3D12_SHADER_COMPONENT_MAPPING_FROM_MEMORY_COMPONENT_0,
                Component::Green => D3D12_SHADER_COMPONENT_MAPPING_FROM_MEMORY_COMPONENT_1,
                Component::Blue => D3D12_SHADER_COMPONENT_MAPPING_FROM_MEMORY_COMPONENT_2,
                Component::Alpha => D3D12_SHADER_COMPONENT_MAPPING_FROM_MEMORY_COMPONENT_3,
                Component::One => D3D12_SHADER_COMPONENT_MAPPING_FORCE_VALUE_1,
            };
            bits |= (selector.0 as u32) << (3 * slot);
        }
        bits
    }

    /// Bind the full mip chain through the requested color space and per-channel swizzle.
    fn new(rhi: &mut FD3D12DynamicRHI, binding: &FRHIGBufferTexture) -> Result<Self, String> {
        let mips: Vec<_> = binding.image.levels.iter().map(Vec::as_slice).collect();
        let texture = rhi
            .create_sampled_texture(binding.image.extent, &mips, true)
            .map_err(|e| format!("Upload deferred material: {e}"))?;
        let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: if binding.srgb {
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
            } else {
                DXGI_FORMAT_R8G8B8A8_UNORM
            },
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: Self::mapping(binding.components),
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MipLevels: u32::from(texture.desc().num_mips),
                    ..Default::default()
                },
            },
        };
        let heap_desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The view format matches the typeless resource and the heap owns one live slot.
        let heap = unsafe {
            let heap: ID3D12DescriptorHeap = rhi
                .device
                .CreateDescriptorHeap(&heap_desc)
                .map_err(|e| format!("Material SRV heap: {e}"))?;
            rhi.device.CreateShaderResourceView(
                &texture.resource,
                Some(&desc),
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            heap
        };
        Ok(Self {
            _texture: texture,
            heap,
        })
    }
}

struct FEntry {
    owner: Weak<FRHIGBufferTexture>,
    view: Arc<FD3D12ShaderResourceView>,
}

#[derive(Default)]
pub(super) struct FMaterialViews {
    entries: std::collections::BTreeMap<usize, FEntry>,
}

impl FMaterialViews {
    /// Release descriptors after their material binding and final frame reference expire.
    pub fn trim(&mut self) {
        self.entries
            .retain(|_, entry| entry.owner.strong_count() > 0)
    }

    /// Preserve a resident texture across camera changes and all sections sharing a binding.
    pub fn resolve(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        source: &Arc<FRHIGBufferTexture>,
    ) -> Result<Arc<FD3D12ShaderResourceView>, String> {
        let key = Arc::as_ptr(source) as usize;
        if let Some(entry) = self.entries.get(&key) {
            return Ok(entry.view.clone());
        }
        let view = Arc::new(
            FD3D12ShaderResourceView::new(rhi, source)
                .map_err(|e| format!("Create material SRV: {e}"))?,
        );
        self.entries.insert(
            key,
            FEntry {
                owner: Arc::downgrade(source),
                view: view.clone(),
            },
        );
        Ok(view)
    }
}
