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
