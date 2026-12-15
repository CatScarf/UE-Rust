use super::{Outcome, Value, read_stream};
use std::{fs, path::Path};

/// Identify pass and metadata files only through opaque RDG pointer tokens.
fn token<'a>(pass: &'a Value, key: &str) -> Outcome<&'a str> {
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

/// Reject invalid capture scales before converting any HDR samples.
fn checked(scale: f32) -> Outcome<Option<f32>> {
    if scale.is_finite() && scale > 0. {
        Ok(Some(scale))
    } else {
        Err(format!("Invalid pre-exposure {scale}"))
    }
}
