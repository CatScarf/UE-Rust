use std::collections::VecDeque;
use std::sync::atomic::{AtomicI32, Ordering};

use crossbeam_queue::SegQueue;
use hashbrown::HashMap;
use signal_processing::param_interpolator::FParam;

use ue_engine::sound_wave::USoundWave;

use crate::audio_mixer_buffer::{EDecompressionType, FMixerBuffer};

/// Handle identifying an active decoding sound source in `FSoundSourceDecoder`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FDecodingSoundSourceHandle {
    pub id: i32,
    pub sound_wave_name: String,
}

impl Default for FDecodingSoundSourceHandle {
    /// Construct an invalid handle (`id = -1`).
    fn default() -> Self {
        Self {
            id: -1,
            sound_wave_name: String::new(),
        }
    }
}

/// Initialization parameters for `FDecodingSoundSource` matching UE `FSourceDecodeInit`.
pub struct FSourceDecodeInit {
    pub sound_wave: USoundWave,
    pub seek_time: f32,
    pub pitch_scale: f32,
    pub volume_scale: f32,
    pub b_force_sync_decode: bool,
    pub handle: FDecodingSoundSourceHandle,
}

impl FSourceDecodeInit {
    /// Construct decode init parameters for a sound wave with UE 6 defaults.
    pub fn for_wave(sound_wave: USoundWave, handle: FDecodingSoundSourceHandle) -> Self {
        Self {
            sound_wave,
            seek_time: 0.0,
            pitch_scale: 1.0,
            volume_scale: 1.0,
            b_force_sync_decode: false,
            handle,
        }
    }
}

/// Per-source streaming resampler and volume/pitch ramp state (`FSourceInfo`).
#[derive(Clone, Debug)]
struct FSourceInfo {
    num_source_channels: usize,
    total_num_frames: u32,
    num_frames_read: u32,
    num_frames_generated: u32,
    current_frame_alpha: f32,
    current_frame_index: i32,
    current_chunk_frames: i32,
    base_pitch_scale: f32,
    pitch_scale: f32,
    pitch_param: FParam,
    pitch_reset_frame: u32,
    volume_param: FParam,
    volume_reset_frame: u32,
    current_frame_values: Vec<f32>,
    next_frame_values: Vec<f32>,
    current_pcm_buffer: Vec<f32>,
    queued_buffers: VecDeque<Vec<f32>>,
    b_looping: bool,
    full_pcm_source: Vec<f32>,
    b_has_started: bool,
    b_is_last_buffer: bool,
}

impl Default for FSourceInfo {
    /// Construct zeroed source info with unity pitch and volume.
    fn default() -> Self {
        let mut pitch_param = FParam::default();
        pitch_param.init();
        pitch_param.set_value(1.0, 0);
        let mut volume_param = FParam::default();
        volume_param.init();
        volume_param.set_value(1.0, 0);
        Self {
            num_source_channels: 0,
            total_num_frames: 0,
            num_frames_read: 0,
            num_frames_generated: 0,
            current_frame_alpha: 0.0,
            current_frame_index: 0,
            current_chunk_frames: 0,
            base_pitch_scale: 1.0,
            pitch_scale: 1.0,
            pitch_param,
            pitch_reset_frame: u32::MAX,
            volume_param,
            volume_reset_frame: u32::MAX,
            current_frame_values: Vec::new(),
            next_frame_values: Vec::new(),
            current_pcm_buffer: Vec::new(),
            queued_buffers: VecDeque::new(),
            b_looping: false,
            full_pcm_source: Vec::new(),
            b_has_started: false,
            b_is_last_buffer: false,
        }
    }
}

/// Real-time decoding sound source with pitch/volume interpolation and upmix/downmix.
pub struct FDecodingSoundSource {
    handle: FDecodingSoundSourceHandle,
    sound_wave: USoundWave,
    mixer_buffer: Option<FMixerBuffer>,
    scratch_buffer: Vec<f32>,
    sample_rate: i32,
    seek_time: f32,
    b_initialized: bool,
    b_force_sync_decode: bool,
    source_info: FSourceInfo,
}

