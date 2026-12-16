use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Per-view constants consumed by atomic metering and the temporal exposure update.
pub struct FMeteringParameters {
    pub log_range: [f32; 2],
    pub luminance: [f32; 2],
    pub percentiles: [f32; 2],
    pub weights: [f32; 3],
    pub black_influence: f32,
    pub speed: [f32; 2],
    pub start_distance: f32,
    pub slopes: [f32; 2],
    pub delta: f32,
    pub force_target: bool,
    pub compensation_settings: f32,
    pub compensation_transform: Option<(f32, [f32; 2])>,
}

/// Changes in the displayed viewport, in eight-bit channel units.
#[derive(Clone, Copy, Debug, Default)]
pub struct FFrameDelta {
    pub mae: f64,
    pub rmse: f64,
    pub drift: [f64; 3],
}

impl FFrameDelta {
    /// Compare packed presentation pixels while excluding alpha and editor chrome.
    fn measure(a: &[[u8; 4]], b: &[[u8; 4]]) -> Self {
        let mut absolute = 0u64;
        let mut squared = 0u64;
        let mut bias = [0i64; 3];
        for (previous, current) in a.iter().zip(b) {
            for (i, total) in bias.iter_mut().enumerate() {
                let delta = i64::from(current[2 - i]) - i64::from(previous[2 - i]);
                *total += delta;
                absolute += delta.unsigned_abs();
                squared += (delta * delta) as u64;
            }
        }
        let pixels = a.len() as f64;
        Self {
            mae: absolute as f64 / (3. * pixels),
            rmse: (squared as f64 / (3. * pixels)).sqrt(),
            drift: bias.map(|sum| sum as f64 / pixels),
        }
    }

    /// Require both local stability and bounded channel drift.
    fn check(self, limits: [f64; 3]) -> Result<(), String> {
        if self.mae > limits[0]
            || self.rmse > limits[1]
            || self.drift.iter().any(|v| v.abs() > limits[2])
        {
            return Err(format!("Unsettled viewport {self:?}, limits {limits:?}"));
        }
        Ok(())
    }
}

/// Reduced history statistics read after a presentation fence without exporting a frame.
#[derive(Default, Debug, Clone)]
pub struct FTemporalHistorySample {
    pages: std::sync::Arc<[u8]>,
    planes: [Option<FHistoryPlane>; 7],
}

#[derive(Clone, Copy, Debug)]
struct FHistoryPlane {
    extent: [u32; 2],
    values: [f64; 4],
}

impl FTemporalHistorySample {
    const NAMES: [&'static str; 7] = [
        "Lumen.SceneIndirectLighting",
        "Lumen.Radiosity.NumFramesAccumulatedAtlas",
        "Lumen.RadianceCache.FinalRadianceAtlas",
        "GatherHistory",
        "ReflectionTemporal",
        "EyeAdaptationBuffer",
        "SceneColor",
    ];

    /// Limit the preflight to persistent producers and the integrated scene.
    pub fn requires(name: &str) -> bool {
        Self::NAMES.contains(&name)
    }

    /// Accumulate positive packed atlas values without including row padding.
    fn packed(bytes: &[u8], count: usize) -> Result<[f64; 4], String> {
        let (words, tail) = bytes.as_chunks::<4>();
        if !tail.is_empty() || words.len() != count {
            return Err("Invalid packed atlas length".into());
        }
        let mut sums = [0.; 4];
        for &bytes in words {
            let word = u32::from_le_bytes(bytes);
            if word == 0 {
                continue;
            }
            let channels = [
                ((word & 2047) << 4) as u16,
                (((word >> 11) & 2047) << 4) as u16,
                ((word >> 22) << 5) as u16,
            ];
            for (sum, channel) in sums.iter_mut().zip(channels) {
                *sum += f64::from(half(channel))
            }
            sums[3] += 1.;
        }
        Ok(sums)
    }

    /// Read the stored floating point channels in a temporal history row.
    fn color(row: &[u8]) -> [f64; 3] {
        std::array::from_fn(|i| f64::from(half(u16::from_le_bytes([row[i * 2], row[i * 2 + 1]]))))
    }

    /// Keep age separate from radiance so stable brightness cannot mask a history reset.
    fn history(name: &str, bytes: &[u8], count: usize) -> Result<[f64; 4], String> {
        let stride = match name {
            "GatherHistory" => 32,
            "ReflectionTemporal" => 16,
            _ => 8,
        };
        let size = count
            .checked_mul(stride)
            .ok_or("History byte count overflow")?;
        let records = bytes
            .get(..size)
            .ok_or_else(|| format!("Missing {name} records"))?;
        let mut sums = [0.; 4];
        for record in records.chunks_exact(stride) {
            let age = match stride {
                32 => f64::from(record[14]),
                16 => f64::from(half(u16::from_le_bytes([record[6], record[7]]))),
                _ => 1.,
            };
            if stride == 16 && age <= 0. {
                continue;
            }
            for (sum, c) in sums.iter_mut().zip(Self::color(record)) {
                *sum += c;
            }
            sums[3] += age;
        }
        Ok(sums)
    }

    /// Validate producer formats before interpreting a staging allocation.
    pub fn record(
        &mut self,
        name: &str,
        format: &str,
        extent: [u32; 2],
        bytes: &[u8],
    ) -> Result<(), String> {
        let index = Self::NAMES
            .iter()
            .position(|&n| n == name)
            .ok_or_else(|| format!("Unknown history {name}"))?;
        let count = (extent[0] as usize)
            .checked_mul(extent[1] as usize)
            .filter(|&n| n != 0)
            .ok_or_else(|| format!("Empty or overflowing history {extent:?}"))?;
        let mut values = match (name, format) {
            (
                "Lumen.SceneIndirectLighting" | "Lumen.RadianceCache.FinalRadianceAtlas",
                "PF_FloatR11G11B10",
            ) => Self::packed(bytes, count).map_err(|e| format!("Reduce {name}: {e}"))?,
            ("Lumen.Radiosity.NumFramesAccumulatedAtlas", "PF_G8") if bytes.len() == count => {
                let sum = bytes.iter().map(|&n| u64::from(n)).sum::<u64>();
                [
                    sum as f64,
                    bytes.iter().filter(|&&n| n != 0).count() as f64,
                    0.,
                    0.,
                ]
            }
            ("EyeAdaptationBuffer", "EyeHistory") => {
                let [current, target, luminance] = bytes
                    .get(40..52)
                    .and_then(|row| row.as_chunks::<4>().0.first_chunk::<3>())
                    .ok_or("Missing exposure ring")?
                    .map(f32::from_le_bytes);
                if current <= 0. || target <= 0. {
                    return Err("Uninitialized eye adaptation".into());
                }
                [current, target, luminance, 0.].map(|x| f64::from(x) * count as f64)
            }
            ("GatherHistory", "GatherHistory")
            | ("ReflectionTemporal", "ReflectionHistory")
            | ("SceneColor", "PF_FloatRGBA") => {
                Self::history(name, bytes, count).map_err(|e| format!("Reduce {name}: {e}"))?
            }
            _ => {
                return Err(format!(
                    "Unexpected history layout {name} {format} {extent:?}"
                ));
            }
        };
        for v in &mut values {
            *v /= count as f64;
            if !v.is_finite() {
                return Err(format!("Non-finite history {name}"));
            }
        }
        if self.planes[index]
            .replace(FHistoryPlane { extent, values })
            .is_some()
        {
            return Err(format!("Ambiguous history output {name}"));
        }
        Ok(())
    }

    /// Freeze the virtual-to-physical map independently from lighting age.
    pub fn record_pages(&mut self, table: &[u8]) -> Result<(), String> {
        if table.is_empty() || !table.len().is_multiple_of(8) || table.iter().all(|&byte| byte == 0)
        {
            return Err(format!(
                "Inactive surface cache page table ({} bytes)",
                table.len()
            ));
        }
        self.pages = table.into();
        Ok(())
    }

    /// Report the monitored mean channels without exposing resource contents.
    pub fn means(&self) -> impl Iterator<Item = (&'static str, [f64; 4])> + '_ {
        Self::NAMES
            .into_iter()
            .zip(self.planes)
            .filter_map(|(name, plane)| plane.map(|p| (name, p.values)))
    }

    /// Require initialized resources and a consistent viewport throughout the sampling window.
    fn validate(&self) -> Result<(), String> {
        if self.pages.is_empty() {
            return Err("No resident surface cache pages".into());
        }
        for (name, plane) in Self::NAMES.into_iter().zip(&self.planes) {
            let plane = plane.ok_or_else(|| format!("Missing temporal producer {name}"))?;
            if plane.values.iter().all(|&v| v == 0.) {
                return Err(format!("No active history in {name}"));
            }
        }
        Ok(())
    }

    /// Compare like-for-like channel means relative to the earlier sample.
    pub fn check(&self, earlier: &Self, limit: f64) -> Result<f64, String> {
        if self.pages != earlier.pages {
            let changed = self
                .pages
                .as_chunks::<8>()
                .0
                .iter()
                .zip(earlier.pages.as_chunks::<8>().0)
                .filter(|(a, b)| a != b)
                .count();
            return Err(format!(
                "Unsettled surface cache mapping: {} -> {} entries, {changed} changed",
                earlier.pages.len() / 8,
                self.pages.len() / 8
            ));
        }
        self.validate()
            .map_err(|e| format!("Check history sample: {e}"))?;
        let mut peak = 0f64;
        for (index, name) in Self::NAMES.iter().enumerate() {
            let a = earlier.planes[index].ok_or_else(|| format!("Missing previous {name}"))?;
            let b = self.planes[index].ok_or_else(|| format!("Missing current {name}"))?;
            if a.extent != b.extent {
                return Err(format!("Changed history dimensions for {name}"));
            }
            for (lane, (before, now)) in a.values.into_iter().zip(b.values).enumerate() {
                if before == now {
                    continue;
                }
                let drift = ((now - before) / before).abs();
                if !drift.is_finite() || drift > limit {
                    return Err(format!(
                        "Unsettled {name}[{lane}] {before} -> {now}, drift {drift}, limit {limit}"
                    ));
                }
                peak = peak.max(drift);
            }
        }
        Ok(peak)
    }
}

/// Validate a terminal sequence of real presentations before starting a GPU capture.
pub struct FCaptureStability {
    frames: u64,
    history_limit: Option<f64>,
    initial_history: Option<FTemporalHistorySample>,
    last_history: Option<FTemporalHistorySample>,
    history_samples: u64,
    limits: [f64; 3],
    extent: Option<([u32; 2], [u32; 4])>,
    first: Vec<[u8; 4]>,
    previous: Vec<[u8; 4]>,
    scratch: Vec<[u8; 4]>,
    samples: u64,
}

impl FCaptureStability {
    /// Parse the preflight length and explicit MAE, RMS and per-channel drift budgets.
    pub fn parse(input: &str) -> Result<Self, String> {
        let fields: Vec<_> = input.split(',').collect();
        let [length, mae, rms, drift, extra @ ..] = fields.as_slice() else {
            return Err("Expected frames,mae,rmse,drift[,history] for GPU stability".into());
        };
        let history_limit = match extra {
            [] => None,
            [value] => {
                let limit = value
                    .parse::<f64>()
                    .map_err(|e| format!("Parse history drift budget: {e}"))?;
                if !limit.is_finite() || !(0.0..1.0).contains(&limit) {
                    return Err(format!("Invalid relative history drift {limit}"));
                }
                Some(limit)
            }
            _ => return Err("Too many GPU stability fields".into()),
        };
        let frames = length
            .parse::<u64>()
            .map_err(|e| format!("Parse stability window: {e}"))?;
        if frames < 2 {
            return Err("Stability needs two or more presentations".into());
        }
        let mut limits = [0.; 3];
        for (limit, raw) in limits.iter_mut().zip([mae, rms, drift]) {
            *limit = raw
                .parse::<f64>()
                .map_err(|e| format!("Parse stability limit {raw}: {e}"))?;
            if !limit.is_finite() || *limit < 0. {
                return Err(format!("Invalid stability limit {raw}"));
            }
        }
        Ok(Self {
            frames,
            limits,
            history_limit,
            initial_history: None,
            last_history: None,
            history_samples: 0,
            extent: None,
            first: Vec::new(),
            previous: Vec::new(),
            scratch: Vec::new(),
            samples: 0,
        })
    }

    /// Reserve a full validation window before the selected capture.
    pub fn first_frame(&self, target: u64) -> Result<u64, String> {
        target
            .checked_sub(self.frames)
            .filter(|&n| n > 0)
            .ok_or_else(|| {
                format!(
                    "Capture frame {target} must follow {} validation frames",
                    self.frames
                )
            })
    }

