use super::{Attribute, Elements, FMeshDescription};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

struct FMeshElementArray<'a> {
    mask: &'a [u8],
    capacity: usize,
}

impl<'a> FMeshElementArray<'a> {
    /// Read the TSparseArray allocation flags without treating deleted rows as serialized elements.
    fn read(ar: &mut FArchive<'a>) -> Result<Self, String> {
        let capacity = ar
            .count("element slots")
            .map_err(|e| format!("Sparse capacity: {e}"))?;
        if capacity > 4_000_000 {
            return Err(format!("Excessive mesh capacity {capacity}"));
        }
        let mask = ar
            .take(4 * capacity.div_ceil(32))
            .map_err(|e| format!("Sparse flags: {e}"))?;
        Ok(Self { mask, capacity })
    }

    /// Test the original element ID against the allocation mask.
    fn contains(&self, index: usize) -> bool {
        index < self.capacity && self.mask[index / 8] & (1 << (index % 8)) != 0
    }

    /// Iterate occupied IDs in serialization order.
    fn ids(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.capacity).filter(|&i| self.contains(i))
    }

    /// Check every link before dereferencing another sparse array.
    fn reference(&self, ar: &mut FArchive<'_>) -> Result<usize, String> {
        let id = ar
            .count("element index")
            .map_err(|e| format!("Mesh element link: {e}"))?;
        if !self.contains(id) {
            return Err(format!("Invalid element {id} in {} slots", self.capacity));
        }
        Ok(id)
    }

    /// Decode an attribute set with the original sparse IDs preserved.
    fn attributes(&self, ar: &mut FArchive<'a>) -> Result<Elements<'a>, String> {
        let count = ar
            .count("attribute rows")
            .map_err(|e| format!("Attribute length: {e}"))?;
        if count != self.capacity {
            return Err(format!(
                "Expected {} attribute rows, got {count}",
                self.capacity
            ));
        }
        let fields = ar
            .count("attribute fields")
            .map_err(|e| format!("Field count: {e}"))?;
        let mut attrs = BTreeMap::new();
        for _ in 0..fields {
            let key = ar.string().map_err(|e| format!("Attribute name: {e}"))?;
            let attribute = Attribute::decode(ar, count, false, true)
                .map_err(|e| format!("Read {key}: {e}"))?;
            if attrs.insert(key, attribute).is_some() {
                return Err("Repeated legacy attribute".into());
            }
        }
        Ok(Elements { count, attrs })
    }
}

struct FTopology<'a> {
    vertices: FMeshElementArray<'a>,
    instances: FMeshElementArray<'a>,
    edges: FMeshElementArray<'a>,
    polygons: FMeshElementArray<'a>,
    groups: FMeshElementArray<'a>,
    instance_vertices: Vec<usize>,
    polygon_groups: Vec<usize>,
}

impl<'a> FTopology<'a> {
    /// Resolve the five original mesh element arrays and their forward references.
    fn read(ar: &mut FArchive<'a>) -> Result<Self, String> {
        let vertices = FMeshElementArray::read(ar).map_err(|e| format!("Vertices: {e}"))?;
        let instances =
            FMeshElementArray::read(ar).map_err(|e| format!("Vertex instances: {e}"))?;
        let mut instance_vertices = vec![0; instances.capacity];
        for id in instances.ids() {
            instance_vertices[id] = vertices
                .reference(ar)
                .map_err(|e| format!("Instance {id} position: {e}"))?;
        }
        let edges = FMeshElementArray::read(ar).map_err(|e| format!("Edges: {e}"))?;
        for edge in edges.ids() {
            for _ in 0..2 {
                vertices
                    .reference(ar)
                    .map_err(|e| format!("Edge {edge}: {e}"))?;
            }
        }
        let polygons = FMeshElementArray::read(ar).map_err(|e| format!("Polygons: {e}"))?;
        let mut polygon_groups = vec![0; polygons.capacity];
        for polygon in polygons.ids() {
            let count = ar
                .count("polygon perimeter")
                .map_err(|e| format!("Polygon {polygon}: {e}"))?;
            for _ in 0..count {
                instances
                    .reference(ar)
                    .map_err(|e| format!("Polygon {polygon} corner: {e}"))?;
            }
            polygon_groups[polygon] = ar
                .count("group index")
                .map_err(|e| format!("Polygon {polygon} group: {e}"))?;
        }
        let groups = FMeshElementArray::read(ar).map_err(|e| format!("Polygon groups: {e}"))?;
        for polygon in polygons.ids() {
            if !groups.contains(polygon_groups[polygon]) {
                return Err(format!("Polygon {polygon} has no group"));
            }
        }
        Ok(Self {
            vertices,
            instances,
            edges,
            polygons,
            groups,
            instance_vertices,
            polygon_groups,
        })
    }