impl FDecodingSoundSource {
    /// Create a decoding sound source from `init_data`.
    pub fn new(init_data: FSourceDecodeInit) -> Self {
        let mut source_info = FSourceInfo::default();
        source_info.volume_param.init();
        source_info
            .volume_param
            .set_value(init_data.volume_scale, 0);
        source_info.pitch_scale = init_data.pitch_scale;
        source_info.b_looping = init_data.sound_wave.looping;

        let mixer_buffer =
            FMixerBuffer::init(&init_data.sound_wave, EDecompressionType::Native, true);
        Self {
            handle: init_data.handle,
            sound_wave: init_data.sound_wave,
            mixer_buffer,
            scratch_buffer: Vec::new(),
            sample_rate: -1,
            seek_time: init_data.seek_time,
            b_initialized: false,
            b_force_sync_decode: init_data.b_force_sync_decode,
            source_info,
        }
    }

    /// Pre-initialize decoding buffers for the requested output `sample_rate`.
    pub fn pre_init(&mut self, output_sample_rate: i32) -> bool {
        if output_sample_rate <= 0 {
            return false;
        }
        self.sample_rate = output_sample_rate;
        let Some(buf) = self.mixer_buffer.as_mut() else {
            return false;
        };
        if self.seek_time > 0.0 {
            buf.seek(self.seek_time);
        }
        true
    }

    /// Return whether the underlying buffer is ready to finish initialization.
    pub fn is_ready_to_init(&self) -> bool {
        self.mixer_buffer
            .as_ref()
            .is_some_and(FMixerBuffer::is_real_time_source_ready)
    }

    /// Finalize initialization and queue initial decoded PCM float buffers.
    pub fn init(&mut self) {
        let Some(buf) = &self.mixer_buffer else {
            return;
        };
        let num_ch = buf.get_num_channels();
        if !(1..=2).contains(&num_ch) || self.sample_rate <= 0 {
            return;
        }
        let ch = num_ch as usize;
        let mut full_pcm = self.sound_wave.samples().to_vec();
        if full_pcm.is_empty() {
            let raw_bytes = buf.get_pcm_data();
            let (pairs, _) = raw_bytes.as_chunks::<2>();
            full_pcm = pairs
                .iter()
                .map(|p| f32::from(i16::from_le_bytes(*p)) / 32_768.0)
                .collect();
        }

        // Apply seek offset if requested
        let seek_frames = ((self.seek_time.max(0.0) * buf.get_sample_rate()).floor() as usize)
            .min(full_pcm.len() / ch);
        if seek_frames > 0 {
            full_pcm.drain(0..seek_frames * ch);
        }

        self.source_info.num_source_channels = ch;
        self.source_info.total_num_frames = (full_pcm.len() / ch) as u32;
        self.source_info.current_frame_values = vec![0.0; ch];
        self.source_info.next_frame_values = vec![0.0; ch];
        self.source_info.base_pitch_scale = buf.get_sample_rate() / (self.sample_rate as f32);
        self.source_info.pitch_param.init();
        self.source_info.pitch_param.set_value(
            self.source_info.base_pitch_scale * self.source_info.pitch_scale,
            0,
        );
        self.source_info.full_pcm_source = full_pcm.clone();
        self.source_info.queued_buffers.clear();
        if !full_pcm.is_empty() {
            // Split into streaming chunks of 1024 frames matching real-time buffer progression
            let chunk_samples = 1024 * ch;
            for chunk in full_pcm.chunks(chunk_samples) {
                self.source_info.queued_buffers.push_back(chunk.to_vec());
            }
        }
        self.b_initialized = true;
    }

    /// Return whether initialization completed successfully.
    pub fn is_initialized(&self) -> bool {
        self.b_initialized
    }

    /// Return whether playback has finished all queued buffers.
    pub fn is_finished(&self) -> bool {
        !self.b_initialized || self.source_info.b_is_last_buffer
    }

    /// Return the source handle.
    pub fn handle(&self) -> &FDecodingSoundSourceHandle {
        &self.handle
    }

    /// Return the underlying sound wave metadata.
    pub fn sound_wave(&self) -> &USoundWave {
        &self.sound_wave
    }

