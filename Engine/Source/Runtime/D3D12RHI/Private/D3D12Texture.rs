use super::*;

pub(super) enum Presentation {
    Window(IDXGISwapChain3),
    Offscreen(ID3D12Resource),
}

impl Presentation {
    /// Allocate a BGRA render target with the same format and initial state as the flip chain.
    pub fn offscreen(device: &ID3D12Device, (w, h): (u32, u32)) -> Result<Self, String> {
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return Err(format!("Invalid render target {w}x{h}"));
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w.into(),
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut image = None;
        #[allow(unsafe_code)]
        // SAFETY: Both descriptors remain live, and the optional output owns the returned texture.
        unsafe {
            device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut image,
            )
        }
        .map_err(|e| format!("Create offscreen texture {w}x{h}: {e}"))?;
        image
            .map(Self::Offscreen)
            .ok_or_else(|| "Null offscreen texture".into())
    }

    /// Resize only after the previous submission fence has completed.
    pub fn resize(&mut self, device: &ID3D12Device, size: (u32, u32)) -> Result<(), String> {
        match self {
            Self::Window(chain) => {
                #[allow(unsafe_code)]
                // SAFETY: No submitted list or outstanding backbuffer reference survives the frame fence.
                unsafe {
                    chain.ResizeBuffers(
                        2,
                        size.0,
                        size.1,
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_SWAP_CHAIN_FLAG(0),
                    )
                }
                .map_err(|e| format!("DXGI resize failed: {e}"))?;
            }
            Self::Offscreen(_) => {
                *self = Self::offscreen(device, size)
                    .map_err(|e| format!("Resize offscreen target: {e}"))?
            }
        }
        Ok(())
    }

    /// Retain a target reference through command submission and optional readback.
    pub fn current(&self) -> Result<ID3D12Resource, String> {
        match self {
            Self::Offscreen(image) => Ok(image.clone()),
            Self::Window(chain) => {
                #[allow(unsafe_code)]
                // SAFETY: The index comes from the same chain, which cannot resize during this call.
                unsafe { chain.GetBuffer(chain.GetCurrentBackBufferIndex()) }
                    .map_err(|e| format!("Acquire DXGI backbuffer: {e}"))
            }
        }
    }
}
