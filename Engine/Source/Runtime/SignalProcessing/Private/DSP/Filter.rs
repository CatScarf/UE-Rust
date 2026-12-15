use crate::dsp::{self, FComplex};
use crate::modulation_matrix::{FModulationMatrixHandle, FPatchDestination};

/// The filter shape used by the direct-form biquad filter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EBiquadFilter {
    Lowpass,
    Highpass,
    Bandpass,
    Notch,
    ParametricEQ,
    LowShelf,
    HighShelf,
    AllPass,
    ButterworthLowPass,
    ButterworthHighPass,
}

/// The filter shape used by the modulation-aware synthesis filters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EFilter {
    LowPass,
    HighPass,
    BandPass,
    BandStop,
}

/// Maximum number of channels accepted by the synthesis filter base class.
pub const MAX_FILTER_CHANNELS: usize = 8;

#[derive(Clone, Copy, Default)]
struct FBiquadCoeff {
    a0: f32,
    a1: f32,
    a2: f32,
    b1: f32,
    b2: f32,
    x_z1: f32,
    x_z2: f32,
    y_z1: f32,
    y_z2: f32,
}

impl FBiquadCoeff {
    /// Flush the direct-form input and output history.
    fn reset(&mut self) {
        self.x_z1 = 0.0;
        self.x_z2 = 0.0;
        self.y_z1 = 0.0;
        self.y_z2 = 0.0;
    }

    /// Process one sample with the direct-form difference equation.
    fn process_audio(&mut self, sample: f32) -> f32 {
        let output = self.a0 * sample + self.a1 * self.x_z1 + self.a2 * self.x_z2
            - self.b1 * self.y_z1
            - self.b2 * self.y_z2;
        self.y_z2 = self.y_z1;
        self.y_z1 = output;
        self.x_z2 = self.x_z1;
        self.x_z1 = sample;
        output
    }
}

/// A multi-channel biquad filter sharing one coefficient set across channels.
pub struct FBiquadFilter {
    filter_type: EBiquadFilter,
    biquad: Vec<FBiquadCoeff>,
    sample_rate: f32,
    num_channels: usize,
    frequency: f32,
    bandwidth: f32,
    gain_db: f32,
    enabled: bool,
}

impl Default for FBiquadFilter {
    /// Create an uninitialized enabled low-pass filter.
    fn default() -> Self {
        Self {
            filter_type: EBiquadFilter::Lowpass,
            biquad: Vec::new(),
            sample_rate: 0.0,
            num_channels: 0,
            frequency: 0.0,
            bandwidth: 0.0,
            gain_db: 0.0,
            enabled: true,
        }
    }
}

impl FBiquadFilter {
    /// Create an uninitialized enabled low-pass filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the filter with per-channel state and initial coefficients.
    pub fn init(
        &mut self,
        sample_rate: f32,
        num_channels: usize,
        filter_type: EBiquadFilter,
        cutoff_frequency: f32,
        bandwidth: f32,
        gain: f32,
    ) {
        self.sample_rate = sample_rate;
        self.num_channels = num_channels;
        self.filter_type = filter_type;
        self.frequency = self.clamp_cutoff_frequency(cutoff_frequency);
        self.bandwidth = bandwidth;
        self.gain_db = gain;
        self.biquad = vec![FBiquadCoeff::default(); num_channels];
        self.reset();
        self.calculate_biquad_coefficients();
    }

    /// Return the number of channels initialized on the filter.
    pub fn get_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Return the five installed biquad coefficients used by every channel.
    pub fn get_coefficients(&self) -> Option<[f32; 5]> {
        self.biquad
            .first()
            .map(|biquad| [biquad.a0, biquad.a1, biquad.a2, biquad.b1, biquad.b2])
    }

    /// Reset every channel's delay history.
    pub fn reset(&mut self) {
        for biquad in &mut self.biquad {
            biquad.reset();
        }
    }

