use signal_processing::aligned_block_buffer::FAlignedBlockBuffer;
use signal_processing::audio_buffer_slot_pool::{FAudioBufferSlotCache, FAudioBufferSlotPages};
use signal_processing::audio_debugging_utilities::{break_when_audible, break_when_too_loud};
use signal_processing::buffer_diagnostics::{
    ECheckBufferFlags, check_buffer, find_denormalized, find_infinity, find_nan,
};
use signal_processing::checked_audio_buffer::FCheckedAudioBuffer;
use signal_processing::circular_audio_buffer::TCircularAudioBuffer;
use signal_processing::constant_q::{
    EPseudoConstantQNormalization, FPseudoConstantQ, FPseudoConstantQBandSettings,
    FPseudoConstantQKernelSettings, new_pseudo_constant_q_kernel_transform,
};
use signal_processing::convert_deinterleave::{
    FConvertDeinterleaveParams, create_convert_deinterleave,
};
use signal_processing::convolution_algorithm;
use signal_processing::deinterleave_view::{TAutoDeinterleaveView, TDeinterleaveView};
use signal_processing::directed_graph_algo::{FDirectedEdge, FDirectedGraphAlgo, FDirectedTree};
use signal_processing::event_quantizer::{
    EEventQuantization, FEventQuantizationSettings, FEventQuantizer,
};
use signal_processing::grain_envelope;
use signal_processing::interpolated_linear_pitch_shifter::FLinearPitchShifter;
use signal_processing::lkfs_utils::tune_sliding_window_hop_size;
use signal_processing::multichannel_buffer;
use signal_processing::param_interpolator::FParam;
use signal_processing::sample_buffer::{FSampleBuffer, TSampleBuffer};
use signal_processing::sliding_window::{TSlidingBuffer, TSlidingWindow};
use signal_processing::viterbi::{
    FViterbi, IViterbiInitialProbability, IViterbiObservations, IViterbiTransitionProbability,
};
use std::sync::Arc;

struct FTestObservations {
    emissions: Vec<[f32; 2]>,
}

impl IViterbiObservations for FTestObservations {
    /// Return two hidden states.
    fn get_num_states(&self) -> i32 {
        2
    }

    /// Return the number of emission timesteps.
    fn get_num_time_steps(&self) -> i32 {
        self.emissions.len() as i32
    }

    /// Return one emission log probability.
    fn get_emission_log_probability(&self, in_time_step: i32, in_state: i32) -> f32 {
        self.emissions
            .get(in_time_step as usize)
            .and_then(|row| row.get(in_state as usize))
            .copied()
            .unwrap_or(f32::NEG_INFINITY)
    }
}

struct FTestInitial {
    initial: [f32; 2],
}

impl IViterbiInitialProbability for FTestInitial {
    /// Return the initial log probability for a state.
    fn get_initial_log_probability(&self, in_state: i32) -> f32 {
        self.initial
            .get(in_state as usize)
            .copied()
            .unwrap_or(f32::NEG_INFINITY)
    }
}

struct FTestTransitions;

impl IViterbiTransitionProbability for FTestTransitions {
    /// Return a uniform transition log probability.
    fn get_transition_log_probability(
        &self,
        _in_time_step: i32,
        _in_previous_state: i32,
        _in_current_state: i32,
    ) -> f32 {
        0.0
    }
}

/// Compare two floats with a small tolerance.
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-5 * (1.0 + left.abs().max(right.abs()))
}

struct FTestConvolutionAlgorithm {
    block_samples: i32,
    num_inputs: i32,
    num_outputs: i32,
}

impl convolution_algorithm::IConvolutionAlgorithm for FTestConvolutionAlgorithm {
    /// Return the configured block size.
    fn get_num_samples_in_block(&self) -> i32 {
        self.block_samples
    }

    /// Return the configured input count.
    fn get_num_audio_inputs(&self) -> i32 {
        self.num_inputs
    }

    /// Return the configured output count.
    fn get_num_audio_outputs(&self) -> i32 {
        self.num_outputs
    }

    /// Consume one block without processing.
    fn process_audio_block(&mut self, _in_samples: &[Vec<f32>], _out_samples: &mut [Vec<f32>]) {}

    /// Ignore reset requests.
    fn reset_audio_history(&mut self) {}

    /// Return no impulse-response capacity.
    fn get_max_num_impulse_response_samples(&self) -> i32 {
        0
    }

    /// Return no impulse responses.
    fn get_num_impulse_responses(&self) -> i32 {
        0
    }

    /// Return no impulse-response samples.
    fn get_num_impulse_response_samples(&self, _in_impulse_response_index: i32) -> i32 {
        0
    }

    /// Ignore impulse-response updates.
    fn set_impulse_response(&mut self, _in_impulse_response_index: i32, _in_samples: &[f32]) {}

    /// Ignore matrix gain updates.
    fn set_matrix_gain(
        &mut self,
        _in_audio_input_index: i32,
        _in_impulse_response_index: i32,
        _in_audio_output_index: i32,
        _in_gain: f32,
    ) {
    }

    /// Return a neutral matrix gain.
    fn get_matrix_gain(
        &self,
        _in_audio_input_index: i32,
        _in_impulse_response_index: i32,
        _in_audio_output_index: i32,
    ) -> f32 {
        0.0
    }
}

struct FTestConvolutionFactory {
    name: String,
    hardware_accelerated: bool,
    hardware_only_block: i32,
}

impl convolution_algorithm::IConvolutionAlgorithmFactory for FTestConvolutionFactory {
    /// Return the factory name.
    fn get_factory_name(&self) -> &str {
        &self.name
    }

    /// Return whether the factory is hardware accelerated.
    fn is_hardware_accelerated(&self) -> bool {
        self.hardware_accelerated
    }

    /// Support every block size except non-positive blocks, and restrict the
    /// hardware-only factory to its preferred block size.
    fn are_convolution_settings_supported(
        &self,
        in_settings: &convolution_algorithm::FConvolutionSettings,
    ) -> bool {
        in_settings.block_num_samples > 0
            && (!self.hardware_accelerated
                || in_settings.block_num_samples == self.hardware_only_block)
    }

    /// Create a test algorithm for the requested settings.
    fn new_convolution_algorithm(
        &self,
        in_settings: &convolution_algorithm::FConvolutionSettings,
    ) -> Option<Box<dyn convolution_algorithm::IConvolutionAlgorithm>> {
        Some(Box::new(FTestConvolutionAlgorithm {
            block_samples: in_settings.block_num_samples,
            num_inputs: in_settings.num_input_channels,
            num_outputs: in_settings.num_output_channels,
        }))
    }
}