    /// Reject resized, truncated or empty readbacks before collecting a sample.
    fn crop(&mut self, bytes: &[u8], size: [u32; 2], rect: [u32; 4]) -> Result<(), String> {
        let [width, height] = size;
        let [x, y, w, h] = rect;
        if w == 0 || h == 0 || x > width || y > height || w > width - x || h > height - y {
            return Err(format!("Invalid presentation region {rect:?} in {size:?}"));
        }
        if self.extent.is_some_and(|prev| prev != (size, rect)) {
            return Err("Presentation region changed during GPU preflight".into());
        }
        let (pixels, tail) = bytes.as_chunks::<4>();
        if !tail.is_empty() || pixels.len() as u64 != u64::from(width) * u64::from(height) {
            return Err(format!(
                "Unexpected presentation buffer of {} bytes for {size:?}",
                bytes.len()
            ));
        }
        self.extent = Some((size, rect));
        self.scratch.clear();
        for row in pixels
            .chunks_exact(width as usize)
            .skip(y as usize)
            .take(h as usize)
        {
            self.scratch
                .extend_from_slice(&row[x as usize..(x + w) as usize]);
        }
        Ok(())
    }

    /// Check temporal noise between neighbors and progressive drift from the first sample.
    pub fn observe(
        &mut self,
        bytes: &[u8],
        size: [u32; 2],
        rect: [u32; 4],
    ) -> Result<Option<(FFrameDelta, FFrameDelta)>, String> {
        self.crop(bytes, size, rect)
            .map_err(|e| format!("Extract stability sample: {e}"))?;
        let measured = if self.samples == 0 {
            self.first.clone_from(&self.scratch);
            None
        } else {
            let step = FFrameDelta::measure(&self.previous, &self.scratch);
            let span = FFrameDelta::measure(&self.first, &self.scratch);
            step.check(self.limits)
                .map_err(|e| format!("Consecutive frames: {e}"))?;
            span.check(self.limits)
                .map_err(|e| format!("Since initial frame: {e}"))?;
            Some((step, span))
        };
        std::mem::swap(&mut self.previous, &mut self.scratch);
        self.samples += 1;
        Ok(measured)
    }

    /// Select internal history checks only for captures that explicitly request them.
    pub fn requires_history(&self) -> bool {
        self.history_limit.is_some()
    }

    /// Compare both adjacent samples and total drift before admitting another presentation.
    pub fn observe_history(&mut self, next: FTemporalHistorySample) -> Result<[f64; 2], String> {
        let limit = self.history_limit.ok_or("No relative history budget")?;
        if self.samples != self.history_samples {
            return Err("History and presentation windows are out of step".into());
        }
        next.validate()
            .map_err(|e| format!("Validate temporal producers: {e}"))?;
        let initial = self.initial_history.get_or_insert_with(|| next.clone());
        let span = next
            .check(initial, limit)
            .map_err(|e| format!("History since first frame: {e}"))?;
        let step = next
            .check(self.last_history.as_ref().unwrap_or(initial), limit)
            .map_err(|e| format!("Consecutive histories: {e}"))?;
        self.last_history = Some(next);
        self.history_samples += 1;
        Ok([step, span])
    }

    /// Do not accept a partial preflight after an interrupted render loop.
    pub fn ready(&self) -> bool {
        self.samples == self.frames
            && (!self.requires_history() || self.history_samples == self.frames)
    }
}

/// Time source for deterministic GPU captures, independent of renderer wall time.
pub struct FCaptureClock {
    times: Vec<f32>,
    fixed: Option<f32>,
}

impl FCaptureClock {
    /// Parse one fixed interval or a sequence of frame intervals in seconds.
    pub fn parse(raw: &str) -> Result<Self, String> {
        let mut steps = Vec::new();
        for (index, token) in raw.split(',').enumerate() {
            steps.push(
                token.trim().parse::<f32>().map_err(|e| {
                    format!("Invalid capture interval {} ({token}): {e}", index + 1)
                })?,
            );
        }
        let mut clock =
            Self::timeline(&steps).map_err(|e| format!("Build capture timeline: {e}"))?;
        if let [step] = steps.as_slice() {
            clock.fixed = Some(*step);
        }
        Ok(clock)
    }

    /// Reconstruct timestamps without injecting recorded exposure, luminance or scene resources.
    fn timeline(steps: &[f32]) -> Result<Self, String> {
        let mut times = vec![0.];
        let mut elapsed = 0f64;
        for (index, &step) in steps.iter().enumerate() {
            elapsed += f64::from(step);
            if !step.is_finite()
                || step <= 0.
                || elapsed > f64::from(f32::MAX)
                || (elapsed as f32) <= times[index]
            {
                return Err(format!(
                    "Capture interval {} must advance the finite view clock",
                    index + 1
                ));
            }
            times.push(elapsed as f32);
        }
        Ok(Self { times, fixed: None })
    }

    /// Accept only complete histories starting at camera initialization.
    pub fn from_history(bytes: &[u8]) -> Result<Self, String> {
        let records: Vec<Value> = serde_json::from_slice(bytes)
            .map_err(|e| format!("Parse GPU exposure timeline: {e}"))?;
        if records.is_empty() || records.len() > 32 {
            return Err(format!("Invalid GPU history length {}", records.len()));
        }
        let mut steps = Vec::with_capacity(records.len());
        for (i, sample) in records.iter().enumerate() {
            let step = sample["DeltaWorldTime"]
                .as_f64()
                .ok_or_else(|| format!("Missing DeltaWorldTime for frame {}", i + 1))?;
            if i == 0 {
                if step != 0. {
                    return Err("Truncated history lacks initial camera frame".into());
                }
            } else {
                steps.push(step as f32);
            }
        }
        Self::timeline(&steps).map_err(|e| format!("Restore GPU capture times: {e}"))
    }

    /// Return the required capture frame for an explicitly bounded timeline.
    pub fn frame_count(&self) -> Option<u64> {
        self.fixed.is_none().then_some(self.times.len() as u64)
    }

    /// Resolve the zero-based presentation time before submitting the view.
    pub fn time(&self, frame: u64) -> Result<f32, String> {
        if let Some(step) = self.fixed {
            let t = frame as f32 * step;
            if !t.is_finite() || (frame > 0 && t <= (frame - 1) as f32 * step) {
                return Err(format!(
                    "Capture clock cannot advance at frame index {frame}"
                ));
            }
            return Ok(t);
        }
        self.times
            .get(frame as usize)
            .copied()
            .ok_or_else(|| format!("Capture clock ended before frame index {frame}"))
    }
}

pub struct FPass {
    pub path: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub gpu_ms: f64,
}

impl FPass {
    /// Keep the hierarchy separate from the resource version identifiers.
    pub fn new(path: &str, inputs: &[&str]) -> Self {
        Self {
            path: path.into(),
            inputs: inputs.iter().map(|s| s.to_string()).collect(),
            outputs: Vec::new(),
            gpu_ms: 0.,
        }
    }
}

pub struct FResource {
    pub name: String,
    pub format: String,
    pub extent: [u32; 2],
    pub depth: u32,
    pub probe_width: Option<u32>,
    pub pass: usize,
}

impl FResource {
    /// Describe the producer's logical dimensions separately from allocation length.
    pub fn new(name: &str, format: &str, extent: [u32; 2]) -> Self {
        Self {
            name: name.into(),
            format: format.into(),
            extent,
            depth: 1,
            probe_width: None,
            pass: 0,
        }
    }
}

pub struct FCapture {
    root: PathBuf,
    descriptors: Vec<Value>,
    graph_passes: Vec<Value>,
}

/// Decode IEEE binary16 values including subnormal and special encodings.
fn half(word: u16) -> f32 {
    let sign = u32::from(word & 0x8000) << 16;
    let mantissa = u32::from(word & 1023);
    let exponent = u32::from(word >> 10) & 31;
    match exponent {
        0 => f32::from_bits(sign | 0x33800000) * mantissa as f32,
        31 => f32::from_bits(sign | 0x7f800000 | (mantissa << 13)),
        _ => f32::from_bits(sign | ((exponent + 112) << 23) | (mantissa << 13)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FEyeAdaptationBuffer {
    pub exposure: f32,
    pub target: f32,
    pub luminance: f32,
    pub compensation: f32,
    pub local_exposure: f32,
}

impl FEyeAdaptationBuffer {
    /// Decode the renderer's two structured float4 values without interpreting unused channels.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let raw = bytes.get(..32).ok_or_else(|| {
            format!(
                "Exposure history has {} bytes, expected two float4 records",
                bytes.len()
            )
        })?;
        let words = raw.as_chunks::<4>().0;
        let [exposure, target, luminance, compensation, local_exposure] =
            [0, 1, 2, 3, 4].map(|i| f32::from_le_bytes(words[i]));
        if ![exposure, target, luminance, compensation, local_exposure]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("Non-finite exposure history".into());
        }
        Ok(Self {
            exposure,
            target,
            luminance,
            compensation,
            local_exposure,
        })
    }
}

/// Return the byte stride for supported texture dump encodings.
pub fn stride(format: &str) -> Option<usize> {
    match format {
        "PF_R32G32B32A32_UINT" | "PF_A32B32G32R32F" | "ReflectionHistory" | "LightingPair" => {
            Some(16)
        }
        "PF_FloatRGBA" | "PF_G32R32F" | "ReflectionTrace" => Some(8),
        "PF_FloatRGB" | "PF_FloatR11G11B10" | "PF_R8G8B8A8" | "PF_B8G8R8A8" | "PF_A2B10G10R10"
        | "PF_G16R16F" | "PF_G16R16" | "PF_R16G16_UINT" | "PF_DepthStencil" | "PF_R32_FLOAT"
        | "PF_ShadowDepth" | "PF_R32_UINT" => Some(4),
        "PF_G16" | "PF_R16F" | "PF_R16_UINT" | "PF_R8G8" => Some(2),
        "PF_G8" | "PF_R8" => Some(1),
        _ => None,
    }
}

/// Decode one tightly packed pixel after validating its physical extent.
pub fn pixel(format: &str, b: &[u8]) -> Option<[f32; 4]> {
    let bytes = b.get(..stride(format)?)?;
    let u = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let h = |i: usize| half(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
    let f = |i: usize| f32::from_bits(u(i));
    let c = |i: usize| f32::from(bytes[i]) / 255.;
    Some(match format {
        "PF_R8G8B8A8" => [c(0), c(1), c(2), c(3)],
        "PF_B8G8R8A8" => [c(2), c(1), c(0), c(3)],
        "PF_FloatRGB" | "PF_FloatR11G11B10" => {
            let [r, g, b] = crate::FFloat3Packed(u(0)).rgb();
            [r, g, b, 1.]
        }
        "PF_A2B10G10R10" => {
            let v = u(0);
            let channel = |shift: u32| ((v >> shift) & 1023) as f32 / 1023.;
            [channel(0), channel(10), channel(20), (v >> 30) as f32 / 3.]
        }
        "PF_A32B32G32R32F" => [f(0), f(4), f(8), f(12)],
        "PF_FloatRGBA" | "ReflectionTrace" | "LightingPair" | "ReflectionHistory" => {
            [h(0), h(2), h(4), h(6)]
        }
        "PF_R16G16_UINT" => {
            let packed = u(0);
            [(packed & 65535) as f32, (packed >> 16) as f32, 0., 1.]
        }
        "PF_G16R16F" => [h(0), h(2), 0., 1.],
        "PF_G16R16" => {
            let packed = u(0);
            [
                (packed & 65535) as f32 / 65535.,
                (packed >> 16) as f32 / 65535.,
                0.,
                1.,
            ]
        }
        "PF_G32R32F" => [f(0), f(4), 0., 1.],
        "PF_R32_FLOAT" | "PF_DepthStencil" | "PF_ShadowDepth" => [f(0); 4],
        "PF_R32G32B32A32_UINT" => [0, 4, 8, 12].map(|offset| u(offset) as f32),
        "PF_R32_UINT" => [u(0) as f32; 4],
        "PF_R16_UINT" => [f32::from(u16::from_le_bytes([bytes[0], bytes[1]])); 4],
        "PF_R16F" => [h(0); 4],
        "PF_G16" => [f32::from(u16::from_le_bytes([bytes[0], bytes[1]])) / 65535.; 4],
        "PF_R8G8" => [c(0), c(1), 0., 1.],
        "PF_G8" | "PF_R8" => [c(0); 4],
        _ => return None,
    })
}

/// Write a PNG preview without applying any display transform to the raw binary.
pub fn preview(path: &Path, size: [u32; 2], rgb: &[u8]) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| format!("Create {}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), size[0], size[1]);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Preview header: {e}"))?;
    writer
        .write_image_data(rgb)
        .map_err(|e| format!("Preview pixels: {e}"))?;
    writer
        .finish()
        .map_err(|e| format!("Finish {}: {e}", path.display()))
}

