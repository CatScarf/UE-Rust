use crate::buffer_one_pole_lpf::FBufferOnePoleLPF;
use crate::dsp;
use crate::dynamic_delay_apf::FDynamicDelayAPF;
use crate::float_array_math;
use crate::integer_delay::FIntegerDelay;
use crate::long_delay_apf::FLongDelayAPF;

const NUM_TAPS: usize = 7;

/// The tap and output buffers produced by one late-reflections plate.
pub struct FLateReflectionsPlateOutputs {
    pub taps: [Vec<f32>; NUM_TAPS],
    pub output: Vec<f32>,
}

impl Default for FLateReflectionsPlateOutputs {
    /// Create empty plate output buffers.
    fn default() -> Self {
        Self {
            taps: std::array::from_fn(|_| Vec::new()),
            output: Vec::new(),
        }
    }
}

impl FLateReflectionsPlateOutputs {
    /// Resize all output buffers to a sample count and zero them.
    pub fn resize_and_zero(&mut self, num_samples: usize) {
        for tap in &mut self.taps {
            tap.clear();
            tap.resize(num_samples, 0.0);
        }
        self.output.clear();
        self.output.resize(num_samples, 0.0);
    }
}

/// Delay line lengths for one late-reflections plate.
#[derive(Clone, Copy, Default)]
pub struct FLateReflectionsPlateDelays {
    pub num_samples_modulated_base: i32,
    pub num_samples_modulated_delta: i32,
    pub num_samples_delay_a: i32,
    pub num_samples_delay_b: i32,
    pub num_samples_delay_c: i32,
    pub num_samples_delay_d: i32,
    pub num_samples_apf: i32,
    pub num_samples_delay_e: i32,
    pub num_samples_delay_f: i32,
    pub num_samples_delay_g: i32,
    pub num_samples_delay_h: i32,
    pub num_samples_delay_i: i32,
}

/// Convert a Dattorro preset delay value into samples.
fn late_reflections_get_delay_samples(sample_rate: f32, preset_value: f32) -> i32 {
    (sample_rate / 29761.0 * preset_value) as i32
}

impl FLateReflectionsPlateDelays {
    /// Return the default delay lengths for the left plate.
    pub fn default_left_delays(sample_rate: f32) -> Self {
        Self {
            num_samples_modulated_base: late_reflections_get_delay_samples(sample_rate, 908.0),
            num_samples_modulated_delta: late_reflections_get_delay_samples(sample_rate, 16.0),
            num_samples_delay_a: late_reflections_get_delay_samples(sample_rate, 353.0),
            num_samples_delay_b: late_reflections_get_delay_samples(sample_rate, 837.0),
            num_samples_delay_c: late_reflections_get_delay_samples(sample_rate, 2437.0),
            num_samples_delay_d: late_reflections_get_delay_samples(sample_rate, 590.0),
            num_samples_apf: late_reflections_get_delay_samples(sample_rate, 2656.0),
            num_samples_delay_e: late_reflections_get_delay_samples(sample_rate, 187.0),
            num_samples_delay_f: late_reflections_get_delay_samples(sample_rate, 1041.0),
            num_samples_delay_g: late_reflections_get_delay_samples(sample_rate, 1066.0),
            num_samples_delay_h: late_reflections_get_delay_samples(sample_rate, 1607.0),
            num_samples_delay_i: late_reflections_get_delay_samples(sample_rate, 463.0),
        }
    }

    /// Return the default delay lengths for the right plate.
    pub fn default_right_delays(sample_rate: f32) -> Self {
        Self {
            num_samples_modulated_base: late_reflections_get_delay_samples(sample_rate, 672.0),
            num_samples_modulated_delta: late_reflections_get_delay_samples(sample_rate, 16.0),
            num_samples_delay_a: late_reflections_get_delay_samples(sample_rate, 266.0),
            num_samples_delay_b: late_reflections_get_delay_samples(sample_rate, 1845.0),
            num_samples_delay_c: late_reflections_get_delay_samples(sample_rate, 863.0),
            num_samples_delay_d: late_reflections_get_delay_samples(sample_rate, 1479.0),
            num_samples_apf: late_reflections_get_delay_samples(sample_rate, 1800.0),
            num_samples_delay_e: late_reflections_get_delay_samples(sample_rate, 335.0),
            num_samples_delay_f: late_reflections_get_delay_samples(sample_rate, 1578.0),
            num_samples_delay_g: late_reflections_get_delay_samples(sample_rate, 121.0),
            num_samples_delay_h: late_reflections_get_delay_samples(sample_rate, 1875.0),
            num_samples_delay_i: late_reflections_get_delay_samples(sample_rate, 1724.0),
        }
    }
}

