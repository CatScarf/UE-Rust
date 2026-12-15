use crate::Color;
use image_wrapper::FImage;
use std::path::Path;

#[derive(Clone, Copy, Hash, PartialEq, Eq, Debug)]
pub struct FSlateVectorImageBrush {
    pub path: &'static str,
    pub size: i32,
    pub tint: [u8; 4],
    pub box_margin: [u8; 4],
    pub raster_margin: Option<[u16; 4]>,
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
                raster_margin: None,
            })
    }
}

impl FSlateVectorImageBrush {
    /// Map snapped slice boundaries back to source texel centers, collapsing a narrow middle.
    fn box_axis(
        length: u32,
        texture: u32,
        source: [u8; 2],
        target: [u16; 2],
    ) -> Vec<(usize, usize, f32)> {
        if texture == length && source.map(u16::from) == target {
            return (0..length as usize).map(|i| (i, i, 0.)).collect();
        }
        let start = f32::from(source[0]).min(texture as f32);
        let end = f32::from(source[1]).min(texture as f32 - start);
        let span = length as f32;
        let mut left = f32::from(target[0]);
        let mut right = span - f32::from(target[1]);
        if right < left {
            left = (span * 0.5).round();
            right = left;
        }
        (0..length)
            .map(|i| {
                let center = i as f32 + 0.5;
                let uv = if center < left {
                    center / left * start
                } else if center >= right {
                    texture as f32 - (span - center) / (span - right) * end
                } else {
                    start + (center - left) / (right - left) * (texture as f32 - start - end)
                };
                let at = (uv - 0.5).clamp(0., (texture - 1) as f32);
                let lo = at as usize;
                (lo, (lo + 1).min(texture as usize - 1), at.fract())
            })
            .collect()
    }

    /// Filter a bitmap across the original texture, including the texels bordering a slice.
    fn filtered(
        image: &FImage,
        (x, x1, u): (usize, usize, f32),
        (y, y1, v): (usize, usize, f32),
    ) -> [u8; 4] {
        let top = &image.pixels[y * image.width..];
        if u == 0. && v == 0. {
            return top[x];
        }
        let bottom = &image.pixels[y1 * image.width..];
        std::array::from_fn(|c| {
            let mix = |row: &[[u8; 4]]| f32::from(row[x][c]) * (1. - u) + f32::from(row[x1][c]) * u;
            (mix(top) * (1. - v) + mix(bottom) * v).round() as u8
        })
    }

    /// Map a straight-alpha image onto the brush rectangle using its nine-slice margins.
    fn shade(self, image: &FImage, width: u32, height: u32, tint: Color) -> Vec<[u8; 4]> {
        let [left, top, right, bottom] = self.box_margin;
        let [l, t, r, b] = self
            .raster_margin
            .unwrap_or_else(|| self.box_margin.map(u16::from));
        let columns = Self::box_axis(width, image.width as u32, [left, right], [l, r]);
        let rows = Self::box_axis(height, image.height as u32, [top, bottom], [t, b]);
        let [b, g, r, _] = tint.to_le_bytes();
        let [red, green, blue, alpha] = self.tint;
        let mul = |x: u8, y: u8| ((x as u32 * y as u32 + 127) / 255) as u8;
        let rgb = [mul(b, blue), mul(g, green), mul(r, red)];
        let mut out = Vec::with_capacity(rows.len() * columns.len());
        for row in rows {
            for &column in &columns {
                let sample = Self::filtered(image, column, row);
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
