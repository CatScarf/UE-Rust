use crate::{
    curve_evaluation,
    real_curve::{ERichCurveExtrapolation, FRealCurve},
};
use core_uobject::{package::FPackage, property::FPropertyTag};
use ue_core::{archive::FArchive, config::FConfigStruct};

#[derive(Clone, Debug)]
pub struct FRichCurveKey {
    pub interpolation: u8,
    pub time: f32,
    pub value: f32,
    pub arrive: f32,
    pub leave: f32,
    pub arrive_weight: Option<f32>,
    pub leave_weight: Option<f32>,
}

impl FRichCurveKey {
    /// Read a packed rich curve key without using host struct padding.
    fn read(data: &[u8]) -> Result<Self, String> {
        let [mode, _, weight, rest @ ..] = data else {
            return Err("Truncated key header".into());
        };
        if *mode > 2 || *weight > 3 {
            return Err(format!(
                "Unsupported interpolation {mode} or tangent weight {weight}"
            ));
        }
        let ([time, value, arrive, incoming, leave, outgoing], []) = rest.as_chunks::<4>() else {
            return Err("Invalid rich curve key width".into());
        };
        let key = Self {
            arrive_weight: (weight & 1 != 0).then(|| f32::from_le_bytes(*incoming)),
            leave_weight: (weight & 2 != 0).then(|| f32::from_le_bytes(*outgoing)),
            interpolation: *mode,
            time: f32::from_le_bytes(*time),
            value: f32::from_le_bytes(*value),
            arrive: f32::from_le_bytes(*arrive),
            leave: f32::from_le_bytes(*leave),
        };
        if ![key.time, key.value, key.arrive, key.leave]
            .into_iter()
            .chain(key.arrive_weight)
            .chain(key.leave_weight)
            .all(|n| n.is_finite())
        {
            return Err("Non-finite curve data".into());
        }
        Ok(key)
    }

