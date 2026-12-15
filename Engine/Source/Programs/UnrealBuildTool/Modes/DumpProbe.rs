use super::{Frame, Outcome, Surface};
use std::{f64::consts::PI, fs, path::Path};

/// Bin the active prefix by screen position, independent of GPU allocation order.
pub(super) fn occupancy(
    frame: &Frame,
    bytes: &[u8],
    [width, height]: [usize; 2],
) -> Outcome<Vec<u8>> {
    let (_, file, _) = frame
        .locate("NumAdaptiveScreenProbes")
        .ok_or("Missing adaptive probe allocator")?;
    let path = frame.folder.join("Resources").join(file);
    let counter = fs::read(&path).map_err(|e| format!("Read {}: {e}", path.display()))?;
    let requested = u32::from_le_bytes(
        counter
            .try_into()
            .map_err(|_| "Invalid adaptive allocator length")?,
    ) as usize;
    let (positions, tail) = bytes.as_chunks::<4>();
    if !tail.is_empty() {
        return Err("Unaligned packed screen positions".into());
    }
    let length = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .filter(|_| width <= 65536 && height <= 65536)
        .ok_or("Invalid packed screen extent")?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(length)
        .map_err(|e| format!("Allocate probe occupancy map: {e}"))?;
    pixels.resize(length, 0u8);
    for &word in positions.iter().take(requested) {
        let coord = u32::from_le_bytes(word);
        let x = (coord & 65535) as usize;
        let y = (coord >> 16) as usize;
        if x >= width || y >= height {
            return Err(format!("Probe at ({x},{y}) outside {width}x{height}"));
        }
        let index = 4 * (y * width + x);
        let pixel = &mut pixels[index..index + 4];
        let n = u32::from_le_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]);
        pixel.copy_from_slice(&(n + 1).to_le_bytes());
    }
    Ok(pixels)
}

/// Count coincident receivers including multiplicity without credit for the empty background.
pub(super) fn compare_placement(left: &Surface, right: &Surface) {
    let mut reference = 0u64;
    let mut candidate = 0u64;
    let mut common = 0u64;
    for (&a, &b) in left
        .bytes
        .as_chunks::<4>()
        .0
        .iter()
        .zip(right.bytes.as_chunks::<4>().0)
    {
        let a = u64::from(u32::from_le_bytes(a));
        let b = u64::from(u32::from_le_bytes(b));
        reference += a;
        candidate += b;
        common += a.min(b);
    }
    eprintln!(
        "Adaptive receivers reference={reference} candidate={candidate} coincident={common} missing={} extra={}",
        reference - common,
        candidate - common
    );
}

/// Recover pixel focal lengths from translated receiver positions without assuming camera orientation.
pub(super) fn projection(frame: &Frame, positions: &Surface, label: &str) -> Outcome<()> {
    let [w, h] = positions.active;
    let Some(extent) = frame.view.or_else(|| {
        let (desc, _, _) = frame.locate("SceneDepth")?;
        Some([
            desc["ExtentX"].as_u64()? as usize,
            desc["ExtentY"].as_u64()? as usize,
        ])
    }) else {
        return Ok(());
    };
    let Some(step) = [4usize, 8, 16, 32, 64]
        .into_iter()
        .find(|s| extent.map(|d| d.div_ceil(*s)) == [w, h])
    else {
        return Ok(());
    };
    if w < 3 || h < 3 {
        return Ok(());
    }
    let Some(depth) = frame
        .surface("ScreenProbeSceneDepth")
        .map_err(|e| format!("Load {label} projection depths: {e}"))?
    else {
        return Ok(());
    };
    if depth.active[0] != w || depth.active[1] < h {
        return Err(format!(
            "Incompatible {label} depth grid {:?} for {w}x{h}",
            depth.active
        ));
    }
    let mut rays = Vec::with_capacity((w - 1) * (h - 1));
    // The last row and column may be clamped to the view after tile jitter.
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let z = depth
                .sample(x, y, depth.active)
                .map_err(|e| format!("Read depth at {x},{y}: {e}"))?[0]
                .abs();
            if !z.is_finite() || z == 0. {
                continue;
            }
            let p = positions
                .sample(x, y, positions.active)
                .map_err(|e| format!("Read position at {x},{y}: {e}"))?;
            let ray: [f64; 3] = std::array::from_fn(|i| f64::from(p[i]) / f64::from(z));
            if ray.iter().all(|v| v.is_finite()) {
                let coord = [x, y].map(|v| (v * step) as f64 + 0.5);
                rays.push((
                    [
                        coord[0] - extent[0] as f64 * 0.5,
                        coord[1] - extent[1] as f64 * 0.5,
                    ],
                    ray,
                ));
            }
        }
    }
    report_projection(&rays, label, step);
    Ok(())
}

