/// 2D scalar height/displacement map with bilinear UV sampling matching UE 6 FDisplacementMap.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FDisplacementMap {
    pub width: usize,
    pub height: usize,
    pub samples: Vec<f32>,
}

impl FDisplacementMap {
    /// Allocate a zero-initialized `width x height` displacement map.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            samples: vec![0.0; width.saturating_mul(height)],
        }
    }

    /// Return the texel value at clamped integer coordinates `(x, y)`.
    pub fn sample_texel(&self, x: usize, y: usize) -> f32 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let cx = x.min(self.width - 1);
        let cy = y.min(self.height - 1);
        self.samples[cy * self.width + cx]
    }

    /// Bilinearly sample the displacement map at normalized coordinates `(u, v)` in `[0, 1]`.
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        if self.width == 0 || self.height == 0 {
            return 0.0;
        }
        let fx = u.clamp(0.0, 1.0) * (self.width.saturating_sub(1)) as f32;
        let fy = v.clamp(0.0, 1.0) * (self.height.saturating_sub(1)) as f32;
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let v00 = self.sample_texel(x0, y0);
        let v10 = self.sample_texel(x1, y0);
        let v01 = self.sample_texel(x0, y1);
        let v11 = self.sample_texel(x1, y1);
        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;
        top + (bot - top) * ty
    }
}