    /// Process one interleaved frame through all channels.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        assert!(
            in_frame.len() >= self.num_channels && out_frame.len() >= self.num_channels,
            "Biquad frame is shorter than its channel count"
        );
        for channel in 0..self.num_channels {
            out_frame[channel] = self.biquad[channel].process_audio(in_frame[channel]);
        }
    }

    /// Process one interleaved frame in place.
    pub fn process_audio_frame_in_place(&mut self, frame: &mut [f32]) {
        assert!(
            frame.len() >= self.num_channels,
            "Biquad frame is shorter than its channel count"
        );
        let num_channels = self.num_channels;
        for (channel, sample) in frame.iter_mut().enumerate().take(num_channels) {
            *sample = self.biquad[channel].process_audio(*sample);
        }
    }

    /// Process a mono or interleaved multichannel buffer.
    pub fn process_audio(&mut self, in_buffer: &[f32], out_buffer: &mut [f32]) {
        if !self.enabled {
            return;
        }
        assert!(
            out_buffer.len() >= in_buffer.len(),
            "Biquad output buffer is shorter than input"
        );
        let num_channels = self.num_channels;
        if num_channels == 0 {
            return;
        }
        if num_channels == 1 {
            let mut coeff = self.biquad[0];
            for (source, destination) in in_buffer.iter().zip(out_buffer.iter_mut()) {
                *destination = coeff.process_audio(*source);
            }
            self.biquad[0] = coeff;
            return;
        }
        let frames = in_buffer.len() / num_channels;
        for frame in 0..frames {
            let offset = frame * num_channels;
            for channel in 0..num_channels {
                out_buffer[offset + channel] =
                    self.biquad[channel].process_audio(in_buffer[offset + channel]);
            }
        }
    }

    /// Process a mono or interleaved multichannel buffer in place.
    pub fn process_audio_in_place(&mut self, buffer: &mut [f32]) {
        if !self.enabled {
            return;
        }
        let num_channels = self.num_channels;
        if num_channels == 0 {
            return;
        }
        let frames = buffer.len() / num_channels;
        for frame in 0..frames {
            let offset = frame * num_channels;
            for channel in 0..num_channels {
                buffer[offset + channel] =
                    self.biquad[channel].process_audio(buffer[offset + channel]);
            }
        }
    }

    /// Process a non-interleaved multichannel buffer.
    pub fn process_audio_planar(
        &mut self,
        in_buffers: &[&[f32]],
        num_samples: usize,
        out_buffers: &mut [&mut [f32]],
    ) {
        if !self.enabled {
            return;
        }
        for channel in 0..self.num_channels {
            if channel >= in_buffers.len() || channel >= out_buffers.len() {
                break;
            }
            let source = in_buffers[channel];
            let destination = &mut *out_buffers[channel];
            assert!(
                source.len() >= num_samples && destination.len() >= num_samples,
                "Biquad planar buffer is too short"
            );
            for sample in 0..num_samples {
                destination[sample] = self.biquad[channel].process_audio(source[sample]);
            }
        }
    }

    /// Update all filter parameters and rebuild coefficients only when they change.
    pub fn set_params(
        &mut self,
        filter_type: EBiquadFilter,
        cutoff_frequency: f32,
        bandwidth: f32,
        gain_db: f32,
    ) {
        let clamped = self.clamp_cutoff_frequency(cutoff_frequency);
        if self.filter_type != filter_type
            || !dsp::is_nearly_equal(self.frequency, clamped)
            || !dsp::is_nearly_equal(self.bandwidth, bandwidth)
            || !dsp::is_nearly_equal(self.gain_db, gain_db)
        {
            self.filter_type = filter_type;
            self.frequency = clamped;
            self.bandwidth = bandwidth;
            self.gain_db = gain_db;
            self.calculate_biquad_coefficients();
        }
    }

    /// Change the filter shape and rebuild coefficients when it differs.
    pub fn set_type(&mut self, filter_type: EBiquadFilter) {
        if self.filter_type != filter_type {
            self.filter_type = filter_type;
            self.calculate_biquad_coefficients();
        }
    }

    /// Change the cutoff frequency and rebuild coefficients when it differs.
    pub fn set_frequency(&mut self, cutoff_frequency: f32) {
        let clamped = self.clamp_cutoff_frequency(cutoff_frequency);
        if self.frequency != clamped {
            self.frequency = clamped;
            self.calculate_biquad_coefficients();
        }
    }

    /// Change the bandwidth in octaves and rebuild coefficients when it differs.
    pub fn set_bandwidth(&mut self, bandwidth: f32) {
        if self.bandwidth != bandwidth {
            self.bandwidth = bandwidth;
            self.calculate_biquad_coefficients();
        }
    }

    /// Change the filter gain in decibels, rebuilding only gain shapes.
    pub fn set_gain_db(&mut self, gain_db: f32) {
        if self.gain_db != gain_db {
            self.gain_db = gain_db;
            if self.filter_type == EBiquadFilter::ParametricEQ
                || self.filter_type == EBiquadFilter::HighShelf
                || self.filter_type == EBiquadFilter::LowShelf
            {
                self.calculate_biquad_coefficients();
            }
        }
    }

    /// Enable or bypass the filter.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// Apply the biquad transfer function to interleaved complex values in place.
    pub fn array_calculate_response_in_place(&self, in_out_complex_values: &mut [f32]) {
        assert!(self.num_channels > 0, "Biquad filter has no channels");
        assert!(
            in_out_complex_values.len().is_multiple_of(2),
            "Complex value array must hold pairs"
        );
        let coefficients = self.biquad[0];
        for pair in in_out_complex_values.as_chunks_mut::<2>().0 {
            let z = FComplex::new(pair[0], pair[1]);
            let numerator = ((z * coefficients.a0) + coefficients.a1) * z + coefficients.a2;
            let denominator = (z + coefficients.b1) * z + coefficients.b2;
            let response = numerator / denominator;
            pair[0] = response.real;
            pair[1] = response.imag;
        }
    }

    /// Clamp a cutoff frequency to the supported biquad range.
    fn clamp_cutoff_frequency(&self, cutoff_frequency: f32) -> f32 {
        dsp::clamp(cutoff_frequency, 5.0, 0.9 * (self.sample_rate / 2.0))
    }

    /// Compute and install biquad coefficients for the current parameters.
    fn calculate_biquad_coefficients(&mut self) {
        let omega = 2.0 * dsp::PI * self.frequency / self.sample_rate;
        let sn = omega.sin();
        let cs = omega.cos();
        let alpha = sn * (0.5 * std::f32::consts::LN_2 * self.bandwidth * omega / sn).sinh();
        let (mut a0, mut a1, mut a2, b0, mut b1, mut b2) = match self.filter_type {
            EBiquadFilter::Lowpass => (
                (1.0 - cs) / 2.0,
                1.0 - cs,
                (1.0 - cs) / 2.0,
                1.0 + alpha,
                -2.0 * cs,
                1.0 - alpha,
            ),
            EBiquadFilter::Highpass => (
                (1.0 + cs) / 2.0,
                -(1.0 + cs),
                (1.0 + cs) / 2.0,
                1.0 + alpha,
                -2.0 * cs,
                1.0 - alpha,
            ),
            EBiquadFilter::Bandpass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            EBiquadFilter::Notch => (1.0, -2.0 * cs, 1.0, 1.0 + alpha, -2.0 * cs, 1.0 - alpha),
            EBiquadFilter::ParametricEQ => {
                let amp = 10.0f32.powf(self.gain_db / 40.0);
                (
                    1.0 + alpha * amp,
                    -2.0 * cs,
                    1.0 - alpha * amp,
                    1.0 + alpha / amp,
                    -2.0 * cs,
                    1.0 - alpha / amp,
                )
            }
            EBiquadFilter::HighShelf => {
                let amp = 10.0f32.powf(self.gain_db / 40.0);
                let beta_sn = sn * (2.0 * amp).sqrt();
                (
                    amp * ((amp + 1.0) + (amp - 1.0) * cs + beta_sn),
                    -2.0 * amp * ((amp - 1.0) + (amp + 1.0) * cs),
                    amp * ((amp + 1.0) + (amp - 1.0) * cs - beta_sn),
                    (amp + 1.0) - (amp - 1.0) * cs + beta_sn,
                    2.0 * ((amp - 1.0) - (amp + 1.0) * cs),
                    (amp + 1.0) - (amp - 1.0) * cs - beta_sn,
                )
            }
            EBiquadFilter::LowShelf => {
                let amp = 10.0f32.powf(self.gain_db / 40.0);
                let beta_sn = sn * (2.0 * amp).sqrt();
                (
                    amp * ((amp + 1.0) - (amp - 1.0) * cs + beta_sn),
                    2.0 * amp * ((amp - 1.0) - (amp + 1.0) * cs),
                    amp * ((amp + 1.0) - (amp - 1.0) * cs - beta_sn),
                    (amp + 1.0) + (amp - 1.0) * cs + beta_sn,
                    -2.0 * ((amp - 1.0) + (amp + 1.0) * cs),
                    (amp + 1.0) + (amp - 1.0) * cs - beta_sn,
                )
            }
            EBiquadFilter::AllPass => (
                1.0 - alpha,
                -2.0 * cs,
                1.0 + alpha,
                1.0 + alpha,
                -2.0 * cs,
                1.0 - alpha,
            ),
            EBiquadFilter::ButterworthLowPass => {
                let lambda = 1.0 / (dsp::PI * self.frequency / self.sample_rate).tan();
                let one_over_q = 2.0 * alpha / sn;
                let lambda_scaled = std::f32::consts::SQRT_2 * lambda * one_over_q;
                let lambda_sq = lambda * lambda;
                let gain = 1.0 / (1.0 + lambda_scaled + lambda_sq);
                let a1 = 2.0 * gain;
                (
                    gain,
                    a1,
                    gain,
                    1.0,
                    a1 * (1.0 - lambda_sq),
                    gain * (1.0 - lambda_scaled + lambda_sq),
                )
            }
            EBiquadFilter::ButterworthHighPass => {
                let lambda = (dsp::PI * self.frequency / self.sample_rate).tan();
                let one_over_q = 2.0 * alpha / sn;
                let lambda_scaled = std::f32::consts::SQRT_2 * lambda * one_over_q;
                let lambda_sq = lambda * lambda;
                let gain = 1.0 / (1.0 + lambda_scaled + lambda_sq);
                let a1 = -2.0 * gain;
                (
                    gain,
                    a1,
                    gain,
                    1.0,
                    -a1 * (lambda_sq - 1.0),
                    gain * (1.0 - lambda_scaled + lambda_sq),
                )
            }
        };
        if b0.is_finite() {
            a0 /= b0;
            a1 /= b0;
            a2 /= b0;
            b1 /= b0;
            b2 /= b0;
        } else {
            a0 = 0.0;
            a1 = 0.0;
            a2 = 0.0;
            b1 = 0.0;
            b2 = 0.0;
        }
        for biquad in &mut self.biquad {
            biquad.a0 = a0;
            biquad.a1 = a1;
            biquad.a2 = a2;
            biquad.b1 = b1;
            biquad.b2 = b2;
        }
    }
}

