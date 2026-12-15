use signal_processing::circular_audio_buffer::TCircularAudioBuffer;
use signal_processing::grain_envelope;
use signal_processing::interpolated_linear_pitch_shifter::FLinearPitchShifter;
use signal_processing::lkfs_utils::tune_sliding_window_hop_size;
use signal_processing::multichannel_buffer;
use signal_processing::param_interpolator::FParam;
use signal_processing::viterbi::{
    FViterbi, IViterbiInitialProbability, IViterbiObservations, IViterbiTransitionProbability,
};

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
    grain_envelope().map_err(|e| format!("Grain envelope: {e}"))?;
    param_interpolator().map_err(|e| format!("Parameter interpolation: {e}"))?;
    viterbi().map_err(|e| format!("Viterbi: {e}"))?;
    lkfs_utils().map_err(|e| format!("LKFS utilities: {e}"))?;
    Ok(())
}