/// One plate channel of the late-reflections reverb.
pub struct FLateReflectionsPlate {
    num_internal_buffer_samples: i32,
    dampening: f32,
    decay: f32,
    density: f32,
    modulated_apf: FDynamicDelayAPF,
    delay_a: FIntegerDelay,
    delay_b: FIntegerDelay,
    delay_c: FIntegerDelay,
    delay_d: FIntegerDelay,
    lpf: FBufferOnePoleLPF,
    apf: FLongDelayAPF,
    delay_e: FIntegerDelay,
    delay_f: FIntegerDelay,
    delay_g: FIntegerDelay,
    delay_h: FIntegerDelay,
    delay_i: FIntegerDelay,
}

impl FLateReflectionsPlate {
    /// Create one plate channel with the supplied delay lengths.
    pub fn new(
        sample_rate: f32,
        max_num_internal_buffer_samples: i32,
        plate_delays: FLateReflectionsPlateDelays,
    ) -> Self {
        let mut internal = max_num_internal_buffer_samples;
        if internal > plate_delays.num_samples_delay_i {
            internal = plate_delays.num_samples_delay_i;
        }
        internal -= internal % 4;
        assert!(internal > 0, "Plate delay lines are too small");
        let dampening = 0.0005;
        let decay = 0.5;
        let density = 0.0;
        let integer_delay = |samples: i32| -> FIntegerDelay {
            let samples = samples.max(0) as usize;
            FIntegerDelay::new(samples, samples, 256)
        };
        Self {
            num_internal_buffer_samples: internal,
            dampening,
            decay,
            density,
            modulated_apf: FDynamicDelayAPF::new(
                -density,
                plate_delays.num_samples_modulated_base - plate_delays.num_samples_modulated_delta,
                plate_delays.num_samples_modulated_base + plate_delays.num_samples_modulated_delta,
                internal,
                sample_rate,
            ),
            delay_a: integer_delay(plate_delays.num_samples_delay_a),
            delay_b: integer_delay(plate_delays.num_samples_delay_b),
            delay_c: integer_delay(plate_delays.num_samples_delay_c),
            delay_d: integer_delay(plate_delays.num_samples_delay_d),
            lpf: FBufferOnePoleLPF::new(dampening),
            apf: FLongDelayAPF::new(density - 0.15, plate_delays.num_samples_apf, internal),
            delay_e: integer_delay(plate_delays.num_samples_delay_e),
            delay_f: integer_delay(plate_delays.num_samples_delay_f),
            delay_g: integer_delay(plate_delays.num_samples_delay_g),
            delay_h: integer_delay(plate_delays.num_samples_delay_h),
            delay_i: integer_delay(plate_delays.num_samples_delay_i),
        }
    }

