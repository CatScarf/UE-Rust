/// Visibility of a single instance prior to material classification.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub struct FRayTracingInstanceMaskAndFlags {
    mask: u8,
    pub disable_triangle_culling: bool,
    pub reverse_culling: bool,
    pub first_person_world_space: bool,
}

impl FRayTracingInstanceMaskAndFlags {
    pub const OPAQUE: u8 = 0x01;
    pub const TRANSLUCENT: u8 = 0x02;
    pub const OPAQUE_SHADOW: u8 = 0x04;
    pub const NON_OPAQUE_SHADOW: u8 = 0x08;
    pub const OPAQUE_GI: u8 = 0x10;
    pub const OPAQUE_FP_WORLD_SPACE: u8 = 0x80;
    pub const OPAQUE_REFLECTION: u8 = 0x20;

    /// Build the union of camera, shadow, diffuse and specular visibility.
    pub fn new(camera: bool, shadow: bool, indirect: bool, reflection: bool) -> Self {
        let mask = (u8::from(camera) * Self::OPAQUE)
            | (u8::from(shadow) * Self::OPAQUE_SHADOW)
            | (u8::from(indirect) * Self::OPAQUE_GI)
            | (u8::from(reflection) * Self::OPAQUE_REFLECTION);
        Self {
            mask,
            ..Self::default()
        }
    }

    /// Resolve a homogeneous section without conflating material sidedness and instance culling.
    pub fn section(
        self,
        flags: render_core::vertex::FRayTracingGeometrySegmentFlags,
        user_data: u32,
    ) -> u8 {
        if !flags.visible() {
            return 0;
        }
        let mut visibility = self.mask;
        if !flags.casts_shadow() || user_data & (1 << 29) == 0 {
            visibility &= !Self::OPAQUE_SHADOW;
        }
        if self.first_person_world_space {
            return if user_data & (1 << 31) == 0
                && visibility & (Self::OPAQUE | Self::OPAQUE_SHADOW | Self::OPAQUE_GI) != 0
            {
                Self::OPAQUE_FP_WORLD_SPACE
            } else {
                0
            };
        }
        if user_data & (1 << 31) == 0 {
            return visibility;
        }
        let visible = visibility & (Self::OPAQUE | Self::OPAQUE_GI | Self::OPAQUE_REFLECTION) != 0;
        let shadow = visibility & Self::OPAQUE_SHADOW != 0;
        (u8::from(visible) * Self::TRANSLUCENT) | (u8::from(shadow) * Self::NON_OPAQUE_SHADOW)
    }
}

/// One contiguous triangle range with uniform traversal state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FRayTracingGeometrySegment {
    pub first_primitive: u32,
    pub num_primitives: u32,
    pub mask: u8,
    pub disable_triangle_culling: bool,
    pub reverse_culling: bool,
    pub opaque: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
struct FInstanceIndex(u32);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FSectionKey {
    owner: FInstanceIndex,
    mask: u8,
    opaque: bool,
    disable_triangle_culling: bool,
    reverse_culling: bool,
}

#[derive(Clone, Copy)]
#[repr(transparent)]
struct FSegmentIndex(usize);

/// Group the leaves of one material draw by scene instance and section policy.
#[derive(Default)]
struct FInstanceGroups {
    indices: std::collections::HashMap<FSectionKey, FSegmentIndex>,
    ordered: Vec<(FSectionKey, Vec<u32>)>,
    last: Option<(FSectionKey, FSegmentIndex)>,
}

impl FInstanceGroups {
    /// Reuse the preceding bin for the common case of contiguous leaves of a single instance.
    fn add(&mut self, key: FSectionKey, row: u32) {
        let index = if let Some((last, index)) = self.last
            && last == key
        {
            index
        } else {
            let index = *self.indices.entry(key).or_insert_with(|| {
                let next = FSegmentIndex(self.ordered.len());
                self.ordered.push((key, Vec::new()));
                next
            });
            self.last = Some((key, index));
            index
        };
        self.ordered[index.0].1.push(row);
    }

