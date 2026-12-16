use std::fs;
use std::path::Path;

use signal_processing::i_audio_encoder::FSoundQualityInfo;
use signal_processing::opus_encoder::{FOpusEncoder, parse_ogg_pages};

use crate::sound_file::{FSoundFileDescription, ISoundFileReader};
use crate::sound_file_io_enums::sound_file_error;
use crate::sound_file_io_manager_impl::FSoundFileReaderImpl;

/// Recognized container / codec format inferred from an audio file extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EAudioFileCodec {
    Wav,
    Aiff,
    Opus,
    Vorbis,
    Binka,
}

/// Streaming audio file reader matching UE 6 `FAudioFileReader`.
#[derive(Clone, Debug)]
pub struct FAudioFileReader {
    codec: Option<EAudioFileCodec>,
    quality_info: FSoundQualityInfo,
    decoded_samples: Vec<f32>,
    read_cursor: usize,
}

impl FAudioFileReader {
    /// Identify the codec format for a file path by case-insensitive extension.
    pub fn codec_for_path(path: &str) -> Option<EAudioFileCodec> {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".wav") {
            Some(EAudioFileCodec::Wav)
        } else if lower.ends_with(".aif") || lower.ends_with(".aiff") {
            Some(EAudioFileCodec::Aiff)
        } else if lower.ends_with(".opus") {
            Some(EAudioFileCodec::Opus)
        } else if lower.ends_with(".vorbis") || lower.ends_with(".ogg") {
            Some(EAudioFileCodec::Vorbis)
        } else if lower.ends_with(".binka") {
            Some(EAudioFileCodec::Binka)
        } else {
            None
        }
    }

    /// Open and parse an audio file from disk matching UE `FAudioFileReader(const FString&)`.
    pub fn open(path: impl AsRef<Path>) -> Self {
        let path_ref = path.as_ref();
        let path_str = path_ref.to_string_lossy();
        let Ok(bytes) = fs::read(path_ref) else {
            return Self::invalid();
        };
        Self::from_bytes(&path_str, &bytes)
    }

    /// Decode an in-memory audio payload using its path extension to choose the codec.
    pub fn from_bytes(path_hint: &str, bytes: &[u8]) -> Self {
        let Some(codec) = Self::codec_for_path(path_hint) else {
            return Self::invalid();
        };
        match codec {
            EAudioFileCodec::Wav | EAudioFileCodec::Aiff | EAudioFileCodec::Vorbis => {
                Self::decode_sound_file_io(codec, path_hint, bytes)
            }
            EAudioFileCodec::Opus => Self::decode_ogg_opus(path_hint, bytes),
            EAudioFileCodec::Binka => Self::decode_binka_pcm(path_hint, bytes),
        }
    }

    /// Construct an empty invalid reader with `num_channels == 0`.
    fn invalid() -> Self {
        Self {
            codec: None,
            quality_info: FSoundQualityInfo::default(),
            decoded_samples: Vec::new(),
            read_cursor: 0,
        }
    }

    /// Decode WAV, AIFF, or tagged Vorbis payloads via `FSoundFileReaderImpl`.
    fn decode_sound_file_io(codec: EAudioFileCodec, path_hint: &str, bytes: &[u8]) -> Self {
        let mut reader = FSoundFileReaderImpl::new();
        if reader.init_from_data(bytes) != sound_file_error::Type::None {
            return Self::invalid();
        }
        let mut desc = FSoundFileDescription::default();
        let mut channel_map = Vec::new();
        if reader.get_description(&mut desc, &mut channel_map) != sound_file_error::Type::None {
            return Self::invalid();
        }
        let total_samples = (desc.num_frames.max(0) as usize) * (desc.num_channels.max(0) as usize);
        let mut samples = vec![0.0f32; total_samples];
        let mut samples_read = 0i64;
        if reader.read_samples_f32(&mut samples, total_samples as i64, &mut samples_read)
            != sound_file_error::Type::None
        {
            return Self::invalid();
        }
        samples.truncate(samples_read.max(0) as usize);
        let sr = desc.sample_rate.max(1) as u32;
        let ch = desc.num_channels.max(0) as u32;
        let duration = if ch > 0 {
            (samples.len() / ch as usize) as f32 / sr as f32
        } else {
            0.0
        };
        Self {
            codec: Some(codec),
            quality_info: FSoundQualityInfo {
                quality: 100,
                num_channels: ch,
                sample_rate: sr,
                sample_data_size: (samples.len() * 2) as u32,
                duration,
                b_streaming: false,
                debug_name: path_hint.to_string(),
            },
            decoded_samples: samples,
            read_cursor: 0,
        }
    }

    /// Decode an Ogg-encapsulated Opus stream produced by `FOpusEncoder` or SoundFileIO.
    fn decode_ogg_opus(path_hint: &str, bytes: &[u8]) -> Self {
        if let Ok(pages) = parse_ogg_pages(bytes)
            && !pages.is_empty()
            && pages[0].payload.starts_with(b"OpusHead")
            && pages[0].payload.len() >= 19
        {
            let head = &pages[0].payload;
            let channels = u32::from(head[9]).max(1);
            let preskip = u16::from_le_bytes([head[10], head[11]]) as usize;
            let sample_rate =
                u32::from_le_bytes([head[12], head[13], head[14], head[15]]).max(8_000);
            let mut decoded = Vec::new();
            for page in pages.iter().skip(2) {
                if page.payload.is_empty() {
                    continue;
                }
                if let Ok((_, chunk)) = FOpusEncoder::decode_opus_packet(&page.payload) {
                    decoded.extend_from_slice(&chunk);
                }
            }
            let skip_samples = preskip.saturating_mul(channels as usize).min(decoded.len());
            if skip_samples > 0 {
                decoded.drain(0..skip_samples);
            }
            let duration = (decoded.len() / channels as usize) as f32 / sample_rate as f32;
            return Self {
                codec: Some(EAudioFileCodec::Opus),
                quality_info: FSoundQualityInfo {
                    quality: 100,
                    num_channels: channels,
                    sample_rate,
                    sample_data_size: (decoded.len() * 2) as u32,
                    duration,
                    b_streaming: false,
                    debug_name: path_hint.to_string(),
                },
                decoded_samples: decoded,
                read_cursor: 0,
            };
        }
        Self::decode_sound_file_io(EAudioFileCodec::Opus, path_hint, bytes)
    }

    /// Decode a minimal PCM16 Binka stream (`"BNKA"` magic + ch + sr + PCM16 samples).
    fn decode_binka_pcm(path_hint: &str, bytes: &[u8]) -> Self {
        if bytes.len() < 12 || &bytes[0..4] != b"BNKA" {
            return Self::invalid();
        }
        let channels = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        let sample_rate = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if channels == 0 || sample_rate == 0 {
            return Self::invalid();
        }
        let (pairs, _) = bytes[12..].as_chunks::<2>();
        let decoded: Vec<f32> = pairs
            .iter()
            .map(|p| f32::from(i16::from_le_bytes(*p)) / 32_768.0)
            .collect();
        let duration = (decoded.len() / channels as usize) as f32 / sample_rate as f32;
        Self {
            codec: Some(EAudioFileCodec::Binka),
            quality_info: FSoundQualityInfo {
                quality: 100,
                num_channels: channels,
                sample_rate,
                sample_data_size: (decoded.len() * 2) as u32,
                duration,
                b_streaming: false,
                debug_name: path_hint.to_string(),
            },
            decoded_samples: decoded,
            read_cursor: 0,
        }
    }

    /// Return whether the file was opened and parsed successfully.
    pub fn is_valid(&self) -> bool {
        self.codec.is_some() && self.quality_info.num_channels > 0
    }

    /// Return the detected codec format.
    pub fn codec(&self) -> Option<EAudioFileCodec> {
        self.codec
    }

    /// Return the parsed `FSoundQualityInfo` matching UE `FAudioFileReader::GetFileInfo`.
    pub fn get_file_info(&self) -> FSoundQualityInfo {
        self.quality_info.clone()
    }

    /// Pop `out_audio.len()` float samples, zero-padding past EOF and returning `true` on EOF.
    pub fn pop_audio(&mut self, out_audio: &mut [f32]) -> bool {
        if !self.is_valid() {
            out_audio.fill(0.0);
            return true;
        }
        let remaining = self.decoded_samples.len().saturating_sub(self.read_cursor);
        let to_copy = remaining.min(out_audio.len());
        if to_copy > 0 {
            out_audio[..to_copy].copy_from_slice(
                &self.decoded_samples[self.read_cursor..self.read_cursor + to_copy],
            );
            self.read_cursor += to_copy;
        }
        if to_copy < out_audio.len() {
            out_audio[to_copy..].fill(0.0);
        }
        self.read_cursor >= self.decoded_samples.len()
    }
}