    /// Process one block of plate input and produce all tap buffers.
    pub fn process_audio_frames(
        &mut self,
        in_samples: &[f32],
        in_feedback_samples: &[f32],
        in_delay_modulations: &[f32],
        out_plate_samples: &mut FLateReflectionsPlateOutputs,
    ) {
        let in_num = in_samples.len();
        out_plate_samples.resize_and_zero(in_num);
        if in_num != in_feedback_samples.len() || in_num != in_delay_modulations.len() {
            return;
        }
        let mut work_a = vec![0.0f32; in_num];
        let mut work_b = vec![0.0f32; in_num];
        let mut work_c = vec![0.0f32; in_num];
        float_array_math::array_weighted_sum(
            in_feedback_samples,
            1.0 - self.decay,
            in_samples,
            1.0,
            &mut work_a,
        );
        self.modulated_apf
            .process_audio(&work_a, in_delay_modulations, &mut work_b);
        let mut tap0 = vec![0.0f32; in_num];
        let mut tap1 = vec![0.0f32; in_num];
        let mut tap2 = vec![0.0f32; in_num];
        self.delay_a.process_audio(&work_b, &mut tap0);
        self.delay_b.process_audio(&tap0, &mut tap1);
        self.delay_c.process_audio(&tap1, &mut tap2);
        self.delay_d.process_audio(&tap2, &mut work_a);
        float_array_math::array_multiply_by_constant_in_place(&mut work_a, 1.0 - self.dampening);
        self.lpf.process_audio(&work_a, &mut work_b);
        float_array_math::array_multiply_by_constant_in_place(&mut work_b, 1.0 - self.decay);
        self.apf
            .process_audio_with_delay(&work_b, &mut work_a, &mut work_c);
        let mut tap3 = vec![0.0f32; in_num];
        let mut tap4 = vec![0.0f32; in_num];
        let mut tap5 = vec![0.0f32; in_num];
        let mut tap6 = vec![0.0f32; in_num];
        let mut output = vec![0.0f32; in_num];
        self.delay_e.process_audio(&work_c, &mut tap3);
        self.delay_f.process_audio(&tap3, &mut tap4);
        self.delay_g.process_audio(&work_a, &mut tap5);
        self.delay_h.process_audio(&tap5, &mut tap6);
        self.delay_i.process_audio(&tap6, &mut output);
        out_plate_samples.taps[0] = tap0;
        out_plate_samples.taps[1] = tap1;
        out_plate_samples.taps[2] = tap2;
        out_plate_samples.taps[3] = tap3;
        out_plate_samples.taps[4] = tap4;
        out_plate_samples.taps[5] = tap5;
        out_plate_samples.taps[6] = tap6;
        out_plate_samples.output = output;
    }

    /// Clear all delay lines and filter state.
    pub fn flush_audio(&mut self) {
        self.delay_a.reset();
        self.delay_b.reset();
        self.delay_c.reset();
        self.delay_d.reset();
        self.delay_e.reset();
        self.delay_f.reset();
        self.delay_g.reset();
        self.delay_h.reset();
        self.delay_i.reset();
        self.lpf.flush_audio();
        self.modulated_apf.reset();
        self.apf.reset();
    }

    /// Set the plate high-frequency dampening.
    pub fn set_dampening(&mut self, dampening: f32) {
        self.dampening = dampening;
        self.lpf.set_g(dampening);
    }

    /// Set the plate decay factor.
    pub fn set_decay(&mut self, decay: f32) {
        self.decay = decay;
    }

    /// Set the plate density and update all-pass gains.
    pub fn set_density(&mut self, density: f32) {
        self.density = density;
        self.modulated_apf.set_g(dsp::clamp(-density, -0.9, 0.9));
        self.apf.set_g(density - 0.15);
    }

    /// Return the internal block size in samples.
    pub fn get_num_internal_buffer_samples(&self) -> i32 {
        self.num_internal_buffer_samples
    }

    /// Copy the tail of the final delay line into an output vector.
    pub fn peek_delay_line(&mut self, in_num: i32, out_samples: &mut Vec<f32>) {
        let count = in_num.max(0) as usize;
        out_samples.clear();
        out_samples.resize(count, 0.0);
        let _ = self.delay_i.peek_delay_line(out_samples);
    }
}

/// Settings for the fast late-reflections reverb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FLateReflectionsFastSettings {
    pub late_delay_msec: f32,
    pub late_gain_db: f32,
    pub bandwidth: f32,
    pub diffusion: f32,
    pub dampening: f32,
    pub decay: f32,
    pub density: f32,
}

impl Default for FLateReflectionsFastSettings {
    /// Create the UE default late-reflections settings.
    fn default() -> Self {
        Self {
            late_delay_msec: 0.0,
            late_gain_db: 0.0,
            bandwidth: 0.5,
            diffusion: 0.5,
            dampening: 0.5,
            decay: 0.5,
            density: 0.5,
        }
    }
}

