use ue_core::archive::FArchive;

pub struct FWaveModInfo<'a> {
    pub channels: u16,
    pub sample_rate: u32,
    pub bits_per_sample: u16,
    pub frames: usize,
    floating: bool,
    data: &'a [u8],
}

impl<'a> FWaveModInfo<'a> {
    /// Read an unsigned RIFF field without depending on native struct packing.
    fn word(ar: &mut FArchive<'_>) -> Result<u16, String> {
        let b = ar.take(2).map_err(|e| format!("Missing WAVE word: {e}"))?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    /// Walk word-aligned RIFF chunks, allowing cue and metadata chunks around the sample data.
    pub fn read(bytes: &'a [u8]) -> Result<Self, String> {
        let mut ar = FArchive::new(bytes);
        if ar.take(4).map_err(|e| format!("RIFF signature: {e}"))? != b"RIFF" {
            return Err("Expected RIFF sound data".into());
        }
        let size = ar
            .count("RIFF size")
            .map_err(|e| format!("RIFF body: {e}"))?;
        let body = ar.take(size).map_err(|e| format!("Truncated RIFF: {e}"))?;
        let mut stream = FArchive::new(body);
        if stream.take(4).map_err(|e| format!("RIFF type: {e}"))? != b"WAVE" {
            return Err("Expected WAVE payload".into());
        }
        let mut format = None;
        let mut data = None;
        while stream.position < body.len() {
            let id = stream.take(4).map_err(|e| format!("Chunk ID: {e}"))?;
            let len = stream
                .count("chunk length")
                .map_err(|e| format!("WAVE length: {e}"))?;
            let chunk = stream
                .take(len)
                .map_err(|e| format!("WAVE chunk {id:?}: {e}"))?;
            match id {
                b"fmt " if format.replace(chunk).is_some() => {
                    return Err("Duplicate WAVE format".into());
                }
                b"data" if data.replace(chunk).is_some() => {
                    return Err("Duplicate WAVE data".into());
                }
                _ => {}
            }
            if len % 2 != 0 && stream.position < body.len() {
                stream.take(1).map_err(|e| format!("RIFF padding: {e}"))?;
            }
        }
        let format = format.ok_or("Missing WAVE format")?;
        let data = data.ok_or("Missing PCM samples")?;
        Self::format(format, data).map_err(|e| format!("Invalid WAVE format: {e}"))
    }

    /// Validate the channel stride and encoding before exposing any interleaved frame.
    fn format(format: &[u8], data: &'a [u8]) -> Result<Self, String> {
        let mut ar = FArchive::new(format);
        let mut codec = Self::word(&mut ar).map_err(|e| format!("Encoding: {e}"))?;
        let channels = Self::word(&mut ar).map_err(|e| format!("Channels: {e}"))?;
        let sample_rate = ar.i32("sample rate").map_err(|e| format!("Rate: {e}"))?;
        let rate = ar.i32("byte rate").map_err(|e| format!("Data rate: {e}"))?;
        let stride = Self::word(&mut ar).map_err(|e| format!("Frame size: {e}"))?;
        let bits = Self::word(&mut ar).map_err(|e| format!("PCM width: {e}"))?;
        if codec == 0xfffe {
            let extra = Self::word(&mut ar).map_err(|e| format!("Extension: {e}"))?;
            let ext = ar
                .take(usize::from(extra))
                .map_err(|e| format!("Extended WAVE: {e}"))?;
            if ext.get(8..22) != Some(&[0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]) {
                return Err("Unknown extended WAVE subtype".into());
            }
            codec = u16::from_le_bytes([ext[6], ext[7]]);
        }
        if !matches!((codec, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
            return Err(format!(
                "Unsupported WAVE codec {codec:#x} with {bits} bits"
            ));
        }
        if !(1..=8).contains(&channels)
            || !(1..=768000).contains(&sample_rate)
            || stride != channels * (bits / 8)
            || rate != i32::from(stride) * sample_rate
        {
            return Err(format!(
                "Invalid {channels}ch {sample_rate} Hz stride {stride} byte rate {rate}"
            ));
        }
        if data.is_empty() || !data.len().is_multiple_of(stride as usize) {
            return Err("Incomplete PCM frames".into());
        }
        Ok(Self {
            channels,
            sample_rate: sample_rate as u32,
            bits_per_sample: bits,
            frames: data.len() / stride as usize,
            floating: codec == 3,
            data,
        })
    }

    /// Convert signed PCM, unsigned eight-bit PCM or IEEE float to the mixer's native domain.
    pub fn decode(&self) -> Result<Vec<f32>, String> {
        let total = self.frames * usize::from(self.channels);
        if total > 64 * 1024 * 1024 {
            return Err(format!("Excessive decoded sample count {total}"));
        }
        let mut output = Vec::with_capacity(total);
        for b in self
            .data
            .chunks_exact(usize::from(self.bits_per_sample / 8))
        {
            let sample = match *b {
                [u] => (f32::from(u) - 128.) / 128.,
                [a, b] => f32::from(i16::from_le_bytes([a, b])) / 32768.,
                [a, b, c] => i32::from_le_bytes([0, a, b, c]) as f32 / 2147483648.,
                [a, b, c, d] if self.floating => f32::from_le_bytes([a, b, c, d]),
                [a, b, c, d] => i32::from_le_bytes([a, b, c, d]) as f32 / 2147483648.,
                _ => return Err("Invalid PCM sample width".into()),
            };
            if !sample.is_finite() {
                return Err(format!("Nonfinite sample {}", output.len()));
            }
            output.push(sample)
        }
        Ok(output)
    }
}
