use crate::amp::FAmp;
use crate::dsp;
use crate::dsp::FLinearEase;
use crate::dynamics_processor::{
    EDynamicsProcessingMode, EDynamicsProcessorChannelLinkMode, FDynamicsProcessor,
};
use crate::envelope::FEnvelope;
use crate::envelope_follower::EPeakMode;
use crate::osc::{EOsc, FOsc};
use crate::sample_buffer::TSampleBuffer;
use crate::sample_buffer_reader::{ESeekType, FSampleBufferReader};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicU32, Ordering};

static RANDOM_STATE: AtomicU32 = AtomicU32::new(0x1234_5678);

/// Granulator operating mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EGranularSynthMode {
    #[default]
    Synthesis,
    Granulation,
}

/// Available grain envelope shapes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EGrainEnvelopeType {
    Rectangular,
    Triangle,
    DownwardTriangle,
    UpwardTriangle,
    ExponentialDecay,
    ExponentialIncrease,
    Gaussian,
    Hanning,
    Lanczos,
    Cosine,
    CosineSquared,
    Welch,
    Blackman,
    BlackmanHarris,
    #[default]
    Count,
}

/// Generated grain envelope with fractional lookup.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FGrainEnvelope {
    current_type: EGrainEnvelopeType,
    grain_envelope: Vec<f32>,
}

impl FGrainEnvelope {
    /// Create an empty grain envelope.
    pub fn new() -> Self {
        Self::default()
    }

    /// Generate the requested envelope shape and frame count.
    pub fn generate_envelope(&mut self, envelope_type: EGrainEnvelopeType, num_frames: i32) {
        assert!(
            envelope_type != EGrainEnvelopeType::Count,
            "Grain envelope type must be concrete"
        );
        assert!(num_frames > 1, "Grain envelope needs at least two frames");
        if self.current_type == envelope_type {
            return;
        }
        self.current_type = envelope_type;
        self.grain_envelope.clear();
        self.grain_envelope.resize(num_frames as usize, 0.0);
        let n = num_frames as f32;
        let n_1 = n - 1.0;
        for (index, value) in self.grain_envelope.iter_mut().enumerate() {
            let frame = index as f32;
            *value = match envelope_type {
                EGrainEnvelopeType::Rectangular => 1.0,
                EGrainEnvelopeType::Triangle => {
                    let a = 0.5 * n_1;
                    1.0 - ((frame - a) / a).abs()
                }
                EGrainEnvelopeType::DownwardTriangle => 1.0 - frame / n_1,
                EGrainEnvelopeType::UpwardTriangle => frame / n_1,
                EGrainEnvelopeType::ExponentialDecay => ((frame - n + 1.0) / n_1).powf(4.0),
                EGrainEnvelopeType::ExponentialIncrease => (frame / n_1).powf(4.0),
                EGrainEnvelopeType::Gaussian => {
                    let denom = 0.3 * n_1 / 2.0;
                    (-0.5 * ((frame - 0.5 * n_1) / denom).powf(2.0)).exp()
                }
                EGrainEnvelopeType::Hanning => 0.5 - 0.5 * (2.0 * PI * frame / n_1).cos(),
                EGrainEnvelopeType::Lanczos => {
                    let mut arg = PI * (2.0 * frame / n_1 - 1.0);
                    arg = arg.max(dsp::SMALL_NUMBER);
                    arg.sin() / arg
                }
                EGrainEnvelopeType::Cosine => (frame * PI / n_1).sin(),
                EGrainEnvelopeType::CosineSquared => {
                    let sample = (frame * PI / n_1).sin();
                    sample * sample
                }
                EGrainEnvelopeType::Welch => {
                    let temp = (frame - 0.5 * n_1) / (0.5 * n_1);
                    1.0 - temp * temp
                }
                EGrainEnvelopeType::Blackman => {
                    let theta = 2.0 * PI * frame / n_1;
                    0.42659 - 0.49656 * theta.cos() + 0.076849 * (2.0 * theta).cos()
                }
                EGrainEnvelopeType::BlackmanHarris => {
                    let theta = 2.0 * PI * frame / n_1;
                    0.35875 - 0.48828 * theta.cos() + 0.14158 * (2.0 * theta).cos()
                        - 0.01168 * (4.0 * theta).cos()
                }
                EGrainEnvelopeType::Count => 0.0,
            };
        }
    }

