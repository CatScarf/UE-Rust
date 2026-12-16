use signal_processing::grain_envelope::grain;
use signal_processing::sample_rate_converter::FSampleRateConverter;
use std::sync::{Arc, Mutex};
use ue_engine::sound_wave::USoundWave;

const DECODED_AUDIO_SIZE_IN_SECONDS: f32 = 1.0;
const PLAYHEAD_LERP_TIME: f32 = 0.2;

/// Linearly ramped runtime parameter matching `Audio::FDynamicParameter`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FDynamicParameter {
    current_value: f32,
    start_value: f32,
    target_value: f32,
    lerp_time_sec: f32,
    elapsed_sec: f32,
}

impl FDynamicParameter {
    /// Construct a parameter initialized to `initial_value`.
    pub fn new(initial_value: f32) -> Self {
        Self {
            current_value: initial_value,
            start_value: initial_value,
            target_value: initial_value,
            lerp_time_sec: 0.0,
            elapsed_sec: 0.0,
        }
    }

    /// Set a new target value over `duration_sec` seconds (0 snaps immediately).
    pub fn set(&mut self, target: f32, duration_sec: f32) {
        self.start_value = self.current_value;
        self.target_value = target;
        self.lerp_time_sec = duration_sec.max(0.0);
        self.elapsed_sec = 0.0;
        if self.lerp_time_sec <= 0.0 {
            self.current_value = target;
        }
    }

    /// Advance the interpolation ramp by `delta_sec`.
    pub fn update(&mut self, delta_sec: f32) {
        if self.lerp_time_sec <= 0.0 {
            self.current_value = self.target_value;
            return;
        }
        self.elapsed_sec = (self.elapsed_sec + delta_sec.max(0.0)).min(self.lerp_time_sec);
        let alpha = (self.elapsed_sec / self.lerp_time_sec).clamp(0.0, 1.0);
        self.current_value = self.start_value + (self.target_value - self.start_value) * alpha;
    }

    /// Return the current interpolated value.
    pub fn get_value(&self) -> f32 {
        self.current_value
    }

    /// Return the active interpolation target value.
    pub fn get_target_value(&self) -> f32 {
        self.target_value
    }
}

#[derive(Default)]
struct FDecodedDataChunk {
    frame_start: i32,
    pcm_audio: Vec<f32>,
    num_grains_using_chunk: i32,
}

#[derive(Clone, Copy, Debug)]
struct FGrain {
    current_rendered_frames_count: i32,
    decoded_data_chunk_index: Option<usize>,
    current_read_frame: i32,
    grain_duration_frames: i32,
}

impl Default for FGrain {
    fn default() -> Self {
        Self {
            current_rendered_frames_count: -1,
            decoded_data_chunk_index: None,
            current_read_frame: -1,
            grain_duration_frames: 0,
        }
    }
}

struct ScrubberParams {
    target_playhead_time_seconds: f32,
    target_grain_duration_range: [f32; 2],
}

/// Granular overlapping-Hann audio scrubber matching `Audio::FSoundWaveScrubber`.
pub struct FSoundWaveScrubber {
    audio_mixer_sample_rate: f32,
    source_file_sample_rate: f32,
    source_file_duration_seconds: f32,
    num_channels: usize,
    time_since_playhead_has_not_changed: f32,
    current_playhead_time_seconds: FDynamicParameter,
    decoded_chunks: Vec<FDecodedDataChunk>,
    sound_wave: Option<Arc<USoundWave>>,
    src: FSampleRateConverter,
    grain_envelope: grain::FEnvelope,
    grain_duration_range: [f32; 2],
    grain_duration_seconds: f32,
    current_grain_duration_frames: i32,
    current_half_grain_duration_frames: i32,
    grain_count: i32,
    num_active_grains: i32,
    active_grains: Vec<FGrain>,
    num_frames_till_next_grain_spawn: i32,
    params: Mutex<ScrubberParams>,
    b_is_scrubbing: bool,
    b_is_scrubbing_due_to_being_stationary: bool,
    b_is_scrubbing_while_stationary: bool,
    b_has_error_with_decoder: bool,
}

impl Default for FSoundWaveScrubber {
    /// Construct an uninitialized sound wave scrubber with a 512-frame Hann envelope.
    fn default() -> Self {
        Self::new()
    }
}

