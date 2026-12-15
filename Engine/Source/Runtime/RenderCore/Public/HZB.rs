/// Power-of-two allocation shared by the hierarchy builder and GPU readback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FHZBLayout {
    base: [u32; 2],
    levels: u32,
}

impl FHZBLayout {
    /// Reduce the view once, rounding the backing texture up independently on each axis.
    pub fn new(view: [u32; 2]) -> Result<Self, String> {
        if view.into_iter().any(|d| !(1..=16384).contains(&d)) {
            return Err(format!("Unsupported depth hierarchy view {view:?}"));
        }
        let base = view.map(|d| d.div_ceil(2).next_power_of_two());
        let levels = base[0].max(base[1]).ilog2().max(1);
        Ok(Self { base, levels })
    }

    /// Include all levels up to the final two-texel major axis.
    pub fn levels(self) -> u32 {
        self.levels
    }

    /// Clamp the shorter dimension to one texel for narrow render targets.
    pub fn extent(self, mip: u32) -> [u32; 2] {
        self.base
            .map(|d| d.checked_shr(mip).unwrap_or_default().max(1))
    }

    /// Sum the pair buffer using the eight-byte stride of the deferred root UAV.
    pub fn bytes(self) -> usize {
        (0..self.levels)
            .map(|mip| {
                let [w, h] = self.extent(mip);
                w as usize * h as usize * size_of::<[u32; 2]>()
            })
            .sum()
    }

    /// Dispatch one 16 by 16 source tile per workgroup, emitting at most four mips.
    pub fn batches(self) -> impl Iterator<Item = (u32, [u32; 2])> {
        (0..self.levels)
            .step_by(4)
            .map(move |first| (first, self.extent(first).map(|n| n.div_ceil(8))))
    }
}