    /// Return the interpolated envelope value at a normalized fraction.
    pub fn get_value(&self, fraction: f32) -> f32 {
        let num_frames = self.grain_envelope.len().saturating_sub(1);
        if self.grain_envelope.is_empty() {
            return 0.0;
        }
        let index = fraction * num_frames as f32;
        let prev_index = (index as i32).clamp(0, num_frames as i32) as usize;
        let next_index = (prev_index + 1).min(num_frames);
        let alpha = index - prev_index as f32;
        let prev = self.grain_envelope.get(prev_index).copied().unwrap_or(0.0);
        let next = self.grain_envelope.get(next_index).copied().unwrap_or(0.0);
        prev + (next - prev) * alpha
    }
}

/// Parameters controlling one grain's playback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FGrainData {
    pub osc_type: EOsc,
    pub buffer_seek_time: f32,
    pub duration_seconds: f32,
    pub pitch_scale: f32,
    pub frequency: f32,
    pub volume: f32,
    pub pan: f32,
}

impl Default for FGrainData {
    /// Create a silent grain data block.
    fn default() -> Self {
        Self {
            osc_type: EOsc::Sine,
            buffer_seek_time: 0.0,
            duration_seconds: 0.0,
            pitch_scale: 0.0,
            frequency: 0.0,
            volume: 0.0,
            pan: 0.0,
        }
    }
}

/// One active grain reading from the sample buffer or an oscillator.
pub struct FGrain {
    grain_id: i32,
    grain_data: FGrainData,
    sample_buffer_reader: FSampleBufferReader,
    osc: FOsc,
    current_pitch: f32,
    current_frequency: f32,
    current_volume_scale: f32,
    current_pan: f32,
    duration_scale: f32,
    current_frame_count: f32,
    end_frame_count: f32,
    speaker_map: [f32; 2],
    frame_scratch: [f32; 2],
}

impl FGrain {
    /// Create a grain initialized for the parent sample rate.
    pub fn new(in_grain_id: i32, sample_rate: i32) -> Self {
        let mut osc = FOsc::new();
        assert!(
            osc.init(sample_rate as f32, 0, None, 0).is_ok(),
            "Failed to initialize grain oscillator"
        );
        let mut sample_buffer_reader = FSampleBufferReader::new();
        sample_buffer_reader.init(sample_rate);
        sample_buffer_reader.set_scrub_mode(false);
        Self {
            grain_id: in_grain_id,
            grain_data: FGrainData::default(),
            sample_buffer_reader,
            osc,
            current_pitch: 0.0,
            current_frequency: 0.0,
            current_volume_scale: 0.0,
            current_pan: 0.0,
            duration_scale: 1.0,
            current_frame_count: 0.0,
            end_frame_count: 0.0,
            speaker_map: [0.5, 0.5],
            frame_scratch: [0.0, 0.0],
        }
    }

    /// Return the grain identifier.
    pub fn get_grain_id(&self) -> i32 {
        self.grain_id
    }

