use super::{FProcMeshSection, FProcMeshVertex, UProceduralMeshComponent};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::archive::FArchive;

/// Reject malformed vectors and nonfinite values before building the vertex buffer.
fn vector<const N: usize>(field: &FPropertyTag<'_>) -> Result<[f64; N], String> {
    if field.data.len() != 8 * N {
        return Err(format!(
            "Invalid {} vector size {}",
            field.name,
            field.data.len()
        ));
    }
    let value = FArchive::new(field.data)
        .doubles::<N>()
        .map_err(|e| format!("Read {}: {e}", field.name))?;
    if value.iter().any(|v| !(*v as f32).is_finite()) {
        return Err(format!("{} exceeds vertex range", field.name));
    }
    Ok(value)
}

impl FProcMeshVertex {
    /// Decode all four UV channels and convert native FColor storage to RGBA.
    fn read(map: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut vertex = Self::default();
        for field in fields {
            match field.name.as_str() {
                "Position" => {
                    vertex.position = vector(field).map_err(|e| format!("Position: {e}"))?
                }
                "Normal" => vertex.normal = vector(field).map_err(|e| format!("Normal: {e}"))?,
                "Color" => {
                    let [b, g, r, a] = field.data else {
                        return Err("Invalid procedural color".into());
                    };
                    vertex.color = [*r, *g, *b, *a];
                }
                "Tangent" => {
                    let channels = FPropertyTag::fields(
                        &mut FArchive::new(field.data),
                        &map.names,
                        map.summary.property_version(),
                    )
                    .map_err(|e| format!("Tangent fields: {e}"))?;
                    for tag in channels {
                        match tag.name.as_str() {
                            "TangentX" => {
                                vertex.tangent.tangent_x =
                                    vector(&tag).map_err(|e| format!("Tangent direction: {e}"))?
                            }
                            "bFlipTangentY" => vertex.tangent.flip_tangent_y = tag.flags & 16 != 0,
                            _ => {}
                        }
                    }
                }
                "UV0" | "UV1" | "UV2" | "UV3" => {
                    let layer = usize::from(field.name.as_bytes()[2] - b'0');
                    vertex.uv[layer] =
                        vector(field).map_err(|e| format!("Procedural UV {layer}: {e}"))?;
                }
                _ => {}
            }
        }
        Ok(vertex)
    }
}

impl FProcMeshSection {
    /// Stream tagged vertices one at a time instead of retaining a property tree per mesh.
    fn vertices_from(
        map: &FPackage,
        tag: &FPropertyTag<'_>,
    ) -> Result<Vec<FProcMeshVertex>, String> {
        let version = map.summary.property_version();
        if version < 1012 || tag.types.get(2).is_none_or(|t| t != "ProcMeshVertex") {
            return Err("Unsupported procedural vertex array".into());
        }
        let mut ar = FArchive::new(tag.data);
        let n = ar
            .count("vertices")
            .map_err(|e| format!("Procedural vertex count: {e}"))?;
        if n > tag.data.len().saturating_sub(4) / 8 {
            return Err("Truncated procedural vertex array".into());
        }
        let mut vertices = Vec::with_capacity(n);
        for i in 0..n {
            let tags = FPropertyTag::fields(&mut ar, &map.names, version)
                .map_err(|e| format!("Vertex tags {i}: {e}"))?;
            vertices
                .push(FProcMeshVertex::read(map, &tags).map_err(|e| format!("Vertex {i}: {e}"))?);
        }
        if ar.position != tag.data.len() {
            return Err(format!(
                "Trailing procedural vertex data after {n} vertices"
            ));
        }
        Ok(vertices)
    }

    /// Validate stored indices before any renderer or scene query can access a triangle.
    fn read(map: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut section = Self::default();
        for field in fields {
            match field.name.as_str() {
                "ProcVertexBuffer" => {
                    section.vertices = Self::vertices_from(map, field)
                        .map_err(|e| format!("Vertex buffer: {e}"))?
                }
                "ProcIndexBuffer" => {
                    let mut ar = FArchive::new(field.data);
                    let count = ar
                        .count("indices")
                        .map_err(|e| format!("Index count: {e}"))?;
                    if count * 4 + 4 != field.data.len() || !count.is_multiple_of(3) {
                        return Err(format!("Invalid index buffer length {count}"));
                    }
                    section.triangles.reserve(count / 3);
                    for face in 0..count / 3 {
                        let mut triangle = [0; 3];
                        for index in &mut triangle {
                            *index = ar
                                .count("vertex index")
                                .map_err(|e| format!("Triangle {face}: {e}"))?
                        }
                        section.triangles.push(triangle)
                    }
                }
                "bSectionVisible" => section.visible = field.flags & 16 != 0,
                "bEnableCollision" => section.collision = field.flags & 16 != 0,
                _ => {}
            }
        }
        if let Some(index) = section
            .triangles
            .iter()
            .flatten()
            .find(|i| **i >= section.vertices.len())
        {
            return Err(format!(
                "Index {index} exceeds {} vertices",
                section.vertices.len()
            ));
        }
        section.refit();
        Ok(section)
    }
}

impl UProceduralMeshComponent {
    /// Read serialized construction results from a placed ProceduralMeshComponent export.
    pub fn read(map: &FPackage, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut mesh = Self::default();
        for field in fields {
            match field.name.as_str() {
                "ProcMeshSections" => {
                    let rows = field
                        .structures(
                            &map.names,
                            map.summary.property_version(),
                            "ProcMeshSection",
                        )
                        .map_err(|e| format!("Read mesh sections: {e}"))?;
                    for (i, row) in rows.iter().enumerate() {
                        mesh.sections.push(
                            FProcMeshSection::read(map, row)
                                .map_err(|e| format!("Procedural section {i}: {e}"))?,
                        );
                    }
                }
                "bUseComplexAsSimpleCollision" => {
                    mesh.use_complex_as_simple = field.flags & 16 != 0
                }
                _ => {}
            }
        }
        Ok(mesh)
    }
}
