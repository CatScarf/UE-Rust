use std::collections::BTreeMap;

/// Property type discriminator queried by `FindTypeConverterForProperty`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ENiagaraRuntimePropertyKind {
    Int,
    Float,
    Double,
    Struct(String),
}

/// Conversion codec between UProperty memory and Niagara runtime parameter bytes (`FTypeConverter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ENiagaraRuntimeTypeCodec {
    Int32Identity,
    Float32Identity,
    DoubleToFloat32,
    Vec2dToVec2f,
    Vec3dToVec3f,
    Vec4dToVec4f,
    Quat4dToQuat4f,
    LinearColorIdentity,
}

/// Descriptor for a registered runtime property <-> Niagara type converter (`FTypeConverter`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraRuntimeTypeConverter {
    pub niagara_type_name: String,
    pub codec: ENiagaraRuntimeTypeCodec,
}

impl FNiagaraRuntimeTypeConverter {
    /// Convert raw UProperty bytes into Niagara runtime bytes (`CopyToNiagara`).
    pub fn copy_to_niagara(&self, src: &[u8]) -> Option<Vec<u8>> {
        match self.codec {
            ENiagaraRuntimeTypeCodec::Int32Identity | ENiagaraRuntimeTypeCodec::Float32Identity => {
                (src.len() >= 4).then(|| src[..4].to_vec())
            }
            ENiagaraRuntimeTypeCodec::DoubleToFloat32 => convert_f64_slice_to_f32(src, 1),
            ENiagaraRuntimeTypeCodec::Vec2dToVec2f => convert_f64_slice_to_f32(src, 2),
            ENiagaraRuntimeTypeCodec::Vec3dToVec3f => convert_f64_slice_to_f32(src, 3),
            ENiagaraRuntimeTypeCodec::Vec4dToVec4f | ENiagaraRuntimeTypeCodec::Quat4dToQuat4f => {
                convert_f64_slice_to_f32(src, 4)
            }
            ENiagaraRuntimeTypeCodec::LinearColorIdentity => {
                (src.len() >= 16).then(|| src[..16].to_vec())
            }
        }
    }

    /// Convert Niagara runtime bytes back into UProperty bytes (`CopyFromNiagara`).
    pub fn copy_from_niagara(&self, src: &[u8]) -> Option<Vec<u8>> {
        match self.codec {
            ENiagaraRuntimeTypeCodec::Int32Identity | ENiagaraRuntimeTypeCodec::Float32Identity => {
                (src.len() >= 4).then(|| src[..4].to_vec())
            }
            ENiagaraRuntimeTypeCodec::DoubleToFloat32 => convert_f32_slice_to_f64(src, 1),
            ENiagaraRuntimeTypeCodec::Vec2dToVec2f => convert_f32_slice_to_f64(src, 2),
            ENiagaraRuntimeTypeCodec::Vec3dToVec3f => convert_f32_slice_to_f64(src, 3),
            ENiagaraRuntimeTypeCodec::Vec4dToVec4f | ENiagaraRuntimeTypeCodec::Quat4dToQuat4f => {
                convert_f32_slice_to_f64(src, 4)
            }
            ENiagaraRuntimeTypeCodec::LinearColorIdentity => {
                (src.len() >= 16).then(|| src[..16].to_vec())
            }
        }
    }
}

/// Registry of scalar and struct property converters matching `FNiagaraRuntimeTypeUtilities`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FNiagaraRuntimeTypeUtilities {
    pub int_converter: FNiagaraRuntimeTypeConverter,
    pub float_converter: FNiagaraRuntimeTypeConverter,
    pub double_converter: FNiagaraRuntimeTypeConverter,
    pub struct_type_converters: BTreeMap<String, FNiagaraRuntimeTypeConverter>,
}

