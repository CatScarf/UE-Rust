/// Segment tracking mode matching UE 6 FUVSpaceAllocator::EMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EUVSpaceAllocatorMode {
    #[default]
    FreeSegments,
    UsedSegments,
}

/// Integer texel rectangle matching UE 6 FUVSpaceAllocator::FRect.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FUVRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// 2D bitset texel occupancy grid for UV chart packing matching UE 6 FUVSpaceAllocator.
#[derive(Debug, Clone)]
pub struct FUVSpaceAllocator {
    pub mode: EUVSpaceAllocatorMode,
    pub width: u32,
    pub height: u32,
    pub pitch: usize,
    pub raster_width: u32,
    pub raster_height: u32,
    pub bits: Vec<u64>,
}

impl FUVSpaceAllocator {
    /// Allocate a cleared UV occupancy bitmap of size `width x height`.
    pub fn new(mode: EUVSpaceAllocatorMode, width: u32, height: u32) -> Self {
        let pitch = (width as usize).div_ceil(64).max(1);
        let bits = vec![0u64; pitch * (height as usize) + 1];
        Self {
            mode,
            width,
            height,
            pitch,
            raster_width: 0,
            raster_height: 0,
            bits,
        }
    }

    /// Clear all occupied texels and reset rasterized extents.
    pub fn clear(&mut self) {
        let used_words = self.pitch * (self.raster_height as usize);
        for w in self.bits.iter_mut().take(used_words) {
            *w = 0;
        }
        self.raster_width = 0;
        self.raster_height = 0;
    }

    /// Mark texel `(x, y)` occupied in the bitset.
    pub fn set_bit(&mut self, x: u32, y: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let word = (y as usize) * self.pitch + (x as usize) / 64;
        self.bits[word] |= 1u64 << (x % 64);
        self.raster_width = self.raster_width.max(x + 1);
        self.raster_height = self.raster_height.max(y + 1);
    }

    /// Return true when texel `(x, y)` is occupied.
    pub fn get_bit(&self, x: u32, y: u32) -> bool {
        if x >= self.width || y >= self.height {
            return true;
        }
        let word = (y as usize) * self.pitch + (x as usize) / 64;
        (self.bits[word] & (1u64 << (x % 64))) != 0
    }

    /// Return true when every texel inside `rect` is unoccupied.
    pub fn test(&self, rect: FUVRect) -> bool {
        if rect.x + rect.w > self.width || rect.y + rect.h > self.height {
            return false;
        }
        for y in rect.y..(rect.y + rect.h) {
            for x in rect.x..(rect.x + rect.w) {
                if self.get_bit(x, y) {
                    return false;
                }
            }
        }
        true
    }

    /// Mark every texel inside `rect` occupied.
    pub fn alloc(&mut self, rect: FUVRect) {
        for y in rect.y..(rect.y + rect.h).min(self.height) {
            for x in rect.x..(rect.x + rect.w).min(self.width) {
                self.set_bit(x, y);
            }
        }
    }

    /// Scan for the first unoccupied placement of `rect` and update `(rect.x, rect.y)` on success.
    pub fn find(&self, rect: &mut FUVRect) -> bool {
        if rect.w > self.width || rect.h > self.height {
            return false;
        }
        for x in 0..=(self.width - rect.w) {
            for y in 0..=(self.height - rect.h) {
                let candidate = FUVRect {
                    x,
                    y,
                    w: rect.w,
                    h: rect.h,
                };
                if self.test(candidate) {
                    *rect = candidate;
                    return true;
                }
            }
        }
        false
    }

    /// Return true when `chart` placed at `(offset_x, offset_y)` does not overlap any occupied texel.
    pub fn test_chart(&self, chart: &Self, offset_x: u32, offset_y: u32) -> bool {
        if offset_x + chart.raster_width > self.width
            || offset_y + chart.raster_height > self.height
        {
            return false;
        }
        for y in 0..chart.raster_height {
            for x in 0..chart.raster_width {
                if chart.get_bit(x, y) && self.get_bit(offset_x + x, offset_y + y) {
                    return false;
                }
            }
        }
        true
    }

    /// Merge `chart` texels into this allocator at `(offset_x, offset_y)`.
    pub fn merge_chart(&mut self, chart: &Self, offset_x: u32, offset_y: u32) {
        for y in 0..chart.raster_height {
            for x in 0..chart.raster_width {
                if chart.get_bit(x, y) {
                    self.set_bit(offset_x + x, offset_y + y);
                }
            }
        }
    }
}
