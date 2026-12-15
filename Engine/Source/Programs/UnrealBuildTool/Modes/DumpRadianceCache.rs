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
fn positions(frame: &Frame, name: &str) -> Outcome<Vec<Probe>> {
    let Some((desc, file, _)) = frame.locate(name) else {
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

/// Validate the GPU work count against the independently exported allocation records.
fn validate_dispatches(frame: &Frame, updates: usize) -> Outcome<()> {
    let Some((desc, file, _)) = frame.locate("Lumen.RadianceCache.ProbeIndirectArgs") else {
        return Ok(());
    };
    if desc["Format"] != "PF_R32_UINT" {
        return Err("Probe dispatch arguments must be unsigned words".into());
    }
    let words =
        counters(frame, &file).map_err(|e| format!("Read indirect dispatch dimensions: {e}"))?;
    let (records, tail) = words.as_chunks::<3>();
    if records.len() != 3 || !tail.is_empty() {
        return Err(format!(
            "Expected three dispatch records, found {} words",
            words.len()
        ));
    }
    let count = u32::try_from(updates).map_err(|e| format!("Convert probe allocation: {e}"))?;
    let stages = [
        ("TraceProbes", 32u32),
        ("FilterProbes", 32),
        ("FixupBordersAndGenerateMips", 34),
    ];
    for ((stage, extent), actual) in stages.into_iter().zip(records) {
        let edge = extent.div_ceil(8);
        let expected = [edge, edge, count];
        if *actual != expected {
            return Err(format!(
                "{stage} dispatched {actual:?}, expected {expected:?} for {count} probe updates"
            ));
        }
    }
    Ok(())
}

/// Describe one padded octahedral probe in the physical radiance target.
struct ProbeTile<'a> {
    atlas: &'a Surface,
    origin: [usize; 2],
}

impl<'a> ProbeTile<'a> {
    const INTERIOR: usize = 32;
    const EXTENT: usize = Self::INTERIOR + 2;

    /// Validate the row pitch and slot before looking up any seam texels.
    fn from_slot(atlas: &'a Surface, slot: usize) -> Outcome<Self> {
        let side = Self::EXTENT;
        if !atlas.width.is_multiple_of(side)
            || !atlas.height.is_multiple_of(side)
            || atlas.width == 0
        {
            return Err(format!(
                "Invalid bordered atlas {}x{}",
                atlas.width, atlas.height
            ));
        }
        let columns = atlas.width / side;
        let row = slot / columns;
        if row >= atlas.height / side {
            return Err(format!("Missing probe tile {slot}"));
        }
        Ok(Self {
            atlas,
            origin: [slot % columns * side, row * side],
        })
    }

    /// Locate one encoded RGB texel without applying exposure or display conversion.
    fn texel(&self, [x, y]: [usize; 2]) -> Outcome<&[u8]> {
        let field = self.atlas;
        let address = ((self.origin[1] + y) * field.width + self.origin[0] + x) * field.stride;
        field
            .bytes
            .get(address..address + field.stride)
            .ok_or_else(|| format!("Short atlas row at {x},{y}"))
    }

    /// Check an edge sample against its opposite direction in the folded interior.
    fn compare(&self, edge: [usize; 2], inner: [usize; 2]) -> Outcome<()> {
        let expected = self
            .texel(inner)
            .map_err(|e| format!("Read interior {inner:?}: {e}"))?;
        let actual = self
            .texel(edge)
            .map_err(|e| format!("Read border {edge:?}: {e}"))?;
        if expected != actual {
            return Err(format!(
                "Border {edge:?} has {actual:02x?}, interior {inner:?} has {expected:02x?}"
            ));
        }
        Ok(())
    }

    /// Verify all four edges independently and the two-axis reflection at each corner.
    fn validate(&self) -> Outcome<()> {
        let n = Self::INTERIOR;
        let last = Self::EXTENT - 1;
        for i in 1..=n {
            let reflected = last - i;
            for (edge, inner) in [
                ([0, i], [1, reflected]),
                ([last, i], [n, reflected]),
                ([i, 0], [reflected, 1]),
                ([i, last], [reflected, n]),
            ] {
                self.compare(edge, inner)
                    .map_err(|e| format!("Octahedral edge: {e}"))?;
            }
        }
        for (edge, inner) in [
            ([0, 0], [n, n]),
            ([last, 0], [1, n]),
            ([0, last], [n, 1]),
            ([last, last], [1, 1]),
        ] {
            self.compare(edge, inner)
                .map_err(|e| format!("Octahedral corner: {e}"))?;
        }
        Ok(())
    }
}

/// Check only populated tiles before discarding the border for world-space comparison.
fn validate_borders(atlas: &Surface, probes: &[Probe]) -> Outcome<()> {
    if atlas.width == ProbeTile::INTERIOR {
        return Ok(());
    }
    for probe in probes {
        let tile = ProbeTile::from_slot(atlas, probe.slot)
            .map_err(|e| format!("Resolve slot {}: {e}", probe.slot))?;
        tile.validate().map_err(|e| {
            format!(
                "Invalid sky direction wrap at slot {} level {}: {e}",
                probe.slot, probe.level
            )
        })?;
    }
    Ok(())
}

/// Extract the unpadded 32-square directions for each common world cell.
fn gather(
    field: &mut Surface,
    slots: impl Iterator<Item = usize>,
    name: &str,
    mut flags: Option<&mut Vec<u16>>,
) -> Outcome<()> {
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
                    if let Some(out) = &mut flags {
                        out.push(bits)
                    }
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

    Ok(())
}

/// Decode a small RDG scheduling buffer, including its exact producer version.
fn counters(frame: &Frame, file: &str) -> Outcome<Vec<u32>> {
    let path = frame.folder.join("Resources").join(file);
    let bytes = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let (words, tail) = bytes.as_chunks::<4>();
    if !tail.is_empty() || words.is_empty() {
        return Err(format!("Invalid counter array {file}"));
    }
    Ok(words.iter().copied().map(u32::from_le_bytes).collect())
}

/// Resolve an RDG counter by input or output identity within one cache instance.
fn binding<'a>(
    frame: &'a Frame,
    pass: &serde_json::Value,
    side: &str,
    label: &str,
) -> Option<&'a str> {
    let ids = pass[side].as_array()?;
    frame
        .resources
        .iter()
        .filter(|r| r["Name"] == label)
        .filter_map(|r| r["UniqueResourceName"].as_str())
        .find(|id| {
            id.bytes().all(|b| b.is_ascii_hexdigit())
                && ids.iter().any(|key| key.as_str() == Some(*id))
        })
}

