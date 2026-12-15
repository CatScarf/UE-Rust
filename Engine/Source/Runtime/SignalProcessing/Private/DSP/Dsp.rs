use crate::float_array_math as math;
use std::ops::{Add, Div, Mul, Sub};
use std::sync::Mutex;

pub const SMALL_NUMBER: f32 = 1.0e-8;
pub const KINDA_SMALL_NUMBER: f32 = 1.0e-4;
pub const PI: f32 = std::f32::consts::PI;

/// Test a float against a small absolute tolerance like FMath::IsNearlyEqual.
pub fn is_nearly_equal(a: f32, b: f32) -> bool {
    (a - b).abs() <= KINDA_SMALL_NUMBER
}

/// Test a float against zero with the default relative tolerance.
pub fn is_nearly_zero(value: f32) -> bool {
    value.abs() <= SMALL_NUMBER
}

/// Linearly interpolate two values with the UE formula.
pub fn lerp(a: f32, b: f32, alpha: f32) -> f32 {
    a + alpha * (b - a)
}

/// Clamp a value into an inclusive interval.
pub fn clamp(value: f32, minimum: f32, maximum: f32) -> f32 {
    value.max(minimum).min(maximum)
}

/// Compute the range fraction used by GetMappedRangeValueUnclamped.
fn get_range_pct(minimum: f64, maximum: f64, value: f64) -> f64 {
    let divisor = maximum - minimum;
    if divisor.abs() <= 1.0e-8 {
        return if value >= maximum { 1.0 } else { 0.0 };
    }
    (value - minimum) / divisor
}

/// Map a value between two ranges without clamping the range fraction.
fn get_mapped_range_value_unclamped(input: [f64; 2], output: [f64; 2], value: f64) -> f64 {
    let pct = get_range_pct(input[0], input[1], value);
    output[0] + pct * (output[1] - output[0])
}

/// Clamp subnormal values toward zero.
pub fn underflow_clamp(value: f32) -> f32 {
    if value > -f32::MIN_POSITIVE && value < f32::MIN_POSITIVE {
        0.0
    } else {
        value
    }
}

/// Flush a subnormal result to zero to match the UE audio FTZ mode.
pub fn flush_denormal(value: f32) -> f32 {
    if value.abs() < f32::MIN_POSITIVE {
        0.0
    } else {
        value
    }
}

/// Convert a linear gain to decibels with the UE small-number floor.
pub fn convert_to_decibels(linear: f32) -> f32 {
    20.0 * linear.max(SMALL_NUMBER).log10()
}

/// Convert a linear gain to decibels with an explicit floor.
pub fn convert_to_decibels_with_floor(linear: f32, floor: f32) -> f32 {
    20.0 * linear.max(floor).log10()
}

/// Convert decibels to a linear gain.
pub fn convert_to_linear(decibels: f32) -> f32 {
    10.0f32.powf(decibels / 20.0)
}

/// Convert a MIDI velocity in 0..127 to linear gain.
pub fn get_gain_from_velocity(velocity: f32) -> f32 {
    if velocity == 0.0 {
        return 0.0;
    }
    (velocity * velocity) / (127.0 * 127.0)
}

/// Approximate sine with the UE parabolic polynomial on [-PI, PI].
pub fn fast_sin(x: f32) -> f32 {
    (4.0 * x) / PI * (1.0 - x.abs() / PI)
}

/// Refine the parabolic sine approximation with one extra polynomial step.
pub fn fast_sin2(x: f32) -> f32 {
    let x2 = fast_sin(x);
    0.225 * (x2 * x2.abs() - x2) + x2
}

/// Approximate sine with the Bhaskara I rational form.
pub fn fast_sin3(x: f32) -> f32 {
    let abs_x = x.abs();
    let numerator = 16.0 * x * (PI - abs_x);
    let denominator = 5.0 * PI * PI - 4.0 * abs_x * (PI - abs_x);
    numerator / denominator
}

