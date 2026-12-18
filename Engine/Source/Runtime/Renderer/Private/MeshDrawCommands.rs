use super::FConvexVolume;
use rhi::{FGBufferVertex, FRHIIndexedGeometry};
use std::ops::Range;

struct FDrawBounds {
    min: [f32; 3],
    max: [f32; 3],
    end: u32,
}

impl FDrawBounds {
    /// Accumulate only nondegenerate triangles that made it into the index buffer.
    fn include(&mut self, position: [f32; 3]) {
        for (axis, value) in position.into_iter().enumerate() {
            self.min[axis] = self.min[axis].min(value);
            self.max[axis] = self.max[axis].max(value);
        }
    }

    /// Expand the translated box by the precision lost in the two camera transforms.
    fn intersects(&self, volume: &FConvexVolume, origin: [f32; 3]) -> bool {
        let center = std::array::from_fn(|i| origin[i] + self.min[i] * 0.5 + self.max[i] * 0.5);
        let size = std::array::from_fn(|i| {
            let scale = origin[i].abs() + self.min[i].abs().max(self.max[i].abs());
            self.max[i] - self.min[i] + 32. * f32::EPSILON * scale
        });
        volume.intersects(center, size)
    }
}

pub(super) struct FMeshDrawCommand {
    pub(super) card_ranges: Vec<rhi::FRHICardRange>,
    pub(super) main_ranges: Vec<rhi::FRHIMeshDrawSpan>,
    pub(super) shadow_ranges: Vec<rhi::FRHIMeshDrawSpan>,
    first: u32,
    count: u32,
    bounds: Vec<FDrawBounds>,
}

impl FMeshDrawCommand {
    /// Preserve component visibility and reversed transforms across cached view submissions.
    pub(super) fn main_spans(
        &self,
        volume: &FConvexVolume,
        origin: [f32; 3],
        visible: bool,
    ) -> Vec<rhi::FRHIMeshDrawSpan> {
        let mut result = Vec::new();
        if visible && !self.main_ranges.is_empty() {
            rhi::FRHIMeshDrawSpan::intersect(
                &self.main_ranges,
                self.visible(volume, origin, true),
                |span, indices| {
                    rhi::FRHIMeshDrawSpan::append(
                        &mut result,
                        indices,
                        span.cull_mode,
                        span.facing,
                    );
                },
            );
        }
        result
    }

    /// Intersect the light frustum with the sorted material spans in one forward pass.
    pub(super) fn visit_shadow_spans(
        &self,
        volume: &FConvexVolume,
        origin: [f32; 3],
        mut emit: impl FnMut(rhi::ERasterizerCullMode, Range<u32>),
    ) {
        if !self.shadow_ranges.is_empty() {
            rhi::FRHIMeshDrawSpan::intersect(
                &self.shadow_ranges,
                self.visible(volume, origin, true),
                |span, range| emit(span.cull_mode, range),
            );
        }
    }

    /// Coalesce adjacent triangles of the same source without reordering the shared index buffer.
    pub(super) fn track_card(
        ranges: &mut Vec<rhi::FRHICardRange>,
        instance: usize,
        first: u32,
        cull_mode: rhi::ERasterizerCullMode,
        negative_determinant: bool,
    ) {
        if let Some(last) = ranges.last_mut()
            && last.instance == instance
            && last.cull_mode == cull_mode
            && last.negative_determinant == negative_determinant
            && last.first + last.count == first
        {
            last.count += 3;
        } else {
            ranges.push(rhi::FRHICardRange {
                cull_mode,
                negative_determinant,
                instance,
                first,
                count: 3,
            });
        }
    }

    /// Return the original contiguous index interval before per-view culling.
    pub(super) fn range(&self) -> (u32, u32) {
        (self.first, self.count)
    }

    /// Merge adjacent visible spans without crossing material or triangle boundaries.
    pub(super) fn visible(
        &self,
        volume: &FConvexVolume,
        origin: [f32; 3],
        visible: bool,
    ) -> Vec<Range<u32>> {
        let mut ranges: Vec<Range<u32>> = Vec::new();
        if !visible || self.count == 0 {
            return ranges;
        }
        if self.bounds.is_empty() {
            ranges.push(self.first..self.first + self.count);
            return ranges;
        }
        let mut begin = self.first;
        for block in &self.bounds {
            if block.intersects(volume, origin) {
                if let Some(last) = ranges.last_mut()
                    && last.end == begin
                {
                    last.end = block.end;
                } else {
                    ranges.push(begin..block.end);
                }
            }
            begin = block.end;
        }
        ranges
    }
}