/// Store concatenated JSON objects in the stream format consumed by DumpGPU.
fn stream(path: &Path, entries: &[Value]) -> Result<(), String> {
    let mut file = fs::File::create(path).map_err(|e| format!("Create {}: {e}", path.display()))?;
    for item in entries {
        serde_json::to_writer(&mut file, item)
            .map_err(|e| format!("Serialize {}: {e}", path.display()))?;
    }
    file.flush()
        .map_err(|e| format!("Flush {}: {e}", path.display()))
}

/// Use a local identifier rather than exposing host addresses in exported files.
fn pointer(index: usize) -> String {
    format!("{index:020x}")
}

/// A readback of one bounded dispatch batch, indexed in 32-bit words.
struct FCardDirectLightingReadback<'a> {
    bytes: &'a [u8],
    cards: usize,
    lights: usize,
    tiles: usize,
    traces: usize,
    per_card: usize,
    candidates: usize,
    compacted: usize,
    gather: usize,
    masks: usize,
    rays: usize,
}

impl<'a> FCardDirectLightingReadback<'a> {
    const HEADER: usize = 16;
    const BATCHABLE: usize = 3;
    const SAMPLES: usize = 8;
    const MASK_WORDS: usize = 16;

    /// Validate the allocation before resolving any shader-controlled byte offset.
    fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let header = bytes
            .get(..Self::HEADER * 4)
            .ok_or("Truncated direct lighting counters")?;
        let read = |word: usize| {
            let p = word * 4;
            u32::from_le_bytes([header[p], header[p + 1], header[p + 2], header[p + 3]]) as usize
        };
        let cards = read(14);
        let lights = read(15);
        let tiles = read(0);
        let traces = read(2);
        if cards == 0 || cards > 65535 / Self::SAMPLES || lights > 1 << 14 {
            return Err(format!(
                "Invalid card batch of {cards} cards and {lights} lights"
            ));
        }
        let capacity = cards * Self::SAMPLES;
        if tiles != read(1) || tiles > capacity || traces > tiles * 64 {
            return Err(format!(
                "Invalid tile counts {tiles}/{} with {traces} traces for {cards} cards",
                read(1)
            ));
        }
        let per_card = Self::HEADER + 12 * (lights + Self::BATCHABLE);
        let candidates = per_card + 2 * cards;
        let compacted = candidates + 2 * capacity;
        let gather = compacted + 2 * capacity;
        let masks = gather + 2 * capacity;
        let rays = masks + Self::MASK_WORDS * capacity;
        let required = 4 * (rays + traces);
        if bytes.len() < required {
            return Err(format!(
                "Direct lighting requires {required} bytes, got {}",
                bytes.len()
            ));
        }
        let batch = Self {
            bytes,
            cards,
            lights,
            tiles,
            traces,
            per_card,
            candidates,
            compacted,
            gather,
            masks,
            rays,
        };
        batch
            .check_dispatch()
            .map_err(|e| format!("Check dispatch dimensions: {e}"))?;
        batch
            .check_bins()
            .map_err(|e| format!("Check light prefixes: {e}"))?;
        batch
            .check_cards()
            .map_err(|e| format!("Check card tile stream: {e}"))?;
        batch
            .check_masks()
            .map_err(|e| format!("Check shadow queue: {e}"))?;
        Ok(batch)
    }

    /// Return a live word interval inside the validated batch allocation.
    fn range(&self, start: usize, count: usize) -> &'a [u8] {
        &self.bytes[4 * start..4 * (start + count)]
    }

    /// Decode one counter without requiring aligned GPU memory.
    fn word(&self, index: usize) -> u32 {
        let b = self.range(index, 1);
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    }

    /// Check the separate group, thread and ray dispatch shapes.
    fn check_dispatch(&self) -> Result<(), String> {
        let expected = [
            self.tiles,
            1,
            1,
            self.tiles.div_ceil(64),
            1,
            1,
            1,
            self.traces.div_ceil(64),
            1,
        ];
        for (i, n) in expected.into_iter().enumerate() {
            let value = self.word(4 + i);
            if value as usize != n {
                return Err(format!("Argument {i} is {value}, expected {n}"));
            }
        }
        Ok(())
    }

    /// Reconstruct the exclusive scan in standalone then batched light order.
    fn check_bins(&self) -> Result<(), String> {
        let mut offset = 0;
        let bins = self.lights + Self::BATCHABLE;
        for index in (Self::BATCHABLE..bins).chain(0..Self::BATCHABLE) {
            let row = Self::HEADER + 4 * index;
            let allocated = self.word(row) as usize;
            let written = self.word(row + 1) as usize;
            let first = self.word(row + 2) as usize;
            if allocated != written || first != offset || allocated > self.tiles - offset {
                return Err(format!(
                    "Light bin {index} has {written}/{allocated} tiles starting at {first}, expected {offset}"
                ));
            }
            offset += allocated;
        }
        if offset != self.tiles {
            return Err(format!(
                "Scanned {offset} light tiles, expected {}",
                self.tiles
            ));
        }
        Ok(())
    }

    /// Verify that every card rank has exactly one producer and a matching gather item.
    fn check_cards(&self) -> Result<(), String> {
        let mut live = vec![false; self.tiles];
        let mut total = 0;
        for card in 0..self.cards {
            let span = self.word(self.per_card + 2 * card);
            let count = (span >> 24) as usize;
            let first = (span & 0xffffff) as usize;
            if count > Self::SAMPLES || first + count > self.tiles {
                return Err(format!(
                    "Invalid card range {first}+{count} for tile {card}"
                ));
            }
            total += count;
        }
        if total != self.tiles {
            return Err(format!(
                "Card list has {total} entries for {} light tiles",
                self.tiles
            ));
        }
        for i in 0..self.tiles {
            let light = self.word(self.candidates + 2 * i);
            let item = self.word(self.candidates + 2 * i + 1);
            let card = (item & 0xffffff) as usize;
            let rank = ((item >> 24) & 63) as usize;
            if card >= self.cards || (light & 0x0fffffff) as usize >= self.lights {
                return Err(format!("Out-of-range light or card at candidate {i}"));
            }
            let span = self.word(self.per_card + 2 * card);
            if rank >= (span >> 24) as usize {
                return Err(format!("Candidate {i} exceeds tile {card} rank count"));
            }
            let slot = (span & 0xffffff) as usize + rank;
            if std::mem::replace(&mut live[slot], true) {
                return Err(format!("Duplicate producer at card {card}, rank {rank}"));
            }
            self.check_gather(light, slot)
                .map_err(|e| format!("Read candidate {i}: {e}"))?;
        }
        Ok(())
    }

    /// Cross-check compacted light identities against the receiver's shadow indirection.
    fn check_gather(&self, light: u32, slot: usize) -> Result<(), String> {
        let gathered = self.word(self.gather + 2 * slot);
        let mask = self.word(self.gather + 2 * slot + 1);
        if gathered != light & 0x7fffffff {
            return Err(format!("Wrong gathered light {gathered} in slot {slot}"));
        }
        if light >> 31 == 0 {
            if mask != u32::MAX {
                return Err(format!("Unshadowed light references mask {mask}"));
            }
        } else if mask as usize >= self.tiles
            || self.word(self.compacted + 2 * mask as usize) != gathered
        {
            return Err(format!("Mask {mask} does not reference light {gathered}"));
        }
        Ok(())
    }

    /// Require complete visibility for every texel after traversal, including reduced quads.
    fn check_masks(&self) -> Result<(), String> {
        let bytes = self.range(self.masks, self.tiles * Self::MASK_WORDS);
        if let Some(i) = bytes.iter().position(|value| value & 128 == 0) {
            return Err(format!(
                "Unresolved shadow at light tile {}, texel {}",
                i / 64,
                i % 64
            ));
        }
        for i in 0..self.traces {
            let trace = self.word(self.rays + i);
            if (trace & 0xffffff) as usize >= self.tiles || trace >> 30 > 1 {
                return Err(format!("Invalid trace {trace:#x} at index {i}"));
            }
        }
        Ok(())
    }

    /// Gather interleaved per-bin counters as a native contiguous buffer.
    fn column(&self, start: usize, stride: usize, count: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 * count);
        for i in 0..count {
            out.extend_from_slice(self.range(start + i * stride, 1));
        }
        out
    }
}

impl FCapture {
    /// Keep the pre-trace mask separate from visibility resolved by hardware traversal.
    fn write_card_attenuation(&mut self, resource: &FResource, data: &[u8]) -> Result<(), String> {
        let first = resource
            .name
            .strip_prefix("CardAttenuation")
            .ok_or("Missing mask batch")?
            .parse::<u32>()
            .map_err(|e| format!("Read mask batch: {e}"))?;
        let head = data
            .first_chunk::<64>()
            .ok_or("Missing attenuation counters")?;
        let words = head.as_chunks::<4>().0;
        let count = u32::from_le_bytes(words[0]) as usize;
        let cards = u32::from_le_bytes(words[14]) as usize;
        let lights = u32::from_le_bytes(words[15]) as usize;
        if cards > 65535 / 8 || count > cards * 8 || lights > 1 << 14 {
            return Err(format!(
                "Invalid attenuation counters: {count} tiles, {cards} cards, {lights} lights"
            ));
        }
        if count == 0 {
            return Ok(());
        }
        let offset = 8 * (8 + 6 * (lights + 3) + cards + 3 * cards * 8);
        let masks = data
            .get(offset..offset + 64 * count)
            .ok_or("Missing attenuation mask range")?;
        let mut label = String::from("Lumen.DirectLighting.AttenuationMaskTiles");
        if first != 0 {
            label.push_str(&format!(".Batch{first}"));
        }
        let mut plane = FResource::new(&label, "StructuredUint", [0, 0]);
        plane.pass = resource.pass;
        self.record(&plane, masks)
            .map_err(|e| format!("Record unresolved shadow mask: {e}"))
    }

    /// Expose each logical buffer at the event that produced its final contents.
    fn write_card_direct_lighting(
        &mut self,
        resource: &FResource,
        data: &[u8],
    ) -> Result<(), String> {
        let queue = FCardDirectLightingReadback::parse(data)
            .map_err(|e| format!("Decode {}: {e}", resource.name))?;
        let first = resource
            .name
            .strip_prefix("CardDirectLighting")
            .ok_or("Missing direct lighting batch identifier")?
            .parse::<u32>()
            .map_err(|e| format!("Decode batch offset: {e}"))?;
        let suffix = if first == 0 {
            String::new()
        } else {
            format!(".Batch{first}")
        };
        let start = resource
            .pass
            .checked_sub(8)
            .ok_or("Missing direct lighting producer events")?;
        let mut emit =
            |stage: usize, name: &str, format: &str, bytes: &[u8]| -> Result<(), String> {
                if bytes.is_empty() {
                    return Ok(());
                }
                let label = format!("Lumen.DirectLighting.{name}{suffix}");
                let mut plane = FResource::new(&label, format, [0, 0]);
                plane.pass = start + stage;
                self.record(&plane, bytes)
                    .map_err(|e| format!("Save {label}: {e}"))
            };
        let word = "StructuredUint";
        let pair = "StructuredUint2";
        let args = "ByteAddressBuffer";
        for (stage, name, format, offset, count) in [
            (1, "LightTileAllocator", word, 0, 1),
            (1, "LightTileAllocatorForPerCardTileDispatch", word, 1, 1),
            (1, "LightTiles", pair, queue.candidates, 2 * queue.tiles),
            (3, "DispatchLightTilesIndirectArgs", args, 4, 6),
            (
                4,
                "CompactedLightTiles",
                pair,
                queue.compacted,
                2 * queue.tiles,
            ),
            (
                4,
                "LightTilesPerCardTile",
                pair,
                queue.gather,
                2 * queue.tiles,
            ),
            (5, "ShadowTraceAllocator", word, 2, 1),
            (5, "ShadowTraces", word, queue.rays, queue.traces),
            (6, "ShadowTraceIndirectArgs", args, 10, 3),
            (
                7,
                "ShadowMaskTiles",
                word,
                queue.masks,
                queue.tiles * FCardDirectLightingReadback::MASK_WORDS,
            ),
        ] {
            emit(stage, name, format, queue.range(offset, count))
                .map_err(|e| format!("Export direct lighting stream: {e}"))?;
        }
        let bins = queue.lights + FCardDirectLightingReadback::BATCHABLE;
        for (stage, name, column) in [
            (1, "LightTileAllocatorPerLight", 0),
            (2, "LightTileOffsetsPerLight", 2),
            (4, "CompactedLightTileAllocatorPerLight", 1),
        ] {
            let counters = queue.column(FCardDirectLightingReadback::HEADER + column, 4, bins);
            emit(stage, name, word, &counters)
                .map_err(|e| format!("Export light bin data: {e}"))?;
        }
        let commands = FCardDirectLightingReadback::HEADER + 4 * bins;
        let mut dispatch = Vec::with_capacity(12 * bins);
        for bin in 0..bins {
            let index = commands + 4 * bin;
            let count = queue.word(FCardDirectLightingReadback::HEADER + 4 * bin);
            if queue.word(index) != 2 * count
                || queue.word(index + 1) != 1
                || queue.word(index + 2) != 1
            {
                return Err(format!("Invalid dispatch for light bin {bin}"));
            }
            dispatch.extend_from_slice(queue.range(index, 3));
        }
        emit(3, "DispatchTilesPerLightIndirectArgs", args, &dispatch)
            .map_err(|e| format!("Export shadow groups: {e}"))?;
        emit(
            3,
            "DrawTilesPerLightIndirectArgs",
            args,
            queue.range(commands + 4 * bins, 4 * bins),
        )
        .map_err(|e| format!("Export light tile draws: {e}"))?;
        let cards = queue.column(queue.per_card, 2, queue.cards);
        emit(1, "LightTileOffsetNumPerCardTile", word, &cards)
            .map_err(|e| format!("Export tile offsets: {e}"))
    }
}

