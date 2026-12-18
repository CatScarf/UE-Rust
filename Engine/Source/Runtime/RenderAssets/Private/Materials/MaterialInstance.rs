#[path = "MaterialDefaultPaths.rs"]
mod defaults;
#[path = "../../Public/DistanceFieldVolumeData.rs"]
pub mod distance_field_volume_data;
#[path = "MaterialParameterCollection.rs"]
pub mod material_parameter_collection;
#[path = "../../Public/MeshCardRepresentation.rs"]
pub mod mesh_card_representation;
#[path = "../../Public/Materials/MaterialParameters.rs"]
mod parameters;
pub use defaults::FMaterialDefaultPaths;
#[path = "../Texture2D.rs"]
pub mod texture;
use core_uobject::{package::FPackage, property::FPropertyTag};
pub use parameters::{FMaterialParameterInfo, FMaterialParameterValue};

#[derive(Debug, Clone, PartialEq)]
pub struct FMaterialOverride {
    pub info: FMaterialParameterInfo,
    pub value: FMaterialParameterValue,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct UMaterialInstance {
    pub two_sided: Option<bool>,
    pub compatible_with_lumen_card_sharing: Option<bool>,
    pub parent: Option<String>,
    pub parameters: Vec<FMaterialOverride>,
}

impl UMaterialInstance {
    /// Resolve the nearest authored override, including an explicit false on a child.
    pub fn is_compatible_with_lumen_card_sharing(instances: &[Self], parent: bool) -> bool {
        instances
            .iter()
            .find_map(|instance| instance.compatible_with_lumen_card_sharing)
            .unwrap_or(parent)
    }

    /// Resolve sidedness from the nearest enabled override in child-to-parent order.
    pub fn is_two_sided(instances: &[Self], parent: bool) -> bool {
        instances
            .iter()
            .find_map(|instance| instance.two_sided)
            .unwrap_or(parent)
    }

    /// Decode enabled base properties without conflating an absent override with a false value.
    fn read_base_overrides(
        &mut self,
        field: &FPropertyTag<'_>,
        package: &FPackage,
    ) -> Result<(), String> {
        let mut data = ue_core::archive::FArchive::new(field.data);
        let fields = FPropertyTag::fields(
            &mut data,
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Read material property overrides: {e}"))?;
        if data.position != field.data.len() {
            return Err("Trailing material property override data".into());
        }
        let flag = |name: &str| -> Result<bool, String> {
            let Some(property) = fields.iter().find(|p| p.name == name) else {
                return Ok(false);
            };
            if property.types.first().map(String::as_str) != Some("BoolProperty")
                || !property.data.is_empty()
            {
                return Err(format!("Expected a tagged boolean for {name}"));
            }
            Ok(property.flags & 16 != 0)
        };
        let enabled = |name: &str, value: &str| -> Result<Option<bool>, String> {
            if !flag(name).map_err(|e| format!("Read enable flag {name}: {e}"))? {
                return Ok(None);
            }
            flag(value)
                .map(Some)
                .map_err(|e| format!("Read override {value}: {e}"))
        };
        self.two_sided = enabled("bOverride_TwoSided", "TwoSided")
            .map_err(|e| format!("Read instance sidedness: {e}"))?;
        self.compatible_with_lumen_card_sharing = enabled(
            "bOverride_CompatibleWithLumenCardSharing",
            "bCompatibleWithLumenCardSharing",
        )
        .map_err(|e| format!("Read instance card sharing: {e}"))?;
        Ok(())
    }

    /// Match a typed global parameter starting at the most derived instance.
    pub fn resolve<'a>(
        instances: &'a [Self],
        name: &str,
        vector: bool,
    ) -> Option<&'a FMaterialParameterValue> {
        instances
            .iter()
            .flat_map(|i| &i.parameters)
            .find(|p| {
                p.info.name.eq_ignore_ascii_case(name)
                    && p.info.association == "GlobalParameter"
                    && p.info.index == -1
                    && matches!(
                        (&p.value, vector),
                        (FMaterialParameterValue::Scalar(_), false)
                            | (FMaterialParameterValue::Vector(_), true)
                    )
            })
            .map(|p| &p.value)
    }