impl FBiquadFilter {
    /// Return whether the filter is enabled for processing.
    pub(crate) fn block_iir_is_enabled(&self) -> bool {
        self.enabled
    }

    /// Return one channel's direct-form history state.
    pub(crate) fn block_iir_get_state(&self, channel: usize) -> Option<[f32; 4]> {
        self.biquad
            .get(channel)
            .map(|biquad| [biquad.x_z1, biquad.x_z2, biquad.y_z1, biquad.y_z2])
    }

    /// Replace one channel's direct-form history state.
    pub(crate) fn block_iir_set_state(&mut self, channel: usize, state: [f32; 4]) {
        if let Some(biquad) = self.biquad.get_mut(channel) {
            biquad.x_z1 = state[0];
            biquad.x_z2 = state[1];
            biquad.y_z1 = state[2];
            biquad.y_z2 = state[3];
        }
    }

    /// Process a strided channel slice using the filter's direct-form path.
    pub(crate) fn block_iir_process_unoptimized(
        &mut self,
        channel: usize,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        let Some(biquad) = self.biquad.get_mut(channel) else {
            return;
        };
        let stride = stride.max(1) as usize;
        for frame in 0..num_frames.max(0) as usize {
            let index = frame * stride;
            let input = in_samples.get(index).copied().unwrap_or(0.0);
            let output = biquad.process_audio(input);
            if let Some(slot) = out_samples.get_mut(index) {
                *slot = output;
            }
        }
    }
}

