use super::{Arc, Draw, FSlateRHIRenderer, FSlateWindowElementList, Rect};
use slate_core::{EImageChannel, FObjectThumbnail};

pub(super) struct FSlateTextureResource {
    source: Arc<FObjectThumbnail>,
    extent: [u32; 2],
    rgba: Arc<[u8]>,
}

impl FSlateTextureResource {
    /// Decode native BGRA only on an image change and share the converted immutable upload.
    fn new(source: &Arc<FObjectThumbnail>) -> Result<Self, String> {
        let image = image_wrapper::FImage::decode(source)
            .map_err(|e| format!("Decode texture editor image: {e}"))?;
        let extent = [
            u32::try_from(image.width).map_err(|e| format!("Preview width: {e}"))?,
            u32::try_from(image.height).map_err(|e| format!("Preview height: {e}"))?,
        ];
        let mut pixels = image.pixels;
        for pixel in &mut pixels {
            pixel.swap(0, 2)
        }
        Ok(Self {
            source: Arc::clone(source),
            extent,
            rgba: pixels.into_flattened().into(),
        })
    }

    /// Determine whether later text actually crosses the preview despite a window-wide clip.
    fn intersects(
        renderer: &mut FSlateRHIRenderer,
        element: &Draw,
        clip: Rect,
        region: Rect,
    ) -> Result<bool, String> {
        let mut visible = element.coverage(clip);
        visible.clip(region);
        if visible.width() <= 0 || visible.height() <= 0 {
            return Ok(false);
        }
        let (origin, text, size, face) = match element {
            Draw::Text(p, s, h, _) => (*p, s, *h, slate_core::font::Typeface::Regular),
            Draw::Font(p, s, info, _) => (*p, s, info.pixels(), info.typeface),
            _ => return Ok(true),
        };
        FSlateRHIRenderer::visit_run(
            &mut renderer.glyphs,
            origin,
            text,
            size,
            face,
            |left, top, glyph| {
                let height = glyph.mask.len().checked_div(glyph.width).unwrap_or(0);
                left < visible.max.x
                    && top < visible.max.y
                    && left + glyph.width as i32 > visible.min.x
                    && top + height as i32 > visible.min.y
            },
        )
        .map_err(|e| format!("Measure preview occlusion: {e}"))
    }

    /// Preserve painter ordering by keeping obscured images in the retained Slate surface.
    fn visible(
        renderer: &mut FSlateRHIRenderer,
        list: &FSlateWindowElementList,
        source: &Arc<FObjectThumbnail>,
    ) -> Result<Option<(usize, Rect, Rect, EImageChannel)>, String> {
        let Some(index) = list
            .elements
            .iter()
            .rposition(|(_, e)| matches!(e,Draw::Image(_,src,_) if Arc::ptr_eq(src,source)))
        else {
            return Ok(None);
        };
        let (clip, element) = &list.elements[index];
        let Draw::Image(rect, _, channel) = element else {
            return Ok(None);
        };
        let mut region = element.coverage(*clip);
        region.clip(list.bounds);
        if region.width() <= 0 || region.height() <= 0 {
            return Ok(None);
        }
        if let Some((_, mut overlay, _)) = list.overlay {
            overlay.clip(region);
            if overlay.width() > 0 && overlay.height() > 0 {
                return Ok(None);
            }
        }
        for (clip, item) in &list.elements[index + 1..] {
            if Self::intersects(renderer, item, *clip, region)
                .map_err(|e| format!("Check upper Slate layer: {e}"))?
            {
                return Ok(None);
            }
        }
        Ok(Some((index, *rect, region, *channel)))
    }

    /// Convert the Slate channel enum into the corresponding RGBA component.
    fn request(&self, rect: Rect, clip: Rect, channel: EImageChannel) -> rhi::FRHITexturePreview {
        let bounds = |r: Rect| [r.min.x, r.min.y, r.max.x, r.max.y];
        rhi::FRHITexturePreview {
            extent: self.extent,
            rgba: Arc::clone(&self.rgba),
            rect: bounds(rect),
            clip: bounds(clip),
            channel: match channel {
                EImageChannel::Composite => None,
                EImageChannel::Red => Some(0),
                EImageChannel::Green => Some(1),
                EImageChannel::Blue => Some(2),
                EImageChannel::Alpha => Some(3),
            },
        }
    }
}