/// The long-tail plate reverb for late reflections.
pub struct FLateReflectionsFast {
    sample_rate: f32,
    gain: f32,
    modulation_phase: f32,
    modulation_quad_phase: f32,
    modulation_phase_increment: f32,
    num_internal_buffer_samples: i32,
    settings: FLateReflectionsFastSettings,
    pre_delay: FIntegerDelay,
    input_lpf: FBufferOnePoleLPF,
    apf1: FLongDelayAPF,
    apf2: FLongDelayAPF,
    apf3: FLongDelayAPF,
    apf4: FLongDelayAPF,
    left_plate_delays: FLateReflectionsPlateDelays,
    right_plate_delays: FLateReflectionsPlateDelays,
    left_plate: FLateReflectionsPlate,
    right_plate: FLateReflectionsPlate,
    left_plate_outputs: FLateReflectionsPlateOutputs,
    right_plate_outputs: FLateReflectionsPlateOutputs,
    left_delay_mod_samples: Vec<f32>,
    right_delay_mod_samples: Vec<f32>,
    work_buffer_a: Vec<f32>,
    work_buffer_b: Vec<f32>,
    work_buffer_c: Vec<f32>,
}

impl FLateReflectionsFast {
    /// Maximum predelay in milliseconds.
    pub const MAX_LATE_DELAY_MSEC: f32 = 2000.0;
    /// Minimum predelay in milliseconds.
    pub const MIN_LATE_DELAY_MSEC: f32 = 0.0;
    /// Maximum late-reflections gain in decibels.
    pub const MAX_LATE_GAIN_DB: f32 = 0.0;
    /// Maximum bandwidth value.
    pub const MAX_BANDWIDTH: f32 = 0.99999;
    /// Minimum bandwidth value.
    pub const MIN_BANDWIDTH: f32 = 0.0;
    /// Maximum dampening value.
    pub const MAX_DAMPENING: f32 = 0.99999;
    /// Minimum dampening value.
    pub const MIN_DAMPENING: f32 = 0.0;
    /// Maximum diffusion value.
    pub const MAX_DIFFUSION: f32 = 0.99999;
    /// Minimum diffusion value.
    pub const MIN_DIFFUSION: f32 = 0.0;
    /// Maximum decay value.
    pub const MAX_DECAY: f32 = 1.0;
    /// Minimum decay value.
    pub const MIN_DECAY: f32 = 0.0001;
    /// Maximum density value.
    pub const MAX_DENSITY: f32 = 1.0;
    /// Minimum density value.
    pub const MIN_DENSITY: f32 = 0.0;

