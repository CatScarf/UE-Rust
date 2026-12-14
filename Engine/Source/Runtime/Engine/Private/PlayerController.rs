use super::APawn;
use core_uobject::frame::{ScriptObject, Value};
use ue_core::transform::FVector;

pub enum ENavigationRequest {
    Stop,
    MoveTo(FVector),
}

#[derive(Clone, Copy)]
pub struct FHitResult {
    pub actor: usize,
    pub location: FVector,
    pub normal: FVector,
    pub start: FVector,
    pub end: FVector,
    pub depth: f64,
    pub time: f64,
}

impl FHitResult {
    pub(crate) const OUTPUTS: &'static [usize] = &[
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18,
    ];

    /// Keep the actor and primitive as distinct map objects in the reflected hit.
    pub(crate) fn placed(self, actor: i32, component: i32, overlap: bool) -> Value {
        let mut fields = Self::pins(Some(self));
        fields[1] = Value::Bool(overlap);
        fields[9] = Value::Object(actor);
        fields[10] = Value::Object(component);
        Value::Struct("HitResult".into(), fields)
    }

    /// Materialize the Blueprint-visible fields in BreakHitResult order.
    fn pins(hit: Option<Self>) -> Vec<Value> {
        use Value::{Bool, Float, Int, Object, Vector};
        let point = Vector(hit.map_or([0.; 3], |h| h.location));
        let normal = Vector(hit.map_or([0.; 3], |h| h.normal));
        let actor = hit.map_or(Object(0), |h| {
            Value::ExternalObject("Actor".into(), h.actor.to_string())
        });
        let component = hit.map_or(Object(0), |h| {
            Value::ExternalObject("StaticMeshComponent".into(), h.actor.to_string())
        });
        vec![
            Bool(hit.is_some()),
            Bool(false),
            Float(hit.map_or(1., |h| h.time as f32)),
            Float(hit.map_or(0., |h| h.depth as f32)),
            point.clone(),
            point,
            normal.clone(),
            normal,
            Object(0),
            actor,
            component,
            Value::Name("None".into()),
            Value::Name("None".into()),
            Int(-1),
            Int(-1),
            Int(-1),
            Vector(hit.map_or([0.; 3], |h| h.start)),
            Vector(hit.map_or([0.; 3], |h| h.end)),
        ]
    }
}

pub struct FSystemSpawnRequest {
    pub system: String,
    pub location: FVector,
    pub rotation: FVector,
    pub scale: FVector,
    pub auto_destroy: bool,
    pub auto_activate: bool,
}

#[derive(Default)]
pub struct APlayerController {
    pub pawn: APawn,
    pub location: FVector,
    pub cursor_hit: Option<FHitResult>,
    pub requests: Vec<ENavigationRequest>,
    pub systems: Vec<FSystemSpawnRequest>,
    serial: u64,
}

impl APlayerController {
    /// Retain transient system instances for the current world update.
    pub fn spawn_system(&mut self, path: Option<String>, args: &[Value]) -> Result<Value, String> {
        let Some(system) = path else {
            return Ok(Value::Object(0));
        };
        let [
            _,
            _,
            Value::Vector(location),
            Value::Rotator(rotation),
            Value::Vector(scale),
            Value::Bool(destroy),
            Value::Bool(activate),
            Value::Int(0),
            Value::Bool(_),
        ] = args
        else {
            return Err(format!("Unsupported spawn options {args:?}"));
        };
        self.serial += 1;
        self.systems.push(FSystemSpawnRequest {
            system,
            location: *location,
            rotation: *rotation,
            scale: *scale,
            auto_destroy: *destroy,
            auto_activate: *activate,
        });
        Ok(Value::ExternalObject(
            "NiagaraComponent".into(),
            self.serial.to_string(),
        ))
    }
}

impl ScriptObject for APlayerController {
    const OUTPUTS: &'static [(&'static str, &'static [usize])] = &[
        ("GetHitResultUnderCursorByChannel", &[2]),
        ("BreakHitResult", FHitResult::OUTPUTS),
    ];

    /// Forward calls on the possessed pawn to the live movement input accumulator.
    fn invoke_on(
        &mut self,
        target: &Value,
        name: &str,
        args: &mut [Value],
    ) -> Result<Value, String> {
        if matches!(target,Value::ExternalObject(class,id) if class=="Pawn"&&id=="Possessed") {
            if name == "K2_GetActorLocation" && args.is_empty() {
                return Ok(Value::Vector(self.location));
            }
            return self
                .pawn
                .invoke(name, args)
                .map_err(|e| format!("Pawn {name}: {e}"));
        }
        Err(format!("Unknown controller target {target:?} for {name}"))
    }

    /// Dispatch cursor traces and navigation requests from linked controller graphs.
    fn invoke(&mut self, name: &str, args: &mut [Value]) -> Result<Value, String> {
        match (name, &mut *args) {
            ("GetHitResultUnderCursorByChannel", [Value::Int(0), Value::Bool(true), out]) => {
                *out = Value::Struct("HitResult".into(), FHitResult::pins(self.cursor_hit));
                Ok(Value::Bool(self.cursor_hit.is_some()))
            }
            ("BreakHitResult", [Value::Struct(kind, pins), out @ ..])
                if kind == "HitResult" && pins.len() == out.len() =>
            {
                out.clone_from_slice(pins);
                Ok(Value::Void)
            }
            ("K2_GetPawn", []) => Ok(Value::ExternalObject("Pawn".into(), "Possessed".into())),
            ("StopMovement", []) => {
                self.requests.push(ENavigationRequest::Stop);
                Ok(Value::Void)
            }
            ("SimpleMoveToLocation", [Value::SelfObject, Value::Vector(destination)]) => {
                self.requests.push(ENavigationRequest::MoveTo(*destination));
                Ok(Value::Void)
            }

            _ => Err(format!("Unknown controller call {name} {args:?}")),
        }
    }
}