/// Share complete vertex instances without welding normals or texture seams.
#[derive(Default)]
pub(super) struct FMeshDrawCommandBuilder {
    geometry: FRHIIndexedGeometry,
    cache: Vec<[u32; 2]>,
}

impl FMeshDrawCommandBuilder {
    const SETS: usize = 8192;

    /// Reserve triangle indices separately from the unique vertex storage.
    pub(super) fn reserve(&mut self, triangles: usize) -> Result<(), String> {
        let corners = triangles.checked_mul(3).ok_or("Corner count overflow")?;
        let end = self
            .len()
            .checked_add(corners)
            .ok_or("Index range overflow")?;
        if end > u32::MAX as usize / 4 {
            return Err(format!(
                "Index buffer exceeds D3D12 limits at {end} corners"
            ));
        }
        self.geometry
            .indices
            .try_reserve(corners)
            .map_err(|e| format!("Reserve {corners} indices: {e}"))?;
        self.geometry
            .vertices
            .try_reserve(corners / 6)
            .map_err(|e| format!("Reserve vertex instances: {e}"))?;
        if self.cache.is_empty() {
            self.cache.resize(Self::SETS, [u32::MAX; 2]);
        }
        Ok(())
    }

    /// Mix all axes including aligned coordinates and distant translated positions.
    fn slot(position: [f32; 3]) -> usize {
        let [x, y, z] = position.map(f32::to_bits);
        let key = x ^ y.rotate_left(11) ^ z.rotate_left(22);
        let hash = (key ^ (key >> 16)).wrapping_mul(0x9e3779b1);
        (hash as usize) >> (32 - Self::SETS.trailing_zeros())
    }

    /// Keep the two most recent attribute variants while preserving triangle order.
    pub(super) fn push(&mut self, vertex: FGBufferVertex) {
        self.push_extended(vertex, None);
    }

    /// Append a vertex with optional extended UV channels beyond the primary ExtraUV pair.
    pub(super) fn push_extended(
        &mut self,
        vertex: FGBufferVertex,
        extended: Option<[[f32; 4]; 3]>,
    ) {
        let pair = &mut self.cache[Self::slot(vertex.position)];
        let vertices = &mut self.geometry.vertices;
        let ext_uvs = &mut self.geometry.extended_uvs;
        if extended.is_some() && ext_uvs.len() < vertices.len() {
            ext_uvs.resize(vertices.len(), [[0.; 4]; 3]);
        }
        let ext_val = extended.unwrap_or_default();
        for i in 0..2 {
            let matches_base = vertices.get(pair[i] as usize) == Some(&vertex);
            let matches_ext = ext_uvs.is_empty() || ext_uvs.get(pair[i] as usize) == Some(&ext_val);
            if matches_base && matches_ext {
                self.geometry.indices.push(pair[i]);
                if i != 0 {
                    pair.swap(0, 1);
                }
                return;
            }
        }
        let index = vertices.len() as u32;
        vertices.push(vertex);
        if !ext_uvs.is_empty() {
            ext_uvs.push(ext_val);
        }
        *pair = [index, pair[0]];
        self.geometry.indices.push(index);
    }

    /// Report the draw cursor in indices, independent of vertex reuse.
    pub(super) fn len(&self) -> usize {
        self.geometry.indices.len()
    }

    /// Partition large draws into bounded spans without changing source triangle order.
    pub(super) fn command(&self, start: usize, cull: bool) -> FMeshDrawCommand {
        const BLOCK: usize = 256 * 3;
        let indices = &self.geometry.indices[start..];
        let mut command = FMeshDrawCommand {
            first: start as u32,
            count: indices.len() as u32,
            bounds: Vec::new(),
            card_ranges: Vec::new(),
            main_ranges: Vec::new(),
            shadow_ranges: Vec::new(),
        };
        if !cull || indices.is_empty() {
            return command;
        }
        let mut cursor = start;
        command.bounds.reserve(indices.len().div_ceil(BLOCK));
        for slice in indices.chunks(BLOCK) {
            cursor += slice.len();
            let mut bounds = FDrawBounds {
                min: [f32::INFINITY; 3],
                max: [f32::NEG_INFINITY; 3],
                end: cursor as u32,
            };
            for &index in slice {
                bounds.include(self.geometry.vertices[index as usize].position);
            }
            command.bounds.push(bounds);
        }
        command
    }

    /// Seal the geometry for sharing between views.
    pub(super) fn finish(self) -> FRHIIndexedGeometry {
        self.geometry
    }
}