    /// Decode optional weighted tangents from an exported key record.
    fn configured(row: &FConfigStruct<'_>) -> Result<Self, String> {
        let weight = match row.member("TangentWeightMode") {
            None | Some("RCTWM_WeightedNone") => 0,
            Some("RCTWM_WeightedArrive") => 1,
            Some("RCTWM_WeightedLeave") => 2,
            Some("RCTWM_WeightedBoth") => 3,
            Some(mode) => return Err(format!("Unknown tangent weight mode {mode}")),
        };
        let scalar = |field: &str| {
            row.scalar(field, 0.)
                .map_err(|e| format!("Read curve key {field}: {e}"))
        };
        let interpolation = match row.member("InterpMode") {
            None | Some("RCIM_Linear") => 0,
            Some("RCIM_Constant") => 1,
            Some("RCIM_Cubic") => 2,
            Some(mode) => return Err(format!("Unknown key interpolation {mode}")),
        };
        Ok(Self {
            interpolation,
            time: scalar("Time")?,
            value: scalar("Value")?,
            arrive: scalar("ArriveTangent")?,
            leave: scalar("LeaveTangent")?,
            arrive_weight: (weight & 1 != 0)
                .then(|| scalar("ArriveTangentWeight"))
                .transpose()?,
            leave_weight: (weight & 2 != 0)
                .then(|| scalar("LeaveTangentWeight"))
                .transpose()?,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct FRichCurve {
    keys: Vec<FRichCurveKey>,
    pre: ERichCurveExtrapolation,
    post: ERichCurveExtrapolation,
    default_value: Option<f32>,
}

impl FRichCurve {
    /// Deserialize an inline editor rich curve with independently configured boundary modes.
    pub(crate) fn configured(record: &FConfigStruct<'_>) -> Result<Option<Self>, String> {
        let mode = |key: &str| {
            record
                .member(key)
                .map(ERichCurveExtrapolation::parse)
                .transpose()
                .map(|v| v.unwrap_or_default())
                .map_err(|e| format!("Read {key}: {e}"))
        };
        let value = record
            .scalar("DefaultValue", f32::MAX)
            .map_err(|e| format!("Read curve default: {e}"))?;
        let mut result = Self {
            pre: mode("PreInfinityExtrap")?,
            post: mode("PostInfinityExtrap")?,
            default_value: (value != f32::MAX).then_some(value),
            ..Self::default()
        };
        if let Some(rows) = record.member("Keys") {
            for row in FConfigStruct::array(rows).map_err(|e| format!("Curve keys: {e}"))? {
                let key = FRichCurveKey::configured(&row)
                    .map_err(|e| format!("Key {}: {e}", result.keys.len()))?;
                result
                    .append(key)
                    .map_err(|e| format!("Add curve key: {e}"))?;
            }
        }
        Ok((!result.keys.is_empty() || result.default_value.is_some()).then_some(result))
    }

    /// Reject ambiguous ordering when decoding serialized curve keys.
    fn append(&mut self, key: FRichCurveKey) -> Result<(), String> {
        if self.keys.last().is_some_and(|prior| prior.time >= key.time) {
            return Err(format!("Out of order key at {}", key.time));
        }
        self.keys.push(key);
        Ok(())
    }

    /// Read both compact and name-based enum encodings.
    fn boundary(package: &FPackage, bytes: &[u8]) -> Result<ERichCurveExtrapolation, String> {
        if let [value] = bytes {
            return ERichCurveExtrapolation::from_byte(*value)
                .map_err(|e| format!("Curve boundary: {e}"));
        }
        let mut input = FArchive::new(bytes);
        let value = package
            .names
            .resolve(&mut input)
            .map_err(|e| format!("Curve boundary enum: {e}"))?;
        ERichCurveExtrapolation::parse(&value).map_err(|e| format!("Resolve extrapolation: {e}"))
    }

    /// Decode the native rich curve fields without relying on in-memory key alignment.
    pub(crate) fn read(
        package: &FPackage,
        name: &str,
        curve: &FPropertyTag<'_>,
    ) -> Result<Self, String> {
        let fields = FPropertyTag::fields(
            &mut FArchive::new(curve.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Rich curve {name}: {e}"))?;
        let mut result = Self::default();
        for tag in &fields {
            match tag.name.as_str() {
                "PreInfinityExtrap" => {
                    result.pre = Self::boundary(package, tag.data)
                        .map_err(|e| format!("Pre-infinity of {name}: {e}"))?
                }
                "PostInfinityExtrap" => {
                    result.post = Self::boundary(package, tag.data)
                        .map_err(|e| format!("Post-infinity of {name}: {e}"))?
                }
                "DefaultValue" => {
                    let value = f32::from_le_bytes(
                        tag.data
                            .try_into()
                            .map_err(|_| format!("Invalid default for {name}"))?,
                    );
                    if !value.is_finite() {
                        return Err(format!("Non-finite default for {name}"));
                    }
                    result.default_value = (value != f32::MAX).then_some(value);
                }
                "Keys" => result
                    .read_keys(package, name, tag)
                    .map_err(|e| format!("Decode {name}: {e}"))?,
                _ => {}
            }
        }
        Ok(result)
    }

    /// Validate the array tag and consume exactly one serialized record per key.
    fn read_keys(
        &mut self,
        package: &FPackage,
        name: &str,
        keys: &FPropertyTag<'_>,
    ) -> Result<(), String> {
        let mut ar = FArchive::new(keys.data);
        let count = ar
            .count("keys")
            .map_err(|e| format!("Curve key count: {e}"))?;
        let version = package.summary.property_version();
        if (500..1012).contains(&version) {
            let (tag, _) = FPropertyTag::legacy(&mut ar, &package.names, version)
                .map_err(|e| format!("Curve key array: {e}"))?
                .ok_or("Missing key array tag")?;
            if tag.types.get(1).is_none_or(|s| s != "RichCurveKey") {
                return Err("Invalid curve key array type".into());
            }
        }
        let (rows, tail) = keys.data[ar.position..].as_chunks::<27>();
        if !tail.is_empty() || count != rows.len() {
            return Err(format!("Unexpected {name} key storage for {count} keys"));
        }
        self.keys.reserve(count);
        for (i, row) in rows.iter().enumerate() {
            let key = FRichCurveKey::read(row).map_err(|e| format!("Key {i} of {name}: {e}"))?;
            self.append(key)
                .map_err(|e| format!("Key {i} in {name}: {e}"))?;
        }
        Ok(())
    }

    /// Fold periodic boundary modes and return the vertical offset for cumulative cycles.
    fn remap_time_value(
        &self,
        time: f32,
        first: &FRichCurveKey,
        last: &FRichCurveKey,
    ) -> (f32, f32) {
        let (mode, change) = if time <= first.time {
            (self.pre, first.value - last.value)
        } else if time >= last.time {
            (self.post, last.value - first.value)
        } else {
            return (time, 0.);
        };
        if matches!(
            mode,
            ERichCurveExtrapolation::Constant | ERichCurveExtrapolation::Linear
        ) {
            return (time, 0.);
        }
        let (mapped, cycles) = FRealCurve::cycle_time(first.time, last.time, time);
        match mode {
            ERichCurveExtrapolation::CycleWithOffset => (mapped, change * cycles as f32),
            ERichCurveExtrapolation::Oscillate if cycles % 2 == 1 => {
                (first.time + (last.time - mapped), 0.)
            }
            _ => (mapped, 0.),
        }
    }

    /// Extend the endpoint by its nearest chord when linear extrapolation is active.
    fn outside(
        mode: ERichCurveExtrapolation,
        a: &FRichCurveKey,
        b: &FRichCurveKey,
        time: f32,
    ) -> f32 {
        let span = b.time - a.time;
        if mode == ERichCurveExtrapolation::Linear && span.abs() > 1e-8 {
            let slope = (b.value - a.value) / span;
            slope * (time - a.time) + a.value
        } else {
            a.value
        }
    }

    /// Resolve the segment following an exact interior key and evaluate the remapped time.
    pub fn eval(&self, time: f32, fallback: f32) -> f32 {
        let keys = &self.keys;
        let Some(first) = keys.first() else {
            return self.default_value.unwrap_or(fallback);
        };
        let end = keys.len() - 1;
        if end == 0 {
            return first.value;
        }
        let last = &keys[end];
        let (at, offset) = self.remap_time_value(time, first, last);
        let value = if at < first.time {
            Self::outside(self.pre, first, &keys[1], at)
        } else if at <= last.time {
            let right = 1 + keys[1..end].partition_point(|key| key.time <= at);
            curve_evaluation::eval_for_two_keys(&keys[right - 1], &keys[right], at)
        } else {
            Self::outside(self.post, last, &keys[end - 1], at)
        };
        value + offset
    }

    /// Return the time of the last keyed sample for timeline playback.
    pub fn end(&self) -> f32 {
        self.keys.last().map_or(0., |key| key.time)
    }
}
