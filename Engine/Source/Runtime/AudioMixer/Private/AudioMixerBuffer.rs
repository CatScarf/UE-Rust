use std::sync::atomic::{AtomicBool, Ordering};
use ue_engine::sound_wave::USoundWave;

/// Default mono PCM staging buffer size matching UE 6 `MONO_PCM_BUFFER_SIZE`.
pub const MONO_PCM_BUFFER_SIZE: i32 = 8192;

/// Mixer buffer backing format matching `Audio::EBufferType::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EBufferType {
    Pcm,
    PcmPreview,
    PcmRealTime,
    Streaming,
    #[default]
    Invalid,
}

impl EBufferType {
    /// Return UE `LexToString(EBufferType::Type)` text.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invalid => "Invalid",
            Self::PcmPreview => "PCMPreview",
            Self::PcmRealTime => "PCMRealTime",
            Self::Streaming => "Streaming",
            Self::Pcm => "Unknown",
        }
    }
}

/// Decompression mode requested when initializing an `FMixerBuffer`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EDecompressionType {
    Setup,
    Invalid,
    Preview,
    Native,
    RealTime,
    #[default]
    Procedural,
    Streaming,
}

/// Decoded audio buffer metadata and raw PCM storage matching `Audio::FMixerBuffer`.
pub struct FMixerBuffer {
    buffer_type: EBufferType,
    sample_rate: i32,
    num_channels: i32,
    num_frames: u32,
    bits_per_sample: i16,
    data: Vec<u8>,
    source_buffer_size: i32,
    current_chunk_index: i32,
    current_chunk_offset: i32,
    seek_time_sec: f32,
    b_is_real_time_source_ready: AtomicBool,
    b_is_dynamic_resource: bool,
    resource_id: u32,
}

impl FMixerBuffer {
    /// Construct a mixer buffer for `wave` with the requested `buffer_type`.
    pub fn new(wave: &USoundWave, buffer_type: EBufferType) -> Self {
        Self {
            buffer_type,
            sample_rate: wave.sample_rate as i32,
            num_channels: i32::from(wave.channels),
            num_frames: wave.frames() as u32,
            bits_per_sample: 16,
            data: Vec::new(),
            source_buffer_size: 0,
            current_chunk_index: 0,
            current_chunk_offset: 0,
            seek_time_sec: 0.0,
            b_is_real_time_source_ready: AtomicBool::new(false),
            b_is_dynamic_resource: false,
            resource_id: 0,
        }
    }

    /// Initialize an `FMixerBuffer` according to `decompression_type` and `b_force_realtime`.
    pub fn init(
        wave: &USoundWave,
        mut decompression_type: EDecompressionType,
        b_force_realtime: bool,
    ) -> Option<Self> {
        if wave.channels == 0 {
            return None;
        }
        if b_force_realtime
            && !matches!(
                decompression_type,
                EDecompressionType::Setup
                    | EDecompressionType::Streaming
                    | EDecompressionType::Procedural
            )
        {
            decompression_type = EDecompressionType::RealTime;
        }
        match decompression_type {
            EDecompressionType::Setup | EDecompressionType::RealTime => {
                Some(Self::create_real_time_buffer(wave))
            }
            EDecompressionType::Procedural => Some(Self::create_procedural_buffer(wave)),
            EDecompressionType::Streaming => Self::create_streaming_buffer(wave),
            EDecompressionType::Preview => Some(Self::create_preview_buffer(wave, false)),
            EDecompressionType::Native => Some(Self::create_native_buffer(wave)),
            EDecompressionType::Invalid => None,
        }
    }

    /// Create a preview buffer matching `FMixerBuffer::CreatePreviewBuffer`.
    pub fn create_preview_buffer(wave: &USoundWave, b_dynamic_resource: bool) -> Self {
        let mut buf = Self::new(wave, EBufferType::PcmPreview);
        buf.b_is_dynamic_resource = b_dynamic_resource;
        buf.populate_pcm16(wave);
        buf
    }

    /// Create a procedural real-time buffer matching `FMixerBuffer::CreateProceduralBuffer`.
    pub fn create_procedural_buffer(wave: &USoundWave) -> Self {
        let mut buf = Self::new(wave, EBufferType::PcmRealTime);
        buf.resource_id = 0;
        buf.b_is_real_time_source_ready
            .store(true, Ordering::Release);
        buf
    }

    /// Create a native decoded PCM buffer matching `FMixerBuffer::CreateNativeBuffer`.
    pub fn create_native_buffer(wave: &USoundWave) -> Self {
        let mut buf = Self::new(wave, EBufferType::Pcm);
        buf.populate_pcm16(wave);
        buf
    }