impl FSoundWaveScrubber {
    /// Construct a scrubber precomputing its 512-sample Hann grain envelope.
    pub fn new() -> Self {
        let mut grain_envelope = Vec::new();
        grain::generate_envelope_data(&mut grain_envelope, 512, grain::EEnvelope::Hann);
        Self {
            audio_mixer_sample_rate: 0.0,
            source_file_sample_rate: 0.0,
            source_file_duration_seconds: 0.0,
            num_channels: 0,
            time_since_playhead_has_not_changed: 0.0,
            current_playhead_time_seconds: FDynamicParameter::new(0.0),
            decoded_chunks: Vec::new(),
            sound_wave: None,
            src: FSampleRateConverter::new(),
            grain_envelope,
            grain_duration_range: [0.4, 0.05],
            grain_duration_seconds: 0.0,
            current_grain_duration_frames: 0,
            current_half_grain_duration_frames: 0,
            grain_count: 0,
            num_active_grains: 0,
            active_grains: Vec::new(),
            num_frames_till_next_grain_spawn: 0,
            params: Mutex::new(ScrubberParams {
                target_playhead_time_seconds: 0.0,
                target_grain_duration_range: [0.4, 0.05],
            }),
            b_is_scrubbing: false,
            b_is_scrubbing_due_to_being_stationary: true,
            b_is_scrubbing_while_stationary: true,
            b_has_error_with_decoder: false,
        }
    }

    /// Initialize scrubbing against `sound_wave` at `sample_rate` and `playhead_time_seconds`.
    pub fn init(
        &mut self,
        sound_wave: Arc<USoundWave>,
        sample_rate: f32,
        num_channels: usize,
        playhead_time_seconds: f32,
    ) {
        if sample_rate <= 0.0 || num_channels == 0 || sound_wave.sample_rate == 0 {
            self.b_has_error_with_decoder = true;
            return;
        }
        self.audio_mixer_sample_rate = sample_rate;
        self.source_file_sample_rate = sound_wave.sample_rate as f32;
        self.source_file_duration_seconds = sound_wave.duration() as f32;
        self.num_channels = num_channels;
        self.sound_wave = Some(sound_wave);

        let default_range = [0.4, 0.05];
        self.grain_duration_range = default_range;
        self.grain_duration_seconds = default_range[0];
        self.current_playhead_time_seconds
            .set(playhead_time_seconds.max(0.0), 0.0);
        {
            let mut p = self.params.lock().unwrap_or_else(|e| e.into_inner());
            p.target_playhead_time_seconds = self.current_playhead_time_seconds.get_value();
            p.target_grain_duration_range = default_range;
        }

        self.decoded_chunks.clear();
        for _ in 0..3 {
            self.decoded_chunks.push(FDecodedDataChunk {
                frame_start: -1,
                pcm_audio: Vec::new(),
                num_grains_using_chunk: 0,
            });
        }
        self.active_grains.clear();
        self.grain_count = 0;
        self.num_active_grains = 0;
        self.num_frames_till_next_grain_spawn = 0;
        self.b_has_error_with_decoder = false;

        let seek_time = (self.current_playhead_time_seconds.get_value()
            - 0.5 * DECODED_AUDIO_SIZE_IN_SECONDS)
            .max(0.0);
        self.decode_to_data_chunk(0, seek_time);
    }

    /// Enable or disable active audio scrubbing (outputs silence when false).
    pub fn set_is_scrubbing(&mut self, b_is_scrubbing: bool) {
        self.b_is_scrubbing = b_is_scrubbing;
    }

    /// Control whether grains continue rendering when the playhead is stationary.
    pub fn set_is_scrubbing_while_stationary(&mut self, b_scrub_while_stationary: bool) {
        self.b_is_scrubbing_while_stationary = b_scrub_while_stationary;
    }

    /// Update the target playhead position in seconds wrapped into source duration.
    pub fn set_playhead_time(&self, playhead_time_seconds: f32) {
        let mut p = self.params.lock().unwrap_or_else(|e| e.into_inner());
        let clamped = playhead_time_seconds.max(0.0);
        p.target_playhead_time_seconds = if self.source_file_duration_seconds > 0.0 {
            clamped % self.source_file_duration_seconds
        } else {
            0.0
        };
    }

    /// Set slow/fast grain duration bounds clamped to `[0.05, 0.5]` seconds.
    pub fn set_grain_duration_range(&self, range: [f32; 2]) {
        let mut p = self.params.lock().unwrap_or_else(|e| e.into_inner());
        p.target_grain_duration_range = [range[0].clamp(0.05, 0.5), range[1].clamp(0.05, 0.5)];
    }

