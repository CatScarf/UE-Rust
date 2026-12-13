use ue_core::color::FLinearColor;

pub struct FTextureCompressorModule;

impl FTextureCompressorModule {
    /// Filter successive parent levels in linear light and encode only the output samples.
    pub fn generate_mip_chain(
        mut width: usize,
        mut height: usize,
        source: &[[u8; 4]],
        srgb: bool,
        mut output: impl FnMut(usize, usize, &[[u8; 4]]),
    ) -> Result<(), String> {
        if width == 0 || height == 0 || width.checked_mul(height) != Some(source.len()) {
            return Err(format!(
                "Invalid {width}x{height} texture with {} pixels",
                source.len()
            ));
        }
        output(width, height, source);
        if source.len() == 1 {
            return Ok(());
        }
        let decode: [f32; 256] =
            std::array::from_fn(|i| FLinearColor::from_bgra([i as u8; 4]).0[0]);
        let mut linear: Vec<_> = source
            .iter()
            .map(|pixel| {
                std::array::from_fn::<_, 4, _>(|i| {
                    if srgb && i < 3 {
                        decode[pixel[i] as usize]
                    } else {
                        f32::from(pixel[i]) / 255.
                    }
                })
            })
            .collect();
        let mut bytes = Vec::new();
        while width > 1 || height > 1 {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            bytes.clear();
            for y in 0..h {
                for x in 0..w {
                    let a = y * 2 * width + 2 * x;
                    let b = a + usize::from(width > 1);
                    let row = if height > 1 { width } else { 0 };
                    let average = std::array::from_fn(|i| {
                        (linear[a][i] + linear[b][i] + linear[a + row][i] + linear[b + row][i])
                            * 0.25
                    });
                    linear[y * w + x] = average;
                    let [b, g, r, a] = average;
                    bytes.push(if srgb {
                        FLinearColor([r, g, b, a]).to_bgra()
                    } else {
                        average.map(|v| (v * 255.).round() as u8)
                    });
                }
            }
            output(w, h, &bytes);
            width = w;
            height = h;
        }
        Ok(())
    }
}
