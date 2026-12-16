/// Visibility of a single instance prior to material classification.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub struct FRayTracingInstanceMaskAndFlags {
    mask: u8,
    pub disable_triangle_culling: bool,
    pub reverse_culling: bool,
    pub first_person_world_space: bool,
    pub dynamic_geometry: bool,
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
    pub stream: FRayTracingVertexRange,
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
    ordered: Vec<(FSectionKey, Vec<FLeaf>)>,
    last: Option<(FSectionKey, FSegmentIndex)>,
}

impl FInstanceGroups {
    /// Reuse the preceding bin for the common case of contiguous leaves of a single instance.
    fn add(&mut self, key: FSectionKey, row: FLeaf) {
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
        let owner = if source.local.as_ref().is_some_and(|local| local.standalone) {
            if owner != u32::MAX
                || source.instance_masks.len() != 1
                || source.scene_base != FRayTracingSceneInstanceId::INVALID
            {
                return Err(format!("Invalid standalone primitive at row {row}"));
            }
            0
        } else {
            owner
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
        let mut ordinal = 0;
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
                    groups.add(
                        key,
                        FLeaf {
                            row: row as u32,
                            ordinal,
                        },
                    )
                }
                ordinal += 1;
                row += source.stride;
            }
        }
        if let Some(local) = &source.local
            && (local.face_order.len() != ordinal
                || local.instances.len() != source.instance_masks.len())
        {
            return Err(format!(
                "Invalid geometry mapping for {ordinal} leaves and {} owners",
                source.instance_masks.len()
            ));
        }
        if let Some(dynamic) = &source.dynamic
            && dynamic.len() != ordinal
        {
            return Err(format!(
                "Expected {ordinal} deformed triangles, found {}",
                dynamic.len()
            ));
        }
        Ok(groups)
    }
}

#[derive(Clone, Copy)]
struct FLeaf {
    row: u32,
    ordinal: usize,
}

/// Select the index width once per LOD from its maximum referenced vertex.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FRayTracingIndexBuffer {
    Uint16(u32),
    Uint32(u32),
}

/// Separate triangle table offsets from physical position and index ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FRayTracingVertexRange {
    World {
        first_triangle: u32,
    },
    Indexed {
        first_vertex: u32,
        num_vertices: u32,
        first_index: FRayTracingIndexBuffer,
    },
}

/// Identify immutable buffers by allocation within one borrowed scene build.
#[derive(Clone, Copy)]
struct FMeshBuffers<'a> {
    positions: &'a [[f32; 3]],
    indices: &'a [u32],
}

impl PartialEq for FMeshBuffers<'_> {
    /// Treat different revisions as separate geometry even if their index counts match.
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.positions, other.positions) && std::ptr::eq(self.indices, other.indices)
    }
}

impl Eq for FMeshBuffers<'_> {}

impl std::hash::Hash for FMeshBuffers<'_> {
    /// Hash borrowed buffer identities without reading all vertices on each instance.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::ptr::hash(self.positions, state);
        std::ptr::hash(self.indices, state);
    }
}

struct FMeshUpload {
    first_vertex: u32,
    num_vertices: u32,
    narrow: bool,
    sections: std::collections::HashMap<Box<[u32]>, FRayTracingIndexBuffer>,
}

#[derive(Default)]
struct FGeometryUploads<'a> {
    meshes: std::collections::HashMap<FMeshBuffers<'a>, FMeshUpload>,
}

