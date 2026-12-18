use crate::materials::{FMaterialParameterValue as Value, UMaterialInstance};
use core_uobject::{package::FPackage, property::FPropertyTag};
use std::{
    fs,
    path::{Path, PathBuf},
};
use ue_core::archive::FArchive;

#[derive(Clone, Debug, PartialEq)]
pub struct FExpressionInput {
    pub expression: i32,
    pub output: i32,
    pub mask: [i32; 5],
    pub constant: Option<Value>,
}

impl FExpressionInput {
    /// Read the native editor-only input header followed by its typed inline constant.
    pub fn read(data: &[u8], color: bool) -> Result<Self, String> {
        Self::read_versioned(data, color, Some(171))
            .map_err(|e| format!("Linear material input failed: {e}"))
    }

    /// Select the serialized FColor or FLinearColor representation by custom version.
    pub(crate) fn read_versioned(
        data: &[u8],
        color: bool,
        fortnite_main: Option<i32>,
    ) -> Result<Self, String> {
        let mut ar = FArchive::new(data);
        let input = Self::header(&mut ar).map_err(|e| format!("Input header failed: {e}"))?;
        input
            .typed(&mut ar, data, color, fortnite_main)
            .map_err(|e| format!("Typed input: {e}"))
    }

    /// Decode the constant payload at the end of a versioned pin header.
    fn typed(
        mut self,
        ar: &mut FArchive<'_>,
        data: &[u8],
        color: bool,
        fortnite_main: Option<i32>,
    ) -> Result<Self, String> {
        let use_constant = ar
            .boolean()
            .map_err(|e| format!("Constant flag failed: {e}"))?;
        let tail = &data[ar.position..];
        let value = if color && fortnite_main.is_none_or(|version| version < 171) {
            let &[blue, green, red, alpha] = tail else {
                return Err(format!("Expected BGRA color, got {} bytes", tail.len()));
            };
            Value::Vector([red, green, blue, alpha].map(|component| f32::from(component) / 255.))
        } else if color {
            Value::Vector(Value::components(tail).map_err(|e| format!("Color input failed: {e}"))?)
        } else {
            Value::Scalar(
                Value::components::<1>(tail).map_err(|e| format!("Scalar input failed: {e}"))?[0],
            )
        };
        self.constant = use_constant.then_some(value);
        Ok(self)
    }

    /// Select property-tag serialization from packages predating native expression inputs.
    pub(crate) fn tagged(package: &FPackage) -> bool {
        const CORE: [u32; 4] = [0x375ec13c, 0x06e448fb, 0xb50084f0, 0x262a717e];
        package.summary.ue5 == 0 && package.summary.custom_version(CORE).unwrap_or(0) < 1
    }

    /// Read either an untyped graph connection or a typed color or scalar material input.
    pub(crate) fn from_package(
        package: &FPackage,
        data: &[u8],
        color: Option<bool>,
    ) -> Result<Self, String> {
        if !Self::tagged(package) {
            let mut ar = FArchive::new(data);
            let pin =
                Self::package_header(package, &mut ar).map_err(|e| format!("Native pin: {e}"))?;
            return match color {
                Some(rgb) => pin.typed(&mut ar, data, rgb, package.summary.fortnite_main),
                None if ar.position == data.len() => Ok(pin),
                None => Err("Unexpected data after expression pin".into()),
            }
            .map_err(|e| format!("Native material link: {e}"));
        }
        Self::read_tagged(package, data, color).map_err(|e| format!("Read tagged pin: {e}"))
    }

    /// Decode property-backed inputs from assets predating the native serializer for this pin type.
    fn read_tagged(package: &FPackage, data: &[u8], color: Option<bool>) -> Result<Self, String> {
        let mut ar = FArchive::new(data);
        let fields =
            FPropertyTag::fields(&mut ar, &package.names, package.summary.property_version())
                .map_err(|e| format!("Tagged material link: {e}"))?;
        if ar.position != data.len() {
            return Err("Trailing expression properties".into());
        }
        let field = |name: &str| fields.iter().find(|tag| tag.name == name);
        let number = |key: &str| -> Result<i32, String> {
            let Some(tag) = field(key) else {
                return Ok(0);
            };
            let raw = tag
                .data
                .try_into()
                .map_err(|e| format!("Expression field {key}: {e}"))?;
            Ok(i32::from_le_bytes(raw))
        };
        let expression = number("Expression").map_err(|e| format!("Object reference: {e}"))?;
        let output = number("OutputIndex").map_err(|e| format!("Output pin: {e}"))?;
        let mut mask = [0; 5];
        for (component, key) in mask
            .iter_mut()
            .zip(["Mask", "MaskR", "MaskG", "MaskB", "MaskA"])
        {
            *component = number(key).map_err(|e| format!("Expression channel: {e}"))?;
        }
        let constant = if field("UseConstant").is_some_and(|f| f.flags & 16 != 0) {
            let raw = field("Constant").map(|tag| tag.data);
            let value = match (color, raw) {
                (Some(true), Some(&[b, g, r, a])) => {
                    Value::Vector([r, g, b, a].map(|n| f32::from(n) / 255.))
                }
                (Some(true), None) => Value::Vector([0.; 4]),
                (Some(false), Some(bytes)) => Value::Scalar(
                    Value::components::<1>(bytes).map_err(|e| format!("Scalar constant: {e}"))?[0],
                ),
                (Some(false), None) => Value::Scalar(0.),
                _ => return Err("Invalid tagged material constant".into()),
            };
            Some(value)
        } else {
            None
        };
        Ok(Self {
            expression,
            output,
            mask,
            constant,
        })
    }