/// Verify convolution factory naming, hardware preference, fallback and registration.
fn convolution_algorithm_factory() -> Result<(), String> {
    convolution_algorithm::clear_convolution_factories();
    let hardware = Arc::new(FTestConvolutionFactory {
        name: "Hardware".to_string(),
        hardware_accelerated: true,
        hardware_only_block: 256,
    });
    let software = Arc::new(FTestConvolutionFactory {
        name: "Software".to_string(),
        hardware_accelerated: false,
        hardware_only_block: 256,
    });
    convolution_algorithm::register_convolution_factory(hardware);
    convolution_algorithm::register_convolution_factory(software);
    let settings = convolution_algorithm::FConvolutionSettings {
        block_num_samples: 256,
        num_input_channels: 2,
        num_output_channels: 2,
        ..convolution_algorithm::FConvolutionSettings::default()
    };
    let Some(algorithm) =
        convolution_algorithm::FConvolutionFactory::new_convolution_algorithm(&settings, None)
    else {
        return Err("No hardware convolution factory selected".into());
    };
    assert_eq!(algorithm.get_num_samples_in_block(), 256);
    let mut software_only = settings;
    software_only.b_enable_hardware_acceleration = false;
    let Some(algorithm) =
        convolution_algorithm::FConvolutionFactory::new_convolution_algorithm(&software_only, None)
    else {
        return Err("No software convolution factory selected".into());
    };
    assert_eq!(algorithm.get_num_samples_in_block(), 256);
    let fallback = convolution_algorithm::FConvolutionSettings {
        block_num_samples: 512,
        num_input_channels: 2,
        num_output_channels: 2,
        ..convolution_algorithm::FConvolutionSettings::default()
    };
    let Some(algorithm) =
        convolution_algorithm::FConvolutionFactory::new_convolution_algorithm(&fallback, None)
    else {
        return Err("No fallback convolution factory selected".into());
    };
    assert_eq!(algorithm.get_num_samples_in_block(), 512);
    assert!(
        convolution_algorithm::FConvolutionFactory::new_convolution_algorithm(
            &settings,
            Some("Missing")
        )
        .is_none()
    );
    convolution_algorithm::clear_convolution_factories();
    Ok(())
}

/// Verify checked audio buffer access, sticky failures and reset recovery.
fn checked_audio_buffer() -> Result<(), String> {
    let mut checked = FCheckedAudioBuffer::new();
    checked.set_name("test");
    checked
        .set_check_behavior(signal_processing::buffer_diagnostics::EBufferCheckBehavior::Nothing);
    checked.set_check_flags(ECheckBufferFlags::NAN | ECheckBufferFlags::INFINITY);
    checked.append(&[1.0, 2.0]);
    assert_eq!(checked.num(), 2);
    assert!(!checked.has_failed_checks());
    assert!(checked.get_failed_flags().is_empty());
    checked.get_buffer_mut().push(f32::NAN);
    assert_eq!(checked.num(), 3);
    assert!(checked.has_failed_checks());
    assert_eq!(checked.get_failed_flags(), ECheckBufferFlags::NAN);
    checked.reset(8);
    assert!(!checked.has_failed_checks());
    assert!(checked.get_failed_flags().is_empty());
    assert_eq!(checked.num(), 0);
    checked.add_zeroed(3);
    assert_eq!(checked.get_buffer().as_slice(), &[0.0, 0.0, 0.0]);
    checked.set_num_zeroed(2);
    assert_eq!(checked.num(), 2);
    let mut other = FCheckedAudioBuffer::new();
    other.append(&[3.0]);
    checked.append_checked(&other);
    assert_eq!(checked.num(), 3);
    Ok(())
}

/// Verify circular audio buffer capacity, wrapping, multi-sample push/pop and retention.
fn circular_audio_buffer() -> Result<(), String> {
    let buffer: TCircularAudioBuffer<f32> = TCircularAudioBuffer::new(4);
    assert_eq!(buffer.get_capacity(), 5);
    assert_eq!(buffer.remainder(), 4);
    assert_eq!(buffer.push_slice(&[1.0, 2.0, 3.0]), 3);
    assert_eq!(buffer.num(), 3);
    assert_eq!(buffer.remainder(), 1);
    assert_eq!(buffer.push_slice(&[4.0, 5.0]), 1);
    let mut peeked = [0.0f32; 4];
    assert_eq!(buffer.peek_slice(&mut peeked), 4);
    assert_eq!(peeked, [1.0, 2.0, 3.0, 4.0]);
    assert_eq!(buffer.peek(), Some(1.0));
    assert_eq!(buffer.pop_count(2), 2);
    assert_eq!(buffer.num(), 2);
    assert!(buffer.push(5.0));
    assert!(buffer.push(6.0));
    assert!(!buffer.push(7.0));
    let mut popped = [0.0f32; 4];
    assert_eq!(buffer.pop_slice(&mut popped), 4);
    assert_eq!(popped, [3.0, 4.0, 5.0, 6.0]);
    assert_eq!(buffer.num(), 0);
    assert_eq!(buffer.pop(), None);
    buffer.push_slice(&[1.0, 2.0, 3.0, 4.0]);
    buffer.set_num(2, true);
    let mut oldest = [0.0f32; 2];
    buffer.pop_slice(&mut oldest);
    assert_eq!(oldest, [1.0, 2.0]);
    buffer.push_slice(&[7.0, 8.0, 9.0, 10.0]);
    buffer.set_num(2, false);
    let mut newest = [0.0f32; 2];
    buffer.pop_slice(&mut newest);
    assert_eq!(newest, [9.0, 10.0]);
    buffer.push_zeros(2);
    assert_eq!(buffer.num(), 2);
    let mut zeros = [1.0f32; 2];
    buffer.pop_slice(&mut zeros);
    assert_eq!(zeros, [0.0, 0.0]);
    Ok(())
}