    /// Smoothly ramp the pitch scale over `num_frames` output frames.
    pub fn set_pitch_scale(&mut self, in_pitch_scale: f32, num_frames: u32) {
        self.source_info.pitch_param.set_value(
            self.source_info.base_pitch_scale * in_pitch_scale,
            num_frames as i32,
        );
        self.source_info.pitch_reset_frame = self
            .source_info
            .num_frames_generated
            .saturating_add(num_frames);
    }

    /// Smoothly ramp the volume scale over `num_frames` output frames.
    pub fn set_volume_scale(&mut self, in_volume_scale: f32, num_frames: u32) {
        self.source_info
            .volume_param
            .set_value(in_volume_scale, num_frames as i32);
        self.source_info.volume_reset_frame = self
            .source_info
            .num_frames_generated
            .saturating_add(num_frames);
    }

    /// Set whether decoding runs synchronously.
    pub fn set_force_sync_decode(&mut self, b_should_force_sync_decode: bool) {
        self.b_force_sync_decode = b_should_force_sync_decode;
    }

    /// Advance frame interpolation window across chunk boundaries matching UE `ReadFrame`.
    fn read_frame(&mut self) {
        let info = &mut self.source_info;
        let ch = info.num_source_channels;
        if ch == 0 {
            info.b_is_last_buffer = true;
            return;
        }

        let mut next_out = (info.current_frame_index + info.current_frame_alpha.ceil() as i32)
            >= info.current_chunk_frames;
        let mut curr_out = info.current_frame_index >= info.current_chunk_frames;
        let mut b_read_current = true;

        while next_out || curr_out {
            if next_out && !curr_out {
                b_read_current = false;
                if info.current_pcm_buffer.is_empty() {
                    info.b_is_last_buffer = true;
                    return;
                }
                let start = (info.current_frame_index as usize) * ch;
                for c in 0..ch {
                    info.current_frame_values[c] = info.current_pcm_buffer[start + c];
                }
            }
            if info.queued_buffers.is_empty() && info.b_looping && !info.full_pcm_source.is_empty()
            {
                let chunk_samples = 1024 * ch;
                for chunk in info.full_pcm_source.chunks(chunk_samples) {
                    info.queued_buffers.push_back(chunk.to_vec());
                }
            }
            if let Some(next_buf) = info.queued_buffers.pop_front() {
                info.current_chunk_frames = (next_buf.len() / ch) as i32;
                info.current_pcm_buffer = next_buf;
                if b_read_current {
                    info.current_frame_index =
                        (info.current_frame_index - info.current_chunk_frames).max(0);
                } else {
                    info.current_frame_index = -1;
                }
            } else {
                info.b_is_last_buffer = true;
                return;
            }
            next_out = (info.current_frame_index + 1) >= info.current_chunk_frames;
            curr_out = info.current_frame_index >= info.current_chunk_frames;
        }

        if info.current_pcm_buffer.is_empty() {
            info.b_is_last_buffer = true;
            return;
        }
        let next_start = ((info.current_frame_index + 1) as usize) * ch;
        if b_read_current {
            let curr_start = (info.current_frame_index as usize) * ch;
            for c in 0..ch {
                info.current_frame_values[c] = info.current_pcm_buffer[curr_start + c];
                info.next_frame_values[c] = info.current_pcm_buffer[next_start + c];
            }
        } else {
            for c in 0..ch {
                info.next_frame_values[c] = info.current_pcm_buffer[next_start + c];
            }
        }
    }

