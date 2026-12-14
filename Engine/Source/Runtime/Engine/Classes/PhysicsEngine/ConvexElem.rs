use core_uobject::{property::FPropertyTag, resource::FNameMap};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform, FVector},
};

#[derive(Debug)]
pub struct FKConvexElem {
    pub vertices: Vec<FVector>,
    pub indices: Vec<[usize; 3]>,
}

impl FKConvexElem {
    /// Decode local vertices and indexed triangles, applying any saved element transform.
    pub fn read(ar: &mut FArchive<'_>, names: &FNameMap, version: i32) -> Result<Self, String> {
        let fields = FPropertyTag::fields(ar, names, version)
            .map_err(|e| format!("Convex properties failed: {e}"))?;
        let field = |key: &str| {
            fields
                .iter()
                .find(|p| p.name == key)
                .ok_or_else(|| format!("Missing {key}"))
        };
        let vertices = field("VertexData").map_err(|e| format!("Invalid convex hull: {e}"))?;
        let indices = field("IndexData").map_err(|e| format!("Invalid convex hull: {e}"))?;
        let mut pts = FArchive::new(vertices.data);
        let mut idx = FArchive::new(indices.data);
        let n = pts
            .count("vertices")
            .map_err(|e| format!("Vertex header failed: {e}"))?;
        if version < 1012 {
            let (inner, _) = FPropertyTag::legacy(&mut pts, names, version)
                .map_err(|e| format!("Point type failed: {e}"))?
                .ok_or("Missing vertex array inner type")?;
            if inner.types.get(1).map(String::as_str) != Some("Vector") {
                return Err("Expected a vector array".into());
            }
        }
        let m = idx
            .count("indices")
            .map_err(|e| format!("Index header failed: {e}"))?;
        if n < 3
            || m == 0
            || !m.is_multiple_of(3)
            || n * 24 + pts.position != vertices.data.len()
            || m * 4 + 4 != indices.data.len()
        {
            return Err(format!(
                "Invalid convex data: {n} points in {} bytes, {m} indices in {} bytes",
                vertices.data.len(),
                indices.data.len()
            ));
        }
        let mut points = Vec::with_capacity(n);
        for i in 0..n {
            points.push(
                pts.doubles()
                    .map_err(|e| format!("Vertex {i} failed: {e}"))?,
            );
        }
        if let Some(transform) = fields.iter().find(|f| f.name == "Transform") {
            let t = Self::transform(transform, names, version)
                .map_err(|e| format!("Element transform failed: {e}"))?;
            for point in &mut points {
                *point = t.position(*point);
            }
        }
        let mut faces = Vec::with_capacity(m / 3);
        for i in 0..m / 3 {
            let mut face = [0; 3];
            for v in &mut face {
                *v = idx
                    .count("point index")
                    .map_err(|e| format!("Triangle {i} index failed: {e}"))?;
                if *v >= n {
                    return Err(format!("Triangle {i} exceeds vertex count {n}"));
                }
            }
            faces.push(face);
        }
        Ok(Self {
            vertices: points,
            indices: faces,
        })
    }

    /// Read either a native or tagged transform for one collision element.
    fn transform(
        field: &FPropertyTag<'_>,
        names: &FNameMap,
        version: i32,
    ) -> Result<FTransform, String> {
        let mut ar = FArchive::new(field.data);
        if field.flags & 8 != 0 {
            return FTransform::read(&mut ar)
                .map_err(|e| format!("Native shape transform failed: {e}"));
        }
        let mut value = FTransform {
            translation: [0.; 3],
            rotation: FQuat([0., 0., 0., 1.]),
            scale: [1.; 3],
        };
        let fields = FPropertyTag::fields(&mut ar, names, version)
            .map_err(|e| format!("Transform fields failed: {e}"))?;
        for f in fields {
            let mut data = FArchive::new(f.data);
            match f.name.as_str() {
                "Rotation" => {
                    value.rotation =
                        FQuat::read(&mut data).map_err(|e| format!("Shape rotation failed: {e}"))?
                }
                "Translation" => {
                    value.translation = data
                        .doubles()
                        .map_err(|e| format!("Translation failed: {e}"))?
                }
                "Scale3D" => {
                    value.scale = data.doubles().map_err(|e| format!("Scale failed: {e}"))?
                }
                _ => return Err(format!("Unknown transform field {}", f.name)),
            }
        }
        Ok(value)
    }
}
