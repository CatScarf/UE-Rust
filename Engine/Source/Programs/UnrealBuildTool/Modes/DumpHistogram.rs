use super::{Frame, Outcome, Surface};
use serde_json::{Value, json};
use std::{fs, path::Path};

struct Metering {
    range: [f64; 2],
    percentiles: [f64; 2],
    weights: [f32; 3],
    black_influence: f32,
    minimum: f64,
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
        let weights = match settings.get("LuminanceWeights") {
            Some(v) => serde_json::from_value::<[f32; 3]>(v.clone())
                .map_err(|e| format!("Decode luminance weights: {e}"))?,
            None => [1. / 3.; 3],
        };
        let black_influence = settings["BlackHistogramBucketInfluence"]
            .as_f64()
            .unwrap_or(0.) as f32;
        let minimum = settings["Luminance"][0].as_f64().unwrap_or(0.) / 0.18;
        if !(0.0..=1.).contains(&black_influence)
            || weights.iter().any(|&v| v < 0. || !v.is_finite())
        {
            return Err("Invalid exposure metering weights".into());
        }
        Ok(Some(Self {
            range,
            percentiles,
            weights,
            black_influence,
            minimum,
        }))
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
        let [low, high] = self.range.map(|v| v as f32);
        let scale = (high - low).recip();
        let bias = -low * scale;
        let floor = low.exp2();
        let inverse = exposure.recip();
        let [wr, wg, wb] = self.weights;
        let mut votes = [0_u64; 64];
        const PRECISION: f32 = 524_288.;
        for y in 0..h {
            for x in 0..w {
                let [r, g, b, _] = color
                    .sample(x, y, color.active)
                    .map_err(|e| format!("Read metering texel {x},{y}: {e}"))?;
                let l = (r * inverse) * wr + (g * inverse) * wg + (b * inverse) * wb;
                if !l.is_finite() {
                    return Err(format!("Non-finite metering input at {x},{y}"));
                }
                let p = 63. * (l.max(floor).log2() * scale + bias).clamp(0., 1.);
                let i = p as usize;
                let influence = if i == 0 { self.black_influence } else { 1. };
                votes[i] += ((1. - p.fract()) * influence * PRECISION) as u64;
                votes[(i + 1).min(63)] += (p.fract() * PRECISION) as u64;
            }
        }
        let normalization = 0.5 / (w as f32 * h as f32);
        Ok(Some(votes.map(|v| {
            let upper = (v >> 32) as f32 * 8192.;
            let lower = v as u32 as f32 / PRECISION;
            f64::from((upper + lower) * normalization)
        })))
    }

    /// Trim partially covered boundary bins and recover the geometric mean of retained samples.
    fn average(&self, weights: &[f64; 64]) -> Option<f64> {
        if (self.percentiles[1] - self.percentiles[0]).abs() < 0.0001 {
            return Some(1.);
        }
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
        if !mass.is_finite() {
            return None;
        }
        Some(if mass > 0. {
            (weighted / mass).exp2()
        } else {
            self.minimum
        })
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

/// Read the exposure history paired with these exact histogram bins.
fn history(frame: &Frame, name: &str) -> Outcome<Option<Vec<u8>>> {
    let Some((_, file, _)) = frame.locate(name) else {
        return Ok(None);
    };
    let path = frame.folder.join("Resources").join(file);
    fs::read(&path)
        .map(Some)
        .map_err(|e| format!("Load {}: {e}", path.display()))
}

/// Recover world time from the shader parameters, independent of the frame marker's CPU time.
fn controls(frame: &Frame) -> Outcome<Option<Value>> {
    let file = frame.folder.join("Base/Metering.json");
    if file.is_file() {
        let bytes = fs::read(&file).map_err(|e| format!("Load metering: {e}"))?;
        let settings: Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("Decode metering: {e}"))?;
        return Ok(settings["DeltaWorldTime"].as_f64().map(|_| settings));
    }
    let Some(pass) = frame.passes.iter().find(|p| {
        p["EventName"]
            .as_str()
            .is_some_and(|s| s.starts_with("HistogramEyeAdaptation"))
    }) else {
        return Ok(None);
    };
    if !frame.folder.join("StructuresMetadata").is_dir() {
        return Ok(None);
    }
    let f = super::parameters::eye_scalars(&frame.folder, pass)
        .map_err(|e| format!("Native exposure parameters: {e}"))?;
    if f.is_empty() {
        return Ok(None);
    }
    let field = |k: &str| f.get(k).cloned().unwrap_or(Value::Null);
    Ok(Some(json!({
        "DeltaWorldTime":field("DeltaWorldTime"),"Luminance":[field("MinAverageLuminance"),field("MaxAverageLuminance")],
        "AdaptationSpeed":[field("ExposureSpeedUp"),field("ExposureSpeedDown")],
        "Slopes":[field("ExponentialUpM"),field("ExponentialDownM")],
        "StartDistance":field("StartDistance"),"ForceTarget":field("ForceTarget")
    })))
}

