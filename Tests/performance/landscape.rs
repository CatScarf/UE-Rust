use ::landscape::{FLandscapeComponentDataInterface, FLandscapeHeightmap};

/// Exercise sub-quad queries across both halves of a two-subsection height atlas.
pub fn run() -> Result<(), String> {
    let pixels = (0..16384u16)
        .flat_map(|v| [128, v as u8, (v >> 8) as u8, 128])
        .collect();
    let source = FLandscapeHeightmap::from_source([128; 2], pixels)
        .map_err(|e| format!("Benchmark atlas: {e}"))?;
    let grid = FLandscapeComponentDataInterface::new(&source, [0; 2], 63, 2)
        .map_err(|e| format!("Benchmark tile: {e}"))?;
    let start = std::time::Instant::now();
    let mut sum = 0.;
    for i in 0..65536 {
        let pos = [(i % 126) as f64 + 0.375, ((i / 126) % 126) as f64 + 0.625];
        sum += grid
            .height_at(std::hint::black_box(pos))
            .ok_or("Missing terrain sample")?;
    }
    eprintln!(
        "Landscape samples=65536 elapsed={:?} sum={sum}",
        start.elapsed()
    );
    Ok(())
}