/// Modulation-aware base state shared by the synthesis filters.
pub struct IFilter {
    voice_id: usize,
    sample_rate: f32,
    num_channels: usize,
    frequency: f32,
    base_frequency: f32,
    mod_frequency: f32,
    external_mod_frequency: f32,
    q: f32,
    mod_q: f32,
    base_q: f32,
    external_mod_q: f32,
    filter_type: EFilter,
    mod_matrix: Option<FModulationMatrixHandle>,
    mod_cutoff_frequency_dest: FPatchDestination,
    mod_q_dest: FPatchDestination,
    changed: bool,
}

impl Default for IFilter {
    /// Create a filter base with the UE default synthesis parameters.
    fn default() -> Self {
        Self {
            voice_id: 0,
            sample_rate: 44100.0,
            num_channels: 1,
            frequency: 18000.0,
            base_frequency: 18000.0,
            mod_frequency: 0.0,
            external_mod_frequency: 0.0,
            q: 1.5,
            mod_q: 0.0,
            base_q: 1.5,
            external_mod_q: 0.0,
            filter_type: EFilter::LowPass,
            mod_matrix: None,
            mod_cutoff_frequency_dest: FPatchDestination::default(),
            mod_q_dest: FPatchDestination::default(),
            changed: false,
        }
    }
}

impl IFilter {
    /// Create a filter base with the UE default synthesis parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the common filter fields and optional modulation destinations.
    pub fn init(
        &mut self,
        sample_rate: f32,
        num_channels: usize,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
    ) -> Result<(), String> {
        self.voice_id = voice_id;
        self.sample_rate = sample_rate;
        self.num_channels = num_channels.min(MAX_FILTER_CHANNELS);
        self.mod_matrix = mod_matrix;
        if let Some(handle) = self.mod_matrix.clone() {
            let mut matrix = handle.borrow_mut();
            self.mod_cutoff_frequency_dest = matrix.create_patch_destination(voice_id, 1, 100.0)?;
            self.mod_q_dest = matrix.create_patch_destination(voice_id, 1, 10.0)?;
        }
        Ok(())
    }

    /// Reset modulation inputs and request a parameter recomputation.
    pub fn reset(&mut self) {
        self.mod_q = 0.0;
        self.external_mod_q = 0.0;
        self.external_mod_frequency = 0.0;
        self.mod_frequency = 0.0;
        self.changed = true;
    }

    /// Set the base cutoff frequency clamped to the filter range.
    pub fn set_frequency(&mut self, cutoff_frequency: f32) {
        if self.base_frequency != cutoff_frequency {
            self.base_frequency =
                dsp::clamp(cutoff_frequency, 20.0, 0.9 * (self.sample_rate / 2.0));
            self.changed = true;
        }
    }

    /// Set an externally modulated cutoff offset in semitones.
    pub fn set_frequency_mod(&mut self, mod_frequency: f32) {
        if self.external_mod_frequency != mod_frequency {
            self.external_mod_frequency = mod_frequency;
            self.changed = true;
        }
    }

    /// Set the base resonance value.
    pub fn set_q(&mut self, q: f32) {
        if self.base_q != q {
            self.base_q = q;
            self.changed = true;
        }
    }

    /// Set an externally modulated resonance offset.
    pub fn set_q_mod(&mut self, mod_q: f32) {
        if self.external_mod_q != mod_q {
            self.external_mod_q = mod_q;
            self.changed = true;
        }
    }

    /// Change the output filter shape.
    pub fn set_filter_type(&mut self, filter_type: EFilter) {
        self.filter_type = filter_type;
    }

