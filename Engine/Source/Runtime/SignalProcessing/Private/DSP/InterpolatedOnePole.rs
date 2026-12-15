use crate::dsp::{self, FComplex};

/// A one-pole low-pass filter with coefficient interpolation between frequency changes.
pub struct FInterpolatedLPF {
    cutoff_frequency: f32,
    b1_curr: f32,
    b1_delta: f32,
    b1_target: f32,
    z1: Vec<f32>,
    curr_interp_length: i32,
    sample_rate: f32,
    num_channels: usize,
    is_first_frequency_change: bool,
}

impl Default for FInterpolatedLPF {
    /// Create a reset interpolated low-pass filter.
    fn default() -> Self {
        let mut filter = Self {
            cutoff_frequency: -1.0,
            b1_curr: 0.0,
            b1_delta: 0.0,
            b1_target: 0.0,
            z1: Vec::new(),
            curr_interp_length: 0,
            sample_rate: 0.0,
            num_channels: 1,
            is_first_frequency_change: true,
        };
        filter.reset();
        filter
    }
}

impl FInterpolatedLPF {
    /// Create a reset interpolated low-pass filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the current cutoff frequency.
    pub fn get_cutoff_frequency(&self) -> f32 {
        self.cutoff_frequency
    }

    /// Initialize the filter for a sample rate and channel count.
    pub fn init(&mut self, sample_rate: f32, num_channels: usize) {
        assert!(num_channels > 0, "Interpolated LPF requires channels");
        self.sample_rate = sample_rate;
        self.num_channels = num_channels;
        self.cutoff_frequency = -1.0;
        self.z1 = vec![0.0; num_channels];
        self.reset();
    }

    /// Start interpolating the coefficient toward a new target frequency.
    pub fn start_frequency_interpolation(&mut self, target_frequency: f32, interp_length: i32) {
        self.curr_interp_length = interp_length;
        if self.is_first_frequency_change {
            self.curr_interp_length = 0;
            self.is_first_frequency_change = false;
        }
        if !dsp::is_nearly_equal(target_frequency, self.cutoff_frequency) {
            self.cutoff_frequency = target_frequency;
            let normalized_freq = dsp::clamp(
                2.0 * self.get_cutoff_frequency() / self.sample_rate,
                0.0,
                1.0,
            );
            self.b1_target = (-dsp::PI * normalized_freq).exp();
            self.b1_delta = if self.curr_interp_length > 1 {
                (self.b1_target - self.b1_curr) / self.curr_interp_length as f32
            } else {
                0.0
            };
        }
        if self.curr_interp_length <= 1 {
            self.stop_frequency_interpolation();
        }
    }

    /// Snap the interpolated coefficient to its target and stop interpolation.
    pub fn stop_frequency_interpolation(&mut self) {
        self.b1_delta = 0.0;
        self.b1_curr = self.b1_target;
    }

    /// Process one interleaved frame.
    pub fn process_audio_frame(&mut self, input_frame: &[f32], output_frame: &mut [f32]) {
        self.b1_curr += self.b1_delta;
        for channel in 0..self.num_channels {
            let input = input_frame[channel];
            let output = input + self.b1_curr * (self.z1[channel] - input);
            self.z1[channel] = output;
            output_frame[channel] = output;
        }
    }

    /// Process an interleaved buffer with per-frame coefficient interpolation.
    pub fn process_audio_buffer(
        &mut self,
        input_buffer: &[f32],
        output_buffer: &mut [f32],
        num_samples: usize,
    ) {
        for sample_index in 0..num_samples {
            let channel_index = sample_index % self.num_channels;
            if channel_index == 0 {
                self.b1_curr += self.b1_delta;
            }
            let input = input_buffer[sample_index];
            let output = input + self.b1_curr * (self.z1[channel_index] - input);
            self.z1[channel_index] = output;
            output_buffer[sample_index] = output;
        }
    }

    /// Process an interleaved buffer in place.
    pub fn process_buffer_in_place(&mut self, in_out_buffer: &mut [f32], num_samples: usize) {
        for (sample_index, item) in in_out_buffer[..num_samples].iter_mut().enumerate() {
            let channel_index = sample_index % self.num_channels;
            if channel_index == 0 {
                self.b1_curr += self.b1_delta;
            }
            let input = *item;
            let output = input + self.b1_curr * (self.z1[channel_index] - input);
            self.z1[channel_index] = output;
            *item = output;
        }
    }

    /// Reset coefficients, interpolation state and delay memory.
    pub fn reset(&mut self) {
        self.b1_curr = 0.0;
        self.b1_delta = 0.0;
        self.b1_target = self.b1_curr;
        self.curr_interp_length = 0;
        self.clear_memory();
        self.is_first_frequency_change = true;
    }

    /// Clear the per-channel delay memory without changing coefficients.
    pub fn clear_memory(&mut self) {
        self.z1.fill(0.0);
    }