/// Verify linear pitch shifter unity passthrough and pitch interpolation.
fn interpolated_linear_pitch_shifter() -> Result<(), String> {
    let mut shifter = FLinearPitchShifter::new(1);
    let output = TCircularAudioBuffer::<f32>::new(64);
    let input: Vec<f32> = (0..8).map(|index| index as f32).collect();
    let rendered = shifter.process_audio(&input, &output);
    assert_eq!(rendered, 8);
    assert_eq!(output.num(), 8);
    let mut popped = [0.0f32; 8];
    assert_eq!(output.pop_slice(&mut popped), 8);
    assert_eq!(popped, [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    let pitched_output = TCircularAudioBuffer::<f32>::new(512);
    shifter.update_pitch_shift(12.0);
    let pitched_input: Vec<f32> = (0..64).map(|index| (index as f32 * 0.1).sin()).collect();
    let rendered = shifter.process_audio(&pitched_input, &pitched_output);
    assert!(rendered > 0);
    let mut pitched = vec![0.0f32; pitched_output.num() as usize];
    pitched_output.pop_slice(&mut pitched);
    assert!(pitched.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify multichannel buffer sizing, views, slicing, shifting and circular capacity.
fn multichannel_buffer() -> Result<(), String> {
    let mut buffer = Vec::new();
    multichannel_buffer::set_multichannel_buffer_size(2, 4, &mut buffer);
    assert_eq!(buffer.len(), 2);
    assert_eq!(
        multichannel_buffer::get_multichannel_buffer_num_frames(&buffer),
        4
    );
    {
        let mut view = multichannel_buffer::make_multichannel_buffer_view_range(&mut buffer, 1, 2);
        assert_eq!(view.len(), 2);
        assert_eq!(
            multichannel_buffer::get_multichannel_buffer_num_frames(&view),
            2
        );
        view[0][0] = 9.0;
    }
    assert_eq!(buffer[0][1], 9.0);
    {
        let mut view = multichannel_buffer::make_multichannel_buffer_view(&mut buffer);
        let sliced = multichannel_buffer::slice_multichannel_buffer_view(&mut view, 1, 2);
        assert_eq!(sliced.len(), 2);
        assert_eq!(sliced[0].len(), 2);
        assert_eq!(
            multichannel_buffer::get_multichannel_buffer_num_frames(&sliced),
            2
        );
    }
    {
        let mut view = multichannel_buffer::make_multichannel_buffer_view(&mut buffer);
        multichannel_buffer::shift_multichannel_buffer_view(1, &mut view);
        assert_eq!(
            multichannel_buffer::get_multichannel_buffer_num_frames(&view),
            3
        );
    }
    multichannel_buffer::set_multichannel_buffer_size_frames(2, &mut buffer);
    assert_eq!(
        multichannel_buffer::get_multichannel_buffer_num_frames(&buffer),
        2
    );
    let mut circular = Vec::new();
    multichannel_buffer::set_multichannel_circular_buffer_capacity(3, 8, &mut circular);
    assert_eq!(circular.len(), 3);
    assert_eq!(circular[0].get_capacity(), 9);
    assert_eq!(
        multichannel_buffer::get_multichannel_buffer_num_frames(&circular),
        0
    );
    Ok(())
}

/// Verify directed graph traversal, topological sorting and Tarjan components.
fn directed_graph_algo() -> Result<(), String> {
    let edges: Vec<FDirectedEdge> = vec![(0, 1), (0, 2), (1, 3)];
    let mut tree = FDirectedTree::new();
    FDirectedGraphAlgo::build_directed_tree(&edges, &mut tree);
    assert_eq!(tree.get(&0).map(|element| element.children.len()), Some(2));
    let mut depth_order = Vec::new();
    FDirectedGraphAlgo::depth_first_traversal(0, &tree, |vertex| {
        depth_order.push(vertex);
        true
    });
    assert_eq!(depth_order, vec![0, 2, 1, 3]);
    let mut breadth_order = Vec::new();
    FDirectedGraphAlgo::breadth_first_traversal(0, &tree, |vertex| {
        breadth_order.push(vertex);
        true
    });
    assert_eq!(breadth_order, vec![0, 1, 2, 3]);
    let vertices = [0, 1, 2, 3];
    let mut depth_sort = Vec::new();
    assert!(FDirectedGraphAlgo::depth_first_topological_sort(
        &vertices,
        &edges,
        &mut depth_sort
    ));
    assert_eq!(depth_sort, vec![0, 2, 1, 3]);
    let mut kahn_sort = Vec::new();
    assert!(FDirectedGraphAlgo::kahn_topological_sort(
        &vertices,
        &edges,
        &mut kahn_sort
    ));
    assert_eq!(kahn_sort, vec![0, 1, 2, 3]);
    let cycle = vec![(0, 1), (1, 0)];
    let mut cycle_sort = Vec::new();
    assert!(!FDirectedGraphAlgo::depth_first_topological_sort(
        &[0, 1],
        &cycle,
        &mut cycle_sort
    ));
    let mut cycle_kahn = Vec::new();
    assert!(!FDirectedGraphAlgo::kahn_topological_sort(
        &[0, 1],
        &cycle,
        &mut cycle_kahn
    ));
    let component_edges: std::collections::BTreeSet<FDirectedEdge> =
        [(0, 1), (1, 0), (2, 3)].into_iter().collect();
    let mut components = Vec::new();
    assert!(FDirectedGraphAlgo::tarjan_strongly_connected_components(
        &component_edges,
        &mut components,
        true
    ));
    assert_eq!(components.len(), 1);
    let mut vertices = components[0].vertices.clone();
    vertices.sort_unstable();
    assert_eq!(vertices, vec![0, 1]);
    assert_eq!(components[0].edges.len(), 2);
    Ok(())
}

/// Verify constant-Q band frequency, band weights and kernel shape.
fn constant_q() -> Result<(), String> {
    let center = FPseudoConstantQ::get_constant_q_center_frequency(12, 40.0, 12.0);
    assert!((center - 80.0).abs() < 1.0e-4);
    let bandwidth = FPseudoConstantQ::get_constant_q_band_width(80.0, 12.0, 1.0);
    assert!((bandwidth - 80.0 * (2.0f32.powf(1.0 / 12.0) - 1.0)).abs() < 1.0e-5);
    let band_settings = FPseudoConstantQBandSettings {
        center_freq: 1000.0,
        band_width: 100.0,
        fft_size: 1024,
        sample_rate: 48000.0,
        normalization: EPseudoConstantQNormalization::EqualAmplitude,
    };
    let mut weights = Vec::new();
    let mut offset = 0;
    FPseudoConstantQ::fill_array_with_constant_q_band(&band_settings, &mut weights, &mut offset);
    assert!(!weights.is_empty());
    assert!(offset >= 0);
    assert!(weights.iter().all(|value| value.is_finite()));
    assert!(weights.iter().sum::<f32>() > 0.0);
    let kernel_settings = FPseudoConstantQKernelSettings {
        num_bands: 12,
        num_bands_per_octave: 12.0,
        kernel_lowest_center_freq: 40.0,
        band_width_stretch: 1.0,
        normalization: EPseudoConstantQNormalization::EqualEnergy,
    };
    let transform = new_pseudo_constant_q_kernel_transform(&kernel_settings, 1024, 48000.0);
    assert_eq!(transform.get_num_in_elements(), 513);
    assert_eq!(transform.get_num_out_elements(), 12);
    let input = vec![1.0f32; 513];
    let mut output = Vec::new();
    transform.transform_array(&input, &mut output);
    assert_eq!(output.len(), 12);
    assert!(output.iter().all(|value| value.is_finite()));
    Ok(())
}

/// Verify spherical harmonic basis ordering and gain conversions.
fn spherical_harmonic_calculator() -> Result<(), String> {
    use signal_processing::spherical_harmonic_calculator::FSphericalHarmonicCalculator;
    let mut gains = [0.0f32; 4];
    FSphericalHarmonicCalculator::compute_soundfield_channel_gains(1, 0.0, 0.0, &mut gains);
    assert!(close(gains[0], 1.0));
    assert!(close(gains[1], 0.0));
    assert!(close(gains[2], 0.0));
    assert!(close(gains[3], -1.732_050_8));
    FSphericalHarmonicCalculator::compute_soundfield_channel_gains(
        1,
        90.0f32.to_radians(),
        0.0,
        &mut gains,
    );
    assert!(close(gains[1], -1.732_050_8));
    let mut order2 = [0.0f32; 9];
    FSphericalHarmonicCalculator::compute_soundfield_channel_gains(2, 0.0, 0.0, &mut order2);
    assert!(close(order2[6], -1.118_034));
    assert!(close(order2[8], 1.936_491));
    let mut ambix = [0.0f32; 4];
    FSphericalHarmonicCalculator::compute_ambix_channel_gains(
        1,
        90.0f32.to_radians(),
        0.0,
        &mut ambix,
    );
    assert!(close(ambix[1], 1.0));
    assert!(close(ambix[3], 0.0));
    assert_eq!(
        FSphericalHarmonicCalculator::index_to_order_and_degree(4),
        Some((1, 1))
    );
    let mut values = [3.0f32, 4.0];
    FSphericalHarmonicCalculator::normalize_gains(&mut values);
    assert!(close(values[0], 0.6));
    assert!(close(values[1], 0.8));
    let matrix = FSphericalHarmonicCalculator::generate_first_order_rotation_matrix_given_degrees(
        0.0, 0.0, 0.0,
    );
    assert_eq!(matrix[0][0], 1.0);
    assert_eq!(matrix[1][1], 1.0);
    Ok(())
}

/// Verify SPCAP horizontal panning power and fallback behavior.
fn spcap_panning() -> Result<(), String> {
    use signal_processing::spcap::FSpcap2D;
    use signal_processing::vbap::{FInputParams, FOutputParams, FSpeaker, IDiscretePanner};
    let speakers = [
        FSpeaker {
            azimuth_degrees: -30.0,
            elevation_degrees: 0.0,
            channel_id: 1,
            channel_index: 0,
        },
        FSpeaker {
            azimuth_degrees: 30.0,
            elevation_degrees: 0.0,
            channel_id: 2,
            channel_index: 1,
        },
        FSpeaker {
            azimuth_degrees: 90.0,
            elevation_degrees: 45.0,
            channel_id: 3,
            channel_index: 2,
        },
    ];
    let panner = FSpcap2D::new(&speakers, 1.0);
    let params = FInputParams {
        azimuth_degrees: 0.0,
        elevation_degrees: 0.0,
        b_allow_azimuth_mirroring: false,
    };
    let mut output = FOutputParams::default();
    assert!(panner.compute_gains(&params, &mut output));
    assert_eq!(output.results.len(), 2);
    let power: f32 = output
        .results
        .iter()
        .map(|result| result.gain * result.gain)
        .sum();
    assert!(close(power, 1.0));
    assert!(close(output.results[0].gain, output.results[1].gain));
    let fallback = FSpcap2D::new(
        &[FSpeaker {
            azimuth_degrees: 180.0,
            elevation_degrees: 0.0,
            channel_id: 5,
            channel_index: 0,
        }],
        1.0,
    );
    let mut fallback_output = FOutputParams::default();
    assert!(fallback.compute_gains(&params, &mut fallback_output));
    assert_eq!(fallback_output.results.len(), 1);
    assert!(close(fallback_output.results[0].gain, 1.0));
    Ok(())
}

/// Verify multithreaded patch input, mixer and splitter routing.
fn multithreaded_patching() -> Result<(), String> {
    use signal_processing::multithreaded_patching::{
        FPatchInput, FPatchMixer, FPatchOutput, FPatchSplitter,
    };
    use std::sync::Arc;
    let output = Arc::new(FPatchOutput::new(8, 1.0));
    let mut input = FPatchInput::new(Some(Arc::clone(&output)));
    assert_eq!(input.push_audio(Some(&[1.0, 2.0, 3.0]), 3), 3);
    let mut popped = vec![0.0f32; 2];
    assert_eq!(output.pop_audio(&mut popped, 2, false), 2);
    assert!(close(popped[0], 1.0));
    assert!(close(popped[1], 2.0));
    let mixer = FPatchMixer::new();
    let mut mixer_input = mixer.add_new_input(8, 1.0);
    assert_eq!(
        mixer_input.push_audio(Some(&[0.5, 0.25, 0.125, 0.0625]), 4),
        4
    );
    let mut mixed = vec![0.0f32; 4];
    assert_eq!(mixer.pop_audio(&mut mixed, 4, false), 4);
    assert!(close(mixed[0], 0.5));
    assert!(close(mixed[3], 0.0625));
    assert_eq!(mixer.num(), 1);
    mixer.remove_patch(&mixer_input);
    assert_eq!(mixer.num(), 0);
    let splitter = FPatchSplitter::new();
    let split_output = splitter.add_new_patch(4, 1.0);
    assert_eq!(splitter.push_audio(Some(&[0.5, -0.5, 0.25, -0.25]), 4), 4);
    let mut split_popped = vec![0.0f32; 4];
    assert_eq!(split_output.pop_audio(&mut split_popped, 4, false), 4);
    assert!(close(split_popped[1], -0.5));
    Ok(())
}

/// Verify WAV channel masks, common formats and pretty printing.
fn wav_format_utils() -> Result<(), String> {
    use signal_processing::audio_channel_utils::EAudioMixerChannel;
    use signal_processing::wav_format_utils;
    let mask = wav_format_utils::channel_mask_to_mixer_channels(0x3);
    assert_eq!(
        mask,
        vec![
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight
        ]
    );
    assert_eq!(wav_format_utils::mixer_channels_to_channel_mask(&mask), 0x3);
    assert_eq!(wav_format_utils::lex_to_string_common_format(0x3), "Stereo");
    assert_eq!(
        wav_format_utils::num_channels_to_common_channel_mask(2),
        Some(0x3)
    );
    assert_eq!(
        wav_format_utils::num_channels_to_mixer_channels_ref(2),
        mask.as_slice()
    );
    assert_eq!(
        wav_format_utils::channel_mask_to_mixer_channel(0x200),
        EAudioMixerChannel::SideLeft
    );
    assert_eq!(
        wav_format_utils::lex_to_string_wav_channel_mask(0x200),
        "UE_SPEAKER_SIDE_LEFT"
    );
    assert_eq!(
        wav_format_utils::make_pretty_short_string_channels(&mask),
        "FL, FR"
    );
    let mut channels = Vec::new();
    assert!(wav_format_utils::channel_id_to_mixer_channels(
        &["FrontLeft", "SideRight"],
        &mut channels
    ));
    let mut names = Vec::new();
    wav_format_utils::mixer_channel_to_channel_ids(&channels, &mut names);
    assert_eq!(names, vec!["FrontLeft", "SideRight"]);
    let speakers = wav_format_utils::channel_mask_to_speakers(0x3);
    assert_eq!(
        speakers,
        vec![
            wav_format_utils::EAudioSpeakers::FrontLeft,
            wav_format_utils::EAudioSpeakers::FrontRight
        ]
    );
    assert_eq!(wav_format_utils::speakers_to_channel_mask(&speakers), 0x3);
    let mut converted = Vec::new();
    assert!(wav_format_utils::mixer_channels_to_speakers(
        &mask,
        &mut converted
    ));
    assert_eq!(converted, speakers);
    assert_eq!(
        wav_format_utils::speakers_to_mixer_channels(&speakers),
        vec![
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight
        ]
    );
    Ok(())
}

/// Verify audio channel ordering, weights and ambisonic weights.
fn audio_channel_utils() -> Result<(), String> {
    use signal_processing::audio_channel_utils::{
        EAudioMixerChannel, get_channel_type_at_index, get_channel_weight, get_channel_weights,
        get_first_order_ambisonic_channel_weights,
    };
    assert_eq!(
        get_channel_type_at_index(0),
        Some(EAudioMixerChannel::FrontLeft)
    );
    assert_eq!(
        get_channel_type_at_index(3),
        Some(EAudioMixerChannel::LowFrequency)
    );
    assert_eq!(get_channel_type_at_index(8), None);
    assert_eq!(EAudioMixerChannel::FrontLeft.to_string(), "FrontLeft");
    assert_eq!(
        EAudioMixerChannel::from_name("SideRight"),
        Some(EAudioMixerChannel::SideRight)
    );
    assert!(close(
        get_channel_weight(EAudioMixerChannel::LowFrequency),
        0.0
    ));
    assert!(close(
        get_channel_weight(EAudioMixerChannel::SideLeft),
        std::f32::consts::SQRT_2
    ));
    let weights = get_channel_weights(&[
        EAudioMixerChannel::FrontLeft,
        EAudioMixerChannel::LowFrequency,
    ]);
    assert_eq!(weights.len(), 2);
    assert!(close(weights[0], 1.0));
    assert!(close(weights[1], 0.0));
    assert_eq!(
        get_first_order_ambisonic_channel_weights(),
        vec![1.0, 0.0, 0.0, 0.0]
    );
    Ok(())
}

/// Verify channel mix matrix conversion and gain fades.
fn audio_channel_format_converter() -> Result<(), String> {
    use signal_processing::audio_channel_format_converter::{
        FBaseChannelFormatConverter, FChannelMixEntry, FInputFormat, FOutputFormat,
    };
    let entries = [
        FChannelMixEntry {
            input_channel_index: 0,
            output_channel_index: 0,
            gain: 0.5,
        },
        FChannelMixEntry {
            input_channel_index: 1,
            output_channel_index: 0,
            gain: 0.5,
        },
        FChannelMixEntry {
            input_channel_index: 0,
            output_channel_index: 1,
            gain: 1.0,
        },
    ];
    let mut converter = FBaseChannelFormatConverter::create_base_format_converter(
        FInputFormat { num_channels: 2 },
        FOutputFormat { num_channels: 2 },
        &entries,
        4,
    )
    .ok_or_else(|| "Converter creation failed".to_string())?;
    let input = vec![vec![1.0f32, 2.0, 3.0, 4.0], vec![5.0, 6.0, 7.0, 8.0]];
    let mut output = Vec::new();
    converter.process_audio(&input, &mut output);
    assert_eq!(output.len(), 2);
    assert_eq!(output[0], vec![3.0, 4.0, 5.0, 6.0]);
    assert_eq!(output[1], vec![1.0, 2.0, 3.0, 4.0]);
    converter.set_mix_gain(1, 0, 1.0, true);
    assert!(close(converter.get_target_mix_gain(1, 0), 1.0));
    converter.process_audio(&input, &mut output);
    assert!(close(output[0][0], 3.0));
    assert!(close(output[0][3], 10.0));
    assert!(close(converter.get_target_mix_gain(1, 0), 1.0));
    converter.set_output_gain(0.5, false);
    assert!(close(converter.get_target_output_gain(), 0.5));
    assert!(
        FBaseChannelFormatConverter::create_base_format_converter(
            FInputFormat { num_channels: 0 },
            FOutputFormat { num_channels: 1 },
            &entries,
            4,
        )
        .is_none()
    );
    Ok(())
}

/// Verify audio debugging threshold helpers accept quiet buffers.
fn audio_debugging_utilities() -> Result<(), String> {
    break_when_audible(&[0.0f32; 4]);
    break_when_audible(&[0.001f32; 4]);
    break_when_too_loud(&[0.0f32; 4]);
    break_when_too_loud(&[0.001f32; 4]);
    Ok(())
}

/// Verify slot page carving, trimming and per-table cache handoff.
fn audio_buffer_slot_pool() -> Result<(), String> {
    let mut pages = FAudioBufferSlotPages::new(1, 64);
    assert_eq!(pages.get_slot_bytes(), 16);
    assert_eq!(pages.get_slots_per_page(), 4);
    let page = pages.allocate_page();
    assert_eq!(page.len(), 64);
    pages.add_page(page);
    assert_eq!(pages.get_num_pages(), 1);
    let mut slots = Vec::new();
    assert_eq!(pages.carve(3, &mut slots), 3);
    assert_eq!(slots, vec![0, 1, 2]);
    assert_eq!(pages.carve(2, &mut slots), 1);
    assert_eq!(slots, vec![0, 1, 2, 3]);
    assert_eq!(pages.carve(1, &mut slots), 0);
    assert_eq!(pages.get_num_carved(), 4);
    assert!(!pages.trim(3));
    assert_eq!(pages.get_num_pages(), 1);
    assert!(pages.trim(4));
    assert_eq!(pages.get_num_pages(), 0);
    assert_eq!(pages.get_num_carved(), 0);
    let mut cache = FAudioBufferSlotCache::new();
    assert_eq!(cache.pop(), None);
    cache.push(1);
    cache.push(2);
    cache.append(&[3, 4]);
    assert_eq!(cache.num(), 4);
    let mut excess = Vec::new();
    cache.take_excess(2, &mut excess);
    assert_eq!(excess, vec![1, 2]);
    assert_eq!(cache.num(), 2);
    assert_eq!(cache.pop(), Some(4));
    assert_eq!(cache.pop(), Some(3));
    assert_eq!(cache.pop(), None);
    cache.push(5);
    let mut all = Vec::new();
    cache.take_all(&mut all);
    assert_eq!(all, vec![5]);
    assert_eq!(cache.num(), 0);
    Ok(())
}

/// Verify buffer diagnostics detect denormals, infinities and NaNs.
fn buffer_diagnostics() -> Result<(), String> {
    let denormal = f32::from_bits(1);
    assert!(denormal > 0.0);
    assert!(signal_processing::buffer_diagnostics::is_denormalized(
        denormal
    ));
    assert!(!signal_processing::buffer_diagnostics::is_denormalized(0.0));
    let buffer = [0.0f32, f32::INFINITY, f32::NAN, denormal];
    assert_eq!(find_denormalized(&buffer), Some(3));
    assert_eq!(find_infinity(&buffer), Some(1));
    assert_eq!(find_nan(&buffer), Some(2));
    let mut failed = ECheckBufferFlags::NONE;
    assert!(!check_buffer(&buffer, ECheckBufferFlags::NAN, &mut failed));
    assert_eq!(failed, ECheckBufferFlags::NAN);
    assert!(!check_buffer(
        &buffer,
        ECheckBufferFlags::INFINITY,
        &mut failed
    ));
    assert_eq!(failed, ECheckBufferFlags::INFINITY);
    assert!(!check_buffer(
        &buffer,
        ECheckBufferFlags::DENORMALIZED,
        &mut failed
    ));
    assert_eq!(failed, ECheckBufferFlags::DENORMALIZED);
    assert!(!check_buffer(&buffer, ECheckBufferFlags::ALL, &mut failed));
    assert_eq!(failed, ECheckBufferFlags::INFINITY);
    assert!(!check_buffer(
        &buffer,
        ECheckBufferFlags::INFINITY | ECheckBufferFlags::NAN,
        &mut failed
    ));
    assert_eq!(failed, ECheckBufferFlags::INFINITY);
    assert!(check_buffer(
        &[0.0f32, 1.0],
        ECheckBufferFlags::ALL,
        &mut failed
    ));
    assert!(failed.is_empty());
    assert_eq!(
        signal_processing::buffer_diagnostics::to_delimited_string(
            ECheckBufferFlags::INFINITY | ECheckBufferFlags::DENORMALIZED
        ),
        "Infinity|Denormalized"
    );
    Ok(())
}

/// Verify channel extraction and iteration from an interleaved view.
fn deinterleave_view() -> Result<(), String> {
    let interleaved = [1.0f32, 10.0, 2.0, 20.0, 3.0, 30.0];
    let view = TDeinterleaveView::new(&interleaved, 2);
    assert_eq!(view.get_num_channels(), 2);
    assert_eq!(view.get_num_elements_per_channel(), 3);
    let channels: Vec<_> = view.begin().collect();
    assert_eq!(channels.len(), 2);
    assert_eq!(channels[0].channel_index, 0);
    assert_eq!(channels[0].values, vec![1.0, 2.0, 3.0]);
    assert_eq!(channels[1].channel_index, 1);
    assert_eq!(channels[1].values, vec![10.0, 20.0, 30.0]);
    assert_eq!(view.end().get_channel_index(), None);
    let mut channel = Vec::new();
    view.fill_channel(1, &mut channel);
    assert_eq!(channel, vec![10.0, 20.0, 30.0]);
    let auto_view = TAutoDeinterleaveView::new(&interleaved, 2);
    let auto_channels: Vec<_> = auto_view.into_iter().collect();
    assert_eq!(auto_channels.len(), 2);
    assert_eq!(auto_channels[0].values, vec![1.0, 2.0, 3.0]);
    Ok(())
}

/// Verify sliding-buffer retention, overlapping windows and flushed zero padding.
fn sliding_window() -> Result<(), String> {
    let mut buffer = TSlidingBuffer::<f32>::new(4, 2);
    let new_buffer = [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let windows: Vec<Vec<f32>> = TSlidingWindow::new(&buffer, &new_buffer, false)
        .windows()
        .collect();
    assert_eq!(
        windows,
        vec![vec![1.0, 2.0, 3.0, 4.0], vec![3.0, 4.0, 5.0, 6.0]]
    );
    buffer.store_for_future_windows(&new_buffer);
    assert_eq!(buffer.get_storage(), &[5.0, 6.0, 7.0]);
    let next_buffer = [8.0f32, 9.0, 10.0, 11.0];
    let next_windows: Vec<Vec<f32>> = TSlidingWindow::new(&buffer, &next_buffer, false)
        .windows()
        .collect();
    assert_eq!(
        next_windows,
        vec![vec![5.0, 6.0, 7.0, 8.0], vec![7.0, 8.0, 9.0, 10.0]]
    );
    let flush_buffer = TSlidingBuffer::<f32>::new(4, 2);
    let flushed: Vec<Vec<f32>> =
        TSlidingWindow::new(&flush_buffer, &[1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0], true)
            .windows()
            .collect();
    assert_eq!(
        flushed,
        vec![
            vec![1.0, 2.0, 3.0, 4.0],
            vec![3.0, 4.0, 5.0, 6.0],
            vec![5.0, 6.0, 7.0, 0.0],
        ]
    );
    Ok(())
}

/// Verify event quantization durations and queued bar/BPM notifications.
fn event_quantizer() -> Result<(), String> {
    let mut quantizer = FEventQuantizer::new();
    let settings = FEventQuantizationSettings {
        sample_rate: 48000,
        num_channels: 2,
        beats_per_minute: 120.0,
        beats_per_bar: 4,
        global_quantization: EEventQuantization::Bar,
        beat_division: 4,
    };
    quantizer.set_quantization_settings(settings);
    assert_eq!(quantizer.get_bpm(), 120.0);
    assert_eq!(quantizer.get_beat_division(), 4);
    assert_eq!(quantizer.get_duration_in_frames(1, 0.0), 96000);
    let fired_offsets = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let captured_offsets = std::sync::Arc::clone(&fired_offsets);
    quantizer.enqueue_event(
        EEventQuantization::Bar,
        Box::new(move |_quantizer, offset| {
            if let Ok(mut offsets) = captured_offsets.lock() {
                offsets.push(offset);
            }
        }),
    );
    quantizer.notify_events(1);
    let offsets = fired_offsets
        .lock()
        .map(|offsets| offsets.clone())
        .unwrap_or_default();
    assert_eq!(offsets, vec![0]);
    assert!((quantizer.get_playback_time_seconds() - 1.0 / 48000.0).abs() < 1.0e-9);
    quantizer.set_bpm(60.0);
    quantizer.notify_events(96000);
    assert_eq!(quantizer.get_bpm(), 60.0);
    assert_eq!(quantizer.get_duration_in_frames(1, 0.0), 192000);
    assert!((quantizer.get_playback_time_seconds() - 2.0).abs() < 1.0e-6);
    Ok(())
}

/// Verify deinterleave conversion for stereo and mono upmix inputs.
fn convert_deinterleave() -> Result<(), String> {
    let params = FConvertDeinterleaveParams {
        num_input_channels: 2,
        num_output_channels: 2,
        mono_upmix_method: signal_processing::channel_map::EChannelMapMonoUpmixMethod::EqualPower,
    };
    let Some(converter) = create_convert_deinterleave(&params) else {
        return Err("Failed to create stereo deinterleave converter".into());
    };
    let input = [1.0f32, 2.0, 3.0, 4.0];
    let mut output = vec![vec![0.0f32; 2], vec![0.0f32; 2]];
    converter.process_audio(&input, &mut output);
    assert_eq!(output, vec![vec![1.0, 3.0], vec![2.0, 4.0]]);
    let mono_params = FConvertDeinterleaveParams {
        num_input_channels: 1,
        num_output_channels: 2,
        mono_upmix_method: signal_processing::channel_map::EChannelMapMonoUpmixMethod::FullVolume,
    };
    let Some(mono_converter) = create_convert_deinterleave(&mono_params) else {
        return Err("Failed to create mono deinterleave converter".into());
    };
    let mono_input = [0.5f32, 0.25];
    let mut mono_output = vec![vec![0.0f32; 2], vec![0.0f32; 2]];
    mono_converter.process_audio(&mono_input, &mut mono_output);
    assert_eq!(mono_output, vec![vec![0.5, 0.25], vec![0.5, 0.25]]);
    let invalid = FConvertDeinterleaveParams {
        num_input_channels: 0,
        num_output_channels: 2,
        ..FConvertDeinterleaveParams::default()
    };
    assert!(create_convert_deinterleave(&invalid).is_none());
    Ok(())
}

/// Verify aligned block buffer push, remove, rollover inspection and capacity limits.
fn aligned_block_buffer() -> Result<(), String> {
    let mut buffer = FAlignedBlockBuffer::new(8, 4, 16);
    assert_eq!(buffer.get_sample_capacity(), 8);
    assert_eq!(buffer.get_max_num_inspect_samples(), 4);
    buffer.add_samples(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0], 9);
    assert_eq!(buffer.get_num_available(), 8);
    assert_eq!(buffer.inspect_samples(4, 0), vec![1.0, 2.0, 3.0, 4.0]);
    assert_eq!(buffer.inspect_samples(4, 4), vec![5.0, 6.0, 7.0, 8.0]);
    buffer.remove_samples(4);
    buffer.add_samples(&[9.0, 10.0, 11.0, 12.0], 4);
    assert_eq!(buffer.get_num_available(), 8);
    assert_eq!(
        buffer.inspect_samples(8, 0),
        vec![5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0]
    );
    assert_eq!(buffer.get_max_num_inspect_samples(), 8);
    buffer.remove_samples(8);
    assert_eq!(buffer.get_num_available(), 0);
    buffer.add_zeros(4);
    assert_eq!(buffer.get_num_available(), 4);
    assert_eq!(buffer.inspect_samples(4, 0), vec![0.0; 4]);
    buffer.remove_samples(8);
    assert_eq!(buffer.get_num_available(), 0);
    buffer.clear_samples();
    assert_eq!(buffer.get_num_available(), 0);
    Ok(())
}

/// Verify sample buffer metadata, conversions, mixing, padding and interpolation.
fn sample_buffer() -> Result<(), String> {
    let pcm16: FSampleBuffer = FSampleBuffer::from_buffer(&[0.5f32, -0.5], 2, 48000);
    assert_eq!(pcm16.get_num_samples(), 2);
    assert_eq!(pcm16.get_num_frames(), 1);
    assert_eq!(pcm16.get_num_channels(), 2);
    assert_eq!(pcm16.get_sample_rate(), 48000);
    assert_eq!(pcm16.get_data(), &[16383, -16383]);
    let mut float_buffer = TSampleBuffer::<f32>::from_buffer(&[0.0f32, 10.0, 20.0, 30.0], 1, 1000);
    assert_eq!(float_buffer.get_num_frames(), 4);
    assert!((float_buffer.get_sample_duration() - 0.004).abs() < 1.0e-6);
    let mut frame = [0.0f32; 1];
    assert_eq!(
        float_buffer.get_audio_frame_at_fractional_index(1.5, &mut frame),
        1.5
    );
    assert_eq!(frame[0], 15.0);
    float_buffer.get_audio_frame_at_phase(0.25, &mut frame);
    assert_eq!(frame[0], 10.0);
    float_buffer.get_audio_frame_at_time(0.001, &mut frame);
    assert_eq!(frame[0], 10.0);
    float_buffer.clamp(0.5);
    assert_eq!(float_buffer.get_data()[2], 0.5);
    let mut mixed = TSampleBuffer::<f32>::from_buffer(&[1.0f32, 2.0, 3.0, 4.0], 2, 48000);
    mixed.mix_buffer_to_channels(3);
    assert_eq!(mixed.get_num_frames(), 2);
    assert_eq!(mixed.get_num_channels(), 3);
    assert_eq!(mixed.get_data(), &[1.0, 2.0, 0.0, 3.0, 4.0, 0.0]);
    let mut padded = TSampleBuffer::<f32>::from_buffer(&[1.0f32; 6], 2, 48000);
    padded.zero_pad(0);
    assert_eq!(padded.get_num_frames(), 4);
    assert_eq!(padded.get_num_samples(), 8);
    padded.set_num_frames(1);
    assert_eq!(padded.get_num_samples(), 2);
    padded.reset();
    assert_eq!(padded.get_num_frames(), 0);
    Ok(())
}

/// Verify grain envelope generation and endpoint-safe interpolation.
fn grain_envelope() -> Result<(), String> {
    let mut triangle = Vec::new();
    grain_envelope::grain::generate_envelope_data(
        &mut triangle,
        5,
        grain_envelope::grain::EEnvelope::Triangle,
    );
    assert_eq!(triangle, vec![0.0, 0.5, 1.0, 0.5, 0.0]);
    assert!(close(grain_envelope::grain::get_value(&triangle, 0.5), 1.0));
    assert!(close(grain_envelope::grain::get_value(&triangle, 1.0), 0.0));
    let mut hann = Vec::new();
    grain_envelope::grain::generate_envelope_data(
        &mut hann,
        5,
        grain_envelope::grain::EEnvelope::Hann,
    );
    assert!(close(hann[0], 0.0));
    assert!(close(hann[2], 1.0));
    assert!(close(hann[4], 0.0));
    let mut gaussian = Vec::new();
    grain_envelope::grain::generate_envelope_data(
        &mut gaussian,
        32,
        grain_envelope::grain::EEnvelope::Gaussian,
    );
    assert!(
        gaussian
            .iter()
            .all(|sample| sample.is_finite() && (0.0..=1.0).contains(sample))
    );
    assert_eq!(grain_envelope::grain::get_value(&Vec::new(), 0.5), 0.0);
    Ok(())
}

/// Verify parameter interpolation, initialization and reset behavior.
fn param_interpolator() -> Result<(), String> {
    let mut param = FParam::new();
    assert!(close(param.get_value(), 0.0));
    param.set_value(10.0, 0);
    assert!(close(param.get_value(), 10.0));
    param.set_value(20.0, 5);
    assert!(close(param.get_target(), 20.0));
    for expected in [12.0f32, 14.0, 16.0, 18.0, 20.0] {
        assert!(close(param.update(), expected));
    }
    param.init();
    param.set_value(5.0, 3);
    assert!(close(param.get_value(), 5.0));
    param.set_value(10.0, 4);
    assert!(close(param.update(), 6.25));
    param.reset();
    assert!(close(param.get_value(), 10.0));
    assert!(close(param.update(), 10.0));
    Ok(())
}

/// Verify Viterbi decoding and empty sequence behavior.
fn viterbi() -> Result<(), String> {
    let observations = FTestObservations {
        emissions: vec![[0.0, 0.0], [-5.0, 0.0]],
    };
    let initial = FTestInitial {
        initial: [0.0, -10.0],
    };
    let transitions = FTestTransitions;
    assert_eq!(
        FViterbi::decode(&observations, &initial, &transitions),
        vec![0, 1]
    );
    let empty = FTestObservations {
        emissions: Vec::new(),
    };
    assert!(FViterbi::decode(&empty, &initial, &transitions).is_empty());
    Ok(())
}

/// Verify loudness analysis window hop tuning.
fn lkfs_utils() -> Result<(), String> {
    assert_eq!(tune_sliding_window_hop_size(480, 1024), (480, 1));
    assert_eq!(tune_sliding_window_hop_size(1024, 2048), (512, 2));
    assert_eq!(tune_sliding_window_hop_size(1024, 1024), (256, 4));
    assert_eq!(tune_sliding_window_hop_size(0, 1024), (0, 0));
    Ok(())
}

/// Run all audio algorithm checks.
pub fn run() -> Result<(), String> {
    circular_audio_buffer().map_err(|e| format!("Circular audio buffer: {e}"))?;
    interpolated_linear_pitch_shifter()
        .map_err(|e| format!("Interpolated linear pitch shifter: {e}"))?;
    multichannel_buffer().map_err(|e| format!("Multichannel buffer: {e}"))?;
    sample_buffer().map_err(|e| format!("Sample buffer: {e}"))?;
    sliding_window().map_err(|e| format!("Sliding window: {e}"))?;
    aligned_block_buffer().map_err(|e| format!("Aligned block buffer: {e}"))?;
    buffer_diagnostics().map_err(|e| format!("Buffer diagnostics: {e}"))?;
    audio_buffer_slot_pool().map_err(|e| format!("Audio buffer slot pool: {e}"))?;
    audio_debugging_utilities().map_err(|e| format!("Audio debugging utilities: {e}"))?;
    audio_channel_format_converter().map_err(|e| format!("Audio channel format converter: {e}"))?;
    audio_channel_utils().map_err(|e| format!("Audio channel utils: {e}"))?;
    wav_format_utils().map_err(|e| format!("WAV format utils: {e}"))?;
    multithreaded_patching().map_err(|e| format!("Multithreaded patching: {e}"))?;
    spcap_panning().map_err(|e| format!("SPCAP panning: {e}"))?;
    spherical_harmonic_calculator().map_err(|e| format!("Spherical harmonic calculator: {e}"))?;
    constant_q().map_err(|e| format!("Constant Q: {e}"))?;
    directed_graph_algo().map_err(|e| format!("Directed graph algorithms: {e}"))?;
    checked_audio_buffer().map_err(|e| format!("Checked audio buffer: {e}"))?;
    convolution_algorithm_factory().map_err(|e| format!("Convolution algorithm: {e}"))?;
    convert_deinterleave().map_err(|e| format!("Convert deinterleave: {e}"))?;
    deinterleave_view().map_err(|e| format!("Deinterleave view: {e}"))?;
    event_quantizer().map_err(|e| format!("Event quantizer: {e}"))?;
    grain_envelope().map_err(|e| format!("Grain envelope: {e}"))?;
    param_interpolator().map_err(|e| format!("Parameter interpolation: {e}"))?;
    viterbi().map_err(|e| format!("Viterbi: {e}"))?;
    lkfs_utils().map_err(|e| format!("LKFS utilities: {e}"))?;
    Ok(())
}