/// Fit an affine ray field and separate a common tile phase from unequal projection scales.
fn report_projection(rays: &[([f64; 2], [f64; 3])], label: &str, step: usize) {
    if rays.len() < 3 {
        return;
    }
    let inv = 1. / rays.len() as f64;
    let mean = [0, 1].map(|i| rays.iter().map(|(p, _)| p[i]).sum::<f64>() * inv);
    let center = [0, 1, 2].map(|i| rays.iter().map(|(_, d)| d[i]).sum::<f64>() * inv);
    let mut xx = 0.;
    let mut xy = 0.;
    let mut yy = 0.;
    let mut u = [0.; 3];
    let mut v = [0.; 3];
    for (p, d) in rays {
        let x = p[0] - mean[0];
        let y = p[1] - mean[1];
        xx += x * x;
        xy += x * y;
        yy += y * y;
        for i in 0..3 {
            u[i] += x * (d[i] - center[i]);
            v[i] += y * (d[i] - center[i]);
        }
    }
    let det = xx * yy - xy * xy;
    if det <= 0. {
        return;
    }
    let dx = [0, 1, 2].map(|i| (yy * u[i] - xy * v[i]) / det);
    let dy = [0, 1, 2].map(|i| (xx * v[i] - xy * u[i]) / det);
    let dot = |a: [f64; 3], b: [f64; 3]| a.into_iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    let square = [dot(dx, dx), dot(dy, dy)];
    if square.iter().any(|&d| d <= 0.) {
        return;
    }
    let focal = square.map(|d| d.sqrt().recip());
    let phase = [
        dot(dx, center) / square[0] - mean[0],
        dot(dy, center) / square[1] - mean[1],
    ];
    let mut sum = 0.;
    for (p, d) in rays {
        let residual = [0, 1, 2]
            .map(|i| d[i] - center[i] - dx[i] * (p[0] - mean[0]) - dy[i] * (p[1] - mean[1]));
        sum += dot(residual, residual);
    }
    eprintln!(
        "Probe projection {label} rays={} spacing={step} focal_px={focal:.6?} phase_px={phase:.6?} ray_rmse={:.9}",
        rays.len(),
        (sum * inv).sqrt()
    );
}

/// Unfold a two-channel octahedral normal before measuring the angle across seams.
fn receiver_normal(value: [f32; 4]) -> [f64; 3] {
    let mut x = 2. * f64::from(value[0]) - 1.;
    let mut y = 2. * f64::from(value[1]) - 1.;
    let z = 1. - x.abs() - y.abs();
    if z < 0. {
        x += z.copysign(-x);
        y += z.copysign(-y);
    }
    let length = (x * x + y * y + z * z).sqrt();
    [x / length, y / length, z / length]
}

/// Separate geometry changes from quantization at a common receiver depth.
pub(super) fn receivers(left: &Frame, right: &Frame, a: &Surface, b: &Surface) -> Outcome<()> {
    let (Some(za), Some(zb)) = (
        left.surface("ScreenProbeSceneDepth")
            .map_err(|e| format!("Reference receiver depth: {e}"))?,
        right
            .surface("ScreenProbeSceneDepth")
            .map_err(|e| format!("Candidate receiver depth: {e}"))?,
    ) else {
        return Ok(());
    };
    let [w, h] = b.active;
    if [za.active, zb.active]
        .iter()
        .any(|size| size[0] != w || size[1] < h)
    {
        return Err(format!(
            "Invalid receiver depth grids {:?} and {:?} for {w}x{h}",
            za.active, zb.active
        ));
    }
    let mut valid = 0usize;
    let mut matched = 0usize;
    let mut identical = 0usize;
    let mut sum = 0.;
    let mut peak = 0f64;
    for y in 0..h {
        for x in 0..w {
            let z0 = za
                .sample(x, y, za.active)
                .map_err(|e| format!("Read left receiver: {e}"))?[0];
            let z1 = zb
                .sample(x, y, zb.active)
                .map_err(|e| format!("Read right receiver: {e}"))?[0];
            if z0 <= 0. || z1 <= 0. {
                continue;
            }
            valid += 1;
            if (z0 - z1).abs() > z0 * 0.005 {
                continue;
            }
            let first = a
                .sample(x, y, a.active)
                .map_err(|e| format!("Read left normal: {e}"))?;
            let next = b
                .sample(x, y, b.active)
                .map_err(|e| format!("Read right normal: {e}"))?;
            identical += usize::from(first[..2] == next[..2]);
            let u = receiver_normal(first);
            let v = receiver_normal(next);
            let cosine = u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
            let angle = cosine.clamp(-1., 1.).acos().to_degrees();
            sum += angle;
            peak = peak.max(angle);
            matched += 1;
        }
    }
    if matched > 0 {
        eprintln!(
            "Probe receivers valid={valid} depth_within_0.5pct={matched} identical_oct={identical} mean_angle_deg={:.6} max_angle_deg={peak:.6}",
            sum / matched as f64
        );
    }
    Ok(())
}