impl FMeshUpload {
    /// Validate one shared LOD and reserve its position stream.
    fn create(
        mesh: FMeshBuffers<'_>,
        scene: &mut FRayTracingSceneBuildParams,
    ) -> Result<Self, String> {
        if mesh.positions.is_empty() || mesh.positions.as_flattened().iter().any(|x| !x.is_finite())
        {
            return Err("Empty or non-finite local vertex buffer".into());
        }
        let maximum = mesh
            .indices
            .iter()
            .copied()
            .max()
            .ok_or("Missing triangle indices")?;
        if !mesh.indices.len().is_multiple_of(3) || maximum as usize >= mesh.positions.len() {
            return Err("Invalid local triangle index stream".into());
        }
        let first_vertex =
            u32::try_from(scene.positions.len()).map_err(|e| format!("DXR vertex offset: {e}"))?;
        let num_vertices =
            u32::try_from(mesh.positions.len()).map_err(|e| format!("DXR vertex count: {e}"))?;
        first_vertex
            .checked_add(num_vertices)
            .ok_or("Shared vertex pool overflow")?;
        scene.positions.extend_from_slice(mesh.positions);
        Ok(Self {
            first_vertex,
            num_vertices,
            narrow: maximum <= u32::from(u16::MAX),
            sections: Default::default(),
        })
    }

    /// Store one physical index range for each distinct visible subset of an asset.
    fn section(
        &mut self,
        mesh: FMeshBuffers<'_>,
        ids: Vec<u32>,
        scene: &mut FRayTracingSceneBuildParams,
    ) -> Result<FRayTracingVertexRange, String> {
        let first_index = if let Some(&offset) = self.sections.get(ids.as_slice()) {
            offset
        } else {
            let count =
                u32::try_from(ids.len()).map_err(|e| format!("Index triangle count: {e}"))?;
            let length = if self.narrow {
                scene.indices16.len()
            } else {
                scene.indices.len()
            };
            let start = u32::try_from(length).map_err(|e| format!("Index pool offset: {e}"))?;
            count
                .checked_mul(3)
                .and_then(|n| start.checked_add(n))
                .ok_or("Shared index pool overflow")?;
            let triangles = ids.iter().map(|&id| {
                let begin = id as usize * 3;
                &mesh.indices[begin..begin + 3]
            });
            let offset = if self.narrow {
                scene
                    .indices16
                    .extend(triangles.flatten().map(|&index| index as u16));
                FRayTracingIndexBuffer::Uint16(start)
            } else {
                scene.indices.extend(triangles.flatten().copied());
                FRayTracingIndexBuffer::Uint32(start)
            };
            self.sections.insert(ids.into_boxed_slice(), offset);
            offset
        };
        Ok(FRayTracingVertexRange::Indexed {
            first_vertex: self.first_vertex,
            num_vertices: self.num_vertices,
            first_index,
        })
    }
}

impl<'a> FGeometryUploads<'a> {
    /// Restore source face ordering after each world hierarchy independently reordered its leaves.
    fn indexed(
        &mut self,
        scene: &mut FRayTracingSceneBuildParams,
        instance: crate::FRayTracingGeometryInstance<'a>,
        order: &[usize],
        leaves: &mut [FLeaf],
    ) -> Result<FRayTracingVertexRange, String> {
        let mesh = FMeshBuffers {
            positions: instance.positions,
            indices: instance.indices,
        };
        let upload = match self.meshes.entry(mesh) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert(
                FMeshUpload::create(mesh, scene).map_err(|e| format!("Upload local LOD: {e}"))?,
            ),
        };
        leaves.sort_unstable_by_key(|leaf| order[leaf.ordinal]);
        let mut ids = Vec::with_capacity(leaves.len());
        for leaf in leaves {
            let face = order[leaf.ordinal];
            let id = face
                .checked_sub(instance.first_face)
                .filter(|&id| id < mesh.indices.len() / 3)
                .ok_or_else(|| format!("Leaf {} maps outside instance at face {face}", leaf.row))?;
            let id = u32::try_from(id).map_err(|e| format!("Local face {face}: {e}"))?;
            if ids.last() == Some(&id) {
                return Err(format!("Duplicate local face {id} in segment"));
            }
            ids.push(id);
        }
        upload
            .section(mesh, ids, scene)
            .map_err(|e| format!("Index local section: {e}"))
    }
}

const IDENTITY: [[f64; 4]; 3] = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];

