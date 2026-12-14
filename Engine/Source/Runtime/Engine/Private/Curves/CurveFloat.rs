use core_uobject::{frame::FGeneratedClassData, property::FPropertyTag};
use ue_core::archive::FArchive;

#[derive(Clone, Debug)]
struct FRichCurveKey {
    interpolation: u8,
    time: f32,
    value: f32,
    arrive: f32,
    leave: f32,
}

#[derive(Clone, Debug)]
pub struct UCurveFloat {
    keys: Vec<FRichCurveKey>,
}

impl FRichCurveKey {
    /// Read a packed rich curve key without using host struct padding.
    fn read(data: &[u8]) -> Result<Self, String> {
        let [mode, _, weight, rest @ ..] = data else {
            return Err("Truncated key header".into());
        };
        if *mode > 2 || *weight != 0 {
            return Err(format!(
                "Unsupported interpolation {mode} or tangent weight {weight}"
            ));
        }
        let ([time, value, arrive, _, leave, _], []) = rest.as_chunks::<4>() else {
            return Err("Invalid rich curve key width".into());
        };
        let key = Self {
            interpolation: *mode,
            time: f32::from_le_bytes(*time),
            value: f32::from_le_bytes(*value),
            arrive: f32::from_le_bytes(*arrive),
            leave: f32::from_le_bytes(*leave),
        };
        if ![key.time, key.value, key.arrive, key.leave]
            .iter()
            .all(|n| n.is_finite())
        {
            return Err("Non-finite curve data".into());
        }
        Ok(key)
    }

    /// Evaluate constant, linear and cubic segments in seconds.
    fn segment(&self, right: &Self, time: f32) -> f32 {
        let dt = right.time - self.time;
        let alpha = (time - self.time) / dt;
        match self.interpolation {
            0 => self.value + (right.value - self.value) * alpha,
            1 => self.value,
            _ => {
                let inverse = 1. - alpha;
                let left_control = self.value + self.leave * dt / 3.;
                let right_control = right.value - right.arrive * dt / 3.;
                self.value * inverse * inverse * inverse
                    + 3. * alpha * inverse * (left_control * inverse + right_control * alpha)
                    + right.value * alpha * alpha * alpha
            }
        }
    }
}

impl UCurveFloat {
    /// Read the inline key array of a configured runtime float curve.
    pub fn from_config(raw: &str) -> Result<Option<Self>, String> {
        use ue_core::config::FConfigStruct;
        let curve = FConfigStruct::parse(raw).map_err(|e| format!("Float curve: {e}"))?;
        if curve.member("ExternalCurve").is_some_and(|v| v != "None") {
            return Err("External curve needs an asset resolver".into());
        }
        let Some(data) = curve.member("EditorCurveData") else {
            return Ok(None);
        };
        let record = FConfigStruct::parse(data).map_err(|e| format!("Curve data: {e}"))?;
        for mode in ["PreInfinityExtrap", "PostInfinityExtrap"] {
            if let Some(value) = record.member(mode)
                && value != "RCCE_Constant"
            {
                return Err(format!("Unsupported {mode} {value}"));
            }
        }
        let Some(rows) = record.member("Keys") else {
            return Ok(None);
        };
        let mut keys = Vec::new();
        for row in FConfigStruct::array(rows).map_err(|e| format!("Curve keys: {e}"))? {
            let interpolation = match row.member("InterpMode") {
                None | Some("RCIM_Linear") => 0,
                Some("RCIM_Constant") => 1,
                Some("RCIM_Cubic") => 2,
                Some(mode) => return Err(format!("Unknown key interpolation {mode}")),
            };
            let time = row
                .scalar("Time", 0.)
                .map_err(|e| format!("Curve time: {e}"))?;
            if keys.last().is_some_and(|k: &FRichCurveKey| k.time >= time) {
                return Err(format!("Out of order curve time {time}"));
            }
            keys.push(FRichCurveKey {
                time,
                interpolation,
                value: row
                    .scalar("Value", 0.)
                    .map_err(|e| format!("Curve value: {e}"))?,
                arrive: row
                    .scalar("ArriveTangent", 0.)
                    .map_err(|e| format!("Curve arrival: {e}"))?,
                leave: row
                    .scalar("LeaveTangent", 0.)
                    .map_err(|e| format!("Curve departure: {e}"))?,
            });
        }
        Ok((!keys.is_empty()).then_some(Self { keys }))
    }