    /// Create the late-reflections processor for a sample rate.
    pub fn new(
        sample_rate: f32,
        max_num_internal_buffer_samples: i32,
        settings: &FLateReflectionsFastSettings,
    ) -> Self {
        let mut clamped_settings = *settings;
        Self::clamp_settings(&mut clamped_settings);
        let left_plate_delays = FLateReflectionsPlateDelays::default_left_delays(sample_rate);
        let right_plate_delays = FLateReflectionsPlateDelays::default_right_delays(sample_rate);
        let left_plate = FLateReflectionsPlate::new(
            sample_rate,
            max_num_internal_buffer_samples,
            left_plate_delays,
        );
        let right_plate = FLateReflectionsPlate::new(
            sample_rate,
            max_num_internal_buffer_samples,
            right_plate_delays,
        );
        let num_internal_buffer_samples = left_plate
            .get_num_internal_buffer_samples()
            .min(right_plate.get_num_internal_buffer_samples());
        let max_delay = (sample_rate * Self::MAX_LATE_DELAY_MSEC / 1000.0) as i32 + 8;
        let pre_delay = FIntegerDelay::new(
            max_delay.max(0) as usize,
            0,
            num_internal_buffer_samples.max(0) as usize,
        );
        let input_lpf = FBufferOnePoleLPF::new(1.0 - clamped_settings.bandwidth);
        let apf1 = FLongDelayAPF::new(
            clamped_settings.diffusion,
            late_reflections_get_delay_samples(sample_rate, 142.0),
            num_internal_buffer_samples,
        );
        let apf2 = FLongDelayAPF::new(
            clamped_settings.diffusion,
            late_reflections_get_delay_samples(sample_rate, 107.0),
            num_internal_buffer_samples,
        );
        let apf3 = FLongDelayAPF::new(
            clamped_settings.diffusion - 0.125,
            late_reflections_get_delay_samples(sample_rate, 379.0),
            num_internal_buffer_samples,
        );
        let apf4 = FLongDelayAPF::new(
            clamped_settings.diffusion - 0.125,
            late_reflections_get_delay_samples(sample_rate, 277.0),
            num_internal_buffer_samples,
        );
        let modulation_phase_increment = 2.0 * dsp::PI / sample_rate;
        let mut left_plate_outputs = FLateReflectionsPlateOutputs::default();
        left_plate_outputs.resize_and_zero(num_internal_buffer_samples as usize);
        let mut right_plate_outputs = FLateReflectionsPlateOutputs::default();
        right_plate_outputs.resize_and_zero(num_internal_buffer_samples as usize);
        let mut processor = Self {
            sample_rate,
            gain: 1.0,
            modulation_phase: 0.0,
            modulation_quad_phase: dsp::PI / 2.0,
            modulation_phase_increment,
            num_internal_buffer_samples,
            settings: clamped_settings,
            pre_delay,
            input_lpf,
            apf1,
            apf2,
            apf3,
            apf4,
            left_plate_delays,
            right_plate_delays,
            left_plate,
            right_plate,
            left_plate_outputs,
            right_plate_outputs,
            left_delay_mod_samples: vec![0.0; num_internal_buffer_samples as usize],
            right_delay_mod_samples: vec![0.0; num_internal_buffer_samples as usize],
            work_buffer_a: vec![0.0; num_internal_buffer_samples as usize],
            work_buffer_b: vec![0.0; num_internal_buffer_samples as usize],
            work_buffer_c: vec![0.0; num_internal_buffer_samples as usize],
        };
        processor.apply_settings();
        processor
    }

    /// Clamp late-reflections settings into supported ranges.
    pub fn clamp_settings(settings: &mut FLateReflectionsFastSettings) {
        settings.late_delay_msec = dsp::clamp(
            settings.late_delay_msec,
            Self::MIN_LATE_DELAY_MSEC,
            Self::MAX_LATE_DELAY_MSEC,
        );
        settings.late_gain_db = settings.late_gain_db.min(Self::MAX_LATE_GAIN_DB);
        settings.bandwidth =
            dsp::clamp(settings.bandwidth, Self::MIN_BANDWIDTH, Self::MAX_BANDWIDTH);
        settings.dampening =
            dsp::clamp(settings.dampening, Self::MIN_DAMPENING, Self::MAX_DAMPENING);
        settings.diffusion =
            dsp::clamp(settings.diffusion, Self::MIN_DIFFUSION, Self::MAX_DIFFUSION);
        settings.decay = dsp::clamp(settings.decay, Self::MIN_DECAY, Self::MAX_DECAY);
        settings.density = dsp::clamp(settings.density, Self::MIN_DENSITY, Self::MAX_DENSITY);
    }

    /// Copy, clamp and apply new settings.
    pub fn set_settings(&mut self, settings: &FLateReflectionsFastSettings) {
        self.settings = *settings;
        Self::clamp_settings(&mut self.settings);
        self.apply_settings();
    }

    /// Apply settings to the predelay, diffusion filters and plates.
    fn apply_settings(&mut self) {
        self.gain = 10.0f32.powf(self.settings.late_gain_db / 20.0);
        let delay_samples = (self.settings.late_delay_msec * self.sample_rate / 1000.0) as i32;
        self.pre_delay
            .set_delay_length_samples(delay_samples.max(0) as usize);
        self.input_lpf.set_g(1.0 - self.settings.bandwidth);
        self.apf1.set_g(self.settings.diffusion);
        self.apf2.set_g(self.settings.diffusion);
        self.apf3.set_g(self.settings.diffusion - 0.125);
        self.apf4.set_g(self.settings.diffusion - 0.125);
        self.left_plate.set_density(self.settings.density);
        self.left_plate.set_dampening(self.settings.dampening);
        self.left_plate.set_decay(self.settings.decay);
        self.right_plate.set_density(self.settings.density);
        self.right_plate.set_dampening(self.settings.dampening);
        self.right_plate.set_decay(self.settings.decay);
    }

