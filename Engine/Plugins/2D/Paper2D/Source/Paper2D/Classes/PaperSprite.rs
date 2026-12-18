use core_uobject::{package::FPackage, property::FPropertyTag, resource::FNameMap};
use ue_core::{archive::FArchive, transform::FTransform};

pub const DEFAULT_SPRITE_MATERIAL: &str = "/Paper2D/MaskedUnlitSpriteMaterial";
pub const DUMMY_SPRITE_TEXTURE: &str = "/Paper2D/PlaceholderTextures/DummySpriteTexture";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ESpritePivotMode {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    #[default]
    CenterCenter,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
    Custom,
}

impl ESpritePivotMode {
    /// Resolve ESpritePivotMode enum tag from legacy name or byte representation.
    pub fn from_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let Some(tag) = tags.iter().find(|t| t.name == "PivotMode") else {
            return Ok(Self::CenterCenter);
        };
        if let [byte] = tag.data {
            return Ok(match byte {
                0 => Self::TopLeft,
                1 => Self::TopCenter,
                2 => Self::TopRight,
                3 => Self::CenterLeft,
                4 => Self::CenterCenter,
                5 => Self::CenterRight,
                6 => Self::BottomLeft,
                7 => Self::BottomCenter,
                8 => Self::BottomRight,
                9 => Self::Custom,
                _ => return Err(format!("Unsupported ESpritePivotMode ordinal {byte}")),
            });
        }
        let name = package
            .names
            .resolve(&mut FArchive::new(tag.data))
            .map_err(|e| format!("Read PivotMode: {e}"))?;
        Ok(match name.rsplit("::").next() {
            Some("Top_Left") => Self::TopLeft,
            Some("Top_Center") => Self::TopCenter,
            Some("Top_Right") => Self::TopRight,
            Some("Center_Left") => Self::CenterLeft,
            Some("Center_Center") => Self::CenterCenter,
            Some("Center_Right") => Self::CenterRight,
            Some("Bottom_Left") => Self::BottomLeft,
            Some("Bottom_Center") => Self::BottomCenter,
            Some("Bottom_Right") => Self::BottomRight,
            Some("Custom") => Self::Custom,
            _ => return Err(format!("Unsupported ESpritePivotMode {name}")),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FPaperSpriteSocket {
    pub local_transform: FTransform,
    pub socket_name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UPaperSprite {
    pub source_uv: [f64; 2],
    pub source_dimension: [f64; 2],
    pub baked_source_uv: [f64; 2],
    pub baked_source_dimension: [f64; 2],
    pub baked_source_texture: Option<String>,
    pub additional_source_textures: Vec<Option<String>>,
    pub default_material: String,
    pub alternate_material: Option<String>,
    pub alternate_material_split_index: i32,
    pub pixels_per_unreal_unit: f32,
    pub pivot_mode: ESpritePivotMode,
    pub custom_pivot_point: [f64; 2],
    pub body_setup_export: i32,
    pub sockets: Vec<FPaperSpriteSocket>,
    pub baked_render_data: Vec<[f32; 4]>,
}

impl UPaperSprite {
    /// Decode a UPaperSprite export from serialized package bytes.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let package = FPackage::read(bytes).map_err(|e| format!("PaperSprite package: {e}"))?;
        let export = package
            .exports
            .iter()
            .find(|e| e.asset && package.object(e.class) == Ok("PaperSprite"))
            .ok_or("Missing PaperSprite asset export")?;
        let tags = FPropertyTag::read(bytes, &package, export)
            .map_err(|e| format!("PaperSprite properties: {e}"))?;
        Self::from_tags(&package, &tags)
    }

    /// Populate UPaperSprite fields from decoded asset property tags.
    pub fn from_tags(package: &FPackage, tags: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let version = package.summary.property_version();
        let default_material = read_imported_field(package, tags, "DefaultMaterial")?
            .unwrap_or_else(|| DEFAULT_SPRITE_MATERIAL.to_owned());
        let additional_source_textures =
            match tags.iter().find(|t| t.name == "AdditionalSourceTextures") {
                Some(tag) => read_object_array(package, tag)?,
                None => Vec::new(),
            };
        let baked_render_data = match tags.iter().find(|t| t.name == "BakedRenderData") {
            Some(tag) => read_vector4_array(tag, &package.names, version)?,
            None => Vec::new(),
        };
        let sockets = read_sockets(package, tags, version)?;
        Ok(Self {
            source_uv: read_vector2d(tags, "SourceUV", [0.; 2])?,
            source_dimension: read_vector2d(tags, "SourceDimension", [0.; 2])?,
            baked_source_uv: read_vector2d(tags, "BakedSourceUV", [0.; 2])?,
            baked_source_dimension: read_vector2d(tags, "BakedSourceDimension", [0.; 2])?,
            baked_source_texture: read_imported_field(package, tags, "BakedSourceTexture")?,
            additional_source_textures,
            default_material,
            alternate_material: read_imported_field(package, tags, "AlternateMaterial")?,
            alternate_material_split_index: read_i32(tags, "AlternateMaterialSplitIndex", -1)?,
            pixels_per_unreal_unit: read_f32(tags, "PixelsPerUnrealUnit", 2.56)?,
            pivot_mode: ESpritePivotMode::from_tags(package, tags)?,
            custom_pivot_point: read_vector2d(tags, "CustomPivotPoint", [0.; 2])?,
            body_setup_export: read_object_index(tags, "BodySetup", 0)?,
            sockets,
            baked_render_data,
        })
    }

    /// Return material slots ordered by default section and optional alternate split section.
    pub fn material_slots(&self) -> Vec<String> {
        let mut slots = vec![self.default_material.clone()];
        let split = self.alternate_material_split_index;
        if split >= 0 && (split as usize) < self.baked_render_data.len() && split % 3 == 0 {
            slots.push(
                self.alternate_material
                    .clone()
                    .unwrap_or_else(|| self.default_material.clone()),
            );
        }
        slots
    }
}

/// Read an optional 2D vector serialized as double or legacy float coordinates.
pub(crate) fn read_vector2d(
    tags: &[FPropertyTag<'_>],
    name: &str,
    default: [f64; 2],
) -> Result<[f64; 2], String> {
    let Some(tag) = tags.iter().find(|t| t.name == name) else {
        return Ok(default);
    };
    let mut ar = FArchive::new(tag.data);
    let value = match tag.data.len() {
        16 => ar.doubles::<2>().map_err(|e| format!("Read {name}: {e}"))?,
        8 => read_floats::<2>(&mut ar, name)
            .map_err(|e| format!("Read legacy {name}: {e}"))?
            .map(f64::from),
        other => return Err(format!("Unexpected {name} Vector2D length {other}")),
    };
    if !value.iter().all(|v| v.is_finite()) {
        return Err(format!("Nonfinite Vector2D in {name}"));
    }
    Ok(value)
}

/// Read BakedRenderData FVector4 array supporting both 32-byte double and 16-byte float layouts.
fn read_vector4_array(
    tag: &FPropertyTag<'_>,
    names: &FNameMap,
    version: i32,
) -> Result<Vec<[f32; 4]>, String> {
    let ty = |i| tag.types.get(i).map(String::as_str);
    if ty(0) != Some("ArrayProperty") || ty(1) != Some("StructProperty") {
        return Err(format!("Expected StructProperty array in {}", tag.name));
    }
    let mut ar = FArchive::new(tag.data);
    let count = ar
        .count("vector4 array")
        .map_err(|e| format!("{} count failed: {e}", tag.name))?;
    if (500..1012).contains(&version) {
        let (inner, _) = FPropertyTag::legacy(&mut ar, names, version)
            .map_err(|e| format!("{} header failed: {e}", tag.name))?
            .ok_or_else(|| format!("Missing {} inner tag", tag.name))?;
        if inner.types.get(1).map(String::as_str) != Some("Vector4") {
            return Err(format!("Expected Vector4 array elements in {}", tag.name));
        }
    }
    if count == 0 {
        return Ok(Vec::new());
    }
    let remaining = tag.data.len().saturating_sub(ar.position);
    let stride = remaining / count;
    if !remaining.is_multiple_of(count) || !matches!(stride, 16 | 32) {
        return Err(format!(
            "Invalid {} element stride ({remaining} bytes for {count} items)",
            tag.name
        ));
    }
    let mut items = Vec::with_capacity(count);
    for _ in 0..count {
        let entry = if stride == 32 {
            ar.doubles::<4>()
                .map_err(|e| format!("{} double4: {e}", tag.name))?
                .map(|v| v as f32)
        } else {
            read_floats::<4>(&mut ar, &tag.name).map_err(|e| format!("{} float4: {e}", tag.name))?
        };
        if !entry.iter().all(|v| v.is_finite()) {
            return Err(format!("Nonfinite entry in {}", tag.name));
        }
        items.push(entry);
    }
    Ok(items)
}

/// Resolve an imported package path referenced by an ObjectProperty tag.
pub(crate) fn read_imported_field(
    package: &FPackage,
    tags: &[FPropertyTag<'_>],
    name: &str,
) -> Result<Option<String>, String> {
    let index = read_object_index(tags, name, 0)?;
    if index >= 0 {
        return Ok(None);
    }
    package
        .imported_package(index)
        .map(|s| s.map(str::to_owned))
        .map_err(|e| format!("Resolve {name}: {e}"))
}

/// Decode an ArrayProperty<ObjectProperty> into optional imported package paths.
pub(crate) fn read_object_array(
    package: &FPackage,
    tag: &FPropertyTag<'_>,
) -> Result<Vec<Option<String>>, String> {
    let ty = |i| tag.types.get(i).map(String::as_str);
    if ty(0) != Some("ArrayProperty") || ty(1) != Some("ObjectProperty") {
        return Err(format!("Expected ObjectProperty array in {}", tag.name));
    }
    let mut ar = FArchive::new(tag.data);
    let count = ar
        .count("object array")
        .map_err(|e| format!("{} count failed: {e}", tag.name))?;
    if count > tag.data.len().saturating_sub(ar.position) / 4 {
        return Err(format!("Truncated {} array", tag.name));
    }
    let mut out = Vec::with_capacity(count);
    for slot in 0..count {
        let index = ar
            .i32("object")
            .map_err(|e| format!("{}[{slot}]: {e}", tag.name))?;
        let path = if index < 0 {
            package
                .imported_package(index)
                .map_err(|e| format!("{}[{slot}] package: {e}", tag.name))?
                .map(str::to_owned)
        } else {
            None
        };
        out.push(path);
    }
    Ok(out)
}

/// Read an optional signed object index field with a fallback default.
pub(crate) fn read_object_index(
    tags: &[FPropertyTag<'_>],
    name: &str,
    default: i32,
) -> Result<i32, String> {
    let Some(tag) = tags.iter().find(|t| t.name == name) else {
        return Ok(default);
    };
    tag.object_index().map_err(|e| format!("Read {name}: {e}"))
}

/// Read an optional i32 property with a fallback default.
pub(crate) fn read_i32(tags: &[FPropertyTag<'_>], name: &str, default: i32) -> Result<i32, String> {
    let Some(tag) = tags.iter().find(|t| t.name == name) else {
        return Ok(default);
    };
    FArchive::new(tag.data)
        .i32(name)
        .map_err(|e| format!("Read {name}: {e}"))
}

/// Read N little-endian f32 coordinates from a serialized archive.
pub(crate) fn read_floats<const N: usize>(
    ar: &mut FArchive<'_>,
    field: &str,
) -> Result<[f32; N], String> {
    let mut result = [0.; N];
    for (index, item) in result.iter_mut().enumerate() {
        let bytes = ar
            .take(4)
            .map_err(|e| format!("Float {field}[{index}] failed: {e}"))?;
        let array: [u8; 4] = bytes
            .try_into()
            .map_err(|e| format!("Invalid {field}[{index}]: {e}"))?;
        *item = f32::from_le_bytes(array);
        if !item.is_finite() {
            return Err(format!("Non-finite float {field}[{index}]"));
        }
    }
    Ok(result)
}

/// Read an optional f32 property with a fallback default.
pub(crate) fn read_f32(tags: &[FPropertyTag<'_>], name: &str, default: f32) -> Result<f32, String> {
    let Some(tag) = tags.iter().find(|t| t.name == name) else {
        return Ok(default);
    };
    let value = read_floats::<1>(&mut FArchive::new(tag.data), name)?[0];
    Ok(value)
}

/// Decode FPaperSpriteSocket records when present in sprite metadata.
fn read_sockets(
    package: &FPackage,
    tags: &[FPropertyTag<'_>],
    version: i32,
) -> Result<Vec<FPaperSpriteSocket>, String> {
    let Some(tag) = tags.iter().find(|t| t.name == "Sockets") else {
        return Ok(Vec::new());
    };
    let rows = tag
        .structures(&package.names, version, "PaperSpriteSocket")
        .map_err(|e| format!("Sprite sockets: {e}"))?;
    let mut sockets = Vec::with_capacity(rows.len());
    for row in &rows {
        let name = row
            .iter()
            .find(|t| t.name == "SocketName")
            .map(|t| package.names.resolve(&mut FArchive::new(t.data)))
            .transpose()
            .map_err(|e| format!("Socket name: {e}"))?
            .unwrap_or_default();
        sockets.push(FPaperSpriteSocket {
            local_transform: FTransform::identity(),
            socket_name: name,
        });
    }
    Ok(sockets)
}
