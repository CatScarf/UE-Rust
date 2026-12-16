pub(super) const HEADER_WORDS: usize = 7;
const SH_RECORDS: usize = 7;

#[repr(C, align(16))]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, render_core::FShaderParameters)]
pub(super) struct FScreenProbeTraceScreenTexturesParameters {
    rows: [[f32; 4]; 4],
}

impl FScreenProbeTraceScreenTexturesParameters {
    /// Populate the spare components of the clip transform for the trace dispatch only.
    pub(super) fn new(
        mut rows: [[f32; 4]; 4],
        settings: rhi::FRHIScreenProbeTraceParameters,
    ) -> Self {
        rows[0][3] = f32::from_bits(settings.relative_depth_thickness);
        rows[1][3] = f32::from_bits(settings.history_depth_test_relative_thickness);
        rows[2][3] = f32::from_bits(settings.hair_bias);
        Self { rows }
    }

    /// Expose the complete projection register block for root constant upload.
    pub(super) fn bytes(&self) -> &[u8] {
        bytemuck::bytes_of(self)
    }
}

#[derive(Clone, Copy)]
pub(super) struct FScreenProbeAtlas {
    pub(super) tiles: [u32; 2],
    pub resolution: rhi::ERHIProbeResolution,
    pub uniform: usize,
    pub capacity: usize,
}

impl FScreenProbeAtlas {
    /// Budget half the uniform grid for a shared pool of adaptive receivers.
    pub(super) fn new(extent: [u32; 2], resolution: rhi::ERHIProbeResolution) -> Self {
        let tiles = extent.map(|v| v.div_ceil(resolution.spacing()));
        let uniform = tiles[0] as usize * tiles[1] as usize;
        Self {
            resolution,
            tiles,
            uniform,
            capacity: uniform + uniform / 2,
        }
    }

    /// Pack the base and adaptive groups into a rectangular dispatch.
    pub(super) fn dispatch(self, deferred: bool) -> [u32; 2] {
        let [x, y] = self.tiles;
        [x, if deferred { y + y.div_ceil(2) } else { y }]
    }

    /// Include both the fixed-size metadata prefix and all directional path records.
    pub(super) fn bytes(self) -> usize {
        let rays = (self.resolution.direction_width() as usize).pow(2);
        // Each direction carries a trace and an independently reprojected surface sample.
        let payload = (rays * 5 + 9).max(SH_RECORDS + rays);
        self.capacity * (HEADER_WORDS + payload) * size_of::<[u32; 2]>()
    }

    /// Append one float3 and a topology count per rigid primitive to the raw trace history.
    pub(super) fn history_bytes(self, primitives: usize) -> Result<usize, String> {
        primitives
            .checked_mul(16)
            .and_then(|bytes| self.bytes().checked_add(bytes))
            .ok_or_else(|| {
                format!("Probe history exceeds addressable memory for {primitives} primitives")
            })
    }

    /// Reserve the low bit for the last spatial integration pass.
    pub(super) fn filter_flags(self, integrate: bool) -> u32 {
        (self.resolution.direction_width() << 1) | u32::from(integrate)
    }
}