    /// Pull mod-matrix destinations and recompute effective frequency and Q.
    pub fn update(&mut self) {
        let handle = self.mod_matrix.clone();
        if let Some(handle) = handle {
            let matrix = handle.borrow();
            if let Some(value) =
                matrix.get_destination_value(self.voice_id, &self.mod_cutoff_frequency_dest)
            {
                self.mod_frequency = value;
                self.changed = true;
            }
            if let Some(value) = matrix.get_destination_value(self.voice_id, &self.mod_q_dest) {
                self.mod_q = value;
                self.changed = true;
            }
        }
        if self.changed {
            self.changed = false;
            self.frequency = dsp::clamp(
                self.base_frequency
                    * dsp::get_frequency_multiplier(
                        self.mod_frequency + self.external_mod_frequency,
                    ),
                80.0,
                0.9 * (self.sample_rate / 2.0),
            );
            self.q = self.base_q + self.mod_q + self.external_mod_q;
        }
    }

    /// Compute the bilinear-transform G coefficient.
    fn get_g_coefficient(&self) -> f32 {
        let omega_digital = 2.0 * dsp::PI * self.frequency;
        let omega_analog =
            2.0 * self.sample_rate * dsp::fast_tan(0.5 * omega_digital / self.sample_rate);
        0.5 * omega_analog / self.sample_rate
    }
}

/// A virtual-analog one-pole filter with low-pass and high-pass modes.
pub struct FOnePoleFilter {
    base: IFilter,
    a0: f32,
    z1: Vec<f32>,
}

impl Default for FOnePoleFilter {
    /// Create an uninitialized one-pole filter.
    fn default() -> Self {
        Self {
            base: IFilter::new(),
            a0: 0.0,
            z1: Vec::new(),
        }
    }
}

impl FOnePoleFilter {
    /// Create an uninitialized one-pole filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the one-pole filter with per-channel state.
    pub fn init(
        &mut self,
        sample_rate: f32,
        num_channels: usize,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
    ) -> Result<(), String> {
        self.base
            .init(sample_rate, num_channels, voice_id, mod_matrix)?;
        self.z1 = vec![0.0; self.base.num_channels];
        self.reset();
        Ok(())
    }

    /// Reset the filter state and modulation inputs.
    pub fn reset(&mut self) {
        self.base.reset();
        self.z1.fill(0.0);
    }

    /// Recompute the one-pole feedforward coefficient.
    pub fn update(&mut self) {
        self.base.update();
        let g = self.base.get_g_coefficient();
        self.a0 = g / (1.0 + g);
    }

    /// Process one interleaved frame.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        let high_pass = self.base.filter_type == EFilter::HighPass;
        for channel in 0..self.base.num_channels {
            let input = in_frame[channel];
            let vn = (input - self.z1[channel]) * self.a0;
            let lpf = vn + self.z1[channel];
            self.z1[channel] = vn + lpf;
            out_frame[channel] = if high_pass { input - lpf } else { lpf };
        }
    }

    /// Process a mono or interleaved multichannel buffer.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        let high_pass = self.base.filter_type == EFilter::HighPass;
        let num_channels = self.base.num_channels;
        let frames = in_samples.len() / num_channels;
        for frame in 0..frames {
            let offset = frame * num_channels;
            for channel in 0..num_channels {
                let input = in_samples[offset + channel];
                let vn = (input - self.z1[channel]) * self.a0;
                let lpf = vn + self.z1[channel];
                self.z1[channel] = vn + lpf;
                out_samples[offset + channel] = if high_pass { input - lpf } else { lpf };
            }
        }
    }

    /// Process a non-interleaved multichannel buffer.
    pub fn process_audio_planar(
        &mut self,
        in_buffers: &[&[f32]],
        num_samples: usize,
        out_buffers: &mut [&mut [f32]],
    ) {
        let high_pass = self.base.filter_type == EFilter::HighPass;
        for channel in 0..self.base.num_channels {
            let source = in_buffers[channel];
            let destination = &mut *out_buffers[channel];
            for sample in 0..num_samples {
                let input = source[sample];
                let vn = (input - self.z1[channel]) * self.a0;
                let lpf = vn + self.z1[channel];
                self.z1[channel] = vn + lpf;
                destination[sample] = if high_pass { input - lpf } else { lpf };
            }
        }
    }

    /// Set the one-pole coefficient directly.
    pub fn set_coefficient(&mut self, coefficient: f32) {
        self.a0 = coefficient;
    }

    /// Return the one-pole coefficient.
    pub fn get_coefficient(&self) -> f32 {
        self.a0
    }

    /// Return one channel's delay state.
    pub fn get_state(&self, channel: usize) -> f32 {
        self.z1[channel]
    }

    /// Forward a cutoff frequency change to the filter base.
    pub fn set_frequency(&mut self, cutoff_frequency: f32) {
        self.base.set_frequency(cutoff_frequency);
    }

    /// Forward a resonance change to the filter base.
    pub fn set_q(&mut self, q: f32) {
        self.base.set_q(q);
    }

    /// Forward a filter-shape change to the filter base.
    pub fn set_filter_type(&mut self, filter_type: EFilter) {
        self.base.set_filter_type(filter_type);
    }

    /// Apply the one-pole transfer function to interleaved complex values.
    pub fn array_calculate_response_in_place(&self, in_out_complex_values: &mut [f32]) {
        let a1 = self.a0;
        let b1 = 2.0 * self.a0 - 1.0;
        let high_pass = self.base.filter_type == EFilter::HighPass;
        for pair in in_out_complex_values.as_chunks_mut::<2>().0 {
            let z = FComplex::new(pair[0], pair[1]);
            let lpf = (z * self.a0 + a1) / (z + b1);
            let response = if high_pass {
                FComplex::from_real(1.0) - lpf
            } else {
                lpf
            };
            pair[0] = response.real;
            pair[1] = response.imag;
        }
    }
}