    /// Select a static component mask using the nearest instance's global override.
    pub fn component_mask(instances: &[Self], name: &str) -> Option<[bool; 4]> {
        instances
            .iter()
            .flat_map(|i| &i.parameters)
            .find_map(|parameter| {
                if parameter.info.index == -1
                    && parameter.info.association == "GlobalParameter"
                    && parameter.info.name.eq_ignore_ascii_case(name)
                    && let FMaterialParameterValue::StaticComponentMask(channels) = parameter.value
                {
                    return Some(channels);
                }
                None
            })
    }

    /// Keep map-local render targets distinct from imported texture packages.
    pub fn texture_override<'a>(
        instances: &'a [Self],
        name: &str,
    ) -> Option<&'a FMaterialParameterValue> {
        instances.iter().flat_map(|i| &i.parameters).find_map(|p| {
            let info = &p.info;
            (info.association == "GlobalParameter"
                && info.index == -1
                && info.name.eq_ignore_ascii_case(name)
                && matches!(
                    p.value,
                    FMaterialParameterValue::Texture(Some(_))
                        | FMaterialParameterValue::TextureExport { .. }
                ))
            .then_some(&p.value)
        })
    }

    /// Resolve imported packages without falling through a local render target override.
    pub fn texture_parameter<'a>(instances: &'a [Self], name: &str) -> Option<&'a str> {
        match Self::texture_override(instances, name)? {
            FMaterialParameterValue::Texture(path) => path.as_deref(),
            _ => None,
        }
    }

    /// Decode the exposed parameter overrides of an editor material instance.
    pub fn read(bytes: &[u8], package: &FPackage) -> Result<Self, String> {
        for export in &package.exports {
            let class = package
                .object(export.class)
                .map_err(|e| format!("Material export class failed: {e}"))?;
            if class != "MaterialInstanceConstant" || !export.asset {
                continue;
            }
            let fields = FPropertyTag::read(bytes, package, export)
                .map_err(|e| format!("{} tags failed: {e}", export.name))?;
            return Self::decode(&fields, package)
                .map_err(|e| format!("{} values failed: {e}", export.name));
        }
        Err("No MaterialInstanceConstant asset".into())
    }

    /// Read a map-local instance without requiring a top-level material asset.
    pub fn read_dynamic(
        bytes: &[u8],
        package: &FPackage,
        export: &core_uobject::resource::FObjectExport,
    ) -> Result<Self, String> {
        if package.object(export.class) != Ok("MaterialInstanceDynamic") {
            return Err(format!("{} is not a dynamic material", export.name));
        }
        let fields = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("MID {} tags: {e}", export.name))?;
        Self::decode(&fields, package).map_err(|e| format!("MID {} parameters: {e}", export.name))
    }

    /// Extract the parent and ordered native arrays without matching parameter names heuristically.
    fn decode(fields: &[FPropertyTag<'_>], package: &FPackage) -> Result<Self, String> {
        let mut instance = Self::default();
        for field in fields {
            let kind = match field.name.as_str() {
                "Parent" => {
                    let index = field
                        .object_index()
                        .map_err(|e| format!("Material parent failed: {e}"))?;
                    instance.parent = package
                        .imported_package(index)
                        .map_err(|e| format!("Parent package failed: {e}"))?
                        .map(str::to_owned);
                    continue;
                }
                "BasePropertyOverrides" => {
                    instance
                        .read_base_overrides(field, package)
                        .map_err(|e| format!("Decode instance base properties: {e}"))?;
                    continue;
                }
                "StaticParametersRuntime" | "StaticParameters" => {
                    instance
                        .read_switches(field, package)
                        .map_err(|e| format!("Static parameters failed: {e}"))?;
                    continue;
                }
                "ScalarParameterValues" => "ScalarParameterValue",
                "VectorParameterValues" => "VectorParameterValue",
                "TextureParameterValues" => "TextureParameterValue",
                _ => continue,
            };
            let elements = field
                .structures(&package.names, package.summary.property_version(), kind)
                .map_err(|e| format!("{kind} array failed: {e}"))?;
            for (i, props) in elements.iter().enumerate() {
                let parameter = Self::parameter(package, props, kind)
                    .map_err(|e| format!("{kind} {i} failed: {e}"))?;
                instance.parameters.push(parameter);
            }
        }
        Ok(instance)
    }

    /// Read active static overrides from the tagged runtime parameter set.
    fn read_switches(
        &mut self,
        field: &FPropertyTag<'_>,
        package: &FPackage,
    ) -> Result<(), String> {
        let mut ar = ue_core::archive::FArchive::new(field.data);
        let version = package.summary.property_version();
        let fields = FPropertyTag::fields(&mut ar, &package.names, version)
            .map_err(|e| format!("Runtime set failed: {e}"))?;
        if ar.position != field.data.len() {
            return Err("Trailing runtime parameter bytes".into());
        }
        for switches in &fields {
            let kind = match switches.name.as_str() {
                "StaticSwitchParameters" => "StaticSwitchParameter",
                "StaticComponentMaskParameters" => "StaticComponentMaskParameter",
                _ => continue,
            };
            let rows = switches
                .structures(&package.names, version, kind)
                .map_err(|e| format!("{kind} array failed: {e}"))?;
            for (i, row) in rows.iter().enumerate() {
                let flag = |key: &str| -> Result<bool, String> {
                    let Some(p) = row.iter().find(|p| p.name == key) else {
                        return Ok(false);
                    };
                    if p.types.first().map(String::as_str) != Some("BoolProperty")
                        || !p.data.is_empty()
                    {
                        return Err(format!("Invalid {key} on switch {i}"));
                    }
                    Ok(p.flags & 16 != 0)
                };
                if !flag("bOverride").map_err(|e| format!("Override flag failed: {e}"))? {
                    continue;
                }
                let info = FMaterialParameterInfo::from_fields(row, &package.names, version)
                    .map_err(|e| format!("Switch {i} identity: {e}"))?;
                let value = if kind == "StaticComponentMaskParameter" {
                    let mut mask = [false; 4];
                    for (component, key) in mask.iter_mut().zip(["R", "G", "B", "A"]) {
                        *component =
                            flag(key).map_err(|e| format!("Component mask {i} {key}: {e}"))?;
                    }
                    FMaterialParameterValue::StaticComponentMask(mask)
                } else {
                    FMaterialParameterValue::StaticSwitch(
                        flag("Value").map_err(|e| format!("Switch {i} value failed: {e}"))?,
                    )
                };
                self.parameters.push(FMaterialOverride { info, value });
            }
        }
        Ok(())
    }

    /// Decode the typed value and apply native defaults for properties omitted by delta serialization.
    fn parameter(
        package: &FPackage,
        fields: &[FPropertyTag<'_>],
        kind: &str,
    ) -> Result<FMaterialOverride, String> {
        use FMaterialParameterValue as Value;
        let info = FMaterialParameterInfo::from_fields(
            fields,
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("ParameterInfo failed: {e}"))?;
        let entry = fields.iter().find(|f| f.name == "ParameterValue");
        let value = match (kind, entry) {
            ("ScalarParameterValue", None) => Value::Scalar(0.),
            ("VectorParameterValue", None) => Value::Vector([0.; 4]),
            ("TextureParameterValue", None) => Value::Texture(None),
            ("ScalarParameterValue", Some(v)) if v.types[0] == "FloatProperty" => Value::Scalar(
                Value::components::<1>(v.data)
                    .map_err(|e| format!("Scalar {} failed: {e}", info.name))?[0],
            ),
            ("VectorParameterValue", Some(v))
                if v.types.get(1).is_some_and(|s| s == "LinearColor") =>
            {
                Value::Vector(
                    Value::components(v.data)
                        .map_err(|e| format!("Color {} failed: {e}", info.name))?,
                )
            }
            ("TextureParameterValue", Some(v)) => {
                let index = v
                    .object_index()
                    .map_err(|e| format!("Texture {} failed: {e}", info.name))?;
                if index > 0 {
                    let target = package
                        .exports
                        .get(index as usize - 1)
                        .ok_or_else(|| format!("Missing texture export {index}"))?;
                    let class = package
                        .object(target.class)
                        .map_err(|e| format!("Texture {index} class: {e}"))?;
                    if !class.starts_with("Texture") {
                        return Err(format!("Unexpected texture export {class}"));
                    }
                    return Ok(FMaterialOverride {
                        info,
                        value: Value::TextureExport {
                            index,
                            object: target.name.clone(),
                        },
                    });
                }
                Value::Texture(
                    package
                        .imported_package(index)
                        .map_err(|e| format!("Texture package failed: {e}"))?
                        .map(str::to_owned),
                )
            }
            _ => return Err(format!("Unexpected {kind} data for {}", info.name)),
        };
        Ok(FMaterialOverride { info, value })
    }
}