/// Evaluate the UE Pade approximation of tanh.
pub fn fast_tanh(x: f32) -> f32 {
    if x < -3.0 {
        return -1.0;
    }
    if x > 3.0 {
        return 1.0;
    }
    let input_squared = x * x;
    x * (27.0 + input_squared) / (27.0 + 9.0 * input_squared)
}

/// Evaluate the UE parabolic tangent approximation.
pub fn fast_tan(x: f32) -> f32 {
    let num = x * (1.0 - x.abs() / PI);
    let shifted = x + 0.5 * PI;
    let den = shifted * (1.0 - shifted.abs() / PI);
    num / den
}

/// Convert a unipolar value to bipolar.
pub fn get_bipolar(x: f32) -> f32 {
    2.0 * x - 1.0
}

/// Convert a bipolar value to unipolar.
pub fn get_unipolar(x: f32) -> f32 {
    0.5 * x + 0.5
}

/// Convert a bipolar buffer to unipolar in place.
pub fn convert_bipolar_buffer_to_unipolar(buffer: &mut [f32]) {
    for value in buffer {
        *value = 0.5 * *value + 0.5;
    }
}

/// Return true when every sample stays below the silence threshold.
pub fn is_audio_buffer_silent(buffer: &[f32]) -> bool {
    buffer.iter().all(|sample| sample.abs() <= SMALL_NUMBER)
}

/// Convert an equal-tempered MIDI note number to frequency in hertz.
pub fn get_frequency_from_midi(midi_note: f32) -> f32 {
    440.0 * 2.0f32.powf((midi_note - 69.0) / 12.0)
}

/// Map a linear slider value onto a logarithmic frequency range.
pub fn get_log_frequency_clamped(value: f32, domain: [f64; 2], range: [f64; 2]) -> f32 {
    let value_f64 = f64::from(value);
    if value_f64 <= domain[0] {
        return range[0] as f32;
    }
    if value_f64 >= domain[1] {
        return range[1] as f32;
    }
    if value.is_nan() {
        return range[0] as f32;
    }
    let range_log = [range[0].ln().max(1.0e-8), range[1].ln().min(3.4e38)];
    let mapped = get_mapped_range_value_unclamped(domain, range_log, value_f64);
    mapped.exp() as f32
}

/// Map a frequency back onto the linear slider range.
pub fn get_linear_frequency_clamped(frequency: f32, domain: [f64; 2], range: [f64; 2]) -> f32 {
    let frequency_f64 = f64::from(frequency);
    if frequency_f64 <= range[0] {
        return domain[0] as f32;
    }
    if frequency_f64 >= range[1] {
        return domain[1] as f32;
    }
    if frequency.is_nan() {
        return domain[0] as f32;
    }
    let range_log = [range[0].ln().max(1.0e-8), range[1].ln().min(3.4e38)];
    let frequency_log = frequency_f64.ln();
    get_mapped_range_value_unclamped(range_log, domain, frequency_log) as f32
}

/// Convert a frequency to a MIDI note using 440 Hz tuning.
pub fn get_midi_from_frequency(frequency: f32) -> f32 {
    69.0 + 12.0 * (frequency / 440.0).log2()
}

/// Convert a frequency to a MIDI note with an explicit tuning frequency.
pub fn get_midi_from_frequency_with_tuning(frequency: f32, tuning_frequency: f32) -> f32 {
    if tuning_frequency <= 0.0 {
        return 0.0;
    }
    69.0 + 12.0 * (frequency / tuning_frequency).log2()
}

/// Compute the playback pitch scale between two MIDI notes.
pub fn get_pitch_scale_from_midi_note(base_midi_note: i32, target_midi_note: i32) -> f32 {
    let base_frequency = get_frequency_from_midi(clamp(base_midi_note as f32, 0.0, 127.0));
    let target_frequency = 440.0 * 2.0f32.powf((target_midi_note as f32 - 69.0) / 12.0);
    target_frequency / base_frequency
}

/// Convert a semitone offset into a frequency multiplier.
pub fn get_frequency_multiplier(pitch_semitones: f32) -> f32 {
    if pitch_semitones == 0.0 {
        return 1.0;
    }
    2.0f32.powf(pitch_semitones / 12.0)
}

