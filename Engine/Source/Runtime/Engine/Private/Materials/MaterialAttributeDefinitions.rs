use super::{FMaterialArgument, FMaterialCompiler, Guid, Pin, Register};
use super::{FPackage, Scope, Tag};
use crate::materials::FMaterialParameterValue as Value;
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

struct FLayerBlendEntry {
    blend_type: u8,
    layer_input: Pin,
    height_input: Pin,
    preview_weight: f32,
    const_layer: [f32; 3],
    const_height: f32,
}

/// Decode either 12-byte FVector3f or 24-byte FVector3d constants into an RGB triple.
fn read_vector3(data: &[u8]) -> Result<[f32; 3], String> {
    match data.len() {
        12 => Value::components(data).map_err(|e| format!("Float3 constant: {e}")),
        24 => {
            let mut out = [0.; 3];
            for (dst, chunk) in out.iter_mut().zip(data.as_chunks::<8>().0) {
                *dst = f64::from_le_bytes(*chunk) as f32;
                if !dst.is_finite() {
                    return Err("Non-finite 3D vector constant".into());
                }
            }
            Ok(out)
        }
        other => Err(format!("Unexpected vector byte count {other}")),
    }
}

/// Parse ELandscapeLayerBlendType from either legacy byte or serialized enum FName.
fn resolve_blend_type(p: &FPackage, fields: &[Tag<'_>]) -> Result<u8, String> {
    let Some(tag) = fields.iter().find(|t| t.name == "BlendType") else {
        return Ok(0);
    };
    if let [byte] = tag.data {
        return Ok(*byte);
    }
    let name = p
        .names
        .resolve(&mut FArchive::new(tag.data))
        .map_err(|e| format!("Layer BlendType: {e}"))?;
    match name.rsplit("::").next() {
        Some("LB_WeightBlend") => Ok(0),
        Some("LB_AlphaBlend") => Ok(1),
        Some("LB_HeightBlend") => Ok(2),
        _ => Err(format!("Unsupported blend type {name}")),
    }
}

/// Parse one serialized FLayerBlendInput struct using UE default property fallbacks.
fn parse_layer_entry(p: &FPackage, row: &[Tag<'_>]) -> Result<FLayerBlendEntry, String> {
    let opt_pin = |key: &str| -> Result<Pin, String> {
        let Some(tag) = row.iter().find(|t| t.name == key) else {
            return Ok(Pin {
                expression: 0,
                output: 0,
                mask: [0; 5],
                constant: None,
            });
        };
        Pin::from_package(p, tag.data, None).map_err(|e| format!("Layer.{key}: {e}"))
    };
    let scalar = |key: &str, default: f32| -> Result<f32, String> {
        let Some(tag) = row.iter().find(|t| t.name == key) else {
            return Ok(default);
        };
        Ok(Value::components::<1>(tag.data).map_err(|e| format!("Layer.{key}: {e}"))?[0])
    };
    let const_layer = match row.iter().find(|t| t.name == "ConstLayerInput") {
        Some(tag) => read_vector3(tag.data)?,
        None => [0.; 3],
    };
    Ok(FLayerBlendEntry {
        blend_type: resolve_blend_type(p, row)?,
        layer_input: opt_pin("LayerInput")?,
        height_input: opt_pin("HeightInput")?,
        preview_weight: scalar("PreviewWeight", 0.)?,
        const_layer,
        const_height: scalar("ConstHeightInput", 0.)?,
    })
}

/// Read Layers array, optional DefaultInput pin, and LegacyBlendBehavior flag on LandscapeLayerBlend.
fn parse_landscape_layers(
    p: &FPackage,
    fields: &[Tag<'_>],
) -> Result<(Vec<FLayerBlendEntry>, Option<Pin>, bool), String> {
    let default_pin = if fields.iter().any(|t| t.name == "DefaultInput") {
        let pin = FMaterialCompiler::pin(p, fields, "DefaultInput")?;
        (pin.expression != 0).then_some(pin)
    } else {
        None
    };
    let legacy = fields
        .iter()
        .find(|t| t.name == "LegacyBlendBehavior")
        .and_then(|t| p.names.resolve(&mut FArchive::new(t.data)).ok())
        .is_some_and(|n| n.rsplit("::").next() == Some("UseLegacy"));
    let mut entries = Vec::new();
    if let Some(tag) = fields.iter().find(|t| t.name == "Layers") {
        let rows = tag
            .structures(&p.names, p.summary.property_version(), "LayerBlendInput")
            .map_err(|e| format!("Read Layers: {e}"))?;
        for row in rows {
            entries.push(parse_layer_entry(p, &row)?);
        }
    }
    Ok((entries, default_pin, legacy))
}

#[derive(Default, Clone)]
pub(super) struct FMaterialAttributes(BTreeMap<&'static str, Register>);

const FIELDS: [(&str, Guid, usize); 16] = [
    (
        "BaseColor",
        [0x69b8d336, 0x16ed4d49, 0x9aa49729, 0x2f050f7a],
        0,
    ),
    (
        "Metallic",
        [0x57c3a161, 0x7f064296, 0xb00b24a5, 0xa496f34c],
        1,
    ),
    (
        "Specular",
        [0x9fdab399, 0x25564cc9, 0x8cd2d572, 0xc12c8fed],
        2,
    ),
    (
        "Roughness",
        [0xd1dd967c, 0x4cad47d3, 0x9e6346fb, 0x08ecf210],
        3,
    ),
    (
        "Anisotropy",
        [0x55e2b4fb, 0xc1c54db2, 0x9f11875f, 0x7231eb1e],
        4,
    ),
    (
        "EmissiveColor",
        [0xb769b54d, 0xd08d4440, 0xabc21ba6, 0xcd27d0e2],
        5,
    ),
    (
        "Opacity",
        [0xb8f50fba, 0x2a754ec1, 0x9ef672cf, 0xeb27bf51],
        6,
    ),
    (
        "OpacityMask",
        [0x679ffb17, 0x2bb5422c, 0xad520483, 0x166e0c75],
        7,
    ),
    (
        "Normal",
        [0x0fa2821a, 0x200f4a4a, 0xb719b789, 0xc1259c64],
        8,
    ),
    (
        "Tangent",
        [0xd5f8e9cf, 0xcdc3468d, 0xb10e4465, 0x596a7bba],
        9,
    ),
    (
        "WorldPositionOffset",
        [0xf905f895, 0xd5814314, 0x916d2434, 0x8c40ce9e],
        10,
    ),
    (
        "SubsurfaceColor",
        [0x5b8fc679, 0x51ce4082, 0x9d777bee, 0xf4f72c44],
        11,
    ),
    (
        "CustomData0",
        [0x9e502e69, 0x3c8f48fa, 0x94645cfd, 0x28e5428d],
        12,
    ),
    (
        "CustomData1",
        [0xbe4f2ffd, 0x12fc4296, 0xb0124eea, 0x12c28d92],
        13,
    ),
    (
        "AmbientOcclusion",
        [0xe8ebd0ad, 0xb1654cbe, 0xb079c3a8, 0xb39b9f15],
        14,
    ),
    (
        "Refraction",
        [0xd0b0fa03, 0x14d74455, 0xa851bac5, 0x81a0788b],
        15,
    ),
];

/// Strip the serialized inner property descriptor from a native struct array.
fn array<'a>(p: &FPackage, fields: &[Tag<'a>], key: &str) -> Result<(usize, FArchive<'a>), String> {
    let tag = fields
        .iter()
        .find(|t| t.name == key)
        .ok_or_else(|| format!("Missing {key}"))?;
    let mut ar = FArchive::new(tag.data);
    let count = ar.count(key).map_err(|e| format!("{key} count: {e}"))?;
    let version = p.summary.property_version();
    if (500..1012).contains(&version) {
        let (_, size) = Tag::legacy(&mut ar, &p.names, version)
            .map_err(|e| format!("{key} schema: {e}"))?
            .ok_or("No inner struct")?;
        if size != tag.data.len() - ar.position {
            return Err(format!("Invalid {key} element bytes {size}"));
        }
    }
    if count > 256 {
        return Err(format!("Invalid {key} element count {count}"));
    }
    Ok((count, ar))
}

/// Resolve the serialized GUID rather than relying on pin display order.
fn keys(p: &FPackage, fields: &[Tag<'_>], key: &str) -> Result<Vec<&'static str>, String> {
    let (count, mut ar) = array(p, fields, key).map_err(|e| format!("{key} types: {e}"))?;
    let mut names = Vec::new();
    for index in 0..count {
        let id = ar.guid().map_err(|e| format!("Attribute {index}: {e}"))?;
        let &(name, _, _) = FIELDS
            .iter()
            .find(|(_, guid, _)| *guid == id)
            .ok_or_else(|| format!("Unknown material property {id:x?}"))?;
        names.push(name)
    }
    Ok(names)
}

impl FMaterialCompiler<'_> {
    /// Follow a struct-valued expression once per caller scope and cache the resulting attribute bundle.
    pub(super) fn attributes(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        depth: usize,
    ) -> Result<FMaterialAttributes, String> {
        let key = (scope.id, pin.expression, pin.output, pin.mask);
        if let Some(cached) = self.attr_memo.get(&key) {
            return Ok(cached.clone());
        }
        if depth >= 96 || self.remaining == 0 {
            return Err("Material layer recursion limit".into());
        }
        self.remaining -= 1;
        let result = self.attributes_uncached(scope, pin, depth)?;
        self.attr_memo.insert(key, result.clone());
        Ok(result)
    }

    /// Resolve attribute branch pins for FeatureLevelSwitch, QualitySwitch, and StaticSwitch nodes.
    fn attribute_switch_pin(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        kind: &str,
        depth: usize,
    ) -> Result<Pin, String> {
        let p = scope.package;
        let pick = |name: &str, index: usize| -> Result<Pin, String> {
            let default =
                Self::pin(p, fields, "Default").map_err(|e| format!("{kind} default: {e}"))?;
            if let Some(tag) = fields.iter().find(|t| t.name == *name && t.index == index) {
                let candidate = Pin::from_package(p, tag.data, None)
                    .map_err(|e| format!("{kind} branch: {e}"))?;
                if candidate.expression != 0 {
                    return Ok(candidate);
                }
            }
            Ok(default)
        };
        match kind {
            "MaterialExpressionFeatureLevelSwitch" => pick("Inputs", 4),
            "MaterialExpressionQualitySwitch" => pick("Inputs", 1),
            _ => {
                let default_on = fields
                    .iter()
                    .any(|t| t.name == "DefaultValue" && t.flags & 16 != 0);
                let enabled = if let Some(tag) = fields.iter().find(|t| t.name == "Value") {
                    let cond = Pin::from_package(p, tag.data, None)
                        .map_err(|e| format!("StaticSwitch.Value: {e}"))?;
                    if cond.expression != 0 {
                        let reg = self.emit(scope, cond, depth)?;
                        let row = self.program.instructions[reg];
                        if row[0] != 0. {
                            return Err("Non-constant attribute static switch".into());
                        }
                        row[1] != 0.
                    } else {
                        default_on
                    }
                } else {
                    default_on
                };
                Self::pin(p, fields, if enabled { "A" } else { "B" })
            }
        }
    }

    /// Resolve a struct-valued expression directly without checking the scope cache.
    fn attributes_uncached(
        &mut self,
        scope: &Scope<'_>,
        pin: Pin,
        depth: usize,
    ) -> Result<FMaterialAttributes, String> {
        let p = scope.package;
        let pin = pin
            .routed(scope.bytes, p, self.instances)
            .map_err(|e| format!("Layer route: {e}"))?;
        if pin.expression == 0 {
            return Ok(FMaterialAttributes::default());
        }
        let id = usize::try_from(pin.expression).map_err(|e| format!("Layer expression: {e}"))?;
        let export = p.exports.get(id - 1).ok_or("Missing layer expression")?;
        let fields =
            Tag::read(scope.bytes, p, export).map_err(|e| format!("Layer {}: {e}", export.name))?;
        let depth = depth + 1;
        match p
            .object(export.class)
            .map_err(|e| format!("Layer type: {e}"))?
        {
            "MaterialExpressionMaterialFunctionCall" => self
                .call(scope, &fields, pin.output as usize, depth, Self::attributes)
                .map_err(|e| format!("Layer call: {e}")),
            "MaterialExpressionFunctionInput" => {
                let id = Self::guid(&fields, "Id").map_err(|e| format!("Layer parameter: {e}"))?;
                match scope.args.get(&id) {
                    Some(FMaterialArgument::Pending(caller_pin)) => {
                        let caller = scope.caller.ok_or("Missing layer caller scope")?;
                        self.attributes(caller, caller_pin.clone(), depth)
                    }
                    _ => Err(format!("Missing attribute argument {id:x?}")),
                }
            }
            "MaterialExpressionGetMaterialAttributes" if pin.output == 0 => {
                let input = Self::pin(p, &fields, "MaterialAttributes")
                    .map_err(|e| format!("Pass-through: {e}"))?;
                self.attributes(scope, input, depth)
                    .map_err(|e| format!("Layer source: {e}"))
            }
            "MaterialExpressionBlendMaterialAttributes" => self
                .blend_attributes(scope, &fields, depth)
                .map_err(|e| format!("Layer blend: {e}")),
            "MaterialExpressionFeatureLevelSwitch"
            | "MaterialExpressionQualitySwitch"
            | "MaterialExpressionStaticSwitch" => {
                let class = p.object(export.class).unwrap_or_default().to_owned();
                let branch = self.attribute_switch_pin(scope, &fields, &class, depth)?;
                self.attributes(scope, branch, depth)
            }
            "MaterialExpressionMakeMaterialAttributes" => {
                let mut values = FMaterialAttributes::default();
                let ordered = FIELDS
                    .iter()
                    .filter(|(n, _, _)| *n == "Normal")
                    .chain(FIELDS.iter().filter(|(n, _, _)| *n != "Normal"));
                for (name, _, _) in ordered {
                    if let Some(field) = fields.iter().find(|t| t.name == *name) {
                        let input = Pin::from_package(p, field.data, None)
                            .map_err(|e| format!("Read {name}: {e}"))?;
                        if input.expression != 0 {
                            let reg = self
                                .emit(scope, input, depth)
                                .map_err(|e| format!("Make {name}: {e}"))?;
                            if *name == "Normal" && self.program.normal_output.is_none() {
                                self.program.normal_output = Some(reg);
                            }
                            values.0.insert(name, reg);
                        }
                    }
                }
                Ok(values)
            }
            "MaterialExpressionSetMaterialAttributes" => {
                let names = keys(p, &fields, "AttributeSetTypes")
                    .map_err(|e| format!("Write fields: {e}"))?;
                let (count, mut ar) =
                    array(p, &fields, "Inputs").map_err(|e| format!("Layer pins: {e}"))?;
                if count != names.len() + 1 {
                    return Err(format!("Unexpected layer input count {count}"));
                }
                let source =
                    Pin::package_header(p, &mut ar).map_err(|e| format!("Layer source: {e}"))?;
                let mut values = self
                    .attributes(scope, source, depth)
                    .map_err(|e| format!("Base attributes: {e}"))?;
                let mut pairs = Vec::with_capacity(names.len());
                for name in names {
                    let input = Pin::package_header(p, &mut ar)
                        .map_err(|e| format!("Read layer {name}: {e}"))?;
                    pairs.push((name, input));
                }
                for (name, input) in pairs
                    .iter()
                    .filter(|(n, _)| *n == "Normal")
                    .chain(pairs.iter().filter(|(n, _)| *n != "Normal"))
                {
                    if input.expression != 0 {
                        let reg = self
                            .emit(scope, input.clone(), depth)
                            .map_err(|e| format!("Set {name}: {e}"))?;
                        if *name == "Normal" && self.program.normal_output.is_none() {
                            self.program.normal_output = Some(reg);
                        }
                        values.0.insert(name, reg);
                    }
                }
                Ok(values)
            }
            "MaterialExpressionLandscapeLayerBlend" => self
                .blend_landscape_attributes(scope, &fields, depth)
                .map_err(|e| format!("Landscape blend: {e}")),
            "MaterialExpressionLandscapeLayerWeight" => self
                .layer_weight_attributes(scope, &fields, depth)
                .map_err(|e| format!("Landscape weight: {e}")),
            kind => Err(format!("Unsupported attribute source {kind}")),
        }
    }

    /// Read one property with the default value for an unconnected input.
    pub(super) fn attribute_value(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        kind: &str,
        output: usize,
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let name = if kind == "GetMaterialAttributes" {
            let index = output
                .checked_sub(1)
                .ok_or("Expected a scalar or vector output")?;
            *keys(p, fields, "AttributeGetTypes")
                .map_err(|e| format!("Read fields: {e}"))?
                .get(index)
                .ok_or("Missing field selector")?
        } else {
            FIELDS
                .iter()
                .find(|(_, _, i)| *i == output)
                .map(|(name, _, _)| *name)
                .ok_or("Unsupported material output")?
        };
        let source =
            Self::pin(p, fields, "MaterialAttributes").map_err(|e| format!("Get {name}: {e}"))?;
        let inputs = self
            .attributes(scope, source, depth)
            .map_err(|e| format!("Read {name}: {e}"))?;
        if let Some(&value) = inputs.0.get(name) {
            return Ok(value);
        }
        self.default_attribute(name)
            .map_err(|e| format!("Read {name}: {e}"))
    }

    /// Resolve native pixel defaults before interpolating partially populated layers.
    fn default_attribute(&mut self, name: &str) -> Result<Register, String> {
        let default = match name {
            "Normal" => [0., 0., 1.],
            "Tangent" => [1., 0., 0.],
            "Specular" | "Roughness" => [0.5; 3],
            "CustomData1" => [0.1; 3],
            "Opacity" | "OpacityMask" | "SubsurfaceColor" | "CustomData0" | "AmbientOcclusion"
            | "Refraction" => [1.; 3],
            _ => [0.; 3],
        };
        self.push(0, default)
            .map_err(|e| format!("Default {name}: {e}"))
    }

    /// Compile only the selected pixel branch or interpolate the union of both property sets.
    fn blend_attributes(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        depth: usize,
    ) -> Result<FMaterialAttributes, String> {
        let p = scope.package;
        let mode = fields
            .iter()
            .find(|tag| tag.name == "PixelAttributeBlendType")
            .map(|tag| p.names.resolve(&mut FArchive::new(tag.data)))
            .transpose()
            .map_err(|e| format!("Pixel blend option: {e}"))?;
        let layer = |compiler: &mut Self, key: &str| {
            if !fields.iter().any(|tag| tag.name == key) {
                return Ok(FMaterialAttributes::default());
            }
            let pin = Self::pin(p, fields, key).map_err(|e| format!("Blend {key} pin: {e}"))?;
            compiler
                .attributes(scope, pin, depth)
                .map_err(|e| format!("Blend {key}: {e}"))
        };
        match mode.as_deref().and_then(|s| s.rsplit("::").next()) {
            Some("UseA") => return layer(self, "A"),
            Some("UseB") => return layer(self, "B"),
            Some("Blend") | None => {}
            Some(other) => return Err(format!("Unknown blend option {other}")),
        }
        let a = layer(self, "A").map_err(|e| format!("Bottom layer: {e}"))?;
        let b = layer(self, "B").map_err(|e| format!("Top layer: {e}"))?;
        let alpha = Self::pin(p, fields, "Alpha").map_err(|e| format!("Layer alpha pin: {e}"))?;
        let weight = self
            .emit(scope, alpha, depth)
            .map_err(|e| format!("Layer alpha: {e}"))?;
        let mut blended = FMaterialAttributes::default();
        for (name, _, _) in FIELDS {
            let left = a.0.get(name).copied();
            let right = b.0.get(name).copied();
            if left.is_none() && right.is_none() {
                continue;
            }
            let x = match left {
                Some(v) => v,
                None => self
                    .default_attribute(name)
                    .map_err(|e| format!("Bottom default: {e}"))?,
            };
            let y = match right {
                Some(v) => v,
                None => self
                    .default_attribute(name)
                    .map_err(|e| format!("Top default: {e}"))?,
            };
            let value = if x == y {
                x
            } else {
                self.push(10, [x as f32, y as f32, weight as f32])
                    .map_err(|e| format!("Blend {name}: {e}"))?
            };
            blended.0.insert(name, value);
        }
        Ok(blended)
    }

    /// Publish material outputs after the complete layer chain has been evaluated.
    pub(super) fn bind_attributes(
        &mut self,
        values: FMaterialAttributes,
        fields: &[Tag<'_>],
    ) -> Result<(), String> {
        let get = |key: &str| values.0.get(key).copied();
        self.program.color = match get("BaseColor") {
            Some(reg) => reg,
            None => self
                .push(0, [0.; 3])
                .map_err(|e| format!("Default base: {e}"))?,
        };
        self.program.normal_output = get("Normal");
        self.program.world_space_normal = fields
            .iter()
            .any(|t| t.name == "bTangentSpaceNormal" && t.flags & 16 == 0);
        self.program.metallic_output = get("Metallic");
        self.program.specular_output = get("Specular");
        self.program.roughness_output = get("Roughness");
        self.program.emissive_output = get("EmissiveColor");
        self.program.subsurface_output = get("SubsurfaceColor");
        self.program.custom_data0 = get("CustomData0");
        self.program.ambient_occlusion = get("AmbientOcclusion");
        self.program.refraction_output = get("Refraction");
        self.program.opacity_output =
            if self.program.domain == super::EMaterialDomain::DeferredDecal {
                get("Opacity").or_else(|| get("OpacityMask"))
            } else {
                get("OpacityMask").or_else(|| get("Opacity"))
            };
        Ok(())
    }

    /// Recognize two-component sources when appending the third vector component.
    pub(super) fn is_pair(
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        key: &str,
    ) -> Result<bool, String> {
        let p = scope.package;
        let pin = Self::pin(p, fields, key).map_err(|e| format!("Vector width: {e}"))?;
        if pin.mask[0] != 0 {
            return Ok(pin.mask[1..].iter().filter(|v| **v != 0).count() == 2);
        }
        if pin.expression <= 0 {
            return Ok(false);
        }
        let item = p
            .exports
            .get(pin.expression as usize - 1)
            .ok_or("Missing append source")?;
        match p
            .object(item.class)
            .map_err(|e| format!("Append source type: {e}"))?
        {
            "MaterialExpressionTextureCoordinate" | "MaterialExpressionConstant2Vector" => Ok(true),
            "MaterialExpressionComponentMask" => {
                let tags =
                    Tag::read(scope.bytes, p, item).map_err(|e| format!("Append mask: {e}"))?;
                Ok(tags
                    .iter()
                    .filter(|t| {
                        matches!(t.name.as_str(), "R" | "G" | "B" | "A") && t.flags & 16 != 0
                    })
                    .count()
                    == 2)
            }
            _ => Ok(false),
        }
    }

    /// Resolve per-layer preview/terrain weights and inverse normalized weight sum for Landscape blends.
    fn landscape_layer_weights(
        &mut self,
        scope: &Scope<'_>,
        layers: &[FLayerBlendEntry],
        use_legacy: bool,
        depth: usize,
    ) -> Result<(Vec<Option<Register>>, Option<Register>), String> {
        let mut weights = vec![None; layers.len()];
        let mut weight_sum: Option<Register> = None;
        let mut has_height = false;
        for (i, layer) in layers.iter().enumerate() {
            if layer.preview_weight <= 0. {
                continue;
            }
            let base_w = self.push(0, [layer.preview_weight; 3])?;
            let w = if layer.blend_type == 2 {
                has_height = true;
                let h = if layer.height_input.expression != 0 {
                    self.emit(scope, layer.height_input.clone(), depth)?
                } else {
                    self.push(0, [layer.const_height; 3])?
                };
                let neg_one = self.push(0, [-1.; 3])?;
                let one = self.push(0, [1.; 3])?;
                let mapped = self.push(10, [neg_one as f32, one as f32, base_w as f32])?;
                let sum = self.push(4, [mapped as f32, h as f32, 0.])?;
                let lo = self.push(0, [0.0001; 3])?;
                self.push(27, [sum as f32, lo as f32, one as f32])?
            } else {
                base_w
            };
            weights[i] = Some(w);
            if layer.blend_type != 1 {
                weight_sum = Some(match weight_sum {
                    Some(prev) => self.push(4, [prev as f32, w as f32, 0.])?,
                    None => w,
                });
            }
        }
        let inv_sum = if use_legacy && !has_height {
            None
        } else if let Some(sum) = weight_sum {
            let min_denom = self.push(0, [if use_legacy { 1e-4 } else { 1. }; 3])?;
            let denom = self.push(57, [sum as f32, min_denom as f32, 0.])?;
            let one = self.push(0, [1.; 3])?;
            Some(self.push(7, [one as f32, denom as f32, 0.])?)
        } else {
            None
        };
        Ok((weights, inv_sum))
    }

    /// Combine weighted/height-blended deltas and sequential alpha-blended terms onto a base register.
    fn combine_landscape_terms(
        &mut self,
        base: Register,
        delta_base: Option<Register>,
        layers: &[(u8, Option<Register>, Register)],
        inv_sum: Option<Register>,
    ) -> Result<Register, String> {
        let mut out = base;
        for &(blend_type, weight_opt, val) in layers {
            let Some(w) = weight_opt else { continue };
            if blend_type == 1 {
                continue;
            }
            let contrib = match delta_base {
                Some(d) => self.push(5, [val as f32, d as f32, 0.])?,
                None => val,
            };
            let norm_w = match inv_sum {
                Some(inv) => self.push(6, [w as f32, inv as f32, 0.])?,
                None => w,
            };
            let term = self.push(6, [contrib as f32, norm_w as f32, 0.])?;
            out = self.push(4, [out as f32, term as f32, 0.])?;
        }
        for &(blend_type, weight_opt, val) in layers {
            let Some(w) = weight_opt else { continue };
            if blend_type == 1 {
                out = self.push(10, [out as f32, val as f32, w as f32])?;
            }
        }
        Ok(out)
    }

    /// Evaluate active layer material attribute graphs matching enabled terrain weights.
    fn collect_landscape_layer_attrs(
        &mut self,
        scope: &Scope<'_>,
        entries: &[FLayerBlendEntry],
        weights: &[Option<Register>],
        depth: usize,
    ) -> Result<Vec<FMaterialAttributes>, String> {
        let mut out = Vec::with_capacity(entries.len());
        for (entry, &w) in entries.iter().zip(weights) {
            if w.is_some() && entry.layer_input.expression != 0 {
                out.push(self.attributes(scope, entry.layer_input.clone(), depth)?);
            } else {
                out.push(FMaterialAttributes::default());
            }
        }
        Ok(out)
    }

    /// Blend structured MaterialAttributes layers through MaterialExpressionLandscapeLayerBlend.
    pub(super) fn blend_landscape_attributes(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        depth: usize,
    ) -> Result<FMaterialAttributes, String> {
        let (entries, default_pin, use_legacy) = parse_landscape_layers(scope.package, fields)?;
        let (weights, inv_sum) =
            self.landscape_layer_weights(scope, &entries, use_legacy, depth)?;
        let default_attrs = match default_pin {
            Some(pin) => self.attributes(scope, pin, depth)?,
            None => FMaterialAttributes::default(),
        };
        let layer_attrs = self.collect_landscape_layer_attrs(scope, &entries, &weights, depth)?;
        let mut result = FMaterialAttributes::default();
        let ordered = FIELDS
            .iter()
            .filter(|(n, _, _)| *n == "Normal")
            .chain(FIELDS.iter().filter(|(n, _, _)| *n != "Normal"));
        for (name, _, _) in ordered {
            let any = default_attrs.0.contains_key(name)
                || weights
                    .iter()
                    .zip(&layer_attrs)
                    .any(|(w, a)| w.is_some() && a.0.contains_key(name));
            if !any {
                continue;
            }
            let default_reg = match default_attrs.0.get(name) {
                Some(&r) => r,
                None if use_legacy => self.push(0, [0.; 3])?,
                None => self.default_attribute(name)?,
            };
            let delta_base =
                (!use_legacy || default_attrs.0.contains_key(name)).then_some(default_reg);
            let mut per_layer = Vec::new();
            for (entry, (&w, attrs)) in entries.iter().zip(weights.iter().zip(&layer_attrs)) {
                if w.is_none() {
                    continue;
                }
                let val = match attrs.0.get(name) {
                    Some(&r) => r,
                    None if use_legacy => self.push(0, [0.; 3])?,
                    None => self.default_attribute(name)?,
                };
                per_layer.push((entry.blend_type, w, val));
            }
            let reg = self.combine_landscape_terms(default_reg, delta_base, &per_layer, inv_sum)?;
            if *name == "Normal" && self.program.normal_output.is_none() {
                self.program.normal_output = Some(reg);
            }
            result.0.insert(name, reg);
        }
        Ok(result)
    }

    /// Evaluate scalar/vector LandscapeLayerBlend outputs using preview or terrain weights.
    pub(super) fn blend_landscape_value(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let (entries, default_pin, use_legacy) = parse_landscape_layers(scope.package, fields)?;
        let (weights, inv_sum) =
            self.landscape_layer_weights(scope, &entries, use_legacy, depth)?;
        let (base, delta_base) = match default_pin {
            Some(pin) => {
                let r = self.emit(scope, pin, depth)?;
                (r, Some(r))
            }
            None => (self.push(0, [0.; 3])?, None),
        };
        let mut per_layer = Vec::new();
        for (entry, &w) in entries.iter().zip(&weights) {
            if w.is_none() {
                continue;
            }
            let val = if entry.layer_input.expression != 0 {
                self.emit(scope, entry.layer_input.clone(), depth)?
            } else {
                self.push(0, entry.const_layer)?
            };
            per_layer.push((entry.blend_type, w, val));
        }
        self.combine_landscape_terms(base, delta_base, &per_layer, inv_sum)
    }

    /// Blend MaterialAttributes additive Base + Layer * Weight in LandscapeLayerWeight.
    fn layer_weight_attributes(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        depth: usize,
    ) -> Result<FMaterialAttributes, String> {
        let p = scope.package;
        let preview = fields
            .iter()
            .find(|t| t.name == "PreviewWeight")
            .map(|t| Value::components::<1>(t.data))
            .transpose()
            .map_err(|e| format!("LayerWeight PreviewWeight: {e}"))?
            .map_or(0., |v| v[0]);
        let base_attrs = if fields.iter().any(|t| t.name == "Base") {
            let pin = Self::pin(p, fields, "Base")?;
            self.attributes(scope, pin, depth)?
        } else {
            FMaterialAttributes::default()
        };
        if preview <= 0. || !fields.iter().any(|t| t.name == "Layer") {
            return Ok(base_attrs);
        }
        let layer_pin = Self::pin(p, fields, "Layer")?;
        let layer_attrs = self.attributes(scope, layer_pin, depth)?;
        let w = self.push(0, [preview; 3])?;
        let mut out = FMaterialAttributes::default();
        for (name, _, _) in FIELDS {
            let (Some(b), Some(l)) = (
                base_attrs
                    .0
                    .get(name)
                    .copied()
                    .map(Some)
                    .unwrap_or_else(|| {
                        layer_attrs
                            .0
                            .contains_key(name)
                            .then(|| self.default_attribute(name).ok())
                            .flatten()
                    }),
                layer_attrs
                    .0
                    .get(name)
                    .copied()
                    .map(Some)
                    .unwrap_or_else(|| {
                        base_attrs
                            .0
                            .contains_key(name)
                            .then(|| self.default_attribute(name).ok())
                            .flatten()
                    }),
            ) else {
                continue;
            };
            let scaled = self.push(6, [l as f32, w as f32, 0.])?;
            let sum = self.push(4, [b as f32, scaled as f32, 0.])?;
            out.0.insert(name, sum);
        }
        Ok(out)
    }

    /// Evaluate scalar/vector LandscapeLayerWeight expression Base + Layer * Weight.
    pub(super) fn emit_landscape_layer_weight(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        depth: usize,
    ) -> Result<Register, String> {
        let p = scope.package;
        let base = if fields.iter().any(|t| t.name == "Base") {
            let pin = Self::pin(p, fields, "Base")?;
            if pin.expression != 0 {
                self.emit(scope, pin, depth)?
            } else {
                let c = fields
                    .iter()
                    .find(|t| t.name == "ConstBase")
                    .map(|t| read_vector3(t.data))
                    .transpose()?
                    .unwrap_or([0.; 3]);
                self.push(0, c)?
            }
        } else {
            let c = fields
                .iter()
                .find(|t| t.name == "ConstBase")
                .map(|t| read_vector3(t.data))
                .transpose()?
                .unwrap_or([0.; 3]);
            self.push(0, c)?
        };
        let preview = fields
            .iter()
            .find(|t| t.name == "PreviewWeight")
            .map(|t| Value::components::<1>(t.data))
            .transpose()
            .map_err(|e| format!("LayerWeight PreviewWeight: {e}"))?
            .map_or(0., |v| v[0]);
        if preview <= 0. || !fields.iter().any(|t| t.name == "Layer") {
            return Ok(base);
        }
        let layer_pin = Self::pin(p, fields, "Layer")?;
        if layer_pin.expression == 0 {
            return Ok(base);
        }
        let layer = self.emit(scope, layer_pin, depth)?;
        let w = self.push(0, [preview; 3])?;
        let term = self.push(6, [layer as f32, w as f32, 0.])?;
        self.push(4, [base as f32, term as f32, 0.])
    }
}