    /// Return total number of grains spawned since initialization.
    pub fn grain_count(&self) -> i32 {
        self.grain_count
    }

    /// Render interleaved scrubbed audio into `out_audio` and return sample count written.
    pub fn render_audio(&mut self, out_audio: &mut [f32]) -> usize {
        if self.b_has_error_with_decoder || self.sound_wave.is_none() || self.num_channels == 0 {
            return out_audio.len();
        }
        let num_frames = out_audio.len() / self.num_channels;
        if num_frames == 0 {
            return 0;
        }
        let dt = num_frames as f32 / self.audio_mixer_sample_rate;

        let playhead_distance = {
            let p = self.params.lock().unwrap_or_else(|e| e.into_inner());
            let target = p.target_playhead_time_seconds;
            if (target - self.current_playhead_time_seconds.get_target_value()).abs() > 1.0e-4 {
                let delta = (self.current_playhead_time_seconds.get_value() - target).abs();
                if delta > 0.5 {
                    self.current_playhead_time_seconds.set(target, 0.0);
                } else {
                    self.current_playhead_time_seconds
                        .set(target, PLAYHEAD_LERP_TIME);
                }
            }
            let prev = self.current_playhead_time_seconds.get_value();
            self.current_playhead_time_seconds.update(dt);
            if !self.b_is_scrubbing_while_stationary {
                if (prev - self.current_playhead_time_seconds.get_value()).abs() <= 0.001 {
                    self.time_since_playhead_has_not_changed += dt;
                } else {
                    self.time_since_playhead_has_not_changed = 0.0;
                }
                self.b_is_scrubbing_due_to_being_stationary =
                    self.time_since_playhead_has_not_changed < 0.1;
            } else {
                self.b_is_scrubbing_due_to_being_stationary = true;
            }
            self.grain_duration_range = p.target_grain_duration_range;
            (self.current_playhead_time_seconds.get_target_value()
                - self.current_playhead_time_seconds.get_value())
            .abs()
        };

        let alpha = (playhead_distance / PLAYHEAD_LERP_TIME).clamp(0.0, 1.0);
        self.grain_duration_seconds = self.grain_duration_range[0]
            + (self.grain_duration_range[1] - self.grain_duration_range[0]) * alpha;
        self.current_grain_duration_frames =
            ((self.grain_duration_seconds * self.audio_mixer_sample_rate) as i32).max(2);
        self.current_half_grain_duration_frames = (self.current_grain_duration_frames / 2).max(1);

        if self.b_is_scrubbing && self.b_is_scrubbing_due_to_being_stationary {
            if self.active_grains.is_empty() {
                let g = self.spawn_grain();
                if g.grain_duration_frames > 0 {
                    self.active_grains.push(g);
                }
                self.num_frames_till_next_grain_spawn = self.current_half_grain_duration_frames;
            }

            let mut start_render_frame = 0usize;
            let mut num_frames_to_render =
                (self.num_frames_till_next_grain_spawn as usize).min(num_frames);
            let mut num_frames_rendered = 0usize;
            let mut remaining = num_frames;

            while remaining > 0 {
                if !self.active_grains.is_empty() && num_frames_to_render > 0 {
                    self.render_active_grains(out_audio, start_render_frame, num_frames_to_render);
                }
                num_frames_rendered += num_frames_to_render;
                self.num_frames_till_next_grain_spawn =
                    (self.num_frames_till_next_grain_spawn - num_frames_to_render as i32).max(0);
                remaining = num_frames.saturating_sub(num_frames_rendered);

                if self.num_frames_till_next_grain_spawn == 0 {
                    start_render_frame = num_frames - remaining;
                    let g = self.spawn_grain();
                    if g.grain_duration_frames > 0 {
                        self.active_grains.push(g);
                    }
                    self.num_frames_till_next_grain_spawn = self.current_half_grain_duration_frames;
                    num_frames_to_render =
                        (self.num_frames_till_next_grain_spawn as usize).min(remaining);
                }
            }
        }

        out_audio.len()
    }

