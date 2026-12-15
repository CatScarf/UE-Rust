use super::{Frame, Outcome, Surface};
use serde_json::{Value, json};
use std::{fs, path::Path};

struct Metering {
    range: [f64; 2],
    percentiles: [f64; 2],
    weights: [f32; 3],
    black_influence: f32,
    minimum: f64,
    scale: f32,
    bias: f32,
    floor: f32,
}

impl Metering {
    /// Read independent settings for each scene histogram.
    fn load(frame: &Frame) -> Outcome<Option<Self>> {
        let Some(settings) =
            controls(frame).map_err(|e| format!("Read histogram controls: {e}"))?
        else {
            return Ok(None);
        };
        if settings["LogRange"].is_null() || settings["Percentiles"].is_null() {
            return Ok(None);
        }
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
        let scale = settings["HistogramScale"]
            .as_f64()
            .map(|v| v as f32)
            .unwrap_or_else(|| (range[1] as f32 - range[0] as f32).recip());
        let bias = settings["HistogramBias"]
            .as_f64()
            .map_or(-range[0] as f32 * scale, |v| v as f32);
        let floor = settings["LuminanceMin"]
            .as_f64()
            .map_or_else(|| (range[0] as f32).exp2(), |v| v as f32);
        if !scale.is_finite()
            || scale <= 0.
            || !bias.is_finite()
            || !floor.is_finite()
            || floor <= 0.
        {
            return Err("Invalid histogram mapping".into());
        }
        Ok(Some(Self {
            scale,
            bias,
            floor,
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
        let (scale, bias, floor) = (self.scale, self.bias, self.floor);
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
        let normalization = (w as f32).recip() * (h as f32).recip();
        Ok(Some(votes.map(|v| {
            f64::from(unpack_scatter(v) * 0.5 * normalization)
        })))
    }

    /// Trim partially covered boundary bins and recover the geometric mean of retained samples.
    fn average(&self, weights: &[f64; 64]) -> Option<f64> {
        if (self.percentiles[1] - self.percentiles[0]).abs() < 0.0001 {
            return Some(1.);
        }
        let prefix = inclusive_histogram(weights);
        let [low, high] = self.percentiles.map(|p| p as f32 * prefix[63]);
        let mut mass = 0_f64;
        let mut weighted = 0_f64;
        for (lane, (&end, &weight)) in prefix.iter().zip(weights).enumerate() {
            let left = (end - low).clamp(0., weight as f32);
            let portion = (high - end + left).clamp(0., left);
            let log = (lane as f32 / 63. - self.bias) / self.scale;
            weighted += f64::from(log * portion);
            mass += f64::from(portion);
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

/// Convert an atomic counter pair in the same order as the histogram converter.
fn unpack_scatter(counter: u64) -> f32 {
    let low = counter as u32 as f32 * (1. / 524288.);
    let high = (counter >> 32) as f32 * 8192.;
    high + low
}

/// Check the conversion pass independently from both half-resolution scene colors and adaptation.
fn inspect_scatter(frame: &Frame, bins: &[f64; 64]) -> Outcome<Value> {
    let Some(bytes) = history(frame, "Histogram.Scatter32")
        .map_err(|e| format!("Load histogram carry words: {e}"))?
    else {
        return Ok(Value::Null);
    };
    let Some(scene) = frame
        .surface("PostProcessing.SceneColor.HalfRes")
        .map_err(|e| format!("Read histogram extent: {e}"))?
    else {
        return Ok(Value::Null);
    };
    let [width, height] = scene.active;
    if width == 0 || height == 0 || bytes.len() != 64 * 8 {
        return Err(format!(
            "Invalid atomic inputs {width}x{height}, {} bytes",
            bytes.len()
        ));
    }
    let scale = (width as f32).recip() * (height as f32).recip();
    let mut max_gap = 0_f64;
    let mut sum_gap = 0_f64;
    let mut peak_bin = 0;
    let mut carries = 0;
    let mut exact = 0;
    for (i, (raw, expected)) in bytes.as_chunks::<8>().0.iter().zip(bins).enumerate() {
        let counter = u64::from_le_bytes(*raw);
        carries += counter >> 32;
        let actual = unpack_scatter(counter) * 0.5 * scale;
        let delta = (f64::from(actual) - expected).abs();
        if delta == 0. {
            exact += 1;
        }
        if delta > max_gap {
            peak_bin = i;
            max_gap = delta;
        }
        sum_gap += delta;
    }
    Ok(
        json!({"CarryCount":carries,"ExactBins":exact,"PeakBin":peak_bin,"Maximum":max_gap,"MAE":sum_gap/64.}),
    )
}

/// Reproduce the six inclusive scan stages using f32 addition at each dependency.
fn inclusive_histogram(weights: &[f64; 64]) -> [f32; 64] {
    let mut prefix = weights.map(|v| v as f32);
    for stage in 0..6 {
        let width = 1usize << stage;
        for lane in 0..32 {
            let base = (lane / width) * width * 2;
            let left = base + width - 1;
            let right = base + width + lane % width;
            prefix[right] += prefix[left];
        }
    }
    prefix
}

/// Sample a captured R16F correction curve at the metered EV100 for this frame.
fn inspect_curve(
    frame: &Frame,
    params: &Value,
    state: &super::dump_gpu::FEyeAdaptationBuffer,
) -> Outcome<Value> {
    let Some(settings) = params["ExposureCompensationSettings"].as_f64() else {
        return Ok(Value::Null);
    };
    let Some(multiplier) = params["ExposureCompensationCurve"].as_f64() else {
        return Ok(Value::Null);
    };
    let mut correction = 1_f32;
    let mut location = None;
    if let Some(table) = frame
        .surface("ExposureCompensationCurveLUT")
        .map_err(|e| format!("Read compensation LUT: {e}"))?
    {
        let [width, height] = table.active;
        if width == 0 || height != 1 {
            return Err(format!("Unexpected compensation LUT {width}x{height}"));
        }
        let [scale, bias] = serde_json::from_value::<[f32; 2]>(
            params["EV100ToExposureCompensationCurveLUTScaleBias"].clone(),
        )
        .map_err(|e| format!("Read EV100 transform: {e}"))?;
        let limit = params["LuminanceMax"]
            .as_f64()
            .ok_or("Missing compensation white point")? as f32;
        if limit <= 0. {
            return Err(format!("Invalid compensation white point {limit}"));
        }
        let ev = ((state.luminance / 0.18) / limit).log2();
        let address = ((ev * scale + bias) * width as f32 - 0.5).clamp(0., (width - 1) as f32);
        let x = address as usize;
        let read = |index| {
            table
                .sample(index, 0, table.active)
                .map(|c| c[0])
                .map_err(|e| format!("Sample exposure curve {index}: {e}"))
        };
        let a = read(x)?;
        let b = read((x + 1).min(width - 1))?;
        correction = a + (b - a) * address.fract();
        location = Some(address);
    }
    let combined = settings as f32 * multiplier as f32 * correction;
    Ok(
        json!({"SamplePosition":location,"CurveMultiplier":correction,"Predicted":combined,
        "AbsoluteError":(combined-state.compensation).abs()}),
    )
}

/// Normalize the mounted shader parameter names without borrowing values from the other frame.
fn native_metering(frame: &Frame) -> Outcome<Option<Value>> {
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
    let fields = super::parameters::eye_scalars(&frame.folder, pass)
        .map_err(|e| format!("Read native adaptation constants: {e}"))?;
    if fields.is_empty() {
        return Ok(None);
    }
    let field = |name: &str| fields.get(name).cloned().unwrap_or(Value::Null);
    let mut data = json!({
        "DeltaWorldTime":field("DeltaWorldTime"),
        "Luminance":[field("MinAverageLuminance"),field("MaxAverageLuminance")],
        "Percentiles":[field("ExposureLowPercent"),field("ExposureHighPercent")],
        "AdaptationSpeed":[field("ExposureSpeedUp"),field("ExposureSpeedDown")],
        "Slopes":[field("ExponentialUpM"),field("ExponentialDownM")],
        "StartDistance":field("StartDistance"),"ForceTarget":field("ForceTarget"),
        "BlackHistogramBucketInfluence":field("BlackHistogramBucketInfluence"),
        "LuminanceWeights":field("LuminanceWeights"),
        "LuminanceMin":field("LuminanceMin"),"LuminanceMax":field("LuminanceMax"),
        "ExposureCompensationSettings":field("ExposureCompensationSettings"),
        "ExposureCompensationCurve":field("ExposureCompensationCurve"),
        "EV100ToExposureCompensationCurveLUTScaleBias":field("EV100ToExposureCompensationCurveLUTScaleBias"),
        "HistogramScale":field("HistogramScale"),"HistogramBias":field("HistogramBias")
    });
    if let (Some(scale), Some(bias)) = (
        data["HistogramScale"].as_f64(),
        data["HistogramBias"].as_f64(),
    ) {
        if scale <= 0. {
            return Err(format!("Invalid histogram scale {scale}"));
        }
        data["LogRange"] = json!([-bias / scale, (1. - bias) / scale]);
    }
    Ok(Some(data))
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
    native_metering(frame).map_err(|e| format!("Read RDG controls: {e}"))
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
    let curve = inspect_curve(frame, &params, &state)
        .map_err(|e| format!("Inspect {label} compensation: {e}"))?;
    eprintln!(
        "Eye replay {label} dt={dt:.7} previous={previous:.7} predicted={predicted:.7} actual={:.7} error={residual:.8}",
        state.exposure
    );
    Ok(
        json!({"CurveReplay":curve,"Controls":params,"Previous":previous,"AverageSceneLuminance":state.luminance,"Compensation":state.compensation,"Predicted":predicted,"Actual":state.exposure,"AbsoluteError":residual,"Target":state.target,"PredictedTarget":state.compensation/target.max(0.0001)}),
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
    data["ReferenceScatter"] = inspect_scatter(left, &reference)
        .map_err(|e| format!("Check reference histogram conversion: {e}"))?;
    data["CandidateScatter"] = inspect_scatter(right, &candidate)
        .map_err(|e| format!("Check candidate histogram conversion: {e}"))?;
    if let Some(settings) =
        Metering::load(left).map_err(|e| format!("Read reference metering: {e}"))?
    {
        data["ReferenceLogRange"] = json!(settings.range);
        data["ReferencePercentiles"] = json!(settings.percentiles);
        data["ReferenceLuminanceWeights"] = json!(settings.weights);
        data["ReferenceReplay"] = settings
            .inspect("reference", left, &reference)
            .map_err(|e| format!("Analyze native histogram: {e}"))?;
    }
    if let Some(settings) =
        Metering::load(right).map_err(|e| format!("Read replay settings: {e}"))?
    {
        data["CandidateLogRange"] = json!(settings.range);
        data["CandidatePercentiles"] = json!(settings.percentiles);
        data["CandidateLuminanceWeights"] = json!(settings.weights);
        data["BlackHistogramBucketInfluence"] = json!(settings.black_influence);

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