#[derive(Clone, Copy, Default)]
struct FFilterState {
    z1_1: f32,
    z1_2: f32,
}

/// A state-variable filter with selectable low-pass, high-pass, band-pass and band-stop outputs.
pub struct FStateVariableFilter {
    base: IFilter,
    input_scale: f32,
    a0: f32,
    feedback: f32,
    band_stop_param: f32,
    filter_state: Vec<FFilterState>,
}

impl Default for FStateVariableFilter {
    /// Create an uninitialized state-variable filter.
    fn default() -> Self {
        Self {
            base: IFilter::new(),
            input_scale: 1.0,
            a0: 1.0,
            feedback: 1.0,
            band_stop_param: 0.5,
            filter_state: Vec::new(),
        }
    }
}

impl FStateVariableFilter {
    /// Create an uninitialized state-variable filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the state-variable filter and per-channel state.
    pub fn init(
        &mut self,
        sample_rate: f32,
        num_channels: usize,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
    ) -> Result<(), String> {
        self.base
            .init(sample_rate, num_channels, voice_id, mod_matrix)?;
        self.filter_state = vec![FFilterState::default(); self.base.num_channels];
        self.reset();
        Ok(())
    }

    /// Set the blend between high-pass and low-pass for the band-stop output.
    pub fn set_band_stop_control(&mut self, band_stop: f32) {
        self.band_stop_param = dsp::clamp(band_stop, 0.0, 1.0);
    }

    /// Reset the filter state and modulation inputs.
    pub fn reset(&mut self) {
        self.base.reset();
        for state in &mut self.filter_state {
            state.z1_1 = 0.0;
            state.z1_2 = 0.0;
        }
    }

    /// Recompute the state-variable coefficients from the current frequency and Q.
    pub fn update(&mut self) {
        self.base.update();
        let mut final_q = dsp::clamp(self.base.q, 1.0, 10.0);
        final_q = dsp::lerp(0.5, 25.0, (final_q - 1.0) / 9.0);
        let g = self.base.get_g_coefficient();
        let dampening = 0.5 / final_q;
        self.input_scale = 1.0 / (1.0 + 2.0 * dampening * g + g * g);
        self.a0 = g;
        self.feedback = 2.0 * dampening + g;
    }

    /// Process a mono or interleaved multichannel buffer.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        let num_channels = self.base.num_channels;
        let filter_type = self.base.filter_type;
        let input_scale = self.input_scale;
        let a0 = self.a0;
        let feedback = self.feedback;
        let band_stop_param = self.band_stop_param;
        let frames = in_samples.len() / num_channels;
        for frame in 0..frames {
            let offset = frame * num_channels;
            for channel in 0..num_channels {
                let state = &mut self.filter_state[channel];
                let hpf = input_scale
                    * (in_samples[offset + channel] - feedback * state.z1_1 - state.z1_2);
                let bpf = dsp::fast_tanh(a0 * hpf + state.z1_1);
                let lpf = a0 * bpf + state.z1_2;
                let bsf = band_stop_param * hpf + (1.0 - band_stop_param) * lpf;
                state.z1_1 = a0 * hpf + bpf;
                state.z1_2 = a0 * bpf + lpf;
                out_samples[offset + channel] = match filter_type {
                    EFilter::LowPass => lpf,
                    EFilter::HighPass => hpf,
                    EFilter::BandPass => bpf,
                    EFilter::BandStop => bsf,
                };
            }
        }
    }

    /// Process one interleaved frame.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        self.process_audio(in_frame, out_frame);
    }

    /// Process a non-interleaved multichannel buffer.
    pub fn process_audio_planar(
        &mut self,
        in_buffers: &[&[f32]],
        num_samples: usize,
        out_buffers: &mut [&mut [f32]],
    ) {
        let filter_type = self.base.filter_type;
        let input_scale = self.input_scale;
        let a0 = self.a0;
        let feedback = self.feedback;
        let band_stop_param = self.band_stop_param;
        for channel in 0..self.base.num_channels {
            let source = in_buffers[channel];
            let destination = &mut *out_buffers[channel];
            let state = &mut self.filter_state[channel];
            for sample in 0..num_samples {
                let hpf = input_scale * (source[sample] - feedback * state.z1_1 - state.z1_2);
                let bpf = dsp::fast_tanh(a0 * hpf + state.z1_1);
                let lpf = a0 * bpf + state.z1_2;
                let bsf = band_stop_param * hpf + (1.0 - band_stop_param) * lpf;
                state.z1_1 = a0 * hpf + bpf;
                state.z1_2 = a0 * bpf + lpf;
                destination[sample] = match filter_type {
                    EFilter::LowPass => lpf,
                    EFilter::HighPass => hpf,
                    EFilter::BandPass => bpf,
                    EFilter::BandStop => bsf,
                };
            }
        }
    }

    /// Forward a cutoff frequency change to the filter base.
    pub fn set_frequency(&mut self, cutoff_frequency: f32) {
        self.base.set_frequency(cutoff_frequency);
    }

    /// Forward a resonance change to the filter base.
    pub fn set_q(&mut self, q: f32) {
        self.base.set_q(q);
    }

    /// Forward a filter-shape change to the filter base.
    pub fn set_filter_type(&mut self, filter_type: EFilter) {
        self.base.set_filter_type(filter_type);
    }

    /// Apply the state-variable transfer function to interleaved complex values.
    pub fn array_calculate_response_in_place(&self, in_out_complex_values: &mut [f32]) {
        let g = self.a0;
        let r = 0.5 * (self.feedback - g);
        let g_sq = g * g;
        let two_rg = 2.0 * r * g;
        let two_g_sq = 2.0 * g_sq;
        let band_stop_param = self.band_stop_param;
        let filter_type = self.base.filter_type;
        for pair in in_out_complex_values.as_chunks_mut::<2>().0 {
            let z = FComplex::new(pair[0], pair[1]);
            let numerator_lpf = (z * g_sq + two_g_sq) * z + g_sq;
            let numerator_hpf = (z - 2.0) * z + 1.0;
            let numerator_bpf = z * z * g - g;
            let denominator =
                ((z * (g_sq + two_rg + 1.0)) + (two_g_sq - 2.0)) * z + (g_sq - two_rg + 1.0);
            let reciprocal = denominator.reciprocal();
            let lpf = numerator_lpf * reciprocal;
            let hpf = numerator_hpf * reciprocal;
            let bpf = numerator_bpf * reciprocal;
            let bsf = hpf * band_stop_param + lpf * (1.0 - band_stop_param);
            let response = match filter_type {
                EFilter::LowPass => lpf,
                EFilter::HighPass => hpf,
                EFilter::BandPass => bpf,
                EFilter::BandStop => bsf,
            };
            pair[0] = response.real;
            pair[1] = response.imag;
        }
    }
}

