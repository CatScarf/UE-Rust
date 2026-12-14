#[path = "MaterialDefaultPaths.rs"]
mod defaults;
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
    pub parent: Option<String>,
    pub parameters: Vec<FMaterialOverride>,
}

impl UMaterialInstance {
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

    /// Resolve a non-null global texture override from the most derived instance first.
    pub fn texture_parameter<'a>(instances: &'a [Self], name: &str) -> Option<&'a str> {
        instances
            .iter()
            .flat_map(|instance| &instance.parameters)
            .find_map(|parameter| {
                let info = &parameter.info;
                if info.association == "GlobalParameter"
                    && info.index == -1
                    && info.name.eq_ignore_ascii_case(name)
                    && let FMaterialParameterValue::Texture(Some(path)) = &parameter.value
                {
                    return Some(path.as_str());
                }
                None
            })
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
                "StaticParametersRuntime" => {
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
                .structures(&package.names, package.summary.ue5, kind)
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
        let version = package.summary.ue5;
        let fields = FPropertyTag::fields(&mut ar, &package.names, version)
            .map_err(|e| format!("Runtime set failed: {e}"))?;
        if ar.position != field.data.len() {
            return Err("Trailing runtime parameter bytes".into());
        }
        for switches in fields.iter().filter(|p| p.name == "StaticSwitchParameters") {
            let rows = switches
                .structures(&package.names, version, "StaticSwitchParameter")
                .map_err(|e| format!("Switch array failed: {e}"))?;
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
                let data = row
                    .iter()
                    .find(|p| p.name == "ParameterInfo")
                    .ok_or_else(|| format!("Missing switch {i} identity"))?;
                let info = FMaterialParameterInfo::read(data.data, &package.names, version)
                    .map_err(|e| format!("Switch {i} identity failed: {e}"))?;
                let value = flag("Value").map_err(|e| format!("Switch {i} value failed: {e}"))?;
                self.parameters.push(FMaterialOverride {
                    info,
                    value: FMaterialParameterValue::StaticSwitch(value),
                });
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
        let field = fields
            .iter()
            .find(|f| f.name == "ParameterInfo")
            .ok_or("Missing ParameterInfo")?;
        let info = FMaterialParameterInfo::read(field.data, &package.names, package.summary.ue5)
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
