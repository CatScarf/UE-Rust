use ue_core::archive::FArchive;

const INFLUENCES: usize = 12;
const UV_SETS: usize = 4;

#[derive(Debug)]
pub struct FSoftSkinVertex {
    pub position: [f32; 3],
    pub tangent_x: [f32; 3],
    pub tangent_y: [f32; 3],
    pub tangent_z: [f32; 4],
    pub uvs: [[f32; 2]; UV_SETS],
    pub color: [u8; 4],
    pub influence_bones: [u16; INFLUENCES],
    pub influence_weights: [u16; INFLUENCES],
}

impl FSoftSkinVertex {
    const SIZE: usize = (3 + 3 + 3 + 4 + UV_SETS * 2) * 4 + 4 + INFLUENCES * 4;

    /// Decode a current editor soft vertex with four UV sets and high-precision skin weights.
    fn read(ar: &mut FArchive<'_>) -> Result<Self, String> {
        let position = floats(ar).map_err(|e| format!("Position: {e}"))?;
        let tangent_x = floats(ar).map_err(|e| format!("Tangent X: {e}"))?;
        let tangent_y = floats(ar).map_err(|e| format!("Tangent Y: {e}"))?;
        let tangent_z = floats(ar).map_err(|e| format!("Tangent Z: {e}"))?;
        let mut uvs = [[0.; 2]; UV_SETS];
        for uv in &mut uvs {
            *uv = floats(ar).map_err(|e| format!("Vertex UV: {e}"))?
        }
        let color = ar
            .take(4)
            .map_err(|e| format!("Read vertex color: {e}"))?
            .try_into()
            .map_err(|e| format!("Vertex color: {e}"))?;
        let influence_bones = shorts(ar).map_err(|e| format!("Influence indices: {e}"))?;
        let influence_weights = shorts(ar).map_err(|e| format!("Influence weights: {e}"))?;
        Ok(Self {
            position,
            tangent_x,
            tangent_y,
            tangent_z,
            uvs,
            color,
            influence_bones,
            influence_weights,
        })
    }
}

/// Read finite packed floating point components without unaligned loads.
fn floats<const N: usize>(ar: &mut FArchive<'_>) -> Result<[f32; N], String> {
    let bytes = ar
        .take(4 * N)
        .map_err(|e| format!("Read {N} floats: {e}"))?;
    let mut out = [0.; N];
    for (dst, &raw) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *dst = f32::from_le_bytes(raw);
        if !dst.is_finite() {
            return Err("Nonfinite vertex component".into());
        }
    }
    Ok(out)
}

/// Decode fixed little-endian arrays of unsigned shorts.
fn shorts<const N: usize>(ar: &mut FArchive<'_>) -> Result<[u16; N], String> {
    let bytes = ar
        .take(2 * N)
        .map_err(|e| format!("Read {N} shorts: {e}"))?;
    let mut out = [0; N];
    for (dst, &raw) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *dst = u16::from_le_bytes(raw)
    }
    Ok(out)
}

/// Validate the two strip flags before consuming an editor-only structure.
pub(super) fn editor_flags(ar: &mut FArchive<'_>) -> Result<u8, String> {
    let flags = ar.take(2).map_err(|e| format!("Strip flags: {e}"))?;
    if flags[0] & 3 != 0 {
        return Err(format!("Editor or render data stripped: {flags:?}"));
    }
    Ok(flags[1])
}

#[derive(Debug)]
pub struct FSkelMeshSection {
    pub material_index: usize,
    pub base_index: usize,
    pub triangles: usize,
    pub base_vertex: usize,
    pub vertices: Vec<FSoftSkinVertex>,
    pub bone_map: Vec<u16>,
    pub max_influences: usize,
    pub cast_shadow: bool,
    pub visible_in_ray_tracing: bool,
    pub disabled: bool,
    pub original_section: i32,
    pub parent_section: i32,
}