/// A four-pole cascaded one-pole ladder filter with nonlinear feedback.
pub struct FLadderFilter {
    base: IFilter,
    one_pole_filters: Vec<FOnePoleFilter>,
    beta: [f32; 4],
    k: f32,
    gamma: f32,
    alpha: f32,
    factors: [f32; 5],
    pass_band_gain_compensation: f32,
}

impl Default for FLadderFilter {
    /// Create an uninitialized four-pole ladder filter.
    fn default() -> Self {
        Self {
            base: IFilter::new(),
            one_pole_filters: (0..4).map(|_| FOnePoleFilter::new()).collect(),
            beta: [0.0; 4],
            k: 0.0,
            gamma: 0.0,
            alpha: 0.0,
            factors: [0.0; 5],
            pass_band_gain_compensation: 0.0,
        }
    }
}

impl FLadderFilter {
    /// Create an uninitialized four-pole ladder filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Initialize the ladder filter and its four one-pole stages.
    pub fn init(
        &mut self,
        sample_rate: f32,
        num_channels: usize,
        voice_id: usize,
        mod_matrix: Option<FModulationMatrixHandle>,
    ) -> Result<(), String> {
        self.base
            .init(sample_rate, num_channels, voice_id, mod_matrix)?;
        for filter in &mut self.one_pole_filters {
            filter.init(sample_rate, self.base.num_channels, 0, None)?;
            filter.set_filter_type(EFilter::LowPass);
        }
        Ok(())
    }

    /// Reset the ladder filter and each one-pole stage.
    pub fn reset(&mut self) {
        self.base.reset();
        for filter in &mut self.one_pole_filters {
            filter.reset();
            filter.reset();
        }
    }

    /// Recompute feedback, feedforward and output mixing coefficients.
    pub fn update(&mut self) {
        self.base.update();
        let g = self.base.get_g_coefficient();
        let feedforward = g / (1.0 + g);
        self.gamma = feedforward * feedforward * feedforward * feedforward;
        self.alpha = 1.0 / (1.0 + self.k * self.gamma);
        self.beta[0] = feedforward * feedforward * feedforward;
        self.beta[1] = feedforward * feedforward;
        self.beta[2] = feedforward;
        self.beta[3] = 1.0;
        let div = 1.0 + feedforward;
        for (beta, filter) in self.beta.iter_mut().zip(self.one_pole_filters.iter_mut()) {
            filter.set_coefficient(feedforward);
            *beta /= div;
        }
        let factors = match self.base.filter_type {
            EFilter::BandPass => [0.0, 0.0, 4.0, -8.0, 4.0],
            EFilter::HighPass => [1.0, -4.0, 6.0, -4.0, 1.0],
            _ => [0.0, 0.0, 0.0, 0.0, 1.0],
        };
        self.factors = factors;
    }

    /// Set resonance and derive the ladder feedback gain.
    pub fn set_q(&mut self, q: f32) {
        let q = dsp::clamp(q, 1.0, 10.0);
        self.base.q = q;
        self.k = 3.88 * (q - 1.0) / 9.0 + 0.1;
    }

    /// Set the pass-band gain compensation amount.
    pub fn set_pass_band_gain_compensation(&mut self, compensation: f32) {
        self.pass_band_gain_compensation = compensation;
    }

