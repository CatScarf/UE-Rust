use crate::dsp;
use crate::fft_algorithm::{FFFTFactory, IFFTAlgorithm};
use crate::spectral_pitch_shifter_internal as sh;
use crate::stft_processor::FSTFTProcessor;

const MAX_PITCH_SHIFT_SEMITONES: f32 = 48.0;
const MIN_SPEED_FACTOR: f32 = 0.01;
const MAX_SPEED_FACTOR: f32 = 100.0;
const FORMANT_ENVELOPE_FLOOR_RATIO: f32 = 1.0e-6;
const MAX_FORMANT_ENERGY_GAIN: f32 = 100.0;
const MIN_FORMANT_BASE_HZ: f32 = 50.0;
const NOISE_FLOOR_ENERGY: f32 = 1.0e-10;
const SILENCE_FRAME_THRESHOLD: i32 = 8;
const PREDICTION_NOISE_FLOOR: f32 = 1.0e-10;

/// Formant preservation mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EFormantMode {
    #[default]
    Off,
    Smoothed,
}

/// Settings for the spectral pitch shifter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FSettings {
    pub sample_rate: f32,
    pub num_channels: i32,
    pub window_size: i32,
    pub zero_pad_factor: i32,
    pub overlap_factor: i32,
}

impl Default for FSettings {
    /// Create the engine default spectral pitch shifter settings.
    fn default() -> Self {
        Self {
            sample_rate: 48000.0,
            num_channels: 2,
            window_size: 2048,
            zero_pad_factor: 4,
            overlap_factor: 4,
        }
    }
}

/// Consumed and produced frame counts from one process call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FProcessResult {
    pub num_input_frames_consumed: i32,
    pub num_output_frames_produced: i32,
}

#[derive(Clone, Debug, Default)]
struct FChannelState {
    prev_input_spectrum: Vec<f32>,
    prev_output_spectrum: Vec<f32>,
    new_output_spectrum: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Default)]
struct FBinPrediction {
    input_bin: f32,
    energy: f32,
    input_r: f32,
    input_i: f32,
}

/// Hybrid phase-vocoder pitch shifter built on the STFT processor.
pub struct FSpectralPitchShifter {
    stft: FSTFTProcessor,
    settings: FSettings,
    hop_size: i32,
    num_bins: i32,
    long_vertical_step: i32,
    tonality_limit_freq_norm: f32,
    pitch_shift_semitones: f32,
    pitch_factor: f32,
    speed_factor: f32,
    formant_mode: EFormantMode,
    formant_base_hz: f32,
    formant_envelope: Vec<f32>,
    formant_envelope_floor: f32,
    fundamental_estimate_weighted: f32,
    fundamental_estimate_weight: f32,
    channel_states: Vec<FChannelState>,
    bin_predictions: Vec<FBinPrediction>,
    input_hop_accumulator: f64,
    last_input_advance: i32,
    prev_input_rotations_variable: Vec<f32>,
    silence_frame_count: i32,
    centre_time_rotations: Vec<f32>,
    prev_output_rotations: Vec<f32>,
}