    /// Process interleaved input into separate left and right output buffers.
    pub fn process_audio(
        &mut self,
        in_samples: &[f32],
        num_channels: usize,
        out_left_samples: &mut [f32],
        out_right_samples: &mut [f32],
    ) {
        assert!(
            num_channels == 1 || num_channels == 2,
            "Late reflections only support one or two channel input"
        );
        let num_frames = in_samples.len() / num_channels;
        assert!(
            out_left_samples.len() >= num_frames && out_right_samples.len() >= num_frames,
            "Late reflection output buffers are too short"
        );
        let mut frames_left = num_frames;
        let mut in_pos = 0;
        let mut out_pos = 0;
        while frames_left > 0 {
            let frames_to_process = frames_left.min(self.num_internal_buffer_samples as usize);
            let input_end = in_pos + frames_to_process * num_channels;
            self.process_audio_buffer(
                &in_samples[in_pos..input_end],
                frames_to_process,
                num_channels,
                &mut out_left_samples[out_pos..out_pos + frames_to_process],
                &mut out_right_samples[out_pos..out_pos + frames_to_process],
            );
            frames_left -= frames_to_process;
            in_pos = input_end;
            out_pos += frames_to_process;
        }
    }

    /// Clear all late-reflections delay lines and filter state.
    pub fn flush_audio(&mut self) {
        self.pre_delay.reset();
        self.input_lpf.flush_audio();
        self.apf1.reset();
        self.apf2.reset();
        self.apf3.reset();
        self.apf4.reset();
        self.left_plate.flush_audio();
        self.right_plate.flush_audio();
    }

