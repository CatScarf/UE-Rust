#[path = "AlignedBlockBuffer.rs"]
pub mod aligned_block_buffer;
#[path = "AlignedBuffer.rs"]
pub mod aligned_buffer;
#[path = "AllPassFilter.rs"]
pub mod all_pass_filter;
#[path = "AllPassFractionalDelay.rs"]
pub mod all_pass_fractional_delay;
#[path = "Ambisonics.rs"]
pub mod ambisonics;
#[path = "Amp.rs"]
pub mod amp;
#[path = "AudioBufferDistanceAttenuation.rs"]
pub mod audio_buffer_distance_attenuation;
#[path = "AudioBufferLifetime.rs"]
pub mod audio_buffer_lifetime;
#[path = "../AudioBufferRowPool.rs"]
pub mod audio_buffer_row_pool;
#[path = "AudioBufferSlotPool.rs"]
pub mod audio_buffer_slot_pool;
#[path = "../AudioBufferTablePool.rs"]
pub mod audio_buffer_table_pool;
#[path = "AudioChannelFormatConverter.rs"]
pub mod audio_channel_format_converter;
#[path = "AudioChannelUtils.rs"]
pub mod audio_channel_utils;
#[path = "AudioDebuggingUtilities.rs"]
pub mod audio_debugging_utilities;
#[path = "AudioFFT.rs"]
pub mod audio_fft;
#[path = "AudioLinearCurve.rs"]
pub mod audio_linear_curve;
#[path = "BiQuadFilter.rs"]
pub mod biquad;
#[path = "BitCrusher.rs"]
pub mod bit_crusher;
#[path = "BlockCorrelator.rs"]
pub mod block_correlator;
#[path = "BlockIIRFilter.rs"]
pub mod block_iir_filter;
#[path = "BlockIIRFilterTraits.rs"]
pub mod block_iir_filter_traits;
#[path = "BufferDiagnostics.rs"]
pub mod buffer_diagnostics;
#[path = "BufferOnePoleLPF.rs"]
pub mod buffer_one_pole_lpf;
#[path = "../BufferVectorOperations.rs"]
pub mod buffer_vector_operations;
#[path = "ChannelMap.rs"]
pub mod channel_map;
#[path = "../CheckedAudioBuffer.rs"]
pub mod checked_audio_buffer;
#[path = "Chorus.rs"]
pub mod chorus;
#[path = "CircularAudioBuffer.rs"]
pub mod circular_audio_buffer;
#[path = "ConstantQ.rs"]
pub mod constant_q;
#[path = "ConstantQAnalyzer.rs"]
pub mod constant_q_analyzer;
#[path = "ConvertDeinterleave.rs"]
pub mod convert_deinterleave;
#[path = "ConvolutionAlgorithm.rs"]
pub mod convolution_algorithm;
#[path = "DeinterleaveView.rs"]
pub mod deinterleave_view;
#[path = "Delay.rs"]
pub mod delay;
#[path = "DelayStereo.rs"]
pub mod delay_stereo;
#[path = "DirectedGraphAlgo.rs"]
pub mod directed_graph_algo;
#[path = "Dsp.rs"]
pub mod dsp;
#[path = "DynamicDelayAPF.rs"]
pub mod dynamic_delay_apf;
#[path = "DynamicStateVariableFilter.rs"]
pub mod dynamic_state_variable_filter;
#[path = "DynamicsProcessor.rs"]
pub mod dynamics_processor;
#[path = "EarlyReflectionsFast.rs"]
pub mod early_reflections_fast;
#[path = "Envelope.rs"]
pub mod envelope;
#[path = "EnvelopeFollower.rs"]
pub mod envelope_follower;
#[path = "EQ.rs"]
pub mod eq;
#[path = "EventQuantizer.rs"]
pub mod event_quantizer;
#[path = "FeedbackDelayNetwork.rs"]
pub mod feedback_delay_network;
#[path = "FFTAlgorithm.rs"]
pub mod fft_algorithm;
#[path = "FileEncoder.rs"]
pub mod file_encoder;
#[path = "Filter.rs"]
pub mod filter;
#[path = "Flanger.rs"]
pub mod flanger;
#[path = "FloatArrayMath.rs"]
pub mod float_array_math;
#[path = "FoldbackDistortion.rs"]
pub mod foldback_distortion;
#[path = "GrainDelay.rs"]
pub mod grain_delay;
#[path = "GrainEnvelope.rs"]
pub mod grain_envelope;
#[path = "Granulator.rs"]
pub mod granulator;
#[path = "Encoders/IAudioEncoder.rs"]
pub mod i_audio_encoder;
#[path = "IntegerDelay.rs"]
pub mod integer_delay;
#[path = "InterpolatedLinearPitchShifter.rs"]
pub mod interpolated_linear_pitch_shifter;
#[path = "InterpolatedMultiTapDelay.rs"]
pub mod interpolated_multi_tap_delay;
#[path = "InterpolatedOnePole.rs"]
pub mod interpolated_one_pole;
#[path = "LateReflectionsFast.rs"]
pub mod late_reflections_fast;
#[path = "LFO.rs"]
pub mod lfo;
#[path = "LinearInterpFractionalDelay.rs"]
pub mod linear_interp_fractional_delay;
#[path = "LinkwitzRileyBandSplitter.rs"]
pub mod linkwitz_riley_band_splitter;
#[path = "LKFSAnalyzer.rs"]
pub mod lkfs_analyzer;
#[path = "LKFSUtils.rs"]
pub mod lkfs_utils;
#[path = "LongDelayAPF.rs"]
pub mod long_delay_apf;
#[path = "LoudnessAnalyzer.rs"]
pub mod loudness_analyzer;
#[path = "MelScale.rs"]
pub mod mel_scale;
#[path = "MidiNoteQuantizer.rs"]
pub mod midi_note_quantizer;
#[path = "ModifiedRealFFT.rs"]
pub mod modified_real_fft;
#[path = "ModulationMatrix.rs"]
pub mod modulation_matrix;
#[path = "MultiMono.rs"]
pub mod multi_mono;
#[path = "MultichannelBuffer.rs"]
pub mod multichannel_buffer;
#[path = "MultithreadedPatching.rs"]
pub mod multithreaded_patching;
#[path = "Noise.rs"]
pub mod noise;
#[path = "../OggVorbisEncoder.rs"]
pub mod ogg_vorbis_encoder;
#[path = "OnePole.rs"]
pub mod one_pole;
#[path = "Encoders/OpusEncoder.rs"]
pub mod opus_encoder;
#[path = "Osc.rs"]
pub mod osc;
#[path = "ParamInterpolator.rs"]
pub mod param_interpolator;
#[path = "PassiveFilter.rs"]
pub mod passive_filter;
#[path = "PerlinNoise.rs"]
pub mod perlin_noise;
#[path = "Phaser.rs"]
pub mod phaser;
#[path = "ReferenceDelayEstimator.rs"]
pub mod reference_delay_estimator;
#[path = "ReferenceEchoCanceller.rs"]
pub mod reference_echo_canceller;
#[path = "Reverb.rs"]
pub mod reverb;
#[path = "ReverbFast.rs"]
pub mod reverb_fast;
#[path = "RingModulation.rs"]
pub mod ring_modulation;
#[path = "../RuntimeResampler.rs"]
pub mod runtime_resampler;
#[path = "../../Public/SampleBuffer.rs"]
pub mod sample_buffer;
#[path = "SampleBufferReader.rs"]
pub mod sample_buffer_reader;
#[path = "SampleRateConverter.rs"]
pub mod sample_rate_converter;
#[path = "../SignalProcessingModule.rs"]
pub mod signal_processing_module;
#[path = "SinOsc.rs"]
pub mod sin_osc;
#[path = "SineWaveTableOsc.rs"]
pub mod sine_wave_table_osc;
#[path = "SlidingWindow.rs"]
pub mod sliding_window;
#[path = "Spcap.rs"]
pub mod spcap;
#[path = "SpectralPitchShifter.rs"]
pub mod spectral_pitch_shifter;
#[path = "../SpectralPitchShifterInternal.rs"]
pub mod spectral_pitch_shifter_internal;
#[path = "../SpectrumAnalyzer.rs"]
pub mod spectrum_analyzer;
#[path = "SphericalHarmonicCalculator.rs"]
pub mod spherical_harmonic_calculator;
#[path = "STFTProcessor.rs"]
pub mod stft_processor;
#[path = "TapDelayPitchShifter.rs"]
pub mod tap_delay_pitch_shifter;
#[path = "UniformPartitionConvolution.rs"]
pub mod uniform_partition_convolution;
#[path = "VariablePoleFilter.rs"]
pub mod variable_pole_filter;
#[path = "Vbap.rs"]
pub mod vbap;
#[path = "../VectorFFT.rs"]
pub mod vector_fft;
#[path = "../VectorLinearResampler.rs"]
pub mod vector_linear_resampler;
#[path = "Viterbi.rs"]
pub mod viterbi;
#[path = "VoiceProcessing.rs"]
pub mod voice_processing;
#[path = "VolumeFader.rs"]
pub mod volume_fader;
#[path = "Encoders/WavEncoder.rs"]
pub mod wav_encoder;
#[path = "WavFormatUtils.rs"]
pub mod wav_format_utils;
#[path = "WaveShaper.rs"]
pub mod wave_shaper;
#[path = "WaveTableOsc.rs"]
pub mod wave_table_osc;