impl FSpectralPitchShifter {
    /// Create a pitch shifter with an optional injected FFT backend.
    pub fn with_fft(in_settings: FSettings, fft_algorithm: Option<Box<dyn IFFTAlgorithm>>) -> Self {
        assert!(
            in_settings.window_size > 0 && (in_settings.window_size as u32).is_power_of_two(),
            "Window size must be a power of two"
        );
        assert!(
            in_settings.zero_pad_factor >= 1
                && (in_settings.zero_pad_factor as u32).is_power_of_two(),
            "Zero pad factor must be a power of two"
        );
        assert!(
            in_settings.num_channels > 0,
            "Channel count must be positive"
        );
        assert!(
            in_settings.sample_rate > 0.0,
            "Sample rate must be positive"
        );
        let mut settings = in_settings;
        settings.overlap_factor = settings.overlap_factor.max(4);
        assert!(
            settings.overlap_factor <= settings.window_size,
            "Overlap factor exceeds window size"
        );
        let fft_size = settings.window_size * settings.zero_pad_factor;
        let hop_size = settings.window_size / settings.overlap_factor;
        let num_bins = fft_size / 2;
        let long_vertical_step = sh::get_long_vertical_step(fft_size, hop_size);
        let mut stft = FSTFTProcessor::new();
        stft.initialize_with_fft(
            settings.window_size,
            fft_size,
            hop_size,
            settings.num_channels,
            fft_algorithm,
        );
        let mut shifter = Self {
            stft,
            settings,
            hop_size,
            num_bins,
            long_vertical_step,
            tonality_limit_freq_norm: 0.4,
            pitch_shift_semitones: 0.0,
            pitch_factor: 1.0,
            speed_factor: 1.0,
            formant_mode: EFormantMode::Off,
            formant_base_hz: 0.0,
            formant_envelope: vec![0.0; num_bins.max(0) as usize],
            formant_envelope_floor: 0.0,
            fundamental_estimate_weighted: 0.0,
            fundamental_estimate_weight: 0.0,
            channel_states: vec![FChannelState::default(); settings.num_channels.max(0) as usize],
            bin_predictions: vec![
                FBinPrediction::default();
                (settings.num_channels * num_bins).max(0) as usize
            ],
            input_hop_accumulator: 0.0,
            last_input_advance: hop_size,
            prev_input_rotations_variable: vec![0.0; num_bins.max(0) as usize * 2],
            silence_frame_count: 0,
            centre_time_rotations: Vec::new(),
            prev_output_rotations: Vec::new(),
        };
        for channel in &mut shifter.channel_states {
            channel.prev_input_spectrum = vec![0.0; shifter.num_bins.max(0) as usize * 2];
            channel.prev_output_spectrum = vec![0.0; shifter.num_bins.max(0) as usize * 2];
            channel.new_output_spectrum = vec![0.0; shifter.num_bins.max(0) as usize * 2];
        }
        sh::compute_time_shift_rotations(
            &mut shifter.centre_time_rotations,
            num_bins,
            fft_size,
            -(settings.window_size as f32) * 0.5,
        );
        sh::compute_time_shift_rotations(
            &mut shifter.prev_output_rotations,
            num_bins,
            fft_size,
            -hop_size as f32,
        );
        shifter
    }

    /// Create a pitch shifter using the default FFT factory.
    pub fn new(in_settings: FSettings) -> Self {
        let fft_size = in_settings
            .window_size
            .saturating_mul(in_settings.zero_pad_factor);
        let fft = (fft_size > 0 && (fft_size as u32).is_power_of_two())
            .then(|| FFFTFactory::new_fft_for_log2_size(fft_size.trailing_zeros() as i32))
            .flatten();
        Self::with_fft(in_settings, fft)
    }

    /// Clear all analysis and synthesis history.
    pub fn reset(&mut self) {
        self.stft.reset();
        self.silence_frame_count = 0;
        self.input_hop_accumulator = 0.0;
        self.last_input_advance = self.hop_size;
        self.fundamental_estimate_weighted = 0.0;
        self.fundamental_estimate_weight = 0.0;
        for channel in &mut self.channel_states {
            channel.prev_input_spectrum.fill(0.0);
            channel.prev_output_spectrum.fill(0.0);
        }
    }

    /// Set the pitch shift in semitones, clamped to four octaves.
    pub fn set_pitch_shift(&mut self, in_semitones: f32) {
        self.pitch_shift_semitones =
            in_semitones.clamp(-MAX_PITCH_SHIFT_SEMITONES, MAX_PITCH_SHIFT_SEMITONES);
        self.pitch_factor = dsp::get_frequency_multiplier(self.pitch_shift_semitones);
    }

    /// Set the time stretch speed factor.
    pub fn set_speed(&mut self, in_speed_factor: f32) {
        self.speed_factor = in_speed_factor.clamp(MIN_SPEED_FACTOR, MAX_SPEED_FACTOR);
    }

    /// Set the formant preservation mode.
    pub fn set_formant_mode(&mut self, in_formant_mode: EFormantMode) {
        self.formant_mode = in_formant_mode;
    }

    /// Set the source fundamental frequency used for formant smoothing.
    pub fn set_formant_base_hz(&mut self, in_formant_base_hz: f32) {
        self.formant_base_hz = in_formant_base_hz;
    }

    /// Return the current pitch shift in semitones.
    pub fn get_pitch_shift_semitones(&self) -> f32 {
        self.pitch_shift_semitones
    }

    /// Return the current speed factor.
    pub fn get_speed(&self) -> f32 {
        self.speed_factor
    }

