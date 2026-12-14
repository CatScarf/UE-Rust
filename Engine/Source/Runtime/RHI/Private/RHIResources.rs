/// Single-sample RGBA8 texture storage with consecutive mip levels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FRHITextureDesc {
    pub extent: [u32; 2],
    pub num_mips: u16,
}

impl FRHITextureDesc {
    /// Check dimensions against the D3D12 texture and complete mip-chain limits.
    pub fn validate(self) -> Result<(), String> {
        let [w, h] = self.extent;
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return Err(format!("Invalid texture extent {w}x{h}"));
        }
        if self.num_mips == 0 || u32::from(self.num_mips) > w.max(h).ilog2() + 1 {
            return Err(format!("Invalid mip count {} for {w}x{h}", self.num_mips));
        }
        Ok(())
    }

    /// Clamp the short edge to a single texel on non-square mip chains.
    pub fn mip_extent(self, level: u16) -> Result<[u32; 2], String> {
        self.validate()
            .map_err(|e| format!("Invalid mip descriptor: {e}"))?;
        if level >= self.num_mips {
            return Err(format!(
                "Texture mip {level} exceeds {} levels",
                self.num_mips
            ));
        }
        Ok(self.extent.map(|edge| (edge >> level).max(1)))
    }

    /// Validate both ends of a region without adding untrusted unsigned coordinates.
    pub fn check_region(self, level: u16, origin: [u32; 2], size: [u32; 2]) -> Result<(), String> {
        let extent = self
            .mip_extent(level)
            .map_err(|e| format!("Region mip: {e}"))?;
        for i in 0..2 {
            if size[i] == 0 || size[i] > extent[i] || origin[i] > extent[i] - size[i] {
                return Err(format!(
                    "Region {origin:?}+{size:?} exceeds mip {level} extent {extent:?}"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FRHICopyTextureInfo {
    pub source_mip: u16,
    pub dest_mip: u16,
    pub source_position: [u32; 2],
    pub dest_position: [u32; 2],
    pub size: [u32; 2],
}

impl FRHICopyTextureInfo {
    /// Describe a full base-level transfer between matching textures.
    pub fn full(size: [u32; 2]) -> Self {
        Self {
            source_mip: 0,
            dest_mip: 0,
            source_position: [0; 2],
            dest_position: [0; 2],
            size,
        }
    }

    /// Validate both shader views before recording any writes.
    pub fn validate(self, source: FRHITextureDesc, dest: FRHITextureDesc) -> Result<(), String> {
        source
            .check_region(self.source_mip, self.source_position, self.size)
            .map_err(|e| format!("Copy source: {e}"))?;
        dest.check_region(self.dest_mip, self.dest_position, self.size)
            .map_err(|e| format!("Copy destination: {e}"))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FUpdateTextureRegion2D<'a> {
    pub mip: u16,
    pub dest_position: [u32; 2],
    pub size: [u32; 2],
    pub source_pitch: usize,
    pub source: &'a [u8],
}

impl<'a> FUpdateTextureRegion2D<'a> {
    /// Upload a tightly packed mip without repacking it on the caller's side.
    pub fn packed(mip: u16, size: [u32; 2], source: &'a [u8]) -> Self {
        Self {
            mip,
            dest_position: [0; 2],
            size,
            source_pitch: size[0] as usize * 4,
            source,
        }
    }

    /// Accept padded source rows without requiring trailing padding on the last row.
    pub fn validate(&self, desc: FRHITextureDesc) -> Result<(), String> {
        desc.check_region(self.mip, self.dest_position, self.size)
            .map_err(|e| format!("Upload destination: {e}"))?;
        let row = self.size[0] as usize * 4;
        let end = self
            .source_pitch
            .checked_mul(self.size[1] as usize - 1)
            .and_then(|n| n.checked_add(row))
            .ok_or("Texture source pitch overflow")?;
        if self.source_pitch < row || end > self.source.len() {
            return Err(format!(
                "Texture upload needs {row} bytes per row and {end} total, got pitch {} and {} bytes",
                self.source_pitch,
                self.source.len()
            ));
        }
        Ok(())
    }
}