/// Evaluate the real SH basis at the center of an equal-area probe texel.
fn basis(i: usize, side: usize) -> [f64; 9] {
    let coordinate = |p: usize| (2 * p + 1) as f64 / side as f64 - 1.;
    let (u, v) = (coordinate(i % side), coordinate(i / side));
    let edge = 1. - u.abs() - v.abs();
    let radius = 1. - edge.abs();
    let theta = if radius > 0. {
        PI * 0.25 * (radius + v.abs() - u.abs()) / radius
    } else {
        0.
    };
    let z = (1. - radius * radius).copysign(edge);
    let length = (1. - z * z).max(0.).sqrt();
    let x = length * theta.cos().copysign(u);
    let y = length * theta.sin().copysign(v);
    let dc = (4. * PI).sqrt().recip();
    let first = 3f64.sqrt() * dc;
    let second = 15f64.sqrt() * dc;
    [
        dc,
        -first * y,
        first * z,
        -first * x,
        second * x * y,
        -second * y * z,
        0.5 * 5f64.sqrt() * dc * (3. * z * z - 1.),
        -second * x * z,
        0.5 * second * (x * x - y * y),
    ]
}

#[derive(Default)]
struct Residual {
    absolute: [f64; 3],
    squared: f64,
    peak: f64,
    location: [usize; 2],
}

/// Replay one uniform probe without assuming any ordering of adaptive probes.
fn project(
    atlas: &Surface,
    x: usize,
    y: usize,
    side: usize,
    weights: &[[f64; 9]],
) -> Outcome<[[f64; 3]; 9]> {
    let mut sh = [[0.; 3]; 9];
    for (i, weight) in weights.iter().enumerate() {
        let sample = atlas
            .sample(x * side + i % side, y * side + i / side, atlas.active)
            .map_err(|e| format!("Read probe {x},{y} ray {i}: {e}"))?;
        for (term, w) in sh.iter_mut().zip(weight) {
            for (value, radiance) in term.iter_mut().zip(sample) {
                *value += f64::from(radiance) * w / weights.len() as f64;
            }
        }
    }
    Ok(sh)
}