/// Convert a frequency multiplier into semitones.
pub fn get_semitones(multiplier: f32) -> f32 {
    if multiplier <= 0.0 {
        return 12.0 * SMALL_NUMBER.log2();
    }
    12.0 * multiplier.log2()
}

/// Compute equal-power stereo pan gains from a bipolar pan position.
pub fn get_stereo_pan(linear_pan: f32) -> (f32, f32) {
    let left_phase = 0.5 * PI * (0.5 * (linear_pan + 1.0) + 1.0);
    let right_phase = 0.25 * PI * (linear_pan + 1.0);
    let left = clamp(fast_sin(left_phase), 0.0, 1.0);
    let right = clamp(fast_sin(right_phase), 0.0, 1.0);
    (left, right)
}

/// Encode one stereo pair into mid and side in place.
pub fn encode_mid_side(left: &mut f32, right: &mut f32) {
    let temp = *left - *right;
    *left += *right;
    *right = temp;
}

/// Encode equal-length stereo buffers into mid and side buffers.
pub fn encode_mid_side_buffers(left: &[f32], right: &[f32], mid: &mut [f32], side: &mut [f32]) {
    if left.len() != right.len() || mid.len() < left.len() || side.len() < left.len() {
        return;
    }
    let num = left.len();
    math::array_subtract(left, right, &mut side[..num]);
    math::array_sum(left, right, &mut mid[..num]);
}

/// Decode one stereo mid/side pair into left and right in place.
pub fn decode_mid_side(mid: &mut f32, side: &mut f32) {
    let temp = (*mid - *side) * 0.5;
    *mid = (*mid + *side) * 0.5;
    *side = temp;
}

/// Decode equal-length mid and side buffers into left and right buffers.
pub fn decode_mid_side_buffers(mid: &[f32], side: &[f32], left: &mut [f32], right: &mut [f32]) {
    if mid.len() != side.len() || left.len() < mid.len() || right.len() < mid.len() {
        return;
    }
    let num = mid.len();
    let average_scale = 0.5;
    math::array_weighted_sum(mid, average_scale, side, average_scale, &mut left[..num]);
    math::array_subtract(mid, side, &mut right[..num]);
    math::array_multiply_by_constant_in_place(&mut right[..num], average_scale);
}

/// Compute bandwidth in octaves from a Q value.
pub fn get_bandwidth_from_q(q: f32) -> f32 {
    let q = q.max(KINDA_SMALL_NUMBER);
    let arg = 0.5 * ((1.0 / q) + (1.0 / (q * q) + 4.0).sqrt());
    2.0 * arg.log2()
}

/// Compute Q from a bandwidth in octaves.
pub fn get_q_from_bandwidth(bandwidth: f32) -> f32 {
    let bandwidth = bandwidth.max(KINDA_SMALL_NUMBER);
    let temp = 2.0f32.powf(bandwidth);
    temp.sqrt() / (temp - 1.0)
}

/// Fit a quadratic through three samples and report its peak offset and value.
pub fn quadratic_peak_interpolation(
    values: [f32; 3],
    out_peak_location: &mut f32,
    out_peak_value: &mut f32,
) -> bool {
    let denom = values[0] - 2.0 * values[1] + values[2];
    if denom >= 0.0 {
        return false;
    }
    let tmp = values[0] - values[2];
    let location = 0.5 * tmp / denom;
    if location > 0.5 || location < -0.5 {
        return false;
    }
    *out_peak_location = location;
    *out_peak_value = values[1] - 0.25 * tmp * location;
    true
}

/// Evaluate a Lagrange polynomial through two-dimensional points.
pub fn lagrangian_interpolation(points: &[[f32; 2]], alpha: f32) -> f32 {
    let mut output = 0.0;
    for (i, point) in points.iter().enumerate() {
        let mut lagrangian = 1.0;
        for (j, other) in points.iter().enumerate() {
            if i != j {
                let mut denom = point[0] - other[0];
                if denom.abs() < SMALL_NUMBER {
                    denom = SMALL_NUMBER;
                }
                lagrangian *= (alpha - other[0]) / denom;
            }
        }
        output += lagrangian * point[1];
    }
    output
}

