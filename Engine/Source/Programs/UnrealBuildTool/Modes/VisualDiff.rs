use crate::Outcome;
use std::{
    fs::File,
    io::{BufReader, BufWriter},
};

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;

/// Decode a full-size RGB or RGBA editor capture.
fn read(path: &str) -> Outcome<Vec<u8>> {
    let file = File::open(path).map_err(|e| format!("Failed to open {path}: {e}"))?;
    let mut reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .map_err(|e| format!("Failed to read PNG header {path}: {e}"))?;
    let info = reader.info();
    if (info.width, info.height) != (WIDTH, HEIGHT) || info.bit_depth != png::BitDepth::Eight {
        return Err(format!("Expected 1920x1080 8-bit capture at {path}"));
    }
    let channels = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Err(format!("Expected RGB or RGBA at {path}")),
    };
    let mut data = vec![0; (WIDTH * HEIGHT) as usize * channels];
    reader
        .next_frame(&mut data)
        .map_err(|e| format!("Failed to decode {path}: {e}"))?;
    if channels == 3 {
        return Ok(data);
    }
    Ok(data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| pixel[..3].iter().copied())
        .collect())
}

/// Return the number of different RGB pixels and absolute channel differences.
pub fn difference(a: &[u8], b: &[u8]) -> Outcome<(usize, Vec<u8>)> {
    if a.len() != b.len() || !a.len().is_multiple_of(3) || a.is_empty() {
        return Err("Invalid RGB buffer lengths".into());
    }
    let diff: Vec<_> = a.iter().zip(b).map(|(&x, &y)| x.abs_diff(y)).collect();
    let count = diff
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|p| **p != [0, 0, 0])
        .count();
    Ok((count, diff))
}

/// Measure RGB error magnitude in eight-bit display units without relaxing exact matching.
pub fn channel_errors(diff: &[u8]) -> Outcome<(f64, f64)> {
    if diff.is_empty() || !diff.len().is_multiple_of(3) {
        return Err("Expected nonempty RGB differences".into());
    }
    let (sum, squares) = diff.iter().fold((0u64, 0u64), |(total, squared), &sample| {
        let v = u64::from(sample);
        (total + v, squared + v * v)
    });
    let n = diff.len() as f64;
    Ok((sum as f64 / n, (squares as f64 / n).sqrt()))
}

/// Save the absolute difference without overwriting any existing capture.
fn save(path: &str, pixels: &[u8]) -> Outcome<()> {
    let file = File::create_new(path).map_err(|e| format!("Failed to create {path}: {e}"))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), WIDTH, HEIGHT);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("Failed to encode header: {e}"))?;
    writer
        .write_image_data(pixels)
        .map_err(|e| format!("Failed to encode differences: {e}"))?;
    writer
        .finish()
        .map_err(|e| format!("Failed to finish {path}: {e}"))
}

/// Summarize a half-open physical rectangle without scaling or aligning either image.
#[derive(Debug)]
pub struct FRegionError {
    pub pixels: usize,
    pub different: usize,
    pub above_eight: usize,
    pub mae: f64,
    pub rmse: f64,
    pub peak: u8,
    pub location: [usize; 2],
}

