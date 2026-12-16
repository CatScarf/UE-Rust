#[path = "MeshAttributeArray.rs"]
mod attributes;
#[path = "MeshDescriptionLegacy.rs"]
mod legacy;
use attributes::Attribute;
use std::collections::{BTreeMap, BTreeSet};
use ue_core::archive::FArchive;

struct Elements<'a> {
    count: usize,
    attrs: BTreeMap<String, Attribute<'a>>,
}

impl<'a> Elements<'a> {
    /// Check the element occupancy mask before loading its fixed-width attributes.
    fn read(ar: &mut FArchive<'a>, indexed: bool) -> Result<Self, String> {
        let count = ar
            .count("capacity")
            .map_err(|e| format!("Element capacity failed: {e}"))?;
        let bits = ar
            .take(4 * count.div_ceil(32))
            .map_err(|e| format!("Element bitmap failed: {e}"))?;
        let holes = ar
            .count("holes")
            .map_err(|e| format!("Hole count failed: {e}"))?;
        let rows = ar
            .count("rows")
            .map_err(|e| format!("Row count failed: {e}"))?;
        if holes != 0
            || count != rows
            || count > 4_000_000
            || bits.iter().map(|b| b.count_ones() as usize).sum::<usize>() != count
        {
            return Err(format!(
                "Unsupported sparse or invalid element array of {count} rows"
            ));
        }
        let fields = ar
            .count("attributes")
            .map_err(|e| format!("Attribute count failed: {e}"))?;
        let mut attrs = BTreeMap::new();
        for _ in 0..fields {
            let name = ar
                .string()
                .map_err(|e| format!("Attribute key failed: {e}"))?;
            let attr = Attribute::read(ar, count, indexed)
                .map_err(|e| format!("Attribute {name} failed: {e}"))?;
            if attrs.insert(name, attr).is_some() {
                return Err("Duplicate mesh attribute".into());
            }
        }
        Ok(Self { count, attrs })
    }

    /// Require a named field from the serialized element map.
    fn field(&self, name: &str) -> Result<&Attribute<'a>, String> {
        self.attrs
            .get(name)
            .ok_or_else(|| format!("Missing mesh attribute {name}"))
    }
}

#[derive(Default, Clone)]
pub struct FMeshDescription {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[usize; 3]>,
    pub normals: Vec<[[f32; 3]; 3]>,
    pub colors: Vec<[[u8; 4]; 3]>,
    pub tangents: Vec<[[f32; 4]; 3]>,
    pub extra_uvs: Vec<Vec<[[f32; 2]; 3]>>,
    pub uv0: Vec<[[f32; 2]; 3]>,
    pub materials: Vec<String>,
    pub polygon_groups: Vec<usize>,
}

impl FMeshDescription {
    /// Keep the default white stream implicit until the first painted corner is encountered.
    pub fn append_colors(stream: &mut Vec<[[u8; 4]; 3]>, face: usize, rgba: [[u8; 4]; 3]) {
        const WHITE: [[u8; 4]; 3] = [[255; 4]; 3];
        if stream.is_empty() {
            if rgba == WHITE {
                return;
            }
            stream.resize(face, WHITE);
        }
        stream.push(rgba);
    }

    /// Read modern dense element maps and resolve vertex instances to indexed triangles.
    pub fn read(raw: &[u8], fortnite_main: Option<i32>) -> Result<Self, String> {
        Self::read_with_edges(raw, fortnite_main, None)
            .map_err(|e| format!("Read mesh elements: {e}"))
    }