    /// Read a material property with its package version and native constant representation.
    pub fn read_property(package: &FPackage, field: &FPropertyTag<'_>) -> Result<Self, String> {
        let kind = field
            .types
            .get(1)
            .map(String::as_str)
            .ok_or("Missing material input type")?;
        let color = match kind {
            "ColorMaterialInput" => Some(true),
            "ScalarMaterialInput" => Some(false),
            "ExpressionInput" => None,
            "SubstrateMaterialInput" if !Self::tagged(package) => {
                if field.data.len() != 44 {
                    return Self::read_tagged(package, field.data, None)
                        .map_err(|e| format!("Read tagged substrate input: {e}"));
                }
                let mut ar = FArchive::new(field.data);
                let pin = Self::package_header(package, &mut ar)
                    .map_err(|e| format!("Read substrate header: {e}"))?;
                let constant = ar
                    .boolean()
                    .map_err(|e| format!("Read substrate constant flag: {e}"))?;
                let value = ar
                    .i32("substrate value")
                    .map_err(|e| format!("Read substrate value: {e}"))?;
                if ar.position != field.data.len() || (constant && value != 0) {
                    return Err("Unexpected substrate constant payload".into());
                }
                return Ok(pin);
            }
            _ if !Self::tagged(package) => {
                return Self::package_header(package, &mut FArchive::new(field.data))
                    .map_err(|e| format!("Read {kind} expression header: {e}"));
            }
            _ => None,
        };
        Self::from_package(package, field.data, color)
            .map_err(|e| format!("Read {kind} property: {e}"))
    }

    /// Decode an expression pin without a typed material constant.
    pub fn link(data: &[u8]) -> Result<Self, String> {
        let mut ar = FArchive::new(data);
        let input = Self::header(&mut ar).map_err(|e| format!("Expression link failed: {e}"))?;
        if ar.position != data.len() {
            return Err("Unexpected data after expression pin".into());
        }
        Ok(input)
    }

    /// Decode the shared package reference, output selector and channel mask.
    pub(crate) fn header(ar: &mut FArchive<'_>) -> Result<Self, String> {
        Self::decode(ar, true).map_err(|e| format!("Expression header: {e}"))
    }

    /// Select the serialized pin name representation using the Dev-Framework custom version.
    pub(crate) fn package_header(
        package: &FPackage,
        ar: &mut FArchive<'_>,
    ) -> Result<Self, String> {
        const FRAMEWORK: [u32; 4] = [0xcffc743f, 0x43b04480, 0x939114df, 0x171d2073];
        let named =
            package.summary.ue5 > 0 || package.summary.custom_version(FRAMEWORK).unwrap_or(0) >= 31;
        Self::decode(ar, named).map_err(|e| format!("Versioned expression header: {e}"))
    }

    /// Consume the complete name before reading the five channel masks.
    fn decode(ar: &mut FArchive<'_>, named: bool) -> Result<Self, String> {
        let expression = ar
            .i32("expression")
            .map_err(|e| format!("Expression index failed: {e}"))?;
        let output = ar
            .i32("output")
            .map_err(|e| format!("Output index failed: {e}"))?;
        if named {
            ar.take(8).map_err(|e| format!("Input name failed: {e}"))?;
        } else {
            ar.string().map_err(|e| format!("Legacy input name: {e}"))?;
        }
        let mut mask = [0; 5];
        for item in &mut mask {
            *item = ar
                .i32("mask")
                .map_err(|e| format!("Input mask failed: {e}"))?;
        }
        Ok(Self {
            expression,
            output,
            mask,
            constant: None,
        })
    }