impl Default for FNiagaraRuntimeTypeUtilities {
    /// Initialize standard scalar and CoreUObject struct converters matching `Initialize`.
    fn default() -> Self {
        let mut reg = Self {
            int_converter: FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Int32".to_string(),
                codec: ENiagaraRuntimeTypeCodec::Int32Identity,
            },
            float_converter: FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Float".to_string(),
                codec: ENiagaraRuntimeTypeCodec::Float32Identity,
            },
            double_converter: FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Float".to_string(),
                codec: ENiagaraRuntimeTypeCodec::DoubleToFloat32,
            },
            struct_type_converters: BTreeMap::new(),
        };
        let _ = reg.register_struct_type_converter(
            "Vector2D",
            FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Vec2".to_string(),
                codec: ENiagaraRuntimeTypeCodec::Vec2dToVec2f,
            },
        );
        let _ = reg.register_struct_type_converter(
            "Vector",
            FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Vec3".to_string(),
                codec: ENiagaraRuntimeTypeCodec::Vec3dToVec3f,
            },
        );
        let _ = reg.register_struct_type_converter(
            "Vector4",
            FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Vec4".to_string(),
                codec: ENiagaraRuntimeTypeCodec::Vec4dToVec4f,
            },
        );
        let _ = reg.register_struct_type_converter(
            "Quat",
            FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Quat".to_string(),
                codec: ENiagaraRuntimeTypeCodec::Quat4dToQuat4f,
            },
        );
        let _ = reg.register_struct_type_converter(
            "LinearColor",
            FNiagaraRuntimeTypeConverter {
                niagara_type_name: "Color".to_string(),
                codec: ENiagaraRuntimeTypeCodec::LinearColorIdentity,
            },
        );
        reg
    }
}

impl FNiagaraRuntimeTypeUtilities {
    /// Register a struct converter, returning false if already registered (`RegisterStructTypeConverter`).
    pub fn register_struct_type_converter(
        &mut self,
        struct_name: impl Into<String>,
        converter: FNiagaraRuntimeTypeConverter,
    ) -> bool {
        let key = struct_name.into();
        if self.struct_type_converters.contains_key(&key) {
            return false;
        }
        self.struct_type_converters.insert(key, converter);
        true
    }

    /// Unregister an existing struct converter matching `UnregisterStructTypeConverter`.
    pub fn unregister_struct_type_converter(&mut self, struct_name: &str) -> bool {
        self.struct_type_converters.remove(struct_name).is_some()
    }

    /// Resolve converter for `property` matching `FindTypeConverterForProperty`.
    pub fn find_type_converter_for_property(
        &self,
        property: &ENiagaraRuntimePropertyKind,
    ) -> Option<&FNiagaraRuntimeTypeConverter> {
        match property {
            ENiagaraRuntimePropertyKind::Int => Some(&self.int_converter),
            ENiagaraRuntimePropertyKind::Float => Some(&self.float_converter),
            ENiagaraRuntimePropertyKind::Double => Some(&self.double_converter),
            ENiagaraRuntimePropertyKind::Struct(name) => self.struct_type_converters.get(name),
        }
    }
}

/// Narrow `count` little-endian `f64` values to `f32`.
fn convert_f64_slice_to_f32(src: &[u8], count: usize) -> Option<Vec<u8>> {
    if src.len() < count * 8 {
        return None;
    }
    let mut out = Vec::with_capacity(count * 4);
    for chunk in src.as_chunks::<8>().0.iter().take(count) {
        let v = f64::from_le_bytes(*chunk);
        out.extend_from_slice(&(v as f32).to_le_bytes());
    }
    Some(out)
}

/// Widen `count` little-endian `f32` values to `f64`.
fn convert_f32_slice_to_f64(src: &[u8], count: usize) -> Option<Vec<u8>> {
    if src.len() < count * 4 {
        return None;
    }
    let mut out = Vec::with_capacity(count * 8);
    for chunk in src.as_chunks::<4>().0.iter().take(count) {
        let v = f32::from_le_bytes(*chunk);
        out.extend_from_slice(&(v as f64).to_le_bytes());
    }
    Some(out)
}
