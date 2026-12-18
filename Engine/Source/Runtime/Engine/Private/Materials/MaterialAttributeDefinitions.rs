use super::{FMaterialArgument, FMaterialCompiler, Guid, Pin, Register};
use super::{FPackage, Scope, Tag};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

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
                for name in names {
                    let input = Pin::package_header(p, &mut ar)
                        .map_err(|e| format!("Read layer {name}: {e}"))?;
                    if input.expression != 0 {
                        let reg = self
                            .emit(scope, input, depth)
                            .map_err(|e| format!("Set {name}: {e}"))?;
                        values.0.insert(name, reg);
                    }
                }
                Ok(values)
            }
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
}