    /// Follow only the selected static branch and reject cycles in local graph wiring.
    pub(crate) fn routed(
        &self,
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
    ) -> Result<Self, String> {
        let mut pin = self.clone();
        let mut seen = std::collections::BTreeSet::new();
        while pin.constant.is_none() && pin.expression > 0 && pin.output == 0 {
            if !seen.insert(pin.expression) {
                return Err(format!("Expression cycle at {}", pin.expression));
            }
            let export = package
                .exports
                .get(pin.expression as usize - 1)
                .ok_or("Missing routed export")?;
            let class = package
                .object(export.class)
                .map_err(|e| format!("Route class failed: {e}"))?;
            if !matches!(
                class,
                "MaterialExpressionReroute"
                    | "MaterialExpressionNamedRerouteUsage"
                    | "MaterialExpressionNamedRerouteDeclaration"
                    | "MaterialExpressionStaticSwitchParameter"
            ) {
                break;
            }
            if pin.mask[0] != 0 && pin.mask[1..] != [1, 1, 1, 0] {
                return Err(format!("Unsupported route mask {:?}", pin.mask));
            }
            let fields = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Route {} failed: {e}", export.name))?;
            let get = |key: &str| {
                fields
                    .iter()
                    .find(|p| p.name == key)
                    .ok_or_else(|| format!("Missing {key} on {}", export.name))
            };
            if class == "MaterialExpressionNamedRerouteUsage" {
                let declaration =
                    get("Declaration").map_err(|e| format!("Route declaration failed: {e}"))?;
                pin.expression = declaration
                    .object_index()
                    .map_err(|e| format!("Declaration reference failed: {e}"))?;
                if pin.expression <= 0 {
                    return Err("Non-local reroute declaration".into());
                }
                continue;
            }
            let key = if class == "MaterialExpressionStaticSwitchParameter" {
                let prop = get("ParameterName").map_err(|e| format!("Switch name failed: {e}"))?;
                let name = package
                    .names
                    .resolve(&mut FArchive::new(prop.data))
                    .map_err(|e| format!("Switch key failed: {e}"))?;
                let default = fields
                    .iter()
                    .find(|p| p.name == "DefaultValue")
                    .is_some_and(|p| p.flags & 16 != 0);
                let enabled = Self::static_switch_override(instances, &name, default);
                if enabled { "A" } else { "B" }
            } else {
                "Input"
            };
            let target = get(key).map_err(|e| format!("Route input failed: {e}"))?;
            pin = Self::from_package(package, target.data, None)
                .map_err(|e| format!("Invalid {}.{key}: {e}", export.name))?;
            if pin.expression == 0 {
                return Err(format!("Disconnected {}.{key}", export.name));
            }
        }
        Ok(pin)
    }

    /// Resolve a static boolean or switch parameter against child-first instance overrides.
    pub(crate) fn static_switch_override(
        instances: &[UMaterialInstance],
        name: &str,
        default: bool,
    ) -> bool {
        instances
            .iter()
            .flat_map(|i| &i.parameters)
            .find_map(|p| {
                if p.info.name.eq_ignore_ascii_case(name)
                    && p.info.association == "GlobalParameter"
                    && p.info.index == -1
                    && let Value::StaticSwitch(v) = p.value
                {
                    Some(v)
                } else {
                    None
                }
            })
            .unwrap_or(default)
    }