/// A small complex value used by the filter frequency-response routines.
#[derive(Clone, Copy, Default)]
pub(crate) struct FComplex {
    pub real: f32,
    pub imag: f32,
}

impl FComplex {
    /// Construct a complex value from its real and imaginary parts.
    pub fn new(real: f32, imag: f32) -> Self {
        Self { real, imag }
    }

    /// Construct a complex value from a real scalar.
    pub fn from_real(real: f32) -> Self {
        Self { real, imag: 0.0 }
    }

    /// Return the complex reciprocal.
    pub fn reciprocal(self) -> Self {
        let denominator = self.real * self.real + self.imag * self.imag;
        Self {
            real: self.real / denominator,
            imag: -self.imag / denominator,
        }
    }
}

impl Add for FComplex {
    type Output = Self;

    /// Add two complex values.
    fn add(self, rhs: Self) -> Self {
        Self {
            real: self.real + rhs.real,
            imag: self.imag + rhs.imag,
        }
    }
}

impl Sub for FComplex {
    type Output = Self;

    /// Subtract two complex values.
    fn sub(self, rhs: Self) -> Self {
        Self {
            real: self.real - rhs.real,
            imag: self.imag - rhs.imag,
        }
    }
}

impl Mul for FComplex {
    type Output = Self;

    /// Multiply two complex values.
    fn mul(self, rhs: Self) -> Self {
        Self {
            real: self.real * rhs.real - self.imag * rhs.imag,
            imag: self.real * rhs.imag + self.imag * rhs.real,
        }
    }
}

impl Div for FComplex {
    type Output = Self;

    /// Divide two complex values.
    fn div(self, rhs: Self) -> Self {
        let denominator = rhs.real * rhs.real + rhs.imag * rhs.imag;
        Self {
            real: (self.real * rhs.real + self.imag * rhs.imag) / denominator,
            imag: (self.imag * rhs.real - self.real * rhs.imag) / denominator,
        }
    }
}

impl Add<f32> for FComplex {
    type Output = Self;

    /// Add a real scalar to a complex value.
    fn add(self, rhs: f32) -> Self {
        Self {
            real: self.real + rhs,
            imag: self.imag,
        }
    }
}

impl Sub<f32> for FComplex {
    type Output = Self;

    /// Subtract a real scalar from a complex value.
    fn sub(self, rhs: f32) -> Self {
        Self {
            real: self.real - rhs,
            imag: self.imag,
        }
    }
}

impl Mul<f32> for FComplex {
    type Output = Self;

    /// Multiply a complex value by a real scalar.
    fn mul(self, rhs: f32) -> Self {
        Self {
            real: self.real * rhs,
            imag: self.imag * rhs,
        }
    }
}

/// Generate a sine tone by advancing a two-dimensional unit-circle rotation.
pub struct FSinOsc2DRotation {
    quad_dx: f32,
    quad_dy: f32,
    last_phase_per_sample: f32,
    last_phase: f32,
}

impl FSinOsc2DRotation {
    /// Create a generator starting at the requested phase in radians.
    pub fn new(starting_phase_radians: f32) -> Self {
        Self {
            quad_dx: 0.0,
            quad_dy: 0.0,
            last_phase_per_sample: -1.0,
            last_phase: starting_phase_radians,
        }
    }

