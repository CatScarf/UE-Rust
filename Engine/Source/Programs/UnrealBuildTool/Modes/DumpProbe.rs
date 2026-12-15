use super::{Frame, Outcome, Surface};
use std::{f64::consts::PI, fs, path::Path};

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