    /// Start the grain with the supplied grain data.
    pub fn play(
        &mut self,
        in_grain_data: &FGrainData,
        mode: EGranularSynthMode,
        sample_buffer: &TSampleBuffer<i16>,
        sample_rate: i32,
    ) {
        self.grain_data = *in_grain_data;
        if mode == EGranularSynthMode::Synthesis {
            self.osc.reset();
            self.osc.set_type(self.grain_data.osc_type);
            self.osc.set_frequency(self.grain_data.frequency);
            self.osc.start();
        }
        self.current_volume_scale = self.grain_data.volume;
        self.current_pan = self.grain_data.pan;
        self.current_pitch = self.grain_data.pitch_scale;
        self.current_frequency = self.grain_data.frequency;
        self.current_frame_count = 0.0;
        self.end_frame_count = self.grain_data.duration_seconds * sample_rate as f32;
        let (left, right) = dsp::get_stereo_pan(self.current_pan);
        self.speaker_map = [left, right];
        if !sample_buffer.get_data().is_empty() {
            let channels = sample_buffer.get_num_channels().max(1);
            let buffer_rate = sample_buffer.get_sample_rate();
            self.sample_buffer_reader.clear_buffer();
            self.sample_buffer_reader
                .set_buffer(sample_buffer.get_data(), channels, buffer_rate);
            self.sample_buffer_reader.set_pitch(self.current_pitch, 0.0);
            self.sample_buffer_reader.seek_time(
                self.grain_data.buffer_seek_time,
                ESeekType::FromBeginning,
                true,
            );
        }
        self.frame_scratch = [0.0, 0.0];
    }

    /// Change the oscillator type used by this grain.
    pub fn set_osc_type(&mut self, in_type: EOsc) {
        self.osc.set_type(in_type);
    }

    /// Set the oscillator frequency.
    pub fn set_osc_frequency(&mut self, in_frequency: f32) {
        self.osc.set_frequency(in_frequency);
    }

    /// Set the oscillator frequency modulation.
    pub fn set_osc_frequency_moduation(&mut self, in_frequency_modulation: f32) {
        self.osc.set_frequency_mod(in_frequency_modulation);
    }

    /// Set the sample reader pitch modulation.
    pub fn set_pitch_modulation(&mut self, in_pitch_modulation: f32) {
        let pitch =
            self.grain_data.pitch_scale * dsp::get_frequency_multiplier(in_pitch_modulation);
        self.sample_buffer_reader.set_pitch(pitch, 0.0);
    }

    /// Set the grain volume scale from a modulation amount.
    pub fn set_volume_modulation(&mut self, in_volume_modulation: f32) {
        self.current_volume_scale = self.grain_data.volume * (1.0 + in_volume_modulation);
    }

    /// Set the grain pan from a modulation amount.
    pub fn set_pan_modulation(&mut self, in_pan_modulation: f32) {
        self.current_pan = self.grain_data.pan * (1.0 + in_pan_modulation);
        if self.current_pan < -1.0 {
            self.current_pan += 1.0;
        }
        if self.current_pan > 1.0 {
            self.current_pan -= 1.0;
        }
        let (left, right) = dsp::get_stereo_pan(self.current_pan);
        self.speaker_map = [left, right];
    }

    /// Set how quickly the grain advances through its envelope.
    pub fn set_duration_scale(&mut self, in_duration_scale: f32) {
        self.duration_scale = in_duration_scale.max(0.0);
    }

    /// Return whether the grain has finished.
    pub fn is_done(&self) -> bool {
        self.current_frame_count >= self.end_frame_count
    }

    /// Advance the envelope and return the current gain.
    fn get_envelope_value(&mut self, grain_envelope: &FGrainEnvelope) -> f32 {
        if self.current_frame_count <= self.end_frame_count {
            let duration_fraction = self.current_frame_count / self.end_frame_count;
            self.current_frame_count += self.duration_scale;
            return self.current_volume_scale * grain_envelope.get_value(duration_fraction);
        }
        0.0
    }

    /// Generate one stereo frame and add it into the output frame.
    pub fn generate_frame(
        &mut self,
        out_stereo_frame: &mut [f32; 2],
        mode: EGranularSynthMode,
        grain_envelope: &FGrainEnvelope,
    ) -> bool {
        if mode == EGranularSynthMode::Granulation {
            self.sample_buffer_reader
                .generate(&mut self.frame_scratch, 1, 2, true);
            let envelope_value = self.get_envelope_value(grain_envelope);
            for channel in 0..2 {
                out_stereo_frame[channel] +=
                    envelope_value * self.frame_scratch[channel] * self.speaker_map[channel];
            }
        } else {
            let envelope_value = self.get_envelope_value(grain_envelope);
            let next_sample = envelope_value * self.osc.generate(None);
            for channel in 0..2 {
                out_stereo_frame[channel] += next_sample * self.speaker_map[channel];
            }
        }
        self.current_frame_count > self.end_frame_count
    }