    /// Fill a buffer with a sine tone while preserving phase across calls.
    pub fn generate_buffer(
        &mut self,
        sample_rate: f32,
        clamped_frequency: f32,
        buffer: &mut [f32],
    ) {
        let phase_per_sample = (clamped_frequency * (2.0 * PI)) / sample_rate;
        if self.last_phase_per_sample != phase_per_sample {
            self.quad_dx = (phase_per_sample * 4.0).cos();
            self.quad_dy = (phase_per_sample * 4.0).sin();
            self.last_phase_per_sample = phase_per_sample;
        }
        let mut remaining = buffer.len();
        let mut write_index = 0;
        while remaining > 0 {
            let phases = [
                self.last_phase,
                self.last_phase + phase_per_sample,
                self.last_phase + 2.0 * phase_per_sample,
                self.last_phase + 3.0 * phase_per_sample,
            ];
            let mut x: [f32; 4] = phases.map(f32::cos);
            let mut y: [f32; 4] = phases.map(f32::sin);
            let local_dx = self.quad_dx;
            let local_dy = self.quad_dy;
            let block_sample_count = remaining.min(480);
            let block4 = block_sample_count >> 2;
            for _ in 0..block4 {
                buffer[write_index..write_index + 4].copy_from_slice(&y);
                let new_x = [0, 1, 2, 3].map(|lane| local_dx * x[lane] - local_dy * y[lane]);
                let new_y = [0, 1, 2, 3].map(|lane| local_dy * x[lane] + local_dx * y[lane]);
                x = new_x;
                y = new_y;
                write_index += 4;
            }
            let remn = block_sample_count & 3;
            buffer[write_index..write_index + remn].copy_from_slice(&y[..remn]);
            let mut phase_in_radians =
                self.last_phase + block_sample_count as f32 * phase_per_sample;
            phase_in_radians -= (phase_in_radians / (2.0 * PI)).floor() * (2.0 * PI);
            self.last_phase = phase_in_radians;
            remaining -= block_sample_count;
            write_index += block_sample_count;
        }
    }
}

/// Exponentially smooth a value toward a target over successive updates.
pub struct FExponentialEase {
    current_value: f32,
    threshold: f32,
    target_value: f32,
    ease_factor: f32,
    one_minus_ease: f32,
    ease_times_target: f32,
}

impl FExponentialEase {
    /// Create an ease with the UE default initial value, factor and threshold.
    pub fn new(init_value: f32, ease_factor: f32, threshold: f32) -> Self {
        Self {
            current_value: init_value,
            threshold,
            target_value: init_value,
            ease_factor,
            one_minus_ease: 1.0 - ease_factor,
            ease_times_target: ease_factor * init_value,
        }
    }

    /// Reset the current and target value with a new ease factor.
    pub fn init(&mut self, init_value: f32, ease_factor: f32) {
        self.current_value = init_value;
        self.target_value = init_value;
        self.ease_factor = ease_factor;
        self.one_minus_ease = 1.0 - ease_factor;
        self.ease_times_target = self.target_value * ease_factor;
    }

    /// Return true once the current value is close enough to the target.
    pub fn is_done(&self) -> bool {
        (self.target_value - self.current_value).abs() < self.threshold
    }

    /// Advance the ease by one tick and return the new current value.
    pub fn get_next_value(&mut self) -> f32 {
        if self.is_done() {
            return self.current_value;
        }
        self.current_value = self.one_minus_ease * self.current_value + self.ease_times_target;
        self.current_value
    }

    /// Advance the ease by multiple ticks and return the new current value.
    pub fn get_next_value_ticks(&mut self, mut ticks: u32) -> f32 {
        while ticks > 0 && !self.is_done() {
            self.current_value = self.one_minus_ease * self.current_value + self.ease_times_target;
            ticks -= 1;
        }
        self.current_value
    }

    /// Return the current value without advancing.
    pub fn peek_current_value(&self) -> f32 {
        self.current_value
    }

    /// Change the exponential factor without changing the target.
    pub fn set_ease_factor(&mut self, ease_factor: f32) {
        self.ease_factor = ease_factor;
        self.one_minus_ease = 1.0 - ease_factor;
    }

    /// Set a new target value and optionally snap the current value to it.
    pub fn set_value(&mut self, value: f32, is_init: bool) {
        self.target_value = value;
        self.ease_times_target = self.ease_factor * self.target_value;
        if is_init {
            self.current_value = self.target_value;
        }
    }

    /// Compute the ease factor for a given time constant and sample rate.
    pub fn get_factor_for_tau(tau: f32, sample_rate: f32) -> f32 {
        1.0 - (-1.0 / (tau * sample_rate)).exp()
    }
}

