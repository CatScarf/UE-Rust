use std::array::from_fn;

pub const UNIQUE_DATA_BRICK_SIZE: u32 = 7;
pub const BRICK_SIZE: usize = 8;
pub const BRICK_BYTES: usize = BRICK_SIZE.pow(3);
pub const NUM_MIPS: usize = 3;
pub const MAX_INDIRECTION_DIMENSION: u32 = 1024;
pub const INVALID_BRICK_INDEX: u32 = u32::MAX;
pub const MESH_DISTANCE_FIELD_OBJECT_BORDER: u32 = 1;
pub const BAND_SIZE_IN_VOXELS: f32 = 4.;

type Vector = [f32; 3];

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct FSparseDistanceFieldMip {
    pub indirection_dimensions: [u32; 3],
    pub num_distance_field_bricks: u32,
    pub volume_to_virtual_uv_scale: Vector,
    pub volume_to_virtual_uv_add: Vector,
    pub distance_field_to_volume_scale_bias: [f32; 2],
    pub bulk_offset: u32,
    pub bulk_size: u32,
}

impl FSparseDistanceFieldMip {
    /// Bound the flattened indirection table before computing any payload addresses.
    pub fn table_entries(&self) -> Result<usize, String> {
        self.indirection_dimensions
            .into_iter()
            .try_fold(1usize, |count, dimension| {
                if !(1..MAX_INDIRECTION_DIMENSION).contains(&dimension) {
                    return Err(format!(
                        "Invalid indirection dimensions {:?}",
                        self.indirection_dimensions
                    ));
                }
                count
                    .checked_mul(dimension as usize)
                    .ok_or_else(|| "Indirection count overflow".into())
            })
    }

    /// Return the maximum representable positive distance in volume space.
    pub fn max_distance(&self) -> f32 {
        let [scale, bias] = self.distance_field_to_volume_scale_bias;
        scale + bias
    }

    /// Verify the transform and split the contiguous native table and G8 brick stream.
    pub fn bind<'a>(&'a self, bytes: &'a [u8]) -> Result<FSparseDistanceFieldMipView<'a>, String> {
        let n = self
            .table_entries()
            .map_err(|e| format!("Read sparse volume dimensions: {e}"))?;
        let count = self.num_distance_field_bricks as usize;
        if count > n
            || !self
                .volume_to_virtual_uv_scale
                .iter()
                .all(|v| v.is_finite() && *v > 0.)
            || !self.volume_to_virtual_uv_add.iter().all(|v| v.is_finite())
            || !self
                .distance_field_to_volume_scale_bias
                .iter()
                .all(|v| v.is_finite())
            || self.distance_field_to_volume_scale_bias[0] <= 0.
            || !self.max_distance().is_finite()
            || self.max_distance() <= 0.
        {
            return Err(format!("Invalid sparse distance field mip {self:?}"));
        }
        let size = n.checked_mul(4).ok_or("Indirection size overflow")?;
        let (table, data) = bytes
            .split_at_checked(size)
            .ok_or_else(|| format!("Truncated indirection table {} < {size}", bytes.len()))?;
        let (bricks, tail) = data.as_chunks::<BRICK_BYTES>();
        if !tail.is_empty() || bricks.len() != count {
            return Err(format!(
                "Expected {count} full bricks, found {} bytes",
                data.len()
            ));
        }
        let table = table.as_chunks::<4>().0;
        if let Some(index) = table
            .iter()
            .map(|v| u32::from_le_bytes(*v))
            .find(|&v| v != INVALID_BRICK_INDEX && v >= self.num_distance_field_bricks)
        {
            return Err(format!(
                "Sparse brick address {index} exceeds {count} bricks"
            ));
        }
        Ok(FSparseDistanceFieldMipView {
            mip: self,
            table,
            bricks,
        })
    }
}

