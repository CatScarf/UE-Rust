use crate::all_pass_filter::FDelayAPF;
use crate::delay::FDelay;
use crate::dsp;
use crate::one_pole::FOnePoleLPF;
use crate::wave_table_osc::{EWaveTable, FWaveTableOsc};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

const PRESET_SAMPLE_RATE: f32 = 29761.0;
static REVERB_SAMPLE_RATE_RATIO: AtomicU32 = AtomicU32::new(0x3F80_0000);
static REVERB_SAMPLE_RATE: AtomicI32 = AtomicI32::new(44100);

/// Initialize the shared reverb sample rate conversion ratio.
fn init_reverb_settings(sample_rate: i32) {
    REVERB_SAMPLE_RATE.store(sample_rate, Ordering::Relaxed);
    let ratio = sample_rate as f32 / PRESET_SAMPLE_RATE;
    REVERB_SAMPLE_RATE_RATIO.store(ratio.to_bits(), Ordering::Relaxed);
}

/// Convert a preset-sample delay length to milliseconds at the current sample rate.
fn get_delay_msec(in_samples: i32) -> f32 {
    let ratio = f32::from_bits(REVERB_SAMPLE_RATE_RATIO.load(Ordering::Relaxed));
    let sample_rate = REVERB_SAMPLE_RATE.load(Ordering::Relaxed) as f32;
    let real_samples = in_samples as f32 * ratio;
    1000.0 * real_samples / sample_rate
}

/// Settings for the early-reflections stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FEarlyReflectionsSettings {
    pub gain: f32,
    pub pre_delay_msec: f32,
    pub bandwidth: f32,
    pub decay: f32,
    pub absorption: f32,
}

impl Default for FEarlyReflectionsSettings {
    /// Create the UE default early-reflections settings.
    fn default() -> Self {
        Self {
            gain: 1.0,
            pre_delay_msec: 0.0,
            bandwidth: 0.8,
            decay: 0.5,
            absorption: 0.7,
        }
    }
}

struct FFDNDelayData {
    pre_delay: FDelay,
    input_lpf: FOnePoleLPF,
    apf: [FDelayAPF; 4],
    lpf: [FOnePoleLPF; 4],
    delay_line_inputs: [f32; 4],
    delay_line_outputs: [f32; 4],
}

impl Default for FFDNDelayData {
    /// Create uninitialized feedback delay network channel state.
    fn default() -> Self {
        Self {
            pre_delay: FDelay::new(),
            input_lpf: FOnePoleLPF::new(),
            apf: std::array::from_fn(|_| FDelayAPF::new()),
            lpf: std::array::from_fn(|_| FOnePoleLPF::new()),
            delay_line_inputs: [0.0; 4],
            delay_line_outputs: [0.0; 4],
        }
    }
}

/// A four-by-four feedback delay network for early reflections.
pub struct FEarlyReflections {
    settings: FEarlyReflectionsSettings,
    matrix_scale_factor: f32,
    data: [FFDNDelayData; 2],
}

impl Default for FEarlyReflections {
    /// Create uninitialized early reflections.
    fn default() -> Self {
        Self {
            settings: FEarlyReflectionsSettings::default(),
            matrix_scale_factor: 0.0,
            data: std::array::from_fn(|_| FFDNDelayData::default()),
        }
    }
}

impl FEarlyReflections {
    /// Create uninitialized early reflections.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the early-reflections delay lines and filters.
    pub fn init(&mut self, sample_rate: i32) {
        init_reverb_settings(sample_rate);
        let rate = sample_rate as f32;
        let default_delay_length = (0.2 * rate) as i32;
        let _ = default_delay_length;
        for channel in 0..2 {
            self.data[channel].pre_delay.init(rate, 1.0);
            for index in 0..4 {
                self.data[channel].apf[index].init(rate, 0.2);
            }
            self.data[channel].delay_line_inputs = [0.0; 4];
            self.data[channel].delay_line_outputs = [0.0; 4];
        }
        let left_delays = [5 * 142, 5 * 107, 5 * 379, 5 * 277];
        let right_delays = [5 * 279, 5 * 137, 5 * 213, 5 * 327];
        for (index, samples) in left_delays.iter().enumerate() {
            self.data[0].apf[index].set_delay_msec(get_delay_msec(*samples));
        }
        for (index, samples) in right_delays.iter().enumerate() {
            self.data[1].apf[index].set_delay_msec(get_delay_msec(*samples));
        }
        self.apply_settings();
    }

