use signal_processing::audio_channel_utils::EAudioMixerChannel;
use signal_processing::audio_fft::ceil_log2;
use signal_processing::envelope_follower::FTruePeak;
use signal_processing::fft_algorithm::{FFFTFactory, IFFTAlgorithm};
use signal_processing::lkfs_analyzer::{
    FLKFSAnalyzer, FLKFSAnalyzerResults, FLKFSAnalyzerSettings,
};
use signal_processing::loudness_analyzer::{
    ELoudnessAnalyzerScalingMethod, ELoudnessCurveType, FLoudnessAnalyzerSettings,
};

const TRUE_PEAK_WARMUP_FRAMES: i32 = 32;
const MAX_CHUNK_FRAMES: i32 = 256;

/// K-weighted energy and peak statistics for one loudness block.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FLoudnessBlock {
    pub weighted_mean_square: f64,
    pub peak: f32,
    pub b_is_true_peak: bool,
    pub num_clipped_samples: i32,
    pub b_has_non_finite: bool,
}

/// Splits interleaved audio into 100 ms loudness blocks.
pub struct FLoudnessBlockMeter {
    num_channels: i32,
    sample_rate: f32,
    num_frames_in_block: i32,
    num_tainted_results_left: i32,
    num_results_spanned_by_one_sample: i32,
    analyzer: FLKFSAnalyzer,
    analyzer_results: FLKFSAnalyzerResults,
    sanitized_scratch: Vec<f32>,
    current_block: FLoudnessBlock,
    b_current_block_is_true_peak: bool,
    true_peak: FTruePeak,
    b_true_peak_enabled: bool,
    true_peak_warmup_frames_left: i32,
}

impl FLoudnessBlockMeter {
    /// Create a block meter with an optional injected FFT backend.
    pub fn with_fft(
        in_channel_types: &[EAudioMixerChannel],
        in_sample_rate: f32,
        fft_algorithm: Option<Box<dyn IFFTAlgorithm>>,
    ) -> Self {
        let num_channels = in_channel_types.len() as i32;
        assert!(num_channels > 0, "Loudness block meter needs channels");
        let settings = make_analyzer_settings();
        let mut analyzer = FLKFSAnalyzer::with_fft(
            num_channels,
            in_sample_rate,
            settings.clone(),
            fft_algorithm,
        );
        analyzer.set_channel_weights(
            &signal_processing::audio_channel_utils::get_channel_weights(in_channel_types),
        );
        let analyzer_fft_size = settings.loudness_analyzer_settings.fft_size;
        let num_results_spanned_by_one_sample = ceil_div(
            analyzer_fft_size,
            analyzer.get_num_frames_per_result().max(1),
        ) + 1;
        let sanitized_scratch = vec![0.0; (MAX_CHUNK_FRAMES * num_channels) as usize];
        let num_warmup_frames = analyzer_fft_size + 2 * analyzer.get_num_frames_per_result();
        let mut meter = Self {
            num_channels,
            sample_rate: in_sample_rate,
            num_frames_in_block: 0,
            num_tainted_results_left: 0,
            num_results_spanned_by_one_sample,
            analyzer,
            analyzer_results: FLKFSAnalyzerResults::default(),
            sanitized_scratch,
            current_block: FLoudnessBlock::default(),
            b_current_block_is_true_peak: true,
            true_peak: FTruePeak::new(num_channels as usize),
            b_true_peak_enabled: true,
            true_peak_warmup_frames_left: TRUE_PEAK_WARMUP_FRAMES,
        };
        let mut frame_offset = 0;
        while frame_offset < num_warmup_frames {
            let chunk_frames = MAX_CHUNK_FRAMES.min(num_warmup_frames - frame_offset);
            meter.analyzer_results.reset();
            let samples = &meter.sanitized_scratch[..(chunk_frames * num_channels) as usize];
            meter.analyzer.analyze(samples, &mut meter.analyzer_results);
            frame_offset += chunk_frames;
        }
        meter.analyzer_results.reset();
        meter.analyzer.reset();
        meter
    }

    /// Create a block meter using the default FFT factory.
    pub fn new(in_channel_types: &[EAudioMixerChannel], in_sample_rate: f32) -> Self {
        let settings = make_analyzer_settings();
        let fft = FFFTFactory::new_fft_for_log2_size(ceil_log2(
            settings.loudness_analyzer_settings.fft_size,
        ));
        Self::with_fft(in_channel_types, in_sample_rate, fft)
    }

    /// Clear analyzer state and the partially accumulated block.
    pub fn reset(&mut self) {
        self.analyzer.reset();
        self.num_frames_in_block = 0;
        self.num_tainted_results_left = 0;
        self.current_block = FLoudnessBlock::default();
        self.b_current_block_is_true_peak = true;
        self.true_peak.reset();
        self.true_peak_warmup_frames_left = TRUE_PEAK_WARMUP_FRAMES;
    }