    /// Resolve the selected parameter link against child-first material instances.
    pub(crate) fn evaluate(
        &self,
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
    ) -> Result<Option<Value>, String> {
        if let Some(value) = &self.constant {
            return Ok(Some(value.clone()));
        }
        if self.expression == 0 {
            return Ok(None);
        }
        if !(0..=4).contains(&self.output) || self.expression < 0 {
            return Err(format!(
                "Unsupported expression {} output {}",
                self.expression, self.output
            ));
        }
        let export = package
            .exports
            .get(self.expression as usize - 1)
            .ok_or("Missing expression export")?;
        let class = package
            .object(export.class)
            .map_err(|e| format!("Expression class failed: {e}"))?;
        if matches!(
            class,
            "MaterialExpressionConstant"
                | "MaterialExpressionConstant2Vector"
                | "MaterialExpressionConstant3Vector"
                | "MaterialExpressionConstant4Vector"
        ) {
            let fields = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("Constant node failed: {e}"))?;
            return self.evaluate_constant(&fields, class);
        }
        let vector = match class {
            "MaterialExpressionScalarParameter" => false,
            "MaterialExpressionVectorParameter" => true,
            _ => return Err(format!("Unsupported material node {class}")),
        };
        let channel = match (vector, self.output) {
            (true, 1..=4) => Some(self.output as usize - 1),
            (false, 1..) => return Err("Invalid scalar parameter output".into()),
            _ => None,
        };
        let select = |value: Value| match (value, channel) {
            (Value::Vector(rgba), Some(index)) => Value::Scalar(rgba[index]),
            (value, _) => value,
        };
        if channel.is_none() && self.mask[0] != 0 && !(vector && self.mask[1..] == [1, 1, 1, 0]) {
            return Err(format!("Unsupported material swizzle {:?}", self.mask));
        }
        let fields = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("Parameter node failed: {e}"))?;
        let name = fields
            .iter()
            .find(|f| f.name == "ParameterName")
            .map(|prop| package.names.resolve(&mut FArchive::new(prop.data)))
            .transpose()
            .map_err(|e| format!("Parameter lookup failed: {e}"))?;
        if let Some(value) = name
            .as_deref()
            .and_then(|key| UMaterialInstance::resolve(instances, key, vector))
        {
            return Ok(Some(select(value.clone())));
        }
        let name = name.as_deref().unwrap_or("None");
        let default = fields.iter().find(|f| f.name == "DefaultValue");
        let value = match (vector, default) {
            (true, Some(v)) => Value::Vector(
                Value::components(v.data).map_err(|e| format!("Default {name} failed: {e}"))?,
            ),
            (false, Some(v)) => Value::Scalar(
                Value::components::<1>(v.data)
                    .map_err(|e| format!("Default {name} failed: {e}"))?[0],
            ),
            (true, None) => Value::Vector([0.; 4]),
            (false, None) => Value::Scalar(0.),
        };
        Ok(Some(select(value)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMaterialInputs {
    pub base_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub specular: f32,
}

impl FExpressionInput {
    /// Evaluate constant literal nodes and their channel masks without dynamic parameter lookups.
    fn evaluate_constant(
        &self,
        fields: &[FPropertyTag<'_>],
        class: &str,
    ) -> Result<Option<Value>, String> {
        let scalar = |key: &str| -> Result<f32, String> {
            match fields.iter().find(|f| f.name == key) {
                Some(prop) => Value::components::<1>(prop.data)
                    .map(|[v]| v)
                    .map_err(|e| format!("Constant {key} failed: {e}")),
                None => Ok(0.),
            }
        };
        let alpha = class == "MaterialExpressionConstant4Vector" && self.mask == [1, 0, 0, 0, 1];
        if !alpha && self.mask[0] != 0 && self.mask[1..] != [1, 1, 1, 0] {
            return Err(format!("Unsupported material swizzle {:?}", self.mask));
        }
        let value = match class {
            "MaterialExpressionConstant" if self.output == 0 => Value::Scalar(scalar("R")?),
            "MaterialExpressionConstant" => return Err("Invalid constant scalar output".into()),
            "MaterialExpressionConstant2Vector" => {
                let rgba = [scalar("R")?, scalar("G")?, 0., 0.];
                if (1..=4).contains(&self.output) {
                    Value::Scalar(rgba[self.output as usize - 1])
                } else {
                    Value::Vector(rgba)
                }
            }
            _ => {
                let rgba = match fields.iter().find(|f| f.name == "Constant") {
                    Some(prop) => Value::components(prop.data)
                        .map_err(|e| format!("Constant color failed: {e}"))?,
                    None => [0.; 4],
                };
                if alpha {
                    Value::Scalar(rgba[3])
                } else if (1..=4).contains(&self.output) {
                    Value::Scalar(rgba[self.output as usize - 1])
                } else {
                    Value::Vector(rgba)
                }
            }
        };
        Ok(Some(value))
    }
}

impl FMaterialInputs {
    /// Evaluate a directly connected opaque color, metallic, specular and roughness source graph.
    pub fn evaluate(
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
    ) -> Result<Self, String> {
        let mut output = Self {
            base_color: [0.; 3],
            roughness: 0.5,
            metallic: 0.,
            specular: 0.5,
        };
        let fields = Self::fields(bytes, package).map_err(|e| format!("Graph data failed: {e}"))?;
        Self::evaluate_fields(bytes, package, instances, fields, &mut output)
    }

    /// Load the editor-only input tags shared by uniform and varying graph evaluation.
    pub(crate) fn fields<'a>(
        bytes: &'a [u8],
        package: &FPackage,
    ) -> Result<Vec<FPropertyTag<'a>>, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material asset")?;
        let props = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Material properties failed: {e}"))?;
        if package.summary.ue5 < 1010
            && !props.iter().any(|f| f.name == "EditorOnlyData")
            && props.iter().any(|f| {
                f.types.get(1).is_some_and(|t| t.ends_with("MaterialInput"))
                    || f.name == "MaterialAttributes"
            })
        {
            return Ok(props);
        }
        let editor = props
            .iter()
            .find(|f| f.name == "EditorOnlyData")
            .ok_or("Missing graph data")?
            .object_index()
            .map_err(|e| format!("Graph reference failed: {e}"))?;
        if editor <= 0 {
            return Err("Material graph must be local".into());
        }
        let export = package
            .exports
            .get(editor as usize - 1)
            .ok_or("Invalid material graph export")?;
        let fields = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("Material input tags failed: {e}"))?;
        Ok(fields)
    }

    /// Apply supported constant and parameter links to an opaque surface.
    fn evaluate_fields(
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
        fields: Vec<FPropertyTag<'_>>,
        output: &mut Self,
    ) -> Result<Self, String> {
        let mut connected = false;
        for f in fields {
            let kind = f.name.as_str();
            if !matches!(
                kind,
                "BaseColor" | "EmissiveColor" | "Roughness" | "Metallic" | "Specular"
            ) {
                if f.types.get(1).is_some_and(|s| s.ends_with("MaterialInput")) {
                    return Err(format!("Unsupported graph input {kind}"));
                }
                continue;
            }
            let color = matches!(kind, "BaseColor" | "EmissiveColor");
            let input = FExpressionInput::from_package(package, f.data, Some(color))
                .map_err(|e| format!("{kind} input failed: {e}"))?;
            let Some(value) = input
                .routed(bytes, package, instances)
                .map_err(|e| format!("{kind} routing failed: {e}"))?
                .evaluate(bytes, package, instances)
                .map_err(|e| format!("{kind} link failed: {e}"))?
            else {
                continue;
            };
            match (kind, value) {
                ("BaseColor" | "EmissiveColor", Value::Vector([r, g, b, _])) => {
                    output.base_color = [r, g, b];
                    connected = true;
                }
                ("Roughness", Value::Scalar(n)) => output.roughness = n,
                ("Metallic", Value::Scalar(n)) => output.metallic = n,
                ("Specular", Value::Scalar(n)) => output.specular = n,
                _ => return Err(format!("Incompatible value at {kind}")),
            }
        }
        if !connected {
            return Err("No supported base color connection".into());
        }
        Ok(*output)
    }
}

