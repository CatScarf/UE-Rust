use super::{FMaterialResource, FStaticMeshScene};
use crate::{
    blueprint_generated_class::FLevelScriptRuntime, materials::FMaterialParameterValue as Parameter,
};
use core_uobject::frame::Value;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Default, Debug)]
pub struct FMaterialUpdateContext {
    pub instances: usize,
    pub updated_sections: usize,
    pub updated_triangles: usize,
}

type Overrides = BTreeMap<String, Parameter>;

impl FLevelScriptRuntime<'_> {
    /// Convert reflected Blueprint arguments into typed material parameter overrides.
    fn parameter(value: &Value) -> Result<Parameter, String> {
        match value {
            Value::Float(v) if v.is_finite() => Ok(Parameter::Scalar(*v)),
            Value::Struct(kind, channels) if kind == "LinearColor" => {
                let [
                    Value::Float(r),
                    Value::Float(g),
                    Value::Float(b),
                    Value::Float(a),
                ] = channels.as_slice()
                else {
                    return Err("Invalid LinearColor layout".into());
                };
                Ok(Parameter::Vector([*r, *g, *b, *a]))
            }
            Value::Object(0) => Ok(Parameter::Texture(None)),
            Value::Object(id) => Ok(Parameter::TextureExport {
                index: *id,
                object: format!("DynamicTexture_{id}"),
            }),
            Value::ExternalObject(_, path) => Ok(Parameter::Texture(Some(path.clone()))),
            _ => Err(format!("Invalid dynamic material value {value:?}")),
        }
    }

    /// Publish a consistent material snapshot after script execution.
    pub fn update_materials(
        &self,
        scene: &mut FStaticMeshScene,
    ) -> Result<FMaterialUpdateContext, String> {
        let mut values = BTreeMap::new();
        for (&id, fields) in self.material_parameters() {
            let mut parameters = BTreeMap::new();
            for (name, value) in fields {
                parameters.insert(
                    name.clone(),
                    Self::parameter(value).map_err(|e| format!("MID {id}.{name}: {e}"))?,
                );
            }
            values.insert(id, parameters);
        }
        scene
            .apply_material_parameters(&values)
            .map_err(|e| format!("Publish script materials: {e}"))
    }
}

impl FStaticMeshScene {
    /// Validate every targeted section before changing any live material binding.
    pub fn apply_material_parameters(
        &mut self,
        parameters: &BTreeMap<i32, Overrides>,
    ) -> Result<FMaterialUpdateContext, String> {
        let mut result = FMaterialUpdateContext::default();
        if parameters.is_empty() {
            return Ok(result);
        }
        let mut replacements = BTreeMap::new();
        let mut pending = BTreeMap::<usize, Vec<(usize, FMaterialResource)>>::new();
        let mut modified = std::collections::BTreeSet::new();
        for (owner, component) in self.components.iter().enumerate() {
            let Some(mesh) = component else { continue };
            for (index, section) in mesh.sections.iter().enumerate() {
                let Some(id) = section.dynamic_material else {
                    continue;
                };
                let Some(values) = parameters.get(&id) else {
                    continue;
                };
                let resource = section
                    .surface
                    .as_ref()
                    .ok_or_else(|| format!("Missing MID {id} surface"))?
                    .as_ref()
                    .map_err(|e| format!("MID {id} section {index}: {e}"))?;
                let program = resource
                    .program
                    .as_ref()
                    .ok_or_else(|| format!("Missing MID {id} program"))?;
                let key = (id, Arc::as_ptr(program));
                let replacement = match replacements.entry(key) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        let next = program
                            .with_parameters(values)
                            .map_err(|e| format!("Update MID {id}: {e}"))?;
                        entry.insert(next.map(Arc::new))
                    }
                };
                if let Some(program) = replacement {
                    let mut next = resource.clone();
                    next.program = Some(program.clone());
                    pending.entry(owner).or_default().push((index, next));
                    result.updated_sections += 1;
                    result.updated_triangles += section.triangles().len();
                    modified.insert(id);
                }
            }
        }
        for (owner, sections) in pending {
            let mesh = self.components[owner]
                .as_mut()
                .ok_or("Missing staged component")?;
            for (index, resource) in sections {
                mesh.sections[index].surface = Some(Ok(resource));
            }
            mesh.update_shared_material();
            mesh.invalidate_lumen_surface_cache();
        }
        result.instances = modified.len();
        Ok(result)
    }
}
