use crate::i_audio_encoder::{FAudioEncoderBuffers, FSoundQualityInfo, IAudioEncoder};

/// Streaming PCM16 WAV encoder.
pub struct FWavEncoder {
    buffers: FAudioEncoderBuffers,
    callback_size: i32,
}

impl FWavEncoder {
    /// Create and initialize a WAV encoder for the supplied quality info.
    pub fn new(in_info: &FSoundQualityInfo, audio_callback_size: i32) -> Self {
        let audio_slack = (audio_callback_size * 4).max(0) as u32;
        let data_slack = (audio_callback_size * 4 * 4 * 2).max(0) as u32;
        let mut encoder = Self {
            buffers: FAudioEncoderBuffers::new(audio_slack, data_slack),
            callback_size: audio_callback_size,
        };
        encoder.init(in_info);
        encoder
    }

    /// Return the compressed packet size.
    pub fn get_compressed_packet_size(&self) -> i32 {
        0
    }

    /// Return the number of samples required for one encode step.
    pub fn samples_required_per_encode(&self) -> i64 {
        self.callback_size as i64
    }

    /// Write the PCM16 WAV header.
    pub fn start_file(
        &mut self,
        in_quality_info: &FSoundQualityInfo,
        out_file_start: &mut Vec<u8>,
    ) -> bool {
        out_file_start.clear();
        out_file_start.extend_from_slice(b"RIFF");
        append_u32(out_file_start, in_quality_info.sample_data_size + 36);
        out_file_start.extend_from_slice(b"WAVE");
        out_file_start.extend_from_slice(b"fmt ");
        append_u32(out_file_start, 16);
        append_u16(out_file_start, 1);
        append_u16(out_file_start, in_quality_info.num_channels as u16);
        append_u32(out_file_start, in_quality_info.sample_rate);
        let byte_rate = in_quality_info
            .sample_rate
            .saturating_mul(in_quality_info.num_channels)
            .saturating_mul(2);
        append_u32(out_file_start, byte_rate);
        append_u16(out_file_start, 2);
        append_u16(out_file_start, 16);
        out_file_start.extend_from_slice(b"data");
        append_u32(out_file_start, in_quality_info.sample_data_size);
        true
    }

    /// Encode floating-point audio into PCM16 little-endian bytes.
    pub fn encode_chunk(&mut self, in_audio: &[f32], out_bytes: &mut Vec<u8>) -> bool {
        out_bytes.clear();
        out_bytes.reserve(in_audio.len() * 2);
        for &sample in in_audio {
            let pcm = (sample * 32767.0f32) as i16;
            out_bytes.extend_from_slice(&pcm.to_le_bytes());
        }
        true
    }

    /// Finish the WAV stream; no trailer is required.
    pub fn end_file(&mut self, _out_bytes: &mut Vec<u8>) -> bool {
        true
    }
}

impl IAudioEncoder for FWavEncoder {
    /// Return the shared streaming buffers.
    fn buffers_mut(&mut self) -> &mut FAudioEncoderBuffers {
        &mut self.buffers
    }

    /// Return the compressed packet size.
    fn get_compressed_packet_size(&self) -> i32 {
        FWavEncoder::get_compressed_packet_size(self)
    }

    /// Return the number of samples required for one encode step.
    fn samples_required_per_encode(&self) -> i64 {
        FWavEncoder::samples_required_per_encode(self)
    }

    /// Write the PCM16 WAV header.
    fn start_file(
        &mut self,
        in_quality_info: &FSoundQualityInfo,
        out_file_start: &mut Vec<u8>,
    ) -> bool {
        FWavEncoder::start_file(self, in_quality_info, out_file_start)
    }

    /// Encode floating-point audio into PCM16 little-endian bytes.
    fn encode_chunk(&mut self, in_audio: &[f32], out_bytes: &mut Vec<u8>) -> bool {
        FWavEncoder::encode_chunk(self, in_audio, out_bytes)
    }

    /// Finish the WAV stream.
    fn end_file(&mut self, out_bytes: &mut Vec<u8>) -> bool {
        FWavEncoder::end_file(self, out_bytes)
    }
}

/// Append a little-endian 32-bit integer.
fn append_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append a little-endian 16-bit integer.
fn append_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}