    /// Return the number of input frames needed to produce the requested output.
    pub fn get_input_frames_needed(&self, in_num_output_frames: i32) -> i32 {
        let missing_output =
            in_num_output_frames as i64 - self.stft.get_num_output_frames_available() as i64;
        if missing_output <= 0 {
            return 0;
        }
        let num_hops = (missing_output + self.hop_size as i64 - 1) / self.hop_size as i64;
        let advance = self.input_hop_accumulator
            + (num_hops - 1) as f64 * self.hop_size as f64 * self.speed_factor as f64;
        self.stft
            .get_input_frames_needed_for_next_frame(advance.floor() as i64)
    }

    /// Return the processing latency in frames.
    pub fn get_latency_frames(&self) -> i32 {
        self.stft.get_latency_frames()
    }

    /// Return the input position corresponding to the next output frame.
    pub fn get_output_source_position(&self) -> f64 {
        self.stft.get_output_source_position()
    }

    /// Process interleaved frames and return consumed/produced frame counts.
    pub fn process(&mut self, in_audio: &[f32], out_audio: &mut [f32]) -> FProcessResult {
        let num_channels = self.settings.num_channels as usize;
        assert!(
            in_audio.len().is_multiple_of(num_channels),
            "Input length must contain whole frames"
        );
        assert!(
            out_audio.len().is_multiple_of(num_channels),
            "Output length must contain whole frames"
        );
        let mut result = FProcessResult::default();
        let max_output_frames = out_audio.len() / num_channels;
        loop {
            let output_offset = result.num_output_frames_produced as usize * num_channels;
            let produced = self.stft.pop_output(
                &mut out_audio[output_offset..],
                (max_output_frames - result.num_output_frames_produced as usize) as i32,
            );
            result.num_output_frames_produced += produced;
            let input_offset = result.num_input_frames_consumed as usize * num_channels;
            result.num_input_frames_consumed += self.stft.push_audio(&in_audio[input_offset..]);
            if !self.stft.has_next_frame() {
                break;
            }
            self.process_frame();
        }
        result
    }

    /// Estimate the fundamental frequency in bins.
    fn estimate_fundamental_bins(&mut self) -> f32 {
        let peak = sh::estimate_fundamental_peak(&self.formant_envelope);
        let weight = peak.peak_energy;
        self.fundamental_estimate_weighted +=
            (peak.bins as f32 * weight - self.fundamental_estimate_weighted) * 0.25;
        self.fundamental_estimate_weight += (weight - self.fundamental_estimate_weight) * 0.25;
        self.fundamental_estimate_weighted / (self.fundamental_estimate_weight + 1.0e-30)
    }

    /// Compute a smoothed spectral envelope for formant preservation.
    fn compute_formant_envelope(&mut self) {
        self.formant_envelope.fill(0.0);
        for channel in 0..self.settings.num_channels {
            let spectrum = self.stft.get_spectrum(channel);
            for bin in 0..self.num_bins as usize {
                let real = spectrum[2 * bin];
                let imag = spectrum[2 * bin + 1];
                self.formant_envelope[bin] += real * real + imag * imag;
            }
        }
        let bin_hz = self.settings.sample_rate / (2 * self.num_bins) as f32;
        let fundamental_bins = if self.formant_base_hz > 0.0 {
            self.formant_base_hz / bin_hz
        } else {
            self.estimate_fundamental_bins()
        }
        .max(MIN_FORMANT_BASE_HZ / bin_hz);
        let decay = 1.0 - 1.0 / (0.5 * fundamental_bins + 1.0);
        let mut running = 0.0f32;
        sweep_envelope(&mut self.formant_envelope, decay, &mut running, false);
        sweep_envelope(&mut self.formant_envelope, 1.0 / decay, &mut running, true);
        let mut peak_envelope = 0.0f32;
        for value in &self.formant_envelope {
            peak_envelope = peak_envelope.max(*value);
        }
        self.formant_envelope_floor =
            peak_envelope * FORMANT_ENVELOPE_FLOOR_RATIO + NOISE_FLOOR_ENERGY;
    }