/// The all-ones hardware instance ID denotes geometry without a scene allocation.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct FRayTracingSceneInstanceId(u32);

impl FRayTracingSceneInstanceId {
    pub const INVALID: Self = Self(0x00ff_ffff);

    /// Validate the compact DXR identity before adding any component-local offset.
    pub fn new(value: u32) -> Result<Self, String> {
        if value >= Self::INVALID.0 {
            return Err(format!(
                "Scene instance {value} exceeds the available 24-bit ID range"
            ));
        }
        Ok(Self(value))
    }

    /// Encode the instance independently of its visibility mask and SBT contribution.
    pub fn raw(self) -> u32 {
        self.0
    }

    /// Preserve holes introduced by hidden instances and sections that were culled.
    fn resolve(self, owner: FInstanceIndex) -> Result<Self, String> {
        if self == Self::INVALID || owner.0 == u32::MAX {
            return Ok(Self::INVALID);
        }
        let value = self
            .0
            .checked_add(owner.0)
            .ok_or("Scene instance addition overflow")?;
        Self::new(value).map_err(|e| format!("Resolve owner {} from {}: {e}", owner.0, self.0))
    }
}

/// Keep the hardware transform and the GPU scene table entry together during batching.
#[derive(Clone, Copy)]
pub struct FRayTracingInstance {
    pub id: FRayTracingSceneInstanceId,
    pub transform: [[f64; 4]; 3],
}

impl FRayTracingInstance {
    /// Concatenate the primary view translation without modifying the object-space basis.
    pub fn local_to_translated_world(&self, pre_view_translation: [f32; 3]) -> [[f32; 4]; 3] {
        std::array::from_fn(|index| {
            let mut row = self.transform[index];
            row[3] += f64::from(pre_view_translation[index]);
            row.map(|value| value as f32)
        })
    }
}

/// Keep local primitive addresses distinct from global shader table indices.
#[derive(Default)]
pub struct FRayTracingSceneBuildParams {
    pub vertices: Vec<[[f32; 3]; 3]>,
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub indices16: Vec<u16>,
    instances: Vec<FRayTracingInstance>,
    pub segments: Vec<FRayTracingGeometrySegment>,
    instance_ends: Vec<FSegmentIndex>,
    records: Vec<[u32; 2]>,
}

/// Store every inline geometry address in 32-bit words relative to the same SRV.
pub struct FRayTracingGeometryBuffer {
    pub words: Vec<u32>,
    pub world: u32,
    pub positions: u32,
    pub indices: u32,
    pub indices16: u32,
}

impl FRayTracingGeometryBuffer {
    /// Assign a contiguous range without narrowing any offset before checking the full allocation.
    fn reserve(cursor: &mut usize, count: usize) -> Result<u32, String> {
        let base = *cursor;
        *cursor = base
            .checked_add(count)
            .ok_or("Geometry pool size overflow")?;
        u32::try_from(base).map_err(|e| format!("Geometry address {base}: {e}"))
    }

