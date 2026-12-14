use ue_core::archive::FArchive;
#[path = "MovieSceneDoubleChannel.rs"]
mod double;
pub use double::FMovieSceneDoubleChannel;

#[derive(Clone, Copy, Debug)]
struct FMovieSceneFloatValue {
    value: f64,
    arrive: f32,
    leave: f32,
    interpolation: u8,
    weight: u8,
}

impl FMovieSceneFloatValue {
    /// Decode the little-endian value and tangent fields without casting archive memory.
    fn read(ar: &mut FArchive<'_>, wide: bool) -> Result<Self, String> {
        let value = component(ar, "value", wide).map_err(|e| format!("Key value: {e}"))?;
        let arrive = number(ar, "arrive tangent").map_err(|e| format!("Key tangent: {e}"))?;
        let leave = number(ar, "leave tangent").map_err(|e| format!("Key tangent: {e}"))?;
        let flags = ar
            .take(16)
            .map_err(|e| format!("Key weights and modes: {e}"))?;
        Ok(Self {
            value,
            arrive,
            leave,
            weight: flags[8],
            interpolation: flags[12],
        })
    }

    /// Evaluate linear, constant or unweighted cubic interpolation between adjacent keys.
    fn between(self, next: Self, span: f64, t: f64) -> Result<f64, String> {
        let a = self.value;
        let b = next.value;
        match self.interpolation {
            0 => Ok(a + (b - a) * t),
            1 => Ok(a),
            2 if self.weight & 2 == 0 && next.weight & 1 == 0 => {
                let u = 1. - t;
                let slope0 = span * f64::from(self.leave);
                let slope1 = span * f64::from(next.arrive);
                Ok(a * u * u * (1. + 2. * t)
                    + b * t * t * (1. + 2. * u)
                    + t * u * (u * slope0 - t * slope1))
            }
            2 => Err("Weighted cubic channel requires a weighted evaluator".into()),
            kind => Err(format!("Invalid curve interpolation {kind}")),
        }
    }
}

/// Decode finite float values with the original bit pattern.
fn number(ar: &mut FArchive<'_>, label: &str) -> Result<f32, String> {
    let value = f32::from_bits(ar.i32(label).map_err(|e| format!("Read {label}: {e}"))? as u32);
    if !value.is_finite() {
        return Err(format!("Nonfinite {label}"));
    }
    Ok(value)
}

/// Read double channel ordinates without widening the serialized float tangents.
fn component(ar: &mut FArchive<'_>, label: &str, wide: bool) -> Result<f64, String> {
    if wide {
        ar.doubles::<1>()
            .map(|v| v[0])
            .map_err(|e| format!("Channel {label}: {e}"))
    } else {
        number(ar, label)
            .map(f64::from)
            .map_err(|e| format!("Float {label}: {e}"))
    }
}

#[derive(Clone, Debug)]
pub struct FMovieSceneFloatChannel {
    times: Vec<i32>,
    values: Vec<FMovieSceneFloatValue>,
    default: Option<f64>,
    extrapolation: [u8; 2],
    pub tick_resolution: [i32; 2],
}