impl FSkelMeshSection {
    /// Read section flags and local vertex buffers before resolving the bone palette.
    fn read(
        ar: &mut FArchive<'_>,
        wire: bool,
        bones: usize,
        materials: usize,
    ) -> Result<Self, String> {
        editor_flags(ar).map_err(|e| format!("Section flags: {e}"))?;
        let [material] = shorts(ar).map_err(|e| format!("Section material: {e}"))?;
        let material_index = usize::from(material);
        if material_index >= materials {
            return Err(format!(
                "Material {material_index} outside {materials} slots"
            ));
        }
        let base_index = ar
            .count("base index")
            .map_err(|e| format!("Index start: {e}"))?;
        let triangles = ar
            .count("triangle count")
            .map_err(|e| format!("Triangles: {e}"))?;
        if wire {
            ar.take(8).map_err(|e| format!("Wireframe range: {e}"))?;
        }
        ar.boolean()
            .map_err(|e| format!("Recompute tangent flag: {e}"))?;
        ar.take(1).map_err(|e| format!("Tangent color mask: {e}"))?;
        let cast_shadow = ar.boolean().map_err(|e| format!("Cast shadow: {e}"))?;
        let visible_in_ray_tracing = ar
            .boolean()
            .map_err(|e| format!("Ray tracing visibility: {e}"))?;
        let base_vertex = ar
            .count("base vertex")
            .map_err(|e| format!("Vertex start: {e}"))?;
        let count = ar
            .count("soft vertices")
            .map_err(|e| format!("Vertex count: {e}"))?;
        let bytes = ar
            .take(
                count
                    .checked_mul(FSoftSkinVertex::SIZE)
                    .ok_or("Vertex byte count overflow")?,
            )
            .map_err(|e| format!("Vertex stream: {e}"))?;
        let mut data = FArchive::new(bytes);
        let mut vertices = Vec::with_capacity(count);
        for i in 0..count {
            vertices
                .push(FSoftSkinVertex::read(&mut data).map_err(|e| format!("Vertex {i}: {e}"))?);
        }
        ar.boolean()
            .map_err(|e| format!("Bone-index width flag: {e}"))?;
        let n = ar
            .count("section bones")
            .map_err(|e| format!("Bone map: {e}"))?;
        if n > bones {
            return Err(format!("Palette of {n} exceeds {bones} bones"));
        }
        let mut bone_map = Vec::with_capacity(n);
        for _ in 0..n {
            let [bone] = shorts(ar).map_err(|e| format!("Read palette bone: {e}"))?;
            if usize::from(bone) >= bones {
                return Err(format!("Unknown mesh bone {bone}"));
            }
            bone_map.push(bone)
        }
        let declared = ar
            .count("section vertices")
            .map_err(|e| format!("Section vertex count: {e}"))?;
        let max_influences = ar
            .count("max influences")
            .map_err(|e| format!("Section influences: {e}"))?;
        if declared != count || max_influences > INFLUENCES {
            return Err(format!(
                "Invalid section layout {declared}/{count}, {max_influences} influences"
            ));
        }
        Self::validate_weights(&vertices, &bone_map, max_influences)
            .map_err(|e| format!("Section weights: {e}"))?;
        Self::cloth(ar).map_err(|e| format!("Section cloth: {e}"))?;
        Self::overlaps(ar, count).map_err(|e| format!("Vertex overlap table: {e}"))?;
        let disabled = ar.boolean().map_err(|e| format!("Disabled section: {e}"))?;
        ar.i32("generate up to LOD")
            .map_err(|e| format!("Generation limit: {e}"))?;
        let original_section = ar
            .i32("original section")
            .map_err(|e| format!("Original section: {e}"))?;
        let parent_section = ar
            .i32("chunk parent")
            .map_err(|e| format!("Chunk parent: {e}"))?;
        Ok(Self {
            material_index,
            base_index,
            triangles,
            base_vertex,
            vertices,
            bone_map,
            max_influences,
            cast_shadow,
            visible_in_ray_tracing,
            disabled,
            original_section,
            parent_section,
        })
    }

    /// Verify weighted indices before they are used in the per-frame skinning loop.
    fn validate_weights(
        vertices: &[FSoftSkinVertex],
        map: &[u16],
        limit: usize,
    ) -> Result<(), String> {
        for (i, vertex) in vertices.iter().enumerate() {
            let mut total = 0_u32;
            for (j, (&bone, &weight)) in vertex
                .influence_bones
                .iter()
                .zip(&vertex.influence_weights)
                .enumerate()
            {
                if weight == 0 {
                    continue;
                }
                if j >= limit || usize::from(bone) >= map.len() {
                    return Err(format!("Invalid vertex {i} influence {j} -> {bone}"));
                }
                total += u32::from(weight);
            }
            if total != u32::from(u16::MAX) {
                return Err(format!("Invalid vertex {i} weight sum {total}"));
            }
        }
        Ok(())
    }

    /// Consume clothing references on unbound sections and reject unsupported simulation maps.
    fn cloth(ar: &mut FArchive<'_>) -> Result<(), String> {
        let lods = ar
            .count("cloth LODs")
            .map_err(|e| format!("Cloth mapping count: {e}"))?;
        for i in 0..lods {
            let n = ar
                .count("cloth mappings")
                .map_err(|e| format!("Cloth LOD {i}: {e}"))?;
            if n != 0 {
                return Err(format!("Cloth LOD {i} requires {n} simulation mappings"));
            }
        }
        Self::clothing_reference(ar).map_err(|e| format!("Cloth binding: {e}"))
    }

    /// Read the legacy clothing index, asset GUID and bound LOD.
    fn clothing_reference(ar: &mut FArchive<'_>) -> Result<(), String> {
        ar.take(2).map_err(|e| format!("Cloth asset index: {e}"))?;
        ar.guid().map_err(|e| format!("Cloth asset GUID: {e}"))?;
        ar.i32("cloth LOD")
            .map_err(|e| format!("Cloth LOD index: {e}"))?;
        Ok(())
    }

