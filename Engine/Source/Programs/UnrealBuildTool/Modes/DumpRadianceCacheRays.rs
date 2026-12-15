use super::{Outcome, Surface};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Default)]
pub(super) struct CacheRays {
    pub(super) refreshed: Vec<bool>,
    pub(super) depth: [Vec<u16>; 2],
    fields: BTreeMap<String, Vec<[[f32; 3]; 2]>>,
}

#[derive(Default)]
struct Error {
    count: usize,
    source: [f64; 3],
    target: [f64; 3],
    absolute: [f64; 3],
    squared: f64,
}

impl Error {
    /// Keep signed means and per-channel error in scene-referred units.
    fn add(&mut self, [a, b]: [[f32; 3]; 2]) {
        self.count += 1;
        for k in 0..3 {
            let delta = f64::from(b[k]) - f64::from(a[k]);
            self.source[k] += f64::from(a[k]);
            self.target[k] += f64::from(b[k]);
            self.absolute[k] += delta.abs();
            self.squared += delta * delta;
        }
    }

    /// Report the contribution relative to all directions in this atlas.
    fn report(&self, total: f64) -> Value {
        let n = self.count as f64;
        let sum = self.absolute.iter().sum::<f64>();
        json!({"Samples":self.count,"Reference":self.source.map(|x|x/n),"Candidate":self.target.map(|x|x/n),
            "ChannelMAE":self.absolute.map(|x|x/n),"MAE":sum/(3.*n),"RMSE":(self.squared/(3.*n)).sqrt(),
            "Share":if total>0.{sum/total}else{0.}})
    }
}

/// Preserve the no-hit sentinel before interpreting face and material flags.
fn kind(bits: u16) -> &'static str {
    match bits {
        65535 => "Sky",
        v if v & 1 != 0 => "TwoSided",
        v if v & 32768 != 0 => "Front",
        _ => "Back",
    }
}

impl CacheRays {
    /// Collect only aligned rows so full native allocations can be released immediately.
    pub(super) fn collect(&mut self, name: &str, a: &Surface, b: &Surface) -> Outcome<()> {
        if name == "DepthProbeAtlasTexture" {
            return Ok(());
        }
        let [w, h] = a.active;
        let mut values = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let mut pair = [[0.; 3]; 2];
                for (field, out) in [a, b].into_iter().zip(&mut pair) {
                    let scale = field
                        .pre_exposure
                        .ok_or("Missing cached lighting pre-exposure")?;
                    let sample = field
                        .sample(x, y, field.active)
                        .map_err(|e| format!("Sample {name} at {x},{y}: {e}"))?;
                    for (channel, value) in out.iter_mut().zip(sample) {
                        *channel = value / scale;
                        if !channel.is_finite() {
                            return Err(format!("Non-finite cache sample at {x},{y}"));
                        }
                    }
                }
                values.push(pair);
            }
        }
        self.fields.insert(name.to_owned(), values);
        Ok(())
    }

    /// Separate shading errors on corresponding rays from changes of visibility and history.
    fn analyze(&self, values: &[[[f32; 3]; 2]]) -> Outcome<Value> {
        let samples = self.refreshed.len() * 32 * 32;
        if values.len() != samples || self.depth.iter().any(|d| d.len() != samples) {
            return Err(format!(
                "Incomplete aligned probe set, expected {samples} directions"
            ));
        }
        let mut bins = BTreeMap::<(&str, &str, &str), Error>::new();
        let mut all = Error::default();
        for (i, &pair) in values.iter().enumerate() {
            let a = kind(self.depth[0][i]);
            let b = kind(self.depth[1][i]);
            let age = if self.refreshed[i / 1024] {
                "Refreshed"
            } else {
                "Retained"
            };
            all.add(pair);
            for key in [(a, b, age), (a, b, "All"), ("All", "All", age)] {
                bins.entry(key).or_default().add(pair);
            }
        }
        let total = all.absolute.iter().sum();
        let mut result = json!({"Total":all.report(total)});
        for ((a, b, age), bin) in bins {
            result[age][format!("{a}To{b}")] = bin.report(total);
        }
        Ok(result)
    }

    /// Save the raw and spatially filtered budgets alongside the full-frame comparison.
    pub(super) fn save(&self, folder: &Path) -> Outcome<()> {
        if self.fields.is_empty() || self.depth[0].is_empty() {
            return Ok(());
        }
        let mut report = json!({});
        for (name, data) in &self.fields {
            let metrics = self
                .analyze(data)
                .map_err(|e| format!("Analyze {name}: {e}"))?;
            for key in ["SkyToSky", "FrontToFront", "BackToBack"] {
                let row = &metrics["All"][key];
                if let (Some(n), Some(mae), Some(share)) = (
                    row["Samples"].as_u64(),
                    row["MAE"].as_f64(),
                    row["Share"].as_f64(),
                ) {
                    eprintln!(
                        "{name} {key} rays={n} MAE={mae:.7} share={:.2}%",
                        share * 100.
                    );
                }
            }
            report[name] = metrics;
        }
        let bytes = serde_json::to_vec_pretty(&report)
            .map_err(|e| format!("Serialize ray classes: {e}"))?;
        std::fs::write(folder.join("RadianceCacheRays.json"), bytes)
            .map_err(|e| format!("Save ray classes: {e}"))
    }
}