    /// Apply the one-pole transfer function to interleaved complex values.
    pub fn array_calculate_response_in_place(&self, in_out_complex_values: &mut [f32]) {
        let b1 = self.b1_curr;
        let a0 = 1.0 - self.b1_curr;
        for pair in in_out_complex_values.as_chunks_mut::<2>().0 {
            let z = FComplex::new(pair[0], pair[1]);
            let lpf = (z.reciprocal() * -b1 + 1.0).reciprocal() * a0;
            pair[0] = lpf.real;
            pair[1] = lpf.imag;
        }
    }
}

impl FInterpolatedLPF {
    /// Return the channel count.
    pub(crate) fn block_iir_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Return whether the filter coefficient is non-interpolating.
    pub(crate) fn block_iir_is_enabled(&self) -> bool {
        self.b1_delta == 0.0
    }

    /// Return the current low-pass coefficient.
    pub(crate) fn block_iir_b1_curr(&self) -> f32 {
        self.b1_curr
    }

    /// Return one channel's low-pass delay state.
    pub(crate) fn block_iir_get_z1(&self, channel: usize) -> Option<f32> {
        self.z1.get(channel).copied()
    }

    /// Replace one channel's low-pass delay state.
    pub(crate) fn block_iir_set_z1(&mut self, channel: usize, value: f32) {
        if let Some(slot) = self.z1.get_mut(channel) {
            *slot = value;
        }
    }

    /// Process a strided channel slice using the one-pole low-pass formula.
    pub(crate) fn block_iir_process_unoptimized(
        &mut self,
        channel: usize,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        let mut z1 = self.block_iir_get_z1(channel).unwrap_or(0.0);
        let stride = stride.max(1) as usize;
        for frame in 0..num_frames.max(0) as usize {
            let index = frame * stride;
            let input = in_samples.get(index).copied().unwrap_or(0.0);
            let output = input + self.b1_curr * (z1 - input);
            z1 = output;
            if let Some(slot) = out_samples.get_mut(index) {
                *slot = output;
            }
        }
        self.block_iir_set_z1(channel, z1);
    }
}

impl FInterpolatedHPF {
    /// Return the channel count.
    pub(crate) fn block_iir_num_channels(&self) -> usize {
        self.num_channels
    }

    /// Return whether the filter coefficient is non-interpolating.
    pub(crate) fn block_iir_is_enabled(&self) -> bool {
        self.a0_delta == 0.0
    }

    /// Return the current high-pass coefficient.
    pub(crate) fn block_iir_a0_curr(&self) -> f32 {
        self.a0_curr
    }

    /// Return one channel's high-pass delay state.
    pub(crate) fn block_iir_get_z1(&self, channel: usize) -> Option<f32> {
        self.z1.get(channel).copied()
    }

    /// Replace one channel's high-pass delay state.
    pub(crate) fn block_iir_set_z1(&mut self, channel: usize, value: f32) {
        if let Some(slot) = self.z1.get_mut(channel) {
            *slot = value;
        }
    }

    /// Process a strided channel slice using the one-pole high-pass formula.
    pub(crate) fn block_iir_process_unoptimized(
        &mut self,
        channel: usize,
        in_samples: &[f32],
        out_samples: &mut [f32],
        num_frames: i32,
        stride: i32,
    ) {
        let mut z1 = self.block_iir_get_z1(channel).unwrap_or(0.0);
        let stride = stride.max(1) as usize;
        for frame in 0..num_frames.max(0) as usize {
            let index = frame * stride;
            let input = in_samples.get(index).copied().unwrap_or(0.0);
            let v = (input - z1) * self.a0_curr;
            let low_pass = v + z1;
            z1 = v + low_pass;
            if let Some(slot) = out_samples.get_mut(index) {
                *slot = input - low_pass;
            }
        }
        self.block_iir_set_z1(channel, z1);
    }
}

/// A one-pole high-pass filter with coefficient interpolation between frequency changes.
pub struct FInterpolatedHPF {
    cutoff_frequency: f32,
    a0_curr: f32,
    a0_delta: f32,
    a0_target: f32,
    z1: Vec<f32>,
    curr_interp_length: i32,
    sample_rate: f32,
    nyquist_limit: f32,
    num_channels: usize,
    is_first_frequency_change: bool,
}

impl Default for FInterpolatedHPF {
    /// Create a reset interpolated high-pass filter.
    fn default() -> Self {
        let mut filter = Self {
            cutoff_frequency: -1.0,
            a0_curr: 0.0,
            a0_delta: 0.0,
            a0_target: 0.0,
            z1: Vec::new(),
            curr_interp_length: 0,
            sample_rate: 0.0,
            nyquist_limit: 0.0,
            num_channels: 1,
            is_first_frequency_change: true,
        };
        filter.reset();
        filter
    }
}

