use super::FParticlePackage;
use core_uobject::property::FPropertyTag;

#[derive(Clone, Copy)]
enum EInterpCurveMode {
    Linear,
    Constant,
    Cubic,
}

pub(super) struct FInterpCurvePoint<const N: usize> {
    time: f32,
    value: [f32; N],
    arrive: [f32; N],
    leave: [f32; N],
    mode: EInterpCurveMode,
}

impl<const N: usize> FInterpCurvePoint<N> {
    /// Read a scalar or a vector stored in the asset's original precision.
    pub(super) fn channels(tag: &FPropertyTag<'_>) -> Result<[f32; N], String> {
        let mut values = [0.; N];
        match tag.data.len() {
            len if len == N * 4 => {
                for (channel, bytes) in values.iter_mut().zip(tag.data.as_chunks::<4>().0) {
                    *channel = f32::from_le_bytes(*bytes);
                }
            }
            len if len == N * 8 => {
                for (channel, bytes) in values.iter_mut().zip(tag.data.as_chunks::<8>().0) {
                    *channel = f64::from_le_bytes(*bytes) as f32;
                }
            }
            len => return Err(format!("Invalid {} width {len} for {N} channels", tag.name)),
        }
        if !values.iter().all(|v| v.is_finite()) {
            return Err(format!("Non-finite distribution {}", tag.name));
        }
        Ok(values)
    }
    /// Decode the serialized interpolation mode, key value and asymmetric tangents.
    fn read(source: &FParticlePackage<'_>, fields: &[FPropertyTag<'_>]) -> Result<Self, String> {
        let mut key = Self {
            time: 0.,
            value: [0.; N],
            arrive: [0.; N],
            leave: [0.; N],
            mode: EInterpCurveMode::Linear,
        };
        for tag in fields {
            match tag.name.as_str() {
                "InVal" => {
                    key.time = source
                        .scalar(tag)
                        .map_err(|e| format!("Curve input: {e}"))?
                }
                "OutVal" => {
                    key.value = Self::channels(tag).map_err(|e| format!("Curve output: {e}"))?
                }
                "ArriveTangent" => {
                    key.arrive =
                        Self::channels(tag).map_err(|e| format!("Incoming tangent: {e}"))?
                }
                "LeaveTangent" => {
                    key.leave = Self::channels(tag).map_err(|e| format!("Outgoing tangent: {e}"))?
                }
                "InterpMode" => {
                    let mode = source
                        .name(tag)
                        .map_err(|e| format!("Curve interpolation: {e}"))?;
                    key.mode = match mode.rsplit("::").next() {
                        Some("CIM_Linear") => EInterpCurveMode::Linear,
                        Some("CIM_Constant") => EInterpCurveMode::Constant,
                        Some(
                            "CIM_CurveAuto"
                            | "CIM_CurveUser"
                            | "CIM_CurveBreak"
                            | "CIM_CurveAutoClamped",
                        ) => EInterpCurveMode::Cubic,
                        _ => return Err(format!("Unsupported distribution interpolation {mode}")),
                    }
                }
                _ => {}
            }
        }
        Ok(key)
    }
    /// Evaluate a Hermite segment with slopes measured in input time units.
    fn segment(&self, next: &Self, time: f32) -> [f32; N] {
        let duration = next.time - self.time;
        let t = (time - self.time) / duration;
        let u = 1. - t;
        std::array::from_fn(|i| match self.mode {
            EInterpCurveMode::Constant => self.value[i],
            EInterpCurveMode::Linear => self.value[i] + (next.value[i] - self.value[i]) * t,
            EInterpCurveMode::Cubic => {
                self.value[i] * u * u * (1. + 2. * t)
                    + next.value[i] * t * t * (3. - 2. * t)
                    + duration * t * u * (self.leave[i] * u - next.arrive[i] * t)
            }
        })
    }
}

pub(super) struct FRawDistribution<const N: usize> {
    constant: [f32; N],
    maximum: Option<[f32; N]>,
    points: Vec<FInterpCurvePoint<N>>,
}

