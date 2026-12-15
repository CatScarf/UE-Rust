use super::{Outcome, Value, read_stream};
use std::{fs, path::Path};

/// Identify pass and metadata files only through opaque RDG pointer tokens.
pub(super) fn token<'a>(pass: &'a Value, key: &str) -> Outcome<&'a str> {
    pass[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| format!("Invalid {key} in {}", pass["EventName"]))
}

/// Extract a named shader scalar using its capture-specific uniform layout.
fn scalar(root: &Path, pass: &Value, name: &str) -> Outcome<Option<f32>> {
    let layout =
        token(pass, "ParametersMetadata").map_err(|e| format!("Resolve {name} layout: {e}"))?;
    let path = root
        .join("StructuresMetadata")
        .join(format!("{layout}.json"));
    let metadata = read_stream(&path).map_err(|e| format!("Inspect {name}: {e}"))?;
    let Some(member) = metadata
        .iter()
        .filter_map(|v| v["Members"].as_array())
        .flatten()
        .find(|m| m["Name"] == name && m["BaseType"] == "UBMT_FLOAT32")
    else {
        return Ok(None);
    };
    let offset = member["Offset"]
        .as_u64()
        .and_then(|i| usize::try_from(i).ok())
        .ok_or_else(|| format!("Missing offset for {name}"))?;
    let id = token(pass, "Parameters").map_err(|e| format!("Resolve {name} uniform: {e}"))?;
    let file = root.join("Structures").join(format!("{id}.bin"));
    let bytes = fs::read(&file).map_err(|e| format!("Read {} for {name}: {e}", file.display()))?;
    let word = bytes
        .get(offset..)
        .and_then(|data| data.first_chunk::<4>())
        .ok_or_else(|| format!("Truncated {name} at {offset} in {}", file.display()))?;
    let value = f32::from_le_bytes(*word);
    if !value.is_finite() || value <= 0. {
        return Err(format!("Invalid {name} value {value}"));
    }
    Ok(Some(value))
}

/// Resolve the cache scale from the writer of the selected source atlas.
pub(super) fn cached_lighting(frame: &super::Frame) -> Outcome<Option<f32>> {
    if !frame.folder.join("StructuresMetadata").is_dir() {
        return Ok(None);
    }
    let Some((_, file, _)) = frame.locate("RadianceCacheSource") else {
        return Ok(None);
    };
    let Some((_, suffix)) = file.split_once(".v") else {
        return Ok(None);
    };
    let Some(pointer) = suffix.strip_suffix(".bin") else {
        return Ok(None);
    };
    let Some(pass) = frame.passes.iter().find(|p| p["Pointer"] == pointer) else {
        return Ok(None);
    };
    scalar(&frame.folder, pass, "CachedLightingPreExposure")
        .map_err(|e| format!("Read radiance cache exposure: {e}"))
}

/// Recover the view multiplier from temporal reprojection and the previous probe PDF.
pub(super) fn resolve(root: &Path, passes: &[Value]) -> Outcome<Option<f32>> {
    let info = root.join("Base/Infos.json");
    if info.is_file() {
        let entries = read_stream(&info).map_err(|e| format!("Read capture information: {e}"))?;
        if let Some(scale) = entries.iter().find_map(|v| v["PreExposure"].as_f64()) {
            return checked(scale as f32).map_err(|e| format!("Frame metadata: {e}"));
        }
    }
    if !root.join("StructuresMetadata").is_dir() {
        return Ok(None);
    }
    let mut inverse = None;
    let mut ratio = None;
    for pass in passes {
        let Some(event) = pass["EventName"].as_str() else {
            continue;
        };
        if event.starts_with("ComputeLightingPDF") && inverse.is_none() {
            inverse = scalar(root, pass, "PrevInvPreExposure")
                .map_err(|e| format!("Probe PDF parameters: {e}"))?;
        }
        if event.starts_with("TemporalReprojection") || event == "TemporalAccumulation" {
            let current = scalar(root, pass, "PrevSceneColorPreExposureCorrection")
                .map_err(|e| format!("Temporal lighting parameters: {e}"))?;
            if current.is_some() {
                ratio = current;
            }
        }
        if let (Some(inv), Some(relative)) = (inverse, ratio) {
            return checked(relative / inv).map_err(|e| format!("Temporal exposure: {e}"));
        }
    }
    Ok(None)
}

