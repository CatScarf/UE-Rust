use crate::niagara_data_interface_curve_base::UNiagaraDataInterfaceCurveBase;
use crate::niagara_data_interface_vector_curve::FRichCurve;
use crate::vector_vm::FVectorVMExternalFunctionContext;
use crate::{FSystemAsset, Tag};
use ue_core::archive::FArchive;

pub(crate) struct FNiagaraDataInterfaceCurve {
    start: f32,
    inverse: f32,
    table: Vec<f32>,
}

impl FNiagaraDataInterfaceCurve {
    /// Resolve the data interface by compile name independent of export ordering.
    pub fn read(asset: &FSystemAsset, script: &[Tag<'_>], key: &str) -> Result<Self, String> {
        let rows = crate::rows(
            &asset.package,
            script,
            "CachedDefaultDataInterfaces",
            "NiagaraScriptDataInterfaceInfo",
        )
        .map_err(|e| format!("Script interfaces: {e}"))?;
        for row in rows {
            let name = crate::name(&asset.package, &row, "CompileName")
                .map_err(|e| format!("Curve binding: {e}"))?;
            if name != key {
                continue;
            }
            let index = crate::reference(&row, "DataInterface")
                .map_err(|e| format!("Curve reference: {e}"))?;
            let fields = asset
                .export(index, "NiagaraDataInterfaceCurve")
                .map_err(|e| format!("Curve {key}: {e}"))?;
            return Self::decode(&fields).map_err(|e| format!("Curve table {key}: {e}"));
        }
        Err(format!("Missing curve binding {key}"))
    }

    /// Decode finite shader samples and their authored time mapping.
    fn decode(fields: &[Tag<'_>]) -> Result<Self, String> {
        let scalar = |key: &str| -> Result<f32, String> {
            let bytes = crate::field(fields, key)
                .map_err(|e| format!("Curve property: {e}"))?
                .data;
            Ok(f32::from_le_bytes(
                bytes.try_into().map_err(|e| format!("Curve {key}: {e}"))?,
            ))
        };
        let start = scalar("LUTMinTime").map_err(|e| format!("Minimum: {e}"))?;
        let inverse = scalar("LUTInvTimeRange").map_err(|e| format!("Time scaling: {e}"))?;
        let mut ar = FArchive::new(
            crate::field(fields, "ShaderLUT")
                .map_err(|e| format!("Curve samples: {e}"))?
                .data,
        );
        let n = ar
            .count("samples")
            .map_err(|e| format!("Curve length: {e}"))?;
        if !(1..=65536).contains(&n) || !start.is_finite() || !inverse.is_finite() || inverse < 0. {
            return Err("Invalid curve domain".into());
        }
        let mut table = Vec::with_capacity(n);
        for i in 0..n {
            let x =
                f32::from_bits(ar.i32("sample").map_err(|e| format!("Sample {i}: {e}"))? as u32);
            if !x.is_finite() {
                return Err(format!("Nonfinite curve value {i}"));
            }
            table.push(x)
        }
        Ok(Self {
            start,
            inverse,
            table,
        })
    }

    /// Interpolate between neighboring samples using the source curve domain.
    pub fn sample(&self, time: f32) -> f32 {
        let last = self.table.len() - 1;
        let x = ((time - self.start) * self.inverse).clamp(0., 1.) * last as f32;
        let i = x as usize;
        self.table[i] + (self.table[(i + 1).min(last)] - self.table[i]) * x.fract()
    }
}

/// Niagara data interface sampling a single-channel float curve matching `UNiagaraDataInterfaceCurve`.
#[derive(Clone, Debug, PartialEq)]
pub struct UNiagaraDataInterfaceCurve {
    pub base: UNiagaraDataInterfaceCurveBase,
    pub curve: FRichCurve,
}

impl Default for UNiagaraDataInterfaceCurve {
    /// Construct the default single-channel Niagara curve interface.
    fn default() -> Self {
        let mut base = UNiagaraDataInterfaceCurveBase::new(1);
        base.exposed_name = "Float Curve".to_string();
        base.set_default_lut();
        Self {
            base,
            curve: FRichCurve::default(),
        }
    }
}

impl UNiagaraDataInterfaceCurve {
    /// Construct an empty float curve data interface.
    pub fn new() -> Self {
        Self::default()
    }

    /// Recompute LUT min/max/inverse time bounds from `curve` keys.
    pub fn update_time_ranges(&mut self) {
        if self.curve.get_num_keys() > 0 {
            let min_t = self.curve.get_first_key_time();
            let max_t = self.curve.get_last_key_time();
            let range = max_t - min_t;
            self.base.lut_min_time = min_t;
            self.base.lut_max_time = max_t;
            self.base.lut_inv_time_range = if range > 0.0 { 1.0 / range } else { 1.0 };
        } else {
            self.base.lut_min_time = 0.0;
            self.base.lut_max_time = 1.0;
            self.base.lut_inv_time_range = 1.0;
        }
    }

    /// Sample `num_entries` uniform points across the curve domain.
    pub fn build_lut(&self, num_entries: i32) -> Vec<f32> {
        let inv_factor = if num_entries > 1 {
            1.0 / (num_entries - 1) as f32
        } else {
            0.0
        };
        let mut output = Vec::with_capacity(num_entries.max(0) as usize);
        for i in 0..num_entries {
            let x = self.base.unnormalize_time(i as f32 * inv_factor);
            output.push(self.curve.eval(x));
        }
        output
    }

    /// Refresh time domain and optimize the shader LUT.
    pub fn update_lut(&mut self) {
        self.update_time_ranges();
        let curve = self.curve.clone();
        let min_t = self.base.lut_min_time;
        let inv_range = self.base.lut_inv_time_range;
        self.base.update_lut(|num_entries| {
            let inv_factor = if num_entries > 1 {
                1.0 / (num_entries - 1) as f32
            } else {
                0.0
            };
            (0..num_entries)
                .map(|i| curve.eval((i as f32 * inv_factor / inv_range) + min_t))
                .collect()
        });
    }

    /// Evaluate the curve at `x` using either the shader LUT or direct key evaluation.
    pub fn sample_curve_internal(&self, x: f32) -> f32 {
        if !self.base.b_use_lut || self.base.shader_lut.is_empty() {
            return self.curve.eval(x);
        }
        let max_index = self.base.lut_num_samples_minus_one;
        let remapped = (self.base.normalize_time(x) * max_index).clamp(0.0, max_index);
        let prev_entry = remapped.trunc();
        let next_entry = if prev_entry < max_index {
            prev_entry + 1.0
        } else {
            prev_entry
        };
        let interp = remapped - prev_entry;
        let a = self
            .base
            .shader_lut
            .get(prev_entry as usize)
            .copied()
            .unwrap_or(0.0);
        let b = self
            .base
            .shader_lut
            .get(next_entry as usize)
            .copied()
            .unwrap_or(a);
        a + (b - a) * interp
    }

    /// Copy curve keys and LUT state into `destination`.
    pub fn copy_to(&self, destination: &mut UNiagaraDataInterfaceCurve) {
        destination.base = self.base.clone();
        destination.curve = self.curve.clone();
        destination.update_lut();
    }

    /// Compare two float curve interfaces for structural equality.
    pub fn equals(&self, other: &UNiagaraDataInterfaceCurve) -> bool {
        self == other
    }

    /// Execute `SampleCurve` across all active VectorVM instances.
    pub fn sample_curve(&self, context: &mut FVectorVMExternalFunctionContext) {
        let x_param = context.get_next_register();
        let out_value = context.get_next_register();
        for instance in 0..context.get_num_instances() {
            out_value.set_f32(
                instance,
                self.sample_curve_internal(x_param.get_f32(instance)),
            );
        }
    }
}
