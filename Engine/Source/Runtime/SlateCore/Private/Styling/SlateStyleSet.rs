use crate::Color;
use image_wrapper::FImage;
use std::path::Path;

#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub struct FSlateVectorImageBrush {
    pub path: &'static str,
    pub size: i32,
    pub tint: [u8; 4],
    pub box_margin: [u8; 4],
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
                box_margin: [0; 4],
            })
    }
}

impl FSlateVectorImageBrush {
    /// Preserve both border strips and resample only the middle of each nine-slice axis.
    fn box_axis(length: u32, texture: u32, first: u8, last: u8) -> Vec<usize> {
        let start = f32::from(first).min(texture as f32);
        let end = f32::from(last).min(texture as f32 - start);
        let length_f = length as f32;
        let scale = (length_f / (start + end).max(1.)).min(1.);
        let left = start * scale;
        let right = length_f - end * scale;
        (0..length)
            .map(|i| {
                let x = i as f32 + 0.5;
                let source = if x < left {
                    x / scale
                } else if x >= right {
                    texture as f32 - (length_f - x) / scale
                } else {
                    start + (x - left) * (texture as f32 - start - end) / (right - left)
                };
                (source as u32).min(texture - 1) as usize
            })
            .collect()
    }

    /// Map a straight-alpha image onto the brush rectangle using its nine-slice margins.
    fn shade(self, image: &FImage, width: u32, height: u32, tint: Color) -> Vec<[u8; 4]> {
        let [left, top, right, bottom] = self.box_margin;
        let columns = Self::box_axis(width, image.width as u32, left, right);
        let rows = Self::box_axis(height, image.height as u32, top, bottom);
        let [b, g, r, _] = tint.to_le_bytes();
        let [red, green, blue, alpha] = self.tint;
        let mul = |x: u8, y: u8| ((x as u32 * y as u32 + 127) / 255) as u8;
        let rgb = [mul(b, blue), mul(g, green), mul(r, red)];
        let mut out = Vec::with_capacity(rows.len() * columns.len());
        for row in rows {
            let scanline = &image.pixels[row * image.width..];
            for &column in &columns {
                let sample = scanline[column];
                let a = mul(sample[3], alpha);
                out.push([
                    mul(mul(sample[0], rgb[0]), a),
                    mul(mul(sample[1], rgb[1]), a),
                    mul(mul(sample[2], rgb[2]), a),
                    a,
                ]);
            }
        }
        out
    }

    /// Decode a mounted brush once for the physical Slate texture cache.
    pub fn rasterize(self, width: u32, height: u32, tint: Color) -> Result<Vec<[u8; 4]>, String> {
        let root = std::env::var_os("UE_ENGINE_DIR").ok_or("No engine content root")?;
        let engine = Path::new(&root);
        let path = if self.path.starts_with("Plugins/") {
            engine.join(self.path)
        } else {
            engine.join("Content").join(self.path)
        };
        let bytes = std::fs::read(&path).map_err(|e| format!("Load {}: {e}", path.display()))?;
        self.rasterize_bytes(&bytes, width, height, tint)
            .map_err(|e| format!("Decode {}: {e}", self.path))
    }

    /// Rasterize an in-memory Slate resource into premultiplied BGRA.
    pub fn rasterize_bytes(
        self,
        bytes: &[u8],
        width: u32,
        height: u32,
        tint: Color,
    ) -> Result<Vec<[u8; 4]>, String> {
        if width == 0
            || height == 0
            || width
                .checked_mul(height)
                .is_none_or(|n| n > i32::MAX as u32 / 4)
        {
            return Err(format!("Invalid brush extent {width}x{height}"));
        }
        let image = if self.path.ends_with(".png") {
            FImage::decode_png(bytes, None).map_err(|e| format!("Bitmap brush: {e}"))?
        } else {
            crate::svg::FSlateSVGRasterizer::rasterize(bytes, width, height)
                .map_err(|e| format!("Vector brush: {e}"))?
        };
        Ok(self.shade(&image, width, height, tint))
    }
}