    /// Clamp and apply new early-reflections settings.
    pub fn set_settings(&mut self, settings: &FEarlyReflectionsSettings) {
        self.settings.gain = dsp::clamp(settings.gain, 0.0, 0.9999);
        self.settings.pre_delay_msec = dsp::clamp(settings.pre_delay_msec, 0.0, 1000.0);
        self.settings.bandwidth = dsp::clamp(settings.bandwidth, 0.0, 0.99999);
        self.settings.decay = dsp::clamp(settings.decay, 0.0001, 1.0);
        self.settings.absorption = dsp::clamp(settings.absorption, 0.0, 0.99999);
        self.apply_settings();
    }

    /// Apply predelay, filter and matrix feedback settings.
    fn apply_settings(&mut self) {
        for channel in 0..2 {
            self.data[channel]
                .pre_delay
                .set_delay_msec(self.settings.pre_delay_msec);
            self.data[channel].input_lpf.set_g(self.settings.bandwidth);
        }
        let absorption = self.settings.absorption;
        self.data[0].lpf[0].set_g((absorption + 0.1).min(0.9999));
        self.data[0].lpf[1].set_g((absorption - 0.12).min(0.9999));
        self.data[0].lpf[2].set_g((absorption + 0.08).min(0.9999));
        self.data[0].lpf[3].set_g((absorption - 0.07).min(0.9999));
        self.data[1].lpf[0].set_g((absorption + 0.17).min(0.999));
        self.data[1].lpf[1].set_g((absorption - 0.07).min(0.999));
        self.data[1].lpf[2].set_g((absorption + 0.05).min(0.999));
        self.data[1].lpf[3].set_g((absorption - 0.11).min(0.999));
        self.matrix_scale_factor = (1.0 - self.settings.decay) * 0.707;
    }

    /// Process one stereo frame through the early-reflections network.
    pub fn process_audio_frame(
        &mut self,
        in_buffer: &[f32],
        in_channels: i32,
        out_buffer: &mut [f32],
        out_channels: i32,
    ) {
        if in_channels != 2 && out_channels != 2 {
            return;
        }
        let bandwidth = self.settings.bandwidth;
        let gain = self.settings.gain;
        let scale = self.matrix_scale_factor;
        for channel in 0..2 {
            let input_sample = in_buffer[channel];
            let mut pre_delay_out = self.data[channel]
                .pre_delay
                .process_audio_sample(input_sample);
            pre_delay_out *= bandwidth;
            let input_lpf_out = self.data[channel]
                .input_lpf
                .process_audio_sample(pre_delay_out);
            let outputs = self.data[channel].delay_line_outputs;
            self.data[channel].delay_line_inputs[0] =
                0.25 * input_lpf_out + scale * (-outputs[1] + outputs[2]);
            self.data[channel].delay_line_inputs[1] =
                0.25 * input_lpf_out + scale * (outputs[0] + outputs[3]);
            self.data[channel].delay_line_inputs[2] =
                0.25 * input_lpf_out + scale * (outputs[0] - outputs[3]);
            self.data[channel].delay_line_inputs[3] =
                0.25 * input_lpf_out + scale * (-outputs[1] - outputs[2]);
            let mut output_sample = 0.0f32;
            for index in 0..4 {
                let input = self.data[channel].delay_line_inputs[index];
                let apf_out = self.data[channel].apf[index].process_audio_sample(input);
                let lpf_out = self.data[channel].lpf[index].process_audio_sample(apf_out);
                self.data[channel].delay_line_outputs[index] = lpf_out;
                output_sample += lpf_out;
            }
            out_buffer[channel] = (1.0 - gain) * input_sample + output_sample * gain;
        }
    }
}

/// Settings for the plate reverb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FPlateReverbSettings {
    pub early_reflections: FEarlyReflectionsSettings,
    pub late_delay_msec: f32,
    pub late_gain: f32,
    pub bandwidth: f32,
    pub diffusion: f32,
    pub dampening: f32,
    pub decay: f32,
    pub density: f32,
    pub wetness: f32,
}