    /// Render `in_num_frames` in native source channel count into `out_buffer`.
    fn get_audio_buffer_internal(&mut self, in_num_frames: usize, out_buffer: &mut [f32]) {
        let ch = self.source_info.num_source_channels;
        let mut sample_idx = 0usize;
        for _ in 0..in_num_frames {
            if self.source_info.b_is_last_buffer {
                break;
            }
            let mut b_read_frame = !self.source_info.b_has_started;
            self.source_info.b_has_started = true;

            while self.source_info.current_frame_alpha >= 1.0 {
                b_read_frame = true;
                self.source_info.current_frame_index += 1;
                self.source_info.num_frames_read += 1;
                self.source_info.current_frame_alpha -= 1.0;
            }

            let current_alpha = self.source_info.current_frame_alpha;
            let current_vol = self.source_info.volume_param.update();
            let current_pitch = self.source_info.pitch_param.update();
            self.source_info.current_frame_alpha += current_pitch;

            if b_read_frame {
                self.read_frame();
                if self.source_info.b_is_last_buffer {
                    break;
                }
            }

            for c in 0..ch {
                let curr = self.source_info.current_frame_values[c];
                let next = self.source_info.next_frame_values[c];
                out_buffer[sample_idx] = current_vol * (curr + (next - curr) * current_alpha);
                sample_idx += 1;
            }

            self.source_info.num_frames_generated += 1;
            if self.source_info.num_frames_generated >= self.source_info.pitch_reset_frame {
                self.source_info.pitch_reset_frame = u32::MAX;
                self.source_info.pitch_param.reset();
            }
            if self.source_info.num_frames_generated >= self.source_info.volume_reset_frame {
                self.source_info.volume_reset_frame = u32::MAX;
                self.source_info.volume_param.reset();
            }
        }
    }

    /// Generate `in_num_frames` of audio with requested `in_num_channels` (1 or 2), upmixing or downmixing as needed.
    pub fn get_audio_buffer(
        &mut self,
        in_num_frames: usize,
        in_num_channels: usize,
        out_audio_buffer: &mut Vec<f32>,
    ) -> bool {
        if !self.b_initialized || in_num_channels == 0 {
            return false;
        }
        out_audio_buffer.clear();
        out_audio_buffer.resize(in_num_frames * in_num_channels, 0.0);
        if self.source_info.b_is_last_buffer {
            return false;
        }
        let src_ch = self.source_info.num_source_channels;
        if in_num_channels == src_ch {
            self.get_audio_buffer_internal(in_num_frames, out_audio_buffer);
        } else {
            let mut scratch = std::mem::take(&mut self.scratch_buffer);
            scratch.clear();
            scratch.resize(in_num_frames * src_ch, 0.0);
            self.get_audio_buffer_internal(in_num_frames, &mut scratch);

            if in_num_channels == 2 && src_ch == 1 {
                for (frame_dst, &mono) in out_audio_buffer
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(scratch.iter())
                {
                    let scaled = 0.5 * mono;
                    frame_dst[0] = scaled;
                    frame_dst[1] = scaled;
                }
            } else if in_num_channels == 1 && src_ch == 2 {
                // DEV-008: advance by 2 source samples per stereo frame (fixes UE 6 ++InputSampleIndex bug)
                for (dst, pair) in out_audio_buffer
                    .iter_mut()
                    .zip(scratch.as_chunks::<2>().0.iter())
                {
                    *dst = 0.5 * (pair[0] + pair[1]);
                }
            }
            self.scratch_buffer = scratch;
        }
        true
    }
}

/// Command sent from the audio thread to the render thread in `FSoundSourceDecoder`.
enum FDecoderCommand {
    Add(i32, Box<FDecodingSoundSource>),
    Remove(i32),
    SetPitch(i32, f32),
    SetVolume(i32, f32),
    Reset,
}

/// Multi-source audio decoder manager matching UE 6 `Audio::FSoundSourceDecoder`.
pub struct FSoundSourceDecoder {
    sample_rate: i32,
    next_handle_id: AtomicI32,
    initializing_sources: HashMap<i32, FDecodingSoundSource>,
    decoding_sources: HashMap<i32, FDecodingSoundSource>,
    command_queue: SegQueue<FDecoderCommand>,
}

impl Default for FSoundSourceDecoder {
    /// Construct an uninitialized sound source decoder.
    fn default() -> Self {
        Self::new()
    }
}

impl FSoundSourceDecoder {
    /// Construct a new sound source decoder.
    pub fn new() -> Self {
        Self {
            sample_rate: 48_000,
            next_handle_id: AtomicI32::new(1),
            initializing_sources: HashMap::new(),
            decoding_sources: HashMap::new(),
            command_queue: SegQueue::new(),
        }
    }

    /// Configure the decoder's output sample rate.
    pub fn init(&mut self, sample_rate: i32) {
        self.sample_rate = sample_rate.max(8_000);
    }

