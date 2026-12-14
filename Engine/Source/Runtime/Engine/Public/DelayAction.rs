use core_uobject::frame::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FLatentActionInfo {
    pub linkage: i32,
    pub uuid: i32,
    pub execution_function: String,
}

impl FLatentActionInfo {
    /// Decode a callback on the currently executing script object.
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let Value::Struct(kind, fields) = value else {
            return Err("Expected a latent action struct".into());
        };
        if kind != "LatentActionInfo" {
            return Err(format!("Expected LatentActionInfo, got {kind}"));
        }
        let [
            Value::Int(linkage),
            Value::Int(uuid),
            Value::Name(function),
            Value::SelfObject,
        ] = fields.as_slice()
        else {
            return Err(format!("Invalid latent callback {fields:?}"));
        };
        Ok(Self {
            linkage: *linkage,
            uuid: *uuid,
            execution_function: function.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub enum FDelayAction {
    Seconds(f32),
    NextTick,
    NextFrame,
}

impl FDelayAction {
    /// Advance a delay using game time or the engine frame parity.
    pub(super) fn update(&mut self, delta: f32, advanced: bool) -> bool {
        match self {
            Self::Seconds(left) => {
                *left -= delta;
                *left <= 0.
            }
            Self::NextTick => true,
            Self::NextFrame => advanced,
        }
    }
}
