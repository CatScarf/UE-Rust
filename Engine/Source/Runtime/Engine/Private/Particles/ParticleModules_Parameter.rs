use super::{
    FParticlePackage,
    distribution::FRawDistribution,
    sprite::{flag, input},
};
use core_uobject::property::FPropertyTag as Tag;

enum EEmitterDynamicParameterValue {
    User,
    Velocity(usize),
    Speed,
    Auto,
}

struct FEmitterDynamicParameter {
    value: FRawDistribution<1>,
    method: EEmitterDynamicParameterValue,
    emitter_time: bool,
    scale: bool,
    spawn_only: bool,
}

impl FEmitterDynamicParameter {
    /// Retain the authored channel order, velocity source and distribution time base.
    fn read(source: &FParticlePackage, fields: &[Tag<'_>]) -> Result<Self, String> {
        let method = fields
            .iter()
            .find(|f| f.name == "ValueMethod")
            .map(|tag| source.name(tag))
            .transpose()
            .map_err(|e| format!("Dynamic source: {e}"))?;
        let method = match method.as_deref().and_then(|s| s.rsplit("::").next()) {
            None | Some("EDPV_UserSet") => EEmitterDynamicParameterValue::User,
            Some("EDPV_VelocityX") => EEmitterDynamicParameterValue::Velocity(0),
            Some("EDPV_VelocityY") => EEmitterDynamicParameterValue::Velocity(1),
            Some("EDPV_VelocityZ") => EEmitterDynamicParameterValue::Velocity(2),
            Some("EDPV_VelocityMag") => EEmitterDynamicParameterValue::Speed,
            Some("EDPV_AutoSet") => EEmitterDynamicParameterValue::Auto,
            Some(other) => return Err(format!("Unsupported dynamic source {other}")),
        };
        Ok(Self {
            method,
            emitter_time: flag(fields, "bUseEmitterTime", false),
            scale: flag(fields, "bScaleVelocityByParamValue", false),
            spawn_only: flag(fields, "bSpawnTimeOnly", false),
            value: input(source, fields, "ParamValue", [1.])
                .map_err(|e| format!("Parameter distribution: {e}"))?,
        })
    }

    /// Evaluate a user distribution or optionally scale one component of particle velocity.
    fn sample(
        &self,
        velocity: [f32; 3],
        phase: f32,
        age: f32,
        random: &mut impl FnMut() -> f32,
    ) -> Option<f32> {
        let mut value = || {
            self.value
                .spawn(if self.emitter_time { phase } else { age }, random)[0]
        };
        let base = match self.method {
            EEmitterDynamicParameterValue::User => return Some(value()),
            EEmitterDynamicParameterValue::Auto => return None,
            EEmitterDynamicParameterValue::Velocity(axis) => velocity[axis],
            EEmitterDynamicParameterValue::Speed => {
                velocity.iter().map(|v| v * v).sum::<f32>().sqrt()
            }
        };
        Some(if self.scale { base * value() } else { base })
    }
}

pub(super) struct UParticleModuleParameterDynamic {
    parameters: [FEmitterDynamicParameter; 4],
    update: u8,
}

impl UParticleModuleParameterDynamic {
    /// Decode the four material channels and the serialized per-frame update mask.
    pub(super) fn read(source: &FParticlePackage, tags: &[Tag<'_>]) -> Result<Self, String> {
        let tag = tags
            .iter()
            .find(|f| f.name == "DynamicParams")
            .ok_or("No dynamic parameters")?;
        let rows = source
            .rows(tag, "EmitterDynamicParameter")
            .map_err(|e| format!("Parameter list: {e}"))?;
        let mut mask = 0u8;
        if rows.len() != 4 {
            return Err(format!(
                "Expected four dynamic parameters, got {}",
                rows.len()
            ));
        }
        let mut list = Vec::with_capacity(4);
        for (index, row) in rows.iter().enumerate() {
            let parameter = FEmitterDynamicParameter::read(source, row)
                .map_err(|e| format!("Parameter {index}: {e}"))?;
            if !parameter.spawn_only {
                mask |= 1 << index
            }
            list.push(parameter);
        }
        let update = tags
            .iter()
            .find(|f| f.name == "UpdateFlags")
            .map(|field| source.integer(field))
            .transpose()
            .map_err(|e| format!("Dynamic update flags: {e}"))?
            .map_or(mask, |flags| flags as u8);
        let parameters = list
            .try_into()
            .map_err(|_| "Invalid parameter channel count")?;
        Ok(Self { parameters, update })
    }

    /// Initialize all four values at birth and preserve spawn-only channels on later updates.
    pub(super) fn evaluate(
        &self,
        values: &mut [f32; 4],
        velocity: [f32; 3],
        phase: f32,
        age: Option<f32>,
        random: &mut impl FnMut() -> f32,
    ) {
        for (i, (parameter, target)) in self.parameters.iter().zip(values).enumerate() {
            if age.is_some() && self.update & (1 << i) == 0 {
                continue;
            }
            if let Some(v) = parameter.sample(velocity, phase, age.unwrap_or(0.), random) {
                *target = v
            }
        }
    }
}
