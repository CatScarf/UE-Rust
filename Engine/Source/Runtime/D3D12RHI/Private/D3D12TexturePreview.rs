use super::simple::FSimpleElementBuffers;
use super::*;
use rhi::FRHITexturePreview;

pub(super) struct FResidentImage {
    _texture: FD3D12Texture,
    pub(super) srv: ID3D12DescriptorHeap,
    bytes: Option<std::sync::Weak<[u8]>>,
    extent: [u32; 2],
}

struct FPreviewDraw {
    rect: [i32; 4],
    clip: [i32; 4],
    channel: Option<usize>,
}

pub(super) struct FTexturePreview {
    root: ID3D12RootSignature,
    composite: ID3D12PipelineState,
    opaque: ID3D12PipelineState,
    quad: Option<FSimpleElementBuffers>,
    resident: Option<FResidentImage>,
    pending: Option<FPreviewDraw>,
}

impl FResidentImage {
    /// Keep the descriptor heap alive for exactly as long as its underlying resource.
    fn new(rhi: &mut FD3D12DynamicRHI, image: &FRHITexturePreview) -> Result<Self, String> {
        Self::upload(
            rhi,
            image.extent,
            &[&image.rgba],
            Some(std::sync::Arc::downgrade(&image.rgba)),
        )
        .map_err(|e| format!("Resident preview: {e}"))
    }

    /// Upload every mip of a retained material image through the same typed SRV path.
    pub(super) fn material(
        rhi: &mut FD3D12DynamicRHI,
        image: &rhi::FRHIMeshTexture,
    ) -> Result<Self, String> {
        let mips: Vec<_> = image.levels.iter().map(Vec::as_slice).collect();
        Self::upload(rhi, image.extent, &mips, None).map_err(|e| format!("Material mip chain: {e}"))
    }

    /// Create a typed shader resource view and keep its upload alive through draw completion.
    fn upload(
        rhi: &mut FD3D12DynamicRHI,
        extent: [u32; 2],
        mips: &[&[u8]],
        bytes: Option<std::sync::Weak<[u8]>>,
    ) -> Result<Self, String> {
        let texture = rhi
            .create_texture_2d(extent, mips)
            .map_err(|e| format!("Upload preview: {e}"))?;
        let desc = D3D12_DESCRIPTOR_HEAP_DESC {
            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
            NumDescriptors: 1,
            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
            NodeMask: 0,
        };
        #[allow(unsafe_code)]
        // SAFETY: The heap has one SRV slot and the typed texture is held alongside it.
        let srv = unsafe {
            let heap: ID3D12DescriptorHeap = rhi
                .device
                .CreateDescriptorHeap(&desc)
                .map_err(|e| format!("Preview heap: {e}"))?;
            rhi.device.CreateShaderResourceView(
                &texture.resource,
                None,
                heap.GetCPUDescriptorHandleForHeapStart(),
            );
            heap
        };
        Ok(Self {
            _texture: texture,
            srv,
            bytes,
            extent,
        })
    }

    /// Identify a decoded image independently of its layout or selected color channel.
    fn matches(&self, image: &FRHITexturePreview) -> bool {
        self.extent == image.extent
            && self
                .bytes
                .as_ref()
                .is_some_and(|b| b.ptr_eq(&std::sync::Arc::downgrade(&image.rgba)))
    }
}

impl FTexturePreview {
    /// Composite straight alpha for RGBA and replace RGB for isolated channels.
    pub(super) fn new(device: &ID3D12Device, vertex: &[u8], pixel: &[u8]) -> Result<Self, String> {
        let root = FSimpleElementBuffers::signature(device, true)
            .map_err(|e| format!("Color mask signature: {e}"))?;
        let elements = FSimpleElementBuffers::layout();
        let make = |blend: bool| {
            FD3D12DynamicRHI::graphics_pipeline(device, &root, vertex, pixel, |desc| {
                desc.InputLayout = D3D12_INPUT_LAYOUT_DESC {
                    pInputElementDescs: elements.as_ptr(),
                    NumElements: elements.len() as u32,
                };
                let target = &mut desc.BlendState.RenderTarget[0];
                target.RenderTargetWriteMask = 7;
                if blend {
                    target.BlendEnable = TRUE;
                    target.SrcBlend = D3D12_BLEND_SRC_ALPHA;
                    target.DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
                }
            })
        };
        let opaque = make(false).map_err(|e| format!("Preview channel pipeline: {e}"))?;
        let composite = make(true).map_err(|e| format!("Preview blend pipeline: {e}"))?;
        Ok(Self {
            root,
            opaque,
            composite,
            quad: None,
            resident: None,
            pending: None,
        })
    }