pub struct FMultichannelLinearResampler {
    frame: usize,
    fraction: f64,
    ratio: f64,
    target: f64,
    increment: f64,
    remaining: usize,
}

impl FMultichannelLinearResampler {
    /// Start on an integral source frame at the current source-to-device rate.
    pub fn new(frame: usize, ratio: f64) -> Self {
        Self {
            frame,
            fraction: 0.,
            ratio,
            target: ratio,
            increment: 0.,
            remaining: 0,
        }
    }

    /// Interpolate a pitch change across an explicit number of output frames.
    pub fn set_frame_ratio(&mut self, ratio: f64, frames: usize) {
        self.target = ratio;
        self.remaining = frames;
        if frames == 0 {
            self.ratio = ratio;
            self.increment = 0.;
        } else {
            self.increment = (ratio - self.ratio) / frames as f64;
        }
    }

    /// Return the source frame at the start of the next output interval.
    pub fn position(&self) -> usize {
        self.frame
    }

    /// Advance all channels in lockstep and interpolate across the loop seam.
    pub fn next<const N: usize>(&mut self, source: &[[f32; N]], looping: bool) -> Option<[f32; N]> {
        let a = source.get(self.frame)?;
        let b = source
            .get(self.frame + 1)
            .unwrap_or(if looping { &source[0] } else { a });
        let frame = std::array::from_fn(|i| a[i] + self.fraction as f32 * (b[i] - a[i]));
        self.fraction += self.ratio;
        let step = self.fraction as usize;
        self.fraction -= step as f64;
        self.frame += step;
        if looping && self.frame >= source.len() {
            self.frame %= source.len()
        }
        if self.remaining > 0 {
            self.remaining -= 1;
            self.ratio = if self.remaining == 0 {
                self.target
            } else {
                self.ratio + self.increment
            };
        }
        Some(frame)
    }
}