#[derive(Clone)]
pub struct FMaterialResource {
    pub two_sided: bool,
    pub cast_ray_traced_shadows: bool,
    pub sky_terms: u8,
    pub inputs: FMaterialInputs,
    pub program: Option<std::sync::Arc<crate::material_compiler::FMaterialProgram>>,
}

impl FMaterialResource {
    /// Recognize unmasked sky luminance pins in the native emissive graph.
    fn sky_terms(
        bytes: &[u8],
        package: &FPackage,
        input: FExpressionInput,
        allow_add: bool,
    ) -> Result<u8, String> {
        if input.constant.is_some()
            || input.expression <= 0
            || input.output != 0
            || input.mask[0] != 0
        {
            return Err("Expected a local RGB sky link".into());
        }
        let node = package
            .exports
            .get(input.expression as usize - 1)
            .ok_or("Missing sky expression")?;
        let class = package
            .object(node.class)
            .map_err(|e| format!("Sky expression class failed: {e}"))?;
        let fields = FPropertyTag::read(bytes, package, node)
            .map_err(|e| format!("Sky node failed: {e}"))?;
        match class {
            "MaterialExpressionSkyAtmosphereViewLuminance"
                if !fields.iter().any(|f| f.name == "ViewDirection") =>
            {
                Ok(1)
            }
            "MaterialExpressionSkyAtmosphereLightDiskLuminance"
                if !fields
                    .iter()
                    .any(|f| f.name == "LightIndex" || f.name == "DiskAngularDiameterOverride") =>
            {
                Ok(2)
            }
            "MaterialExpressionAdd" if allow_add => {
                let mut terms = 0;
                for pin in ["A", "B"] {
                    let field = fields
                        .iter()
                        .find(|f| f.name == pin)
                        .ok_or_else(|| format!("Missing sky addition pin {pin}"))?;
                    let link = FExpressionInput::from_package(package, field.data, None)
                        .map_err(|e| format!("Invalid sky pin {pin}: {e}"))?;
                    let term = Self::sky_terms(bytes, package, link, false)
                        .map_err(|e| format!("Sky addition {pin} failed: {e}"))?;
                    if terms & term != 0 {
                        return Err("Repeated sky luminance term".into());
                    }
                    terms |= term;
                }
                Ok(terms)
            }
            _ => Err(format!("Unsupported sky expression {class}")),
        }
    }

