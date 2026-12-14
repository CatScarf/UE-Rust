use slate_core::{FSlateDrawElement as Element, FSlateWindowElementList, Rect};

/// Check both an inset PIE view and a full-size game view using the project's DPI curve.
pub fn run(player: &ue_launch::FLocalPlayer<'_>) -> Result<(), String> {
    let mut renderer = slate_rhi_renderer::FSlateRHIRenderer::default();
    for (bounds, expected) in [
        (Rect::new(0, 0, 1920, 1080), 64),
        (Rect::new(20, 40, 1300, 760), 42),
    ] {
        let mut list = FSlateWindowElementList::new(1920, 1080);
        list.viewport(bounds);
        list.fill(Rect::new(0, 0, 1, 1), 0xff000000);
        player
            .draw_hud(&mut list, bounds)
            .map_err(|e| format!("Build HUD: {e}"))?;
        let [
            (_, Element::Viewport(_)),
            (image_clip, Element::Image(rect, source, _)),
            (font_clip, Element::Font(point, text, info, _)),
            (_, Element::Box(..)),
        ] = list.elements.as_slice()
        else {
            return Err(format!("Unexpected HUD layers: {}", list.elements.len()));
        };
        let center = [
            bounds.min.x + bounds.width() / 2,
            bounds.min.y + bounds.height() / 2,
        ];
        if *image_clip != bounds
            || *font_clip != bounds
            || rect.width() != expected
            || rect.height() != expected
            || rect.min.x + rect.max.x != 2 * center[0]
            || rect.min.y + rect.max.y != 2 * center[1]
        {
            return Err(format!("Unexpected crosshair {rect:?} inside {bounds:?}"));
        }
        if point.y <= rect.max.y
            || text != "Press Button"
            || info.typeface != slate_core::font::Typeface::Bold
        {
            return Err(format!("Unexpected prompt {text} at {point:?}"));
        }
        let pixels = renderer
            .draw(&list)
            .map_err(|e| format!("Rasterize HUD: {e}"))?;
        let coverage = |area: Rect| {
            (area.min.y..area.max.y)
                .map(|y| {
                    let start = (y * list.bounds.width() + area.min.x) as usize * 4;
                    pixels[start..start + area.width() as usize * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .filter(|p| p[3] > 0)
                        .count()
                })
                .sum::<usize>()
        };
        let mark = coverage(*rect);
        let label = coverage(Rect::new(
            bounds.min.x,
            rect.max.y,
            bounds.max.x,
            bounds.max.y,
        ));
        if mark == 0 || mark == expected as usize * expected as usize || label == 0 {
            return Err(format!("Missing HUD coverage: {mark}, {label}"));
        }
        eprintln!(
            "Welcome Player HUD brush={}x{} side={expected} mark={mark} label={label}",
            source.width, source.height
        );
    }
    Ok(())
}