impl FSlateRHIRenderer {
    /// Subtract a later Slate rectangle from all unobscured mesh regions.
    fn exclude(regions: &mut Vec<Rect>, cover: Rect) {
        let mut next = Vec::new();
        for &r in regions.iter() {
            let mut hit = cover;
            hit.clip(r);
            if hit.width() <= 0 || hit.height() <= 0 {
                next.push(r);
                continue;
            }
            for piece in [
                Rect::new(r.min.x, r.min.y, r.max.x, hit.min.y),
                Rect::new(r.min.x, hit.max.y, r.max.x, r.max.y),
                Rect::new(r.min.x, hit.min.y, hit.min.x, hit.max.y),
                Rect::new(hit.max.x, hit.min.y, r.max.x, hit.max.y),
            ] {
                if piece.width() > 0 && piece.height() > 0 {
                    next.push(piece)
                }
            }
        }
        *regions = next;
    }

    /// Preserve later overlays while compositing a hardware viewport over its Slate background.
    pub fn stage_mesh(
        &mut self,
        list: &FSlateWindowElementList,
        backend: &mut dyn rhi::FDynamicRHI,
        mut request: Option<rhi::FRHIMeshPreview>,
    ) -> Result<(), String> {
        if let Some(mesh) = &mut request {
            let [x, y, u, v] = mesh.rect;
            let view = Rect::new(x, y, u, v);
            let anchor = list
                .elements
                .iter()
                .position(|(_, e)| matches!(e,Draw::Box(r,_)|Draw::Viewport(r) if *r==view));
            let mut regions = Vec::new();
            if let Some(index) = anchor {
                let mut visible = view;
                visible.clip(list.elements[index].0);
                visible.clip(list.bounds);
                if visible.width() > 0 && visible.height() > 0 {
                    regions.push(visible)
                }
                if let Some((_, overlay, _)) = list.overlay {
                    Self::exclude(&mut regions, overlay)
                }
                for (clip, item) in &list.elements[index + 1..] {
                    if regions.is_empty() {
                        break;
                    }
                    if !FSlateTextureResource::intersects(self, item, *clip, visible)
                        .map_err(|e| format!("Mesh overlay: {e}"))?
                    {
                        continue;
                    }
                    Self::exclude(&mut regions, item.coverage(*clip));
                    if regions.len() > 32 {
                        regions.clear();
                        break;
                    }
                }
            }
            mesh.regions = regions
                .into_iter()
                .map(|r| [r.min.x, r.min.y, r.max.x, r.max.y])
                .collect();
        }
        backend
            .set_mesh_preview(request)
            .map_err(|e| format!("Stage Slate mesh: {e}"))
    }

    /// Promote the visible texture preview to an RHI quad and retain all other draw elements.
    pub fn draw_window_rhi(
        &mut self,
        mut list: FSlateWindowElementList,
        backend: &mut dyn rhi::FDynamicRHI,
        source: Option<&Arc<FObjectThumbnail>>,
    ) -> Result<&[u8], String> {
        let mut request = None;
        if self
            .preview
            .as_ref()
            .is_some_and(|image| source.is_none_or(|s| !Arc::ptr_eq(&image.source, s)))
        {
            self.preview = None;
        }
        if backend.supports_texture_preview()
            && let Some(source) = source
            && let Some((index, rect, clip, channel)) =
                FSlateTextureResource::visible(self, &list, source)
                    .map_err(|e| format!("Check texture preview: {e}"))?
        {
            if self.preview.is_none() {
                self.preview = Some(
                    FSlateTextureResource::new(source)
                        .map_err(|e| format!("Create Slate image resource: {e}"))?,
                );
            }
            let image = self.preview.as_ref().ok_or("Missing Slate preview")?;
            request = Some(image.request(rect, clip, channel));
            list.elements.remove(index);
            if let Some((first, _, _)) = &mut list.overlay
                && index < *first
            {
                *first -= 1;
            }
        }
        backend
            .set_texture_preview(request)
            .map_err(|e| format!("Submit Slate image: {e}"))?;
        self.draw_window(list)
            .map_err(|e| format!("Paint retained window: {e}"))
    }
}
