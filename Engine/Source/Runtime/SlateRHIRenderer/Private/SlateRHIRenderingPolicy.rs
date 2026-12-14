use super::CachedImage;
use image_wrapper::FImage;
use ue_core::color::FLinearColor;

impl super::FSlateRHIRenderer {
    /// Sample the hit-proxy shader's lower alpha threshold at the actual physical pixel.
    pub fn sprite_hit(
        &self,
        r: super::Rect,
        source: &super::Arc<slate_core::FObjectThumbnail>,
        point: super::Point,
    ) -> bool {
        if !r.contains(point) {
            return false;
        }
        let Some(image) = self
            .images
            .iter()
            .find(|c| super::Arc::ptr_eq(&c.source, source))
        else {
            return false;
        };
        let uv = [
            ((point.x - r.min.x) as f32 + 0.5) / r.width() as f32,
            ((point.y - r.min.y) as f32 + 0.5) / r.height() as f32,
        ];
        let lod = image
            .footprint(r.width(), r.height())
            .max(1.)
            .log2()
            .min(image.mips.len() as f32);
        image.filtered(uv, lod)[3] >= 1. / 255.
    }
}

pub(super) struct MaskedSprite {
    width: i32,
    height: i32,
    pixels: Vec<[u8; 4]>,
}

impl MaskedSprite {
    /// Copy only covered samples, preserving the viewport and earlier billboards beneath the mask.
    pub(super) fn blit(
        &self,
        bounds: super::Rect,
        visible: super::Rect,
        dst: &mut [u8],
        stride: usize,
    ) {
        let left = (visible.min.x - bounds.min.x) as usize;
        let count = visible.width() as usize;
        for y in visible.min.y..visible.max.y {
            let src = (y - bounds.min.y) as usize * self.width as usize + left;
            let offset = y as usize * stride + visible.min.x as usize * 4;
            let row = dst[offset..offset + count * 4].as_chunks_mut::<4>().0;
            for (out, sample) in row.iter_mut().zip(&self.pixels[src..src + count]) {
                if sample[3] != 0 {
                    *out = *sample;
                }
            }
        }
    }
}

impl CachedImage {
    /// Reuse the last two physical sizes per source and sample oversized projections on demand.
    pub(super) fn masked_sprite(
        &mut self,
        width: i32,
        height: i32,
        lod: f32,
    ) -> Option<&MaskedSprite> {
        let area = (width as usize).checked_mul(height as usize)?;
        if area > 65536 {
            return None;
        }
        if let Some(i) = self
            .sprites
            .iter()
            .position(|s| s.width == width && s.height == height)
        {
            self.sprites.swap(0, i);
            return self.sprites.first();
        }
        let mut pixels = Vec::with_capacity(area);
        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                pixels.push(self.sprite([u, v], lod).unwrap_or([0; 4]));
            }
        }
        self.sprites.truncate(1);
        self.sprites.insert(
            0,
            MaskedSprite {
                width,
                height,
                pixels,
            },
        );
        self.sprites.first()
    }

    /// Compute the source texel span of one output pixel.
    fn footprint(&self, width: i32, height: i32) -> f32 {
        (self.image.width as f32 / width as f32).max(self.image.height as f32 / height as f32)
    }
    /// Cache the filtered tail only for scene sprites that use a mip sampler.
    pub(super) fn sprite_lod(&mut self, width: i32, height: i32) -> Result<f32, String> {
        let source = &self.image;
        let footprint = self.footprint(width, height);
        if footprint <= 1. {
            return Ok(0.);
        }
        if self.mips.is_empty() {
            texture_compressor::FTextureCompressorModule::generate_mip_chain(
                source.width,
                source.height,
                &source.pixels,
                true,
                |width, height, pixels| {
                    if width != source.width || height != source.height {
                        self.mips.push(FImage {
                            width,
                            height,
                            pixels: pixels.to_vec(),
                        });
                    }
                },
            )
            .map_err(|e| format!("Build sprite mip chain: {e}"))?;
        }
        Ok(footprint.log2().min(self.mips.len() as f32))
    }

    /// Filter between adjacent texture levels before applying the billboard opacity mask.
    fn filtered(&self, uv: [f32; 2], lod: f32) -> [f32; 4] {
        let level = lod as usize;
        let image = if level == 0 {
            &self.image
        } else {
            &self.mips[level - 1]
        };
        let mut pixel = Self::bilinear(image, uv);
        if lod.fract() > 0. {
            let other = Self::bilinear(&self.mips[level], uv);
            pixel = Self::lerp(pixel, other, lod.fract());
        }
        pixel
    }

    /// Resolve the opaque scene pass with the default billboard cutoff.
    pub(super) fn sprite(&self, uv: [f32; 2], lod: f32) -> Option<[u8; 4]> {
        let mut pixel = self.filtered(uv, lod);
        if pixel[3] < 0.5 {
            return None;
        }
        pixel[3] = 1.;
        Some(FLinearColor(pixel).to_bgra())
    }

    /// Interpolate linear RGB and coverage with identical weights.
    fn lerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
        std::array::from_fn(|i| a[i] + t * (b[i] - a[i]))
    }

    /// Address texel centers with clamp sampling at the sprite edges.
    fn bilinear(image: &FImage, uv: [f32; 2]) -> [f32; 4] {
        let axis = |u: f32, size: usize| {
            let p = (u * size as f32 - 0.5).clamp(0., (size - 1) as f32);
            (p as usize, (p as usize + 1).min(size - 1), p.fract())
        };
        let (x, x1, fx) = axis(uv[0], image.width);
        let (y, y1, fy) = axis(uv[1], image.height);
        static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
        let linear = LINEAR
            .get_or_init(|| std::array::from_fn(|i| FLinearColor::from_bgra([i as u8; 4]).0[0]));
        let sample = |x: usize, y: usize| {
            let [b, g, r, a] = image.pixels[y * image.width + x];
            [
                linear[r as usize],
                linear[g as usize],
                linear[b as usize],
                f32::from(a) / 255.,
            ]
        };
        let row = |j| Self::lerp(sample(x, j), sample(x1, j), fx);
        Self::lerp(row(y), row(y1), fy)
    }
}