    fn get_decoded_chunk_index(&self, read_frame: i32) -> Option<usize> {
        for (i, chunk) in self.decoded_chunks.iter().enumerate() {
            if !chunk.pcm_audio.is_empty() {
                let count = (chunk.pcm_audio.len() / self.num_channels) as i32;
                if read_frame >= chunk.frame_start && read_frame < chunk.frame_start + count {
                    return Some(i);
                }
            }
        }
        None
    }

    fn decode_chunk_for_frame(&mut self, read_frame: i32) -> Option<usize> {
        let seek_sec = (read_frame.max(0) as f32) / self.audio_mixer_sample_rate;
        for i in 0..self.decoded_chunks.len() {
            if self.decoded_chunks[i].num_grains_using_chunk == 0 {
                self.decode_to_data_chunk(i, seek_sec);
                return if self.decoded_chunks[i].pcm_audio.is_empty() {
                    None
                } else {
                    Some(i)
                };
            }
        }
        let idx = self.decoded_chunks.len();
        self.decoded_chunks.push(FDecodedDataChunk::default());
        self.decode_to_data_chunk(idx, seek_sec);
        if self.decoded_chunks[idx].pcm_audio.is_empty() {
            None
        } else {
            Some(idx)
        }
    }

    fn decode_to_data_chunk(&mut self, chunk_idx: usize, seek_time_sec: f32) {
        let Some(wave) = &self.sound_wave else {
            self.b_has_error_with_decoder = true;
            return;
        };
        let src_ch = wave.channels.max(1) as usize;
        let total_src_frames = wave.frames();
        let decode_frames =
            ((DECODED_AUDIO_SIZE_IN_SECONDS * self.source_file_sample_rate) as usize).max(1);
        let start_src_frame = ((seek_time_sec.max(0.0) * self.source_file_sample_rate) as usize)
            % total_src_frames.max(1);
        let samples = wave.samples();
        let mut raw = vec![0.0f32; decode_frames * self.num_channels];
        if total_src_frames > 0 {
            for f in 0..decode_frames {
                let sf = (start_src_frame + f) % total_src_frames;
                for c in 0..self.num_channels {
                    let sc = c.min(src_ch - 1);
                    raw[f * self.num_channels + c] = samples[sf * src_ch + sc];
                }
            }
        }
        let pcm = if (self.source_file_sample_rate - self.audio_mixer_sample_rate).abs() > 1.0e-3 {
            self.src.init(
                self.source_file_sample_rate / self.audio_mixer_sample_rate,
                self.num_channels,
            );
            let mut resampled = Vec::new();
            self.src.process_full_buffer_f32(&raw, &mut resampled);
            resampled
        } else {
            raw
        };
        let chunk = &mut self.decoded_chunks[chunk_idx];
        chunk.frame_start = (seek_time_sec.max(0.0) * self.audio_mixer_sample_rate) as i32;
        chunk.pcm_audio = pcm;
    }

    fn spawn_grain(&mut self) -> FGrain {
        if self.b_has_error_with_decoder {
            return FGrain::default();
        }
        let read_frame =
            (self.current_playhead_time_seconds.get_value() * self.audio_mixer_sample_rate) as i32;
        let chunk_idx = self
            .get_decoded_chunk_index(read_frame)
            .or_else(|| self.decode_chunk_for_frame(read_frame));
        let Some(idx) = chunk_idx else {
            return FGrain::default();
        };
        self.decoded_chunks[idx].num_grains_using_chunk += 1;
        self.grain_count += 1;
        self.num_active_grains += 1;
        FGrain {
            current_rendered_frames_count: 0,
            decoded_data_chunk_index: Some(idx),
            current_read_frame: read_frame,
            grain_duration_frames: self.current_grain_duration_frames,
        }
    }

    fn ensure_grain_chunk(&mut self, grain: &mut FGrain) {
        let Some(idx) = grain.decoded_data_chunk_index else {
            grain.current_rendered_frames_count = grain.grain_duration_frames;
            return;
        };
        let frames_in_chunk = (self.decoded_chunks[idx].pcm_audio.len() / self.num_channels) as i32;
        let offset = grain.current_read_frame - self.decoded_chunks[idx].frame_start;
        let avail = frames_in_chunk - offset;
        if offset < 0 || avail <= 0 {
            self.decoded_chunks[idx].num_grains_using_chunk =
                (self.decoded_chunks[idx].num_grains_using_chunk - 1).max(0);
            let new_idx = self
                .get_decoded_chunk_index(grain.current_read_frame)
                .or_else(|| self.decode_chunk_for_frame(grain.current_read_frame));
            if let Some(ni) = new_idx {
                let n_start = self.decoded_chunks[ni].frame_start;
                let n_end =
                    n_start + (self.decoded_chunks[ni].pcm_audio.len() / self.num_channels) as i32;
                if grain.current_read_frame >= n_start && grain.current_read_frame < n_end {
                    grain.decoded_data_chunk_index = Some(ni);
                    self.decoded_chunks[ni].num_grains_using_chunk += 1;
                    return;
                }
            }
            grain.decoded_data_chunk_index = None;
            grain.current_rendered_frames_count = grain.grain_duration_frames;
        }
    }