impl FCapture {
    /// Slice the GPU scene readback using the same float4 offsets and element counts as the bound SRVs.
    pub fn write_card_tables(
        &mut self,
        scene: &[u8],
        tables: [[usize; 2]; 5],
        lighting: [[usize; 2]; 10],
        direct_lights: [usize; 2],
        pass: usize,
        producer: &mut FPass,
    ) -> Result<(), String> {
        let [cards, meshes, addresses, instances, primitives] = tables;
        let first_page = cards[0]
            .checked_add(cards[1])
            .ok_or("Card page base overflow")?;
        let page_rows = addresses[0]
            .checked_sub(first_page)
            .ok_or("Card page data overlaps card records")?;
        if addresses[1].checked_mul(2) != Some(page_rows)
            || !cards[1].is_multiple_of(7)
            || !meshes[1].is_multiple_of(6)
        {
            return Err(format!("Mismatched Lumen table extents {tables:?}"));
        }
        let [light_start, light_count] = direct_lights;
        let light_count = if light_start == 0 && light_count == 0 {
            0
        } else {
            light_count
                .max(16)
                .checked_next_power_of_two()
                .ok_or("Light allocation overflow")?
        };
        let sphere_start = light_count
            .checked_mul(9)
            .and_then(|n| light_start.checked_add(n))
            .ok_or("Light sphere address overflow")?;
        let updates = [
            "Lumen.CardPageUpdateDataBuffer",
            "Lumen.PriorityHistogram",
            "Lumen.PriorityBucketIndices",
            "Lumen.CardPageTileAllocator",
            "Lumen.DirectLighting.CardPageIndexAllocator",
            "Lumen.DirectLighting.CardPageIndexData",
            "Lumen.IndirectLighting.CardPageIndexAllocator",
            "Lumen.IndirectLighting.CardPageIndexData",
            "Lumen.CardTiles",
            "Lumen.Radiosity.CardTiles",
        ]
        .into_iter()
        .zip(lighting)
        .map(|(name, range)| (name, range, 4));
        for (name, [row, count], stride) in [
            (
                "Lumen.DirectLighting.Lights",
                [light_start, light_count],
                144,
            ),
            (
                "Lumen.DirectLighting.LightInfluenceSpheres",
                [sphere_start, light_count],
                16,
            ),
            ("Lumen.Cards", cards, 16),
            ("Lumen.PrimitiveInstanceOffsets", primitives, 4),
            ("Lumen.MeshCards", meshes, 16),
            ("Lumen.PageBuffer", [first_page, page_rows], 16),
            ("Lumen.PageTable", addresses, 4),
            (
                "Lumen.SceneInstanceIndexToMeshCardsIndexBuffer",
                instances,
                4,
            ),
        ]
        .into_iter()
        .chain(updates)
        {
            if count == 0 {
                continue;
            }
            let start = row
                .checked_mul(16)
                .ok_or_else(|| format!("{name} byte offset overflow"))?;
            let end = count
                .checked_mul(stride)
                .and_then(|n| n.checked_add(start))
                .ok_or_else(|| format!("{name} byte range overflow"))?;
            let bytes = scene
                .get(start..end)
                .ok_or_else(|| format!("{name} extends beyond the scene readback"))?;
            let format = if stride == 144 {
                "FLumenPackedLight"
            } else if name == "Lumen.CardPageUpdateDataBuffer" {
                "StructuredUint4"
            } else if stride == 16 {
                "StructuredFloat4"
            } else {
                "ByteAddressBuffer"
            };
            let mut resource = FResource::new(name, format, [0, 0]);
            resource.pass = pass;
            self.write(resource, bytes)
                .map_err(|e| format!("Write {name}: {e}"))?;
            producer.outputs.push(name.to_owned());
        }
        Ok(())
    }

    /// Refuse to mix a new frame with any previously exported resources.
    pub fn open(path: &Path) -> Result<Self, String> {
        if path.as_os_str().is_empty() {
            return Err("Empty capture directory".into());
        }
        fs::create_dir_all(path).map_err(|e| format!("Prepare {}: {e}", path.display()))?;
        if fs::read_dir(path)
            .map_err(|e| format!("Inspect {}: {e}", path.display()))?
            .next()
            .is_some()
        {
            return Err(format!(
                "Capture directory is not empty: {}",
                path.display()
            ));
        }
        for dir in ["Base", "Passes", "Resources", "Previews"] {
            fs::create_dir(path.join(dir))
                .map_err(|e| format!("Create capture directory {dir}: {e}"))?;
        }
        fs::write(path.join("Base/Status.txt"), "writing")
            .map_err(|e| format!("Begin capture: {e}"))?;
        Ok(Self {
            root: path.into(),
            descriptors: Vec::new(),
            graph_passes: Vec::new(),
        })
    }

    /// Preserve graph-local dependencies independently of the finer native timing scopes.
    pub fn record_graph_pass(
        &mut self,
        scope: &str,
        pass: &crate::render_graph_pass::FRDGPassContext<'_>,
    ) {
        let producers: Vec<_> = pass.producers.iter().map(|id| id.index()).collect();
        let bindings: Vec<_> = pass
            .bindings
            .iter()
            .map(|binding| {
                let resource = pass.resources[binding.resource.index()];
                json!({
                    "Resource":binding.resource.index(),"Name":resource.name,
                    "Plane":binding.subresource,"Access":binding.access.bits(),
                    "Load":binding.requires_input,"Write":binding.access.writable(),
                    "External":resource.initial.is_some(),"Extracted":resource.extracted
                })
            })
            .collect();
        let transitions: Vec<_> = pass
            .transitions
            .iter()
            .map(|b| {
                json!({
                    "Resource":b.resource.index(),"First":b.first_subresource,"Count":b.count,
                    "Producer":b.producer.map(|id|id.index()),
                    "Before":b.before.access.bits(),"After":b.after.access.bits(),
                    "SourcePipeline":format!("{:?}",b.before.pipeline),
                    "DestinationPipeline":format!("{:?}",b.after.pipeline)
                })
            })
            .collect();
        let allocations: Vec<_> = pass
            .allocations
            .iter()
            .map(|slot| {
                json!({
                    "Allocation":slot.id.index(),"Resource":slot.resource.index(),
                    "Previous":slot.previous.map(|id|id.index()),
                    "FirstPass":slot.first.index(),"LastPass":slot.last.index()
                })
            })
            .collect();
        self.graph_passes.push(json!({
            "Graph":scope,"Name":pass.name,"Pass":pass.handle.index(),"Flags":pass.flags.bits(),
            "Producers":producers,"Bindings":bindings,"Transitions":transitions,
            "TransientPlan":allocations
        }));
    }

    /// Export scene-referred histogram parameters for offline exposure replay.
    pub fn write_metering(&self, view: &FMeteringParameters) -> Result<(), String> {
        let params = json!({
            "LogRange":view.log_range,
            "Percentiles":view.percentiles,
            "Luminance":view.luminance,
            "LuminanceWeights":view.weights,
            "BlackHistogramBucketInfluence":view.black_influence,
            "AdaptationSpeed":view.speed,
            "DeltaWorldTime":view.delta,
            "StartDistance":view.start_distance,
            "Slopes":view.slopes,
            "ExposureCompensationSettings":view.compensation_settings,
            "ExposureCompensationCurve":1.0,
            "LuminanceMax":view.compensation_transform.map(|(limit,_)|limit),
            "EV100ToExposureCompensationCurveLUTScaleBias":view.compensation_transform.map(|(_,transform)|transform),
            "ForceTarget":u32::from(view.force_target)
        });
        fs::write(self.root.join("Base/Metering.json"), params.to_string())
            .map_err(|e| format!("Save histogram constants: {e}"))
    }