    /// Keep the native hard edge endpoints only for builds that regenerate smooth normals.
    pub fn read_with_edges(
        raw: &[u8],
        fortnite_main: Option<i32>,
        hard: Option<&mut BTreeSet<[usize; 2]>>,
    ) -> Result<Self, String> {
        let indexed = fortnite_main.is_some_and(|v| v >= 257);
        let mut ar = FArchive::new(raw);
        let groups = ar
            .count("element types")
            .map_err(|e| format!("Element map failed: {e}"))?;
        let mut data = BTreeMap::new();
        for _ in 0..groups {
            let key = ar
                .string()
                .map_err(|e| format!("Element key failed: {e}"))?;
            let n = ar
                .count("channels")
                .map_err(|e| format!("{key} channel count failed: {e}"))?;
            for i in 0..n {
                let e = Elements::read(&mut ar, indexed)
                    .map_err(|e| format!("{key} channel {i} failed: {e}"))?;
                if i == 0 && data.insert(key.clone(), e).is_some() {
                    return Err(format!("Duplicate element {key}"));
                }
            }
        }
        if ar.position != raw.len() {
            return Err(format!("Trailing mesh bytes: {}", raw.len() - ar.position));
        }
        if let Some(output) = hard
            && let Some(edges) = data.get("Edges")
            && let Some(mask) = edges
                .attrs
                .get("IsHard")
                .filter(|attr| attr.first.is_some())
        {
            let endpoints = edges
                .field("VertexIndex")
                .map_err(|e| format!("Read edge endpoints: {e}"))?;
            for i in 0..edges.count {
                if mask
                    .row::<1>(5, 1, i)
                    .map_err(|e| format!("Read edge {i} hardness: {e}"))?[0]
                    == 0
                {
                    continue;
                }
                let pair = endpoints
                    .row::<8>(4, 2, i)
                    .map_err(|e| format!("Read edge {i} vertices: {e}"))?;
                let mut ids =
                    [0, 1].map(|j| u32::from_le_bytes(pair.as_chunks::<4>().0[j]) as usize);
                ids.sort_unstable();
                output.insert(ids);
            }
        }
        let vertices = data.get("Vertices").ok_or("Missing Vertices")?;
        let instances = data
            .get("VertexInstances")
            .ok_or("Missing VertexInstances")?;
        let faces = data.get("Triangles").ok_or("Missing Triangles")?;
        let position = vertices
            .field("Position ")
            .map_err(|e| format!("Vertex positions failed: {e}"))?;
        let vertex = instances
            .field("VertexIndex")
            .map_err(|e| format!("Vertex references failed: {e}"))?;
        let color = instances.attrs.get("Color").filter(|a| a.first.is_some());
        let normal = instances.attrs.get("Normal").filter(|a| a.first.is_some());
        let tangent = instances
            .attrs
            .get("Tangent")
            .filter(|a| a.first.is_some())
            .zip(
                instances
                    .attrs
                    .get("BinormalSign")
                    .filter(|a| a.first.is_some()),
            );
        let uv = instances
            .attrs
            .get("TextureCoordinate")
            .filter(|a| a.first.is_some());
        let corners = faces
            .field("VertexInstanceIndex")
            .map_err(|e| format!("Triangle references failed: {e}"))?;
        let group_count = data
            .get("PolygonGroups")
            .ok_or("Missing polygon groups")?
            .count;
        let group = faces
            .field("PolygonGroupIndex")
            .map_err(|e| format!("Triangle groups: {e}"))?;
        let mut polygon_groups = Vec::with_capacity(faces.count);
        let mut positions = Vec::new();
        for i in 0..vertices.count {
            positions.push(
                position
                    .vector::<3>(1, i)
                    .map_err(|e| format!("Position {i} failed: {e}"))?,
            );
        }
        let mut colors = Vec::new();
        let mut triangles = Vec::new();
        let mut normals = Vec::new();
        let mut tangents = Vec::new();
        let mut extra_uvs = Vec::new();
        let mut uv0 = Vec::new();
        for i in 0..faces.count {
            let row = corners
                .row::<12>(4, 3, i)
                .map_err(|e| format!("Triangle {i} failed: {e}"))?;
            let mut indices = [0; 3];
            let mut rgba = [[255; 4]; 3];
            let mut directions = [[0.; 3]; 3];
            let mut basis = [[0.; 4]; 3];
            let mut instances = [0; 3];
            let mut tex = [[0.; 2]; 3];
            for (j, word) in row.as_chunks::<4>().0.iter().enumerate() {
                let index = u32::from_le_bytes(*word) as usize;
                let value = vertex
                    .row::<4>(4, 1, index)
                    .map_err(|e| format!("Triangle {i} corner {j} failed: {e}"))?;
                indices[j] = u32::from_le_bytes(value) as usize;
                if indices[j] >= positions.len() {
                    return Err(format!("Triangle {i} references a missing vertex"));
                }
                if let Some(channel) = color {
                    rgba[j] = channel
                        .color(index)
                        .map_err(|e| format!("Triangle {i} corner {j}: {e}"))?;
                }
                if let Some(channel) = normal {
                    directions[j] = channel
                        .vector::<3>(1, index)
                        .map_err(|e| format!("Vertex instance normal {index}: {e}"))?;
                }
                if let Some((axis, sign)) = tangent {
                    let [x, y, z] = axis
                        .vector::<3>(1, index)
                        .map_err(|e| format!("Vertex instance tangent {index}: {e}"))?;
                    let [w] = sign
                        .vector::<1>(3, index)
                        .map_err(|e| format!("Vertex instance binormal sign {index}: {e}"))?;
                    basis[j] = [x, y, z, w];
                }
                if let Some(channel) = uv {
                    instances[j] = index;
                    tex[j] = channel
                        .vector::<2>(2, index)
                        .map_err(|e| format!("UV {index} failed: {e}"))?;
                }
            }
            let group_id = group
                .row::<4>(4, 1, i)
                .map_err(|e| format!("Triangle {i} polygon group: {e}"))?;
            let index = u32::from_le_bytes(group_id) as usize;
            if index >= group_count {
                return Err(format!(
                    "Triangle {i} references group {index} of {group_count}"
                ));
            }
            polygon_groups.push(index);
            Self::append_colors(&mut colors, triangles.len(), rgba);
            triangles.push(indices);
            if tangent.is_some() {
                tangents.push(basis);
            }
            if normal.is_some() {
                normals.push(directions);
            }
            if let Some(channel) = uv {
                uv0.push(tex);
                channel
                    .append_uvs(&mut extra_uvs, instances)
                    .map_err(|e| format!("Triangle {i} UVs: {e}"))?;
            }
        }
        let mut materials = data
            .remove("PolygonGroups")
            .and_then(|mut g| g.attrs.remove("ImportedMaterialSlotName"))
            .map_or_else(Vec::new, |attr| attr.names);
        if materials.is_empty() {
            materials.resize(group_count, String::new())
        }
        if materials.len() != group_count {
            return Err(format!(
                "{} material names for {group_count} polygon groups",
                materials.len()
            ));
        }
        Ok(Self {
            polygon_groups,
            positions,
            triangles,
            colors,
            normals,
            tangents,
            uv0,
            extra_uvs,
            materials,
        })
    }
}
