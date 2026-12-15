use super::Outcome;
use render_core::dump_gpu;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
};

struct Frame {
    folder: PathBuf,
    passes: Vec<Value>,
    resources: Vec<Value>,
    view: Option<[usize; 2]>,
}

struct Surface {
    bytes: Vec<u8>,
    format: String,
    stride: usize,
    width: usize,
    height: usize,
    active: [usize; 2],
    pass: String,
}

/// Read UE's concatenated JSON objects without rewriting string contents.
fn read_stream(path: &Path) -> Outcome<Vec<Value>> {
    let data = fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let input = data.strip_prefix(&[239, 187, 191]).unwrap_or(&data);
    serde_json::Deserializer::from_slice(input)
        .into_iter()
        .collect::<Result<_, _>>()
        .map_err(|e| format!("Parse {}: {e}", path.display()))
}

/// Extract the viewport before allocation padding from a native post-process event.
fn view_extent(name: &str) -> Option<[usize; 2]> {
    let dims = name.strip_prefix("Tonemap ")?.split_whitespace().next()?;
    let (x, y) = dims.split_once('x')?;
    Some([x.parse().ok()?, y.parse().ok()?])
}

/// Normalize the public resource names shared by the two render graphs.
fn semantic(name: &str) -> &str {
    match name {
        "SceneDepthZ" => "SceneDepth",
        "Lumen.ScreenProbeGather.ShortRangeAO" => "ScreenSpaceBentNormal",
        "Lumen.ScreenProbeGather.DiffuseIndirect" => "DiffuseIndirect",
        "Lumen.ScreenProbeGather.RoughSpecularIndirect" => "RoughSpecularIndirect",
        "Lumen.Reflections.TraceRadiance" => "ReflectionWorld",
        "Lumen.Reflections.ResolvedSpecularIndirect" => "ReflectionResolve",
        "Translucency.AfterDOF.Color" => "Translucency",
        "EyeAdaptationBuffer" => "EyeAdaptation",
        n if n.starts_with("SlateOutputTexture") => "SlateOutputTexture",
        n => n,
    }
}

impl Frame {
    /// Require completed metadata before looking up pass versions.
    fn open(dir: &str) -> Outcome<Self> {
        let folder = PathBuf::from(dir);
        let base = folder.join("Base");
        let status = fs::read_to_string(base.join("Status.txt"))
            .map_err(|e| format!("Read capture status {dir}: {e}"))?;
        if status.trim() != "ok" {
            return Err(format!("Incomplete GPU frame {dir}: {status}"));
        }
        let resources = read_stream(&base.join("ResourceDescs.json"))
            .map_err(|e| format!("Read descriptors: {e}"))?;
        let passes =
            read_stream(&base.join("Passes.json")).map_err(|e| format!("Read event graph: {e}"))?;
        let view = passes
            .iter()
            .find_map(|p| view_extent(p["EventName"].as_str()?));
        Ok(Self {
            folder,
            passes,
            resources,
            view,
        })
    }

    /// Select the producer explicitly for multiply-written geometry and exposure resources.
    fn locate(&self, name: &str) -> Option<(&Value, String, String)> {
        let mut best = None;
        let mut rank = None;
        for d in &self.resources {
            let Some(label) = d["Name"].as_str() else {
                continue;
            };
            if semantic(label) != name {
                continue;
            }
            let uid = d["UniqueResourceName"].as_str()?;
            if !uid.bytes().all(|b| b.is_ascii_hexdigit()) {
                continue;
            }
            let array = format!("{uid}.[0].mip0");
            let single = if d["Desc"] == "FRDGTextureDesc" {
                format!("{uid}.mip0")
            } else {
                uid.to_owned()
            };
            for (index, p) in self.passes.iter().enumerate() {
                let Some(sub) = p["OutputResources"].as_array().and_then(|outputs| {
                    outputs
                        .iter()
                        .filter_map(Value::as_str)
                        .find(|&s| s == single || s == array)
                }) else {
                    continue;
                };
                let event = p["EventName"].as_str()?;
                let ptr = p["Pointer"].as_str()?;
                if !ptr.bytes().all(|b| b.is_ascii_hexdigit()) {
                    continue;
                }
                let path = format!("{sub}.v{ptr}.bin");
                let preferred = match name {
                    "GBufferA" | "GBufferB" | "GBufferC" | "GBufferD" => {
                        event == "ShadeGBufferCS" || event.starts_with("BasePass")
                    }
                    "SceneDepth" => {
                        event.starts_with("Emit Scene Depth") || event.starts_with("DepthPass")
                    }
                    "EyeAdaptation" => event.contains("EyeAdaptation"),
                    "SceneColor" => event.contains("ComposeTranslucency"),
                    _ => false,
                };
                let score = (preferred, d["ExtentX"].as_u64().unwrap_or(0), index);
                if rank.is_none_or(|r| score > r)
                    && self.folder.join("Resources").join(&path).is_file()
                {
                    best = Some((d, path, event.to_owned()));
                    rank = Some(score);
                }
            }
        }
        best
    }