    /// Build a unit screen quad once per device, independent of preview size.
    pub(super) fn geometry(rhi: &FD3D12DynamicRHI) -> Result<FSimpleElementBuffers, String> {
        let vertices =
            [[0., 0.], [1., 0.], [0., 1.], [1., 1.]].map(|[u, v]| rhi::FSimpleElementVertex {
                color: [255; 4],
                position: [2. * u - 1., 1. - 2. * v, 0.],
                uv: [u, v],
                id: [0; 4],
            });
        FSimpleElementBuffers::new(rhi, &vertices, &[0, 1, 2, 2, 1, 3])
            .map_err(|e| format!("Preview quad: {e}"))
    }

    /// Stage new image data only when the Slate resource identity changes.
    pub(super) fn prepare(
        &mut self,
        rhi: &mut FD3D12DynamicRHI,
        request: Option<FRHITexturePreview>,
    ) -> Result<(), String> {
        self.pending = None;
        let Some(image) = request else {
            if self.resident.as_ref().is_some_and(|resource| {
                resource
                    .bytes
                    .as_ref()
                    .is_none_or(|bytes| bytes.strong_count() == 0)
            }) {
                self.resident = None;
            }
            return Ok(());
        };
        let [l, t, r, b] = image.rect;
        let [x, y, u, v] = image.clip;
        if x < 0
            || y < 0
            || x < l
            || y < t
            || u > r
            || v > b
            || x >= u
            || y >= v
            || image.channel.is_some_and(|i| i >= 4)
            || l < -32768
            || t < -32768
            || r > 32767
            || b > 32767
        {
            return Err(format!(
                "Invalid texture preview {:?} clipped to {:?}",
                image.rect, image.clip
            ));
        }
        if self.quad.is_none() {
            self.quad = Some(Self::geometry(rhi).map_err(|e| format!("Preview buffers: {e}"))?);
        }
        if !self
            .resident
            .as_ref()
            .is_some_and(|texture| texture.matches(&image))
        {
            self.resident =
                Some(FResidentImage::new(rhi, &image).map_err(|e| format!("Preview image: {e}"))?);
        }
        self.pending = Some(FPreviewDraw {
            rect: image.rect,
            clip: image.clip,
            channel: image.channel,
        });
        Ok(())
    }

    /// Bind row-major color weights, output gamma and the alpha-only flag.
    pub(super) fn weights(channel: Option<usize>) -> [u32; 20] {
        let mut weights = [0; 20];
        for row in 0..4 {
            let column = if row == 3 { 3 } else { channel.unwrap_or(row) };
            weights[row * 4 + column] = 1f32.to_bits();
        }
        weights[16] = 1f32.to_bits();
        weights[17] = u32::from(channel == Some(3));
        weights
    }

    /// Composite after the final scene viewport and before any capture transition.
    pub(super) fn draw(&self, list: &ID3D12GraphicsCommandList, (width, height): (u32, u32)) {
        let (Some(draw), Some(image), Some(quad)) = (&self.pending, &self.resident, &self.quad)
        else {
            return;
        };
        let [x, y, u, v] = draw.rect;
        let [left, top, right, bottom] = draw.clip;
        let right = right.min(width as i32);
        let bottom = bottom.min(height as i32);
        if left >= right || top >= bottom {
            return;
        }
        let mut transform = [0f32; 16];
        for i in 0..4 {
            transform[i * 5] = 1.;
        }
        let weights = Self::weights(draw.channel);
        #[allow(unsafe_code)]
        // SAFETY: The resident image, quad and signature are retained through the frame fence.
        unsafe {
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: x as f32,
                TopLeftY: y as f32,
                Width: (u - x) as f32,
                Height: (v - y) as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]);
            list.RSSetScissorRects(&[RECT {
                left,
                top,
                right,
                bottom,
            }]);
            list.SetPipelineState(if draw.channel.is_some() {
                &self.opaque
            } else {
                &self.composite
            });
            list.SetGraphicsRootSignature(&self.root);
            list.SetGraphicsRoot32BitConstants(0, 16, transform.as_ptr().cast(), 0);
            list.SetGraphicsRoot32BitConstants(0, 16, transform.as_ptr().cast(), 16);
            list.SetDescriptorHeaps(&[Some(image.srv.clone())]);
            list.SetGraphicsRootDescriptorTable(1, image.srv.GetGPUDescriptorHandleForHeapStart());
            list.SetGraphicsRoot32BitConstants(2, 20, weights.as_ptr().cast(), 0);
        }
        quad.draw(list);
    }
}
