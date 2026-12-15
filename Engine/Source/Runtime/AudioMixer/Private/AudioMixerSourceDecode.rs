use signal_processing::float_array_math;
use std::sync::{Arc, Mutex};

const NUM_AUDIO_DECOMPRESSION_PRECACHE_BUFFERS: usize = 2;

/// Decoder buffer type selected for a decode task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EBufferType {
    #[default]
    Invalid,
    Pcm,
    PcmRealTime,
    Streaming,
    Count,
}

/// Type of work represented by an audio task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioTaskType {
    Header,
    Decode,
    #[default]
    Invalid,
}

/// Safe PCM16 decoder interface consumed by the decode task.
pub trait ICompressedAudioInfo: Send {
    /// Decode one block of PCM16 samples and return whether the source finished or looped.
    fn read_compressed_data(
        &mut self,
        destination: &mut [i16],
        looping: bool,
        buffer_size: usize,
    ) -> bool;

    /// Stream one block and report the number of bytes produced.
    fn stream_compressed_data(
        &mut self,
        _destination: &mut [i16],
        _looping: bool,
        _buffer_size: usize,
        out_num_bytes_streamed: &mut i32,
    ) -> bool {
        *out_num_bytes_streamed = -1;
        false
    }
}

/// Data required to decode one audio block.
#[derive(Clone)]
pub struct FDecodeAudioTaskData {
    pub audio_data: Arc<Mutex<Vec<f32>>>,
    pub decompression_state: Option<Arc<Mutex<dyn ICompressedAudioInfo>>>,
    pub buffer_type: EBufferType,
    pub num_channels: i32,
    pub num_precache_frames: i32,
    pub num_frames_to_decode: i32,
    pub b_looping_mode: bool,
    pub b_skip_first_buffer: bool,
    pub b_force_sync_decode: bool,
    pub b_block_for_chunk_loads: bool,
}

impl Default for FDecodeAudioTaskData {
    /// Initialize an empty PCM decode request.
    fn default() -> Self {
        Self {
            audio_data: Arc::new(Mutex::new(Vec::new())),
            decompression_state: None,
            buffer_type: EBufferType::Invalid,
            num_channels: 0,
            num_precache_frames: 0,
            num_frames_to_decode: 0,
            b_looping_mode: false,
            b_skip_first_buffer: false,
            b_force_sync_decode: false,
            b_block_for_chunk_loads: false,
        }
    }
}

/// Results produced by a decode task.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FDecodeAudioTaskResults {
    pub b_is_finished_or_looped: bool,
    pub num_samples_written: i32,
}

/// Handle to a decode job.
pub trait IAudioTask: Send {
    /// Return whether the job has completed.
    fn is_done(&self) -> bool;

    /// Return the kind of work represented by the task.
    fn get_type(&self) -> EAudioTaskType;

    /// Block until the job has completed.
    fn ensure_completion(&mut self);

    /// Cancel the job if it is still running.
    fn cancel_task(&mut self);

    /// Return the decoded results.
    fn get_result(&self) -> FDecodeAudioTaskResults {
        FDecodeAudioTaskResults::default()
    }
}

struct FDecodeHandle {
    result: FDecodeAudioTaskResults,
    is_done: bool,
}

impl FDecodeHandle {
    /// Create a completed handle from a decode task result.
    fn new(result: FDecodeAudioTaskResults) -> Self {
        Self {
            result,
            is_done: true,
        }
    }
}

impl IAudioTask for FDecodeHandle {
    /// Return whether the decode job completed.
    fn is_done(&self) -> bool {
        self.is_done
    }

    /// Return the decode task type.
    fn get_type(&self) -> EAudioTaskType {
        EAudioTaskType::Decode
    }

    /// Synchronous tasks are already complete.
    fn ensure_completion(&mut self) {}

    /// Mark the synchronous task as cancelled.
    fn cancel_task(&mut self) {
        self.is_done = true;
    }

    /// Return the decode results.
    fn get_result(&self) -> FDecodeAudioTaskResults {
        self.result
    }
}

/// Decode one block of PCM16 samples into normalized floats.
fn decode_task_data(data: &FDecodeAudioTaskData) -> FDecodeAudioTaskResults {
    if data.num_channels <= 0 || data.num_frames_to_decode <= 0 {
        return FDecodeAudioTaskResults::default();
    }
    let Some(decompression_state) = data.decompression_state.as_ref() else {
        return FDecodeAudioTaskResults::default();
    };
    let num_channels = data.num_channels as usize;
    let num_frames = data.num_frames_to_decode as usize;
    let num_samples = num_channels * num_frames;
    let byte_size = num_samples * 2;
    let mut pcm_buffer = vec![0i16; num_samples];
    let mut state = match decompression_state.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if data.b_skip_first_buffer {
        let precache_frames = data.num_precache_frames.max(0) as usize;
        let precache_samples = num_channels * precache_frames;
        let precache_bytes = precache_samples * 2;
        let mut skip_buffer = vec![0i16; precache_samples];
        let mut num_bytes_streamed = precache_bytes as i32;
        for _ in 0..NUM_AUDIO_DECOMPRESSION_PRECACHE_BUFFERS {
            if data.buffer_type == EBufferType::Streaming {
                let _ = state.stream_compressed_data(
                    &mut skip_buffer,
                    data.b_looping_mode,
                    precache_bytes,
                    &mut num_bytes_streamed,
                );
            } else {
                let _ = state.read_compressed_data(
                    &mut skip_buffer,
                    data.b_looping_mode,
                    precache_bytes,
                );
            }
        }
    }
    let mut num_bytes_streamed = byte_size as i32;
    let finished = if data.buffer_type == EBufferType::Streaming {
        state.stream_compressed_data(
            &mut pcm_buffer,
            data.b_looping_mode,
            byte_size,
            &mut num_bytes_streamed,
        )
    } else {
        state.read_compressed_data(&mut pcm_buffer, data.b_looping_mode, byte_size)
    };
    let num_samples_streamed = ((num_bytes_streamed.max(0) as usize) / 2).min(pcm_buffer.len());
    let mut converted = vec![0.0f32; num_samples_streamed];
    float_array_math::array_pcm16_to_float(&pcm_buffer[..num_samples_streamed], &mut converted);
    let mut audio_data = match data.audio_data.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let copy_count = audio_data.len().min(converted.len());
    audio_data[..copy_count].copy_from_slice(&converted[..copy_count]);
    FDecodeAudioTaskResults {
        b_is_finished_or_looped: finished,
        num_samples_written: num_samples_streamed as i32,
    }
}

/// Create a synchronous decode task for a block of audio.
pub fn create_decode_audio_task(in_job_data: &FDecodeAudioTaskData) -> Box<dyn IAudioTask> {
    let result = decode_task_data(in_job_data);
    Box::new(FDecodeHandle::new(result))
}
