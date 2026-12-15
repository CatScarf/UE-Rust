use crate::UInputModifier;
use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum ETriggerState {
    #[default]
    None,
    Ongoing,
    Triggered,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Kind {
    Down,
    Pressed,
    Released,
    Hold {
        seconds: f32,
        once: bool,
    },
    HoldAndRelease(f32),
    Tap(f32),
    Pulse {
        interval: f32,
        start: bool,
        limit: u32,
    },
}

#[derive(Debug, Default, Clone, Copy)]
struct FTriggerHistory {
    actuated: bool,
    duration: f32,
    count: u32,
}

#[derive(Debug)]
pub struct UInputTrigger {
    kind: Kind,
    threshold: f32,
    history: FTriggerHistory,
}

impl UInputTrigger {
    /// Decode instanced trigger settings without sharing their per-key clocks.
    pub(crate) fn load(
        bytes: &[u8],
        package: &FPackage,
        tags: &[FPropertyTag<'_>],
    ) -> Result<Vec<Self>, String> {
        UInputModifier::objects(bytes, package, tags, "Triggers", |class, _, fields| {
            let field = |name: &str| fields.iter().find(|tag| tag.name == name);
            let flag = |name: &str, default: bool| {
                field(name).map_or(default, |tag| tag.flags & 0x10 != 0)
            };
            let number = |name: &str, default: f32| -> Result<f32, String> {
                let Some(tag) = field(name) else {
                    return Ok(default);
                };
                let value = f32::from_le_bytes(
                    tag.data
                        .try_into()
                        .map_err(|e| format!("Trigger {name}: {e}"))?,
                );
                if !value.is_finite() || value < 0. {
                    return Err(format!("Invalid {name} {value}"));
                }
                Ok(value)
            };
            let kind = match class {
                "InputTriggerDown" => Kind::Down,
                "InputTriggerPressed" => Kind::Pressed,
                "InputTriggerReleased" => Kind::Released,
                "InputTriggerHold" => Kind::Hold {
                    seconds: number("HoldTimeThreshold", 1.).map_err(|e| format!("Hold: {e}"))?,
                    once: flag("bIsOneShot", false),
                },
                "InputTriggerHoldAndRelease" => Kind::HoldAndRelease(
                    number("HoldTimeThreshold", 0.5).map_err(|e| format!("Release: {e}"))?,
                ),
                "InputTriggerTap" => Kind::Tap(
                    number("TapReleaseTimeThreshold", 0.2).map_err(|e| format!("Tap: {e}"))?,
                ),
                "InputTriggerPulse" => {
                    let limit = match field("TriggerLimit") {
                        Some(tag) => i32::from_le_bytes(
                            tag.data
                                .try_into()
                                .map_err(|e| format!("Pulse limit: {e}"))?,
                        )
                        .max(0) as u32,
                        None => 0,
                    };
                    Kind::Pulse {
                        interval: number("Interval", 1.).map_err(|e| format!("Pulse: {e}"))?,
                        start: flag("bTriggerOnStart", true),
                        limit,
                    }
                }
                _ => return Err(format!("Unsupported trigger {class}")),
            };
            Ok(Self {
                kind,
                threshold: number("ActuationThreshold", 0.5)
                    .map_err(|e| format!("{class}: {e}"))?,
                history: Default::default(),
            })
        })
        .map_err(|e| format!("Load triggers: {e}"))
    }

    /// Preserve an active hold when an unrelated mapping context changes.
    pub(crate) fn reinstate(new: &mut [Self], old: &[Self]) {
        for (next, previous) in new.iter_mut().zip(old) {
            if next.kind == previous.kind && next.threshold == previous.threshold {
                next.history = previous.history;
            }
        }
    }

    /// Advance held time and evaluate the edge before clearing a released key.
    fn update(&mut self, magnitude: f32, dt: f32) -> ETriggerState {
        use ETriggerState::{None, Ongoing, Triggered};
        let last = self.history;
        let down = magnitude >= self.threshold * self.threshold;
        let duration = last.duration + dt;
        if down {
            self.history.actuated = true;
            self.history.duration = duration;
        } else {
            self.history = FTriggerHistory::default();
        }
        match self.kind {
            Kind::Down if down => Triggered,
            Kind::Pressed if down && !last.actuated => Triggered,
            Kind::Released if down => Ongoing,
            Kind::Released if last.actuated => Triggered,
            Kind::Hold { seconds, once } if down => {
                if duration < seconds {
                    Ongoing
                } else if once && last.count != 0 {
                    None
                } else {
                    self.history.count = 1;
                    Triggered
                }
            }
            Kind::HoldAndRelease(_) if down => Ongoing,
            Kind::HoldAndRelease(seconds) if last.actuated && duration >= seconds => Triggered,
            Kind::Tap(seconds) if down && duration < seconds => Ongoing,
            Kind::Tap(seconds) if !down && last.actuated && last.duration < seconds => Triggered,
            Kind::Pulse {
                interval,
                start,
                limit,
            } if down && (limit == 0 || last.count < limit) => {
                let tick = last.count.saturating_add(u32::from(!start));
                if duration > interval * tick as f32 {
                    self.history.count = last.count.saturating_add(1);
                    Triggered
                } else {
                    Ongoing
                }
            }
            _ => None,
        }
    }

    /// Evaluate every explicit trigger even when a sibling already fired.
    pub(crate) fn evaluate(
        triggers: &mut [Self],
        value: [f64; 3],
        fallback: ETriggerState,
        dt: f32,
    ) -> ETriggerState {
        let magnitude = value.iter().map(|v| v * v).sum::<f64>() as f32;
        triggers
            .iter_mut()
            .map(|trigger| trigger.update(magnitude, dt))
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