impl Default for FPlateReverbSettings {
    /// Create the UE default plate reverb settings.
    fn default() -> Self {
        Self {
            early_reflections: FEarlyReflectionsSettings::default(),
            late_delay_msec: 0.0,
            late_gain: 0.0,
            bandwidth: 0.5,
            diffusion: 0.5,
            dampening: 0.5,
            decay: 0.5,
            density: 0.5,
            wetness: 0.5,
        }
    }
}

struct FPlate {
    modulated_apf: FDelayAPF,
    delay1: FDelay,
    lpf: FOnePoleLPF,
    apf: FDelayAPF,
    delay2: FDelay,
    previous_sample: f32,
    modulated_base_delay_msec: f32,
    modulated_delta_delay_msec: f32,
}

impl Default for FPlate {
    /// Create an uninitialized plate channel.
    fn default() -> Self {
        Self {
            modulated_apf: FDelayAPF::new(),
            delay1: FDelay::new(),
            lpf: FOnePoleLPF::new(),
            apf: FDelayAPF::new(),
            delay2: FDelay::new(),
            previous_sample: 0.0,
            modulated_base_delay_msec: 0.0,
            modulated_delta_delay_msec: 0.0,
        }
    }
}

/// A plate reverb with early reflections and feedback plate diffusion.
pub struct FPlateReverb {
    settings: FPlateReverbSettings,
    early_reflections: FEarlyReflections,
    pre_delay: FDelay,
    input_lpf: FOnePoleLPF,
    apf1: FDelayAPF,
    apf2: FDelayAPF,
    apf3: FDelayAPF,
    apf4: FDelayAPF,
    lfo: FWaveTableOsc,
    left_plate: FPlate,
    right_plate: FPlate,
    left_taps: [f32; 7],
    right_taps: [f32; 7],
    enable_late_reflections: bool,
    enable_early_reflections: bool,
}

impl Default for FPlateReverb {
    /// Create an uninitialized plate reverb with both stages enabled.
    fn default() -> Self {
        let lfo =
            FWaveTableOsc::create_wave_table(EWaveTable::SineWaveTable, 1024).unwrap_or_default();
        Self {
            settings: FPlateReverbSettings::default(),
            early_reflections: FEarlyReflections::new(),
            pre_delay: FDelay::new(),
            input_lpf: FOnePoleLPF::new(),
            apf1: FDelayAPF::new(),
            apf2: FDelayAPF::new(),
            apf3: FDelayAPF::new(),
            apf4: FDelayAPF::new(),
            lfo,
            left_plate: FPlate::default(),
            right_plate: FPlate::default(),
            left_taps: [0.0; 7],
            right_taps: [0.0; 7],
            enable_late_reflections: true,
            enable_early_reflections: true,
        }
    }
}

impl FPlateReverb {
    /// Create an uninitialized plate reverb with both stages enabled.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize all reverb delay lines, filters and tap positions.
    pub fn init(&mut self, sample_rate: i32) {
        init_reverb_settings(sample_rate);
        self.early_reflections.init(sample_rate);
        let rate = sample_rate as f32;
        self.pre_delay.init(rate, 2.0);
        let default_delay_length = 0.2;
        self.apf1.init(rate, default_delay_length);
        self.apf1.set_delay_msec(get_delay_msec(142));
        self.apf2.init(rate, default_delay_length);
        self.apf2.set_delay_msec(get_delay_msec(107));
        self.apf3.init(rate, default_delay_length);
        self.apf3.set_delay_msec(get_delay_msec(379));
        self.apf4.init(rate, default_delay_length);
        self.apf4.set_delay_msec(get_delay_msec(277));
        self.lfo.init(rate, 1.0);
        self.lfo.set_scale_add(0.5, 0.5);
        self.left_plate
            .modulated_apf
            .init(rate, default_delay_length);
        self.left_plate.modulated_base_delay_msec = get_delay_msec(908);
        self.left_plate.modulated_delta_delay_msec = get_delay_msec(16);
        self.left_plate.delay1.init(rate, default_delay_length);
        self.left_plate.delay1.set_delay_msec(get_delay_msec(4217));
        self.left_plate.apf.init(rate, default_delay_length);
        self.left_plate.apf.set_delay_msec(get_delay_msec(2656));
        self.left_plate.delay2.init(rate, default_delay_length);
        self.left_plate.delay2.set_delay_msec(get_delay_msec(3136));
        self.right_plate
            .modulated_apf
            .init(rate, default_delay_length);
        self.right_plate.modulated_base_delay_msec = get_delay_msec(672);
        self.right_plate.modulated_delta_delay_msec = get_delay_msec(16);
        self.right_plate.delay1.init(rate, default_delay_length);
        self.right_plate.delay1.set_delay_msec(get_delay_msec(4453));
        self.right_plate.apf.init(rate, default_delay_length);
        self.right_plate.apf.set_delay_msec(get_delay_msec(1800));
        self.right_plate.delay2.init(rate, default_delay_length);
        self.right_plate.delay2.set_delay_msec(get_delay_msec(3720));
        self.left_taps = [
            get_delay_msec(266),
            get_delay_msec(2974),
            get_delay_msec(1913),
            get_delay_msec(1996),
            get_delay_msec(1990),
            get_delay_msec(187),
            get_delay_msec(1066),
        ];
        self.right_taps = [
            get_delay_msec(353),
            get_delay_msec(3627),
            get_delay_msec(1228),
            get_delay_msec(2673),
            get_delay_msec(2111),
            get_delay_msec(335),
            get_delay_msec(121),
        ];
        self.apply_settings();
    }