    /// Use one pair of uint2 entries per section followed by one uint2 per material leaf.
    fn create(scene: &FRayTracingSceneBuildParams) -> Result<Self, String> {
        let mut cursor = scene
            .segments
            .len()
            .checked_mul(4)
            .ok_or("Hit group header overflow")?;
        let records = Self::reserve(&mut cursor, scene.records.len() * 2)
            .map_err(|e| format!("Reserve material records: {e}"))?;
        let world = Self::reserve(&mut cursor, scene.vertices.len() * 9)
            .map_err(|e| format!("Reserve non-indexed triangles: {e}"))?;
        let positions = Self::reserve(&mut cursor, scene.positions.len() * 3)
            .map_err(|e| format!("Reserve local vertices: {e}"))?;
        let indices = Self::reserve(&mut cursor, scene.indices.len())
            .map_err(|e| format!("Reserve triangle indices: {e}"))?;
        let indices16 = Self::reserve(&mut cursor, scene.indices16.len().div_ceil(2))
            .map_err(|e| format!("Reserve narrow triangle indices: {e}"))?;
        let size = cursor
            .checked_next_multiple_of(2)
            .ok_or("Ray geometry alignment overflow")?;
        u32::try_from(size * 4)
            .map_err(|e| format!("Ray geometry exceeds shader byte address space: {e}"))?;
        let mut words = Vec::new();
        words
            .try_reserve_exact(size)
            .map_err(|e| format!("Reserve {size} ray geometry words: {e}"))?;
        for segment in &scene.segments {
            words.extend([
                records / 2 + segment.first_primitive,
                segment.num_primitives,
            ]);
            match segment.stream {
                FRayTracingVertexRange::World { first_triangle } => {
                    words.extend([world + 9 * first_triangle, u32::MAX]);
                }
                FRayTracingVertexRange::Indexed {
                    first_vertex,
                    first_index,
                    ..
                } => {
                    let address = match first_index {
                        FRayTracingIndexBuffer::Uint16(first) => (indices16 * 4 + first * 2) | 1,
                        FRayTracingIndexBuffer::Uint32(first) => (indices + first) * 4,
                    };
                    words.extend([positions + 3 * first_vertex, address]);
                }
            }
        }
        words.extend_from_slice(scene.records.as_flattened());
        words.extend(
            scene
                .vertices
                .as_flattened()
                .as_flattened()
                .iter()
                .map(|v| v.to_bits()),
        );
        words.extend(scene.positions.as_flattened().iter().map(|v| v.to_bits()));
        words.extend_from_slice(&scene.indices);
        let (pairs, tail) = scene.indices16.as_chunks::<2>();
        words.extend(
            pairs
                .iter()
                .map(|[lo, hi]| u32::from(*lo) | (u32::from(*hi) << 16)),
        );
        if let [last] = tail {
            words.push(u32::from(*last));
        }
        words.resize(size, 0);
        Ok(Self {
            words,
            world,
            positions,
            indices,
            indices16,
        })
    }

    /// Share the same two-word view between upload, diagnostics and shader indexing.
    pub fn rows(&self) -> &[[u32; 2]] {
        self.words.as_chunks::<2>().0
    }
}

