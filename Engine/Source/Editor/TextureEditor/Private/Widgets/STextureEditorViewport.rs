use slate_core::{EImageChannel as Channel, FObjectThumbnail, Rect};
use std::{path::Path, sync::Arc};

pub struct STextureEditorViewport {
    name: String,
    image: Arc<FObjectThumbnail>,
    pub channel: Channel,
}

impl STextureEditorViewport {
    /// Read the original source once when the Content Browser activates a texture.
    pub fn open(path: &Path, name: &str) -> Result<Self, String> {
        let data =
            std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        let source = render_assets::texture::UTexture2D::source_png(&data)
            .map_err(|e| format!("Texture {name} source failed: {e}"))?;
        Ok(Self {
            name: name.into(),
            image: Arc::new(source),
            channel: Channel::Composite,
        })
    }

    /// Share the selected source with the Slate resource manager.
    pub fn source(&self) -> &Arc<FObjectThumbnail> {
        &self.image
    }

    /// Fit the source to the available panel and expose separate RGBA channels.
    pub fn paint<A: Copy>(&self, ui: &mut slate::SCanvas<A>, rect: Rect, select: fn(Channel) -> A) {
        let saved = ui.draw.clip;
        ui.draw.set_clip(rect);
        ui.draw.fill(rect, slate::PANEL);
        let x = rect.min.x + 12;
        let y = rect.min.y + 15;
        ui.draw.text(x, y + 14, &self.name, 15, slate::FG);
        let (w, h) = (self.image.width as i32, self.image.height as i32);
        ui.draw.text(
            x,
            y + 38,
            format!("{w} × {h}    PNG    {:?}", self.channel),
            13,
            slate::MUTED,
        );
        let width = (rect.width() - 24).max(5);
        for (i, (label, channel)) in [
            ("RGBA", Channel::Composite),
            ("R", Channel::Red),
            ("G", Channel::Green),
            ("B", Channel::Blue),
            ("A", Channel::Alpha),
        ]
        .into_iter()
        .enumerate()
        {
            let left = x + i as i32 * width / 5;
            ui.button(
                Rect::new(left, y + 49, left + width / 5 - 1, y + 75),
                label,
                select(channel),
                channel == self.channel,
            );
        }
        let height = (rect.height() - 140).max(1);
        let scale = (width as f32 / w as f32).min(height as f32 / h as f32);
        let (dw, dh) = (
            (w as f32 * scale).round().max(1.) as i32,
            (h as f32 * scale).round().max(1.) as i32,
        );
        let left = x + (width - dw) / 2;
        let top = y + 88;
        let area = Rect::new(left, top, left + dw, top + dh);
        ui.draw.fill(area, slate::RECESSED);
        ui.draw
            .image_channel(area, self.image.clone(), self.channel);
        ui.draw.set_clip(saved);
    }
}