    /// Enable or disable late reflections.
    pub fn enable_late_reflections(&mut self, enable: bool) {
        self.enable_late_reflections = enable;
    }

    /// Enable or disable early reflections.
    pub fn enable_early_reflections(&mut self, enable: bool) {
        self.enable_early_reflections = enable;
    }

    /// Clamp and apply plate reverb settings.
    pub fn set_settings(&mut self, settings: &FPlateReverbSettings) {
        self.early_reflections
            .set_settings(&settings.early_reflections);
        self.settings.late_delay_msec = dsp::clamp(settings.late_delay_msec, 0.0, 2000.0);
        self.settings.late_gain = settings.late_gain.min(0.0);
        self.settings.bandwidth = dsp::clamp(settings.bandwidth, 0.0, 0.99999);
        self.settings.dampening = dsp::clamp(settings.dampening, 0.0, 0.999999);
        self.settings.diffusion = dsp::clamp(settings.diffusion, 0.0, 1.0);
        self.settings.decay = dsp::clamp(settings.decay, 0.0001, 1.0);
        self.settings.density = dsp::clamp(settings.density, 0.0, 1.0);
        self.settings.wetness = dsp::clamp(settings.wetness, 0.0, 10.0);
        self.apply_settings();
    }

    /// Apply settings to the predelay, diffusion filters and plates.
    fn apply_settings(&mut self) {
        self.pre_delay.set_delay_msec(self.settings.late_delay_msec);
        self.pre_delay
            .set_output_attenuation_db(self.settings.late_gain);
        self.input_lpf.set_g(1.0 - self.settings.bandwidth);
        self.apf1.set_g(self.settings.diffusion);
        self.apf2.set_g(self.settings.diffusion);
        self.apf3.set_g(self.settings.diffusion - 0.125);
        self.apf4.set_g(self.settings.diffusion - 0.125);
        self.left_plate.modulated_apf.set_g(-self.settings.density);
        self.left_plate.lpf.set_g(self.settings.dampening);
        self.left_plate.apf.set_g(self.settings.density - 0.15);
        self.right_plate.modulated_apf.set_g(-self.settings.density);
        self.right_plate.lpf.set_g(self.settings.dampening);
        self.right_plate.apf.set_g(self.settings.density - 0.15);
    }

