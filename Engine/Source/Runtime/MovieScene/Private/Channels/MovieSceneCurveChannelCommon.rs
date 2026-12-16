/// Curve pre/post infinity extrapolation mode matching UE 6 ERichCurveExtrapolation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERichCurveExtrapolation {
    Cycle = 0,
    CycleWithOffset = 1,
    Oscillate = 2,
    Linear = 3,
    #[default]
    Constant = 4,
    None = 5,
}

/// Curve segment interpolation mode matching UE 6 ERichCurveInterpMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERichCurveInterpMode {
    #[default]
    Linear = 0,
    Constant = 1,
    Cubic = 2,
    None = 3,
}

/// Curve tangent mode matching UE 6 ERichCurveTangentMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERichCurveTangentMode {
    #[default]
    Auto = 0,
    User = 1,
    Break = 2,
    None = 3,
    SmartAuto = 4,
}

/// Curve tangent weight mode matching UE 6 ERichCurveTangentWeightMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ERichCurveTangentWeightMode {
    #[default]
    None = 0,
    Arrive = 1,
    Leave = 2,
    Both = 3,
}

/// Cycle/oscillate time remapping helper matching UE 6 CycleTime.
pub fn cycle_time(min_time: f64, max_time: f64, in_time: f64, oscillate: bool) -> (f64, i32) {
    let duration = max_time - min_time;
    if duration <= 0.0 {
        return (min_time, 0);
    }
    let rel = in_time - min_time;
    let cycles = (rel / duration).floor() as i32;
    let mut rem = rel - (cycles as f64) * duration;
    if oscillate && (cycles.abs() % 2 == 1) {
        rem = duration - rem;
    }
    (min_time + rem, cycles)
}