    /// Process one analyzed STFT frame.
    fn process_frame(&mut self) {
        let num_channels = self.settings.num_channels;
        let num_bins = self.num_bins;
        let fft_size = num_bins * 2;
        let mut total_energy = 0.0f32;
        for channel in 0..num_channels {
            let spectrum = self.stft.get_spectrum(channel);
            for bin in 0..num_bins as usize {
                total_energy += spectrum[2 * bin] * spectrum[2 * bin]
                    + spectrum[2 * bin + 1] * spectrum[2 * bin + 1];
            }
        }
        if total_energy < NOISE_FLOOR_ENERGY {
            self.silence_frame_count += 1;
        } else {
            self.silence_frame_count = 0;
        }
        if self.silence_frame_count >= SILENCE_FRAME_THRESHOLD {
            let input_hop_float = self.hop_size as f64 * self.speed_factor as f64;
            self.input_hop_accumulator += input_hop_float;
            let silence_advance = self.input_hop_accumulator.floor() as i32;
            self.input_hop_accumulator -= silence_advance as f64;
            for channel in 0..num_channels {
                self.stft.get_spectrum(channel).fill(0.0);
                let state = &mut self.channel_states[channel as usize];
                state.prev_input_spectrum.fill(0.0);
                state.prev_output_spectrum.fill(0.0);
            }
            self.fundamental_estimate_weighted = 0.0;
            self.fundamental_estimate_weight = 0.0;
            self.last_input_advance = silence_advance;
            self.stft.synthesize_frame(silence_advance);
            return;
        }
        let input_hop_float = self.hop_size as f64 * self.speed_factor as f64;
        self.input_hop_accumulator += input_hop_float;
        let input_advance_frames = self.input_hop_accumulator.floor() as i32;
        self.input_hop_accumulator -= input_advance_frames as f64;
        let freq_factor = self.pitch_factor;
        let time_factor = 1.0 / self.speed_factor;
        let horizontal_time_factor = if self.last_input_advance > 0 {
            self.hop_size as f32 / self.last_input_advance as f32
        } else {
            0.0
        };
        let fft_size_f = fft_size as f32;
        let apply_formants = self.formant_mode == EFormantMode::Smoothed
            && !dsp::is_nearly_equal(self.pitch_factor, 1.0);
        if apply_formants {
            self.compute_formant_envelope();
        }
        sh::compute_time_shift_rotations(
            &mut self.prev_input_rotations_variable,
            num_bins,
            fft_size,
            -self.last_input_advance as f32,
        );
        let mut current_spectra: Vec<Vec<f32>> = (0..num_channels)
            .map(|channel| self.stft.get_spectrum(channel).to_vec())
            .collect();
        for channel in 0..num_channels as usize {
            let state = &mut self.channel_states[channel];
            let current = &mut current_spectra[channel];
            let predictions = &mut self.bin_predictions
                [channel * num_bins as usize..(channel + 1) * num_bins as usize];
            for bin in 0..num_bins as usize {
                let value = sh::complex_multiply(
                    current[2 * bin],
                    current[2 * bin + 1],
                    self.centre_time_rotations[2 * bin],
                    self.centre_time_rotations[2 * bin + 1],
                );
                current[2 * bin] = value.0;
                current[2 * bin + 1] = value.1;
            }
            for bin in 0..num_bins as usize {
                let input_rotation = sh::complex_multiply(
                    state.prev_input_spectrum[2 * bin],
                    state.prev_input_spectrum[2 * bin + 1],
                    self.prev_input_rotations_variable[2 * bin],
                    self.prev_input_rotations_variable[2 * bin + 1],
                );
                state.prev_input_spectrum[2 * bin] = input_rotation.0;
                state.prev_input_spectrum[2 * bin + 1] = input_rotation.1;
                let output_rotation = sh::complex_multiply(
                    state.prev_output_spectrum[2 * bin],
                    state.prev_output_spectrum[2 * bin + 1],
                    self.prev_output_rotations[2 * bin],
                    self.prev_output_rotations[2 * bin + 1],
                );
                state.prev_output_spectrum[2 * bin] = output_rotation.0;
                state.prev_output_spectrum[2 * bin + 1] = output_rotation.1;
            }
            for bin in 0..num_bins as usize {
                let bin_f = bin as f32;
                let out_freq = (bin_f + 0.5) / fft_size_f;
                let (input_bin, freq_grad) = if out_freq
                    > self.tonality_limit_freq_norm * freq_factor
                {
                    let in_freq = out_freq - (freq_factor - 1.0) * self.tonality_limit_freq_norm;
                    (in_freq * fft_size_f - 0.5, 1.0)
                } else {
                    ((bin_f + 0.5) / freq_factor - 0.5, 1.0 / freq_factor)
                };
                if input_bin >= num_bins as f32 || input_bin < -(num_bins as f32) {
                    state.new_output_spectrum[2 * bin] = 0.0;
                    state.new_output_spectrum[2 * bin + 1] = 0.0;
                    predictions[bin] = FBinPrediction {
                        input_bin,
                        energy: 0.0,
                        input_r: 0.0,
                        input_i: 0.0,
                    };
                    continue;
                }
                let mut energy = sh::get_energy(current, num_bins, input_bin);
                energy *= freq_grad.max(0.0);
                if apply_formants {
                    energy *= get_formant_gain_for_envelope(
                        &self.formant_envelope,
                        num_bins,
                        self.formant_envelope_floor,
                        bin_f,
                        input_bin,
                    );
                }
                let (bin_r, bin_i) = sh::get_bin(current, num_bins, input_bin);
                predictions[bin] = FBinPrediction {
                    input_bin,
                    energy,
                    input_r: bin_r,
                    input_i: bin_i,
                };
                let (prev_r, prev_i) = sh::get_bin(&state.prev_input_spectrum, num_bins, input_bin);
                let (twist_r, twist_i) = sh::complex_multiply_conj(bin_r, bin_i, prev_r, prev_i);
                let (scaled_r, scaled_i) =
                    sh::scale_angle(twist_r, twist_i, horizontal_time_factor / freq_grad);
                let (pred_r, pred_i) = sh::complex_multiply(
                    state.prev_output_spectrum[2 * bin],
                    state.prev_output_spectrum[2 * bin + 1],
                    scaled_r,
                    scaled_i,
                );
                let prev_energy = sh::get_energy(&state.prev_input_spectrum, num_bins, input_bin);
                let cur_energy = bin_r * bin_r + bin_i * bin_i;
                let norm = prev_energy.max(cur_energy) + PREDICTION_NOISE_FLOOR;
                state.new_output_spectrum[2 * bin] = pred_r / norm;
                state.new_output_spectrum[2 * bin + 1] = pred_i / norm;
            }
            state.prev_input_spectrum.copy_from_slice(current);
        }
        for bin in 0..num_bins as usize {
            let mut leader_ch = 0i32;
            let mut leader_energy = self.bin_predictions[bin].energy;
            for channel in 1..num_channels {
                let energy =
                    self.bin_predictions[channel as usize * num_bins as usize + bin].energy;
                if energy > leader_energy {
                    leader_ch = channel;
                    leader_energy = energy;
                }
            }
            if leader_energy <= 0.0 {
                continue;
            }
            let leader_pred = self.bin_predictions[leader_ch as usize * num_bins as usize + bin];
            let leader_input = &current_spectra[leader_ch as usize];
            let (mut phase_r, mut phase_i) = {
                let output = &self.channel_states[leader_ch as usize].new_output_spectrum;
                (output[2 * bin], output[2 * bin + 1])
            };
            for step in [1, self.long_vertical_step] {
                if bin >= (step as usize) {
                    let (down_r, down_i) = sh::get_bin(
                        leader_input,
                        num_bins,
                        leader_pred.input_bin - time_factor * step as f32,
                    );
                    let (twist_r, twist_i) = sh::complex_multiply_conj(
                        leader_pred.input_r,
                        leader_pred.input_i,
                        down_r,
                        down_i,
                    );
                    let output = &self.channel_states[leader_ch as usize].new_output_spectrum;
                    let (pred_r, pred_i) = sh::complex_multiply(
                        output[2 * (bin - (step as usize))],
                        output[2 * (bin - (step as usize)) + 1],
                        twist_r,
                        twist_i,
                    );
                    phase_r += pred_r;
                    phase_i += pred_i;
                }
                if bin + (step as usize) < num_bins as usize {
                    let up_pred = self.bin_predictions
                        [leader_ch as usize * num_bins as usize + bin + (step as usize)];
                    let (down_r, down_i) = sh::get_bin(
                        leader_input,
                        num_bins,
                        up_pred.input_bin - time_factor * step as f32,
                    );
                    let (twist_r, twist_i) =
                        sh::complex_multiply_conj(up_pred.input_r, up_pred.input_i, down_r, down_i);
                    let output = &self.channel_states[leader_ch as usize].new_output_spectrum;
                    let (pred_r, pred_i) = sh::complex_multiply_conj(
                        output[2 * (bin + (step as usize))],
                        output[2 * (bin + (step as usize)) + 1],
                        twist_r,
                        twist_i,
                    );
                    phase_r += pred_r;
                    phase_i += pred_i;
                }
            }
            let (leader_r, leader_i) = sh::generate_complex(
                leader_pred.energy,
                phase_r,
                phase_i,
                leader_pred.input_r,
                leader_pred.input_i,
            );
            {
                let output = &mut self.channel_states[leader_ch as usize].new_output_spectrum;
                output[2 * bin] = leader_r;
                output[2 * bin + 1] = leader_i;
            }
            for channel in 0..num_channels {
                if channel == leader_ch {
                    continue;
                }
                let ch_pred = self.bin_predictions[channel as usize * num_bins as usize + bin];
                if ch_pred.energy <= 0.0 {
                    continue;
                }
                let (twist_r, twist_i) = sh::complex_multiply_conj(
                    ch_pred.input_r,
                    ch_pred.input_i,
                    leader_pred.input_r,
                    leader_pred.input_i,
                );
                let (phase_r, phase_i) = sh::complex_multiply(leader_r, leader_i, twist_r, twist_i);
                let (out_r, out_i) = sh::generate_complex(
                    ch_pred.energy,
                    phase_r,
                    phase_i,
                    ch_pred.input_r,
                    ch_pred.input_i,
                );
                let output = &mut self.channel_states[channel as usize].new_output_spectrum;
                output[2 * bin] = out_r;
                output[2 * bin + 1] = out_i;
            }
        }
        for channel in 0..num_channels as usize {
            let state = &mut self.channel_states[channel];
            for bin in 0..num_bins as usize {
                state.prev_output_spectrum[2 * bin] = state.new_output_spectrum[2 * bin];
                state.prev_output_spectrum[2 * bin + 1] = state.new_output_spectrum[2 * bin + 1];
                let (rotated_r, rotated_i) = sh::complex_multiply(
                    state.new_output_spectrum[2 * bin],
                    state.new_output_spectrum[2 * bin + 1],
                    self.centre_time_rotations[2 * bin],
                    -self.centre_time_rotations[2 * bin + 1],
                );
                current_spectra[channel][2 * bin] = rotated_r;
                current_spectra[channel][2 * bin + 1] = rotated_i;
            }
            self.stft
                .get_spectrum(channel as i32)
                .copy_from_slice(&current_spectra[channel]);
        }
        self.last_input_advance = input_advance_frames;
        self.stft.synthesize_frame(input_advance_frames);
    }
}