    /// Read owner and section flags only from the extended static mesh leaf format.
    fn classify(
        source: &crate::FRHIRayTracingGeometry<'_>,
        rows: &[[u8; 16]],
        row: usize,
    ) -> Result<FSectionKey, String> {
        use render_core::vertex::FRayTracingGeometrySegmentFlags;
        let (owner, flags) = if source.stride == 5 {
            let (words, _) = rows[row + 4].as_chunks::<4>();
            let flags = FRayTracingGeometrySegmentFlags::from_bits(u32::from_le_bytes(words[3]))
                .map_err(|e| format!("Decode ray tracing flags at row {row}: {e}"))?;
            (u32::from_le_bytes(words[2]), flags)
        } else {
            (u32::MAX, Default::default())
        };
        let visibility = if owner == u32::MAX {
            let mut all = FRayTracingInstanceMaskAndFlags::new(true, true, true, true);
            all.disable_triangle_culling = source.user_data & (1 << 30) != 0;
            all
        } else {
            *source
                .instance_masks
                .get(owner as usize)
                .ok_or_else(|| format!("Missing instance mask for {owner} at row {row}"))?
        };
        let mask = visibility.section(flags, source.user_data);
        let opaque = source.user_data & (1 << 31) == 0
            && (flags.force_opaque() || source.user_data & (1 << 28) == 0);
        Ok(FSectionKey {
            owner: FInstanceIndex(owner),
            mask,
            opaque,
            disable_triangle_culling: visibility.disable_triangle_culling,
            reverse_culling: visibility.reverse_culling,
        })
    }

    /// Validate the complete preorder stream before emitting offsets into the shared vertex buffer.
    fn collect(
        source: &crate::FRHIRayTracingGeometry<'_>,
        rows: &[[u8; 16]],
    ) -> Result<Self, String> {
        let mut groups = Self::default();
        let mut row = 0;
        while row < rows.len() {
            let high = rows
                .get(row + 1)
                .ok_or_else(|| format!("Incomplete hierarchy node at {row}"))?;
            let (words, _) = high.as_chunks::<4>();
            let n = f32::from_le_bytes(words[3]);
            row += 2;
            if !n.is_finite()
                || n < 0.
                || n.fract() != 0.
                || n as usize > (rows.len() - row) / source.stride
            {
                return Err(format!("Invalid leaf size {n} at row {row}"));
            }
            for _ in 0..n as usize {
                let key = Self::classify(source, rows, row)
                    .map_err(|e| format!("Classify leaf at {row}: {e}"))?;
                if key.mask != 0 {
                    groups.add(key, row as u32)
                }
                row += source.stride;
            }
        }
        Ok(groups)
    }
}

/// Keep local primitive addresses distinct from global shader table indices.
#[derive(Default)]
pub struct FRayTracingSceneBuildParams {
    pub vertices: Vec<[[f32; 3]; 3]>,
    pub segments: Vec<FRayTracingGeometrySegment>,
    instance_ends: Vec<FSegmentIndex>,
    records: Vec<[u32; 2]>,
}