    /// Resolve an embedded CurveFloat subobject owned by a generated class.
    pub fn load(class: &FGeneratedClassData, name: &str) -> Result<Self, String> {
        let package = &class.package;
        let export = package
            .exports
            .iter()
            .find(|item| item.name == name && package.object(item.class) == Ok("CurveFloat"))
            .ok_or_else(|| format!("Missing curve {name} in {}", class.package_name))?;
        let tags = FPropertyTag::read(&class.bytes, package, export)
            .map_err(|e| format!("Curve {name}: {e}"))?;
        let curve = tags
            .iter()
            .find(|t| t.name == "FloatCurve")
            .ok_or("Missing FloatCurve")?;
        Self::rich(class, name, curve).map_err(|e| format!("Float curve {name}: {e}"))
    }

    /// Decode a rich curve shared by scalar, vector and color timeline assets.
    fn rich(
        class: &FGeneratedClassData,
        name: &str,
        curve: &FPropertyTag<'_>,
    ) -> Result<Self, String> {
        let package = &class.package;
        let fields = FPropertyTag::fields(
            &mut FArchive::new(curve.data),
            &package.names,
            package.summary.property_version(),
        )
        .map_err(|e| format!("Rich curve {name}: {e}"))?;
        let keys = fields
            .iter()
            .find(|t| t.name == "Keys")
            .ok_or("Missing curve keys")?;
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
        if !tail.is_empty() || count != rows.len() || count == 0 {
            return Err(format!("Unexpected {name} key storage for {count} keys"));
        }
        let mut keys = Vec::with_capacity(count);
        for (i, row) in rows.iter().enumerate() {
            let key = FRichCurveKey::read(row).map_err(|e| format!("Key {i} of {name}: {e}"))?;
            if keys
                .last()
                .is_some_and(|prev: &FRichCurveKey| prev.time >= key.time)
            {
                return Err(format!("Invalid time at key {i}"));
            }
            keys.push(key);
        }
        Ok(Self { keys })
    }

    /// Preserve serialized channel indices, including omitted channels on sparse vector curves.
    pub(crate) fn channels<const N: usize>(
        class: &FGeneratedClassData,
        name: &str,
        kind: &str,
    ) -> Result<[Option<Self>; N], String> {
        let pkg = &class.package;
        let row = pkg
            .exports
            .iter()
            .find(|e| e.name == name && pkg.object(e.class) == Ok(kind))
            .ok_or_else(|| format!("Missing {kind} {name}"))?;
        let tags = FPropertyTag::read(&class.bytes, pkg, row)
            .map_err(|e| format!("Curve channels {name}: {e}"))?;
        let mut channels = std::array::from_fn(|_| None);
        for tag in tags.iter().filter(|t| t.name == "FloatCurves") {
            let slot = channels
                .get_mut(tag.index)
                .ok_or_else(|| format!("Invalid {kind} channel {}", tag.index))?;
            if slot.is_some() {
                return Err(format!("Duplicate {kind} channel {}", tag.index));
            }
            *slot = Some(
                Self::rich(class, name, tag)
                    .map_err(|e| format!("{kind} channel {}: {e}", tag.index))?,
            );
        }
        Ok(channels)
    }

    /// Return the last key time for timelines using last-key playback length.
    pub fn end(&self) -> f32 {
        self.keys[self.keys.len() - 1].time
    }

    /// Sample between neighboring keys and hold the endpoints outside the range.
    pub fn eval(&self, time: f32) -> f32 {
        let index = self.keys.partition_point(|key| key.time <= time);
        if index == 0 {
            return self.keys[0].value;
        }
        let left = &self.keys[index - 1];
        match self.keys.get(index) {
            Some(right) => left.segment(right, time),
            None => left.value,
        }
    }
}