/// Measure the error introduced after spatial filtering independently for each coefficient.
pub(super) fn replay(frame: &Frame, ambient: &Surface, dir: &Path, label: &str) -> Outcome<()> {
    let Some(atlas) = frame
        .surface("ScreenProbeFilteredRadiance")
        .map_err(|e| format!("Load filtered rays: {e}"))?
    else {
        return Ok(());
    };
    let Some(terms) = frame
        .surface("ScreenProbeRadianceSHDirectional")
        .map_err(|e| format!("Load directional SH: {e}"))?
    else {
        return Ok(());
    };
    let [w, h] = ambient.active;
    if w == 0
        || h == 0
        || !atlas.width.is_multiple_of(w)
        || terms.width != 8 * w
        || terms.height < h
    {
        return Err(format!(
            "Invalid probe grid {w}x{h} for {} ray columns and {} SH columns",
            atlas.width, terms.width
        ));
    }
    let side = atlas.width / w;
    if side == 0 || side > 64 || atlas.height < h * side {
        return Err(format!(
            "Invalid probe side {side} for {} rows",
            atlas.height
        ));
    }
    let weights: Vec<_> = (0..side * side).map(|i| basis(i, side)).collect();
    let scale = f64::from(ambient.pre_exposure.unwrap_or(1.));
    let mut stats: [Residual; 9] = Default::default();
    for y in 0..h {
        for x in 0..w {
            let projection = project(&atlas, x, y, side, &weights)
                .map_err(|e| format!("Project uniform probe: {e}"))?;
            for (i, (stat, rgb)) in stats.iter_mut().zip(projection).enumerate() {
                let actual = if i == 0 {
                    ambient.sample(x, y, [w, h])
                } else {
                    terms.sample((i - 1) * w + x, y, terms.active)
                }
                .map_err(|e| format!("Read coefficient {i} at {x},{y}: {e}"))?;
                for ((sum, value), stored) in stat.absolute.iter_mut().zip(rgb).zip(actual) {
                    let delta = (value - f64::from(stored)).abs() / scale;
                    if !delta.is_finite() {
                        return Err(format!("Non-finite SH residual at {x},{y} term {i}"));
                    }
                    *sum += delta;
                    stat.squared += delta * delta;
                    if delta > stat.peak {
                        stat.peak = delta;
                        stat.location = [x, y];
                    }
                }
            }
        }
    }
    let count = (w * h) as f64;
    let entries: Vec<_> = stats
        .iter()
        .enumerate()
        .map(|(i, s)| {
            serde_json::json!({
                "coefficient":i, "mae_rgb":s.absolute.map(|v|v/count),
                "rmse":(s.squared/(3.*count)).sqrt(),"peak":s.peak,"probe":s.location
            })
        })
        .collect();
    let path = dir.join(format!("ProbeProjection-{label}.json"));
    let report = serde_json::json!({"uniform_grid":[w,h],"direction_width":side,
        "pre_exposure":scale,"coefficients":entries});
    let data = serde_json::to_vec_pretty(&report).map_err(|e| format!("Encode SH report: {e}"))?;
    fs::write(&path, data).map_err(|e| format!("Write {}: {e}", path.display()))
}

/// Expand each traced direction into its covered finest cells, independent of sort order.
pub(super) fn align(frame: &Frame, field: &mut Surface, side: usize, name: &str) -> Outcome<()> {
    let [w, h] = field.active;
    if !(4..=16).contains(&side) || !w.is_multiple_of(side) || !h.is_multiple_of(side) {
        return Err(format!(
            "Unsupported tracing grid {w}x{h}, probe width {side}"
        ));
    }
    let density = name == "RayInfosForTracing";
    let infos = if density {
        None
    } else {
        Some(
            frame
                .surface("RayInfosForTracing")
                .map_err(|e| format!("Read angular samples: {e}"))?
                .ok_or("Missing angular sample descriptors")?,
        )
    };
    let rays = infos.as_ref().unwrap_or(field);
    if rays.width != w || rays.height < h || rays.format != "PF_R16_UINT" {
        return Err(format!(
            "Incompatible ray metadata {}x{} {}",
            rays.width, rays.height, rays.format
        ));
    }
    let mut data = vec![
        0u8;
        w.checked_mul(h)
            .and_then(|n| n.checked_mul(64))
            .ok_or("Ray projection overflow")?
    ];
    for y in 0..h {
        for x in 0..w {
            let key = rays
                .sample(x, y, rays.active)
                .map_err(|e| format!("Read ray {x},{y}: {e}"))?[0] as usize;
            let level = key >> 12;
            let dx = key & 63;
            let dy = (key >> 6) & 63;
            if level > 1 || dx >= (2 * side) >> level || dy >= (2 * side) >> level {
                return Err(format!(
                    "Invalid {side}-wide trace descriptor {key:#06x} at {x},{y}"
                ));
            }
            let span = 1 << level;
            let mut value = if density {
                [1. / (span * span) as f32; 4]
            } else {
                field
                    .sample(x, y, field.active)
                    .map_err(|e| format!("Read radiance {x},{y}: {e}"))?
            };
            if name == "ScreenProbeScreenHit" {
                // Leave uncovered angular bins transparent so a missing ray is distinct from a miss.
                value[3] = 1.;
            }
            let x0 = x / side * side * 2 + dx * span;
            let y0 = y / side * side * 2 + dy * span;
            for row in y0..y0 + span {
                for col in x0..x0 + span {
                    let start = (row * 2 * w + col) * 16;
                    for (dst, v) in data[start..start + 16]
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(value)
                    {
                        dst.copy_from_slice(&v.to_le_bytes());
                    }
                }
            }
        }
    }
    field.width = 2 * w;
    field.height = 2 * h;
    field.active = [field.width, field.height];
    field.stride = 16;
    field.bytes = data;
    field.format = "PF_A32B32G32R32F".into();
    Ok(())
}
