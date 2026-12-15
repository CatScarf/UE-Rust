use super::{Frame, Outcome, Surface};
use serde_json::{Value, json};
use std::{fs, path::Path};

struct Metering {
    range: [f64; 2],
    percentiles: [f64; 2],
}

impl Metering {
    /// Read the candidate's constants once to isolate input changes from settings differences.
    fn load(frame: &Frame) -> Outcome<Option<Self>> {
        let path = frame.folder.join("Base/Metering.json");
        let data = match fs::read(&path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Read {}: {e}", path.display())),
        };
        let settings: Value =
            serde_json::from_slice(&data).map_err(|e| format!("Parse {}: {e}", path.display()))?;
        let pair = |key: &str| {
            serde_json::from_value::<[f64; 2]>(settings[key].clone())
                .map_err(|e| format!("Invalid metering parameter {key}: {e}"))
        };
        let range = pair("LogRange").map_err(|e| format!("Read logarithmic range: {e}"))?;
        let percentiles = pair("Percentiles").map_err(|e| format!("Read metering limits: {e}"))?;
        if range[0] >= range[1]
            || percentiles[0] < 0.
            || percentiles[1] > 1.
            || percentiles[0] > percentiles[1]
        {
            return Err("Invalid histogram constants".into());
        }
        Ok(Some(Self { range, percentiles }))
    }

    /// Rebuild the scene histogram from an unpadded half-resolution view before percentile clipping.
    fn replay(&self, frame: &Frame) -> Outcome<Option<[f64; 64]>> {
        let Some(color) = frame
            .surface("PostProcessing.SceneColor.HalfRes")
            .map_err(|e| format!("Sample half-resolution scene: {e}"))?
        else {
            return Ok(None);
        };
        let Some(exposure) = color.pre_exposure.filter(|e| *e > 0.) else {
            return Ok(None);
        };
        let [w, h] = color.active;
        let [low, high] = self.range;
        let mut weights = [0.; 64];
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, _] = color
                    .sample(x, y, color.active)
                    .map_err(|e| format!("Read metering texel {x},{y}: {e}"))?;
                let l = f64::from((r + g + b) / (3. * exposure));
                if !l.is_finite() {
                    return Err(format!("Non-finite metering input at {x},{y}"));
                }
                if l <= 0. {
                    continue;
                }
                let p = 63. * ((l.log2() - low) / (high - low)).clamp(0., 1.);
                let i = p.floor() as usize;
                if i != 0 {
                    weights[i] += 1. - p.fract();
                }
                weights[(i + 1).min(63)] += p.fract();
            }
        }
        Ok(Some(weights.map(|v| v * 0.5 / (w * h) as f64)))
    }

    /// Trim partially covered boundary bins and recover the geometric mean of retained samples.
    fn average(&self, weights: &[f64; 64]) -> Option<f64> {
        let sum = weights.iter().sum::<f64>();
        let [low, high] = self.percentiles.map(|v| v * sum);
        let mut cursor = 0.;
        let mut weighted = 0.;
        let mut mass = 0.;
        for (i, &w) in weights.iter().enumerate() {
            let next = cursor + w;
            let retained = (next.min(high) - cursor.max(low)).max(0.);
            let log = self.range[0] + (self.range[1] - self.range[0]) * i as f64 / 63.;
            weighted += retained * log;
            mass += retained;
            cursor = next;
        }
        (mass > 0.).then(|| (weighted / mass).exp2())
    }

    /// Distinguish errors in the source image from histogram accumulation and percentile reduction.
    fn inspect(&self, label: &str, frame: &Frame, actual: &[f64; 64]) -> Outcome<Value> {
        let Some(predicted) = self
            .replay(frame)
            .map_err(|e| format!("Replay {label}: {e}"))?
        else {
            return Ok(Value::Null);
        };
        let error = predicted
            .iter()
            .zip(actual)
            .map(|(a, b)| (a - b).abs())
            .sum::<f64>()
            / 64.;
        let measured = self.average(actual);
        let expected = self.average(&predicted);
        eprintln!(
            "Histogram {label} replay_MAE={error:.9} average_from_bins={measured:?} average_from_scene={expected:?}"
        );
        Ok(
            json!({"ReplayMAE":error,"AverageFromBins":measured,"AverageFromScene":expected,"ReplayedBins":predicted.to_vec()}),
        )
    }
}

/// Extract the 64 counts independently of the native histogram's four-channel packing.
fn bins(texture: &Surface) -> Outcome<[f64; 64]> {
    if texture.active != [64, 1] {
        return Err(format!("Unexpected histogram extent {:?}", texture.active));
    }
    let mut weights = [0.; 64];
    for (i, w) in weights.iter_mut().enumerate() {
        let value = texture
            .sample(i, 0, [64, 1])
            .map_err(|e| format!("Read histogram bin {i}: {e}"))?[0];
        if !value.is_finite() || value < 0. {
            return Err(format!("Invalid histogram weight {value} at {i}"));
        }
        *w = f64::from(value);
    }
    Ok(weights)
}

/// Compare absolute metering coverage and the shape of the two normalized distributions.
pub(super) fn compare(
    left: &Frame,
    right: &Frame,
    a: &Surface,
    b: &Surface,
    dir: Option<&Path>,
) -> Outcome<()> {
    let reference = bins(a).map_err(|e| format!("Reference bins: {e}"))?;
    let candidate = bins(b).map_err(|e| format!("Candidate bins: {e}"))?;
    let totals = [reference.iter().sum::<f64>(), candidate.iter().sum::<f64>()];
    let mut data = json!({"Reference":reference.to_vec(),"Candidate":candidate.to_vec(),"MeteredCoverage":totals.map(|v|2.*v)});
    if totals.iter().all(|v| *v > 0.) {
        let mut gap = 0.;
        let mut distance = 0.;
        let mut peak = 0_f64;
        for i in 0..64 {
            gap += candidate[i] / totals[1] - reference[i] / totals[0];
            distance += gap.abs();
            peak = peak.max(gap.abs());
        }
        data["MaxCDFGap"] = json!(peak);
        data["WassersteinBins"] = json!(distance);
        eprintln!("Histogram max_CDF_gap={peak:.7} Wasserstein_bins={distance:.7}");
    }
    if let Some(settings) =
        Metering::load(right).map_err(|e| format!("Read replay settings: {e}"))?
    {
        data["CandidateLogRange"] = json!(settings.range);
        data["CandidatePercentiles"] = json!(settings.percentiles);
        data["ReferenceReplay"] = settings
            .inspect("reference", left, &reference)
            .map_err(|e| format!("Analyze native histogram: {e}"))?;
        data["CandidateReplay"] = settings
            .inspect("candidate", right, &candidate)
            .map_err(|e| format!("Analyze candidate histogram: {e}"))?;
    }
    if let Some(dir) = dir {
        let path = dir.join("Histogram.json");
        fs::write(&path, data.to_string()).map_err(|e| format!("Write {}: {e}", path.display()))?;
    }
    Ok(())
}