    /// Process one stereo frame through the plate reverb.
    pub fn process_audio_frame(
        &mut self,
        in_buffer: &[f32],
        in_channels: i32,
        out_buffer: &mut [f32],
        out_channels: i32,
    ) {
        if in_channels == 1 && out_channels == 1 {
            return;
        }
        if !self.enable_late_reflections && !self.enable_early_reflections {
            out_buffer[0] = in_buffer[0];
            out_buffer[1] = in_buffer[1];
            return;
        }
        let mut early_reflections_output = [0.0f32; 2];
        if self.enable_early_reflections {
            self.early_reflections.process_audio_frame(
                in_buffer,
                in_channels,
                &mut early_reflections_output,
                out_channels,
            );
        } else {
            early_reflections_output[0] = in_buffer[0];
            early_reflections_output[1] = in_buffer[1];
        }
        let input_sample = 0.5 * (early_reflections_output[0] + early_reflections_output[1]);
        if self.enable_late_reflections {
            let mut pre_delay_out = self.pre_delay.process_audio_sample(input_sample);
            pre_delay_out *= self.settings.bandwidth;
            let input_lpf_out = self.input_lpf.process_audio_sample(pre_delay_out);
            let apf1_out = self.apf1.process_audio_sample(input_lpf_out);
            let apf2_out = self.apf2.process_audio_sample(apf1_out);
            let apf3_out = self.apf3.process_audio_sample(apf2_out);
            let apf4_out = self.apf4.process_audio_sample(apf3_out);
            let mut normal_phase_out = 0.0f32;
            let mut quad_phase_out = 0.0f32;
            self.lfo
                .generate(Some(&mut normal_phase_out), Some(&mut quad_phase_out));
            let left_plate_delay_msec = self.left_plate.modulated_base_delay_msec
                + normal_phase_out * self.left_plate.modulated_delta_delay_msec;
            let right_plate_delay_msec = self.right_plate.modulated_base_delay_msec
                + quad_phase_out * self.right_plate.modulated_delta_delay_msec;
            self.left_plate
                .modulated_apf
                .set_delay_msec(left_plate_delay_msec);
            self.right_plate
                .modulated_apf
                .set_delay_msec(right_plate_delay_msec);
            let right_plate_input = apf4_out + self.left_plate.previous_sample;
            let right_modulated_apf_out = self
                .right_plate
                .modulated_apf
                .process_audio_sample(right_plate_input);
            let mut right_delay1_out = self
                .right_plate
                .delay1
                .process_audio_sample(right_modulated_apf_out);
            right_delay1_out *= 1.0 - self.settings.dampening;
            let mut right_lpf_out = self.right_plate.lpf.process_audio_sample(right_delay1_out);
            right_lpf_out *= 1.0 - self.settings.decay;
            let right_apf_out = self.right_plate.apf.process_audio_sample(right_lpf_out);
            let right_delay2_out = self.right_plate.delay2.process_audio_sample(right_apf_out);
            self.right_plate.previous_sample = (1.0 - self.settings.decay) * right_delay2_out;
            let left_plate_input = apf4_out + self.right_plate.previous_sample;
            let left_modulated_apf_out = self
                .left_plate
                .modulated_apf
                .process_audio_sample(left_plate_input);
            let mut left_delay1_out = self
                .left_plate
                .delay1
                .process_audio_sample(left_modulated_apf_out);
            left_delay1_out *= 1.0 - self.settings.dampening;
            let mut left_lpf_out = self.left_plate.lpf.process_audio_sample(left_delay1_out);
            left_lpf_out *= 1.0 - self.settings.decay;
            let left_apf_out = self.left_plate.apf.process_audio_sample(left_lpf_out);
            let left_delay2_out = self.left_plate.delay2.process_audio_sample(left_apf_out);
            self.left_plate.previous_sample = (1.0 - self.settings.decay) * left_delay2_out;
            let left_out = self.right_plate.delay1.read_delay_at(self.left_taps[0])
                + self.right_plate.delay1.read_delay_at(self.left_taps[1])
                - self.right_plate.apf.read_delay_at(self.left_taps[2])
                + self.right_plate.delay2.read_delay_at(self.left_taps[3])
                - self.left_plate.delay1.read_delay_at(self.left_taps[4])
                - self.left_plate.apf.read_delay_at(self.left_taps[5])
                - self.left_plate.delay2.read_delay_at(self.left_taps[6]);
            let right_out = self.left_plate.delay1.read_delay_at(self.right_taps[0])
                + self.left_plate.delay1.read_delay_at(self.right_taps[1])
                - self.left_plate.apf.read_delay_at(self.right_taps[2])
                + self.left_plate.delay2.read_delay_at(self.right_taps[3])
                - self.right_plate.delay1.read_delay_at(self.right_taps[4])
                - self.right_plate.apf.read_delay_at(self.right_taps[5])
                - self.right_plate.delay2.read_delay_at(self.right_taps[6]);
            out_buffer[0] = self.settings.wetness * left_out;
            out_buffer[1] = self.settings.wetness * right_out;
        } else {
            out_buffer[0] = self.settings.wetness * early_reflections_output[0];
            out_buffer[1] = self.settings.wetness * early_reflections_output[1];
        }
    }
}
