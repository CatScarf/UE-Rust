#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ERichCurveExtrapolation {
    Cycle,
    CycleWithOffset,
    Oscillate,
    Linear,
    #[default]
    Constant,
    None,
}

impl ERichCurveExtrapolation {
    /// Decode an enum token from a serialized property or config export.
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value.rsplit("::").next().unwrap_or(value) {
            "RCCE_Cycle" => Ok(Self::Cycle),
            "RCCE_CycleWithOffset" => Ok(Self::CycleWithOffset),
            "RCCE_Oscillate" => Ok(Self::Oscillate),
            "RCCE_Linear" => Ok(Self::Linear),
            "RCCE_Constant" => Ok(Self::Constant),
            "RCCE_None" => Ok(Self::None),
            _ => Err(format!("Unknown curve extrapolation {value}")),
        }
    }

    /// Decode unversioned byte enum values in declaration order.
    pub(crate) fn from_byte(value: u8) -> Result<Self, String> {
        match value {
            0 => Ok(Self::Cycle),
            1 => Ok(Self::CycleWithOffset),
            2 => Ok(Self::Oscillate),
            3 => Ok(Self::Linear),
            4 => Ok(Self::Constant),
            5 => Ok(Self::None),
            _ => Err(format!("Invalid extrapolation index {value}")),
        }
    }
}

pub(crate) struct FRealCurve;

impl FRealCurve {
    /// Fold time into the key interval and preserve the appropriate endpoint at whole cycles.
    pub(crate) fn cycle_time(min: f32, max: f32, time: f32) -> (f32, u32) {
        let duration = max - min;
        if duration <= 0. {
            return (min, 0);
        }
        let (mut mapped, cycles) = if time > max {
            let count = ((max - time) / duration).floor() as i32;
            (time + duration * count as f32, count)
        } else if time < min {
            let count = ((time - min) / duration).floor() as i32;
            (time - duration * count as f32, count)
        } else {
            return (time, 0);
        };
        if mapped == max && time < min {
            mapped = min;
        }
        if mapped == min && time > max {
            mapped = max;
        }
        (mapped, cycles.unsigned_abs())
    }
}
