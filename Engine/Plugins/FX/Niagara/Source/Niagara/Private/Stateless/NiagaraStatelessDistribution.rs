use super::{FSystemAsset, Tag};
use ue_core::archive::FArchive;

#[derive(Clone, Copy)]
pub(super) struct Range<const N: usize> {
    pub min: [f32; N],
    pub max: [f32; N],
    uniform: bool,
}

impl<const N: usize> Range<N> {
    /// Construct the inherited native value for a distribution without serialized overrides.
    pub fn constant(value: [f32; N]) -> Self {
        Self {
            min: value,
            max: value,
            uniform: true,
        }
    }

    /// Evaluate correlated uniform ranges or independent channels from the same random vector.
    pub fn sample(self, random: [f32; 4]) -> [f32; N] {
        std::array::from_fn(|i| {
            self.min[i] + (self.max[i] - self.min[i]) * random[if self.uniform { 0 } else { i }]
        })
    }
}

/// Decode a fixed number of finite Niagara distribution components.
fn values<const N: usize>(ar: &mut FArchive<'_>) -> Result<[f32; N], String> {
    let mut result = [0.; N];
    for v in &mut result {
        *v = f32::from_bits(
            ar.i32("component")
                .map_err(|e| format!("Distribution component: {e}"))? as u32,
        );
        if !v.is_finite() {
            return Err("Nonfinite distribution".into());
        }
    }
    Ok(result)
}

/// Read an optional scalar field using the native class default.
pub(super) fn scalar(tags: &[Tag<'_>], key: &str, default: f32) -> Result<f32, String> {
    let Some(t) = tags.iter().find(|t| t.name == key) else {
        return Ok(default);
    };
    values::<1>(&mut FArchive::new(t.data))
        .map(|v| v[0])
        .map_err(|e| format!("Scalar {key}: {e}"))
}

impl FSystemAsset<'_> {
    /// Merge serialized range endpoints with inherited values and editor channel data.
    pub(super) fn distribution<const N: usize>(
        &self,
        tags: &[Tag<'_>],
        key: &str,
        default: [f32; N],
    ) -> Result<Range<N>, String> {
        let mut r = Range::constant(default);
        if !tags.iter().any(|t| t.name == key) {
            return Ok(r);
        }
        let fields =
            crate::nested(&self.package, tags, key).map_err(|e| format!("Range {key}: {e}"))?;
        if fields.iter().any(|t| t.name == "Mode") {
            let mode = crate::name(&self.package, &fields, "Mode")
                .map_err(|e| format!("Range mode: {e}"))?;
            match mode.rsplit("::").next() {
                Some("UniformConstant" | "UniformRange") => {}
                Some("NonUniformConstant" | "NonUniformRange") => r.uniform = false,
                _ => return Err(format!("Unsupported {key} distribution {mode}")),
            }
        }
        if let Some(t) = fields
            .iter()
            .find(|t| t.name == "ChannelConstantsAndRanges")
        {
            let mut ar = FArchive::new(t.data);
            let count = ar
                .count("channels")
                .map_err(|e| format!("{key} channel count: {e}"))?;
            if count == 1 || count == 2 && r.uniform {
                r.min = [values::<1>(&mut ar).map_err(|e| format!("{key} lower: {e}"))?[0]; N];
                r.max = if count == 1 {
                    r.min
                } else {
                    [values::<1>(&mut ar).map_err(|e| format!("{key} upper: {e}"))?[0]; N]
                };
            } else if count == N || count == 2 * N {
                r.min = values(&mut ar).map_err(|e| format!("{key} min: {e}"))?;
                r.max = if count == N {
                    r.min
                } else {
                    values(&mut ar).map_err(|e| format!("{key} max: {e}"))?
                };
            } else if count != 0 {
                return Err(format!("Invalid {key} channel count {count}"));
            }
        }
        for (name, dst) in [("Min", &mut r.min), ("Max", &mut r.max)] {
            if let Some(t) = fields.iter().find(|t| t.name == name) {
                *dst =
                    values(&mut FArchive::new(t.data)).map_err(|e| format!("{key}.{name}: {e}"))?;
            }
        }
        Ok(r)
    }

    /// Load the baked distribution lookup table instead of rebuilding editor curve tangents.
    pub(super) fn curve<const N: usize>(
        &self,
        fields: &[Tag<'_>],
        key: &str,
    ) -> Result<Vec<[f32; N]>, String> {
        let row =
            crate::nested(&self.package, fields, key).map_err(|e| format!("Curve {key}: {e}"))?;
        let t = crate::field(&row, "Values").map_err(|e| format!("Curve values: {e}"))?;
        let mut ar = FArchive::new(t.data);
        let n = ar
            .count("samples")
            .map_err(|e| format!("Curve length: {e}"))?;
        if n == 0 || n > t.data.len() / (4 * N) {
            return Err(format!("Invalid {key} LUT length {n}"));
        }
        (0..n)
            .map(|i| values(&mut ar).map_err(|e| format!("{key}[{i}]: {e}")))
            .collect()
    }
}

/// Linearly interpolate adjacent normalized lookup samples.
pub(super) fn lookup<const N: usize>(curve: &[[f32; N]], time: f32) -> [f32; N] {
    let x = time.clamp(0., 1.) * (curve.len() - 1) as f32;
    let i = x as usize;
    let a = curve[i];
    let b = curve.get(i + 1).copied().unwrap_or(a);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * x.fract())
}
