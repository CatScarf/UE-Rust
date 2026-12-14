use slate_core::{EImageChannel as Channel, FSlateWindowElementList, Rect};
use slate_rhi_renderer::FSlateRHIRenderer;

/// Compare the native channel shader with retained Slate across clipping and overlay changes.
pub fn run(shaders: &render_core::shader::FShaderMap) -> Result<(), String> {
    let device = d3d12_rhi::FD3D12DynamicRHI::offscreen((16, 8), shaders)
        .map_err(|e| format!("Preview device: {e}"))?;
    let mut renderer = renderer::FSceneRenderer::new(Box::new(device));
    let mut slate = FSlateRHIRenderer::default();
    let mut reference = FSlateRHIRenderer::default();
    let image =
        std::sync::Arc::new(super::sample_image().map_err(|e| format!("Preview source: {e}"))?);
    let world = ue_engine::UWorld::default();
    for (channel, overlay) in [
        (Channel::Composite, false),
        (Channel::Red, false),
        (Channel::Green, false),
        (Channel::Blue, false),
        (Channel::Alpha, false),
        (Channel::Blue, true),
        (Channel::Composite, false),
    ] {
        let mut list = FSlateWindowElementList::new(16, 8);
        list.fill(list.bounds, 0x402010);
        list.set_clip(Rect::new(3, 2, 14, 7));
        list.image_channel(Rect::new(2, 1, 14, 7), image.clone(), channel);
        list.set_clip(list.bounds);
        list.text(18, 6, "tab", 9, 0xffffff);
        if overlay {
            list.fill(Rect::new(5, 3, 12, 6), 0xf02090);
        }
        let expected = reference
            .draw(&list)
            .map_err(|e| format!("Slate reference: {e}"))?;
        let data = slate
            .draw_window_rhi(list, renderer.backend.as_mut(), Some(&image))
            .map_err(|e| format!("Draw preview: {e}"))?;
        if !overlay && data == expected {
            return Err(format!("Expected hardware promotion for {channel:?}"));
        }
        let frame = renderer
            .render_timed(
                &[],
                &world,
                (16, 8),
                data,
                true,
                &mut renderer::FRenderTimings::default(),
            )
            .map_err(|e| format!("Render preview: {e}"))?
            .ok_or("No preview readback")?;
        for (i, (a, b)) in frame.iter().zip(expected).enumerate() {
            if a.abs_diff(*b) > 1 {
                return Err(format!(
                    "{channel:?} overlay {overlay} byte {i}: GPU {a}, Slate {b}"
                ));
            }
        }
    }
    Ok(())
}