impl FInterpolatedHPF {
    /// Create a reset interpolated high-pass filter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return the current cutoff frequency.
    pub fn get_cutoff_frequency(&self) -> f32 {
        self.cutoff_frequency
    }

    /// Initialize the filter for a sample rate and channel count.
    pub fn init(&mut self, sample_rate: f32, num_channels: usize) {
        assert!(num_channels > 0, "Interpolated HPF requires channels");
        self.sample_rate = sample_rate;
        self.nyquist_limit = 0.5 * sample_rate - 1.0;
        self.num_channels = num_channels;
        self.cutoff_frequency = -1.0;
        self.z1 = vec![0.0; num_channels];
        self.reset();
    }

    /// Start interpolating the coefficient toward a new target frequency.
    pub fn start_frequency_interpolation(&mut self, target_frequency: f32, interp_length: i32) {
        self.curr_interp_length = interp_length;
        if self.is_first_frequency_change {
            self.curr_interp_length = 0;
            self.is_first_frequency_change = false;
        }
        if !dsp::is_nearly_equal(target_frequency, self.cutoff_frequency) {
            self.cutoff_frequency = dsp::clamp(target_frequency, 0.0, self.nyquist_limit);
            let g = dsp::fast_tan(dsp::PI * self.get_cutoff_frequency() / self.sample_rate);
            self.a0_target = g / (1.0 + g);
            self.a0_delta = if self.curr_interp_length > 1 {
                (self.a0_target - self.a0_curr) / self.curr_interp_length as f32
            } else {
                0.0
            };
        }
        if self.curr_interp_length <= 1 {
            self.stop_frequency_interpolation();
        }
    }

    /// Snap the interpolated coefficient to its target and stop interpolation.
    pub fn stop_frequency_interpolation(&mut self) {
        self.a0_delta = 0.0;
        self.a0_curr = self.a0_target;
    }

    /// Process one interleaved frame.
    pub fn process_audio_frame(&mut self, input_frame: &[f32], output_frame: &mut [f32]) {
        self.a0_curr += self.a0_delta;
        for channel in 0..self.num_channels {
            let input = input_frame[channel];
            let vn = (input - self.z1[channel]) * self.a0_curr;
            let lpf = vn + self.z1[channel];
            self.z1[channel] = vn + lpf;
            output_frame[channel] = input - lpf;
        }
    }

    /// Process an interleaved buffer with per-frame coefficient interpolation.
    pub fn process_audio_buffer(
        &mut self,
        input_buffer: &[f32],
        output_buffer: &mut [f32],
        num_samples: usize,
    ) {
        for sample_index in 0..num_samples {
            let channel_index = sample_index % self.num_channels;
            if channel_index == 0 {
                self.a0_curr += self.a0_delta;
            }
            let input = input_buffer[sample_index];
            let vn = (input - self.z1[channel_index]) * self.a0_curr;
            let lpf = vn + self.z1[channel_index];
            self.z1[channel_index] = vn + lpf;
            output_buffer[sample_index] = input - lpf;
        }
    }

    /// Process an interleaved buffer in place.
    pub fn process_buffer_in_place(&mut self, in_out_buffer: &mut [f32], num_samples: usize) {
        if num_samples == 0 || self.num_channels == 0 {
            return;
        }
        for (sample_index, item) in in_out_buffer[..num_samples].iter_mut().enumerate() {
            let channel_index = sample_index % self.num_channels;
            if channel_index == 0 {
                self.a0_curr += self.a0_delta;
            }
            let input = *item;
            let vn = (input - self.z1[channel_index]) * self.a0_curr;
            let lpf = vn + self.z1[channel_index];
            self.z1[channel_index] = vn + lpf;
            *item = input - lpf;
        }
    }

    /// Reset coefficients, interpolation state and delay memory.
    pub fn reset(&mut self) {
        self.a0_curr = 0.0;
        self.a0_delta = 0.0;
        self.curr_interp_length = 0;
        self.clear_memory();
        self.is_first_frequency_change = true;
    }

    /// Clear the per-channel delay memory without changing coefficients.
    pub fn clear_memory(&mut self) {
        self.z1.fill(0.0);
    }

    /// Apply the one-pole high-pass transfer function to interleaved complex values.
    pub fn array_calculate_response_in_place(&self, in_out_complex_values: &mut [f32]) {
        let a0 = self.a0_curr;
        let a1 = self.a0_curr;
        let b1 = 2.0 * a0 - 1.0;
        for pair in in_out_complex_values.as_chunks_mut::<2>().0 {
            let z = FComplex::new(pair[0], pair[1]);
            let lpf = (z * a0 + a1) / (z + b1);
            let hpf = FComplex::from_real(1.0) - lpf;
            pair[0] = hpf.real;
            pair[1] = hpf.imag;
        }
    }
}