    /// Compile a sky surface with independent atmosphere and solar disk contributions.
    fn sky(
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
        cast_ray_traced_shadows: bool,
    ) -> Result<Self, String> {
        let mut fields = FMaterialInputs::fields(bytes, package)
            .map_err(|e| format!("Missing sky inputs: {e}"))?;
        let emissive = fields
            .iter()
            .find(|f| f.name == "EmissiveColor")
            .ok_or("Missing sky emissive input")?;
        let link = FExpressionInput::from_package(package, emissive.data, Some(true))
            .map_err(|e| format!("Invalid sky emissive input: {e}"))?;
        let sky_terms = Self::sky_terms(bytes, package, link, true)
            .map_err(|e| format!("Invalid sky graph: {e}"))?;
        fields.retain(|f| {
            matches!(
                f.name.as_str(),
                "BaseColor" | "Roughness" | "Metallic" | "Specular"
            )
        });
        let mut inputs = FMaterialInputs {
            base_color: [0.; 3],
            roughness: 0.5,
            metallic: 0.,
            specular: 0.5,
        };
        FMaterialInputs::evaluate_fields(bytes, package, instances, fields, &mut inputs)
            .map_err(|e| format!("Sky surface failed: {e}"))?;
        Ok(Self {
            inputs,
            two_sided: false,
            sky_terms,
            cast_ray_traced_shadows,
            program: None,
        })
    }

    /// Resolve a uniform surface or compile its position-dependent color expression.
    pub fn build(
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
        resolve: &dyn Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        Self::build_instance(bytes, package, instances, resolve, &[])
            .map_err(|e| format!("Build surface: {e}"))
    }

