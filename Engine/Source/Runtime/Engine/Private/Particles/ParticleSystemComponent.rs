use core_uobject::{frame::Value, package::FPackage};
use ue_core::transform::{FQuat, FTransform};

#[derive(Clone)]
pub struct FParticleSystemSpawn {
    pub serial: u64,
    pub system: String,
    pub transform: FTransform,
    pub auto_destroy: bool,
    pub auto_activate: bool,
}

#[derive(Default)]
pub(super) struct FParticleSystemSpawns {
    serial: u64,
    pub frame: Vec<FParticleSystemSpawn>,
}

impl FParticleSystemSpawns {
    /// Resolve a Cascade template in the executing class package before leaving the script frame.
    pub(super) fn spawn(&mut self, package: &FPackage, args: &[Value]) -> Result<Value, String> {
        let [
            _,
            Value::Object(index),
            Value::Vector(location),
            Value::Rotator(rotation),
            Value::Vector(scale),
            Value::Bool(destroy),
            Value::Int(0),
            Value::Bool(activate),
        ] = args
        else {
            return Err(format!("Unsupported emitter parameters {args:?}"));
        };
        let Some(system) = package
            .imported_package(*index)
            .map_err(|e| format!("Particle system reference: {e}"))?
        else {
            return Ok(Value::Object(0));
        };
        if !location
            .iter()
            .chain(rotation)
            .chain(scale)
            .all(|x| x.is_finite())
        {
            return Err(format!("Invalid emitter transform for {system}"));
        }
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or("Emitter handle overflow")?;
        self.frame.push(FParticleSystemSpawn {
            serial: self.serial,
            system: system.to_owned(),
            transform: FTransform {
                translation: *location,
                rotation: FQuat::from_rotator(*rotation),
                scale: *scale,
            },
            auto_destroy: *destroy,
            auto_activate: *activate,
        });
        Ok(Value::ExternalObject(
            "ParticleSystemComponent".into(),
            self.serial.to_string(),
        ))
    }
}