impl<const N: usize> FRawDistribution<N> {
    /// Initialize a module's native constant distribution.
    pub(super) fn constant(value: [f32; N]) -> Self {
        Self {
            constant: value,
            maximum: None,
            points: Vec::new(),
        }
    }
    /// Preserve both endpoints when the source module supplies native defaults.
    pub(super) fn uniform(min: [f32; N], max: [f32; N]) -> Self {
        Self {
            constant: min,
            maximum: Some(max),
            points: Vec::new(),
        }
    }
    /// Follow a raw distribution reference to the authored constant or interpolation curve.
    pub(super) fn read(
        source: &FParticlePackage<'_>,
        tag: &FPropertyTag<'_>,
    ) -> Result<Self, String> {
        let raw = source
            .nested(tag)
            .map_err(|e| format!("Raw distribution {}: {e}", tag.name))?;
        let index = source
            .reference(&raw, "Distribution")
            .map_err(|e| format!("Distribution {}: {e}", tag.name))?;
        let (kind, fields) = source
            .fields(index)
            .map_err(|e| format!("Distribution object {index}: {e}"))?;
        match (N, kind) {
            (1, "DistributionFloatConstant") | (3, "DistributionVectorConstant") => {
                let values = fields
                    .iter()
                    .find(|v| v.name == "Constant")
                    .map(FInterpCurvePoint::channels)
                    .transpose()
                    .map_err(|e| format!("Constant {index}: {e}"))?
                    .unwrap_or([0.; N]);
                Ok(Self::constant(values))
            }
            (1, "DistributionFloatUniform") | (3, "DistributionVectorUniform") => {
                let bound = |key: &str| {
                    fields
                        .iter()
                        .find(|t| t.name == key)
                        .map(FInterpCurvePoint::channels)
                        .transpose()
                        .map(|v| v.unwrap_or([0.; N]))
                        .map_err(|e| format!("Uniform {key}: {e}"))
                };
                let mut result = Self::constant(bound("Min").map_err(|e| format!("Minimum: {e}"))?);
                result.maximum = Some(bound("Max").map_err(|e| format!("Maximum: {e}"))?);
                Ok(result)
            }
            (1, "DistributionFloatConstantCurve") | (3, "DistributionVectorConstantCurve") => {
                let curve = fields
                    .iter()
                    .find(|v| v.name == "ConstantCurve")
                    .ok_or("Missing ConstantCurve")?;
                let keys = source
                    .nested(curve)
                    .map_err(|e| format!("Curve {index}: {e}"))?;
                let points = keys
                    .iter()
                    .find(|v| v.name == "Points")
                    .ok_or("Missing curve points")?;
                let name = if N == 1 {
                    "InterpCurvePointFloat"
                } else {
                    "InterpCurvePointVector"
                };
                let mut result = Self::constant([0.; N]);
                for row in source
                    .rows(points, name)
                    .map_err(|e| format!("Distribution keys {index}: {e}"))?
                {
                    let point = FInterpCurvePoint::read(source, &row)
                        .map_err(|e| format!("Key in {index}: {e}"))?;
                    if result.points.last().is_some_and(|p| p.time > point.time) {
                        return Err(format!("Unordered curve {index}"));
                    }
                    result.points.push(point)
                }
                Ok(result)
            }
            _ => Err(format!(
                "Unsupported {kind} for {} ({N} channels)",
                tag.name
            )),
        }
    }
    /// Draw uniform channels at spawn time while preserving authored curve interpolation.
    pub(super) fn spawn(&self, time: f32, random: &mut impl FnMut() -> f32) -> [f32; N] {
        if let Some(max) = self.maximum {
            return std::array::from_fn(|i| {
                self.constant[i] + random() * (max[i] - self.constant[i])
            });
        }
        self.sample(time)
    }

    /// Distinguish a fixed spawn rate from a curve that starts at zero.
    pub(super) fn is_constant(&self, value: f32) -> bool {
        self.maximum.is_none() && self.points.is_empty() && self.constant == [value; N]
    }
    /// Sample with endpoint clamping and right-hand selection at duplicate keys.
    pub(super) fn sample(&self, time: f32) -> [f32; N] {
        if self.points.is_empty() {
            return self.constant;
        }
        let i = self.points.partition_point(|point| point.time <= time);
        if i == 0 {
            return self.points[0].value;
        }
        let key = &self.points[i - 1];
        self.points
            .get(i)
            .map_or(key.value, |next| key.segment(next, time))
    }
}
