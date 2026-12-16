#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FFroxelGrid {
    pub size: [u32; 3],
    pub pixel_size: u32,
}

impl FFroxelGrid {
    /// Raise the pixel footprint only when one of the transverse axes exceeds device limits.
    pub fn new(target: [u32; 2], requested: u32, depth: u32, max_dimension: u32) -> Option<Self> {
        if requested == 0 || depth == 0 || max_dimension == 0 || target.contains(&0) {
            return None;
        }
        let [mut x, mut y] = target.map(|size| size.div_ceil(requested));
        let mut pixel_size = requested;
        if x > max_dimension || y > max_dimension {
            let scales = target.map(|size| size as f32 / max_dimension as f32);
            pixel_size = scales[0].ceil().max(scales[1].ceil()) as u32;
            [x, y] = target.map(|size| size.div_ceil(pixel_size));
        }
        Some(Self {
            size: [x, y, depth],
            pixel_size,
        })
    }

    /// Keep the filter footprint inside the initialized part of a pooled resource.
    pub fn uv_max_for_sampling(self, view: [u32; 2]) -> [f32; 2] {
        let offset = self.pixel_size / 2 + 1;
        std::array::from_fn(|axis| {
            let rounded = view[axis].div_ceil(self.pixel_size) as u64 * self.pixel_size as u64;
            let bound = (rounded as i64 - i64::from(offset)) as f32;
            bound / (self.size[axis] as f32 * self.pixel_size as f32)
        })
    }
}