    /// Return the current grain frequency.
    pub fn get_current_frequency(&self) -> f32 {
        self.current_frequency
    }

    /// Return the current grain pitch.
    pub fn get_current_pitch(&self) -> f32 {
        self.current_pitch
    }

    /// Return the current grain pan.
    pub fn get_current_pan(&self) -> f32 {
        self.current_pan
    }
}

/// One randomized grain parameter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FGrainParam {
    pub modulation: f32,
    pub base: f32,
    pub range: [f32; 2],
}

impl FGrainParam {
    /// Return a random value within the parameter range.
    pub fn get_value(&self) -> f32 {
        frand_range(self.range)
    }

    /// Return the parameter modulation amount.
    pub fn get_modulation(&self) -> f32 {
        self.modulation
    }
}

/// Stereo granular synthesizer and granulator.
pub struct FGranularSynth {
    sample_rate: i32,
    num_channels: i32,
    grain_envelope: FGrainEnvelope,
    mode: EGranularSynthMode,
    grain_osc_type: EOsc,
    grain_envelope_type: EGrainEnvelopeType,
    grain_pool: Vec<FGrain>,
    free_grains: Vec<i32>,
    active_grains: Vec<i32>,
    dead_grains: Vec<i32>,
    grains_per_second: f32,
    grain_probability: f32,
    current_spawn_frame_count: i32,
    next_spawn_frame: i32,
    note_duration_frame_count: i32,
    note_duration_frame_end: i32,
    pan: FGrainParam,
    volume: FGrainParam,
    pitch: FGrainParam,
    frequency: FGrainParam,
    duration: FGrainParam,
    gain_env: FEnvelope,
    amp: FAmp,
    dynamics_processor: FDynamicsProcessor,
    sample_buffer: TSampleBuffer<i16>,
    current_play_head_frame: f32,
    playback_speed: f32,
    num_active_grains: i32,
    b_scrub_mode: bool,
    seeking_playhead_time_frame: FLinearEase,
}

impl Default for FGranularSynth {
    /// Create an uninitialized granular synthesizer.
    fn default() -> Self {
        Self {
            sample_rate: 0,
            num_channels: 0,
            grain_envelope: FGrainEnvelope::new(),
            mode: EGranularSynthMode::Synthesis,
            grain_osc_type: EOsc::Sine,
            grain_envelope_type: EGrainEnvelopeType::Count,
            grain_pool: Vec::new(),
            free_grains: Vec::new(),
            active_grains: Vec::new(),
            dead_grains: Vec::new(),
            grains_per_second: 1.0,
            grain_probability: 1.0,
            current_spawn_frame_count: 0,
            next_spawn_frame: 0,
            note_duration_frame_count: 0,
            note_duration_frame_end: 0,
            pan: FGrainParam::default(),
            volume: FGrainParam::default(),
            pitch: FGrainParam::default(),
            frequency: FGrainParam::default(),
            duration: FGrainParam::default(),
            gain_env: FEnvelope::new(),
            amp: FAmp::new(),
            dynamics_processor: FDynamicsProcessor::new(),
            sample_buffer: TSampleBuffer::new(),
            current_play_head_frame: 0.0,
            playback_speed: 1.0,
            num_active_grains: 0,
            b_scrub_mode: false,
            seeking_playhead_time_frame: FLinearEase::new(),
        }
    }
}