    /// Create a streaming buffer matching `FMixerBuffer::CreateStreamingBuffer`.
    pub fn create_streaming_buffer(wave: &USoundWave) -> Option<Self> {
        if wave.channels == 0 || wave.sample_rate == 0 {
            return None;
        }
        let mut buf = Self::new(wave, EBufferType::Streaming);
        buf.source_buffer_size = (wave.samples().len() * std::mem::size_of::<i16>()) as i32;
        buf.b_is_real_time_source_ready
            .store(true, Ordering::Release);
        Some(buf)
    }

    /// Create a real-time compressed decoding buffer matching `FMixerBuffer::CreateRealTimeBuffer`.
    pub fn create_real_time_buffer(wave: &USoundWave) -> Self {
        let mut buf = Self::new(wave, EBufferType::PcmRealTime);
        buf.source_buffer_size = (wave.samples().len() * std::mem::size_of::<i16>()) as i32;
        buf.b_is_real_time_source_ready
            .store(true, Ordering::Release);
        buf
    }

    /// Return byte footprint matching `FMixerBuffer::GetSize`.
    pub fn get_size(&self) -> i32 {
        match self.buffer_type {
            EBufferType::Pcm | EBufferType::PcmPreview => self.data.len() as i32,
            EBufferType::PcmRealTime => {
                self.source_buffer_size + (MONO_PCM_BUFFER_SIZE * self.num_channels)
            }
            EBufferType::Streaming => MONO_PCM_BUFFER_SIZE * self.num_channels,
            EBufferType::Invalid => 0,
        }
    }

    /// Return the current streaming chunk index.
    pub fn get_current_chunk_index(&self) -> i32 {
        self.current_chunk_index
    }

    /// Return the byte offset within the current streaming chunk.
    pub fn get_current_chunk_offset(&self) -> i32 {
        self.current_chunk_offset
    }

    /// Return whether header parsing completed and real-time decoding is ready.
    pub fn is_real_time_source_ready(&self) -> bool {
        if self.is_real_time_buffer() {
            self.b_is_real_time_source_ready.load(Ordering::Acquire)
        } else {
            true
        }
    }

    /// Parse compressed wave metadata and refresh frame count matching `ReadCompressedInfo`.
    pub fn read_compressed_info(&mut self, wave: &USoundWave) -> bool {
        if wave.channels == 0 || wave.samples().is_empty() {
            return false;
        }
        self.sample_rate = wave.sample_rate as i32;
        self.num_channels = i32::from(wave.channels);
        self.num_frames = wave.frames() as u32;
        self.source_buffer_size = (wave.samples().len() * std::mem::size_of::<i16>()) as i32;
        true
    }

    /// Seek the active decompression cursor to `seek_time` seconds.
    pub fn seek(&mut self, seek_time: f32) {
        self.seek_time_sec = seek_time.max(0.0);
        let frame = (self.seek_time_sec * self.sample_rate.max(1) as f32).round() as i32;
        self.current_chunk_offset = frame * self.num_channels * i32::from(self.bits_per_sample / 8);
    }

    /// Return buffer format classification.
    pub fn get_type(&self) -> EBufferType {
        self.buffer_type
    }

    /// Return true for `PcmRealTime` and `Streaming` buffers.
    pub fn is_real_time_buffer(&self) -> bool {
        matches!(
            self.buffer_type,
            EBufferType::PcmRealTime | EBufferType::Streaming
        )
    }

    /// Return raw PCM16 payload bytes.
    pub fn get_pcm_data(&self) -> &[u8] {
        &self.data
    }

    /// Return buffer sample rate in Hz.
    pub fn get_sample_rate(&self) -> f32 {
        self.sample_rate as f32
    }

    /// Return buffer channel count.
    pub fn get_num_channels(&self) -> i32 {
        self.num_channels
    }

    /// Return total audio frames in this buffer.
    pub fn get_num_frames(&self) -> u32 {
        self.num_frames
    }

    /// Override buffer sample rate.
    pub fn init_sample_rate(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate as i32;
    }

    /// Override buffer frame count.
    pub fn init_num_frames(&mut self, num_frames: u32) {
        self.num_frames = num_frames;
    }

    /// Return whether PCM storage is marked as a dynamic resource.
    pub fn is_dynamic_resource(&self) -> bool {
        self.b_is_dynamic_resource
    }

    /// Return the resource identifier (0 for procedural buffers).
    pub fn resource_id(&self) -> u32 {
        self.resource_id
    }

    fn populate_pcm16(&mut self, wave: &USoundWave) {
        self.data.clear();
        self.data.reserve(wave.samples().len() * 2);
        for &s in wave.samples() {
            let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
            self.data.extend_from_slice(&q.to_le_bytes());
        }
    }
}