#[derive(Clone, Copy)]
pub struct FSparseDistanceFieldMipView<'a> {
    mip: &'a FSparseDistanceFieldMip,
    table: &'a [[u8; 4]],
    bricks: &'a [[u8; BRICK_BYTES]],
}

impl<'a> FSparseDistanceFieldMipView<'a> {
    /// Expose the validated mip metadata for atlas uploads.
    pub fn descriptor(&self) -> &'a FSparseDistanceFieldMip {
        self.mip
    }

    /// Read little-endian brick offsets without assuming alignment of the source bulk data.
    pub fn indirection(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.table.iter().map(|bytes| u32::from_le_bytes(*bytes))
    }

    /// Borrow the stored bricks in their native X-major order.
    pub fn bricks(&self) -> &'a [[u8; BRICK_BYTES]] {
        self.bricks
    }

    /// Resolve an indirection address without wrapping across a row or slice.
    pub fn brick(&self, [x, y, z]: [u32; 3]) -> Option<&'a [u8; BRICK_BYTES]> {
        let [w, h, d] = self.mip.indirection_dimensions;
        if x >= w || y >= h || z >= d {
            return None;
        }
        let index = ((z * h + y) * w + x) as usize;
        let offset = u32::from_le_bytes(self.table[index]);
        self.bricks.get(offset as usize)
    }

    /// Convert normalized volume coordinates to the virtual brick lattice.
    fn indirection_position(&self, point: Vector) -> Vector {
        from_fn(|i| {
            let dim = self.mip.indirection_dimensions[i] as f32;
            point[i] * (self.mip.volume_to_virtual_uv_scale[i] * dim)
                + self.mip.volume_to_virtual_uv_add[i] * dim
        })
    }

    /// Filter the eight corner samples within a brick including its shared upper faces.
    fn filter(brick: &[u8; BRICK_BYTES], uv: Vector) -> f32 {
        let pos = uv.map(|u| u * UNIQUE_DATA_BRICK_SIZE as f32);
        let cell = pos.map(|v| (v as usize).min(BRICK_SIZE - 2));
        let t: Vector = from_fn(|i| pos[i] - cell[i] as f32);
        let offset = cell[0] + BRICK_SIZE * (cell[1] + BRICK_SIZE * cell[2]);
        let lerp = |a: f32, b: f32, f: f32| a + (b - a) * f;
        let row = |i: usize| lerp(f32::from(brick[i]), f32::from(brick[i + 1]), t[0]);
        let plane = |i| lerp(row(i), row(i + BRICK_SIZE), t[1]);
        lerp(plane(offset), plane(offset + BRICK_SIZE * BRICK_SIZE), t[2]) / 255.
    }

    /// Evaluate the sparse mesh field in normalized volume units.
    pub fn sample(&self, point: Vector) -> f32 {
        let pos = self.indirection_position(point);
        if !pos.iter().all(|v| v.is_finite() && *v >= 0.) {
            return self.mip.max_distance();
        }
        let Some(brick) = self.brick(pos.map(|v| v as u32)) else {
            return self.mip.max_distance();
        };
        let [scale, bias] = self.mip.distance_field_to_volume_scale_bias;
        Self::filter(brick, pos.map(f32::fract)) * scale + bias
    }

    /// Use the shader's half-voxel central differences without normalizing the result.
    pub fn gradient(&self, point: Vector) -> Vector {
        from_fn(|i| {
            let step = 0.5 * (1. / UNIQUE_DATA_BRICK_SIZE as f32)
                / (self.mip.indirection_dimensions[i] as f32
                    * self.mip.volume_to_virtual_uv_scale[i]);
            let mut high = point;
            let mut low = point;
            high[i] += step;
            low[i] -= step;
            self.sample(high) - self.sample(low)
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct FDistanceFieldVolumeData {
    local_space_mesh_bounds: [Vector; 2],
    mostly_two_sided: bool,
    mips: [FSparseDistanceFieldMip; NUM_MIPS],
    always_loaded_mip: Vec<u8>,
    streamable_mips: Vec<u8>,
}

impl FDistanceFieldVolumeData {
    /// Check every stream range and indirect address once at the asset boundary.
    pub fn from_parts(
        bounds: [Vector; 2],
        mostly_two_sided: bool,
        mips: [FSparseDistanceFieldMip; NUM_MIPS],
        resident: Vec<u8>,
        streamed: Vec<u8>,
    ) -> Result<Self, String> {
        if (0..3)
            .any(|i| !(bounds[1][i] - bounds[0][i]).is_finite() || bounds[0][i] >= bounds[1][i])
        {
            return Err(format!("Invalid volume bounds {bounds:?}"));
        }
        let mut end = 0;
        for (level, mip) in mips.iter().enumerate() {
            let expected = mips[0]
                .indirection_dimensions
                .map(|v| v.div_ceil(1 << level));
            if mip.indirection_dimensions != expected {
                return Err(format!("Mip {level} expected dimensions {expected:?}"));
            }
            let data = if level == NUM_MIPS - 1 {
                if mip.bulk_size != 0 || mip.bulk_offset != 0 {
                    return Err("Resident mip has a stream span".into());
                }
                resident.as_slice()
            } else {
                let start = mip.bulk_offset as usize;
                if start != end {
                    return Err(format!(
                        "Noncontiguous mip {level} at {start}, expected {end}"
                    ));
                }
                end = start
                    .checked_add(mip.bulk_size as usize)
                    .ok_or("Distance field stream overflow")?;
                streamed
                    .get(start..end)
                    .ok_or_else(|| format!("Truncated stream for mip {level}"))?
            };
            mip.bind(data)
                .map_err(|e| format!("Validate distance field mip {level}: {e}"))?;
        }
        if end != streamed.len() {
            return Err(format!(
                "Distance field payload has {} trailing bytes",
                streamed.len() - end
            ));
        }
        Ok(Self {
            local_space_mesh_bounds: bounds,
            mostly_two_sided,
            mips,
            always_loaded_mip: resident,
            streamable_mips: streamed,
        })
    }

    /// Return the padded object bounds used for coordinate normalization.
    pub fn bounds(&self) -> [Vector; 2] {
        self.local_space_mesh_bounds
    }

    /// Report whether the source crossed the two-sided triangle threshold.
    pub fn mostly_two_sided(&self) -> bool {
        self.mostly_two_sided
    }

    /// Keep the resident tail independent of optional streamable bytes.
    pub fn payloads(&self) -> (&[u8], &[u8]) {
        (&self.always_loaded_mip, &self.streamable_mips)
    }

    /// Read mip descriptors in asset order with the finest level first.
    pub fn mips(&self) -> &[FSparseDistanceFieldMip; NUM_MIPS] {
        &self.mips
    }

    /// Borrow a previously validated mip without walking its table again.
    pub fn mip(&self, level: usize) -> Option<FSparseDistanceFieldMipView<'_>> {
        let mip = self.mips.get(level)?;
        let data = if level == NUM_MIPS - 1 {
            self.always_loaded_mip.as_slice()
        } else {
            let start = mip.bulk_offset as usize;
            &self.streamable_mips[start..start + mip.bulk_size as usize]
        };
        let (table, data) =
            data.split_at(data.len() - mip.num_distance_field_bricks as usize * BRICK_BYTES);
        Some(FSparseDistanceFieldMipView {
            mip,
            table: table.as_chunks::<4>().0,
            bricks: data.as_chunks::<BRICK_BYTES>().0,
        })
    }

    /// Traverse resident mips from coarse to fine only inside the narrow band.
    pub fn distance_to_mesh_surface(&self, position: Vector) -> f32 {
        let mut distance = 0.;
        for level in (0..NUM_MIPS).rev() {
            if let Some(view) = self.mip(level) {
                distance = view.sample(position);
                if distance.abs() > 0.25 * view.mip.max_distance() {
                    break;
                }
            }
        }
        distance
    }
}
