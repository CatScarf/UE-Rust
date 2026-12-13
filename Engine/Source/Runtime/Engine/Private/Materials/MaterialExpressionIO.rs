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
        let mut ar = FArchive::new(data);
        let expression = ar
            .i32("expression")
            .map_err(|e| format!("Expression index failed: {e}"))?;
        let output = ar
            .i32("output")
            .map_err(|e| format!("Output index failed: {e}"))?;
        ar.take(8).map_err(|e| format!("Input name failed: {e}"))?;
        let mut mask = [0; 5];
        for item in &mut mask {
            *item = ar
                .i32("mask")
                .map_err(|e| format!("Input mask failed: {e}"))?;
        }
        let use_constant = ar
            .boolean()
            .map_err(|e| format!("Constant flag failed: {e}"))?;
        let tail = &data[ar.position..];
        let value = if color {
            Value::Vector(Value::components(tail).map_err(|e| format!("Color input failed: {e}"))?)
        } else {
            Value::Scalar(
                Value::components::<1>(tail).map_err(|e| format!("Scalar input failed: {e}"))?[0],
            )
        };
        Ok(Self {
            expression,
            output,
            mask,
            constant: use_constant.then_some(value),
        })
    }

    /// Resolve an unmasked direct parameter link against child-first material instances.
    fn evaluate(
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
        if self.output != 0 || self.expression < 0 {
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
        let vector = match class {
            "MaterialExpressionScalarParameter" => false,
            "MaterialExpressionVectorParameter" => true,
            _ => return Err(format!("Unsupported material node {class}")),
        };
        if self.mask[0] != 0 && !(vector && self.mask[1..] == [1, 1, 1, 0]) {
            return Err(format!("Unsupported material swizzle {:?}", self.mask));
        }
        let fields = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("Parameter node failed: {e}"))?;
        let prop = fields
            .iter()
            .find(|f| f.name == "ParameterName")
            .ok_or("Missing parameter name")?;
        let name = package
            .names
            .resolve(&mut FArchive::new(prop.data))
            .map_err(|e| format!("Parameter lookup failed: {e}"))?;
        if let Some(value) = UMaterialInstance::resolve(instances, &name, vector) {
            return Ok(Some(value.clone()));
        }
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
        Ok(Some(value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FMaterialInputs {
    pub base_color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
}

impl FMaterialInputs {
    /// Evaluate a directly connected opaque color, metallic and roughness source graph.
    pub fn evaluate(
        bytes: &[u8],
        package: &FPackage,
        instances: &[UMaterialInstance],
    ) -> Result<Self, String> {
        let mut output = Self {
            base_color: [0.; 3],
            roughness: 0.5,
            metallic: 0.,
        };
        let asset = package
            .exports
            .iter()
            .find(|e| e.asset)
            .ok_or("Missing material asset")?;
        let props = FPropertyTag::read(bytes, package, asset)
            .map_err(|e| format!("Material properties failed: {e}"))?;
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
        let mut connected = false;
        for f in fields {
            let kind = f.name.as_str();
            if !matches!(kind, "BaseColor" | "Roughness" | "Metallic") {
                if f.types.get(1).is_some_and(|s| s.ends_with("MaterialInput")) {
                    return Err(format!("Unsupported graph input {kind}"));
                }
                continue;
            }
            let input = FExpressionInput::read(f.data, kind == "BaseColor")
                .map_err(|e| format!("{kind} input failed: {e}"))?;
            let Some(value) = input
                .evaluate(bytes, package, instances)
                .map_err(|e| format!("{kind} link failed: {e}"))?
            else {
                continue;
            };
            match (kind, value) {
                ("BaseColor", Value::Vector([r, g, b, _])) => {
                    output.base_color = [r, g, b];
                    connected = true;
                }
                ("Roughness", Value::Scalar(n)) => output.roughness = n,
                ("Metallic", Value::Scalar(n)) => output.metallic = n,
                _ => return Err(format!("Incompatible value at {kind}")),
            }
        }
        if !connected {
            return Err("No supported base color connection".into());
        }
        Ok(output)
    }
}

pub struct FMaterialGraph {
    pub layers: Vec<String>,
    pub instances: Vec<UMaterialInstance>,
    pub surface: Result<FMaterialInputs, String>,
}

impl FMaterialGraph {
    /// Follow local material parents with cycle checks while retaining overrides for unsupported graphs.
    pub fn load(
        file: &Path,
        resolve: impl Fn(&str) -> Result<Option<PathBuf>, String>,
    ) -> Result<Self, String> {
        let mut path = file.to_owned();
        let mut layers = Vec::new();
        let mut instances = Vec::new();
        let mut expected = None;
        loop {
            let bytes = fs::read(&path)
                .map_err(|e| format!("Material {} read failed: {e}", path.display()))?;
            let package = FPackage::read(&bytes)
                .map_err(|e| format!("Material {} header failed: {e}", path.display()))?;
            let name = &package.summary.name;
            if expected.as_ref().is_some_and(|n| n != name) {
                return Err(format!("Unexpected material package {name}"));
            }
            if layers.contains(name) || layers.len() >= 64 {
                return Err(format!("Invalid material chain at {name}"));
            }
            layers.push(name.clone());
            let asset = package
                .exports
                .iter()
                .find(|e| e.asset)
                .ok_or_else(|| format!("No asset in {name}"))?;
            let class = package
                .object(asset.class)
                .map_err(|e| format!("Asset class failed: {e}"))?;
            if class == "Material" {
                let surface = FMaterialInputs::evaluate(&bytes, &package, &instances)
                    .map_err(|e| format!("Graph {name} failed: {e}"));
                return Ok(Self {
                    layers,
                    instances,
                    surface,
                });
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
                return Ok(Self {
                    layers,
                    instances,
                    surface: Err(format!("Parent package unavailable: {parent}")),
                });
            };
            path = next;
            expected = Some(parent);
        }
    }
}
