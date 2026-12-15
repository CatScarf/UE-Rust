pub(super) const HEADER_WORDS: usize = 7;
const IRRADIANCE_PITCH: usize = 8;

#[derive(Clone, Copy)]
pub(super) struct FScreenProbeAtlas {
    tiles: [u32; 2],
    pub resolution: rhi::ERHIProbeResolution,
    pub uniform: usize,
    pub capacity: usize,
}

impl FScreenProbeAtlas {
    /// Reserve one adaptive receiver for each pair of uniform probes.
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
        let payload = (rays * 4).max(IRRADIANCE_PITCH.pow(2) + rays);
        self.capacity * (HEADER_WORDS + payload) * size_of::<[u32; 2]>()
    }

    /// Reserve the low bit for the last spatial integration pass.
    pub(super) fn filter_flags(self, integrate: bool) -> u32 {
        (self.resolution.direction_width() << 1) | u32::from(integrate)
    }
}
