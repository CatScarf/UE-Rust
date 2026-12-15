use landscape::{FLandscapeComponentDataInterface, FLandscapeHeightmap, FLandscapeSample};

/// Check subsection seams and the shared diagonal at two mesh resolutions.
pub fn run() -> Result<(), String> {
    let mut pixels = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            let height = (y * 8 + x) as f32 - 32.;
            pixels.extend(
                FLandscapeSample {
                    height,
                    normal: [0., 0., 1.],
                }
                .pack(),
            );
        }
    }
    let source =
        FLandscapeHeightmap::from_source([8, 8], pixels).map_err(|e| format!("Test atlas: {e}"))?;
    let data = FLandscapeComponentDataInterface::new(&source, [0; 2], 3, 2)
        .map_err(|e| format!("Test grid: {e}"))?;
    assert_eq!(data.texel(3, 3), Some([3, 3]));
    assert_eq!(data.texel(4, 4), Some([5, 5]));
    assert_eq!(data.height_at([3.25, 3.5]), Some(3.5));
    let mesh = data
        .mesh([0, 0], 0)
        .map_err(|e| format!("Test LOD0: {e}"))?;
    let coarse = data
        .mesh([0, 0], 1)
        .map_err(|e| format!("Test LOD1: {e}"))?;
    assert_eq!(mesh.positions[24], [3., 3., -5.]);
    assert_eq!(mesh.triangles.len(), 72);
    assert_eq!(coarse.triangles.len(), 8);
    assert_eq!(coarse.positions[4], mesh.positions[24]);
    Ok(())
}
