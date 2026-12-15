use core_uobject::{property::FPropertyTag, resource::FNameMap};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform, FVector},
};

#[path = "../../Private/PhysicsEngine/ConvexElem.rs"]
mod clipping;
pub(crate) use clipping::FCutPlane;

#[derive(Clone, Debug)]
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
        let indices = fields
            .iter()
            .find(|v| v.name == "IndexData")
            .map_or(&[0; 4][..], |v| v.data);
        let mut pts = FArchive::new(vertices.data);
        let mut idx = FArchive::new(indices);
        let n = pts
            .count("vertices")
            .map_err(|e| format!("Vertex header failed: {e}"))?;
        if (500..1012).contains(&version) {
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
            || !m.is_multiple_of(3)
            || n * (if version < 1004 { 12 } else { 24 }) + pts.position != vertices.data.len()
            || m * 4 + 4 != indices.len()
        {
            return Err(format!(
                "Invalid convex data: {n} points in {} bytes, {m} indices in {} bytes",
                vertices.data.len(),
                indices.len()
            ));
        }
        let mut points = Vec::with_capacity(n);
        for i in 0..n {
            let point = if version < 1004 {
                let raw = pts.take(12).map_err(|e| format!("Convex point {i}: {e}"))?;
                crate::materials::FMaterialParameterValue::components::<3>(raw)
                    .map_err(|e| format!("Hull point {i}: {e}"))?
                    .map(f64::from)
            } else {
                pts.doubles().map_err(|e| format!("Vertex {i}: {e}"))?
            };
            points.push(point);
        }
        if let Some(transform) = fields.iter().find(|f| f.name == "Transform") {
            let t = Self::transform(transform, names, version)
                .map_err(|e| format!("Element transform failed: {e}"))?;
            for point in &mut points {
                *point = t.position(*point);
            }
        }
        if m == 0 {
            let indices = chaos::convex_builder::build(&points)
                .map_err(|e| format!("Unindexed convex: {e}"))?;
            return Ok(Self {
                vertices: points,
                indices,
            });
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
        if field.data.len() == 40 {
            let data = crate::materials::FMaterialParameterValue::components::<10>(field.data)
                .map_err(|e| format!("Legacy hull transform: {e}"))?
                .map(f64::from);
            let [x, y, z, w, a, b, c, u, v, s] = data;
            return Ok(FTransform {
                rotation: FQuat([x, y, z, w]),
                translation: [a, b, c],
                scale: [u, v, s],
            });
        }
        if field.flags & 8 != 0 || field.data.len() == 80 {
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
        if let Some(rotation) = fields.iter().find(|f| f.name == "Rotation") {
            value.rotation = if rotation.data.len() == 16 {
                FQuat(
                    crate::materials::FMaterialParameterValue::components::<4>(rotation.data)
                        .map_err(|e| format!("Legacy hull rotation: {e}"))?
                        .map(f64::from),
                )
            } else {
                FQuat::read(&mut FArchive::new(rotation.data))
                    .map_err(|e| format!("Hull rotation: {e}"))?
            };
        }
        value.translation = crate::level::ULevel::vector(&fields, "Translation", [0.; 3])
            .map_err(|e| format!("Hull translation: {e}"))?;
        value.scale = crate::level::ULevel::vector(&fields, "Scale3D", [1.; 3])
            .map_err(|e| format!("Hull scale: {e}"))?;
        Ok(value)
    }
}