/// Accumulate absolute channel errors and locate the first peak in scanline order.
pub fn region_error(diff: &[u8], bounds: [usize; 4]) -> Outcome<FRegionError> {
    let [left, top, right, bottom] = bounds;
    let stride = WIDTH as usize;
    if diff.len() != stride * HEIGHT as usize * 3
        || right > stride
        || bottom > HEIGHT as usize
        || left >= right
        || top >= bottom
    {
        return Err(format!(
            "Invalid RGB region {bounds:?} for {WIDTH}x{HEIGHT}"
        ));
    }
    let pixels = (right - left) * (bottom - top);
    let mut different = 0;
    let mut above_eight = 0;
    let mut sum = 0u64;
    let mut squares = 0u64;
    let mut peak = 0;
    let mut location = [left, top];
    for y in top..bottom {
        let row = &diff[(y * stride + left) * 3..(y * stride + right) * 3];
        for (x, &[r, g, b]) in row.as_chunks::<3>().0.iter().enumerate() {
            let largest = r.max(g).max(b);
            different += usize::from(largest > 0);
            above_eight += usize::from(largest > 8);
            if largest > peak {
                peak = largest;
                location = [x + left, y];
            }
            for value in [r, g, b].map(u64::from) {
                sum += value;
                squares += value * value;
            }
        }
    }
    let channels = (3 * pixels) as f64;
    Ok(FRegionError {
        pixels,
        different,
        above_eight,
        mae: sum as f64 / channels,
        rmse: (squares as f64 / channels).sqrt(),
        peak,
        location,
    })
}

/// Parse named viewport or Slate regions before creating any output.
fn parse_region(spec: &str) -> Outcome<(&str, [usize; 4])> {
    let Some((name, rect)) = spec.split_once(':') else {
        return Err(format!("Missing region name or coordinates in {spec}"));
    };
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err(format!("Invalid region name in {spec}"));
    }
    let mut coords = rect.split(',');
    let mut bounds = [0; 4];
    for value in &mut bounds {
        *value = coords
            .next()
            .ok_or_else(|| format!("Incomplete bounds {spec}"))?
            .parse()
            .map_err(|e| format!("Parse {spec}: {e}"))?;
    }
    if coords.next().is_some() {
        return Err(format!("Too many coordinates in {spec}"));
    }
    Ok((name, bounds))
}

/// Report channel statistics and the fraction of pixels with any channel over eight.
fn report(diff: &[u8], regions: &[String]) -> Outcome<()> {
    for spec in regions {
        let (name, bounds) = parse_region(spec).map_err(|e| format!("Read region: {e}"))?;
        let stats = region_error(diff, bounds).map_err(|e| format!("Measure {name}: {e}"))?;
        let [x, y] = stats.location;
        eprintln!(
            "{name} RGB_MAE={:.6} RMSE={:.6} changed={}/{} above_8={:.4}% peak={} at {x},{y}",
            stats.mae,
            stats.rmse,
            stats.different,
            stats.pixels,
            100. * stats.above_eight as f64 / stats.pixels as f64,
            stats.peak
        );
    }
    Ok(())
}

/// Fail acceptance on a single changed pixel.
pub fn compare(paths: &[String]) -> Outcome<()> {
    let [reference, actual, rest @ ..] = paths else {
        return Err("Two capture paths required".into());
    };
    let a = read(reference).map_err(|e| format!("Invalid reference: {e}"))?;
    let b = read(actual).map_err(|e| format!("Invalid candidate: {e}"))?;
    let (count, diff) = difference(&a, &b).map_err(|e| format!("Comparison failed: {e}"))?;
    let (out, regions) = match rest {
        [] => (None, &[][..]),
        [flag, regions @ ..] if flag == "--regions" && !regions.is_empty() => (None, regions),
        [path] if path != "--regions" => (Some(path), &[][..]),
        [path, flag, regions @ ..] if flag == "--regions" && !regions.is_empty() => {
            (Some(path), regions)
        }
        _ => return Err("Expected [DIFF.png] [--regions NAME:X0,Y0,X1,Y1 ...]".into()),
    };
    report(&diff, regions).map_err(|e| format!("Measure capture regions: {e}"))?;
    if let Some(path) = out {
        save(path, &diff).map_err(|e| format!("Diff output failed: {e}"))?;
    }
    let (mae, rmse) =
        channel_errors(&diff).map_err(|e| format!("Channel statistics failed: {e}"))?;
    eprintln!(
        "{count} of {} pixels differ, RGB MAE {mae:.4}, RMSE {rmse:.4}",
        WIDTH * HEIGHT
    );
    if count == 0 {
        Ok(())
    } else {
        Err("Pixel mismatch".into())
    }
}
