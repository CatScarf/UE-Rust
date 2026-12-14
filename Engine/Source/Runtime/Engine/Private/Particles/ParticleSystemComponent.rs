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

#[derive(Clone, Debug)]
pub struct FNiagaraAttachment {
    pub serial: u64,
    pub system: String,
    pub parent: i32,
    pub local: FTransform,
    pub auto_destroy: bool,
    pub auto_activate: bool,
}

#[derive(Default)]
pub(super) struct FParticleSystemSpawns {
    serial: u64,
    pub(super) fx: crate::particle_system::FFXSystem,
    pending_attached: Vec<FNiagaraAttachment>,
    pending: Vec<FParticleSystemSpawn>,
    pub attached: Vec<FNiagaraAttachment>,
    pub frame: Vec<FParticleSystemSpawn>,
}

impl FParticleSystemSpawns {
    /// Query both pending and simulated component handles within the same script frame.
    pub(super) fn emitting(&self, serial: u64) -> Option<bool> {
        self.pending
            .iter()
            .find(|r| r.serial == serial)
            .map(|r| r.auto_activate)
            .or_else(|| self.fx.emitting(serial))
    }

    /// Resolve reflected component methods before and after the first simulation step.
    pub(super) fn invoke(
        &mut self,
        serial: u64,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        let active = self
            .emitting(serial)
            .ok_or_else(|| format!("Expired particle component {serial}"))?;
        let (enabled, reset) = match (name, &*args) {
            ("IsActive", []) => return Ok(Value::Bool(active)),
            ("SetActive", [Value::Bool(enabled), Value::Bool(reset)]) => (*enabled, *reset),
            ("Activate" | "ActivateSystem", [Value::Bool(reset)]) => (true, *reset),
            ("Deactivate" | "DeactivateSystem", []) => (false, false),
            ("ToggleActive", []) => (!active, false),
            ("K2_DestroyComponent", [] | [Value::Object(0)] | [Value::SelfObject]) => {
                self.pending.retain(|r| r.serial != serial);
                self.fx.destroy(serial);
                return Ok(Value::Void);
            }
            _ => {
                let pose =
                    if let Some(request) = self.pending.iter_mut().find(|r| r.serial == serial) {
                        &mut request.transform
                    } else {
                        self.fx
                            .transform(serial)
                            .ok_or("Missing particle transform")?
                    };
                return super::scene::FSceneComponentBindings::spatial(
                    FTransform::identity(),
                    pose,
                    name,
                    args,
                )
                .map_err(|e| format!("Particle pose {serial}: {e}"));
            }
        };
        if let Some(request) = self.pending.iter_mut().find(|r| r.serial == serial) {
            request.auto_activate = enabled;
        } else {
            self.fx
                .activate(serial, enabled, reset)
                .map_err(|e| format!("Particle activation {serial}: {e}"))?;
        }
        Ok(Value::Void)
    }

    /// Publish external events and tick callbacks together while retaining both allocations.
    pub(super) fn publish(&mut self) {
        self.frame.clear();
        self.attached.clear();
        std::mem::swap(&mut self.frame, &mut self.pending);
        std::mem::swap(&mut self.attached, &mut self.pending_attached);
    }

    /// Discard unpublished events without recycling handles still held by scripts.
    pub(super) fn reset(&mut self) {
        self.fx.reset();
        self.pending.clear();
        self.pending_attached.clear();
        self.frame.clear();
        self.attached.clear();
    }

    /// Preserve the parent reference so the component follows future scene updates.
    pub(super) fn attach(&mut self, package: &FPackage, args: &[Value]) -> Result<Value, String> {
        let [
            Value::Object(index),
            Value::Object(parent),
            Value::Name(socket),
            Value::Vector(position),
            Value::Rotator(rotation),
            Value::Int(0),
            Value::Bool(destroy),
            Value::Bool(active),
            Value::Int(0),
            Value::Bool(_),
        ] = args
        else {
            return Err(format!("Unsupported Niagara attachment {args:?}"));
        };
        if *parent == 0 || *index == 0 {
            return Ok(Value::Object(0));
        }
        if socket != "None" && !socket.is_empty() {
            return Err(format!("Unresolved socket {socket}"));
        }
        if !position.iter().chain(rotation).all(|v| v.is_finite()) {
            return Err("Invalid relative system transform".into());
        }
        let system = package
            .imported_package(*index)
            .map_err(|e| format!("Niagara template: {e}"))?
            .ok_or("Unresolved Niagara system")?;
        self.serial = self
            .serial
            .checked_add(1)
            .ok_or("Niagara component handle overflow")?;
        self.pending_attached.push(FNiagaraAttachment {
            serial: self.serial,
            system: system.into(),
            parent: *parent,
            local: FTransform {
                translation: *position,
                rotation: FQuat::from_rotator(*rotation),
                scale: [1.; 3],
            },
            auto_destroy: *destroy,
            auto_activate: *active,
        });
        Ok(Value::ExternalObject(
            "NiagaraComponent".into(),
            self.serial.to_string(),
        ))
    }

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
        self.pending.push(FParticleSystemSpawn {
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