impl FRayTracingSceneBuildParams {
    /// Gather scene inputs in draw order without sorting material payloads by hash.
    pub fn collect(sources: &[crate::FRHIRayTracingGeometry<'_>]) -> Result<Self, String> {
        let mut scene = Self::default();
        let estimate = sources
            .iter()
            .map(|g| g.source.bytes().len() / 16 / g.stride.max(1))
            .sum::<usize>();
        scene
            .vertices
            .try_reserve(estimate)
            .map_err(|e| format!("Reserve {estimate} triangles: {e}"))?;
        scene
            .records
            .try_reserve(estimate)
            .map_err(|e| format!("Reserve face table: {e}"))?;
        for proxy in sources.chunk_by(|a, b| {
            !a.instance_masks.is_empty()
                && std::sync::Arc::ptr_eq(&a.instance_masks, &b.instance_masks)
        }) {
            scene
                .append_proxy(proxy)
                .map_err(|e| format!("Build proxy at {:#x}: {e}", proxy[0].user_data))?;
        }
        Ok(scene)
    }

    /// Recover each endpoint from the packed world origin and unnormalized edge vectors.
    fn vertices_at(rows: &[[u8; 16]], row: usize) -> Result<[[f32; 3]; 3], String> {
        let xyz = |i: usize| -> [f32; 3] {
            let (words, _) = rows[i].as_chunks::<4>();
            std::array::from_fn(|n| f32::from_le_bytes(words[n]))
        };
        let origin = xyz(row);
        let endpoint = |i: usize| {
            let d = xyz(i);
            std::array::from_fn(|n| origin[n] + d[n])
        };
        let triangle = [origin, endpoint(row + 1), endpoint(row + 2)];
        if triangle.as_flattened().iter().any(|x| !x.is_finite()) {
            return Err(format!("Non-finite triangle at {row}"));
        }
        Ok(triangle)
    }

    /// Yield material segments in the order consumed by each bottom-level structure.
    pub fn geometries(&self) -> impl ExactSizeIterator<Item = &[FRayTracingGeometrySegment]> {
        let mut start = 0;
        self.instance_ends.iter().map(move |end| {
            let range = &self.segments[start..end.0];
            start = end.0;
            range
        })
    }

    /// Preserve first-seen owner order and original draw order within each instance.
    fn append_proxy(&mut self, proxy: &[crate::FRHIRayTracingGeometry<'_>]) -> Result<(), String> {
        let mut owners = std::collections::HashMap::new();
        let mut groups: Vec<Vec<FRayTracingGeometrySegment>> = Vec::new();
        for source in proxy {
            self.append(source, &mut |owner, segment| {
                let index = if owner.0 == u32::MAX {
                    FSegmentIndex(groups.len())
                } else {
                    *owners
                        .entry(owner)
                        .or_insert_with(|| FSegmentIndex(groups.len()))
                };
                if index.0 == groups.len() {
                    groups.push(Vec::new());
                }
                groups[index.0].push(segment);
            })
            .map_err(|e| format!("Collect material {:#x}: {e}", source.user_data))?;
        }
        for sections in groups {
            self.segments.extend(sections);
            self.instance_ends.push(FSegmentIndex(self.segments.len()));
        }
        Ok(())
    }

    /// Retain the original triangle payload order independently from descriptor sorting.
    fn append(
        &mut self,
        source: &crate::FRHIRayTracingGeometry<'_>,
        emit: &mut impl FnMut(FInstanceIndex, FRayTracingGeometrySegment),
    ) -> Result<(), String> {
        let (rows, extra) = source.source.bytes().as_chunks::<16>();
        if !extra.is_empty() || !matches!(source.stride, 3 | 5) || rows.len() > u32::MAX as usize {
            return Err(format!(
                "Invalid geometry length {} or stride {}",
                source.source.bytes().len(),
                source.stride
            ));
        }
        let groups = FInstanceGroups::collect(source, rows)
            .map_err(|e| format!("Group instance leaves: {e}"))?;
        for (key, faces) in groups.ordered {
            let first_primitive =
                u32::try_from(self.records.len()).map_err(|e| format!("Primitive offset: {e}"))?;
            let num_primitives =
                u32::try_from(faces.len()).map_err(|e| format!("Geometry count: {e}"))?;
            let mut user_data = source.user_data;
            if key.opaque {
                user_data &= !(1 << 28);
            }
            if key.mask
                & (FRayTracingInstanceMaskAndFlags::OPAQUE_SHADOW
                    | FRayTracingInstanceMaskAndFlags::NON_OPAQUE_SHADOW)
                == 0
            {
                user_data &= !(1 << 29);
            }
            emit(
                key.owner,
                FRayTracingGeometrySegment {
                    first_primitive,
                    num_primitives,
                    mask: key.mask,
                    disable_triangle_culling: key.disable_triangle_culling,
                    reverse_culling: key.reverse_culling,
                    opaque: key.opaque,
                },
            );
            for face in faces {
                self.vertices.push(
                    Self::vertices_at(rows, face as usize)
                        .map_err(|e| format!("Read triangle {face}: {e}"))?,
                );
                self.records.push([user_data, face]);
            }
        }
        Ok(())
    }

    /// Map the instance's first segment and local geometry index to the full 32-bit face offset.
    pub fn shader_table(&self) -> Result<Vec<[u32; 2]>, String> {
        let elements = self
            .segments
            .len()
            .checked_add(self.records.len())
            .ok_or("Ray table size overflow")?;
        u32::try_from(elements)
            .map_err(|e| format!("Ray table exceeds shader address space: {e}"))?;
        let mut table = Vec::with_capacity(elements);
        for segment in &self.segments {
            table.push([
                self.segments.len() as u32 + segment.first_primitive,
                segment.num_primitives,
            ]);
        }
        table.extend_from_slice(&self.records);
        Ok(table)
    }
}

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
