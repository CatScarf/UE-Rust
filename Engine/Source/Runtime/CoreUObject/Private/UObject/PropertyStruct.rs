use super::Value;
use ue_core::{
    archive::FArchive,
    transform::{FQuat, FTransform},
};

impl Value {
    /// Decode the native math literals from the serialized VM instruction stream.
    pub(super) fn spatial_literal(token: u8, bytes: &[u8]) -> Result<Self, String> {
        if matches!((token, bytes.len()), (0x22 | 0x23, 12) | (0x2b, 40)) {
            let mut expanded = [0u8; 80];
            for (word, out) in bytes
                .as_chunks::<4>()
                .0
                .iter()
                .zip(expanded.as_chunks_mut::<8>().0)
            {
                *out = f64::from(f32::from_le_bytes(*word)).to_le_bytes();
            }
            return Self::spatial_literal(token, &expanded[..bytes.len() * 2])
                .map_err(|e| format!("Single precision literal: {e}"));
        }
        let mut ar = FArchive::new(bytes);
        match token {
            0x22 => ar
                .doubles()
                .map(Self::Rotator)
                .map_err(|e| format!("Rotator literal: {e}")),
            0x23 => ar
                .doubles()
                .map(Self::Vector)
                .map_err(|e| format!("Vector literal: {e}")),
            0x2b => FTransform::read(&mut ar)
                .map(|t| Self::Transform(Box::new(t)))
                .map_err(|e| format!("Transform literal: {e}")),
            0x41 => {
                let Ok(xyz): Result<[[u8; 4]; 3], _> = bytes.as_chunks::<4>().0.try_into() else {
                    return Err("Invalid vector float literal".into());
                };

                Ok(Self::Vector3f(xyz.map(f32::from_le_bytes)))
            }
            _ => Err(format!("Invalid math opcode {token:#x}")),
        }
    }

    /// Promote well-known native structs and keep user-defined fields in serialized order.
    pub(super) fn struct_value(kind: &str, values: Vec<Self>) -> Self {
        match (kind, values.as_slice()) {
            ("Vector2D", [Self::Float(x), Self::Float(y)]) => {
                Self::Vector2([f64::from(*x), f64::from(*y)])
            }
            ("Vector2D", [Self::Double(x), Self::Double(y)]) => Self::Vector2([*x, *y]),
            ("Vector" | "Vector3d", [Self::Double(x), Self::Double(y), Self::Double(z)]) => {
                Self::Vector([*x, *y, *z])
            }
            ("Vector3f", [Self::Float(x), Self::Float(y), Self::Float(z)]) => {
                Self::Vector3f([*x, *y, *z])
            }
            ("Rotator", [Self::Double(pitch), Self::Double(yaw), Self::Double(roll)]) => {
                Self::Rotator([*pitch, *yaw, *roll])
            }
            (
                "Quat",
                [
                    Self::Double(x),
                    Self::Double(y),
                    Self::Double(z),
                    Self::Double(w),
                ],
            ) => Self::Quat(FQuat([*x, *y, *z, *w])),
            ("Transform", [Self::Quat(q), Self::Vector(p), Self::Vector(s)]) => {
                Self::Transform(Box::new(FTransform {
                    rotation: *q,
                    translation: *p,
                    scale: *s,
                }))
            }
            _ => Self::Struct(kind.into(), values),
        }
    }

    /// Resolve a scalar field by its reflected name rather than relying on host offsets.
    fn channel(&self, field: &str) -> Result<usize, String> {
        let channels: &[&str] = match self {
            Self::Vector2(_) => &["X", "Y"],
            Self::Vector(_) | Self::Vector3f(_) => &["X", "Y", "Z"],
            Self::Quat(_) => &["X", "Y", "Z", "W"],
            Self::Rotator(_) => &["Pitch", "Yaw", "Roll"],
            _ => return Err(format!("Cannot resolve numeric field {field}")),
        };
        channels
            .iter()
            .position(|n| n.eq_ignore_ascii_case(field))
            .ok_or_else(|| format!("Unknown field {field}"))
    }

    /// Copy a split pin from a native math structure.
    pub(super) fn member(&self, field: &str) -> Result<Self, String> {
        if let Self::Transform(t) = self {
            return match field {
                "Translation" => Ok(Self::Vector(t.translation)),
                "Rotation" => Ok(Self::Quat(t.rotation)),
                "Scale3D" => Ok(Self::Vector(t.scale)),
                _ => Err(format!("Unknown transform member {field}")),
            };
        }
        let i = self
            .channel(field)
            .map_err(|e| format!("Read split pin: {e}"))?;
        match self {
            Self::Vector(v) | Self::Rotator(v) => Ok(Self::Double(v[i])),
            Self::Vector2(v) => Ok(Self::Double(v[i])),
            Self::Vector3f(v) => Ok(Self::Float(v[i])),
            Self::Quat(q) => Ok(Self::Double(q.0[i])),
            _ => Err(format!("Unsupported field {field}")),
        }
    }

    /// Replace a nested leaf and rebuild the containing structure without touching sibling pins.
    pub(super) fn write_member(&mut self, path: &[String], value: Self) -> Result<(), String> {
        let Some((field, tail)) = path.split_first() else {
            *self = value;
            return Ok(());
        };
        let value = if tail.is_empty() {
            value
        } else {
            let mut inner = self
                .member(field)
                .map_err(|e| format!("Read {field}: {e}"))?;
            inner
                .write_member(tail, value)
                .map_err(|e| format!("Write {field}: {e}"))?;
            inner
        };
        if let Self::Transform(t) = self {
            match (field.as_str(), value) {
                ("Translation", Self::Vector(v)) => t.translation = v,
                ("Scale3D", Self::Vector(v)) => t.scale = v,
                ("Rotation", Self::Quat(q)) => t.rotation = q,
                _ => return Err(format!("Invalid transform pin {field}")),
            }
            return Ok(());
        }
        let i = self
            .channel(field)
            .map_err(|e| format!("Write split pin: {e}"))?;
        match (self, value) {
            (Self::Vector(v) | Self::Rotator(v), Self::Double(s)) => v[i] = s,
            (Self::Vector2(v), Self::Double(s)) => v[i] = s,
            (Self::Vector3f(v), Self::Float(s)) => v[i] = s,
            (Self::Quat(q), Self::Double(s)) => q.0[i] = s,
            _ => return Err(format!("Invalid component type for {field}")),
        }
        Ok(())
    }
}