    /// Validate local seam references without retaining a second adjacency representation.
    fn overlaps(ar: &mut FArchive<'_>, vertices: usize) -> Result<(), String> {
        let pairs = ar
            .count("overlaps")
            .map_err(|e| format!("Overlap count: {e}"))?;
        if pairs > vertices {
            return Err(format!("{pairs} overlap keys for {vertices} vertices"));
        }
        for i in 0..pairs {
            let vertex = ar
                .count("overlap key")
                .map_err(|e| format!("Overlap {i}: {e}"))?;
            let n = ar
                .count("neighbor count")
                .map_err(|e| format!("Neighbors of {vertex}: {e}"))?;
            if vertex >= vertices || n > vertices {
                return Err(format!("Invalid seam {vertex}, size {n}"));
            }
            for _ in 0..n {
                let other = ar
                    .count("neighbor")
                    .map_err(|e| format!("Seam {vertex}: {e}"))?;
                if other >= vertices {
                    return Err(format!("Invalid seam neighbor {other}"));
                }
            }
        }
        Ok(())
    }

    /// Read the editable section metadata stored before the index buffer.
    fn user_data(ar: &mut FArchive<'_>) -> Result<(), String> {
        ar.i32("source section")
            .map_err(|e| format!("Source slot: {e}"))?;
        editor_flags(ar).map_err(|e| format!("Source flags: {e}"))?;
        ar.boolean().map_err(|e| format!("Source tangent: {e}"))?;
        ar.take(1)
            .map_err(|e| format!("Source tangent mask: {e}"))?;
        for name in ["shadow", "ray tracing", "disabled"] {
            ar.boolean().map_err(|e| format!("Source {name}: {e}"))?;
        }
        ar.i32("generation limit")
            .map_err(|e| format!("Source LOD limit: {e}"))?;
        Self::clothing_reference(ar).map_err(|e| format!("Source clothing: {e}"))
    }
}

pub struct FSkeletalMeshLODModel {
    pub sections: Vec<FSkelMeshSection>,
    pub indices: Vec<u32>,
    pub vertex_count: usize,
    pub active_bones: Vec<u16>,
}

impl FSkeletalMeshLODModel {
    /// Decode an imported editor LOD through its active bone set.
    pub(super) fn read(
        ar: &mut FArchive<'_>,
        wire: bool,
        bones: usize,
        materials: usize,
    ) -> Result<Self, String> {
        editor_flags(ar).map_err(|e| format!("LOD flags: {e}"))?;
        let n = ar
            .count("sections")
            .map_err(|e| format!("Section count: {e}"))?;
        let mut sections = Vec::new();
        let mut vertex_count = 0;
        for i in 0..n {
            let section = FSkelMeshSection::read(ar, wire, bones, materials)
                .map_err(|e| format!("Section {i}: {e}"))?;
            if section.base_vertex != vertex_count {
                return Err(format!(
                    "Noncontiguous section {i} at {}",
                    section.base_vertex
                ));
            }
            vertex_count += section.vertices.len();
            sections.push(section)
        }
        let edits = ar
            .count("user sections")
            .map_err(|e| format!("Section settings: {e}"))?;
        for i in 0..edits {
            FSkelMeshSection::user_data(ar).map_err(|e| format!("Section override {i}: {e}"))?;
        }
        let count = ar
            .count("indices")
            .map_err(|e| format!("Index count: {e}"))?;
        let data = ar
            .take(count * 4)
            .map_err(|e| format!("Index buffer: {e}"))?;
        let indices: Vec<u32> = data
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_le_bytes)
            .collect();
        for (i, section) in sections.iter().enumerate() {
            let range = section.base_index..section.base_index + 3 * section.triangles;
            let slots = section.base_vertex..section.base_vertex + section.vertices.len();
            let slice = indices
                .get(range)
                .ok_or_else(|| format!("Invalid section {i} index range"))?;
            if slice.iter().any(|&id| !slots.contains(&(id as usize))) {
                return Err(format!("Index outside section {i}"));
            }
        }
        if wire {
            let lines = ar
                .count("wire indices")
                .map_err(|e| format!("Wireframe count: {e}"))?;
            ar.take(lines * 4)
                .map_err(|e| format!("Wireframe indices: {e}"))?;
        }
        let active = ar
            .count("active bones")
            .map_err(|e| format!("Active bone count: {e}"))?;
        let mut active_bones = Vec::new();
        for i in 0..active {
            let [bone] = shorts(ar).map_err(|e| format!("Active bone {i}: {e}"))?;
            if usize::from(bone) >= bones {
                return Err(format!("Unknown active bone {bone}"));
            }
            active_bones.push(bone)
        }
        Ok(Self {
            sections,
            indices,
            vertex_count,
            active_bones,
        })
    }
}
