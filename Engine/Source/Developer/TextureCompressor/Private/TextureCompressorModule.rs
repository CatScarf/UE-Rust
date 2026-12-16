use rayon::prelude::*;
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
        let mut scratch = Vec::with_capacity(linear.capacity() / 2);
        let mut bytes = Vec::with_capacity(linear.capacity());
        while width > 1 || height > 1 {
            let (w, h) = ((width / 2).max(1), (height / 2).max(1));
            let initial = linear.is_empty();
            bytes.clear();
            let row = if height > 1 { width } else { 0 };
            let column = usize::from(width > 1);
            let filter = |index: usize| {
                let a = (index / w) * 2 * width + 2 * (index % w);
                let indices = [a, a + column, a + row, a + row + column];
                let [p, q, r, s] = if initial {
                    indices.map(|i| decode_pixel(source[i]))
                } else {
                    indices.map(|i| linear[i])
                };
                std::array::from_fn(|i| (p[i] + q[i] + r[i] + s[i]) * 0.25)
            };
            let encode = |average: [f32; 4]| {
                let [blue, green, red, alpha] = average;
                if srgb {
                    FLinearColor([red, green, blue, alpha]).to_bgra()
                } else {
                    average.map(|v| (v * 255.).round() as u8)
                }
            };
            let count = w * h;
            if count >= 16384 {
                (0..count)
                    .into_par_iter()
                    .with_min_len(4096)
                    .map(filter)
                    .collect_into_vec(&mut scratch);
                scratch
                    .par_iter()
                    .with_min_len(4096)
                    .map(|&v| encode(v))
                    .collect_into_vec(&mut bytes);
                std::mem::swap(&mut linear, &mut scratch);
            } else {
                scratch.clear();
                for index in 0..count {
                    let value = filter(index);
                    scratch.push(value);
                    bytes.push(encode(value));
                }
                std::mem::swap(&mut linear, &mut scratch);
            }
            output(w, h, &bytes);
            width = w;
            height = h;
        }
        Ok(())
    }
}