    /// Load a validated texture version, keeping allocation and view dimensions separate.
    fn surface(&self, name: &str) -> Outcome<Option<Surface>> {
        let Some((desc, file, pass)) = self.locate(name) else {
            return Ok(None);
        };
        let path = self.folder.join("Resources").join(file);
        let mut bytes = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let mut format = desc["Format"].as_str().unwrap_or_default().to_owned();
        let mut width = desc["ExtentX"].as_u64().unwrap_or(0) as usize;
        let mut height = desc["ExtentY"].as_u64().unwrap_or(0) as usize;
        if name == "ScreenSpaceBentNormal" && format == "PF_R32_UINT" {
            let mut rgb = Vec::with_capacity(bytes.len() * 4);
            for word in bytes.as_chunks::<4>().0 {
                let bits = u32::from_le_bytes(*word);
                let channels = [
                    (bits >> 21) as f32 / 2047.,
                    ((bits >> 10) & 2047) as f32 / 2047.,
                    (bits & 1023) as f32 / 1023.,
                    1.,
                ];
                rgb.extend(channels.into_iter().flat_map(f32::to_le_bytes));
            }
            bytes = rgb;
            format = "PF_A32B32G32R32F".into();
        }
        if name == "EyeAdaptation" {
            let offset = if format.is_empty() { 0 } else { 4 };
            bytes = bytes
                .get(offset..offset + 4)
                .ok_or("Missing exposure multiplier")?
                .to_vec();
            format = "PF_R32_FLOAT".into();
            width = 1;
            height = 1;
        }
        let Some(stride) = dump_gpu::stride(&format) else {
            return Ok(None);
        };
        let required = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(stride))
            .ok_or("Texture size overflow")?;
        if required == 0 || bytes.len() < required {
            return Err(format!(
                "Invalid {name} extent {width}x{height} for {} bytes",
                bytes.len()
            ));
        }
        let active = self
            .view
            .filter(|&[x, y]| {
                x > 0 && y > 0 && x <= width && y <= height && width - x < 8 && height - y < 8
            })
            .unwrap_or([width, height]);
        Ok(Some(Surface {
            bytes,
            format,
            stride,
            width,
            height,
            active,
            pass,
        }))
    }
}

/// Decode material base color into scene-linear space before comparison.
fn linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

impl Surface {
    /// Map pixel centers to a shared view when the primary and full-resolution targets differ.
    fn sample(&self, x: usize, y: usize, size: [usize; 2]) -> Outcome<[f32; 4]> {
        let sx = (2 * x + 1) * self.active[0] / (2 * size[0]);
        let sy = (2 * y + 1) * self.active[1] / (2 * size[1]);
        let start = (sy * self.width + sx) * self.stride;
        dump_gpu::pixel(&self.format, &self.bytes[start..])
            .ok_or_else(|| format!("Invalid {} pixel at {sx},{sy}", self.format))
    }
}