/// Linearly interpolate a value over a fixed number of ticks.
pub struct FLinearEase {
    start_value: f32,
    current_value: f32,
    delta_value: f32,
    sample_rate: f32,
    duration_ticks: i32,
    current_tick: i32,
    is_init: bool,
}

impl Default for FLinearEase {
    /// Create a linear ease with the UE default sample rate and idle state.
    fn default() -> Self {
        Self {
            start_value: 0.0,
            current_value: 0.0,
            delta_value: 0.0,
            sample_rate: 44100.0,
            duration_ticks: 0,
            current_tick: 0,
            is_init: true,
        }
    }
}

impl FLinearEase {
    /// Create an idle linear ease.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return true once the duration has elapsed.
    pub fn is_done(&self) -> bool {
        self.current_tick >= self.duration_ticks
    }

    /// Set the sample rate and mark the next assignment as initial.
    pub fn init(&mut self, sample_rate: f32) {
        self.sample_rate = sample_rate;
        self.is_init = true;
    }

    /// Reset to the start value and schedule an interpolation to the end value.
    pub fn set_value_range(&mut self, start: f32, end: f32, time_sec: f32) {
        self.start_value = start;
        self.current_value = start;
        self.set_value(end, time_sec);
    }

    /// Advance one tick and return the interpolated value.
    pub fn get_next_value(&mut self) -> f32 {
        if self.is_done() {
            return self.current_value;
        }
        self.current_value = self.delta_value * self.current_tick as f32
            / self.duration_ticks as f32
            + self.start_value;
        self.current_tick += 1;
        self.current_value
    }

    /// Jump ahead multiple ticks and return the interpolated value.
    pub fn get_next_value_ticks(&mut self, ticks: i32) -> f32 {
        if self.is_done() {
            return self.current_value;
        }
        self.current_tick = (self.current_tick + ticks).min(self.duration_ticks);
        self.current_value = self.delta_value * self.current_tick as f32
            / self.duration_ticks as f32
            + self.start_value;
        self.current_value
    }

    /// Return the current value without advancing.
    pub fn peek_current_value(&self) -> f32 {
        self.current_value
    }

    /// Redirect the current interpolation toward a new value.
    pub fn set_value_interrupt(&mut self, value: f32) {
        if self.is_done() {
            self.current_value = value;
        } else {
            self.duration_ticks -= self.current_tick;
            self.current_tick = 0;
            self.delta_value = value - self.current_value;
            self.start_value = self.current_value;
        }
    }

    /// Set a new target value and optional duration in seconds.
    pub fn set_value(&mut self, value: f32, time_sec: f32) {
        if self.is_init {
            self.is_init = false;
            self.duration_ticks = 0;
        } else {
            self.duration_ticks = (self.sample_rate * time_sec) as i32;
        }
        self.current_tick = 0;
        if self.duration_ticks == 0 {
            self.current_value = value;
        } else {
            self.delta_value = value - self.current_value;
            self.start_value = self.current_value;
        }
    }
}

struct TParamsState<T> {
    changed: bool,
    current: T,
}

/// Share one parameter value between threads and report changes on read.
pub struct TParams<T: Copy> {
    state: Mutex<TParamsState<T>>,
}

impl<T: Copy> TParams<T> {
    /// Create a parameter holder initialized with a value.
    pub fn new(initial: T) -> Self {
        Self {
            state: Mutex::new(TParamsState {
                changed: false,
                current: initial,
            }),
        }
    }

    /// Store a new parameter value and mark it changed.
    pub fn set_params(&self, params: T) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.changed = true;
        state.current = params;
    }

    /// Copy the parameters out when they changed since the previous read.
    pub fn get_params(&self, out_params: &mut T) -> bool {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if state.changed {
            state.changed = false;
            *out_params = state.current;
            return true;
        }
        false
    }

    /// Copy the current parameters without consuming the changed flag.
    pub fn copy_params(&self, out_params: &mut T) {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        *out_params = state.current;
    }
}

impl<T: Copy + Default> Default for TParams<T> {
    /// Create a parameter holder with the default value.
    fn default() -> Self {
        Self::new(T::default())
    }
}