    /// Index the one-based material draw IDs used by the visibility attachment.
    pub fn write_primitives(&self, labels: &[(&str, &str)]) -> Result<(), String> {
        let rows: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(index, (actor, mesh))| json!({"PrimitiveId":index+1,"Actor":actor,"Mesh":mesh}))
            .collect();
        stream(&self.root.join("Base/Primitives.json"), &rows)
            .map_err(|e| format!("Save primitive labels: {e}"))
    }

    /// Split the compact counter from the live prefix and exclude stale data from older frames.
    fn write_radiosity_tiles(&mut self, pass: usize, data: &[u8]) -> Result<(), String> {
        let (head, tail) = data
            .split_first_chunk::<4>()
            .ok_or("Missing radiosity allocator")?;
        let count = u32::from_le_bytes(*head);
        let required = (count as usize)
            .checked_mul(4)
            .ok_or("Radiosity byte count overflow")?;
        let entries = tail.get(..required).ok_or_else(|| {
            format!(
                "Radiosity allocator reports {count} tiles for {} bytes",
                tail.len()
            )
        })?;
        let mut counter =
            FResource::new("Lumen.RadiosityTileAllocator", "ByteAddressBuffer", [0, 0]);
        counter.pass = pass;
        self.record(&counter, head)
            .map_err(|e| format!("Record tile allocator: {e}"))?;
        if count > 0 {
            let mut queue = FResource::new("Lumen.RadiosityTiles", "ByteAddressBuffer", [0, 0]);
            queue.pass = pass;
            self.record(&queue, entries)
                .map_err(|e| format!("Record {count} tiles: {e}"))?;
        }
        Ok(())
    }

    /// Separate the four native radiosity commands from the card integration dispatch.
    fn write_radiosity_dispatch(&mut self, pass: usize, data: &[u8]) -> Result<(), String> {
        let records = data
            .first_chunk::<60>()
            .ok_or("Missing radiosity dispatch commands")?;
        for (index, record) in records.as_chunks::<12>().0.iter().enumerate() {
            let [x, y, z] = record
                .as_chunks::<4>()
                .0
                .first_chunk::<3>()
                .ok_or("Truncated dispatch group")?
                .map(u32::from_le_bytes);
            if x > 65535 || !(1..=65535).contains(&y) || z != 1 {
                return Err(format!(
                    "Invalid radiosity dispatch {index} dimensions {x}x{y}x{z}"
                ));
            }
        }
        for (name, bytes) in [
            ("Lumen.RadiosityIndirectArgs", &records[..48]),
            ("Lumen.DispatchCardTilesIndirectArgs", &records[48..]),
        ] {
            let mut args = FResource::new(name, "ByteAddressBuffer", [0, 0]);
            args.pass = pass;
            self.record(&args, bytes)
                .map_err(|e| format!("Record {name}: {e}"))?;
        }
        Ok(())
    }

    /// Save the original allocation and expose fused outputs as separate lossless planes.
    pub fn write(&mut self, resource: FResource, data: &[u8]) -> Result<(), String> {
        if resource.name.is_empty()
            || resource.name.starts_with('.')
            || resource.name.ends_with('.')
            || resource.name.contains("..")
            || !resource
                .name
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || matches!(v, b'_' | b'.'))
        {
            return Err(format!("Invalid dump resource name {}", resource.name));
        }
        if resource.format == "CardAttenuation" {
            return self
                .write_card_attenuation(&resource, data)
                .map_err(|e| format!("Publish attenuation: {e}"));
        }
        if resource.format == "CardDirectLighting" {
            return self
                .write_card_direct_lighting(&resource, data)
                .map_err(|e| format!("Publish direct lighting: {e}"));
        }
        let pass = resource.pass;
        let size = resource.extent;
        let count = size[0] as usize * size[1] as usize;
        let plane = |name: &str, format: &str, extent| FResource {
            name: name.into(),
            format: format.into(),
            extent,
            depth: 1,
            probe_width: None,
            pass,
        };
        if resource.name == "Lumen.RadiosityTiles" {
            return self
                .write_radiosity_tiles(pass, data)
                .map_err(|e| format!("Publish radiosity queue: {e}"));
        }
        if resource.name == "Lumen.RadiosityIndirectArgs" {
            return self
                .write_radiosity_dispatch(pass, data)
                .map_err(|e| format!("Publish indirect dispatch: {e}"));
        }
        if resource.format == "AdaptivePlacement" {
            let headers = data.get(..count * 8).ok_or("Truncated placement grid")?;
            if resource.name != "AdaptiveScreenProbeData" {
                let channel = if resource.name == "AdaptiveProbePlacementMask" {
                    0
                } else {
                    4
                };
                let masks: Vec<_> = headers
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .flat_map(|word| [word[channel], word[channel + 1]])
                    .collect();
                return self
                    .record(&plane(&resource.name, "PF_R16_UINT", size), &masks)
                    .map_err(|e| format!("Write {}: {e}", resource.name));
            }
            let mut counts = Vec::with_capacity(count * 4);
            let mut allocated = 0u32;
            for word in headers.as_chunks::<8>().0 {
                let range = u32::from_le_bytes([word[4], word[5], word[6], word[7]]);
                if range >> 4 != allocated || range & 15 > 8 {
                    return Err(format!("Invalid adaptive range {range:#x} at {allocated}"));
                }
                let length = range & 15;
                counts.extend_from_slice(&length.to_le_bytes());
                allocated += length;
            }
            let entries = &data[count * 8..];
            if entries.len() != count / 2 * 8 || allocated as usize > count / 2 {
                return Err(format!(
                    "Invalid placement capacity for {allocated} adaptive probes"
                ));
            }
            self.record(
                &plane("ScreenTileAdaptiveProbeHeader", "PF_R32_UINT", size),
                &counts,
            )
            .map_err(|e| format!("Write adaptive tile counts: {e}"))?;
            self.record(
                &plane("NumAdaptiveScreenProbes", "PF_R32_UINT", [1, 1]),
                &allocated.to_le_bytes(),
            )
            .map_err(|e| format!("Write active probe count: {e}"))?;
            if !entries.is_empty() {
                let coords: Vec<_> = entries
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .flat_map(|v| [v[0], v[1], v[2], v[3]])
                    .collect();
                self.record(
                    &plane(&resource.name, "PF_R32_UINT", [(count / 2) as u32, 1]),
                    &coords,
                )
                .map_err(|e| format!("Write adaptive coordinates: {e}"))?;
            }
            return Ok(());
        }
        if resource.format == "EyeHistory" {
            let header = data.get(..40).ok_or("Missing exposure history header")?;
            let samples = u32::from_le_bytes(
                header[36..40]
                    .try_into()
                    .map_err(|_| "Invalid exposure sample count")?,
            );
            if !(1..=32).contains(&samples) {
                return Err(format!("Invalid history sample count {samples}"));
            }
            if let Some(pair) = data.get(552..560) {
                let [current, pending] = pair
                    .as_chunks::<4>()
                    .0
                    .first_chunk::<2>()
                    .ok_or("Invalid sky exposure record")?
                    .map(f32::from_le_bytes);
                if !current.is_finite() || current <= 0. || !pending.is_finite() || pending < 0. {
                    return Err(format!("Invalid sky exposure {current}, pending {pending}"));
                }
                self.record(
                    &plane("SkyAtmosphere.LUTPreExposure", "PF_G32R32F", [1, 1]),
                    pair,
                )
                .map_err(|e| format!("Record LUT exposure: {e}"))?;
            }
            let records = data
                .get(40..40 + samples as usize * 16)
                .ok_or("Truncated exposure history")?;
            let mut chronological = Vec::with_capacity(records.len());
            let mut timeline = Vec::with_capacity(samples as usize);
            for record in records.as_chunks::<16>().0.iter().rev() {
                let [exposure, target, luminance, delta] = record
                    .as_chunks::<4>()
                    .0
                    .first_chunk::<4>()
                    .ok_or("Invalid exposure sample")?
                    .map(f32::from_le_bytes);
                if ![exposure, target, luminance, delta]
                    .iter()
                    .all(|v| v.is_finite() && *v >= 0.)
                {
                    return Err("Non-finite or negative metering record".into());
                }
                chronological.extend_from_slice(record);
                timeline.push(json!({"Exposure":exposure,"Target":target,"AverageSceneLuminance":luminance,"DeltaWorldTime":delta}));
            }
            self.record(
                &plane("EyeAdaptationBuffer", "StructuredFloat4", [2, 1]),
                &header[..32],
            )
            .map_err(|e| format!("Record eye adaptation: {e}"))?;
            self.record(
                &plane("EyeAdaptationHistory", "StructuredFloat4", [samples, 1]),
                &chronological,
            )
            .map_err(|e| format!("Record metering timeline: {e}"))?;
            return fs::write(
                self.root.join("Base/ExposureHistory.json"),
                json!(timeline).to_string(),
            )
            .map_err(|e| format!("Publish exposure history: {e}"));
        }
        if resource.format == "ScreenTraceHistory" {
            let (records, tail) = data.as_chunks::<16>();
            if !tail.is_empty() || records.len() != count {
                return Err(format!(
                    "Invalid previous view of {} bytes for {size:?}",
                    data.len()
                ));
            }
            let mut color = Vec::with_capacity(count * 8);
            let mut depth = Vec::with_capacity(count * 4);
            let mut primitives = Vec::with_capacity(count * 4);
            for item in records {
                color.extend_from_slice(&item[..8]);
                depth.extend_from_slice(&item[8..12]);
                primitives.extend_from_slice(&item[12..]);
            }
            for (name, format, data) in [
                ("PreviousSceneColor", "PF_FloatRGBA", color),
                ("StochasticLighting.DepthHistory", "PF_R32_FLOAT", depth),
                ("PreviousPrimitiveId", "PF_R32_FLOAT", primitives),
            ] {
                self.record(&plane(name, format, size), &data)
                    .map_err(|e| format!("Export {name}: {e}"))?;
            }
            return Ok(());
        }
        if resource.format == "ShortRangeAO" {
            let (records, tail) = data.as_chunks::<8>();
            if !tail.is_empty() || records.len() != count {
                return Err(format!(
                    "Invalid short range readback length {}",
                    data.len()
                ));
            }
            let mut packed = Vec::with_capacity(count * 4);
            for record in records {
                packed.extend_from_slice(&record[..4]);
            }
            return self
                .record(&plane(&resource.name, "PF_R32_UINT", size), &packed)
                .map_err(|e| format!("Write raw short range AO: {e}"));
        }
        if resource.format == "GatherHistory" {
            let (records, tail) = data.as_chunks::<32>();
            if !tail.is_empty() || records.len() != count {
                return Err(format!("Invalid gather readback length {}", data.len()));
            }
            let temporal = resource.name == "GatherTemporal";
            let mut bent = Vec::with_capacity(count * 4);
            let mut coordinates = Vec::with_capacity(count * 4);
            let labels = if temporal {
                ["TemporalDiffuseIndirect", "TemporalRoughSpecularIndirect"]
            } else {
                ["DiffuseIndirectHistory", "RoughSpecularIndirectHistory"]
            };
            let mut diffuse = Vec::with_capacity(count * 8);
            let mut glossy = Vec::with_capacity(count * 8);
            let mut confidence = Vec::with_capacity(count);
            let mut motion = Vec::with_capacity(count);
            let mut depth = Vec::with_capacity(count * 4);
            let mut normal = Vec::with_capacity(count * 4);
            for record in records {
                diffuse.extend_from_slice(&record[..8]);
                glossy.extend_from_slice(&record[8..14]);
                glossy.extend_from_slice(&record[6..8]);
                confidence.push(record[14]);
                motion.push(record[15]);
                depth.extend_from_slice(&record[16..20]);
                normal.extend_from_slice(&record[20..24]);
                bent.extend_from_slice(&record[24..28]);
                coordinates.extend_from_slice(&record[28..32]);
            }
            let ao = if temporal {
                "TemporalScreenSpaceBentNormal"
            } else {
                "ScreenSpaceBentNormalHistory"
            };
            self.record(&plane(ao, "PF_R32_UINT", size), &bent)
                .map_err(|e| format!("Write {ao}: {e}"))?;
            for (name, bytes) in labels.into_iter().zip([diffuse, glossy]) {
                self.record(&plane(name, "PF_FloatRGBA", size), &bytes)
                    .map_err(|e| format!("Write {name}: {e}"))?;
            }
            if temporal
                || !self
                    .descriptors
                    .iter()
                    .any(|r| r["Name"] == "FastUpdateMode_NumFramesAccumulated")
            {
                for (name, format, bytes) in [
                    ("FastUpdateMode_NumFramesAccumulated", "PF_G8", confidence),
                    ("LightIsMoving", "PF_R8", motion),
                    ("GatherHistoryDepth", "PF_R32_FLOAT", depth),
                    ("GatherHistoryNormal", "PF_A2B10G10R10", normal),
                    (
                        "StochasticLighting.EncodedHistoryScreenCoord",
                        "PF_R16G16_UINT",
                        coordinates,
                    ),
                ] {
                    self.record(&plane(name, format, size), &bytes)
                        .map_err(|e| format!("Write {name}: {e}"))?;
                }
            }
            return Ok(());
        }
        if resource.format == "RadianceCache" && resource.name != "RadianceCacheState" {
            return self
                .record_cache(&resource, data)
                .map_err(|e| format!("Export {}: {e}", resource.name));
        }
        self.record(&resource, data)
            .map_err(|e| format!("Write {}: {e}", resource.name))?;
        if resource.name == "GBufferB" {
            for (channel, name) in ["Metallic", "Specular", "Roughness"]
                .into_iter()
                .enumerate()
            {
                let plane_data: Vec<_> =
                    data.as_chunks::<4>().0.iter().map(|v| v[channel]).collect();
                self.record(&plane(name, "PF_G8", size), &plane_data)
                    .map_err(|e| format!("Extract {name}: {e}"))?;
            }
        }
        match resource.format.as_str() {
            "ReflectionHistory" if resource.name == "ReflectionResolve" => {
                let depths = data
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .take(count)
                    .flat_map(|item| item[8..12].iter().copied())
                    .collect::<Vec<_>>();
                self.record(
                    &plane("ReflectionResolveDepth", "PF_R32_FLOAT", size),
                    &depths,
                )
                .map_err(|e| format!("Dump nearest reflected hit: {e}"))?;
            }
            "ReflectionHistory" if resource.name == "ReflectionTemporal" => {
                let offset = count.checked_mul(16).ok_or("History size overflow")?;
                let (pixels, tail) = data
                    .split_at_checked(offset)
                    .ok_or("Truncated reflection history")?;
                let frames: Vec<u8> = pixels
                    .as_chunks::<16>()
                    .0
                    .iter()
                    .map(|pixel| {
                        let age = half(u16::from_le_bytes([pixel[6], pixel[7]]));
                        (age - 1.).max(0.) as u8
                    })
                    .collect();
                self.record(
                    &plane("ReflectionNumFramesAccumulated", "PF_G8", size),
                    &frames,
                )
                .map_err(|e| format!("Write reflection temporal confidence: {e}"))?;
                let moments = tail
                    .get(..count * 8)
                    .ok_or("Truncated reflection moments")?;
                self.record(&plane("ReflectionMoments", "PF_G32R32F", size), moments)
                    .map_err(|e| format!("Dump temporal variance inputs: {e}"))?;
            }
            "ReflectionTrace" => {
                let length = count
                    .checked_mul(8)
                    .ok_or("Reflection plane size overflow")?;
                let (_, tail) = data
                    .split_at_checked(length)
                    .ok_or("Short reflection lighting")?;
                let (rays, tail) = tail
                    .split_at_checked(length)
                    .ok_or("Short reflection directions")?;
                let hits = tail.get(..length).ok_or("Short reflection hit distances")?;
                self.record(
                    &plane(&format!("{}RayData", resource.name), "PF_FloatRGBA", size),
                    rays,
                )
                .map_err(|e| format!("Dump reflection directions: {e}"))?;
                self.record(
                    &plane(&format!("{}Hit", resource.name), "PF_G32R32F", size),
                    hits,
                )
                .map_err(|e| format!("Dump reflection distances: {e}"))?;
            }
            "LightingPair" => {
                let mut diffuse = Vec::with_capacity(count * 8);
                let mut glossy = Vec::with_capacity(count * 8);
                for item in data.as_chunks::<16>().0.iter().take(count) {
                    diffuse.extend_from_slice(&item[..6]);
                    diffuse.extend_from_slice(&[0, 60]);
                    glossy.extend_from_slice(&item[8..14]);
                    glossy.extend_from_slice(&[0, 60]);
                }
                self.record(&plane("DiffuseLighting", "PF_FloatRGBA", size), &diffuse)
                    .map_err(|e| format!("Diffuse plane: {e}"))?;
                self.record(&plane("RoughSpecular", "PF_FloatRGBA", size), &glossy)
                    .map_err(|e| format!("Glossy plane: {e}"))?;
            }
            "HZB" => {
                let layout = crate::hzb::FHZBLayout::new(size)
                    .map_err(|e| format!("Recover depth mip layout: {e}"))?;
                let mut offset = 0;
                for mip in 0..layout.levels() {
                    let level = layout.extent(mip);
                    let end = offset + level[0] as usize * level[1] as usize * 8;
                    let records = data.get(offset..end).ok_or("Truncated HZB pairs")?;
                    for (kind, channel) in [("Closest", 0), ("Furthest", 4)] {
                        let mut pixels = Vec::with_capacity(records.len() / 4);
                        for item in records.as_chunks::<8>().0 {
                            pixels.extend_from_slice(&item[channel..channel + 2]);
                        }
                        let name = format!("HZB{kind}.mip{mip}");
                        self.record(&plane(&name, "PF_R16F", level), &pixels)
                            .map_err(|e| format!("Write {name}: {e}"))?;
                    }
                    offset = end;
                }
            }
            "ProbeSH" => {
                let side = resource
                    .probe_width
                    .ok_or("Missing probe direction width")?;
                self.record_probe_sh(size, side, pass, data)
                    .map_err(|e| format!("Unpack screen probe coefficients: {e}"))?;
            }
            "ProbeRays" | "ProbeFilter" => {
                let side = resource.probe_width.ok_or("Missing ray grid width")?;
                if !(1..=16).contains(&side) || count == 0 {
                    return Err(format!("Invalid probe ray layout {size:?} x {side}"));
                }
                let uniform = u32::try_from(count).map_err(|e| format!("Ray grid size: {e}"))?;
                let cap = uniform
                    .checked_add(uniform / 2)
                    .ok_or("Ray capacity overflow")?;
                let offset = cap as usize * 7 * 8;
                let (width, format) = (side * side, "PF_A32B32G32R32F");
                let length = width as usize
                    * cap as usize
                    * stride(format).ok_or("Unsupported probe format")?;
                let bytes = data
                    .get(offset..offset + length)
                    .ok_or("Short probe atlas")?;

                if resource.format == "ProbeRays" {
                    let mut moving = Vec::with_capacity(count);
                    let mut support = Vec::with_capacity(count);
                    let mut age = Vec::with_capacity(count * 2);
                    let mut stability = Vec::with_capacity(count * 2);
                    for header in data[..count * 56].as_chunks::<56>().0 {
                        let state =
                            u32::from_le_bytes([header[48], header[49], header[50], header[51]]);
                        let neighbors = header[40] & 15;
                        support.push((neighbors.count_ones() * 255).div_ceil(4) as u8);
                        age.extend_from_slice(&header[44..46]);
                        stability.extend_from_slice(&((state & 15) as u16).to_le_bytes());
                        moving.push((state >> 4) as u8);
                    }
                    self.record(
                        &plane("ScreenProbeHistoryCoverage", "PF_R8", size),
                        &support,
                    )
                    .map_err(|e| format!("Write probe history coverage: {e}"))?;
                    self.record(
                        &plane("ScreenProbeStableFrames", "PF_R16_UINT", size),
                        &stability,
                    )
                    .map_err(|e| format!("Write probe convergence frames: {e}"))?;
                    self.record(&plane("ScreenProbeHistoryAge", "PF_R16_UINT", size), &age)
                        .map_err(|e| format!("Write probe history age: {e}"))?;
                    self.record(&plane("ScreenProbeMoving", "PF_R8", size), &moving)
                        .map_err(|e| format!("Write moving probe fraction: {e}"))?;
                    let start = offset + length;
                    let samples = data
                        .get(start..start + length)
                        .ok_or("Missing probe surface history")?;
                    self.record_sampling(size, side, pass, &data[start + length..])
                        .map_err(|e| format!("Capture probe ray distribution: {e}"))?;
                    {
                        let mut lit = Vec::with_capacity(length);
                        let mut ids = Vec::with_capacity(length / 4);
                        let mut hits = Vec::with_capacity(length / 16);
                        let mut screen = Vec::with_capacity(length);
                        for hit in samples.as_chunks::<16>().0 {
                            lit.extend_from_slice(&hit[..12]);
                            lit.extend_from_slice(&1f32.to_le_bytes());
                            let id = u32::from_le_bytes([hit[12], hit[13], hit[14], hit[15]]);
                            ids.extend_from_slice(&(id & 0x7fff_ffff).to_le_bytes());
                            let accepted = id & 0x8000_0000 != 0;
                            hits.push(if accepted { 255 } else { 0 });
                            screen.extend_from_slice(if accepted { &hit[..12] } else { &[0; 12] });
                            screen.extend_from_slice(&1f32.to_le_bytes());
                        }
                        self.record(
                            &plane("ScreenProbeSurfaceLighting", format, [width, cap]),
                            &lit,
                        )
                        .map_err(|e| format!("Probe hit lighting: {e}"))?;
                        self.record(
                            &plane("ScreenProbeHitPrimitive", "PF_R32_UINT", [width, cap]),
                            &ids,
                        )
                        .map_err(|e| format!("Probe hit primitives: {e}"))?;
                        let extent = size.map(|v| v * side);
                        for (name, encoding, source, step) in [
                            ("ScreenProbeScreenHit", "PF_R8", hits, 1),
                            ("ScreenProbeScreenRadiance", format, screen, 16),
                        ] {
                            let tiled = Self::probe_tiles(&source, size, side as usize, step)
                                .map_err(|e| format!("Arrange {name}: {e}"))?;
                            self.record(&plane(name, encoding, extent), &tiled)
                                .map_err(|e| format!("Write {name}: {e}"))?;
                        }
                    }
                }
                let extent = [
                    size[0].checked_mul(side).ok_or("Ray columns overflow")?,
                    size[1].checked_mul(side).ok_or("Ray rows overflow")?,
                ];
                let atlas = Self::probe_tiles(bytes, size, side as usize, 16)
                    .map_err(|e| format!("Arrange {} samples: {e}", resource.name))?;
                if resource.name == "ScreenProbeRadiance" {
                    let disocclusion: Vec<u8> = data[..count * 56]
                        .as_chunks::<56>()
                        .0
                        .iter()
                        .map(|header| if header[47] & 0x80 != 0 { 255 } else { 0 })
                        .collect();
                    self.record(
                        &plane("ScreenProbeDisocclusion", "PF_R8", size),
                        &disocclusion,
                    )
                    .map_err(|e| format!("Export probe disocclusion: {e}"))?;
                    let distances: Vec<_> = atlas
                        .as_chunks::<16>()
                        .0
                        .iter()
                        .map(|pixel| {
                            let distance =
                                f32::from_le_bytes([pixel[12], pixel[13], pixel[14], pixel[15]]);
                            if distance < 0. {
                                0
                            } else {
                                ((distance / 65504.).clamp(0., 1.).sqrt() * 254. + 1.)
                                    .round_ties_even() as u8
                            }
                        })
                        .collect();
                    self.record(
                        &plane("ScreenProbeHitDistance", "PF_R8", extent),
                        &distances,
                    )
                    .map_err(|e| format!("Write probe hit distances: {e}"))?;
                }
                self.record(
                    &plane(&format!("{}Atlas", resource.name), format, extent),
                    &atlas,
                )
                .map_err(|e| format!("Write directional atlas: {e}"))?;
            }
            "PF_R32_UINT" if resource.name == "Histogram.Scatter32" => {
                let mut totals = [0u64; 64];
                let words = data
                    .get(..512)
                    .ok_or("Short histogram scatter buffer")?
                    .as_chunks::<8>()
                    .0;
                for (dest, word) in totals.iter_mut().zip(words) {
                    *dest = u64::from_le_bytes(*word);
                }
                let bars = histogram_preview(&totals);
                self.record(&plane("HistogramBins", "PF_G8", [64, 128]), &bars)
                    .map_err(|e| format!("Preview histogram scatter: {e}"))?;
            }
            "Histogram" => {
                let mut totals = [0u64; 64];
                for (index, item) in data.as_chunks::<4>().0.iter().take(count).enumerate() {
                    totals[index % 64] += u64::from(u32::from_le_bytes(*item));
                }
                let bars = histogram_preview(&totals);
                self.record(&plane("HistogramBins", "PF_G8", [64, 128]), &bars)
                    .map_err(|e| format!("Histogram bins: {e}"))?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Export active clipmap entries and exclude unallocated directional memory.
    fn record_cache(&mut self, r: &FResource, data: &[u8]) -> Result<(), String> {
        const CELLS: usize = 192 * 48 * 48;
        const SLOTS: usize = 128 * 128;
        const HEADER: usize = (CELLS + 2) * 8;
        const AGE: usize = HEADER + SLOTS * 16;
        const WORK: usize = AGE + SLOTS * 8;
        const HISTOGRAM: usize = WORK + SLOTS * 16;
        const SELECTION: usize = HISTOGRAM + 16 * 8;
        const ALLOCATOR: usize = SELECTION + 16 + 4 * 16 + 8;
        const TRACE_DATA: usize = ALLOCATOR + 8;
        const TILE_ALLOCATOR: usize = TRACE_DATA + SLOTS * 16;
        const TILE_DATA: usize = TILE_ALLOCATOR + 8;
        const ATLAS: usize = TILE_DATA + SLOTS * 16 * 8;
        const PITCH: usize = 32 * 32 * 8;
        let required = match r.name.as_str() {
            "ProbeTraceTileData" | "RadianceCacheSource" => ATLAS,
            _ => TILE_ALLOCATOR,
        };
        if data.len() < required {
            return Err(format!(
                "Short cache header for {}: {} of {required} bytes",
                r.name,
                data.len()
            ));
        }
        let word = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let count = word(&data[4..]).min(SLOTS as u32) as usize;
        let plane = |name: &str, format: &str, extent: [u32; 2]| {
            let mut out = FResource::new(name, format, extent);
            out.pass = r.pass;
            out
        };
        let mut write = |name: &str, values: &[u8]| {
            let width = u32::try_from(values.len() / 4).map_err(|e| format!("Size {name}: {e}"))?;
            self.record(&plane(name, "PF_R32_UINT", [width, 1]), values)
                .map_err(|e| format!("Write cache field {name}: {e}"))
        };
        match r.name.as_str() {
            "MarkedRadianceProbes" | "RetainedRadianceProbes" => {
                let marked: Vec<u8> = data[16..HEADER]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .flat_map(|entry| entry[..4].iter().copied())
                    .collect();
                let mut volume = plane(&r.name, "PF_R32_UINT", [192, 48]);
                volume.depth = 48;
                return self
                    .record(&volume, &marked)
                    .map_err(|e| format!("Write {} volume: {e}", r.name));
            }
            "RadianceCacheAllocation" => {
                let histogram: Vec<u8> = data[HISTOGRAM..SELECTION]
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .flat_map(|entry| entry[..4].iter().copied())
                    .collect();
                write("PriorityHistogram", &histogram)
                    .map_err(|e| format!("Write allocation histogram: {e}"))?;
            }
            "MaxUpdateBucket" => return write(&r.name, &data[SELECTION..SELECTION + 8]),
            "ProbeTraceTileData" => {
                let tiles = word(&data[TILE_ALLOCATOR..]) as usize;
                let traced = word(&data[ALLOCATOR..]).min(word(&data[ALLOCATOR + 4..])) as usize;
                if traced > SLOTS || tiles > traced * 16 || tiles < traced * 4 {
                    return Err(format!(
                        "Invalid trace tile allocation {tiles} for {traced} probes"
                    ));
                }
                write(
                    "Lumen.RadianceCache.ProbeTraceTileAllocator",
                    &data[TILE_ALLOCATOR..TILE_ALLOCATOR + 4],
                )
                .map_err(|e| format!("Write tile allocation: {e}"))?;
                if tiles != 0 {
                    self.record(
                        &plane("ProbeTraceTileData", "PF_R32G32_UINT", [tiles as u32, 1]),
                        &data[TILE_DATA..TILE_DATA + tiles * 8],
                    )
                    .map_err(|e| format!("Write packed trace tiles: {e}"))?;
                }
                return Ok(());
            }

            "ProbeTraceCost" => {
                if count == 0 {
                    return Ok(());
                }
                for (name, offset) in [
                    ("ProbeLastUsedFrame", AGE),
                    ("ProbeLastTracedFrame", AGE + 4),
                ] {
                    let values: Vec<u8> = (0..count)
                        .flat_map(|slot| {
                            data[offset + slot * 8..offset + slot * 8 + 4]
                                .iter()
                                .copied()
                        })
                        .collect();
                    write(name, &values).map_err(|e| format!("Export {name}: {e}"))?;
                }
                let mut costs = Vec::with_capacity(count * 4);
                for slot in 0..count {
                    let cell = word(&data[HEADER + 16 * slot + 12..]) as usize;
                    let cost = if cell < CELLS {
                        word(&data[16 + cell * 8 + 4..])
                    } else {
                        0
                    };
                    costs.extend_from_slice(&cost.to_le_bytes());
                }
                write("ProbeTraceCost", &costs)
                    .map_err(|e| format!("Write per-slot trace costs: {e}"))?;
                return Ok(());
            }
            _ => {}
        }
        if r.name == "RadianceCacheAllocation" {
            let mut index = Vec::with_capacity(CELLS * 4);
            for (ordinal, cell) in data[16..HEADER].as_chunks::<8>().0.iter().enumerate() {
                let slot = word(cell).wrapping_sub(1);
                if slot != u32::MAX {
                    let id = slot as usize;
                    if id >= count {
                        return Err(format!(
                            "Indirection cell {ordinal} points beyond {count} slots"
                        ));
                    }
                    let address = word(&data[WORK + id * 8..]);
                    let x = ordinal % 48;
                    let y = ordinal / 192 % 48;
                    let z = ordinal / (192 * 48);
                    let level = ordinal / 48 % 4;
                    let expected =
                        0x8000_0000u32 | (x | (y << 8) | (z << 16) | (level << 24)) as u32;
                    if address != expected
                        || word(&data[HEADER + 16 * id + 12..]) as usize != ordinal
                    {
                        return Err(format!(
                            "Probe {id} has inconsistent packed coordinate {address:#x} at cell {ordinal}"
                        ));
                    }
                }
                index.extend_from_slice(&slot.to_le_bytes());
            }
            if count > 0 {
                self.record(
                    &plane("AllocatedProbeData", "PF_R32G32_UINT", [count as u32, 1]),
                    &data[WORK..WORK + count * 8],
                )
                .map_err(|e| format!("Write packed resident probe metadata: {e}"))?;
            }
            let mut volume = plane("RadianceProbeIndirectionTexture", "PF_R32_UINT", [192, 48]);
            volume.depth = 48;
            self.record(&volume, &index)
                .map_err(|e| format!("Write cache indirection: {e}"))?;
            // The signed allocator may remain negative until indirect dispatch setup.
            let free_count = (word(&data[12..]) as i32).max(0) as usize;
            if free_count > count {
                return Err(format!(
                    "Invalid radiance free count {free_count} for {count} slots"
                ));
            }
            let mut free = Vec::with_capacity(free_count * 4);
            let mut released = vec![false; count];
            let free_base = WORK + SLOTS * 8;
            for index in 0..free_count {
                let slot = word(&data[free_base + index * 8..]) as usize;
                if slot >= count || std::mem::replace(&mut released[slot], true) {
                    return Err(format!(
                        "Duplicate or invalid free probe {slot} at stack entry {index}"
                    ));
                }
                free.extend_from_slice(&(slot as u32).to_le_bytes());
            }
            for (slot, is_free) in released.into_iter().enumerate() {
                let unused = word(&data[HEADER + slot * 16 + 12..]) >= CELLS as u32;
                if unused != is_free {
                    return Err(format!("Probe {slot} disagrees with GPU free list"));
                }
            }
            let allocated = (count - free_count) as u32;
            if !free.is_empty() {
                self.record(
                    &plane("ProbeFreeList", "PF_R32_UINT", [(free.len() / 4) as u32, 1]),
                    &free,
                )
                .map_err(|e| format!("Write free probe slots: {e}"))?;
            }
            self.record(
                &plane("ProbeFreeListAllocator", "PF_R32_UINT", [1, 1]),
                &(free_count as u32).to_le_bytes(),
            )
            .map_err(|e| format!("Write free probe count: {e}"))?;
            self.record(
                &plane("RadianceCacheAllocation", "PF_R32_UINT", [1, 1]),
                &allocated.to_le_bytes(),
            )
            .map_err(|e| format!("Write probe count: {e}"))?;
            return Ok(());
        }
        if count == 0 {
            return Ok(());
        }
        if r.name != "RadianceCacheSource" {
            return Err(format!("Unexpected sparse cache output {}", r.name));
        }
        let base = ATLAS;
        let samples = data
            .get(base..base + count * PITCH)
            .ok_or("Incomplete cache directions")?;
        let mut radiance = Vec::with_capacity(samples.len());
        let mut depth = Vec::with_capacity(samples.len() / 4);
        for (slot, tile) in samples.as_chunks::<PITCH>().0.iter().enumerate() {
            if word(&data[HEADER + slot * 16 + 12..]) >= CELLS as u32 {
                radiance.resize(radiance.len() + PITCH, 0);
                depth.resize(depth.len() + PITCH / 4, 0);
                continue;
            }
            for texel in tile.as_chunks::<8>().0 {
                radiance.extend_from_slice(&texel[..6]);
                radiance.extend_from_slice(&0x3c00u16.to_le_bytes());
                depth.extend_from_slice(&texel[6..]);
            }
        }
        let extent = [32, 32 * count as u32];
        {
            let requested = word(&data[ALLOCATOR..]) as usize;
            let capacity = word(&data[ALLOCATOR + 4..]) as usize;
            if capacity > SLOTS || requested > count {
                return Err(format!(
                    "Invalid probe trace allocation {requested}/{capacity} for {count} resident slots"
                ));
            }
            let traced = requested.min(capacity);
            let centers = &data[TRACE_DATA..TRACE_DATA + traced * 16];
            let mut seen = vec![false; count];
            for trace in centers.as_chunks::<16>().0 {
                let key = word(&trace[12..]);
                let slot = (key & 0xffffff) as usize;
                let level = (key >> 24) & 7;
                if slot >= count || std::mem::replace(&mut seen[slot], true) {
                    return Err(format!(
                        "Duplicate or invalid trace slot {slot} in {count} probes"
                    ));
                }
                let base = HEADER + slot * 16;
                let cell = word(&data[base + 12..]);
                if cell >= CELLS as u32
                    || (cell / 48) % 4 != level
                    || trace[..12] != data[base..base + 12]
                {
                    return Err(format!(
                        "Inconsistent clipmap address for probe {slot} at level {level}"
                    ));
                }
            }
            let mut resident = Vec::with_capacity(count * 16);
            for (slot, entry) in data[HEADER..AGE]
                .as_chunks::<16>()
                .0
                .iter()
                .take(count)
                .enumerate()
            {
                let cell = word(&entry[12..]);
                if cell >= CELLS as u32 {
                    continue;
                }
                let level = (cell / 48) % 4;
                resident.extend_from_slice(&entry[..12]);
                resident.extend_from_slice(&((level << 24) | slot as u32).to_le_bytes());
                let dispatched = word(&data[16 + cell as usize * 8 + 4..]) != 0;
                if dispatched != seen[slot] {
                    return Err(format!("Trace work mismatch at slot {slot}"));
                }
            }
            if !resident.is_empty() {
                self.record(
                    &plane(
                        "ResidentProbeData",
                        "PF_A32B32G32R32F",
                        [(resident.len() / 16) as u32, 1],
                    ),
                    &resident,
                )
                .map_err(|e| format!("Write resident probe positions: {e}"))?;
            }

            if traced > 0 {
                self.record(
                    &plane("ProbeTraceData", "PF_A32B32G32R32F", [traced as u32, 1]),
                    centers,
                )
                .map_err(|e| format!("Write cache positions: {e}"))?;
            }
            self.record(
                &plane(
                    "Lumen.RadianceCache.ProbeTraceAllocator",
                    "PF_R32_UINT",
                    [1, 1],
                ),
                &data[ALLOCATOR..ALLOCATOR + 4],
            )
            .map_err(|e| format!("Write trace allocation: {e}"))?;
            self.record(
                &plane("DepthProbeAtlasSource", "PF_R16_UINT", extent),
                &depth,
            )
            .map_err(|e| format!("Write cache depth: {e}"))?;
        }
        self.record(&plane(&r.name, "PF_FloatRGBA", extent), &radiance)
            .map_err(|e| format!("Write cache lighting: {e}"))
    }

    /// Split direction descriptors from per-receiver BRDF coefficients and tracing densities.
    fn record_sampling(
        &mut self,
        grid: [u32; 2],
        side: u32,
        pass: usize,
        data: &[u8],
    ) -> Result<(), String> {
        let probes = grid[0] as usize * grid[1] as usize;
        let rays = (side * side) as usize;
        let pitch = (rays + 9) * 8;
        let size = probes.checked_mul(pitch).ok_or("Probe PDF size overflow")?;
        let uniform = data.get(..size).ok_or("Missing probe PDF records")?;
        let mut descriptors = Vec::with_capacity(probes * rays * 2);
        let mut density = Vec::with_capacity(probes * rays * 2);
        let mut lighting = Vec::with_capacity(probes * rays * 2);
        let mut sh = Vec::with_capacity(probes * 9 * 4);
        let mut positions = Vec::with_capacity(probes * 16);
        let mut depths = Vec::with_capacity(probes * 4);
        let mut normals = Vec::with_capacity(probes * 2);
        for tile in uniform.chunks_exact(pitch) {
            let (trace, coefficients) = tile.split_at(rays * 8);
            for row in trace.as_chunks::<8>().0 {
                descriptors.extend_from_slice(&row[..2]);
                density.extend_from_slice(&row[4..6]);
                lighting.extend_from_slice(&row[6..]);
            }
            let terms = coefficients.as_chunks::<8>().0;
            for term in terms {
                sh.extend_from_slice(&term[..4]);
            }
            for term in &terms[..3] {
                positions.extend_from_slice(&term[4..]);
            }
            positions.extend_from_slice(&0f32.to_le_bytes());
            depths.extend_from_slice(&terms[3][4..]);
            normals.extend_from_slice(&terms[4][4..6]);
        }
        for (name, encoding, payload) in [
            (
                "ScreenProbeTranslatedWorldPosition",
                "PF_A32B32G32R32F",
                positions,
            ),
            ("ScreenProbeSceneDepth", "PF_R32_FLOAT", depths),
            ("ScreenProbeWorldNormal", "PF_R8G8", normals),
        ] {
            let mut field = FResource::new(name, encoding, grid);
            field.pass = pass;
            self.record(&field, &payload)
                .map_err(|e| format!("Record {name}: {e}"))?;
        }
        let mut transfer = FResource::new(
            "BRDFProbabilityDensityFunctionSH",
            "PF_R32_FLOAT",
            [9, probes as u32],
        );
        transfer.pass = pass;
        self.record(&transfer, &sh)
            .map_err(|e| format!("Write probe transfer: {e}"))?;
        for (name, format, step, records) in [
            ("RayInfosForTracing", "PF_R16_UINT", 2, descriptors),
            ("ScreenProbeTraceDensity", "PF_R16F", 2, density),
            ("LightingProbabilityDensityFunction", "PF_R16F", 2, lighting),
        ] {
            let tiles = Self::probe_tiles(&records, grid, side as usize, step)
                .map_err(|e| format!("Tile {name}: {e}"))?;
            let mut info = FResource::new(name, format, grid.map(|n| n * side));
            info.pass = pass;
            info.probe_width = Some(side);
            self.record(&info, &tiles)
                .map_err(|e| format!("Write {name}: {e}"))?;
        }
        Ok(())
    }

    /// Tile the uniform prefix without interpreting the trailing adaptive allocation.
    fn probe_tiles(
        data: &[u8],
        grid: [u32; 2],
        side: usize,
        stride: usize,
    ) -> Result<Vec<u8>, String> {
        let [width, height] = grid.map(|v| v as usize);
        let pitch = side * stride;
        let len = width
            .checked_mul(height)
            .and_then(|v| v.checked_mul(side * pitch))
            .filter(|&v| v > 0 && v <= data.len())
            .ok_or("Invalid uniform probe prefix")?;
        let mut atlas = vec![0; len];
        for (id, tile) in data[..len].chunks_exact(side * pitch).enumerate() {
            for (line, row) in tile.chunks_exact(pitch).enumerate() {
                let start = ((id / width * side + line) * width + id % width) * pitch;
                atlas[start..start + pitch].copy_from_slice(row);
            }
        }
        Ok(atlas)
    }

    /// Transpose GPU records into uniform atlas planes without assigning padded adaptive cells to tiles.
    fn record_probe_sh(
        &mut self,
        grid: [u32; 2],
        side: u32,
        pass: usize,
        data: &[u8],
    ) -> Result<(), String> {
        let [width, height] = grid.map(|v| v as usize);
        let side = side as usize;
        if width == 0 || height == 0 || !(1..=16).contains(&side) {
            return Err(format!(
                "Invalid probe shape {grid:?} with {side} directions per axis"
            ));
        }
        let count = width.checked_mul(height).ok_or("Probe grid overflow")?;
        let capacity = count.checked_add(count / 2).ok_or("Probe count overflow")?;
        let expected = capacity
            .checked_mul(8 * (14 + side * side))
            .ok_or("Probe record size overflow")?;
        if data.len() != expected {
            return Err(format!(
                "Expected {expected} bytes for probe layout, got {}",
                data.len()
            ));
        }
        let block = capacity * 7 * 8;
        let records = &data[block..2 * block];
        let samples = &data[2 * block..];
        let mut ambient = Vec::with_capacity(count * 8);
        let mut directional = vec![0; count * 48];
        let radiance = Self::probe_tiles(samples, grid, side, 8)
            .map_err(|e| format!("Arrange integrated directions: {e}"))?;
        for id in 0..count {
            let row = id / width;
            let column = id % width;
            let coefficients = &records[id * 56..][..56];
            ambient.extend_from_slice(&coefficients[..8]);
            for band in 0..6 {
                let dst = ((row * 6 + band) * width + column) * 8;
                directional[dst..dst + 8].copy_from_slice(&coefficients[(band + 1) * 8..][..8]);
            }
        }
        for (name, factors, payload) in [
            ("ScreenProbeRadianceSHAmbient", [1, 1], ambient),
            ("ScreenProbeRadianceSHDirectional", [6, 1], directional),
            ("ScreenProbeFilteredRadiance", [side, side], radiance),
        ] {
            let extent = [(width * factors[0]) as u32, (height * factors[1]) as u32];
            let mut info = FResource::new(name, "PF_FloatRGBA", extent);
            info.pass = pass;
            self.record(&info, &payload)
                .map_err(|e| format!("Write {name} atlas: {e}"))?;
        }
        Ok(())
    }

    /// Export one version with a preview and finite value range for inspection.
    fn record(&mut self, r: &FResource, bytes: &[u8]) -> Result<(), String> {
        let uid = pointer(0x10000 + self.descriptors.len());
        let typed = stride(&r.format);
        let sub = if typed.is_some() {
            format!("{uid}.mip0")
        } else {
            uid.clone()
        };
        let file = format!("Resources/{sub}.v{}.bin", pointer(r.pass));
        fs::write(self.root.join(&file), bytes).map_err(|e| format!("Save {file}: {e}"))?;
        let [w, h] = r.extent;
        let mut desc = json!({"Name":r.name,"UniqueResourceName":uid,"ByteSize":bytes.len(),"Format":r.format,
            "ExtentX":w,"ExtentY":h,"Depth":r.depth,"NumMips":1,"NumSamples":1,"ArraySize":1,
            "File":file,"Subresource":sub,"Pass":r.pass,"Flags":[]});
        if r.format == "ReflectionHistory"
            && matches!(r.name.as_str(), "ReflectionResolve" | "ReflectionTemporal")
        {
            let offset = if r.name == "ReflectionResolve" {
                12
            } else {
                (w as usize)
                    .checked_mul(h as usize)
                    .and_then(|n| n.checked_mul(16))
                    .and_then(|n| n.checked_add(4))
                    .ok_or("Reflection moment offset overflow")?
            };
            let raw = bytes
                .get(offset..)
                .and_then(|tail| tail.first_chunk::<4>())
                .ok_or("Missing reflection history pre-exposure")?;
            let exposure = f32::from_le_bytes(*raw);
            if !exposure.is_finite() || exposure <= 0. {
                return Err(format!("Invalid reflection pre-exposure {exposure}"));
            }
            desc["PreExposure"] = json!(exposure);
        }
        if let Some(side) = r.probe_width {
            desc["ProbeDirectionWidth"] = json!(side);
        }
        if r.pass == 0 {
            desc["Source"] = json!("ExternalCPU");
        }
        if let Some(step) = typed {
            let h = h
                .checked_mul(r.depth)
                .ok_or("Volume preview height overflow")?;
            let count = w as usize * h as usize;
            let payload = bytes
                .get(..count * step)
                .ok_or_else(|| format!("Short {} for {w}x{h} at {step} bytes", r.name))?;
            let mut rgb = Vec::with_capacity(count * 3);
            let mut minimum = f32::INFINITY;
            let mut maximum = f32::NEG_INFINITY;
            let depth = r.format == "PF_R32_FLOAT";
            let hdr = matches!(
                r.format.as_str(),
                "PF_FloatRGBA"
                    | "PF_FloatR11G11B10"
                    | "PF_FloatRGB"
                    | "PF_A32B32G32R32F"
                    | "ReflectionHistory"
                    | "ReflectionTrace"
                    | "LightingPair"
            ) && !matches!(
                r.name.as_str(),
                "GBufferA"
                    | "Tonemap"
                    | "FXAA"
                    | "Composite.Primitives"
                    | "ViewFamilyTexture"
                    | "CombineLUTs"
                    | "ScreenSpaceBentNormal"
            );
            let bent = r.format == "PF_R32_UINT"
                && matches!(
                    r.name.as_str(),
                    "ScreenSpaceBentNormal"
                        | "TemporalScreenSpaceBentNormal"
                        | "ScreenSpaceBentNormalHistory"
                );
            for item in payload.chunks_exact(step) {
                let rgba = if bent {
                    let word = u32::from_le_bytes(
                        item.try_into()
                            .map_err(|e| format!("Decode bent normal preview: {e}"))?,
                    );
                    [
                        (word >> 21) as f32 / 2047.,
                        ((word >> 10) & 2047) as f32 / 2047.,
                        (word & 1023) as f32 / 1023.,
                        1.,
                    ]
                } else {
                    pixel(&r.format, item).ok_or("Invalid preview pixel")?
                };
                for v in &rgba[..3] {
                    if v.is_finite() {
                        minimum = minimum.min(*v);
                        maximum = maximum.max(*v);
                    }
                    let a = v.max(0.);
                    let encoded = if r.format == "PF_R16G16_UINT" {
                        a / 65535.
                    } else if depth {
                        a.sqrt()
                    } else if hdr {
                        (a / (1. + a)).sqrt()
                    } else {
                        a
                    };
                    rgb.push((encoded * 255.).round() as u8);
                }
            }
            let image = format!("Previews/{}.png", r.name);
            preview(&self.root.join(&image), [w, h], &rgb)
                .map_err(|e| format!("Preview {}: {e}", r.name))?;
            desc["Preview"] = json!(image);
            desc["Range"] = json!([minimum, maximum]);
            desc["Desc"] = json!("FRDGTextureDesc");
            desc["Type"] = json!(if r.depth > 1 {
                "Texture3D"
            } else {
                "Texture2D"
            });
            if r.name == "SlateOutputTexture" {
                fs::copy(
                    self.root.join(&image),
                    self.root.join("Base/Screenshot.png"),
                )
                .map_err(|e| format!("Publish final color: {e}"))?;
            }
        } else {
            desc["Desc"] = json!("FRDGBufferDesc");
            if r.format == "FRayTracingInstanceDescriptor" {
                desc["Name"] = json!("FRayTracingScene::InstanceBuffer");
            }
            let stride = match r.format.as_str() {
                "StructuredFloat4" | "StructuredUint4" => 16,
                "StructuredUint2" => 8,
                "FRayTracingInstanceDescriptor" => 64,
                "FLumenPackedLight" => 144,
                _ => 4,
            };
            desc["BytesPerElement"] = json!(stride);
            desc["NumElements"] = json!(bytes.len() / stride);
            desc["Usage"] = if r.format == "ByteAddressBuffer" {
                json!(["ByteAddressBuffer", "ShaderResource"])
            } else {
                json!(["StructuredBuffer"])
            };
            if matches!(
                r.name.as_str(),
                "EyeAdaptationBuffer" | "PreviousEyeAdaptationBuffer"
            ) {
                let state = FEyeAdaptationBuffer::read(bytes)
                    .map_err(|e| format!("Exposure metadata: {e}"))?;
                desc["Metering"] = json!({"Exposure":state.exposure,"Target":state.target,"AverageSceneLuminance":state.luminance,"Compensation":state.compensation,"LocalExposure":state.local_exposure});
            }
        }
        self.descriptors.push(desc);
        Ok(())
    }

    /// Link each resource version to its producer and write a self-contained offline viewer.
    pub fn finish(self, passes: &[FPass]) -> Result<(), String> {
        let base = self.root.join("Base");
        if !self.graph_passes.is_empty() {
            let bytes = serde_json::to_vec(&self.graph_passes)
                .map_err(|e| format!("Encode render graph: {e}"))?;
            fs::write(base.join("RenderGraph.json"), bytes)
                .map_err(|e| format!("Write render graph: {e}"))?;
        }
        let mut events = Vec::new();
        let mut timings = Vec::new();
        for (i, pass) in passes.iter().enumerate() {
            let mut path = pass.path.split('/').rev();
            let name = path.next().ok_or("Invalid event path")?;
            let scopes: Vec<_> = path.collect();
            let outputs: Vec<_> = self
                .descriptors
                .iter()
                .filter(|d| d["Pass"] == i + 1)
                .map(|d| &d["Subresource"])
                .collect();
            let inputs: Vec<_> = self
                .descriptors
                .iter()
                .filter(|d| pass.inputs.iter().any(|s| d["Name"] == s.as_str()))
                .map(|d| &d["Subresource"])
                .collect();
            let event = json!({"Id":i,"Pointer":pointer(i+1),"EventName":name,"ParentEventScopes":scopes,
                "Pipeline":"Graphics","IsAsyncCompute":false,"InputResources":inputs,"OutputResources":outputs,
                "GPUDurationMs":pass.gpu_ms,"Status":"Executed","Bindings":pass.inputs});
            timings.push(json!({"EventName":name,"FullPath":pass.path,"GPUDurationMs":pass.gpu_ms,"Depth":scopes.len()+1,"Queue":"Graphics"}));
            fs::write(
                self.root.join(format!("Passes/{}.json", pointer(i + 1))),
                event.to_string(),
            )
            .map_err(|e| format!("Write {name}: {e}"))?;
            events.push(event);
        }
        stream(&base.join("Passes.json"), &events).map_err(|e| format!("Pass stream: {e}"))?;
        stream(&base.join("ResourceDescs.json"), &self.descriptors)
            .map_err(|e| format!("Resource stream: {e}"))?;
        // HDR surfaces stay scene-linear even when Lumen compresses samples in the exposed domain.
        let history = self
            .descriptors
            .iter()
            .find(|r| r["Name"] == "PreviousEyeAdaptationBuffer");
        let exposure = history
            .and_then(|r| r["Metering"]["Exposure"].as_f64())
            .filter(|&v| v > 0.)
            .unwrap_or(1.);
        let info = json!({"RHI":"D3D12","Platform":"Windows","PreExposure":1.0,"LightingPreExposure":exposure,"HasExposureHistory":history.is_some(),"PassCount":events.len(),"ResourceCount":self.descriptors.len()});
        fs::write(base.join("Infos.json"), info.to_string())
            .map_err(|e| format!("Frame info: {e}"))?;
        fs::write(base.join("PassTimings.json"), json!(timings).to_string())
            .map_err(|e| format!("Frame timings: {e}"))?;
        let index = json!({"passes":events,"resources":self.descriptors}).to_string();
        let html =
            include_str!("DumpGPU.html").replace("/*FRAME*/", &index.replace('<', "\\u003c"));
        fs::write(self.root.join("DumpGPU.html"), html)
            .map_err(|e| format!("Frame viewer: {e}"))?;
        fs::write(base.join("Status.txt"), "ok").map_err(|e| format!("Complete capture: {e}"))
    }
}

/// Scale weighted bin counts consistently for tile and atomic captures.
fn histogram_preview(totals: &[u64; 64]) -> Vec<u8> {
    let peak = totals.iter().copied().max().unwrap_or(0).max(1);
    let mut bars = Vec::with_capacity(64 * 128);
    for row in (1..=128u128).rev() {
        bars.extend(totals.map(|v| {
            if u128::from(v) * 128 >= u128::from(peak) * row {
                255
            } else {
                0
            }
        }));
    }
    bars
}