impl FGranularSynth {
    /// Create an uninitialized granular synthesizer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the synthesizer and its initial grain pool.
    pub fn init(&mut self, in_sample_rate: i32, in_num_initial_grains: i32) {
        assert_eq!(self.sample_rate, 0, "Granulator is already initialized");
        self.sample_rate = in_sample_rate;
        self.num_channels = 2;
        self.mode = EGranularSynthMode::Granulation;
        assert!(
            self.gain_env
                .init(self.sample_rate as f32, 0, None, false)
                .is_ok(),
            "Failed to initialize granulator envelope"
        );
        self.amp.init(0, None);
        self.amp.set_gain(1.0);
        self.dynamics_processor
            .init(self.sample_rate as f32, self.num_channels as usize);
        self.dynamics_processor.set_lookahead_msec(3.0);
        self.dynamics_processor.set_attack_time(5.0);
        self.dynamics_processor.set_release_time(100.0);
        self.dynamics_processor.set_threshold(-15.0);
        self.dynamics_processor.set_ratio(5.0);
        self.dynamics_processor.set_knee_bandwidth(10.0);
        self.dynamics_processor.set_input_gain(0.0);
        self.dynamics_processor.set_output_gain(0.0);
        self.dynamics_processor
            .set_channel_link_mode(EDynamicsProcessorChannelLinkMode::Average);
        self.dynamics_processor.set_analog_mode(true);
        self.dynamics_processor.set_peak_mode(EPeakMode::Peak);
        self.dynamics_processor
            .set_processing_mode(EDynamicsProcessingMode::Compressor);
        self.set_grains_per_second(20.0);
        self.set_grain_probability(1.0);
        self.set_grain_envelope_type(EGrainEnvelopeType::Gaussian);
        self.set_grain_osc_type(EOsc::Saw);
        self.set_grain_duration(0.1, [-0.01, 0.01]);
        self.set_grain_pitch(1.0, [0.9, 1.1]);
        self.set_grain_frequency(440.0, [0.0, 0.0]);
        self.set_grain_volume(1.0, [0.9, 1.1]);
        self.set_grain_pan(0.5, [-0.1, 0.1]);
        self.set_attack_time(100.0);
        self.set_decay_time(20.0);
        self.set_sustain_gain(1.0);
        self.set_release_time(500.0);
        self.seeking_playhead_time_frame
            .init(self.sample_rate as f32);
        self.seeking_playhead_time_frame
            .set_value(self.current_play_head_frame, 0.0);
        for index in 0..in_num_initial_grains {
            self.grain_pool.push(FGrain::new(index, self.sample_rate));
            self.free_grains.push(index);
        }
    }

    /// Replace the sample buffer used for granulation.
    pub fn load_sample_buffer(&mut self, in_sample_buffer: &TSampleBuffer<i16>) {
        self.sample_buffer = in_sample_buffer.clone();
    }

    /// Start a granular note.
    pub fn note_on(&mut self, in_midi_note: u32, in_velocity: f32, in_duration_sec: f32) {
        self.gain_env.start();
        self.amp.reset();
        self.amp.set_gain(1.0);
        self.amp.set_velocity(in_velocity);
        self.amp.set_gain_env(1.0);
        self.amp.update();
        self.current_spawn_frame_count = self.next_spawn_frame;
        if in_duration_sec > 0.0 {
            self.note_duration_frame_count = 0;
            self.note_duration_frame_end = (self.sample_rate as f32 * in_duration_sec) as i32;
        } else {
            self.note_duration_frame_end = -1;
        }
        let frequency = dsp::get_frequency_from_midi(in_midi_note as f32);
        self.set_grain_frequency(frequency, [0.0, 0.0]);
    }

    /// Release or kill the current note.
    pub fn note_off(&mut self, _in_midi_note: u32, b_kill: bool) {
        if b_kill {
            self.gain_env.kill();
        } else {
            self.gain_env.stop();
        }
    }

    /// Set the granular note attack time in milliseconds.
    pub fn set_attack_time(&mut self, in_attack_time_msec: f32) {
        self.gain_env.set_attack_time(in_attack_time_msec);
    }

    /// Set the granular note decay time in milliseconds.
    pub fn set_decay_time(&mut self, in_decay_time_sec: f32) {
        self.gain_env.set_decay_time(in_decay_time_sec);
    }

    /// Set the granular note sustain gain.
    pub fn set_sustain_gain(&mut self, in_sustain_gain: f32) {
        self.gain_env.set_sustain_gain(in_sustain_gain);
    }

    /// Set the granular note release time in milliseconds.
    pub fn set_release_time(&mut self, in_release_time_sec: f32) {
        self.gain_env.set_release_time(in_release_time_sec);
    }

