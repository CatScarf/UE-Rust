use core_uobject::{package::FPackage, property::FPropertyTag};

#[derive(Clone, Debug)]
pub struct USlatePostBufferBlur {
    pub gaussian_blur_strength: f32,
}

impl Default for USlatePostBufferBlur {
    /// Initialize UE default Gaussian blur strength for Slate post-buffer processing.
    fn default() -> Self {
        Self {
            gaussian_blur_strength: 10.0,
        }
    }
}

impl USlatePostBufferBlur {
    /// Load GaussianBlurStrength from a native SlatePostBufferBlur export or Blueprint CDO.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let pkg = FPackage::read(bytes).map_err(|e| format!("Read SlatePostBufferBlur: {e}"))?;
        let mut target = None;
        for exp in &pkg.exports {
            let cls = pkg
                .object(exp.class)
                .map_err(|e| format!("Blur class: {e}"))?;
            if cls == "SlatePostBufferBlur"
                || (cls.ends_with("_C") && exp.name.starts_with("Default__"))
            {
                target = Some(exp);
                break;
            }
        }
        let exp = target.ok_or("Missing SlatePostBufferBlur or CDO export")?;
        let tags = FPropertyTag::read(bytes, &pkg, exp)
            .map_err(|e| format!("Read SlatePostBufferBlur tags: {e}"))?;
        let mut blur = Self::default();
        if let Some(tag) = tags.iter().find(|t| t.name == "GaussianBlurStrength") {
            let value = f32::from_le_bytes(
                tag.data
                    .try_into()
                    .map_err(|_| "Invalid GaussianBlurStrength float width".to_owned())?,
            );
            if !value.is_finite() {
                return Err("Non-finite GaussianBlurStrength".into());
            }
            blur.gaussian_blur_strength = value.max(0.0);
        }
        Ok(blur)
    }
}

#[derive(Clone, Debug)]
pub struct FSlatePostBufferBlurProxy {
    pub gaussian_blur_strength_render_thread: f32,
    pub gaussian_blur_strength_pre_draw: f32,
    fence_complete: bool,
}

impl Default for FSlatePostBufferBlurProxy {
    /// Initialize render-thread blur proxy state matching FSlatePostBufferBlurProxy.
    fn default() -> Self {
        Self {
            gaussian_blur_strength_render_thread: 10.0,
            gaussian_blur_strength_pre_draw: 10.0,
            fence_complete: true,
        }
    }
}

impl FSlatePostBufferBlurProxy {
    /// Build a render proxy initialized from a decoded USlatePostBufferBlur asset.
    pub fn from_asset(asset: &USlatePostBufferBlur) -> Self {
        Self {
            gaussian_blur_strength_render_thread: asset.gaussian_blur_strength,
            gaussian_blur_strength_pre_draw: asset.gaussian_blur_strength,
            fence_complete: true,
        }
    }

    /// Synchronize blur strength edits between the UObject and render-thread proxy.
    pub fn on_update_values_render_thread(&mut self, parent: &mut USlatePostBufferBlur) {
        if !self.fence_complete {
            return;
        }
        if (parent.gaussian_blur_strength - self.gaussian_blur_strength_render_thread).abs()
            <= f32::EPSILON
        {
            return;
        }
        let updated_on_render_thread =
            (parent.gaussian_blur_strength - self.gaussian_blur_strength_pre_draw).abs()
                <= f32::EPSILON;
        if updated_on_render_thread {
            parent.gaussian_blur_strength = self.gaussian_blur_strength_render_thread;
            self.gaussian_blur_strength_pre_draw = self.gaussian_blur_strength_render_thread;
        } else {
            let copied = parent.gaussian_blur_strength;
            self.gaussian_blur_strength_pre_draw = copied;
            self.gaussian_blur_strength_render_thread = copied;
        }
    }

    /// Execute copy or separable 2-pass Gaussian blur across packed RGBA8/BGRA8 pixels.
    pub fn post_process(&self, width: usize, height: usize, input: &[[u8; 4]]) -> Vec<[u8; 4]> {
        let total = width.saturating_mul(height);
        if total == 0 || input.len() != total {
            return Vec::new();
        }
        if self.gaussian_blur_strength_render_thread < 1.0e-4 {
            return input.to_vec();
        }
        let weights = Self::gaussian_weights(self.gaussian_blur_strength_render_thread);
        let radius = (weights.len() as isize) - 1;
        let mut temp = vec![[0.0f32; 4]; total];
        for y in 0..height {
            let row = y * width;
            for x in 0..width {
                let mut acc = [0.0f32; 4];
                for dx in -radius..=radius {
                    let sx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                    let w = weights[dx.unsigned_abs()];
                    let p = input[row + sx];
                    for c in 0..4 {
                        acc[c] += f32::from(p[c]) * w;
                    }
                }
                temp[row + x] = acc;
            }
        }
        let mut output = vec![[0u8; 4]; total];
        for y in 0..height {
            for x in 0..width {
                let mut acc = [0.0f32; 4];
                for dy in -radius..=radius {
                    let sy = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                    let w = weights[dy.unsigned_abs()];
                    let p = temp[sy * width + x];
                    for c in 0..4 {
                        acc[c] += p[c] * w;
                    }
                }
                output[y * width + x] = acc.map(|v| v.round().clamp(0.0, 255.0) as u8);
            }
        }
        output
    }

    /// Build normalized non-negative 1D half-kernel weights from GaussianBlurStrength.
    fn gaussian_weights(strength: f32) -> Vec<f32> {
        let sigma = (strength * 0.25).max(0.5);
        let radius = (sigma * 3.0).ceil().clamp(1.0, 32.0) as usize;
        let denom = 2.0 * sigma * sigma;
        let mut half = Vec::with_capacity(radius + 1);
        for i in 0..=radius {
            let d = i as f32;
            half.push((-d * d / denom).exp());
        }
        let sum = half[0] + 2.0 * half[1..].iter().sum::<f32>();
        if sum > 0.0 {
            for w in &mut half {
                *w /= sum;
            }
        }
        half
    }
}
