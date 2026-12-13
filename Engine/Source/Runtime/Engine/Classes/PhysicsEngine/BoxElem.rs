use crate::convex::FKConvexElem;
use core_uobject::{property::FPropertyTag, resource::FNameMap};
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FVector},
};

#[derive(core_uobject_macros::UStruct)]
pub struct FKBoxElem {
    pub center: FVector,
    pub rotation: FQuat,
    pub dimensions: FVector,
}

impl FKBoxElem {
    /// Read a tagged box, preserving native defaults for omitted dimensions.
    pub fn read(ar: &mut FArchive<'_>, names: &FNameMap, version: i32) -> Result<Self, String> {
        let fields = FPropertyTag::fields(ar, names, version)
            .map_err(|e| format!("Box tags failed: {e}"))?;
        let mut value = Self {
            center: [0.; 3],
            rotation: FQuat([0., 0., 0., 1.]),
            dimensions: [1.; 3],
        };
        for field in fields {
            let mut data = FArchive::new(field.data);
            match field.name.as_str() {
                "Center" => {
                    value.center = data
                        .doubles()
                        .map_err(|e| format!("Box center failed: {e}"))?
                }
                "Rotation" => {
                    value.rotation = FQuat::from_rotator(
                        data.doubles()
                            .map_err(|e| format!("Box rotation failed: {e}"))?,
                    )
                }
                "X" | "Y" | "Z" => {
                    let axis = (field.name.as_bytes()[0] - b'X') as usize;
                    let bytes = field
                        .data
                        .try_into()
                        .map_err(|e| format!("Invalid box dimension {}: {e}", field.name))?;
                    let length = f32::from_le_bytes(bytes);
                    if !length.is_finite() || length < 0. {
                        return Err(format!("Invalid box dimension {length}"));
                    }
                    value.dimensions[axis] = length.into();
                }
                _ => {}
            }
        }
        if value.dimensions.iter().filter(|&&d| d > 0.).count() < 2 {
            return Err("Box has no surface area".into());
        }
        Ok(value)
    }

    /// Generate the eight oriented corners and triangulate each opposing pair of faces.
    pub fn hull(&self) -> FKConvexElem {
        let mut vertices = Vec::with_capacity(8);
        for i in 0..8 {
            let corner = self.rotation.rotate(std::array::from_fn(|j| {
                self.dimensions[j] * if i & (1 << j) == 0 { -0.5 } else { 0.5 }
            }));
            vertices.push(std::array::from_fn(|j| self.center[j] + corner[j]));
        }
        if let Some(axis) = self.dimensions.iter().position(|&d| d == 0.) {
            vertices = vertices
                .into_iter()
                .enumerate()
                .filter(|(i, _)| i & (1 << axis) == 0)
                .map(|(_, p)| p)
                .collect();
            return FKConvexElem {
                vertices,
                indices: vec![[0, 1, 3], [0, 3, 2]],
            };
        }
        let mut indices = Vec::with_capacity(12);
        for axis in 0..3 {
            let (u, v) = (1 << ((axis + 1) % 3), 1 << ((axis + 2) % 3));
            let hi = 1 << axis;
            indices.extend([
                [0, v, u | v],
                [0, u | v, u],
                [hi, hi | u, 7],
                [hi, 7, hi | v],
            ]);
        }
        FKConvexElem { vertices, indices }
    }
}
