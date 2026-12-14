pub struct FImageCoreDelta;

impl FImageCoreDelta {
    /// Recover independent eight-bit predictor strips in place using the native image cut layout.
    pub fn decode(
        data: &mut [u8],
        width: usize,
        height: usize,
        channels: usize,
    ) -> Result<(), String> {
        if width == 0 || height == 0 || !matches!(channels, 1 | 4) {
            return Err(format!("Invalid delta layout {width}x{height}x{channels}"));
        }
        let stride = width.checked_mul(channels).ok_or("Delta row overflow")?;
        if stride.checked_mul(height) != Some(data.len()) {
            return Err("Image delta size mismatch".into());
        }
        let small = width * height <= 136 * 136;
        let pitch = if small || stride <= 4096 {
            stride
        } else {
            let count = stride.div_ceil(4096);
            ((stride + count / 2) / count).next_multiple_of(64)
        };
        for x in (0..stride).step_by(pitch) {
            let size = pitch.min(stride - x);
            let mut cuts = (size / channels * height / 32768).max(1);
            while cuts > 512 {
                cuts /= 2
            }
            let rows = height.div_ceil(cuts);
            for region in data.chunks_mut(rows * stride) {
                Self::restore(region, stride, x, size)
            }
        }
        Ok(())
    }

    /// The first row is absolute and all following channels wrap independently modulo 256.
    fn restore(region: &mut [u8], stride: usize, x: usize, size: usize) {
        let mut rows = region.chunks_exact_mut(stride);
        let Some(first) = rows.next() else { return };
        let mut previous = &first[x..x + size];
        for next in rows {
            let current = &mut next[x..x + size];
            for (byte, &above) in current.iter_mut().zip(previous) {
                *byte = byte.wrapping_add(above)
            }
            previous = current;
        }
    }
}