impl FMovieSceneFloatChannel {
    /// Decode the versioned native float channel representation used by editor sequences.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        Self::decode(bytes, false).map_err(|e| format!("Float channel: {e}"))
    }

    /// Share time, tangent and extrapolation decoding across both numeric channel types.
    fn decode(bytes: &[u8], wide: bool) -> Result<Self, String> {
        let mut ar = FArchive::new(bytes);
        let modes = ar
            .take(2)
            .map_err(|e| format!("Channel boundary modes: {e}"))?;
        let extrapolation = [modes[0], modes[1]];
        let width = ar
            .count("frame stride")
            .map_err(|e| format!("Frame layout: {e}"))?;
        let count = ar
            .count("key times")
            .map_err(|e| format!("Frame count: {e}"))?;
        if width != 4 || count > bytes.len() / 32 {
            return Err(format!("Invalid frame layout {count} x {width}"));
        }
        let mut times = Vec::with_capacity(count);
        for i in 0..count {
            let time = ar
                .i32("key time")
                .map_err(|e| format!("Key {i} time: {e}"))?;
            if times.last().is_some_and(|&last| time <= last) {
                return Err(format!("Unordered key at frame {time}"));
            }
            times.push(time)
        }
        let stride = ar
            .count("value stride")
            .map_err(|e| format!("Value layout: {e}"))?;
        let n = ar
            .count("key values")
            .map_err(|e| format!("Value count: {e}"))?;
        if stride != if wide { 32 } else { 28 } || n != count {
            return Err(format!("Invalid values {n} x {stride} for {count} times"));
        }
        let mut values = Vec::with_capacity(n);
        for i in 0..n {
            values.push(
                FMovieSceneFloatValue::read(&mut ar, wide)
                    .map_err(|e| format!("Curve key {i}: {e}"))?,
            );
        }
        let value =
            component(&mut ar, "channel default", wide).map_err(|e| format!("Default: {e}"))?;
        let default = ar
            .boolean()
            .map_err(|e| format!("Default marker: {e}"))?
            .then_some(value);
        let numerator = ar
            .i32("numerator")
            .map_err(|e| format!("Channel rate: {e}"))?;
        let denominator = ar
            .i32("denominator")
            .map_err(|e| format!("Channel rate: {e}"))?;
        if ar.position != bytes.len() {
            ar.boolean().map_err(|e| format!("Curve visibility: {e}"))?;
        }
        if ar.position != bytes.len() || denominator <= 0 {
            return Err(format!("Invalid channel trailer at {}", ar.position));
        }
        Ok(Self {
            times,
            values,
            default,
            extrapolation,
            tick_resolution: [numerator, denominator],
        })
    }

    /// Sample a channel in its authored frame units, including constant and repeating tails.
    pub fn evaluate(&self, frame: f64) -> Result<Option<f64>, String> {
        if !frame.is_finite() {
            return Err("Invalid channel time".into());
        }
        if self.times.is_empty() {
            return Ok(self.default);
        }
        let last = self.times.len() - 1;
        if last == 0 {
            return Ok(Some(self.values[0].value));
        }
        let first_time = f64::from(self.times[0]);
        let last_time = f64::from(self.times[last]);
        let mut sample = frame;
        let mut offset = 0.;
        if frame < first_time || frame > last_time {
            let post = frame > last_time;
            let edge = if post { last } else { 0 };
            let value = self.values[edge].value;
            let mode = self.extrapolation[usize::from(post)];
            match mode {
                4 => return Ok(Some(value)),
                5 => return Ok(None),
                3 => {
                    let i = if post { last - 1 } else { 0 };
                    let slope = match self.values[edge].interpolation {
                        1 => 0.,
                        2 if post => f64::from(self.values[edge].leave),
                        2 => f64::from(self.values[edge].arrive),
                        _ => {
                            (self.values[i + 1].value - self.values[i].value)
                                / (f64::from(self.times[i + 1]) - f64::from(self.times[i]))
                        }
                    };
                    return Ok(Some(value + (frame - f64::from(self.times[edge])) * slope));
                }
                0..=2 => {
                    let period = last_time - first_time;
                    let cycles = if post {
                        ((frame - last_time) / period).ceil()
                    } else {
                        ((frame - first_time) / period).floor()
                    };
                    sample = (frame - cycles * period).clamp(first_time, last_time);
                    if mode == 1 {
                        offset = cycles * (self.values[last].value - self.values[0].value)
                    }
                    if mode == 2 && cycles.rem_euclid(2.) == 1. {
                        sample = first_time + (last_time - sample)
                    }
                }
                _ => return Err(format!("Invalid extrapolation {mode}")),
            }
        }
        let i = self
            .times
            .partition_point(|&t| f64::from(t) <= sample)
            .saturating_sub(1);
        let start = f64::from(self.times[i]);
        if i == last || sample == start {
            return Ok(Some(self.values[i].value + offset));
        }
        let span = f64::from(self.times[i + 1]) - start;
        let value = self.values[i]
            .between(self.values[i + 1], span, (sample - start) / span)
            .map_err(|e| format!("Sample frame {sample}: {e}"))?;
        Ok(Some(value + offset))
    }
}