/// Read an envelope bin with reflection and Nyquist clamping.
fn read_envelope(envelope: &[f32], num_bins: i32, mut index: i32) -> f32 {
    if index < 0 {
        index = -1 - index;
    }
    if num_bins <= 0 || envelope.is_empty() {
        return 0.0;
    }
    envelope[index.min(num_bins - 1) as usize]
}

/// Return the envelope gain for a shared envelope and floor.
fn get_formant_gain_for_envelope(
    envelope: &[f32],
    num_bins: i32,
    floor: f32,
    output_bin: f32,
    input_bin: f32,
) -> f32 {
    let sample_envelope = |index: f32| -> f32 {
        let index_floor = index.floor() as i32;
        let frac = index - index_floor as f32;
        let low = read_envelope(envelope, num_bins, index_floor);
        let high = read_envelope(envelope, num_bins, index_floor + 1);
        low + (high - low) * frac
    };
    let target = sample_envelope(output_bin) + floor;
    let source = sample_envelope(input_bin) + floor;
    (target / source).min(MAX_FORMANT_ENERGY_GAIN)
}

/// Sweep an envelope with a decaying running maximum or minimum.
fn sweep_envelope(envelope: &mut [f32], decay: f32, running: &mut f32, take_min: bool) {
    for _ in 0..2 {
        for value in envelope.iter_mut().rev() {
            let decayed = *running * decay;
            *running = if take_min {
                value.min(decayed)
            } else {
                value.max(decayed)
            };
            *value = *running;
        }
        for value in envelope.iter_mut() {
            let decayed = *running * decay;
            *running = if take_min {
                value.min(decayed)
            } else {
                value.max(decayed)
            };
            *value = *running;
        }
    }
}