    /// Seek the granulation playhead.
    pub fn seek_time(&mut self, in_time_sec: f32, lerp_time_sec: f32, in_seek_type: ESeekType) {
        if self.sample_buffer.get_data().is_empty() {
            return;
        }
        let target_playhead_frame = match in_seek_type {
            ESeekType::FromBeginning => in_time_sec * self.sample_rate as f32,
            ESeekType::FromEnd => {
                let num_frames = self.sample_buffer.get_num_frames() as f32;
                assert!(num_frames > 0.0, "Sample buffer has no frames");
                num_frames - in_time_sec * self.sample_rate as f32
            }
            ESeekType::FromCurrentPosition => {
                self.current_play_head_frame + in_time_sec * self.sample_rate as f32
            }
        };
        if lerp_time_sec == 0.0 {
            self.current_play_head_frame =
                self.get_wrapped_playhead_position(target_playhead_frame);
            self.seeking_playhead_time_frame
                .set_value(self.current_play_head_frame, 0.0);
        } else {
            self.seeking_playhead_time_frame
                .set_value(target_playhead_frame, lerp_time_sec);
        }
    }

    /// Enable or disable scrub mode.
    pub fn set_scrub_mode(&mut self, b_in_scrub_mode: bool) {
        self.b_scrub_mode = b_in_scrub_mode;
    }

    /// Return a playhead frame wrapped into the sample buffer.
    pub fn get_wrapped_playhead_position(&self, playhead_frame: f32) -> f32 {
        let num_frames = self.sample_buffer.get_num_frames() as f32;
        assert!(num_frames > 0.0, "Sample buffer has no frames");
        let mut wrapped = playhead_frame;
        while wrapped < 0.0 {
            wrapped += num_frames;
        }
        while wrapped >= num_frames {
            wrapped -= num_frames;
        }
        wrapped
    }

    /// Set the granulation playhead speed in frames per frame.
    pub fn set_playback_speed(&mut self, in_playback_speed: f32) {
        self.playback_speed = in_playback_speed;
    }

    /// Spawn one grain from the free pool or append a new grain.
    fn spawn_grain(&mut self) {
        let free_grain_id = if let Some(id) = self.free_grains.pop() {
            id
        } else {
            let id = self.grain_pool.len() as i32;
            self.grain_pool.push(FGrain::new(id, self.sample_rate));
            id
        };
        self.active_grains.push(free_grain_id);
        let grain_data = FGrainData {
            osc_type: self.grain_osc_type,
            buffer_seek_time: self.current_play_head_frame / self.sample_rate as f32,
            duration_seconds: 0.001 * self.duration.get_value().max(5.0),
            frequency: self.frequency.get_value(),
            pitch_scale: self.pitch.get_value(),
            pan: self.pan.get_value(),
            volume: self.volume.get_value(),
        };
        if let Some(grain) = self.grain_pool.get_mut(free_grain_id as usize) {
            grain.play(
                &grain_data,
                self.mode,
                &self.sample_buffer,
                self.sample_rate,
            );
        }
    }

    /// Set the grain spawn rate in grains per second.
    pub fn set_grains_per_second(&mut self, number_of_grains_per_second: f32) {
        self.grains_per_second = number_of_grains_per_second.max(0.0);
        if self.grains_per_second > 0.0 {
            self.next_spawn_frame = (self.sample_rate as f32 / self.grains_per_second) as i32;
        } else {
            self.next_spawn_frame = -1;
        }
    }

    /// Set the probability of spawning on a scheduled attempt.
    pub fn set_grain_probability(&mut self, in_grain_probability: f32) {
        self.grain_probability = in_grain_probability;
    }

    /// Change the grain envelope type and rebuild the shared envelope.
    pub fn set_grain_envelope_type(&mut self, in_grain_envelope_type: EGrainEnvelopeType) {
        if in_grain_envelope_type != self.grain_envelope_type {
            self.grain_envelope_type = in_grain_envelope_type;
            self.grain_envelope
                .generate_envelope(self.grain_envelope_type, 1024);
        }
    }