    /// Allocate a unique handle for a sound wave.
    pub fn create_source_handle(
        &self,
        sound_wave_name: impl Into<String>,
    ) -> FDecodingSoundSourceHandle {
        let id = self.next_handle_id.fetch_add(1, Ordering::Relaxed);
        FDecodingSoundSourceHandle {
            id,
            sound_wave_name: sound_wave_name.into(),
        }
    }

    /// Begin decoding a sound wave source; promoted to render thread during `update()`.
    pub fn init_decoding_source(&mut self, init_data: FSourceDecodeInit) -> bool {
        let id = init_data.handle.id;
        if id < 0 {
            return false;
        }
        let mut source = FDecodingSoundSource::new(init_data);
        if !source.pre_init(self.sample_rate) {
            return false;
        }
        self.initializing_sources.insert(id, source);
        true
    }

    /// Promote ready initializing sources to the render command queue (audio thread).
    pub fn update(&mut self) {
        let ready_ids: Vec<i32> = self
            .initializing_sources
            .iter()
            .filter_map(|(&id, src)| src.is_ready_to_init().then_some(id))
            .collect();
        for id in ready_ids {
            if let Some(mut src) = self.initializing_sources.remove(&id) {
                src.init();
                self.command_queue
                    .push(FDecoderCommand::Add(id, Box::new(src)));
            }
        }
    }

    /// Pump queued commands on the audio render thread.
    pub fn update_render_thread(&mut self) {
        while let Some(cmd) = self.command_queue.pop() {
            match cmd {
                FDecoderCommand::Add(id, src) => {
                    self.decoding_sources.insert(id, *src);
                }
                FDecoderCommand::Remove(id) => {
                    self.decoding_sources.remove(&id);
                }
                FDecoderCommand::SetPitch(id, pitch) => {
                    if let Some(src) = self.decoding_sources.get_mut(&id) {
                        src.set_pitch_scale(pitch, 512);
                    }
                }
                FDecoderCommand::SetVolume(id, vol) => {
                    if let Some(src) = self.decoding_sources.get_mut(&id) {
                        src.set_volume_scale(vol, 512);
                    }
                }
                FDecoderCommand::Reset => {
                    self.decoding_sources.clear();
                }
            }
        }
    }

    /// Remove a decoding source by handle.
    pub fn remove_decoding_source(&mut self, handle: &FDecodingSoundSourceHandle) {
        self.initializing_sources.remove(&handle.id);
        self.command_queue.push(FDecoderCommand::Remove(handle.id));
    }

    /// Reset all active and pending decoding sources.
    pub fn reset(&mut self) {
        self.initializing_sources.clear();
        self.command_queue.push(FDecoderCommand::Reset);
    }

    /// Update pitch scale for an active decoding source.
    pub fn set_source_pitch_scale(&self, handle: &FDecodingSoundSourceHandle, pitch_scale: f32) {
        self.command_queue
            .push(FDecoderCommand::SetPitch(handle.id, pitch_scale));
    }

    /// Update volume scale for an active decoding source.
    pub fn set_source_volume_scale(&self, handle: &FDecodingSoundSourceHandle, volume_scale: f32) {
        self.command_queue
            .push(FDecoderCommand::SetVolume(handle.id, volume_scale));
    }

    /// Render a decoded audio block for `handle` on the audio render thread.
    pub fn get_source_buffer(
        &mut self,
        handle: &FDecodingSoundSourceHandle,
        num_out_frames: usize,
        num_out_channels: usize,
        out_audio_buffer: &mut Vec<f32>,
    ) -> bool {
        let Some(src) = self.decoding_sources.get_mut(&handle.id) else {
            return false;
        };
        src.get_audio_buffer(num_out_frames, num_out_channels, out_audio_buffer)
    }

    /// Return whether `handle` has finished decoding.
    pub fn is_finished(&self, handle: &FDecodingSoundSourceHandle) -> bool {
        self.decoding_sources
            .get(&handle.id)
            .is_none_or(FDecodingSoundSource::is_finished)
    }

    /// Return whether `handle` is initialized on the render thread.
    pub fn is_initialized(&self, handle: &FDecodingSoundSourceHandle) -> bool {
        self.decoding_sources
            .get(&handle.id)
            .is_some_and(FDecodingSoundSource::is_initialized)
    }
}