    /// Forward a cutoff frequency change to the filter base.
    pub fn set_frequency(&mut self, cutoff_frequency: f32) {
        self.base.set_frequency(cutoff_frequency);
    }

    /// Forward a filter-shape change to the filter base.
    pub fn set_filter_type(&mut self, filter_type: EFilter) {
        self.base.set_filter_type(filter_type);
    }

    /// Process a mono or interleaved multichannel buffer through the ladder.
    pub fn process_audio(&mut self, in_samples: &[f32], out_samples: &mut [f32]) {
        let num_channels = self.base.num_channels;
        let frames = in_samples.len() / num_channels;
        let mut u = [0.0; MAX_FILTER_CHANNELS];
        let mut out0 = [0.0; MAX_FILTER_CHANNELS];
        let mut out1 = [0.0; MAX_FILTER_CHANNELS];
        let mut out2 = [0.0; MAX_FILTER_CHANNELS];
        let mut out3 = [0.0; MAX_FILTER_CHANNELS];
        for frame in 0..frames {
            let offset = frame * num_channels;
            for channel in 0..num_channels {
                let mut sigma = 0.0;
                for (filter, beta) in self.one_pole_filters.iter().zip(self.beta.iter()) {
                    sigma += filter.get_state(channel) * *beta;
                }
                let input = in_samples[offset + channel]
                    * (1.0 + self.pass_band_gain_compensation * self.k);
                u[channel] = dsp::fast_tanh((input - self.k * sigma) * self.alpha).min(1.0);
            }
            self.one_pole_filters[0].process_audio_frame(&u[..num_channels], &mut out0);
            self.one_pole_filters[1].process_audio_frame(&out0, &mut out1);
            self.one_pole_filters[2].process_audio_frame(&out1, &mut out2);
            self.one_pole_filters[3].process_audio_frame(&out2, &mut out3);
            for channel in 0..num_channels {
                let mut output = self.factors[0] * u[channel];
                output += self.factors[1] * out0[channel];
                output += self.factors[2] * out1[channel];
                output += self.factors[3] * out2[channel];
                output += self.factors[4] * out3[channel];
                out_samples[offset + channel] = output;
            }
        }
    }

    /// Process one interleaved frame through the ladder.
    pub fn process_audio_frame(&mut self, in_frame: &[f32], out_frame: &mut [f32]) {
        self.process_audio(in_frame, out_frame);
    }

    /// Process a non-interleaved multichannel buffer through the ladder.
    pub fn process_audio_planar(
        &mut self,
        in_buffers: &[&[f32]],
        num_samples: usize,
        out_buffers: &mut [&mut [f32]],
    ) {
        let num_channels = self.base.num_channels;
        let mut u = [0.0; MAX_FILTER_CHANNELS];
        let mut out0 = [0.0; MAX_FILTER_CHANNELS];
        let mut out1 = [0.0; MAX_FILTER_CHANNELS];
        let mut out2 = [0.0; MAX_FILTER_CHANNELS];
        let mut out3 = [0.0; MAX_FILTER_CHANNELS];
        for sample in 0..num_samples {
            for channel in 0..num_channels {
                let mut sigma = 0.0;
                for (filter, beta) in self.one_pole_filters.iter().zip(self.beta.iter()) {
                    sigma += filter.get_state(channel) * *beta;
                }
                let input =
                    in_buffers[channel][sample] * (1.0 + self.pass_band_gain_compensation * self.k);
                u[channel] = dsp::fast_tanh((input - self.k * sigma) * self.alpha).min(1.0);
            }
            self.one_pole_filters[0].process_audio_frame(&u[..num_channels], &mut out0);
            self.one_pole_filters[1].process_audio_frame(&out0, &mut out1);
            self.one_pole_filters[2].process_audio_frame(&out1, &mut out2);
            self.one_pole_filters[3].process_audio_frame(&out2, &mut out3);
            for channel in 0..num_channels {
                let mut output = self.factors[0] * u[channel];
                output += self.factors[1] * out0[channel];
                output += self.factors[2] * out1[channel];
                output += self.factors[3] * out2[channel];
                output += self.factors[4] * out3[channel];
                out_buffers[channel][sample] = output;
            }
        }
    }

    /// Apply the low-pass ladder transfer function to interleaved complex values.
    pub fn array_calculate_response_in_place(&self, in_out_complex_values: &mut [f32]) {
        assert!(
            self.base.filter_type == EFilter::LowPass,
            "Ladder response requires a low-pass filter"
        );
        let a0 = self.one_pole_filters[0].get_coefficient();
        let a1 = a0;
        let b1 = 2.0 * a0 - 1.0;
        for pair in in_out_complex_values.as_chunks_mut::<2>().0 {
            let z = FComplex::new(pair[0], pair[1]);
            let one_pole = (z * a0 + a1) / (z + b1);
            let series = one_pole * one_pole * one_pole * one_pole;
            let h = (series * (1.0 + self.pass_band_gain_compensation * self.k))
                / (series * self.k + 1.0);
            pair[0] = h.real;
            pair[1] = h.imag;
        }
    }
}
