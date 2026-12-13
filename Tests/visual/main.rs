use ubt::visual;

/// Check exact per-pixel counting at both frame boundaries.
fn main() -> Result<(), String> {
    let a = vec![0; (visual::WIDTH * visual::HEIGHT * 3) as usize];
    let mut b = a.clone();
    let last = b.len() - 1;
    b[0] = 1;
    b[1] = 5;
    b[last] = 255;
    let (count, diff) =
        visual::difference(&a, &b).map_err(|e| format!("Pixel comparison failed: {e}"))?;
    assert_eq!(count, 2);
    assert_eq!(b, diff);
    thumbnail().map_err(|e| format!("Thumbnail regression: {e}"))
}

/// Decode a generated PNG and check scaled sampling, clip bounds and alpha blending.
fn thumbnail() -> Result<(), String> {
    let mut compressed = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut compressed, 2, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header failed: {e}"))?;
        writer
            .write_image_data(&[255, 0, 0, 255, 0, 0, 255, 128])
            .map_err(|e| format!("PNG samples failed: {e}"))?;
        writer
            .finish()
            .map_err(|e| format!("PNG finish failed: {e}"))?;
    }
    let source = slate_core::FObjectThumbnail {
        width: 2,
        height: 1,
        jpeg: false,
        compressed,
    };
    let mut list = slate_core::FSlateWindowElementList::new(4, 1);
    list.fill(list.bounds, 0);
    list.set_clip(slate_core::Rect::new(1, 0, 3, 1));
    list.image(list.bounds, std::sync::Arc::new(source));
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    for _ in 0..2 {
        let frame = renderer
            .draw(&list)
            .map_err(|e| format!("PNG raster failed: {e}"))?;
        assert_eq!(
            frame,
            &[0, 0, 0, 255, 0, 0, 255, 255, 128, 0, 0, 255, 0, 0, 0, 255]
        );
    }
    Ok(())
}
