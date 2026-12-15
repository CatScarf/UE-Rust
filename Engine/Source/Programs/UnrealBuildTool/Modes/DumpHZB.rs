use super::{Frame, Outcome, Surface};
use render_core::hzb::FHZBLayout;

/// Truncate a positive device depth to the half representation used by the reduction shader.
fn depth_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    if value < 2f32.powi(-14) {
        (value * 16_777_216.) as u16
    } else {
        ((bits >> 13) - (112 << 10)) as u16
    }
}

/// Read only the active depth attachment, leaving allocation padding out of the reduction.
fn read_depth(source: &Surface) -> Outcome<Vec<[u16; 2]>> {
    let [w, h] = source.active;
    let mut depth = Vec::with_capacity(w * h);
    for row in source
        .bytes
        .chunks_exact(source.width * source.stride)
        .take(h)
    {
        for value in row.as_chunks::<4>().0.iter().take(w) {
            let z = f32::from_le_bytes(*value);
            if !(0.0..=1.0).contains(&z) {
                return Err(format!(
                    "Invalid reversed depth {z} at pixel {}",
                    depth.len()
                ));
            }
            depth.push([depth_bits(z); 2]);
        }
    }
    if depth.len() != w * h {
        return Err(format!("Truncated view depth for {w}x{h}"));
    }
    Ok(depth)
}

/// Clamp each gather to the last complete footprint, duplicating a one-texel axis.
fn footprint(coord: usize, size: usize) -> [usize; 2] {
    let first = (coord * 2).min(size.saturating_sub(2));
    [first, (first + 1).min(size - 1)]
}

/// Reduce unsigned half codes directly since device depths are nonnegative and ordered.
fn reduce(input: &[[u16; 2]], [w, h]: [usize; 2], [cols, rows]: [usize; 2]) -> Vec<[u16; 2]> {
    let mut result = Vec::with_capacity(cols * rows);
    for y in 0..rows {
        let [top, bottom] = footprint(y, h);
        for x in 0..cols {
            let [left, right] = footprint(x, w);
            let a = input[top * w + left];
            let b = input[top * w + right];
            let c = input[bottom * w + left];
            let d = input[bottom * w + right];
            result.push([
                a[0].max(b[0]).max(c[0]).max(d[0]),
                a[1].min(b[1]).min(c[1]).min(d[1]),
            ]);
        }
    }
    result
}

#[derive(Default)]
struct FDepthErrors {
    levels: u32,
    samples: usize,
    mismatches: usize,
    max_units: u16,
}

impl FDepthErrors {
    /// Compare the exact half words to isolate reduction error from incoming geometry error.
    fn inspect(
        &mut self,
        frame: &Frame,
        expected: &[[u16; 2]],
        size: [usize; 2],
        mip: u32,
        channel: usize,
    ) -> Outcome<()> {
        let plane = ["Closest", "Furthest"][channel];
        let name = format!("HZB{plane}.mip{mip}");
        let Some(actual) = frame
            .surface(&name)
            .map_err(|e| format!("Read {name}: {e}"))?
        else {
            return Ok(());
        };
        if actual.format != "PF_R16F" || [actual.width, actual.height] != size {
            return Ok(());
        }
        let pixels = actual.bytes.as_chunks::<2>().0;
        if pixels.len() < expected.len() {
            return Err(format!("Truncated depth hierarchy {name}"));
        }
        for (stored, range) in pixels.iter().zip(expected) {
            let code = range[channel] + u16::from(channel == 0);
            let error = code.abs_diff(u16::from_le_bytes(*stored));
            self.mismatches += usize::from(error != 0);
            self.max_units = self.max_units.max(error);
        }
        self.samples += expected.len();
        self.levels += 1;
        Ok(())
    }
}

/// Replay the mip batches from each frame's own depth, independent of the opposing capture.
pub(super) fn report(frame: &Frame, label: &str) -> Outcome<()> {
    if frame.locate("HZBClosest.mip0").is_none() {
        return Ok(());
    }
    let Some(source) = frame
        .surface("SceneDepth")
        .map_err(|e| format!("Read {label} depth: {e}"))?
    else {
        return Ok(());
    };
    if !matches!(source.format.as_str(), "PF_DepthStencil" | "PF_R32_FLOAT") {
        return Ok(());
    }
    let mut size = source.active;
    let layout = FHZBLayout::new(size.map(|d| d as u32))
        .map_err(|e| format!("Plan {label} hierarchy: {e}"))?;
    let mut data = read_depth(&source).map_err(|e| format!("Unpack {label} depth: {e}"))?;
    let mut stats = [FDepthErrors::default(), FDepthErrors::default()];
    for mip in 0..layout.levels() {
        if mip > 0 && mip.is_multiple_of(4) {
            for pair in &mut data {
                pair[0] += 1;
            }
        }
        let next = layout.extent(mip).map(|v| v as usize);
        data = reduce(&data, size, next);
        size = next;
        for (index, stat) in stats.iter_mut().enumerate() {
            stat.inspect(frame, &data, size, mip, index)
                .map_err(|e| format!("Inspect {label} mip {mip}: {e}"))?;
        }
    }
    for (plane, result) in ["Closest", "Furthest"].into_iter().zip(stats) {
        if result.levels > 0 {
            eprintln!(
                "HZB{plane} replay {label} levels={} samples={} mismatches={} max_half_units={}",
                result.levels, result.samples, result.mismatches, result.max_units
            );
        }
    }
    Ok(())
}