    fn render_active_grains(
        &mut self,
        out_audio: &mut [f32],
        start_frame: usize,
        num_frames_to_render: usize,
    ) {
        let mut idx = self.active_grains.len();
        while idx > 0 {
            idx -= 1;
            let mut grain = self.active_grains[idx];
            let frames_left_in_grain =
                (grain.grain_duration_frames - grain.current_rendered_frames_count).max(0) as usize;
            let mut left_to_render = num_frames_to_render.min(frames_left_in_grain);
            let mut write_frame = start_frame;
            let mut finished = frames_left_in_grain == 0;

            while left_to_render > 0 && !finished {
                self.ensure_grain_chunk(&mut grain);
                let Some(chunk_idx) = grain.decoded_data_chunk_index else {
                    finished = true;
                    break;
                };
                let chunk = &self.decoded_chunks[chunk_idx];
                let chunk_frames = chunk.pcm_audio.len() / self.num_channels;
                let offset = (grain.current_read_frame - chunk.frame_start).max(0) as usize;
                let avail = chunk_frames.saturating_sub(offset);
                let count = avail.min(left_to_render);
                if count == 0 {
                    finished = true;
                    break;
                }
                let mut r_idx = offset * self.num_channels;
                let mut w_idx = write_frame * self.num_channels;
                for _ in 0..count {
                    let frac = (grain.current_rendered_frames_count as f32
                        / grain.grain_duration_frames.max(1) as f32)
                        .clamp(0.0, 1.0);
                    grain.current_rendered_frames_count += 1;
                    let amp = grain::get_value(&self.grain_envelope, frac);
                    for _ in 0..self.num_channels {
                        out_audio[w_idx] += chunk.pcm_audio[r_idx] * amp;
                        r_idx += 1;
                        w_idx += 1;
                    }
                }
                grain.current_read_frame += count as i32;
                write_frame += count;
                left_to_render -= count;
                finished = grain.current_rendered_frames_count >= grain.grain_duration_frames;
            }

            if finished {
                if let Some(ci) = grain.decoded_data_chunk_index {
                    self.decoded_chunks[ci].num_grains_using_chunk =
                        (self.decoded_chunks[ci].num_grains_using_chunk - 1).max(0);
                }
                self.active_grains.swap_remove(idx);
                self.num_active_grains = (self.num_active_grains - 1).max(0);
            } else {
                self.active_grains[idx] = grain;
            }
        }
    }
}

/// Sound generator wrapper exposing `FSoundWaveScrubber` matching `Audio::FSoundWaveScrubberGenerator`.
#[derive(Default)]
pub struct FSoundWaveScrubberGenerator {
    num_channels: usize,
    scrubber: FSoundWaveScrubber,
}

impl FSoundWaveScrubberGenerator {
    /// Construct a scrubber generator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the underlying scrubber.
    pub fn init(
        &mut self,
        sound_wave: Arc<USoundWave>,
        sample_rate: f32,
        num_channels: usize,
        playhead_time_seconds: f32,
    ) {
        self.num_channels = num_channels;
        self.scrubber
            .init(sound_wave, sample_rate, num_channels, playhead_time_seconds);
    }

    /// Zero `out_audio` and generate scrubbed samples matching `OnGenerateAudio`.
    pub fn on_generate_audio(&mut self, out_audio: &mut [f32]) -> usize {
        out_audio.fill(0.0);
        self.scrubber.render_audio(out_audio)
    }

    /// Return preferred callback sample count (`256 * num_channels`).
    pub fn get_desired_num_samples_to_render_per_callback(&self) -> usize {
        256 * self.num_channels
    }

    /// Scrubbers remain active until stopped by their owning component.
    pub fn is_finished(&self) -> bool {
        false
    }

