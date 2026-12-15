use super::{Frame, Outcome, Surface};
use std::fs;

struct Probe {
    position: [f32; 3],
    level: u32,
    slot: usize,
}

/// Resolve the allocation counter from the same producer as the selected trace list.
fn trace_count(frame: &Frame, file: &str) -> Outcome<usize> {
    let (_, suffix) = file.split_once(".v").ok_or("Missing cache version")?;
    let pointer = suffix
        .strip_suffix(".bin")
        .ok_or("Invalid cache trace extension")?;
    let pass = frame
        .passes
        .iter()
        .find(|p| p["Pointer"] == pointer)
        .ok_or("Missing allocation pass")?;
    let outputs = pass["OutputResources"]
        .as_array()
        .ok_or("Missing allocation outputs")?;
    let id = frame
        .resources
        .iter()
        .filter(|r| r["Name"] == "Lumen.RadianceCache.ProbeTraceAllocator")
        .filter_map(|r| r["UniqueResourceName"].as_str())
        .find(|id| {
            id.bytes().all(|b| b.is_ascii_hexdigit())
                && outputs.iter().any(|o| o.as_str() == Some(*id))
        })
        .ok_or("Missing matching cache trace counter")?;
    let path = frame
        .folder
        .join("Resources")
        .join(format!("{id}.v{suffix}"));
    let bytes = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let word = bytes
        .first_chunk::<4>()
        .ok_or("Short cache trace allocator")?;
    Ok(u32::from_le_bytes(*word) as usize)
}

/// Read translated centers and atlas slots, ignoring unused allocation tails.
fn positions(frame: &Frame) -> Outcome<Vec<Probe>> {
    let Some((desc, file, _)) = frame.locate("ProbeTraceData") else {
        return Ok(Vec::new());
    };
    let count = if desc["Desc"] == "FRDGBufferDesc" {
        trace_count(frame, &file).map_err(|e| format!("Trace allocation: {e}"))?
    } else {
        desc["ExtentX"]
            .as_u64()
            .ok_or("Missing cache probe count")? as usize
    };
    let path = frame.folder.join("Resources").join(file);
    let bytes = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let records = bytes
        .as_chunks::<16>()
        .0
        .get(..count)
        .ok_or("Truncated cache positions")?;
    let mut probes = Vec::with_capacity(count);
    for record in records {
        let [x, y, z, key] = record.as_chunks::<4>().0 else {
            return Err("Invalid center stride".into());
        };
        let position = [*x, *y, *z].map(f32::from_le_bytes);
        let bits = u32::from_le_bytes(*key);
        if !position.iter().all(|x| x.is_finite()) {
            return Err("Non-finite probe center".into());
        }
        probes.push(Probe {
            position,
            level: (bits >> 24) & 7,
            slot: (bits & 0xffffff) as usize,
        });
    }
    Ok(probes)
}

/// Extract the unpadded 32-square directions for each common world cell.
fn gather(field: &mut Surface, slots: impl Iterator<Item = usize>, name: &str) -> Outcome<()> {
    let native = field.width != 32;
    let side = if native && name == "RadianceCache" {
        34
    } else {
        32
    };
    let border = (side - 32) / 2;
    if !field.width.is_multiple_of(side) || !field.height.is_multiple_of(side) {
        return Err(format!(
            "Invalid {name} atlas {}x{}",
            field.width, field.height
        ));
    }
    let columns = field.width / side;
    let mut values = Vec::new();
    let mut count = 0;
    for slot in slots {
        if slot >= columns * (field.height / side) {
            return Err(format!("Invalid {name} slot {slot}"));
        }
        let x = slot % columns * side + border;
        let y = slot / columns * side + border;
        for row in y..y + 32 {
            let start = (row * field.width + x) * field.stride;
            let data = &field.bytes[start..start + 32 * field.stride];
            if name == "DepthProbeAtlasTexture" {
                if field.format != "PF_R16_UINT" {
                    return Err(format!("Expected packed depth, got {}", field.format));
                }
                for raw in data.as_chunks::<2>().0 {
                    let bits = u16::from_le_bytes(*raw);
                    let distance = if bits == u16::MAX {
                        65503.
                    } else {
                        render_core::dump_gpu::pixel("PF_R16F", &(bits & 0x7ffe).to_le_bytes())
                            .ok_or("Invalid probe distance")?[0]
                    };
                    values.extend_from_slice(&distance.to_le_bytes());
                }
            } else {
                values.extend_from_slice(data);
            }
        }
        count += 1;
    }
    if name == "DepthProbeAtlasTexture" {
        field.format = "PF_R32_FLOAT".into();
        field.stride = 4;
    }
    field.bytes = values;
    field.width = 32;
    field.height = count * 32;
    field.active = [field.width, field.height];
    field.pre_exposure = Some(if native { 1. / 16. } else { 1. });
    Ok(())
}

/// Pair translated positions within the rounding precision of the clipmap transform.
pub(super) fn align(
    left: &Frame,
    right: &Frame,
    a: &mut Surface,
    b: &mut Surface,
    name: &str,
) -> Outcome<bool> {
    let source = positions(left).map_err(|e| format!("Read reference world probes: {e}"))?;
    let target = positions(right).map_err(|e| format!("Read candidate world probes: {e}"))?;
    let mut pairs = Vec::new();
    for p in &source {
        if let Some(q) = target.iter().find(|q| {
            p.level == q.level
                && p.position
                    .iter()
                    .zip(q.position)
                    .all(|(x, y)| (x - y).abs() < 0.01)
        }) {
            pairs.push((p.slot, q.slot));
        }
    }
    eprintln!(
        "{name} matched {} world probes of {} reference updates and {} candidate slots",
        pairs.len(),
        source.len(),
        target.len()
    );
    if pairs.is_empty() {
        return Ok(false);
    }
    gather(a, pairs.iter().map(|p| p.0), name).map_err(|e| format!("Read reference atlas: {e}"))?;
    gather(b, pairs.iter().map(|p| p.1), name).map_err(|e| format!("Read candidate atlas: {e}"))?;
    Ok(true)
}