    /// Convert triangle corners to indexed positions while retaining UV and tangent seams.
    fn triangles(
        &self,
        ar: &mut FArchive<'a>,
        mesh: &mut FMeshDescription,
        attributes: &Elements<'_>,
    ) -> Result<(), String> {
        let faces = FMeshElementArray::read(ar).map_err(|e| format!("Triangles: {e}"))?;
        let channel = |name: &str| attributes.attrs.get(name).filter(|a| a.first.is_some());
        let color = channel("Color");
        let normal = channel("Normal");
        let tangent = channel("Tangent").zip(channel("BinormalSign"));
        let texture = channel("TextureCoordinate");
        for face in faces.ids() {
            let mut indices = [0; 3];
            let mut rgba = [[255; 4]; 3];
            let mut normals = [[0.; 3]; 3];
            let mut tangents = [[0.; 4]; 3];
            let mut instances = [0; 3];
            let mut uv = [[0.; 2]; 3];
            for j in 0..3 {
                let k = self
                    .instances
                    .reference(ar)
                    .map_err(|e| format!("Face {face} corner {j}: {e}"))?;
                indices[j] = self.instance_vertices[k];
                if let Some(channel) = color {
                    rgba[j] = channel
                        .color(k)
                        .map_err(|e| format!("Legacy face {face} corner {j}: {e}"))?;
                }
                if let Some(n) = normal {
                    normals[j] = n.vector(1, k).map_err(|e| format!("Normal {k}: {e}"))?
                }
                if let Some((t, s)) = tangent {
                    let [x, y, z] = t.vector(1, k).map_err(|e| format!("Tangent {k}: {e}"))?;
                    let [w] = s.vector(3, k).map_err(|e| format!("Handedness {k}: {e}"))?;
                    tangents[j] = [x, y, z, w];
                }
                if let Some(tex) = texture {
                    instances[j] = k;
                    uv[j] = tex.vector(2, k).map_err(|e| format!("UV {k}: {e}"))?
                }
            }
            let polygon = self
                .polygons
                .reference(ar)
                .map_err(|e| format!("Face {face} polygon: {e}"))?;
            FMeshDescription::append_colors(&mut mesh.colors, mesh.triangles.len(), rgba);
            mesh.triangles.push(indices);
            mesh.polygon_groups.push(self.polygon_groups[polygon]);
            if normal.is_some() {
                mesh.normals.push(normals)
            }
            if tangent.is_some() {
                mesh.tangents.push(tangents)
            }
            if let Some(tex) = texture {
                mesh.uv0.push(uv);
                tex.append_uvs(&mut mesh.extra_uvs, instances)
                    .map_err(|e| format!("Legacy face {face}: {e}"))?;
            }
        }
        faces
            .attributes(ar)
            .map_err(|e| format!("Triangle attributes: {e}"))?;
        Ok(())
    }
}

impl FMeshDescription {
    /// Read pre-element-map MeshDescription payloads with a separate triangle array.
    pub fn read_legacy(raw: &[u8]) -> Result<Self, String> {
        let mut ar = FArchive::new(raw);
        let topology = FTopology::read(&mut ar).map_err(|e| format!("Mesh topology: {e}"))?;
        let vertices = topology
            .vertices
            .attributes(&mut ar)
            .map_err(|e| format!("Vertex attributes: {e}"))?;
        let instances = topology
            .instances
            .attributes(&mut ar)
            .map_err(|e| format!("Instance attributes: {e}"))?;
        topology
            .edges
            .attributes(&mut ar)
            .map_err(|e| format!("Edge attributes: {e}"))?;
        topology
            .polygons
            .attributes(&mut ar)
            .map_err(|e| format!("Polygon attributes: {e}"))?;
        let mut groups = topology
            .groups
            .attributes(&mut ar)
            .map_err(|e| format!("Group attributes: {e}"))?;
        let positions = vertices
            .field("Position ")
            .map_err(|e| format!("Vertex positions: {e}"))?;
        let mut mesh = Self {
            positions: vec![[0.; 3]; vertices.count],
            materials: groups
                .attrs
                .remove("ImportedMaterialSlotName")
                .map_or_else(|| vec![String::new(); groups.count], |a| a.names),
            ..Self::default()
        };
        for id in topology.vertices.ids() {
            mesh.positions[id] = positions
                .vector(1, id)
                .map_err(|e| format!("Position {id}: {e}"))?;
        }
        topology
            .triangles(&mut ar, &mut mesh, &instances)
            .map_err(|e| format!("Triangle data: {e}"))?;
        if ar.position != raw.len() {
            return Err(format!(
                "Trailing legacy mesh bytes {}",
                raw.len() - ar.position
            ));
        }
        Ok(mesh)
    }
}