/// Replay the exposure update separately from scene luminance and histogram construction.
fn replay_eye(frame: &Frame, label: &str) -> Outcome<Value> {
    let Some(params) = controls(frame).map_err(|e| format!("Read {label} controls: {e}"))? else {
        return Ok(Value::Null);
    };
    let Some(texture) =
        history(frame, "Histogram").map_err(|e| format!("Read {label} histogram: {e}"))?
    else {
        return Ok(Value::Null);
    };
    let Some(output) =
        history(frame, "EyeAdaptation").map_err(|e| format!("Read {label} eye buffer: {e}"))?
    else {
        return Ok(Value::Null);
    };
    let Some(raw) = texture.get(256..260) else {
        return Ok(Value::Null);
    };
    let previous = f32::from_le_bytes(raw.try_into().map_err(|_| "Invalid history word")?);
    let state = super::dump_gpu::FEyeAdaptationBuffer::read(&output)
        .map_err(|e| format!("Decode {label} eye buffer: {e}"))?;
    let dt = params["DeltaWorldTime"]
        .as_f64()
        .ok_or("Missing world time")? as f32;
    let (predicted, target) =
        predict_eye(&params, previous, dt, state.luminance, state.compensation)
            .map_err(|e| format!("Predict {label} exposure: {e}"))?;
    let residual = (predicted - state.exposure).abs();
    eprintln!(
        "Eye replay {label} dt={dt:.7} previous={previous:.7} predicted={predicted:.7} actual={:.7} error={residual:.8}",
        state.exposure
    );
    Ok(
        json!({"Controls":params,"Previous":previous,"AverageSceneLuminance":state.luminance,"Compensation":state.compensation,"Predicted":predicted,"Actual":state.exposure,"AbsoluteError":residual,"Target":state.target,"PredictedTarget":state.compensation/target.max(0.0001)}),
    )
}

/// Evaluate a single adaptation step with independently selectable inputs.
fn predict_eye(
    params: &Value,
    previous: f32,
    dt: f32,
    luminance: f32,
    compensation: f32,
) -> Outcome<(f32, f32)> {
    let [low, high] = serde_json::from_value::<[f32; 2]>(params["Luminance"].clone())
        .map_err(|e| format!("Luminance range: {e}"))?;
    if low > high || dt < 0. || !previous.is_finite() {
        return Err("Invalid exposure inputs".to_string());
    }
    let target = luminance.clamp(low, high) / 0.18;
    let mut adapted = target;
    if previous > 0.
        && low < high
        && target > 0.
        && compensation > 0.
        && params["ForceTarget"].as_f64().unwrap_or(0.) == 0.
    {
        let origin = (compensation / previous).log2();
        let error = target.log2() - origin;
        let index = usize::from(error <= 0.);
        let speed = params["AdaptationSpeed"][index]
            .as_f64()
            .ok_or("Missing exposure speed")? as f32;
        let distance = params["StartDistance"].as_f64().unwrap_or(1.5) as f32;
        if speed == 0. || error == 0. {
            adapted = origin.exp2().clamp(low / 0.18, high / 0.18);
        } else if speed > 0. {
            let delta = if error.abs() > distance {
                error.clamp(-speed * dt, speed * dt)
            } else {
                let slope = params["Slopes"][index].as_f64().map_or_else(
                    || {
                        let tick = 1. / 60.;
                        tick / ((distance / speed.max(0.001)) * (1. - (-speed * tick).exp2()))
                    },
                    |v| v as f32,
                );
                error * (1. - (-speed * dt).exp2()) * slope
            };
            adapted = (origin + delta).exp2().clamp(low / 0.18, high / 0.18);
        }
    }
    let predicted = compensation / adapted.max(0.0001);
    Ok((predicted, target))
}