/// Find the latest writer of a buffer before a selected consumer.
pub(super) fn producer(frame: &Frame, before: usize, id: &str) -> Option<(usize, String)> {
    frame.passes[..before]
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, p)| {
            let ptr = p["Pointer"].as_str()?;
            if !ptr.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            p["OutputResources"]
                .as_array()?
                .iter()
                .any(|key| key.as_str() == Some(id))
                .then(|| (index, format!("{id}.v{ptr}.bin")))
        })
}

/// Follow the trace allocator back to its histogram without mixing translucency and screen probes.
fn native_schedule(frame: &Frame, file: &str) -> Option<(String, String, String)> {
    let (_, suffix) = file.split_once(".v")?;
    let ptr = suffix.strip_suffix(".bin")?;
    let index = frame.passes.iter().position(|p| p["Pointer"] == ptr)?;
    let pass = &frame.passes[index];
    let bucket = binding(
        frame,
        pass,
        "InputResources",
        "Lumen.RadianceCache.MaxUpdateBucket",
    )?;
    let limit = binding(
        frame,
        pass,
        "InputResources",
        "Lumen.RadianceCache.MaxTracesFromMaxUpdateBucket",
    )?;
    let (selection, bucket_file) = producer(frame, index, bucket)?;
    let (_, limit_file) = producer(frame, index, limit)?;
    let histogram = binding(
        frame,
        &frame.passes[selection],
        "InputResources",
        "Lumen.RadianceCache.PriorityHistogram",
    )?;
    let (_, histogram_file) = producer(frame, selection, histogram)?;
    Some((histogram_file, bucket_file, limit_file))
}