/// Follow the nested RDG eye adaptation layout without assuming C++ field offsets.
pub(super) fn eye_scalars(root: &Path, pass: &Value) -> Outcome<serde_json::Map<String, Value>> {
    let mut id = token(pass, "ParametersMetadata")
        .map_err(|e| format!("Exposure layout: {e}"))?
        .to_owned();
    let pointer = token(pass, "Parameters").map_err(|e| format!("Exposure values: {e}"))?;
    let bytes = fs::read(root.join("Structures").join(format!("{pointer}.bin")))
        .map_err(|e| format!("Read exposure uniforms: {e}"))?;
    let mut base = 0usize;
    let mut fields = serde_json::Map::new();
    for child in [Some("EyeAdaptation"), Some("Scalars"), None] {
        let file = root.join("StructuresMetadata").join(format!("{id}.json"));
        let items = read_stream(&file).map_err(|e| format!("Load exposure metadata {id}: {e}"))?;
        let mut members = items
            .iter()
            .filter_map(|v| v["Members"].as_array())
            .flatten();
        let offset = |m: &Value| {
            m["Offset"]
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .and_then(|v| v.checked_add(base))
                .ok_or_else(|| format!("Invalid offset for {}", m["Name"]))
        };
        if let Some(name) = child {
            let Some(member) = members.find(|m| m["Name"] == name) else {
                return Ok(fields);
            };
            id = token(member, "StructMetadata")
                .map_err(|e| format!("Locate {name}: {e}"))?
                .to_owned();
            base = offset(member).map_err(|e| format!("Nested {name}: {e}"))?;
        } else {
            for m in members.filter(|m| m["BaseType"] == "UBMT_FLOAT32") {
                let name = m["Name"].as_str().ok_or("Unnamed exposure scalar")?;
                let at = offset(m).map_err(|e| format!("Exposure parameter: {e}"))?;
                let count = m["NumColumns"]
                    .as_u64()
                    .filter(|n| (1..=4).contains(n))
                    .ok_or_else(|| format!("Invalid exposure component count for {name}"))?
                    as usize;
                let raw = bytes
                    .get(at..)
                    .and_then(|row| row.get(..4 * count))
                    .ok_or_else(|| format!("Missing exposure value {name}"))?;
                let values: Vec<_> = raw
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|word| Value::from(f32::from_le_bytes(*word)))
                    .collect();
                let entry = if count == 1 {
                    values[0].clone()
                } else {
                    Value::Array(values)
                };
                fields.insert(name.to_owned(), entry);
            }
        }
    }
    Ok(fields)
}

/// Convert the previous frame's inverse exposure independently of the current view.
pub(super) fn previous_scene_exposure(root: &Path, passes: &[Value]) -> Outcome<Option<f32>> {
    if !root.join("StructuresMetadata").is_dir() {
        return Ok(None);
    }
    for pass in passes {
        if pass["EventName"]
            .as_str()
            .is_some_and(|s| s.starts_with("ComputeLightingPDF"))
            && let Some(inverse) = scalar(root, pass, "PrevInvPreExposure")
                .map_err(|e| format!("Read screen history exposure: {e}"))?
        {
            return checked(inverse.recip()).map_err(|e| format!("Validate prior exposure: {e}"));
        }
    }
    Ok(None)
}

/// Reject invalid capture scales before converting any HDR samples.
fn checked(scale: f32) -> Outcome<Option<f32>> {
    if scale.is_finite() && scale > 0. {
        Ok(Some(scale))
    } else {
        Err(format!("Invalid pre-exposure {scale}"))
    }
}