/// Separate effects of the clock, history, metered scene and view settings in exposure stops.
fn compare_eye_inputs(reference: &Value, candidate: &Value) -> Outcome<Value> {
    if reference.is_null() || candidate.is_null() {
        return Ok(Value::Null);
    }
    let mut exposures = [0f64; 16];
    for (mask, out) in exposures.iter_mut().enumerate() {
        let select = |bit: usize| {
            if mask & bit == 0 {
                reference
            } else {
                candidate
            }
        };
        let value = |v: &Value, k: &str| {
            v[k].as_f64()
                .map(|x| x as f32)
                .ok_or_else(|| format!("Missing exposure replay input {k} in combination {mask}"))
        };
        let dt = value(&select(1)["Controls"], "DeltaWorldTime")?;
        let previous = value(select(2), "Previous")?;
        let luminance = value(select(4), "AverageSceneLuminance")?;
        let compensation = value(select(8), "Compensation")?;
        let (exposure, _) = predict_eye(
            &select(8)["Controls"],
            previous,
            dt,
            luminance,
            compensation,
        )
        .map_err(|e| format!("Replay exposure input combination {mask}: {e}"))?;
        if !exposure.is_finite() || exposure <= 0. {
            return Ok(Value::Null);
        }
        *out = f64::from(exposure);
    }
    // Average the marginal effect over all orders of replacing the four inputs.
    let mut stops = [0f64; 4];
    for (i, contribution) in stops.iter_mut().enumerate() {
        let bit = 1usize << i;
        for mask in 0usize..16 {
            if mask & bit != 0 {
                continue;
            }
            let orders = [6., 2., 2., 6.][mask.count_ones() as usize];
            *contribution += (exposures[mask | bit] / exposures[mask]).log2() * orders / 24.;
        }
    }
    let total = (exposures[15] / exposures[0]).log2();
    let residual = total - stops.iter().sum::<f64>();
    let [clock, history, scene, settings] = stops;
    eprintln!(
        "Exposure stops clock={clock:+.7} history={history:+.7} scene={scene:+.7} settings={settings:+.7} total={total:+.7}"
    );
    Ok(
        json!({"DeltaWorldTimeStops":clock,"PreviousExposureStops":history,"SceneLuminanceStops":scene,
        "SettingsStops":settings,"TotalStops":total,"ResidualStops":residual,
        "CandidateWithReferenceTiming":exposures[14],"CandidateWithReferenceTimingAndHistory":exposures[12],
        "InputBits":["DeltaWorldTime","Previous","AverageSceneLuminance","ControlsAndCompensation"],"Combinations":exposures}),
    )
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
        data["CandidateLuminanceWeights"] = json!(settings.weights);
        data["BlackHistogramBucketInfluence"] = json!(settings.black_influence);
        data["ReferenceReplay"] = settings
            .inspect("reference", left, &reference)
            .map_err(|e| format!("Analyze native histogram: {e}"))?;
        data["CandidateReplay"] = settings
            .inspect("candidate", right, &candidate)
            .map_err(|e| format!("Analyze candidate histogram: {e}"))?;
    }
    data["ReferenceEye"] =
        replay_eye(left, "reference").map_err(|e| format!("Reference exposure replay: {e}"))?;
    data["CandidateEye"] =
        replay_eye(right, "candidate").map_err(|e| format!("Candidate exposure replay: {e}"))?;
    data["EyeInputEffects"] = compare_eye_inputs(&data["ReferenceEye"], &data["CandidateEye"])
        .map_err(|e| format!("Compare exposure inputs: {e}"))?;
    if let Some(dir) = dir {
        let path = dir.join("Histogram.json");
        fs::write(&path, data.to_string()).map_err(|e| format!("Write {}: {e}", path.display()))?;
    }
    Ok(())
}