    /// Analyze interleaved audio and invoke the callback for every completed block.
    pub fn process_audio<F: FnMut(&FLoudnessBlock)>(
        &mut self,
        in_interleaved_audio: &[f32],
        mut in_on_block: F,
    ) {
        assert!(
            in_interleaved_audio
                .len()
                .is_multiple_of(self.num_channels as usize),
            "Input must contain whole frames"
        );
        let num_frames = in_interleaved_audio.len() as i32 / self.num_channels;
        let mut frame_offset = 0;
        while frame_offset < num_frames {
            let num_chunk_frames = MAX_CHUNK_FRAMES.min(num_frames - frame_offset);
            let sample_offset = (frame_offset * self.num_channels) as usize;
            let sample_count = (num_chunk_frames * self.num_channels) as usize;
            let chunk = &in_interleaved_audio[sample_offset..sample_offset + sample_count];
            self.process_chunk(chunk, num_chunk_frames);
            self.num_frames_in_block += num_chunk_frames;
            let analyzed_chunk = if self.current_block.b_has_non_finite {
                for (index, sample) in chunk.iter().enumerate() {
                    self.sanitized_scratch[index] = if sample.is_finite() { *sample } else { 0.0 };
                }
                &self.sanitized_scratch[..sample_count]
            } else {
                chunk
            };
            self.analyzer_results.reset();
            self.analyzer
                .analyze(analyzed_chunk, &mut self.analyzer_results);
            let results: Vec<f32> = self
                .analyzer_results
                .get_loudness_results()
                .iter()
                .map(|result| result.energy)
                .collect();
            for energy in results {
                self.current_block.weighted_mean_square = energy as f64;
                let held_non_finite = self.current_block.b_has_non_finite || !energy.is_finite();
                self.current_block.b_has_non_finite =
                    held_non_finite || self.num_tainted_results_left > 0;
                self.num_tainted_results_left = if held_non_finite {
                    self.num_results_spanned_by_one_sample
                } else {
                    (self.num_tainted_results_left - 1).max(0)
                };
                self.current_block.b_is_true_peak = self.b_current_block_is_true_peak;
                in_on_block(&self.current_block);
                self.current_block = FLoudnessBlock::default();
                self.b_current_block_is_true_peak = true;
                self.num_frames_in_block = 0;
            }
            frame_offset += num_chunk_frames;
        }
    }

    /// Process one chunk for clipping, non-finite and peak statistics.
    fn process_chunk(&mut self, in_frames: &[f32], in_num_frames: i32) {
        let num_samples = (in_num_frames * self.num_channels) as usize;
        let mut chunk_has_non_finite = false;
        for sample in in_frames.iter().take(num_samples) {
            if sample.abs() > 1.0 {
                self.current_block.num_clipped_samples += 1;
            }
            chunk_has_non_finite |= !sample.is_finite();
        }
        self.current_block.b_has_non_finite |= chunk_has_non_finite;
        if !self.b_true_peak_enabled {
            self.b_current_block_is_true_peak = false;
            self.current_block.peak = self
                .current_block
                .peak
                .max(max_abs(&in_frames[..num_samples]));
            return;
        }
        if chunk_has_non_finite {
            self.true_peak.reset();
            self.true_peak_warmup_frames_left = TRUE_PEAK_WARMUP_FRAMES;
            return;
        }
        let num_warmup_frames = TRUE_PEAK_WARMUP_FRAMES
            .min(self.true_peak_warmup_frames_left)
            .min(in_num_frames);
        self.true_peak_warmup_frames_left -= num_warmup_frames;
        if num_warmup_frames > 0 {
            self.b_current_block_is_true_peak = false;
            let warmup_samples = (num_warmup_frames * self.num_channels) as usize;
            self.current_block.peak = self
                .current_block
                .peak
                .max(max_abs(&in_frames[..warmup_samples]));
            self.true_peak
                .process_audio_max(&in_frames[..warmup_samples], num_warmup_frames as usize);
        }
        if in_num_frames > num_warmup_frames {
            let start = (num_warmup_frames * self.num_channels) as usize;
            self.current_block.peak =
                self.current_block
                    .peak
                    .max(self.true_peak.process_audio_max(
                        &in_frames[start..],
                        (in_num_frames - num_warmup_frames) as usize,
                    ));
        }
    }

    /// Enable or disable 4x oversampled true-peak detection.
    pub fn set_true_peak_enabled(&mut self, b_in_enabled: bool) {
        if b_in_enabled != self.b_true_peak_enabled {
            self.true_peak.reset();
            self.true_peak_warmup_frames_left = TRUE_PEAK_WARMUP_FRAMES;
            self.b_true_peak_enabled = b_in_enabled;
        }
    }

    /// Return the number of channels.
    pub fn get_num_channels(&self) -> i32 {
        self.num_channels
    }

    /// Return the sample rate.
    pub fn get_sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Return the number of frames in one measurement block.
    pub fn get_num_frames_per_block(&self) -> i32 {
        self.analyzer.get_num_frames_per_result()
    }

    /// Return the number of frames accumulated in the current block.
    pub fn get_num_frames_in_block(&self) -> i32 {
        self.num_frames_in_block
    }
}

/// Build the fixed block-duration analyzer settings.
fn make_analyzer_settings() -> FLKFSAnalyzerSettings {
    FLKFSAnalyzerSettings {
        loudness_analyzer_settings: FLoudnessAnalyzerSettings {
            fft_size: 4096,
            window_type: signal_processing::audio_fft::EWindowType::None,
            loudness_curve_type: ELoudnessCurveType::K,
            min_analysis_frequency: 20.0,
            max_analysis_frequency: 24000.0,
            window_size: -1,
            scaling_method: ELoudnessAnalyzerScalingMethod::Corrected,
        },
        analysis_period: 0.1,
        analysis_window_duration: 0.1,
        short_term_loudness_duration: 0.1,
        integrated_loudness_analysis_period: 0.1,
        integrated_loudness_duration: 0.1,
        b_calculate_per_channel_loudness_range: false,
        b_calculate_overall_loudness_range: false,
    }
}

/// Divide two integers rounding upward.
fn ceil_div(numerator: i32, denominator: i32) -> i32 {
    (numerator + denominator - 1) / denominator
}

/// Return the maximum absolute sample value.
fn max_abs(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0.0f32, |maximum, sample| maximum.max(sample.abs()))
}
