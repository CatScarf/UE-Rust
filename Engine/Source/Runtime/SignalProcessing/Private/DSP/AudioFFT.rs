use crate::dsp;
use crate::fft_algorithm::EFFTScaling;
use crate::float_array_math;

/// Spectrum representations derived from FFT frequency-domain data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ESpectrumType {
    MagnitudeSpectrum,
    PowerSpectrum,
}

/// Supported analysis window shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EWindowType {
    None,
    Hamming,
    Hann,
    Blackman,
}

/// Fill a window buffer with ones.
pub fn generate_rectangular_window(
    window_buffer: &mut [f32],
    num_frames: usize,
    num_channels: usize,
) {
    let num_samples = num_frames * num_channels;
    assert!(
        window_buffer.len() >= num_samples,
        "Window buffer is too short"
    );
    window_buffer[..num_samples].fill(1.0);
}

/// Fill a window buffer with a Hamming window.
pub fn generate_hamming_window(
    window_buffer: &mut [f32],
    num_frames: usize,
    num_channels: usize,
    is_periodic: bool,
) {
    let num_samples = num_frames * num_channels;
    assert!(
        window_buffer.len() >= num_samples,
        "Window buffer is too short"
    );
    let n = if is_periodic {
        num_frames as f32
    } else {
        num_frames as f32 - 1.0
    };
    let phase_delta = 2.0 * dsp::PI / n;
    let mut phase = 0.0f32;
    for frame_index in 0..num_frames {
        let value = 0.54 - 0.46 * phase.cos();
        phase += phase_delta;
        for channel_index in 0..num_channels {
            window_buffer[frame_index * num_channels + channel_index] = value;
        }
    }
}

/// Fill a window buffer with a Hann window.
pub fn generate_hann_window(
    window_buffer: &mut [f32],
    num_frames: usize,
    num_channels: usize,
    is_periodic: bool,
) {
    let num_samples = num_frames * num_channels;
    assert!(
        window_buffer.len() >= num_samples,
        "Window buffer is too short"
    );
    let n = if is_periodic {
        num_frames as f32
    } else {
        num_frames as f32 - 1.0
    };
    let phase_delta = 2.0 * dsp::PI / n;
    let mut phase = 0.0f32;
    for frame_index in 0..num_frames {
        let value = 0.5 * (1.0 - phase.cos());
        phase += phase_delta;
        for channel_index in 0..num_channels {
            window_buffer[frame_index * num_channels + channel_index] = value;
        }
    }
}

/// Fill a window buffer with a Blackman window.
pub fn generate_blackman_window(
    window_buffer: &mut [f32],
    num_frames: usize,
    num_channels: usize,
    is_periodic: bool,
) {
    let num_samples = num_frames * num_channels;
    assert!(
        window_buffer.len() >= num_samples,
        "Window buffer is too short"
    );
    let n = if is_periodic {
        num_frames as i32
    } else {
        num_frames as i32 - 1
    };
    let midpoint = if n % 2 != 0 { (n + 1) / 2 } else { n / 2 };
    let phase_delta = 2.0 * dsp::PI / (n - 1) as f32;
    let mut phase = 0.0f32;
    let first_half_end = midpoint.min(num_frames as i32 - 1);
    for frame_index in 0..=first_half_end {
        if frame_index < 0 || frame_index as usize >= num_frames {
            break;
        }
        let value = 0.42 - 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos();
        phase += phase_delta;
        for channel_index in 0..num_channels {
            window_buffer[frame_index as usize * num_channels + channel_index] = value;
        }
    }
    let midpoint_usize = midpoint as usize;
    for frame_index in midpoint_usize + 1..num_frames {
        let source_index =
            midpoint_usize as isize - (frame_index as isize - midpoint_usize as isize);
        let source_index = if source_index < 0 {
            0
        } else {
            source_index as usize
        };
        let value = window_buffer[source_index];
        for channel_index in 0..num_channels {
            window_buffer[frame_index * num_channels + channel_index] = value;
        }
    }
}

/// Generate one of the supported analysis windows.
pub fn generate_window(
    in_out_window_buffer: &mut [f32],
    window_type: EWindowType,
    num_frames: usize,
    num_channels: usize,
    is_periodic: bool,
) {
    match window_type {
        EWindowType::None => {
            generate_rectangular_window(in_out_window_buffer, num_frames, num_channels);
        }
        EWindowType::Hamming => {
            generate_hamming_window(in_out_window_buffer, num_frames, num_channels, is_periodic);
        }
        EWindowType::Hann => {
            generate_hann_window(in_out_window_buffer, num_frames, num_channels, is_periodic);
        }
        EWindowType::Blackman => {
            generate_blackman_window(in_out_window_buffer, num_frames, num_channels, is_periodic);
        }
    }
}

