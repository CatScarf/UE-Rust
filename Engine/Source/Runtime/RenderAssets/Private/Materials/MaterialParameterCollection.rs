use crate::FMaterialParameterValue as Value;
use core_uobject::{package::FPackage, property::FPropertyTag as Tag};
use ue_core::archive::FArchive;

pub struct FCollectionScalarParameter {
    pub name: String,
    pub default_value: f32,
    pub id: [u32; 4],
}

pub struct FCollectionVectorParameter {
    pub name: String,
    pub default_value: [f32; 4],
    pub id: [u32; 4],
}

#[derive(Default)]
pub struct UMaterialParameterCollection {
    pub scalars: Vec<FCollectionScalarParameter>,
    pub vectors: Vec<FCollectionVectorParameter>,
}

impl UMaterialParameterCollection {
    /// Decode scalar and vector parameter collections from a MaterialParameterCollection asset.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing MaterialParameterCollection asset")?;
        let tags = Tag::read(bytes, package, asset)
            .map_err(|e| format!("Read MaterialParameterCollection: {e}"))?;
        let mut collection = Self::default();
        for tag in tags {
            match tag.name.as_str() {
                "ScalarParameters" => Self::read_scalars(package, &tag, &mut collection.scalars)?,
                "VectorParameters" => Self::read_vectors(package, &tag, &mut collection.vectors)?,
                _ => {}
            }
        }
        Ok(collection)
    }

    /// Resolve a default scalar or vector value by expression ParameterId or name fallback.
    pub fn value(&self, id: [u32; 4], name: &str) -> Result<Value, String> {
        let by_id = id != [0; 4];
        if let Some(s) = self.scalars.iter().find(|p| {
            (by_id && p.id == id) || (!name.is_empty() && p.name.eq_ignore_ascii_case(name))
        }) {
            return Ok(Value::Scalar(s.default_value));
        }
        if let Some(v) = self.vectors.iter().find(|p| {
            (by_id && p.id == id) || (!name.is_empty() && p.name.eq_ignore_ascii_case(name))
        }) {
            return Ok(Value::Vector(v.default_value));
        }
        Err(format!("Missing collection parameter {name} ({id:x?})"))
    }

    /// Decode the ScalarParameters struct array from UMaterialParameterCollection properties.
    fn read_scalars(
        package: &FPackage,
        tag: &Tag<'_>,
        out: &mut Vec<FCollectionScalarParameter>,
    ) -> Result<(), String> {
        let entries = tag
            .structures(
                &package.names,
                package.summary.property_version(),
                "CollectionScalarParameter",
            )
            .map_err(|e| format!("Read ScalarParameters: {e}"))?;
        for fields in entries {
            let (mut name, mut default_value, mut id) = (String::new(), 0.0_f32, [0_u32; 4]);
            for field in fields {
                match field.name.as_str() {
                    "ParameterName" => {
                        name = package.names.resolve(&mut FArchive::new(field.data))?;
                    }
                    "DefaultValue" => default_value = Value::components::<1>(field.data)?[0],
                    "Id" => id = FArchive::new(field.data).guid()?,
                    _ => {}
                }
            }
            out.push(FCollectionScalarParameter {
                name,
                default_value,
                id,
            });
        }
        Ok(())
    }

    /// Decode the VectorParameters struct array from UMaterialParameterCollection properties.
    fn read_vectors(
        package: &FPackage,
        tag: &Tag<'_>,
        out: &mut Vec<FCollectionVectorParameter>,
    ) -> Result<(), String> {
        let entries = tag
            .structures(
                &package.names,
                package.summary.property_version(),
                "CollectionVectorParameter",
            )
            .map_err(|e| format!("Read VectorParameters: {e}"))?;
        for fields in entries {
            let (mut name, mut default_value, mut id) = (String::new(), [0.0_f32; 4], [0_u32; 4]);
            for field in fields {
                match field.name.as_str() {
                    "ParameterName" => {
                        name = package.names.resolve(&mut FArchive::new(field.data))?;
                    }
                    "DefaultValue" => default_value = Value::components::<4>(field.data)?,
                    "Id" => id = FArchive::new(field.data).guid()?,
                    _ => {}
                }
            }
            out.push(FCollectionVectorParameter {
                name,
                default_value,
                id,
            });
        }
        Ok(())
    }
}