    /// Resolve the base material's ray shadow flag inherited by all material instances.
    pub(crate) fn casts_ray_traced_shadows(props: &[FPropertyTag<'_>]) -> bool {
        props
            .iter()
            .find(|tag| tag.name == "bCastRayTracedShadows")
            .is_none_or(|tag| tag.flags & 16 != 0)
    }

    /// Apply constant instance overrides before constructing render and tracing resources.
    pub(crate) fn is_two_sided(
        props: &[FPropertyTag<'_>],
        instances: &[UMaterialInstance],
    ) -> bool {
        let parent = props
            .iter()
            .any(|tag| tag.name == "TwoSided" && tag.flags & 16 != 0);
        UMaterialInstance::is_two_sided(instances, parent)
    }

    /// Select uniform or programmable evaluation with a section's instance constants.
    fn build_instance(
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
        resolve: &dyn Fn(&str) -> Result<Option<PathBuf>, String>,
        custom: &[f32],
    ) -> Result<Self, String> {
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material export")?;
        let props = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Material flags failed: {e}"))?;
        let cast_ray_traced_shadows = Self::casts_ray_traced_shadows(&props);
        if props
            .iter()
            .any(|p| p.name == "bIsSky" && p.flags & 16 != 0)
        {
            return Self::sky(bytes, package, instances, cast_ray_traced_shadows)
                .map_err(|e| format!("Sky material failed: {e}"));
        }
        let two_sided = Self::is_two_sided(&props, instances);
        let uniform = if props.iter().any(|tag| tag.name == "BlendMode") {
            Err("Material needs a blend policy".to_owned())
        } else {
            FMaterialInputs::evaluate(bytes, package, instances)
        };
        match uniform {
            Ok(inputs) => Ok(Self {
                inputs,
                two_sided,
                cast_ray_traced_shadows,
                sky_terms: 0,
                program: None,
            }),
            Err(uniform_error) => {
                let mut program = crate::material_compiler::FMaterialCompiler::compile_instance(
                    bytes, package, instances, resolve, custom,
                )
                .map_err(|e| format!("{uniform_error}. Pixel evaluation failed: {e}"))?;
                let compatible = props.iter().any(|tag| {
                    tag.name == "bCompatibleWithLumenCardSharing" && tag.flags & 16 != 0
                });
                program.compatible_with_lumen_card_sharing =
                    UMaterialInstance::is_compatible_with_lumen_card_sharing(instances, compatible);
                let inputs = FMaterialInputs {
                    base_color: [0.; 3],
                    roughness: program.roughness,
                    metallic: program.metallic,
                    specular: program.specular,
                };
                Ok(Self {
                    inputs,
                    two_sided,
                    cast_ray_traced_shadows,
                    sky_terms: 0,
                    program: Some(std::sync::Arc::new(program)),
                })
            }
        }
    }
}

pub struct FMaterialGraph {
    pub layers: Vec<String>,
    pub instances: Vec<UMaterialInstance>,
    pub surface: Result<FMaterialResource, String>,
}

type FMaterialChain<T> = (Vec<String>, Vec<UMaterialInstance>, Result<T, String>);

impl FMaterialGraph {
    /// Follow local material parents with cycle checks while retaining overrides for unsupported graphs.
    pub fn load(
        file: &Path,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        Self::load_mounted(file, None, resolve).map_err(|e| format!("Material chain: {e}"))
    }

    /// Keep explicit mount identities for external packs and verify each imported parent.
    pub fn load_mounted(
        file: &Path,
        root: Option<&str>,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        Self::load_instance(file, &[], root, resolve)
            .map_err(|e| format!("Load mounted surface: {e}"))
    }

    /// Compile a material or instance chain directly into an executable shader program.
    pub fn load_program(
        file: &Path,
        root: Option<&str>,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<crate::material_compiler::FMaterialProgram, String> {
        let (_, _, compiled) = Self::load_chain(file, root, resolve, |bytes, pkg, instances, r| {
            crate::material_compiler::FMaterialCompiler::compile_instance(
                bytes,
                pkg,
                instances,
                r,
                &[],
            )
        })
        .map_err(|e| format!("Load material program: {e}"))?;
        compiled.map_err(|e| format!("Compile material program: {e}"))
    }

    /// Resolve distance field participation independently of card capture sidedness.
    pub(crate) fn mesh_card_material_flags(
        file: &Path,
        root: &str,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<(bool, bool), String> {
        let (_, _, sidedness) =
            Self::load_chain(file, Some(root), resolve, |bytes, package, instances, _| {
                let asset = package
                    .exports
                    .iter()
                    .find(|e| e.asset)
                    .ok_or("Missing mesh card material export")?;
                let props = FPropertyTag::read(bytes, package, asset)
                    .map_err(|e| format!("Read source material flags: {e}"))?;
                let opaque = match props.iter().find(|tag| tag.name == "BlendMode") {
                    None => true,
                    Some(tag) => {
                        let mode = package
                            .names
                            .resolve(&mut FArchive::new(tag.data))
                            .map_err(|e| format!("Read distance field blend: {e}"))?;
                        matches!(mode.as_str(), "BLEND_Opaque" | "BLEND_Masked")
                    }
                };
                Ok((FMaterialResource::is_two_sided(&props, instances), opaque))
            })
            .map_err(|e| format!("Load source material {root}: {e}"))?;
        sidedness.map_err(|e| format!("Resolve source sidedness for {root}: {e}"))
    }

    /// Resolve parent parameters before binding per-instance scalar and color channels.
    pub(crate) fn load_instance(
        file: &Path,
        custom: &[f32],
        root: Option<&str>,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        Self::load_chain(file, root, resolve, |bytes, package, instances, resolve| {
            FMaterialResource::build_instance(bytes, package, instances, resolve, custom)
        })
        .map(|(layers, instances, surface)| Self {
            layers,
            instances,
            surface,
        })
        .map_err(|e| format!("Load surface: {e}"))
    }

    /// Compile uniform and spatial MID parents through the same parameter-preserving path.
    pub(crate) fn dynamic_surface(
        file: &Path,
        custom: &[f32],
        root: &str,
        local: &UMaterialInstance,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<FMaterialResource, String> {
        let (_, _, program) = Self::load_chain(
            file,
            Some(root),
            resolve,
            |bytes, package, instances, resolve| {
                let chain: Vec<_> = std::iter::once(local).chain(instances).cloned().collect();
                let asset = package
                    .exports
                    .iter()
                    .find(|e| e.asset)
                    .ok_or("Missing MID base material")?;
                let flags = FPropertyTag::read(bytes, package, asset)
                    .map_err(|e| format!("Read MID base flags: {e}"))?;
                let two_sided = FMaterialResource::is_two_sided(&flags, &chain);
                let cast_ray_traced_shadows = FMaterialResource::casts_ray_traced_shadows(&flags);
                crate::material_compiler::FMaterialCompiler::compile_dynamic(
                    bytes, package, &chain, resolve, custom,
                )
                .map(|program| (program, two_sided, cast_ray_traced_shadows))
            },
        )
        .map_err(|e| format!("MID parent {root}: {e}"))?;
        let (program, two_sided, cast_ray_traced_shadows) =
            program.map_err(|e| format!("MID program {root}: {e}"))?;
        let inputs = FMaterialInputs {
            base_color: [0.; 3],
            roughness: program.roughness,
            metallic: program.metallic,
            specular: program.specular,
        };
        Ok(FMaterialResource {
            two_sided,
            cast_ray_traced_shadows,
            sky_terms: 0,
            inputs,
            program: Some(std::sync::Arc::new(program)),
        })
    }

    /// Follow the same parent chain while compiling only UV-dependent base color.
    pub fn vertex_colors(
        file: &Path,
        root: &str,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<crate::material_compiler::FMaterialVertexColors, String> {
        let (_, _, result) = Self::load_chain(
            file,
            Some(root),
            resolve,
            |bytes, pkg, instances, resolve| {
                crate::material_compiler::FMaterialCompiler::vertex_colors(
                    bytes, pkg, instances, resolve,
                )
            },
        )
        .map_err(|e| format!("Vertex material {root}: {e}"))?;
        result.map_err(|e| format!("Vertex color {root}: {e}"))
    }

    /// Resolve material instance overrides before baking a view-independent Slate brush.
    pub fn ui_brush(
        file: &Path,
        root: &str,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<ue_core::thumbnail::FObjectThumbnail, String> {
        let (_, _, brush) = Self::load_chain(
            file,
            Some(root),
            resolve,
            |bytes, package, instances, resolve| {
                crate::material_compiler::FMaterialCompiler::ui_brush(
                    bytes, package, instances, resolve,
                )
            },
        )
        .map_err(|e| format!("Brush parent {root}: {e}"))?;
        brush.map_err(|e| format!("Brush graph {root}: {e}"))
    }

    /// Keep color parameters live while compiling a mounted editor primitive.
    pub fn editor_program(
        file: &Path,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<crate::material_compiler::FMaterialProgram, String> {
        let (_, _, program) =
            Self::load_chain(file, None, resolve, |bytes, package, instances, lookup| {
                crate::material_compiler::FMaterialCompiler::compile_dynamic(
                    bytes,
                    package,
                    instances,
                    lookup,
                    &[],
                )
            })
            .map_err(|e| format!("Read editor material chain: {e}"))?;
        program.map_err(|e| format!("Compile editor surface: {e}"))
    }

    /// Traverse instance parents and compile the resolved root shader.
    fn load_chain<T, R: Fn(&str) -> Result<Option<PathBuf>, String>>(
        file: &Path,
        root: Option<&str>,
        resolve: R,
        compile: impl FnOnce(&[u8], &FPackage, &[UMaterialInstance], &R) -> Result<T, String>,
    ) -> Result<FMaterialChain<T>, String> {
        let mut path = file.to_owned();
        let mut layers = Vec::new();
        let mut instances = Vec::new();
        let mut expected = root.map(str::to_owned);
        loop {
            let bytes = fs::read(&path)
                .map_err(|e| format!("Material {} read failed: {e}", path.display()))?;
            let package = FPackage::read(&bytes)
                .map_err(|e| format!("Material {} header failed: {e}", path.display()))?;
            let asset = package
                .exports
                .iter()
                .find(|e| e.asset)
                .ok_or_else(|| format!("No asset in {}", path.display()))?;
            let name = if package.summary.name.is_empty() || package.summary.name == "None" {
                core_uobject::package_name::FPackageName::legacy_asset(
                    &path,
                    &asset.name,
                    expected.as_deref(),
                )
                .map_err(|e| format!("Recover material identity: {e}"))?
            } else {
                package.summary.name.clone()
            };
            if expected
                .as_ref()
                .is_some_and(|n| !n.eq_ignore_ascii_case(&name))
            {
                return Err(format!("Unexpected material package {name}"));
            }
            if layers
                .iter()
                .any(|layer: &String| layer.eq_ignore_ascii_case(&name))
                || layers.len() >= 64
            {
                return Err(format!("Invalid material chain at {name}"));
            }
            layers.push(name.clone());
            let class = package
                .object(asset.class)
                .map_err(|e| format!("Asset class failed: {e}"))?;
            if class == "Material" {
                let surface = compile(&bytes, &package, &instances, &resolve)
                    .map_err(|e| format!("Graph {name} failed: {e}"));
                return Ok((layers, instances, surface));
            }
            let instance = UMaterialInstance::read(&bytes, &package)
                .map_err(|e| format!("Instance {name} failed: {e}"))?;
            let parent = instance
                .parent
                .clone()
                .ok_or_else(|| format!("No parent in {name}"))?;
            instances.push(instance);
            let Some(next) = resolve(&parent).map_err(|e| format!("Material mount failed: {e}"))?
            else {
                return Ok((
                    layers,
                    instances,
                    Err(format!("Parent package unavailable: {parent}")),
                ));
            };
            path = next;
            expected = Some(parent);
        }
    }
}
