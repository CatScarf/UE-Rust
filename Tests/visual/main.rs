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
    rounded().map_err(|e| format!("Rounded brush: {e}"))?;
    docking().map_err(|e| format!("Docking regression: {e}"))?;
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

/// Verify that drop previews and active headers follow the resulting dock geometry.
fn docking() -> Result<(), String> {
    use level_editor::{Action, Panel, SLevelEditor};
    use slate_core::{Point, Rect};
    let mut editor = SLevelEditor::new("Headless".into());
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let b = Rect::new(0, 0, 1920, 1080);
    let start = Point { x: 60, y: 794 };
    let end = Point { x: 1700, y: 660 };
    let accent = [0xe0, 0x70, 0x00, 0xff];
    let offset = |x: usize, y: usize| 4 * (1920 * y + x);
    editor.begin_dock(b, start, Action::Tab(Panel::Content));
    let preview = editor.paint(b.width(), b.height(), end);
    let frame = renderer
        .draw(&preview.draw)
        .map_err(|e| format!("Preview raster failed: {e}"))?;
    let outline = offset(1465, 680);
    assert_eq!(&frame[outline..outline + 4], &accent);
    editor.end_dock(b, end);
    let docked = editor.paint(b.width(), b.height(), end);
    let frame = renderer
        .draw(&docked.draw)
        .map_err(|e| format!("Stack raster failed: {e}"))?;
    assert_ne!(&frame[outline..outline + 4], &accent);
    let tab = offset(1660, 481);
    assert_eq!(&frame[tab..tab + 4], &accent);
    let scene = offset(900, 900);
    assert_eq!(frame[scene + 3], 0);
    Ok(())
}

/// Check clipped rounded corners and premultiplied coverage over a transparent viewport.
fn rounded() -> Result<(), String> {
    let mut list = slate_core::FSlateWindowElementList::new(12, 10);
    list.viewport(list.bounds);
    list.set_clip(slate_core::Rect::new(0, 0, 11, 10));
    list.rounded(list.bounds, 0xff0000, 20);
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    let frame = renderer
        .draw(&list)
        .map_err(|e| format!("Brush raster failed: {e}"))?;
    let pixel = |x: usize, y: usize| &frame[4 * (x + y * 12)..4 * (x + y * 12 + 1)];
    assert_eq!(pixel(0, 0), &[0; 4]);
    assert_eq!(pixel(5, 0), &[0, 0, 255, 255]);
    assert_eq!(pixel(11, 5), &[0; 4]);
    assert_eq!(pixel(2, 0), pixel(2, 9));
    assert!((1..255).contains(&pixel(2, 0)[3]));
    assert_eq!(pixel(2, 0)[2], pixel(2, 0)[3]);
    Ok(())
}