    /// Forward scrubbing enabled flag.
    pub fn set_is_scrubbing(&mut self, b_is_scrubbing: bool) {
        self.scrubber.set_is_scrubbing(b_is_scrubbing);
    }

    /// Forward stationary scrubbing flag.
    pub fn set_is_scrubbing_while_stationary(&mut self, b_scrub_while_stationary: bool) {
        self.scrubber
            .set_is_scrubbing_while_stationary(b_scrub_while_stationary);
    }

    /// Forward playhead time in seconds.
    pub fn set_playhead_time(&self, playhead_time_seconds: f32) {
        self.scrubber.set_playhead_time(playhead_time_seconds);
    }

    /// Forward grain duration range in seconds.
    pub fn set_grain_duration_range(&self, range: [f32; 2]) {
        self.scrubber.set_grain_duration_range(range);
    }
}

/// Procedural sound wave wrapper managing a `FSoundWaveScrubberGenerator` matching `UScrubbedSound`.
pub struct UScrubbedSound {
    playhead_time_seconds: f32,
    grain_duration_range: [f32; 2],
    b_is_scrubbing: bool,
    b_scrub_while_stationary: bool,
    num_channels: usize,
    sound_wave_to_scrub: Option<Arc<USoundWave>>,
    generator: Option<FSoundWaveScrubberGenerator>,
}

impl Default for UScrubbedSound {
    /// Construct a default scrubbed sound asset.
    fn default() -> Self {
        Self::new()
    }
}

impl UScrubbedSound {
    /// Construct a default `UScrubbedSound`.
    pub fn new() -> Self {
        Self {
            playhead_time_seconds: 0.0,
            grain_duration_range: [0.4, 0.05],
            b_is_scrubbing: false,
            b_scrub_while_stationary: true,
            num_channels: 0,
            sound_wave_to_scrub: None,
            generator: None,
        }
    }

    /// Assign the source `USoundWave` to scrub.
    pub fn set_sound_wave(&mut self, wave: Arc<USoundWave>) {
        self.num_channels = wave.channels as usize;
        self.sound_wave_to_scrub = Some(wave);
    }

    /// Create and initialize the generator at `sample_rate`.
    pub fn create_sound_generator(
        &mut self,
        sample_rate: f32,
    ) -> Option<&mut FSoundWaveScrubberGenerator> {
        let wave = self.sound_wave_to_scrub.as_ref()?.clone();
        let mut gen_inst = FSoundWaveScrubberGenerator::new();
        gen_inst.init(
            wave,
            sample_rate,
            self.num_channels.max(1),
            self.playhead_time_seconds,
        );
        gen_inst.set_is_scrubbing(self.b_is_scrubbing);
        gen_inst.set_is_scrubbing_while_stationary(self.b_scrub_while_stationary);
        gen_inst.set_grain_duration_range(self.grain_duration_range);
        self.generator = Some(gen_inst);
        self.generator.as_mut()
    }

    /// Set scrub playhead time in seconds.
    pub fn set_playhead_time(&mut self, seconds: f32) {
        self.playhead_time_seconds = seconds;
        if let Some(g) = &self.generator {
            g.set_playhead_time(seconds);
        }
    }

    /// Return current playhead time in seconds.
    pub fn get_playhead_time(&self) -> f32 {
        self.playhead_time_seconds
    }

    /// Set grain duration range in seconds.
    pub fn set_grain_duration_range(&mut self, range: [f32; 2]) {
        self.grain_duration_range = range;
        if let Some(g) = &self.generator {
            g.set_grain_duration_range(range);
        }
    }

    /// Toggle active scrubbing.
    pub fn set_is_scrubbing(&mut self, b_is_scrubbing: bool) {
        self.b_is_scrubbing = b_is_scrubbing;
        if let Some(g) = &mut self.generator {
            g.set_is_scrubbing(b_is_scrubbing);
        }
    }

    /// Toggle scrubbing while playhead is stationary.
    pub fn set_is_scrubbing_while_stationary(&mut self, b_scrub_while_stationary: bool) {
        self.b_scrub_while_stationary = b_scrub_while_stationary;
        if let Some(g) = &mut self.generator {
            g.set_is_scrubbing_while_stationary(b_scrub_while_stationary);
        }
    }

    /// Access the active scrubber generator mutably.
    pub fn get_sound_generator_mut(&mut self) -> Option<&mut FSoundWaveScrubberGenerator> {
        self.generator.as_mut()
    }
}