    /// Change the grain oscillator type for new and active grains.
    pub fn set_grain_osc_type(&mut self, in_grain_osc_type: EOsc) {
        if in_grain_osc_type != self.grain_osc_type {
            self.grain_osc_type = in_grain_osc_type;
            for grain_id in &self.active_grains {
                if let Some(grain) = self.grain_pool.get_mut(*grain_id as usize) {
                    grain.set_osc_type(in_grain_osc_type);
                }
            }
        }
    }

    /// Set the base grain volume and randomization range.
    pub fn set_grain_volume(&mut self, base_volume: f32, volume_range: [f32; 2]) {
        self.volume.base = base_volume;
        self.volume.range = volume_range;
    }

    /// Apply grain volume modulation to all active grains.
    pub fn set_grain_volume_modulation(&mut self, in_volume_modulation: f32) {
        if in_volume_modulation != self.volume.modulation {
            self.volume.modulation = in_volume_modulation;
            for grain_id in &self.active_grains {
                if let Some(grain) = self.grain_pool.get_mut(*grain_id as usize) {
                    grain.set_volume_modulation(in_volume_modulation);
                }
            }
        }
    }

    /// Set the base grain pitch and randomization range.
    pub fn set_grain_pitch(&mut self, base_pitch: f32, pitch_range: [f32; 2]) {
        self.pitch.base = base_pitch;
        self.pitch.range = pitch_range;
    }

    /// Set the base grain frequency and randomization range.
    pub fn set_grain_frequency(&mut self, in_frequency: f32, in_frequency_range: [f32; 2]) {
        self.frequency.base = in_frequency;
        self.frequency.range = in_frequency_range;
    }

    /// Apply grain frequency modulation to all active grains.
    pub fn set_grain_frequency_modulation(&mut self, in_frequency_modulation: f32) {
        if in_frequency_modulation != self.frequency.modulation {
            self.frequency.modulation = in_frequency_modulation;
            for grain_id in &self.active_grains {
                if let Some(grain) = self.grain_pool.get_mut(*grain_id as usize) {
                    grain.set_osc_frequency_moduation(in_frequency_modulation);
                }
            }
        }
    }

    /// Apply grain pitch modulation to all active grains.
    pub fn set_grain_pitch_modulation(&mut self, in_pitch_modulation: f32) {
        if in_pitch_modulation != self.pitch.modulation {
            self.pitch.modulation = in_pitch_modulation;
            for grain_id in &self.active_grains {
                if let Some(grain) = self.grain_pool.get_mut(*grain_id as usize) {
                    grain.set_pitch_modulation(in_pitch_modulation);
                }
            }
        }
    }

    /// Set the base grain pan and randomization range.
    pub fn set_grain_pan(&mut self, base_pan: f32, pan_range: [f32; 2]) {
        self.pan.base = base_pan;
        self.pan.range = pan_range;
    }

    /// Apply grain pan modulation to all active grains.
    pub fn set_grain_pan_modulation(&mut self, in_pan_modulation: f32) {
        if in_pan_modulation != self.pan.modulation {
            self.pan.modulation = in_pan_modulation;
            for grain_id in &self.active_grains {
                if let Some(grain) = self.grain_pool.get_mut(*grain_id as usize) {
                    grain.set_pan_modulation(in_pan_modulation);
                }
            }
        }
    }

    /// Set the base grain duration in milliseconds and randomization range.
    pub fn set_grain_duration(&mut self, base_duration_msec: f32, duration_range: [f32; 2]) {
        self.duration.base = base_duration_msec;
        self.duration.range = duration_range;
    }

    /// Apply grain duration modulation to all active grains.
    pub fn set_grain_duration_scale(&mut self, in_duration_scale: f32) {
        if in_duration_scale != self.duration.modulation {
            self.duration.modulation = in_duration_scale;
            for grain_id in &self.active_grains {
                if let Some(grain) = self.grain_pool.get_mut(*grain_id as usize) {
                    grain.set_duration_scale(in_duration_scale);
                }
            }
        }
    }