/// Return the hop size in samples needed for constant overlap-add.
pub fn get_cola_hop_size_for_window(window_type: EWindowType, window_length: u32) -> u32 {
    match window_type {
        EWindowType::Hann | EWindowType::Hamming => (0.5f32 * window_length as f32).floor() as u32,
        EWindowType::Blackman => (0.339f32 * window_length as f32).floor() as u32,
        EWindowType::None => window_length,
    }
}

/// A generated window that can be applied to interleaved buffers.
pub struct FWindow {
    window_type: EWindowType,
    window_buffer: Vec<f32>,
    num_samples: usize,
}

impl FWindow {
    /// Allocate and generate a window for the requested frame and channel counts.
    pub fn new(
        window_type: EWindowType,
        num_frames: usize,
        num_channels: usize,
        is_periodic: bool,
    ) -> Self {
        let num_samples = num_frames * num_channels;
        assert!(
            num_samples.is_multiple_of(4),
            "Window length must be a multiple of four"
        );
        let mut window = Self {
            window_type,
            window_buffer: Vec::new(),
            num_samples,
        };
        window.generate(num_frames, num_channels, is_periodic);
        window
    }

    /// Apply the window to an interleaved buffer of matching size.
    pub fn apply_to_buffer(&mut self, in_buffer: &mut [f32]) {
        if self.window_type == EWindowType::None {
            return;
        }
        assert!(
            in_buffer.len() >= self.num_samples,
            "Windowed buffer is too short"
        );
        float_array_math::array_multiply_in_place(
            &mut in_buffer[..self.num_samples],
            &self.window_buffer[..self.num_samples],
        );
    }

    /// Return the window shape.
    pub fn get_window_type(&self) -> EWindowType {
        self.window_type
    }

    /// Fill the internal window buffer for the requested shape.
    fn generate(&mut self, num_frames: usize, num_channels: usize, is_periodic: bool) {
        if self.window_type == EWindowType::None {
            return;
        }
        self.window_buffer = vec![0.0; self.num_samples];
        match self.window_type {
            EWindowType::Hann => {
                generate_hann_window(
                    &mut self.window_buffer,
                    num_frames,
                    num_channels,
                    is_periodic,
                );
            }
            EWindowType::Hamming => {
                generate_hamming_window(
                    &mut self.window_buffer,
                    num_frames,
                    num_channels,
                    is_periodic,
                );
            }
            EWindowType::Blackman => {
                generate_blackman_window(
                    &mut self.window_buffer,
                    num_frames,
                    num_channels,
                    is_periodic,
                );
            }
            EWindowType::None => {}
        }
    }
}

/// Return the ceiling of the base-two logarithm.
pub fn ceil_log2(in_num: i32) -> i32 {
    const MAX_VALUE: i32 = 0x4000_0000;
    let mut result = 0;
    let mut value = 1;
    while value < in_num && value < MAX_VALUE {
        result += 1;
        value = 1 << result;
    }
    result
}

/// Return the exponent relating one scaling convention to another.
fn get_scaling_exponent(scaling: EFFTScaling) -> f32 {
    match scaling {
        EFFTScaling::None => 0.0,
        EFFTScaling::MultipliedByFFTSize => 1.0,
        EFFTScaling::MultipliedBySqrtFFTSize => 0.5,
        EFFTScaling::DividedByFFTSize => -1.0,
        EFFTScaling::DividedBySqrtFFTSize => -0.5,
    }
}

/// Return the scale factor that converts a power spectrum between conventions.
pub fn get_power_spectrum_scaling(
    fft_size: i32,
    current_scaling: EFFTScaling,
    target_scaling: EFFTScaling,
) -> f32 {
    if fft_size <= 0 {
        return 1.0;
    }
    let exponent_diff =
        get_scaling_exponent(target_scaling) - get_scaling_exponent(current_scaling);
    (fft_size as f32).powf(exponent_diff * 2.0)
}

/// Rescale a power spectrum in place between FFT scaling conventions.
pub fn scale_power_spectrum_in_place(
    fft_size: i32,
    current_scaling: EFFTScaling,
    target_scaling: EFFTScaling,
    in_power_spectrum: &mut [f32],
) {
    if current_scaling != target_scaling {
        let scaling = get_power_spectrum_scaling(fft_size, current_scaling, target_scaling);
        float_array_math::array_multiply_by_constant_in_place(in_power_spectrum, scaling);
    }
}
