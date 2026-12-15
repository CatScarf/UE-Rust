use crate::circular_audio_buffer::TCircularAudioBuffer;

/// Metadata describing audio to be encoded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FSoundQualityInfo {
    pub quality: i32,
    pub num_channels: u32,
    pub sample_rate: u32,
    pub sample_data_size: u32,
    pub duration: f32,
    pub b_streaming: bool,
    pub debug_name: String,
}

/// Streaming buffers shared by encoder implementations.
pub struct FAudioEncoderBuffers {
    pub uncompressed_audio_buffer: TCircularAudioBuffer<f32>,
    pub compressed_data_buffer: TCircularAudioBuffer<u8>,
}

impl FAudioEncoderBuffers {
    /// Create encoder buffers with the requested slack lengths.
    pub fn new(audio_buffer_slack: u32, data_buffer_slack: u32) -> Self {
        Self {
            uncompressed_audio_buffer: TCircularAudioBuffer::new(audio_buffer_slack),
            compressed_data_buffer: TCircularAudioBuffer::new(data_buffer_slack),
        }
    }
}

/// Runtime audio encoder interface.
pub trait IAudioEncoder {
    /// Return the shared streaming buffers.
    fn buffers_mut(&mut self) -> &mut FAudioEncoderBuffers;

    /// Return the compressed packet size required for self-contained packets.
    fn get_compressed_packet_size(&self) -> i32;

    /// Return the number of samples required for one encode step.
    fn samples_required_per_encode(&self) -> i64;

    /// Write the container header for the supplied quality information.
    fn start_file(
        &mut self,
        in_quality_info: &FSoundQualityInfo,
        out_file_start: &mut Vec<u8>,
    ) -> bool;

    /// Encode one chunk of uncompressed audio.
    fn encode_chunk(&mut self, in_audio: &[f32], out_bytes: &mut Vec<u8>) -> bool;

    /// Write the container trailer.
    fn end_file(&mut self, out_bytes: &mut Vec<u8>) -> bool;

    /// Push uncompressed audio and optionally encode immediately.
    fn push_audio(
        &mut self,
        in_buffer: &[f32],
        num_samples: i32,
        b_encode_if_possible: bool,
    ) -> bool {
        let num_samples = num_samples.max(0) as usize;
        if in_buffer.len() < num_samples {
            return false;
        }
        {
            let buffers = self.buffers_mut();
            if buffers.uncompressed_audio_buffer.remainder() < num_samples as u32 {
                return false;
            }
            buffers
                .uncompressed_audio_buffer
                .push_slice(&in_buffer[..num_samples]);
        }
        if b_encode_if_possible {
            self.encode_if_possible()
        } else {
            true
        }
    }

    /// Pop compressed bytes from the output buffer.
    fn pop_data(&mut self, out_data: &mut [u8]) -> i32 {
        self.buffers_mut()
            .compressed_data_buffer
            .pop_slice(out_data) as i32
    }

    /// Encode one available chunk if enough uncompressed audio is buffered.
    fn encode_if_possible(&mut self) -> bool {
        let required_samples = self.samples_required_per_encode();
        if required_samples <= 0 {
            return false;
        }
        let available = self.buffers_mut().uncompressed_audio_buffer.num();
        if available as i64 > required_samples {
            let mut current_audio = vec![0.0f32; required_samples as usize];
            self.buffers_mut()
                .uncompressed_audio_buffer
                .pop_slice(&mut current_audio);
            let mut current_compressed = Vec::new();
            if !self.encode_chunk(&current_audio, &mut current_compressed) {
                return false;
            }
            let pushed = self
                .buffers_mut()
                .compressed_data_buffer
                .push_slice(&current_compressed);
            if pushed != current_compressed.len() {
                return false;
            }
        }
        true
    }

    /// Finalize encoding and return the remaining compressed byte count.
    fn finalize(&mut self) -> i64 {
        self.encode_if_possible();
        let mut trailer = Vec::new();
        self.end_file(&mut trailer);
        {
            let buffers = self.buffers_mut();
            let pushed = buffers.compressed_data_buffer.push_slice(&trailer);
            if pushed != trailer.len() {
                return pushed as i64 - trailer.len() as i64;
            }
        }
        self.buffers_mut().compressed_data_buffer.num() as i64
    }

    /// Initialize the encoder and push its container header.
    fn init(&mut self, in_quality_info: &FSoundQualityInfo) {
        let mut header = Vec::new();
        self.start_file(in_quality_info, &mut header);
        self.buffers_mut()
            .compressed_data_buffer
            .push_slice(&header);
    }
}