    /// Return the number of active grains recorded on the last generate call.
    pub fn get_num_active_grains(&self) -> i32 {
        self.num_active_grains
    }

    /// Return the current granulation playhead in frames.
    pub fn get_current_playhead_time(&self) -> f32 {
        self.current_play_head_frame
    }

    /// Return the loaded sample duration in seconds.
    pub fn get_sample_duration(&self) -> f32 {
        self.sample_buffer.get_sample_duration()
    }

    /// Generate stereo audio frames into the output buffer.
    pub fn generate(&mut self, out_audio_buffer: &mut [f32], num_frames: i32) {
        let num_samples = num_frames.max(0) as usize * 2;
        assert!(
            out_audio_buffer.len() >= num_samples,
            "Granulator output buffer is too short"
        );
        out_audio_buffer[..num_samples].fill(0.0);
        if self.sample_buffer.get_data().is_empty() {
            return;
        }
        if self.gain_env.is_done() {
            return;
        }
        self.num_active_grains = self.active_grains.len() as i32;
        for frame in 0..num_frames.max(0) {
            if self.grains_per_second > 0.0 {
                let current = self.current_spawn_frame_count;
                self.current_spawn_frame_count += 1;
                if current >= self.next_spawn_frame {
                    self.current_spawn_frame_count = 0;
                    if frand() < self.grain_probability {
                        self.spawn_grain();
                    }
                }
            }
            let mut frame_buffer = [
                out_audio_buffer[2 * frame as usize],
                out_audio_buffer[2 * frame as usize + 1],
            ];
            self.dead_grains.clear();
            for index in 0..self.active_grains.len() {
                let grain_id = self.active_grains[index];
                let is_dead = if let Some(grain) = self.grain_pool.get_mut(grain_id as usize) {
                    grain.generate_frame(&mut frame_buffer, self.mode, &self.grain_envelope)
                } else {
                    true
                };
                if is_dead {
                    self.dead_grains.push(grain_id);
                }
            }
            self.amp.update();
            let (left, right) = self
                .amp
                .process_audio_stereo(frame_buffer[0], frame_buffer[1]);
            frame_buffer = [left, right];
            let mut dynamics_out = [0.0, 0.0];
            self.dynamics_processor.process_audio_frame(
                &frame_buffer,
                &mut dynamics_out,
                &frame_buffer,
            );
            let new_envelope_value = self.gain_env.generate(None);
            out_audio_buffer[2 * frame as usize] = dynamics_out[0] * new_envelope_value;
            out_audio_buffer[2 * frame as usize + 1] = dynamics_out[1] * new_envelope_value;
            for dead_grain_id in &self.dead_grains {
                self.active_grains.retain(|id| id != dead_grain_id);
                self.free_grains.push(*dead_grain_id);
            }
            if self.mode == EGranularSynthMode::Granulation {
                if !self.seeking_playhead_time_frame.is_done() {
                    let new_playhead_frame = self.seeking_playhead_time_frame.get_next_value();
                    self.current_play_head_frame =
                        self.get_wrapped_playhead_position(new_playhead_frame);
                } else if !self.b_scrub_mode {
                    self.current_play_head_frame += self.playback_speed;
                    self.current_play_head_frame =
                        self.get_wrapped_playhead_position(self.current_play_head_frame);
                }
            }
            if self.note_duration_frame_end != -1 {
                let current = self.note_duration_frame_count;
                self.note_duration_frame_count += 1;
                if current >= self.note_duration_frame_end {
                    self.gain_env.stop();
                }
            }
        }
    }
}

/// Generate a pseudo-random fraction in the zero-to-one range.
fn frand() -> f32 {
    let state = RANDOM_STATE.load(Ordering::Relaxed);
    let next = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    RANDOM_STATE.store(next, Ordering::Relaxed);
    (next >> 8) as f32 / 16_777_216.0
}

/// Generate a pseudo-random value within a range.
fn frand_range(range: [f32; 2]) -> f32 {
    range[0] + (range[1] - range[0]) * frand()
}