impl FRayTracingSceneBuildParams {
    /// Gather scene inputs in draw order without sorting material payloads by hash.
    pub fn collect(sources: &[crate::FRHIRayTracingGeometry<'_>]) -> Result<Self, String> {
        let mut scene = Self::default();
        let estimate = sources
            .iter()
            .map(|g| g.source.bytes().len() / 16 / g.stride.max(1))
            .sum::<usize>();
        let mut uploads = FGeometryUploads::default();
        scene
            .records
            .try_reserve(estimate)
            .map_err(|e| format!("Reserve face table: {e}"))?;
        for proxy in sources.chunk_by(|a, b| {
            !a.instance_masks.is_empty()
                && std::sync::Arc::ptr_eq(&a.instance_masks, &b.instance_masks)
        }) {
            scene
                .append_proxy(proxy, &mut uploads)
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

    /// Pair each logical instance with its transform in the exact TLAS submission order.
    pub fn instances(
        &self,
    ) -> impl ExactSizeIterator<Item = (&[FRayTracingGeometrySegment], FRayTracingInstance)> {
        self.geometries().zip(self.instances.iter().copied())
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
    fn append_proxy<'a>(
        &mut self,
        proxy: &[crate::FRHIRayTracingGeometry<'a>],
        uploads: &mut FGeometryUploads<'a>,
    ) -> Result<(), String> {
        let mut owners = std::collections::HashMap::new();
        let mut groups = Vec::new();
        for source in proxy {
            if source.scene_base != proxy[0].scene_base {
                return Err("Material batches reference different GPU scene ranges".into());
            }
            match (&proxy[0].local, &source.local) {
                (None, None) => {}
                (Some(first), Some(next))
                    if std::sync::Arc::ptr_eq(&first.instances, &next.instances) => {}
                _ => return Err("Material batches have inconsistent instance sources".into()),
            }
            self.append(source, uploads, &mut |owner, segment, transform| {
                let index = if owner.0 == u32::MAX {
                    FSegmentIndex(groups.len())
                } else {
                    *owners
                        .entry(owner)
                        .or_insert_with(|| FSegmentIndex(groups.len()))
                };
                if index.0 == groups.len() {
                    groups.push((Vec::<FRayTracingGeometrySegment>::new(), owner, transform));
                }
                groups[index.0].0.push(segment);
            })
            .map_err(|e| format!("Collect material {:#x}: {e}", source.user_data))?;
        }
        for (sections, owner, transform) in groups {
            let id = proxy[0]
                .scene_base
                .resolve(owner)
                .map_err(|e| format!("Bind TLAS scene ID: {e}"))?;
            self.instances.push(FRayTracingInstance { id, transform });
            self.segments.extend(sections);
            self.instance_ends.push(FSegmentIndex(self.segments.len()));
        }
        Ok(())
    }

    /// Retain the original triangle payload order independently from descriptor sorting.
    fn append<'a>(
        &mut self,
        source: &crate::FRHIRayTracingGeometry<'a>,
        uploads: &mut FGeometryUploads<'a>,
        emit: &mut impl FnMut(FInstanceIndex, FRayTracingGeometrySegment, [[f64; 4]; 3]),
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
        for (key, mut faces) in groups.ordered {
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
            let dynamic = key.owner.0 == u32::MAX
                || source.instance_masks[key.owner.0 as usize].dynamic_geometry;
            if dynamic && source.dynamic.is_some() {
                user_data |= 1 << 27;
            }
            let (stream, transform) = if let Some(local) = &source.local
                && !dynamic
            {
                let instance = local.instances[key.owner.0 as usize];
                if instance
                    .transform
                    .as_flattened()
                    .iter()
                    .any(|x| !x.is_finite())
                {
                    return Err(format!("Non-finite transform for instance {}", key.owner.0));
                }
                let stream = uploads
                    .indexed(self, instance, local.face_order, &mut faces)
                    .map_err(|e| format!("Prepare instance {}: {e}", key.owner.0))?;
                (stream, instance.transform)
            } else {
                let first_triangle = u32::try_from(self.vertices.len())
                    .map_err(|e| format!("World triangle base: {e}"))?;
                for face in &faces {
                    let triangle = if let Some(positions) =
                        source.dynamic.as_ref().filter(|_| dynamic)
                    {
                        let triangle = positions[face.ordinal];
                        if triangle.as_flattened().iter().any(|v| !v.is_finite()) {
                            return Err(format!("Non-finite deformed triangle {}", face.ordinal));
                        }
                        triangle
                    } else {
                        Self::vertices_at(rows, face.row as usize)
                            .map_err(|e| format!("Read world triangle {}: {e}", face.row))?
                    };
                    self.vertices.push(triangle);
                }
                (FRayTracingVertexRange::World { first_triangle }, IDENTITY)
            };
            emit(
                key.owner,
                FRayTracingGeometrySegment {
                    stream,
                    first_primitive,
                    num_primitives,
                    mask: key.mask,
                    disable_triangle_culling: key.disable_triangle_culling,
                    reverse_culling: key.reverse_culling,
                    opaque: key.opaque,
                },
                transform,
            );
            self.records
                .extend(faces.into_iter().map(|face| [user_data, face.row]));
        }
        Ok(())
    }

    /// Build the face lookup and hardware vertex streams in a single immutable allocation.
    pub fn shader_table(&self) -> Result<FRayTracingGeometryBuffer, String> {
        FRayTracingGeometryBuffer::create(self)
            .map_err(|e| format!("Pack ray tracing geometry: {e}"))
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
