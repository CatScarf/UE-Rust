use super::{FMaterialArgument, FMaterialCompiler, Pin, Register, Scope};
use core_uobject::property::FPropertyTag as Tag;
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

impl FMaterialCompiler<'_> {
    /// Apply the legacy diffuse/specular conversion only when no modern input takes precedence.
    pub(super) fn backwards_compatibility_input_conversion(
        &mut self,
        scope: &Scope<'_>,
        fields: &[Tag<'_>],
        unlit: bool,
    ) -> Result<Option<Register>, String> {
        if unlit
            || !fields
                .iter()
                .any(|f| matches!(f.name.as_str(), "DiffuseColor" | "SpecularColor"))
        {
            return Ok(None);
        }
        let mut legacy = [None, None];
        for field in fields {
            let key = field.name.as_str();
            let slot = match key {
                "DiffuseColor" => Some(0),
                "SpecularColor" => Some(1),
                "BaseColor" | "Metallic" | "Specular" => None,
                _ => continue,
            };
            let color = !matches!(key, "Metallic" | "Specular");
            let mut pin = Pin::from_package(scope.package, field.data, Some(color))
                .map_err(|e| format!("Read compatibility pin {key}: {e}"))?;
            if pin.expression == 0 {
                continue;
            }
            let Some(index) = slot else { return Ok(None) };
            pin.constant = None;
            legacy[index] = Some(pin);
        }
        if legacy.iter().all(Option::is_none) {
            return Ok(None);
        }
        let (bytes, package) = self
            .load_function(
                "/Engine/Functions/Engine_MaterialFunctions01/Shading/ConvertFromDiffSpec",
            )
            .map_err(|e| format!("Load diffuse/specular conversion: {e}"))?;
        let mut args = BTreeMap::new();
        let mut outputs = [None, None, None];
        for export in &package.exports {
            let class = package
                .object(export.class)
                .map_err(|e| format!("Read conversion class: {e}"))?;
            let name = match class {
                "MaterialExpressionFunctionInput" => "InputName",
                "MaterialExpressionFunctionOutput" => "OutputName",
                _ => continue,
            };
            let tags = Tag::read(&bytes, &package, export)
                .map_err(|e| format!("Read conversion endpoint: {e}"))?;
            let tag =
                Self::field(&tags, name).map_err(|e| format!("Read conversion {name}: {e}"))?;
            let port = package
                .names
                .resolve(&mut FArchive::new(tag.data))
                .map_err(|e| format!("Resolve conversion port: {e}"))?;
            if name == "InputName" {
                let index = match port.as_str() {
                    "DiffuseColor" => 0,
                    "SpecularColor" => 1,
                    _ => continue,
                };
                if let Some(pin) = legacy[index].take() {
                    let id =
                        Self::guid(&tags, "Id").map_err(|e| format!("Conversion input ID: {e}"))?;
                    let register = self
                        .emit(scope, pin, 0)
                        .map_err(|e| format!("Compile {port}: {e}"))?;
                    args.insert(
                        id,
                        FMaterialArgument::Value {
                            rgb: register,
                            alpha: None,
                        },
                    );
                }
            } else {
                let index = match port.as_str() {
                    "BaseColor" => 0,
                    "Metallic" => 1,
                    "Specular" => 2,
                    _ => continue,
                };
                outputs[index] = Some(
                    Self::pin(&package, &tags, "A")
                        .map_err(|e| format!("Read {port} output: {e}"))?,
                );
            }
        }
        if legacy.iter().any(Option::is_some) {
            return Err("Missing diffuse/specular conversion endpoint".into());
        }
        let callee = self.child_scope(&bytes, &package, args);
        let mut registers = [0; 3];
        for (index, pin) in outputs.into_iter().enumerate() {
            let root = pin.ok_or_else(|| format!("Missing conversion output {index}"))?;
            registers[index] = self
                .emit(&callee, root, 0)
                .map_err(|e| format!("Compile conversion output {index}: {e}"))?;
        }
        let [color, metallic, specular] = registers;
        self.program.metallic_output = Some(metallic);
        self.program.specular_output = Some(specular);
        Ok(Some(color))
    }
}
