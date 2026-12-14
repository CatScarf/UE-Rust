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
        let decode_pixel = |pixel: [u8; 4]| {
            std::array::from_fn::<_, 4, _>(|i| {
                if srgb && i < 3 {
                    decode[pixel[i] as usize]
                } else {
                    f32::from(pixel[i]) / 255.
                }
            })
        };
        let mut linear = Vec::<[f32; 4]>::with_capacity((width / 2).max(1) * (height / 2).max(1));
        let mut bytes = Vec::with_capacity(linear.capacity());
        while width > 1 || height > 1 {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            let initial = linear.is_empty();
            bytes.clear();
            let row = if height > 1 { width } else { 0 };
            let column = usize::from(width > 1);
            for y in 0..h {
                for x in 0..w {
                    let a = y * 2 * width + 2 * x;
                    let indices = [a, a + column, a + row, a + row + column];
                    let [p, q, r, s] = if initial {
                        indices.map(|i| decode_pixel(source[i]))
                    } else {
                        indices.map(|i| linear[i])
                    };
                    let average = std::array::from_fn(|i| (p[i] + q[i] + r[i] + s[i]) * 0.25);
                    if initial {
                        linear.push(average);
                    } else {
                        linear[y * w + x] = average;
                    }
                    let [blue, green, red, alpha] = average;
                    bytes.push(if srgb {
                        FLinearColor([red, green, blue, alpha]).to_bgra()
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
