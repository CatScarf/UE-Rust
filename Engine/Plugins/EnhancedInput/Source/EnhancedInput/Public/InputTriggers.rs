use crate::UInputModifier;
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ETriggerState {
    #[default]
    None,
    Ongoing,
    Triggered,
}

#[derive(Debug)]
enum Kind {
    Down,
    Pressed,
    Released,
}

#[derive(Debug)]
pub struct UInputTrigger {
    kind: Kind,
    threshold: f32,
    actuated: bool,
}

impl UInputTrigger {
    /// Instantiate explicit key or action triggers with independent edge history.
    pub(crate) fn load(
        bytes: &[u8],
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<Vec<Self>, String> {
        UInputModifier::objects(bytes, package, tags, "Triggers", |class, _, fields| {
            let kind = match class {
                "InputTriggerDown" => Kind::Down,
                "InputTriggerPressed" => Kind::Pressed,
                "InputTriggerReleased" => Kind::Released,
                _ => return Err(format!("Unsupported trigger {class}")),
            };
            let threshold =
                if let Some(tag) = fields.iter().find(|t| t.name == "ActuationThreshold") {
                    f32::from_le_bytes(
                        tag.data
                            .try_into()
                            .map_err(|e| format!("Trigger threshold: {e}"))?,
                    )
                } else {
                    0.5
                };
            Ok(Self {
                kind,
                threshold,
                actuated: false,
            })
        })
        .map_err(|e| format!("Triggers: {e}"))
    }

    /// Advance every trigger even after another explicit trigger has fired.
    pub(crate) fn evaluate(
        triggers: &mut [Self],
        value: [f64; 3],
        fallback: ETriggerState,
    ) -> ETriggerState {
        use ETriggerState::{None, Ongoing, Triggered};
        let magnitude = value.iter().map(|x| x * x).sum::<f64>() as f32;
        triggers
            .iter_mut()
            .map(|trigger| {
                let down = magnitude >= trigger.threshold * trigger.threshold;
                let last = std::mem::replace(&mut trigger.actuated, down);
                match trigger.kind {
                    Kind::Down if down => Triggered,
                    Kind::Pressed if down && !last => Triggered,
                    Kind::Released if down => Ongoing,
                    Kind::Released if last => Triggered,
                    _ => None,
                }
            })
            .max()
            .unwrap_or(fallback)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ETriggerEvent {
    None = 0,
    Triggered = 1,
    Started = 2,
    Ongoing = 4,
    Canceled = 8,
    Completed = 16,
}

impl std::str::FromStr for ETriggerEvent {
    type Err = String;
    /// Accept the reflected enum name or its unqualified event spelling.
    fn from_str(name: &str) -> Result<Self, String> {
        match name.strip_prefix("ETriggerEvent::").unwrap_or(name) {
            "None" => Ok(Self::None),
            "Triggered" => Ok(Self::Triggered),
            "Started" => Ok(Self::Started),
            "Ongoing" => Ok(Self::Ongoing),
            "Canceled" => Ok(Self::Canceled),
            "Completed" => Ok(Self::Completed),
            _ => Err(format!("Unknown trigger event {name}")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FInputActionInstance {
    pub event: ETriggerEvent,
    pub value: [f64; 3],
    pub elapsed: f32,
    pub triggered: f32,
}
