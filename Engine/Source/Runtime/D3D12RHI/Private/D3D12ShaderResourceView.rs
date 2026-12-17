use super::{FD3D12DynamicRHI, FD3D12Texture};
use rhi::{ERHITextureComponent as Component, FRHIGBufferTexture};
use std::sync::{Arc, Weak};
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::*};

pub(super) struct FD3D12ShaderResourceView {
    texture: FD3D12Texture,
    desc: D3D12_SHADER_RESOURCE_VIEW_DESC,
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
            texture,
            desc,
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

#[derive(Clone, Copy)]
pub(super) struct FMaterialSceneSRVs<'a> {
    pub depth: Option<&'a ID3D12Resource>,
    pub sky_light: Option<&'a ID3D12Resource>,
    pub scene_color: Option<&'a ID3D12Resource>,
    pub custom_depth: Option<&'a ID3D12Resource>,
    pub custom_stencil: Option<&'a ID3D12Resource>,
    pub primitive_id: Option<&'a ID3D12Resource>,
    pub receives_decals: Option<(&'a ID3D12Resource, u32)>,
}

impl FMaterialSceneSRVs<'_> {
    /// Count bound scene SRVs following the material's declared textures.
    pub fn count(&self) -> usize {
        [
            self.depth,
            self.sky_light,
            self.scene_color,
            self.custom_depth,
            self.custom_stencil,
            self.primitive_id,
            self.receives_decals.map(|(r, _)| r),
        ]
        .into_iter()
        .filter(|r| r.is_some())
        .count()
    }
}

impl FMaterialViews {
    /// Release descriptors after their material binding and final frame reference expire.
    pub fn trim(&mut self) {
        self.entries
            .retain(|_, entry| entry.owner.strong_count() > 0)
    }

    /// Build a shader-visible table without copying descriptors out of a GPU-visible heap.
    pub fn table(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        bindings: &[Arc<FRHIGBufferTexture>],
        extra: FMaterialSceneSRVs<'_>,
    ) -> Result<Option<ID3D12DescriptorHeap>, String> {
        let extra_count = extra.count();
        if bindings.is_empty() && extra_count == 0 {
            return Ok(None);
        }
        if let [only] = bindings
            && extra_count == 0
        {
            return self
                .resolve(rhi, only)
                .map(|srv| Some(srv.heap.clone()))
                .map_err(|e| format!("Material texture: {e}"));
        }
        let count = u32::try_from(bindings.len() + extra_count)
            .map_err(|e| format!("Material binding count: {e}"))?;
        let ty = D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: ty,
            NumDescriptors: count,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap and its CPU start handle remain live through all descriptor writes.
        let (heap, start, stride) = unsafe {
            let heap: ID3D12DescriptorHeap = rhi
                .device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Allocate {count} material descriptors: {e}"))?;
            let start = heap.GetCPUDescriptorHandleForHeapStart();
            (
                heap,
                start.ptr,
                rhi.device.GetDescriptorHandleIncrementSize(ty) as usize,
            )
        };
        for (i, source) in bindings.iter().enumerate() {
            let srv = self
                .resolve(rhi, source)
                .map_err(|e| format!("Material texture {i}: {e}"))?;
            let handle = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: start + i * stride,
            };
            #[allow(unsafe_code)]
            // SAFETY: Each slot lies inside the new heap and uses the cached resource's original SRV format.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(&srv.texture.resource, Some(&srv.desc), handle)
            }
        }
        let mut slot = bindings.len();
        let next_handle = |idx: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: start + idx * stride,
        };
        if let Some(resource) = extra.depth {
            let view = super::render_target::FSceneTextures::depth_view();
            #[allow(unsafe_code)]
            // SAFETY: The descriptor slot is reserved for the retained typeless scene depth.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(resource, Some(&view), next_handle(slot));
            }
            slot += 1;
        }
        if let Some(resource) = extra.sky_light {
            let view = super::render_target::FSceneTextures::sky_cube_view();
            #[allow(unsafe_code)]
            // SAFETY: The descriptor slot is reserved for the convolved sky reflection cubemap.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(resource, Some(&view), next_handle(slot));
            }
            slot += 1;
        }
        if let Some(resource) = extra.scene_color {
            #[allow(unsafe_code)]
            // SAFETY: The raw byte-address buffer remains alive and dword-aligned for the view.
            unsafe {
                let elements = (resource.GetDesc().Width / 4) as u32;
                let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            NumElements: elements,
                            Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                            ..Default::default()
                        },
                    },
                };
                rhi.device
                    .CreateShaderResourceView(resource, Some(&view), next_handle(slot));
            }
            slot += 1;
        }
        if let Some(resource) = extra.custom_depth {
            let view = super::render_target::FSceneTextures::custom_depth_view();
            #[allow(unsafe_code)]
            // SAFETY: The descriptor slot is reserved for R24 CustomDepth samples.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(resource, Some(&view), next_handle(slot));
            }
            slot += 1;
        }
        if let Some(resource) = extra.custom_stencil {
            let view = super::render_target::FSceneTextures::custom_stencil_view();
            #[allow(unsafe_code)]
            // SAFETY: The descriptor slot is reserved for G8 CustomStencil integer samples.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(resource, Some(&view), next_handle(slot));
            }
            slot += 1;
        }
        if let Some(resource) = extra.primitive_id {
            #[allow(unsafe_code)]
            // SAFETY: The descriptor slot is reserved for PrimitiveId R32F samples.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(resource, None, next_handle(slot));
            }
            slot += 1;
        }
        if let Some((resource, words)) = extra.receives_decals {
            let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: 0,
                        NumElements: words,
                        StructureByteStride: 0,
                        Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                    },
                },
            };
            #[allow(unsafe_code)]
            // SAFETY: The descriptor slot is reserved for the raw ReceivesDecalsMask bitset.
            unsafe {
                rhi.device
                    .CreateShaderResourceView(resource, Some(&view), next_handle(slot));
            }
        }
        Ok(Some(heap))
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
