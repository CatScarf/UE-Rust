use crate::Color;
use resvg::{tiny_skia, usvg};
use std::path::Path;

#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub struct FSlateVectorImageBrush {
    pub path: &'static str,
    pub size: i32,
    pub tint: [u8; 4],
}

pub struct FSlateStyleSet {
    pub brushes: &'static [(&'static str, &'static str, i32)],
}

impl FSlateStyleSet {
    /// Resolve a named brush from the style's external content mount.
    pub fn get(&self, key: &str) -> Option<FSlateVectorImageBrush> {
        self.brushes
            .iter()
            .find(|(name, _, _)| *name == key)
            .map(|(_, path, size)| FSlateVectorImageBrush {
                path,
                size: *size,
                tint: [255; 4],
            })
    }
}

impl FSlateVectorImageBrush {
    /// Decode an external vector or bitmap into premultiplied, tinted BGRA pixels.
    pub fn rasterize(self, width: u32, height: u32, tint: Color) -> Result<Vec<[u8; 4]>, String> {
        let root = std::env::var_os("UE_ENGINE_DIR").ok_or("No engine content root")?;
        let engine = Path::new(&root);
        let path = if self.path.starts_with("Plugins/") {
            engine.join(self.path)
        } else {
            engine.join("Content").join(self.path)
        };
        let bytes = std::fs::read(&path).map_err(|e| format!("Load {}: {e}", path.display()))?;
        let mut canvas = tiny_skia::Pixmap::new(width, height).ok_or("Invalid brush size")?;
        if self.path.ends_with(".png") {
            let bitmap = tiny_skia::Pixmap::decode_png(&bytes)
                .map_err(|e| format!("Decode {}: {e}", self.path))?;
            let scale = tiny_skia::Transform::from_scale(
                width as f32 / bitmap.width() as f32,
                height as f32 / bitmap.height() as f32,
            );
            canvas.draw_pixmap(
                0,
                0,
                bitmap.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                scale,
                None,
            );
        } else {
            let tree = usvg::Tree::from_data(&bytes, &usvg::Options::default())
                .map_err(|e| format!("Parse {}: {e}", self.path))?;
            let scale = tiny_skia::Transform::from_scale(
                width as f32 / tree.size().width(),
                height as f32 / tree.size().height(),
            );
            resvg::render(&tree, scale, &mut canvas.as_mut());
        }
        let [b, g, r, _] = tint.to_le_bytes();
        let mul = |v: u8, t: u8| ((u16::from(v) * u16::from(t) + 127) / 255) as u8;
        let [red, green, blue, alpha] = self.tint;
        Ok(canvas
            .pixels()
            .iter()
            .map(|p| {
                [
                    mul(mul(p.blue(), mul(b, blue)), alpha),
                    mul(mul(p.green(), mul(g, green)), alpha),
                    mul(mul(p.red(), mul(r, red)), alpha),
                    mul(p.alpha(), alpha),
                ]
            })
            .collect())
    }
}
