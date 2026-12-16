use core_uobject::{property::FPropertyTag, resource::FNameMap};
use ue_core::archive::FArchive;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FMaterialParameterInfo {
    pub name: String,
    pub association: String,
    pub index: i32,
}

impl FMaterialParameterInfo {
    /// Recover pre-layer global parameter identities from their direct FName property.
    pub fn from_fields(
        fields: &[FPropertyTag<'_>],
        names: &FNameMap,
        version: i32,
    ) -> Result<Self, String> {
        if let Some(tag) = fields.iter().find(|t| t.name == "ParameterInfo") {
            return Self::read(tag.data, names, version)
                .map_err(|e| format!("Layer parameter: {e}"));
        }
        if version > 522 {
            return Err("Missing ParameterInfo".into());
        }
        let name = fields
            .iter()
            .find(|t| t.name == "ParameterName")
            .ok_or("Missing ParameterName")?;
        if name.types.first().map(String::as_str) != Some("NameProperty") || name.data.len() != 8 {
            return Err("Invalid legacy parameter identity".into());
        }
        let name = names
            .resolve(&mut FArchive::new(name.data))
            .map_err(|e| format!("Legacy parameter: {e}"))?;
        Ok(Self {
            name,
            association: "GlobalParameter".into(),
            index: -1,
        })
    }

    /// Decode parameter identity including layer and blend associations.
    pub fn read(data: &[u8], names: &FNameMap, version: i32) -> Result<Self, String> {
        let mut input = FArchive::new(data);
        let fields = FPropertyTag::fields(&mut input, names, version)
            .map_err(|e| format!("Parameter identifier failed: {e}"))?;
        if input.position != data.len() {
            return Err("Extra parameter info bytes".into());
        }
        let mut info = Self {
            name: String::new(),
            association: "GlobalParameter".into(),
            index: -1,
        };
        for field in fields {
            let mut ar = FArchive::new(field.data);
            match field.name.as_str() {
                "Name" => {
                    info.name = names
                        .resolve(&mut ar)
                        .map_err(|e| format!("Parameter name failed: {e}"))?
                }
                "Association" => {
                    info.association = names
                        .resolve(&mut ar)
                        .map_err(|e| format!("Parameter association failed: {e}"))?
                }
                "Index" => {
                    info.index = ar
                        .i32("index")
                        .map_err(|e| format!("Layer index failed: {e}"))?
                }
                _ => continue,
            }
            if ar.position != field.data.len() {
                return Err(format!("Invalid {} size", field.name));
            }
        }
        if info.name.is_empty() {
            return Err("Missing material parameter name".into());
        }
        Ok(info)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FMaterialParameterValue {
    Scalar(f32),
    Vector([f32; 4]),
    Texture(Option<String>),
    TextureExport { index: i32, object: String },
    StaticSwitch(bool),
    StaticComponentMask([bool; 4]),
}

impl FMaterialParameterValue {
    /// Read finite float components from a fixed-size material parameter.
    pub fn components<const N: usize>(data: &[u8]) -> Result<[f32; N], String> {
        if data.len() != N * 4 {
            return Err(format!("Expected {N} floats, found {} bytes", data.len()));
        }
        let mut result = [0.; N];
        for (v, &bytes) in result.iter_mut().zip(data.as_chunks::<4>().0) {
            *v = f32::from_le_bytes(bytes);
            if !v.is_finite() {
                return Err("Non-finite material parameter".into());
            }
        }
        Ok(result)
    }
}