    /// Process one internal block of frames through the plates and tap mix.
    fn process_audio_buffer(
        &mut self,
        in_sample_data: &[f32],
        in_num_frames: usize,
        in_num_channels: usize,
        out_left_sample_data: &mut [f32],
        out_right_sample_data: &mut [f32],
    ) {
        assert!(
            in_num_channels == 1 || in_num_channels == 2,
            "Late reflections only support one or two channel input"
        );
        self.work_buffer_a.clear();
        self.work_buffer_a.resize(in_num_frames, 0.0);
        self.work_buffer_b.clear();
        self.work_buffer_b.resize(in_num_frames, 0.0);
        self.left_delay_mod_samples.clear();
        self.left_delay_mod_samples.resize(in_num_frames, 0.0);
        self.right_delay_mod_samples.clear();
        self.right_delay_mod_samples.resize(in_num_frames, 0.0);
        if in_num_channels == 1 {
            self.work_buffer_a
                .copy_from_slice(&in_sample_data[..in_num_frames]);
        } else if in_num_channels == 2 {
            for frame in 0..in_num_frames {
                self.work_buffer_a[frame] =
                    in_sample_data[frame * 2] + in_sample_data[frame * 2 + 1];
            }
        } else {
            out_left_sample_data[..in_num_frames].fill(0.0);
            out_right_sample_data[..in_num_frames].fill(0.0);
            return;
        }
        let input_scale = self.settings.bandwidth * self.gain / in_num_channels as f32;
        float_array_math::array_multiply_by_constant_in_place(
            &mut self.work_buffer_a[..in_num_frames],
            input_scale,
        );
        self.pre_delay
            .process_audio(&self.work_buffer_a, &mut self.work_buffer_b);
        self.input_lpf
            .process_audio(&self.work_buffer_b, &mut self.work_buffer_a);
        self.apf1
            .process_audio(&self.work_buffer_a, &mut self.work_buffer_b);
        self.apf2
            .process_audio(&self.work_buffer_b, &mut self.work_buffer_a);
        self.apf3
            .process_audio(&self.work_buffer_a, &mut self.work_buffer_b);
        self.apf4
            .process_audio(&self.work_buffer_b, &mut self.work_buffer_a);
        self.left_plate
            .peek_delay_line(in_num_frames as i32, &mut self.work_buffer_b);
        self.right_plate
            .peek_delay_line(in_num_frames as i32, &mut self.work_buffer_c);
        self.generate_plate_modulations(in_num_frames);
        self.left_plate.process_audio_frames(
            &self.work_buffer_a,
            &self.work_buffer_c,
            &self.left_delay_mod_samples,
            &mut self.left_plate_outputs,
        );
        self.right_plate.process_audio_frames(
            &self.work_buffer_a,
            &self.work_buffer_b,
            &self.right_delay_mod_samples,
            &mut self.right_plate_outputs,
        );
        out_left_sample_data[..in_num_frames]
            .copy_from_slice(&self.right_plate_outputs.taps[0][..in_num_frames]);
        float_array_math::array_mix_in(
            &self.right_plate_outputs.taps[2][..in_num_frames],
            &mut out_left_sample_data[..in_num_frames],
            1.0,
        );
        float_array_math::array_subtract_in_place(
            &mut out_left_sample_data[..in_num_frames],
            &self.right_plate_outputs.taps[4][..in_num_frames],
        );
        float_array_math::array_mix_in(
            &self.right_plate_outputs.taps[6][..in_num_frames],
            &mut out_left_sample_data[..in_num_frames],
            1.0,
        );
        float_array_math::array_subtract_in_place(
            &mut out_left_sample_data[..in_num_frames],
            &self.left_plate_outputs.taps[1][..in_num_frames],
        );
        float_array_math::array_subtract_in_place(
            &mut out_left_sample_data[..in_num_frames],
            &self.left_plate_outputs.taps[3][..in_num_frames],
        );
        float_array_math::array_subtract_in_place(
            &mut out_left_sample_data[..in_num_frames],
            &self.left_plate_outputs.taps[5][..in_num_frames],
        );
        out_right_sample_data[..in_num_frames]
            .copy_from_slice(&self.left_plate_outputs.taps[0][..in_num_frames]);
        float_array_math::array_mix_in(
            &self.left_plate_outputs.taps[2][..in_num_frames],
            &mut out_right_sample_data[..in_num_frames],
            1.0,
        );
        float_array_math::array_subtract_in_place(
            &mut out_right_sample_data[..in_num_frames],
            &self.left_plate_outputs.taps[4][..in_num_frames],
        );
        float_array_math::array_mix_in(
            &self.left_plate_outputs.taps[6][..in_num_frames],
            &mut out_right_sample_data[..in_num_frames],
            1.0,
        );
        float_array_math::array_subtract_in_place(
            &mut out_right_sample_data[..in_num_frames],
            &self.right_plate_outputs.taps[1][..in_num_frames],
        );
        float_array_math::array_subtract_in_place(
            &mut out_right_sample_data[..in_num_frames],
            &self.right_plate_outputs.taps[3][..in_num_frames],
        );
        float_array_math::array_subtract_in_place(
            &mut out_right_sample_data[..in_num_frames],
            &self.right_plate_outputs.taps[5][..in_num_frames],
        );
    }

    /// Generate quadrature plate modulation delays for one block.
    fn generate_plate_modulations(&mut self, in_num: usize) {
        self.left_delay_mod_samples.clear();
        self.left_delay_mod_samples.resize(in_num, 0.0);
        self.right_delay_mod_samples.clear();
        self.right_delay_mod_samples.resize(in_num, 0.0);
        for index in 0..in_num {
            let normal_phase_out = 0.5 * dsp::fast_sin(self.modulation_phase) + 0.5;
            let quad_phase_out = 0.5 * dsp::fast_sin(self.modulation_quad_phase) + 0.5;
            self.modulation_phase += self.modulation_phase_increment;
            if self.modulation_phase > dsp::PI {
                self.modulation_phase -= 2.0 * dsp::PI;
            }
            self.modulation_quad_phase += self.modulation_phase_increment;
            if self.modulation_quad_phase > dsp::PI {
                self.modulation_quad_phase -= 2.0 * dsp::PI;
            }
            self.left_delay_mod_samples[index] = self.left_plate_delays.num_samples_modulated_base
                as f32
                + normal_phase_out * self.left_plate_delays.num_samples_modulated_delta as f32;
            self.right_delay_mod_samples[index] = self.right_plate_delays.num_samples_modulated_base
                as f32
                + quad_phase_out * self.right_plate_delays.num_samples_modulated_delta as f32;
        }
    }
}