/// Report the selected trace budget in quarter-probe units for both capture layouts.
pub(super) fn report(frame: &Frame, label: &str) -> Outcome<()> {
    let Some((desc, file, _)) = frame.locate("ProbeTraceData") else {
        return Ok(());
    };
    let (histogram, bucket, limit, updates) = if desc["Desc"] == "FRDGBufferDesc" {
        let Some((h, b, l)) = native_schedule(frame, &file) else {
            return Ok(());
        };
        if [&h, &b, &l]
            .iter()
            .any(|f| !frame.folder.join("Resources").join(f).is_file())
        {
            return Ok(());
        }
        (
            counters(frame, &h).map_err(|e| format!("Priority bins: {e}"))?,
            counters(frame, &b).map_err(|e| format!("Selected tier: {e}"))?[0],
            counters(frame, &l).map_err(|e| format!("Selected cost: {e}"))?[0],
            trace_count(frame, &file).map_err(|e| format!("Read update count: {e}"))?,
        )
    } else {
        let (Some((_, h, _)), Some((_, b, _))) = (
            frame.locate("PriorityHistogram"),
            frame.locate("MaxUpdateBucket"),
        ) else {
            return Ok(());
        };
        let selection = counters(frame, &b).map_err(|e| format!("Priority threshold: {e}"))?;
        let [bucket, limit, ..] = selection.as_slice() else {
            return Err("Missing priority tier budget".into());
        };
        (
            counters(frame, &h).map_err(|e| format!("Cache priorities: {e}"))?,
            *bucket,
            *limit,
            desc["ExtentX"].as_u64().ok_or("Missing trace width")? as usize,
        )
    };
    validate_dispatches(frame, updates)
        .map_err(|e| format!("Validate {label} trace dispatches: {e}"))?;
    let tiers = histogram
        .get(..bucket as usize)
        .ok_or("Selected priority outside histogram")?;
    let before = tiers.iter().copied().map(u64::from).sum::<u64>();
    let demand = histogram.iter().copied().map(u64::from).sum::<u64>();
    let budget = before + u64::from(limit);
    eprintln!(
        "{label} radiance cache updates={updates} demand={demand} budget={budget} bucket={bucket} remainder={limit} histogram={histogram:?}"
    );
    Ok(())
}

/// Pair translated positions within the rounding precision of the clipmap transform.
pub(super) fn align(
    left: &Frame,
    right: &Frame,
    a: &mut Surface,
    b: &mut Surface,
    name: &str,
    mut report: Option<&mut super::cache_rays::CacheRays>,
) -> Outcome<bool> {
    if name != "DepthProbeAtlasTexture" {
        for (frame, surface) in [(left, &mut *a), (right, &mut *b)] {
            surface.pre_exposure = Some(if surface.width == 32 {
                1.
            } else {
                super::parameters::cached_lighting(frame)
                    .map_err(|e| format!("Read {name} scaling: {e}"))?
                    .unwrap_or(1. / 16.)
            });
        }
    }
    let source = positions(left, "ProbeTraceData")
        .map_err(|e| format!("Read reference world probes: {e}"))?;
    let updated =
        positions(right, "ProbeTraceData").map_err(|e| format!("Read candidate updates: {e}"))?;
    let residents =
        positions(right, "ResidentProbeData").map_err(|e| format!("Read resident probes: {e}"))?;
    let target = if residents.is_empty() {
        &updated
    } else {
        &residents
    };
    if name == "RadianceCache" {
        validate_borders(a, &source).map_err(|e| format!("Check reference radiance seams: {e}"))?;
        validate_borders(b, target).map_err(|e| format!("Check candidate radiance seams: {e}"))?;
    }
    let active: std::collections::BTreeSet<_> = updated.iter().map(|p| p.slot).collect();
    let mut pairs = Vec::new();
    let mut refreshed = 0;
    let mut occupied = std::collections::BTreeSet::new();
    for p in &source {
        if let Some(q) = target.iter().find(|q| {
            p.level == q.level
                && p.position
                    .iter()
                    .zip(q.position)
                    .all(|(x, y)| (x - y).abs() < 0.01)
        }) {
            if !occupied.insert(q.slot) {
                return Err(format!("Repeated cache match at slot {}", q.slot));
            }
            refreshed += usize::from(active.contains(&q.slot));
            pairs.push((p.slot, q.slot));
        }
    }
    eprintln!(
        "{name} matched {} world probes of {} reference updates and {} candidate slots ({refreshed} refreshed, {} retained)",
        pairs.len(),
        source.len(),
        target.len(),
        pairs.len() - refreshed
    );
    if pairs.is_empty() {
        return Ok(false);
    }
    if let Some(rays) = &mut report {
        let freshness: Vec<_> = pairs.iter().map(|p| active.contains(&p.1)).collect();
        if !rays.refreshed.is_empty() && rays.refreshed != freshness {
            return Err(format!("Inconsistent probe matches for {name}"));
        }
        rays.refreshed = freshness;
    }
    gather(
        a,
        pairs.iter().map(|p| p.0),
        name,
        report.as_mut().map(|r| &mut r.depth[0]),
    )
    .map_err(|e| format!("Read reference atlas: {e}"))?;
    gather(
        b,
        pairs.iter().map(|p| p.1),
        name,
        report.as_mut().map(|r| &mut r.depth[1]),
    )
    .map_err(|e| format!("Read candidate atlas: {e}"))?;
    if let Some(rays) = report {
        rays.collect(name, a, b)
            .map_err(|e| format!("Collect {name} samples: {e}"))?;
    }
    Ok(true)
}