/// Report native-channel and linear errors with explicit sampling information.
fn measure(name: &str, left: &Surface, right: &Surface) -> Outcome<()> {
    let [w, h] = left.active;
    let mut sum = [0f64; 3];
    let mut squared = 0.;
    let mut bias = [0f64; 3];
    let mut linear_sum = 0.;
    let mut linear_squared = 0.;
    let mut count = 0u64;
    let reflection = matches!(
        name,
        "ReflectionWorld" | "ReflectionResolve" | "ReflectionScreen"
    );
    let valid = |surface: &Surface, rgb: [f32; 4]| {
        rgb[..3] != [65024., 65024., 64512.]
            && (!matches!(
                surface.format.as_str(),
                "ReflectionTrace" | "ReflectionHistory"
            ) || rgb[3] > 0.)
    };
    for y in 0..h {
        for x in 0..w {
            let a = left
                .sample(x, y, [w, h])
                .map_err(|e| format!("Reference: {e}"))?;
            let b = right
                .sample(x, y, [w, h])
                .map_err(|e| format!("Candidate: {e}"))?;
            if reflection && (!valid(left, a) || !valid(right, b)) {
                continue;
            }
            for channel in 0..3 {
                let (l, r) = (a[channel], b[channel]);
                if !l.is_finite() || !r.is_finite() {
                    return Err(format!("{name} non-finite at {x},{y}"));
                }
                let diff = f64::from(r) - f64::from(l);
                sum[channel] += diff.abs();
                bias[channel] += diff;
                squared += diff * diff;
                let delta = match name {
                    "GBufferC" | "SlateOutputTexture" | "Tonemap" => {
                        f64::from(linear(r) - linear(l))
                    }
                    "GBufferA" => diff * 2.,
                    _ => diff,
                };
                linear_sum += delta.abs();
                linear_squared += delta * delta;
            }
            count += 1;
        }
    }
    if count == 0 {
        return Err(format!("No shared valid pixels for {name}"));
    }
    let n = count as f64 * 3.;
    let sampled = if left.active == right.active {
        "exact"
    } else {
        "nearest"
    };
    eprintln!(
        "{name} {} {}x{} -> {} {}x{} view {w}x{h} {sampled} valid={count} MAE={:.7} RMSE={:.7} linear_MAE={:.7} linear_RMSE={:.7} bias={:.6?} channel_MAE={:.6?}",
        left.pass,
        left.width,
        left.height,
        right.pass,
        right.width,
        right.height,
        sum.iter().sum::<f64>() / n,
        (squared / n).sqrt(),
        linear_sum / n,
        (linear_squared / n).sqrt(),
        bias.map(|v| v / count as f64),
        sum.map(|v| v / count as f64)
    );
    if name == "EyeAdaptation" {
        eprintln!(
            "Exposure multiplier {:?} -> {:?}",
            left.sample(0, 0, [1, 1])
                .map_err(|e| format!("Reference exposure: {e}"))?[0],
            right
                .sample(0, 0, [1, 1])
                .map_err(|e| format!("Candidate exposure: {e}"))?[0]
        );
    }
    Ok(())
}

/// Compare the intersection of named outputs and identify unavailable stages explicitly.
pub(super) fn compare(args: &[String]) -> Outcome<()> {
    let left = Frame::open(&args[0]).map_err(|e| format!("Reference frame: {e}"))?;
    let right = Frame::open(&args[1]).map_err(|e| format!("Candidate frame: {e}"))?;
    let mut compared = 0;
    let names = if let Some(one) = args.get(2) {
        vec![one.as_str()]
    } else {
        right
            .resources
            .iter()
            .filter_map(|d| d["Name"].as_str().map(semantic))
            .collect()
    };
    for name in names {
        let Some(a) = left
            .surface(name)
            .map_err(|e| format!("Reference {name}: {e}"))?
        else {
            eprintln!("{name} missing compatible reference output");
            continue;
        };
        let Some(b) = right
            .surface(name)
            .map_err(|e| format!("Candidate {name}: {e}"))?
        else {
            eprintln!("{name} missing compatible candidate output");
            continue;
        };
        measure(name, &a, &b).map_err(|e| format!("Compare {name}: {e}"))?;
        compared += 1;
    }
    if compared == 0 {
        return Err("No comparable GPU resource versions".into());
    }
    eprintln!("Compared {compared} GPU resources");
    Ok(())
}
