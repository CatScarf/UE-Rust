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
