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

/// Fail acceptance on a single changed pixel.
pub fn compare(paths: &[String]) -> Outcome<()> {
    let [reference, actual, rest @ ..] = paths else {
        return Err("Two capture paths required".into());
    };
    let a = read(reference).map_err(|e| format!("Invalid reference: {e}"))?;
    let b = read(actual).map_err(|e| format!("Invalid candidate: {e}"))?;
    let (count, diff) = difference(&a, &b).map_err(|e| format!("Comparison failed: {e}"))?;
    if let Some(path) = rest.first() {
        save(path, &diff).map_err(|e| format!("Diff output failed: {e}"))?;
    }
    eprintln!("{count} of {} pixels differ", WIDTH * HEIGHT);
    if count == 0 {
        Ok(())
    } else {
        Err("Pixel mismatch".into())
    }
}
