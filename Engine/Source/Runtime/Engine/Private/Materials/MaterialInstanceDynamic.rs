use super::{FMaterialCompiler, FMaterialProgram, Pin, Register, Scope, Tag, Value};
use std::collections::BTreeMap;
use ue_core::archive::FArchive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EMaterialParameterSource {
    Scalar,
    Rgb,
    Channel(usize),
}

#[derive(Clone, Debug)]
pub struct FMaterialParameterBinding {
    pub name: String,
    pub source: EMaterialParameterSource,
    pub register: Register,
    pub default: [f32; 3],
}

impl FMaterialParameterBinding {
    /// Select the scalar, RGB or single-channel view emitted by the parameter node.
    fn select(&self, value: &Value) -> Result<[f32; 3], String> {
        let row = match (self.source, value) {
            (EMaterialParameterSource::Scalar, Value::Scalar(x)) => [*x; 3],
            (EMaterialParameterSource::Rgb, Value::Vector([x, y, z, _])) => [*x, *y, *z],
            (EMaterialParameterSource::Channel(i), Value::Vector(v)) => {
                [*v.get(i).ok_or("Invalid vector component")?; 3]
            }
            _ => return Err(format!("Wrong parameter type for {}", self.name)),
        };
        if row.iter().any(|v| !v.is_finite()) {
            return Err(format!("Non-finite parameter {}", self.name));
        }
        Ok(row)
    }
}

impl FMaterialCompiler<'_> {
    /// Retain particle RGBA as independent virtual registers through constant folding.
    pub(super) fn particle_channel(&mut self, output: usize) -> Result<Register, String> {
        let source = match output {
            0 => EMaterialParameterSource::Rgb,
            1..=4 => EMaterialParameterSource::Channel(output - 1),
            _ => return Err(format!("Invalid ParticleColor output {output}")),
        };
        if let Some(slot) = self
            .program
            .parameters
            .iter()
            .find(|p| p.name == "ParticleColor" && p.source == source)
        {
            return Ok(slot.register);
        }
        let register = self.program.instructions.len();
        self.program.instructions.push([0., 1., 1., 1.]);
        self.program.parameters.push(FMaterialParameterBinding {
            name: "ParticleColor".into(),
            source,
            register,
            default: [1.; 3],
        });
        Ok(register)
    }

    /// Keep parameter nodes independent of equal-valued literals during constant folding.
    pub(super) fn dynamic_input(
        &mut self,
        scope: &Scope<'_>,
        pin: &Pin,
        tags: &[Tag<'_>],
        vector: bool,
    ) -> Result<Register, String> {
        let field =
            Self::field(tags, "ParameterName").map_err(|e| format!("Dynamic parameter: {e}"))?;
        let name = scope
            .package
            .names
            .resolve(&mut FArchive::new(field.data))
            .map_err(|e| format!("Parameter name: {e}"))?;
        let source = match (vector, pin.output) {
            (false, 0) => EMaterialParameterSource::Scalar,
            (true, 0) => EMaterialParameterSource::Rgb,
            (true, 1..=4) => EMaterialParameterSource::Channel(pin.output as usize - 1),
            _ => return Err(format!("Invalid output {} of {name}", pin.output)),
        };
        if let Some(binding) = self
            .program
            .parameters
            .iter()
            .find(|p| p.source == source && p.name.eq_ignore_ascii_case(&name))
        {
            return Ok(binding.register);
        }
        let value = pin
            .evaluate(scope.bytes, scope.package, self.instances)
            .map_err(|e| format!("Parameter {name}: {e}"))?;
        let default = match value {
            Some(Value::Scalar(x)) => [x; 3],
            Some(Value::Vector([x, y, z, _])) => [x, y, z],
            _ => return Err(format!("No parameter default for {name}")),
        };
        if default.iter().any(|v| !v.is_finite()) {
            return Err(format!("Invalid default for {name}"));
        }
        let register = self.program.instructions.len();
        self.program.parameters.push(FMaterialParameterBinding {
            name,
            source,
            register,
            default,
        });
        self.program
            .instructions
            .push([0., default[0], default[1], default[2]]);
        Ok(register)
    }
}

impl FMaterialProgram {
    /// Locate a live parameter by its virtual register before hardware register allocation.
    pub fn parameter_slot(&self, register: Register) -> Option<usize> {
        self.parameters
            .binary_search_by_key(&register, |p| p.register)
            .ok()
    }

    /// Rebind reachable uniform slots without rebuilding textures or the expression graph.
    pub fn with_parameters(
        &self,
        values: &BTreeMap<String, Value>,
    ) -> Result<Option<Self>, String> {
        let mut next = None;
        for binding in &self.parameters {
            let value = values
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(&binding.name));
            let [r, g, b] = match value {
                Some((_, value)) => binding
                    .select(value)
                    .map_err(|e| format!("Bind {}: {e}", binding.name))?,
                None => binding.default,
            };
            let row = self
                .instructions
                .get(binding.register)
                .ok_or("Missing dynamic register")?;
            if row[0] != 0. {
                return Err(format!("Non-uniform parameter {}", binding.name));
            }
            if row[1..] != [r, g, b] {
                let program = next.get_or_insert_with(|| self.clone());
                program.instructions[binding.register] = [0., r, g, b];
            }
        }
        Ok(next)
    }

    /// Apply dynamic particle channels to an existing material permutation.
    pub fn particle_uniforms(&self, color: [f32; 4]) -> Result<Vec<[f32; 4]>, String> {
        let mut values = self
            .uniform_parameters()
            .map_err(|e| format!("Particle uniform layout: {e}"))?;
        for (slot, binding) in values.iter_mut().zip(&self.parameters) {
            if binding.name == "ParticleColor" {
                let channels = binding
                    .select(&Value::Vector(color))
                    .map_err(|e| format!("Particle channel: {e}"))?;
                slot[..3].copy_from_slice(&channels);
            }
        }
        Ok(values)
    }

    /// Pack shader-visible slots in stable register order with HLSL float4 alignment.
    pub fn uniform_parameters(&self) -> Result<Vec<[f32; 4]>, String> {
        self.parameters
            .iter()
            .map(|binding| {
                let [_, x, y, z] = *self
                    .instructions
                    .get(binding.register)
                    .ok_or_else(|| format!("Unlinked parameter {}", binding.name))?;
                Ok([x, y, z, 0.])
            })
            .collect()
    }
}
