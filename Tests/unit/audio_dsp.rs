#![allow(clippy::excessive_precision)]
use signal_processing::all_pass_fractional_delay::FAllPassFractionalDelay;
use signal_processing::audio_buffer_distance_attenuation as attenuation;
use signal_processing::audio_fft::EWindowType;
use signal_processing::audio_linear_curve::FLinearCurve;
use signal_processing::biquad::FBiquad;
use signal_processing::block_correlator::{FBlockCorrelator, FBlockCorrelatorSettings};
use signal_processing::block_iir_filter::TBlockIIRFilter;
use signal_processing::buffer_one_pole_lpf::FBufferOnePoleLPF;
use signal_processing::delay::FDelay;
use signal_processing::delay_stereo::FDelayStereo;
use signal_processing::dsp;
use signal_processing::dynamic_state_variable_filter::{
    EDynamicFilterType, FDynamicStateVariableFilter,
};
use signal_processing::dynamics_processor::FDynamicsProcessor;
use signal_processing::envelope::FEnvelope;
use signal_processing::envelope_follower as follower;
use signal_processing::fft_algorithm::{EFFTScaling, IFFTAlgorithm};
use signal_processing::filter::{EBiquadFilter, FBiquadFilter};
use signal_processing::integer_delay::FIntegerDelay;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};
use signal_processing::modulation_matrix::{FModulationMatrix, FPatch};
use signal_processing::passive_filter;
use signal_processing::reference_delay_estimator::{FReferenceDelayEstimator, FSettings};
use signal_processing::voice_processing::{
    FMovingAverager, FMovingVectorAverager, FSilenceDetection, FSlowAdaptiveGainControl,
};
use signal_processing::wave_table_osc::{EWaveTable, FWaveTableOsc};
use std::cell::RefCell;
use std::rc::Rc;

/// Assert that two finite values agree within the given tolerance.
fn close(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "expected {expected}, got {actual}"
    );
}

/// Exercise the standalone DSP helpers and easing classes.
fn dsp_helpers() -> Result<(), String> {
    close(
        dsp::convert_to_linear(dsp::convert_to_decibels(0.5)),
        0.5,
        1.0e-6,
    );
    close(dsp::fast_tanh(1.0), 28.0 / 36.0, 1.0e-6);
    let (left, right) = dsp::get_stereo_pan(0.0);
    close(left, 0.75, 1.0e-6);
    close(right, 0.75, 1.0e-6);
    let mut left = 0.75;
    let mut right = 0.25;
    dsp::encode_mid_side(&mut left, &mut right);
    close(left, 1.0, 1.0e-6);
    close(right, 0.5, 1.0e-6);
    dsp::decode_mid_side(&mut left, &mut right);
    close(left, 0.75, 1.0e-6);
    close(right, 0.25, 1.0e-6);
    let mut location = 0.0;
    let mut value = 0.0;
    assert!(dsp::quadratic_peak_interpolation(
        [1.0, 2.0, 1.0],
        &mut location,
        &mut value
    ));
    close(location, 0.0, 1.0e-6);
    close(value, 2.0, 1.0e-6);
    let frequency = dsp::get_log_frequency_clamped(0.5, [0.0, 1.0], [20.0, 20000.0]);
    close(frequency, (20.0f64 * 20000.0).sqrt() as f32, 1.0e-2);
    let mapped = dsp::get_linear_frequency_clamped(frequency, [0.0, 1.0], [20.0, 20000.0]);
    close(mapped, 0.5, 1.0e-4);
    let q = 2.0;
    close(
        dsp::get_q_from_bandwidth(dsp::get_bandwidth_from_q(q)),
        q,
        1.0e-4,
    );
    let mut ease = dsp::FExponentialEase::new(0.0, 0.5, 0.001);
    ease.set_value(1.0, false);
    close(ease.get_next_value(), 0.5, 1.0e-6);
    close(ease.get_next_value(), 0.75, 1.0e-6);
    close(ease.get_next_value_ticks(2), 0.9375, 1.0e-6);
    ease.set_value(1.0, true);
    assert!(ease.is_done());
    let mut linear = dsp::FLinearEase::new();
    linear.set_value(0.0, 0.0);
    linear.set_value_range(0.0, 1.0, 0.01);
    close(linear.get_next_value(), 0.0, 1.0e-6);
    close(linear.get_next_value(), 1.0 / 441.0, 1.0e-5);
    let mut osc = dsp::FSinOsc2DRotation::new(0.0);
    let mut buffer = [0.0f32; 8];
    osc.generate_buffer(48000.0, 1000.0, &mut buffer);
    let increment = 2.0 * std::f32::consts::PI * 1000.0 / 48000.0;
    for (index, sample) in buffer.iter().enumerate() {
        close(*sample, (index as f32 * increment).sin(), 2.0e-5);
    }
    Ok(())
}

/// Compute biquad coefficients independently from the UE formulas.
fn reference_biquad(
    filter_type: EBiquadFilter,
    sample_rate: f32,
    frequency: f32,
    bandwidth: f32,
    gain_db: f32,
) -> [f32; 5] {
    let omega = 2.0 * std::f32::consts::PI * frequency / sample_rate;
    let sn = omega.sin();
    let cs = omega.cos();
    let alpha = sn * (0.5 * std::f32::consts::LN_2 * bandwidth * omega / sn).sinh();
    let (a0, a1, a2, b0, b1, b2) = match filter_type {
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
            let amp = 10.0f32.powf(gain_db / 40.0);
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
            let amp = 10.0f32.powf(gain_db / 40.0);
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
            let amp = 10.0f32.powf(gain_db / 40.0);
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
            let lambda = 1.0 / (std::f32::consts::PI * frequency / sample_rate).tan();
            let one_over_q = 2.0 * alpha / sn;
            let scaled = std::f32::consts::SQRT_2 * lambda * one_over_q;
            let lambda_sq = lambda * lambda;
            let gain = 1.0 / (1.0 + scaled + lambda_sq);
            (
                gain,
                2.0 * gain,
                gain,
                1.0,
                2.0 * gain * (1.0 - lambda_sq),
                gain * (1.0 - scaled + lambda_sq),
            )
        }
        EBiquadFilter::ButterworthHighPass => {
            let lambda = (std::f32::consts::PI * frequency / sample_rate).tan();
            let one_over_q = 2.0 * alpha / sn;
            let scaled = std::f32::consts::SQRT_2 * lambda * one_over_q;
            let lambda_sq = lambda * lambda;
            let gain = 1.0 / (1.0 + scaled + lambda_sq);
            (
                gain,
                -2.0 * gain,
                gain,
                1.0,
                -(-2.0 * gain) * (lambda_sq - 1.0),
                gain * (1.0 - scaled + lambda_sq),
            )
        }
    };
    if b0.is_finite() {
        [a0 / b0, a1 / b0, a2 / b0, b1 / b0, b2 / b0]
    } else {
        [0.0; 5]
    }
}

/// Compare every biquad shape's coefficients and impulse response with reference math.
fn biquad_parity() -> Result<(), String> {
    let shapes = [
        EBiquadFilter::Lowpass,
        EBiquadFilter::Highpass,
        EBiquadFilter::Bandpass,
        EBiquadFilter::Notch,
        EBiquadFilter::ParametricEQ,
        EBiquadFilter::HighShelf,
        EBiquadFilter::LowShelf,
        EBiquadFilter::AllPass,
        EBiquadFilter::ButterworthLowPass,
        EBiquadFilter::ButterworthHighPass,
    ];
    for shape in shapes {
        let expected = reference_biquad(shape, 48000.0, 1000.0, 1.0, 6.0);
        let mut filter = FBiquadFilter::new();
        filter.init(48000.0, 1, shape, 1000.0, 1.0, 6.0);
        let actual = filter
            .get_coefficients()
            .ok_or("Biquad coefficients were not installed")?;
        for (index, value) in actual.iter().enumerate() {
            close(*value, expected[index], 1.0e-5);
        }
        let mut input = [0.0f32; 16];
        input[0] = 1.0;
        let mut output = [0.0f32; 16];
        filter.process_audio(&input, &mut output);
        let [a0, a1, a2, b1, b2] = expected;
        let mut x1 = 0.0;
        let mut x2 = 0.0;
        let mut y1 = 0.0;
        let mut y2 = 0.0;
        for (index, sample) in input.iter().enumerate() {
            let y = a0 * *sample + a1 * x1 + a2 * x2 - b1 * y1 - b2 * y2;
            x2 = x1;
            x1 = *sample;
            y2 = y1;
            y1 = y;
            close(output[index], y, 1.0e-5);
        }
    }
    let mut lowpass = FBiquadFilter::new();
    lowpass.init(48000.0, 1, EBiquadFilter::Lowpass, 1000.0, 1.0, 0.0);
    let mut dc = [1.0f32, 0.0];
    lowpass.array_calculate_response_in_place(&mut dc);
    close(dc[0], 1.0, 1.0e-5);
    close(dc[1], 0.0, 1.0e-5);
    let mut highpass = FBiquadFilter::new();
    highpass.init(48000.0, 1, EBiquadFilter::Highpass, 1000.0, 1.0, 0.0);
    highpass.array_calculate_response_in_place(&mut dc);
    close(dc[0], 0.0, 1.0e-5);
    let mut legacy = FBiquad::new();
    close(legacy.process_audio(0.5), 0.5, 1.0e-6);
    legacy.a0 = 0.5;
    close(legacy.process_audio(2.0), 1.0, 1.0e-6);
    Ok(())
}

/// Compare the one-pole, interpolation and multi-pole synthesis filters.
fn one_pole_filters() -> Result<(), String> {
    let mut buffer_lpf = FBufferOnePoleLPF::new(0.5);
    let mut output = [0.0f32; 3];
    buffer_lpf.process_audio(&[1.0, 0.0, 0.0], &mut output);
    close(output[0], 0.5, 1.0e-6);
    close(output[1], 0.25, 1.0e-6);
    close(output[2], 0.125, 1.0e-6);
    let mut one_pole = signal_processing::filter::FOnePoleFilter::new();
    one_pole
        .init(48000.0, 1, 0, None)
        .map_err(|error| format!("Init one pole: {error}"))?;
    one_pole.set_frequency(1000.0);
    one_pole.update();
    let g = {
        let omega_digital = 2.0 * std::f32::consts::PI * 1000.0;
        let omega_analog = 2.0 * 48000.0 * dsp::fast_tan(0.5 * omega_digital / 48000.0);
        0.5 * omega_analog / 48000.0
    };
    let a0 = g / (1.0 + g);
    let mut out_frame = [0.0f32];
    one_pole.process_audio_frame(&[1.0], &mut out_frame);
    close(out_frame[0], a0, 1.0e-6);
    let mut response = [1.0f32, 0.0];
    one_pole.array_calculate_response_in_place(&mut response);
    close(response[0], 1.0, 1.0e-4);
    let mut state_variable = signal_processing::filter::FStateVariableFilter::new();
    state_variable
        .init(48000.0, 1, 0, None)
        .map_err(|error| format!("Init state variable: {error}"))?;
    state_variable.set_frequency(1000.0);
    state_variable.update();
    let final_q = dsp::lerp(0.5, 25.0, (1.5 - 1.0) / 9.0);
    let dampening = 0.5 / final_q;
    let input_scale = 1.0 / (1.0 + 2.0 * dampening * g + g * g);
    let hpf = input_scale;
    let bpf = dsp::fast_tanh(g * hpf);
    let lpf = g * bpf;
    state_variable.process_audio_frame(&[1.0], &mut out_frame);
    close(out_frame[0], lpf, 1.0e-6);
    let mut sv_response = [1.0f32, 0.0];
    state_variable.array_calculate_response_in_place(&mut sv_response);
    close(sv_response[0], 1.0, 1.0e-4);
    let mut ladder = signal_processing::filter::FLadderFilter::new();
    ladder
        .init(48000.0, 1, 0, None)
        .map_err(|error| format!("Init ladder: {error}"))?;
    ladder.set_frequency(1000.0);
    ladder.set_q(2.0);
    ladder.update();
    let mut ladder_response = [1.0f32, 0.0];
    ladder.array_calculate_response_in_place(&mut ladder_response);
    let ladder_k = 3.88 * (2.0 - 1.0) / 9.0 + 0.1;
    close(ladder_response[0], 1.0 / (ladder_k + 1.0), 1.0e-4);
    ladder.process_audio_frame(&[1.0], &mut out_frame);
    assert!(out_frame[0].is_finite());
    let mut lpf = FInterpolatedLPF::new();
    lpf.init(48000.0, 1);
    lpf.start_frequency_interpolation(1000.0, 1);
    let b1 = (-std::f32::consts::PI * (2.0 * 1000.0 / 48000.0)).exp();
    let mut lpf_output = [0.0f32; 4];
    lpf.process_audio_buffer(&[1.0, 0.0, 0.0, 0.0], &mut lpf_output, 4);
    let mut expected = 1.0 - b1;
    close(lpf_output[0], expected, 1.0e-6);
    for sample in &lpf_output[1..] {
        expected *= b1;
        close(*sample, expected, 1.0e-6);
    }
    let mut hpf = FInterpolatedHPF::new();
    hpf.init(48000.0, 1);
    hpf.start_frequency_interpolation(1000.0, 1);
    let g_tan = dsp::fast_tan(std::f32::consts::PI * 1000.0 / 48000.0);
    let hpf_a0 = g_tan / (1.0 + g_tan);
    let mut hpf_output = [0.0f32; 2];
    hpf.process_audio_buffer(&[1.0, 0.0], &mut hpf_output, 2);
    close(hpf_output[0], 1.0 - hpf_a0, 1.0e-6);
    let expected_second = -2.0 * hpf_a0 * (1.0 - hpf_a0);
    close(hpf_output[1], expected_second, 1.0e-6);
    Ok(())
}

/// Exercise integer and fractional delay lines, stereo routing and reset fades.
fn delay_lines() -> Result<(), String> {
    let mut integer = FIntegerDelay::new(12, 4, 32);
    let mut integer_out = [0.0f32; 6];
    integer.process_audio(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &mut integer_out);
    for (index, value) in [0.0f32, 0.0, 0.0, 0.0, 1.0, 2.0].iter().enumerate() {
        close(integer_out[index], *value, 1.0e-6);
    }
    let mut delay = FDelay::new();
    delay.init(48000.0, 0.01);
    delay.set_delay_samples(0.0);
    let input = [1.0f32, 2.0, 3.0, 4.0];
    let mut output = [0.0f32; 4];
    delay.process_audio_buffer(&input, &mut output);
    for (index, value) in input.iter().enumerate() {
        close(output[index], *value, 1.0e-6);
    }
    delay.reset();
    delay.set_delay_samples(2.0);
    let mut output = [0.0f32; 5];
    delay.process_audio_buffer(&[1.0, 0.0, 0.0, 0.0, 0.0], &mut output);
    for (index, value) in [0.0f32, 0.0, 1.0, 0.0, 0.0].iter().enumerate() {
        close(output[index], *value, 1.0e-6);
    }
    delay.reset();
    delay.set_delay_samples(1.5);
    let mut output = [0.0f32; 3];
    delay.process_audio_buffer(&[1.0, 0.0, 0.0], &mut output);
    close(output[0], 0.0, 1.0e-6);
    close(output[1], 0.5, 1.0e-6);
    close(output[2], 0.5, 1.0e-6);
    delay.set_output_attenuation_db(-6.0);
    delay.reset();
    delay.set_delay_samples(0.0);
    let mut attenuated = [0.0f32; 1];
    delay.process_audio_buffer(&[1.0], &mut attenuated);
    close(attenuated[0], 10.0f32.powf(-6.0 / 20.0), 1.0e-5);
    delay.reset_with_fade();
    let mut stereo = FDelayStereo::new();
    stereo.init(48000.0, 2, 0.05);
    stereo.set_dry_level(0.0);
    stereo.set_wet_level(1.0);
    stereo.set_feedback(0.0);
    stereo.set_delay_ratio(0.0);
    stereo.set_delay_time_msec(1.0);
    let frames = 60;
    let mut stereo_input = vec![0.0f32; frames * 2];
    stereo_input[0] = 1.0;
    let mut stereo_output = vec![0.0f32; frames * 2];
    stereo.process_audio(&stereo_input, &mut stereo_output);
    close(stereo_output[0], 0.0, 1.0e-6);
    let delay_samples = 1.0f32 * 48000.0 * 0.001;
    let fraction = delay_samples - delay_samples.trunc();
    close(stereo_output[48 * 2], 1.0 - fraction, 1.0e-6);
    close(stereo_output[48 * 2 + 1], 0.0, 1.0e-6);
    let mut all_pass = FAllPassFractionalDelay::new(8, 32);
    let mut all_pass_out = [0.0f32; 5];
    all_pass.process_audio(&[1.0, 0.0, 0.0, 0.0, 0.0], &[1.5; 5], &mut all_pass_out);
    for (index, value) in [0.0f32, 0.0, -0.2, 0.96, 0.192].iter().enumerate() {
        close(all_pass_out[index], *value, 1.0e-6);
    }
    Ok(())
}

/// Exercise ADSR and attack-decay envelope state machines.
fn envelopes() -> Result<(), String> {
    let mut envelope = FEnvelope::new();
    envelope
        .init(1000.0, 0, None, true)
        .map_err(|error| format!("Init envelope: {error}"))?;
    envelope.set_attack_time(10.0);
    envelope.set_decay_time(10.0);
    envelope.set_sustain_gain(0.5);
    envelope.set_release_time(10.0);
    envelope.start();
    assert_eq!(
        envelope.get_state(),
        signal_processing::envelope::EEnvelopeState::Attack
    );
    let tco = (-1.5f32).exp();
    let coefficient = (-(((1.0 + tco) / tco).ln()) / 10.0).exp();
    let offset = (1.0 + tco) * (1.0 - coefficient);
    let mut biased = 0.0;
    let first = envelope.generate(Some(&mut biased));
    close(first, offset, 1.0e-6);
    close(biased, offset - 0.5, 1.0e-6);
    for _ in 0..30 {
        envelope.generate(None);
        if envelope.get_state() == signal_processing::envelope::EEnvelopeState::Sustain {
            break;
        }
    }
    assert_eq!(
        envelope.get_state(),
        signal_processing::envelope::EEnvelopeState::Sustain
    );
    close(envelope.generate(None), 0.5, 1.0e-6);
    envelope.stop();
    assert_eq!(
        envelope.get_state(),
        signal_processing::envelope::EEnvelopeState::Release
    );
    for _ in 0..40 {
        envelope.generate(None);
    }
    assert!(envelope.is_done());
    let mut ad_envelope = FEnvelope::new();
    ad_envelope
        .init(1000.0, 0, None, true)
        .map_err(|error| format!("Init AD envelope: {error}"))?;
    ad_envelope.set_attack_time(10.0);
    ad_envelope.set_decay_time(10.0);
    ad_envelope.set_sustain_gain(0.0);
    ad_envelope.start();
    let mut last_value = 0.0;
    for _ in 0..400 {
        last_value = ad_envelope.generate(None);
    }
    assert!(
        ad_envelope.is_done(),
        "AD envelope state {:?} value {last_value}",
        ad_envelope.get_state()
    );
    let mut attack_decay = signal_processing::envelope::FADEnvelope::new();
    attack_decay.init(1000);
    attack_decay.set_attack_time_seconds(0.01);
    attack_decay.set_decay_time_seconds(0.01);
    attack_decay.set_attack_curve_factor(1.0);
    attack_decay.set_decay_curve_factor(1.0);
    attack_decay.attack();
    let mut out = [9.0f32; 25];
    let mut finished = Vec::new();
    attack_decay.get_next_envelope_out_buffer(0, 25, &mut finished, &mut out);
    for (index, value) in out[..=10].iter().enumerate() {
        close(*value, index as f32 / 10.0, 1.0e-6);
    }
    for (offset, value) in out[11..=19].iter().enumerate() {
        close(*value, (offset + 1) as f32 / 10.0, 1.0e-6);
    }
    for value in &out[20..=24] {
        close(*value, 0.0, 1.0e-6);
    }
    assert_eq!(finished, vec![20]);
    let mut scalar = signal_processing::envelope::FADEnvelope::new();
    scalar.init(1000);
    scalar.set_attack_time_seconds(0.01);
    scalar.set_decay_time_seconds(0.01);
    scalar.set_attack_curve_factor(1.0);
    scalar.set_decay_curve_factor(1.0);
    scalar.attack();
    let mut values = Vec::new();
    let mut finished_scalar = Vec::new();
    for _ in 0..21 {
        let mut value = 99.0;
        scalar.get_next_envelope_out_scalar(0, 1, &mut finished_scalar, &mut value);
        values.push(value);
    }
    for (index, value) in values[..=9].iter().enumerate() {
        close(*value, index as f32 / 10.0, 1.0e-6);
    }
    close(values[10], 1.0, 1.0e-6);
    close(values[11], 0.9, 1.0e-6);
    close(values[19], 0.1, 1.0e-6);
    close(values[20], 0.0, 1.0e-6);
    assert_eq!(finished_scalar, vec![0]);
    Ok(())
}

/// Exercise attack/release, true peak and inline envelope followers.
fn envelope_followers() -> Result<(), String> {
    let timing = follower::FAttackRelease::new(48000.0, 10.0, 100.0, true);
    let attack = (-1000.0f32 * 1.00239343 / (10.0 * 48000.0)).exp();
    let release = (-1000.0f32 * 1.00239343 / (100.0 * 48000.0)).exp();
    close(timing.get_attack_time_samples(), attack, 1.0e-6);
    close(timing.get_release_time_samples(), release, 1.0e-6);
    let mut smoother = follower::FAttackReleaseSmoother::new(1000.0, 1, 10.0, 100.0, true);
    let input = [1.0f32, 0.25, -0.5, 1.0, 0.0, 0.0, 0.0, 0.0];
    let mut output = [0.0f32; 8];
    smoother.process_audio_out(&input, 8, &mut output);
    let attack_samples = smoother.get_envelope_values().len();
    assert_eq!(attack_samples, 1);
    let attack_factor = (-1000.0f32 * 1.00239343 / (10.0 * 1000.0)).exp();
    let release_factor = (-1000.0f32 * 1.00239343 / (100.0 * 1000.0)).exp();
    let mut prior = 0.0f32;
    for (index, sample) in input.iter().enumerate() {
        let diff = prior - *sample;
        prior = if prior <= *sample {
            attack_factor * diff + *sample
        } else {
            release_factor * diff + *sample
        };
        close(output[index], prior, 1.0e-6);
    }
    let mut mean_squared = follower::FMeanSquaredIIR::new(1000.0, 1, 10.0);
    let mut ms_output = [0.0f32; 2];
    mean_squared.process_audio(&[1.0, 0.0], 2, &mut ms_output);
    let alpha = (-1000.0f32 / (1000.0 * 10.0)).exp();
    let beta = 1.0 - alpha;
    close(ms_output[0], beta, 1.0e-6);
    close(ms_output[1], beta * alpha, 1.0e-6);
    let mut fir = follower::FMeanSquaredFIR::new(1000.0, 1, 5.0);
    let mut fir_output = [0.0f32; 6];
    fir.process_audio(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 6, &mut fir_output);
    for value in &fir_output[..5] {
        close(*value, 0.2, 1.0e-6);
    }
    close(fir_output[5], 0.0, 1.0e-6);
    let mut true_peak = follower::FTruePeak::new(1);
    let mut true_peak_output = [0.0f32; 4];
    true_peak.process_audio(&[1.0, 0.0, 0.0, 0.0], 4, &mut true_peak_output);
    close(true_peak_output[0], 1.0, 1.0e-6);
    close(true_peak_output[1], 0.0330810547, 1.0e-6);
    close(true_peak_output[2], 0.0582275391, 1.0e-6);
    close(true_peak_output[3], 0.1015625, 1.0e-6);
    let mut true_peak_max = follower::FTruePeak::new(1);
    close(
        true_peak_max.process_audio_max(&[1.0, 0.0, 0.0, 0.0], 4),
        1.0,
        1.0e-6,
    );
    let params = follower::FEnvelopeFollowerInitParams {
        sample_rate: 1000.0,
        num_channels: 1,
        attack_time_msec: 10.0,
        release_time_msec: 100.0,
        mode: follower::EPeakMode::Peak,
        is_analog: true,
        analysis_window_msec: 5.0,
    };
    let mut env_follower = follower::FEnvelopeFollower::with_params(&params);
    let mut env_output = [0.0f32; 2];
    env_follower.process_audio(&[1.0, 0.0], 2, &mut env_output);
    close(env_output[0], 1.0 - attack_factor, 1.0e-5);
    close(env_output[1], release_factor * env_output[0], 1.0e-5);
    let decimated_params = follower::FDecimatedEnvelopeFollowerInitParams {
        envelope_follower_params: follower::FEnvelopeFollowerInitParams {
            num_channels: 2,
            ..params.clone()
        },
        decimation_factor: 2,
    };
    let mut decimated = follower::FDecimatedEnvelopeFollower::with_params(&decimated_params);
    decimated.process_audio(&[1.0f32, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0], 4);
    assert_eq!(decimated.get_decimation_factor(), 2);
    close(
        decimated.get_envelope_follower().get_sample_rate(),
        500.0,
        1.0e-6,
    );
    let inline_params = follower::FInlineEnvelopeFollowerInitParams {
        sample_rate: 1000.0,
        attack_time_msec: 10.0,
        release_time_msec: 100.0,
        mode: follower::EPeakMode::Peak,
        is_analog: true,
        analysis_window_msec: 5.0,
    };
    let mut inline = follower::FInlineEnvelopeFollower::new(&inline_params);
    close(inline.process_sample(1.0), 1.0 - attack_factor, 1.0e-5);
    let mut inline_buffer_out = [0.0f32; 2];
    inline.reset();
    inline.process_buffer(&[1.0, 0.0], 2, &mut inline_buffer_out);
    close(inline_buffer_out[0], 1.0 - attack_factor, 1.0e-5);
    close(
        inline_buffer_out[1],
        release_factor * inline_buffer_out[0],
        1.0e-5,
    );
    let ms_params = follower::FInlineEnvelopeFollowerInitParams {
        mode: follower::EPeakMode::MeanSquared,
        ..inline_params
    };
    let mut inline_ms = follower::FInlineEnvelopeFollower::new(&ms_params);
    let alpha_ms = (-1000.0f32 / (1000.0 * 5.0)).exp();
    let beta_ms = 1.0 - alpha_ms;
    close(
        inline_ms.process_sample(1.0),
        beta_ms * (1.0 - attack_factor),
        1.0e-5,
    );
    let decimated = follower::FDecimatedEnvelopeFollower::new();
    assert_eq!(decimated.get_decimation_factor(), 0);
    Ok(())
}

/// Exercise compressor gain, knee behavior and lookahead delay.
fn dynamics() -> Result<(), String> {
    let mut processor = FDynamicsProcessor::new();
    processor.init(48000.0, 2);
    assert_eq!(processor.get_num_channels(), 2);
    assert_eq!(processor.get_key_num_channels(), 2);
    close(processor.get_max_lookahead_msec(), 100.0, 1.0e-6);
    processor.set_ratio(4.0);
    processor.set_threshold(-6.0);
    processor.set_knee_bandwidth(0.0);
    processor.set_lookahead_msec(0.0);
    processor.set_attack_time(0.0);
    processor.set_release_time(0.0);
    let input = [1.0f32, 0.5];
    let mut output = [0.0f32; 2];
    processor.process_audio_frame(&input, &mut output, &input);
    let expected_gain = 10.0f32.powf(-4.5 / 20.0);
    close(output[0], expected_gain, 1.0e-5);
    close(output[1], 0.5, 1.0e-5);
    let mut linked = FDynamicsProcessor::new();
    linked.init(48000.0, 2);
    linked.set_ratio(4.0);
    linked.set_threshold(-6.0);
    linked.set_knee_bandwidth(0.0);
    linked.set_lookahead_msec(0.0);
    linked.set_attack_time(0.0);
    linked.set_release_time(0.0);
    linked.set_channel_link_mode(
        signal_processing::dynamics_processor::EDynamicsProcessorChannelLinkMode::Average,
    );
    let linked_input = [1.0f32, 1.0];
    let mut linked_output = [0.0f32; 2];
    linked.process_audio_frame(&linked_input, &mut linked_output, &linked_input);
    close(linked_output[0], expected_gain, 1.0e-5);
    close(linked_output[1], expected_gain, 1.0e-5);
    let mut lookahead = FDynamicsProcessor::new();
    lookahead.init(48000.0, 1);
    lookahead.set_ratio(1.0);
    lookahead.set_attack_time(0.0);
    lookahead.set_release_time(0.0);
    lookahead.set_lookahead_msec(1.0);
    let mut input_buffer = vec![0.0f32; 64];
    input_buffer[0] = 1.0;
    let mut output_buffer = vec![0.0f32; 64];
    lookahead.process_audio(&input_buffer, &mut output_buffer, None, None);
    close(output_buffer[48], 1.0, 1.0e-5);
    close(output_buffer[0], 0.0, 1.0e-5);
    Ok(())
}

/// Exercise wavetable generation, distance attenuation and linear curves.
fn wavetable_and_distance() -> Result<(), String> {
    assert!(FWaveTableOsc::create_wave_table(EWaveTable::None, 1024).is_none());
    let sine = FWaveTableOsc::create_wave_table(EWaveTable::SineWaveTable, 1024)
        .ok_or("Sine table was not created")?;
    let table = sine.get_table();
    close(table[0], 0.0, 1.0e-6);
    close(table[256], 1.0, 1.0e-5);
    close(table[512], 0.0, 1.0e-5);
    close(table[768], -1.0, 1.0e-5);
    let saw = FWaveTableOsc::create_wave_table(EWaveTable::SawWaveTable, 8)
        .ok_or("Saw table was not created")?;
    let expected_saw = [0.0f32, 0.25, 0.5, 0.75, -1.25, -1.0, -0.75, -0.5];
    for (index, value) in expected_saw.iter().enumerate() {
        close(saw.get_table()[index], *value, 1.0e-6);
    }
    let mut oscillator = FWaveTableOsc::create_wave_table(EWaveTable::SineWaveTable, 8)
        .ok_or("Oscillator table was not created")?;
    oscillator.init(48000.0, 6000.0);
    let mut normal = 0.0;
    let mut quad = 0.0;
    oscillator.generate(Some(&mut normal), Some(&mut quad));
    close(normal, 0.0, 1.0e-6);
    close(quad, 1.0, 1.0e-6);
    oscillator.generate(Some(&mut normal), None);
    close(normal, (2.0 * std::f32::consts::PI / 8.0).sin(), 1.0e-5);
    let settings = attenuation::FAudioBufferDistanceAttenuationSettings {
        distance_range: [0.0, 100.0],
        ..Default::default()
    };
    let mut samples = [1.0f32; 4];
    let mut current = -1.0f32;
    attenuation::distance_attenuation_process_audio_f32(
        &mut samples,
        2,
        50.0,
        &settings,
        &mut current,
    );
    let target = 10.0f32.powf(-30.0 / 20.0);
    close(current, target, 1.0e-6);
    for sample in samples {
        close(sample, target, 1.0e-6);
    }
    let mut curve = FLinearCurve::default();
    curve.set_curve_points(vec![[0.0, 0.0], [1.0, 1.0]]);
    let mut value = 0.0;
    assert!(curve.eval(0.5, &mut value));
    close(value, 0.5, 1.0e-6);
    Ok(())
}

struct FTestDft {
    size: usize,
}

impl IFFTAlgorithm for FTestDft {
    /// Return the transform size.
    fn size(&self) -> i32 {
        self.size as i32
    }

    /// Report unscaled forward output.
    fn forward_scaling(&self) -> EFFTScaling {
        EFFTScaling::None
    }

    /// Report inverse scaling by the transform size.
    fn inverse_scaling(&self) -> EFFTScaling {
        EFFTScaling::DividedByFFTSize
    }

    /// Compute the packed real DFT with direct summation.
    fn forward_real_to_complex(&mut self, in_real: &[f32], out_complex: &mut [f32]) {
        let n = self.size;
        for k in 0..=n / 2 {
            let mut real = 0.0f32;
            let mut imag = 0.0f32;
            for (index, sample) in in_real.iter().copied().take(n).enumerate() {
                let angle = -2.0 * std::f32::consts::PI * k as f32 * index as f32 / n as f32;
                real += sample * angle.cos();
                imag += sample * angle.sin();
            }
            if let Some(slot) = out_complex.get_mut(2 * k) {
                *slot = real;
            }
            if let Some(slot) = out_complex.get_mut(2 * k + 1) {
                *slot = imag;
            }
        }
    }

    /// Compute the inverse real DFT from packed bins.
    fn inverse_complex_to_real(&mut self, in_complex: &[f32], out_real: &mut [f32]) {
        let n = self.size;
        for (index, sample) in out_real.iter_mut().enumerate().take(n) {
            let mut value = 0.0f32;
            for k in 0..=n / 2 {
                let real = in_complex.get(2 * k).copied().unwrap_or(0.0);
                let imag = in_complex.get(2 * k + 1).copied().unwrap_or(0.0);
                let weight = if k == 0 || 2 * k == n { 1.0 } else { 2.0 };
                let angle = 2.0 * std::f32::consts::PI * k as f32 * index as f32 / n as f32;
                value += weight * (real * angle.cos() - imag * angle.sin());
            }
            *sample = value / n as f32;
        }
    }

    /// Forward-transform each pair independently.
    fn batch_forward_real_to_complex(
        &mut self,
        in_real: &[&[f32]],
        out_complex: &mut [&mut [f32]],
    ) {
        for (input, output) in in_real.iter().zip(out_complex.iter_mut()) {
            self.forward_real_to_complex(input, output);
        }
    }

    /// Inverse-transform each pair independently.
    fn batch_inverse_complex_to_real(
        &mut self,
        in_complex: &[&[f32]],
        out_real: &mut [&mut [f32]],
    ) {
        for (input, output) in in_complex.iter().zip(out_real.iter_mut()) {
            self.inverse_complex_to_real(input, output);
        }
    }
}

/// Verify file-backed WAV writer output.
fn audio_file_writer() -> Result<(), String> {
    use signal_processing::file_encoder::FAudioFileWriter;
    use signal_processing::i_audio_encoder::FSoundQualityInfo;
    let quality_info = FSoundQualityInfo {
        quality: 0,
        num_channels: 1,
        sample_rate: 48000,
        sample_data_size: 8,
        duration: 0.0,
        b_streaming: false,
        debug_name: String::new(),
    };
    let path =
        std::env::temp_dir().join(format!("ue_rust_file_encoder_{}.wav", std::process::id()));
    let path_string = path.to_string_lossy().into_owned();
    let mut writer = FAudioFileWriter::new(&path_string, &quality_info);
    let input = vec![0.25f32; 4097];
    assert!(writer.push_audio(&input, 4097, true));
    assert!(writer.finalize());
    let bytes = std::fs::read(&path).map_err(|error| format!("Read WAV output: {error}"))?;
    assert_eq!(bytes.len(), 44 + 4096 * 2);
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    let _ = std::fs::remove_file(&path);
    Ok(())
}

/// Verify WAV header encoding, chunk encoding and encoder buffering.
fn wav_encoder() -> Result<(), String> {
    use signal_processing::i_audio_encoder::{FSoundQualityInfo, IAudioEncoder};
    use signal_processing::wav_encoder::FWavEncoder;
    let quality_info = FSoundQualityInfo {
        quality: 0,
        num_channels: 1,
        sample_rate: 48000,
        sample_data_size: 8,
        duration: 0.0,
        b_streaming: false,
        debug_name: String::new(),
    };
    let mut encoder = FWavEncoder::new(&quality_info, 4);
    assert_eq!(encoder.get_compressed_packet_size(), 0);
    assert_eq!(encoder.samples_required_per_encode(), 4);
    let mut header = vec![0u8; 64];
    assert_eq!(encoder.pop_data(&mut header), 44);
    assert_eq!(&header[0..4], b"RIFF");
    assert_eq!(&header[8..12], b"WAVE");
    assert_eq!(header[22], 1);
    assert_eq!(
        u32::from_le_bytes([header[24], header[25], header[26], header[27]]),
        48000
    );
    assert_eq!(header[34], 16);
    assert_eq!(
        u32::from_le_bytes([header[40], header[41], header[42], header[43]]),
        8
    );
    let input = [0.0f32, 0.5, -0.5, 1.0, -1.0];
    assert!(encoder.push_audio(&input, 5, true));
    let mut encoded = vec![0u8; 32];
    assert_eq!(encoder.pop_data(&mut encoded), 8);
    assert_eq!(i16::from_le_bytes([encoded[0], encoded[1]]), 0);
    assert_eq!(
        i16::from_le_bytes([encoded[2], encoded[3]]),
        (0.5f32 * 32767.0) as i16
    );
    assert_eq!(
        i16::from_le_bytes([encoded[6], encoded[7]]),
        (1.0f32 * 32767.0) as i16
    );
    assert_eq!(encoder.finalize(), 0);
    Ok(())
}

/// Verify uniform partition convolution with an impulse response.
fn uniform_partition_convolution() -> Result<(), String> {
    use signal_processing::convolution_algorithm::IConvolutionAlgorithm;
    use signal_processing::uniform_partition_convolution::{
        FUniformPartitionConvolution, FUniformPartitionConvolutionSettings,
    };
    let settings = FUniformPartitionConvolutionSettings {
        num_input_channels: 1,
        num_output_channels: 1,
        num_impulse_responses: 1,
        max_num_impulse_response_samples: 8,
    };
    let mut convolution =
        FUniformPartitionConvolution::new(settings, Box::new(FTestDft { size: 8 }));
    assert_eq!(convolution.get_num_samples_in_block(), 4);
    assert_eq!(convolution.get_num_audio_inputs(), 1);
    assert_eq!(convolution.get_num_audio_outputs(), 1);
    convolution.set_impulse_response(0, &[1.0, 0.0, 0.0, 0.0]);
    assert_eq!(convolution.get_num_impulse_response_samples(0), 4);
    convolution.set_matrix_gain(0, 0, 0, 1.0);
    close(convolution.get_matrix_gain(0, 0, 0), 1.0, 1.0e-6);
    let input = vec![vec![1.0f32, 2.0, 3.0, 4.0]];
    let mut output = vec![vec![0.0f32; 4]];
    convolution.process_audio_block(&input, &mut output);
    for (expected, actual) in [1.0f32, 2.0, 3.0, 4.0].iter().zip(output[0].iter()) {
        close(*actual, *expected, 1.0e-4);
    }
    convolution.reset_audio_history();
    assert_eq!(convolution.get_num_blocks(), 2);
    assert_eq!(convolution.get_num_fft_output_floats(), 10);
    Ok(())
}

/// Verify spectrum band extraction indexes and power metric.
fn spectrum_band_extractor() -> Result<(), String> {
    use signal_processing::spectrum_analyzer;
    use signal_processing::spectrum_analyzer::ISpectrumBandExtractor;
    let settings = spectrum_analyzer::FSpectrumBandExtractorSettings {
        metric: spectrum_analyzer::ESpectrumMetric::Power,
        b_do_normalize: false,
        b_do_auto_range: false,
        ..spectrum_analyzer::FSpectrumBandExtractorSettings::default()
    };
    let mut extractor = spectrum_analyzer::FSpectrumBandExtractor::new(settings);
    spectrum_analyzer::ISpectrumBandExtractor::set_spectrum_settings(
        &mut extractor,
        spectrum_analyzer::FSpectrumBandExtractorSpectrumSettings {
            sample_rate: 48000.0,
            fft_size: 8,
            fft_scaling: EFFTScaling::None,
            window_type: EWindowType::None,
        },
    );
    extractor.add_band(spectrum_analyzer::FBandSettings {
        band_type: spectrum_analyzer::EBandType::NearestNeighbor,
        center_frequency: 0.0,
        q_factor: 10.0,
    });
    extractor.add_band(spectrum_analyzer::FBandSettings {
        band_type: spectrum_analyzer::EBandType::Lerp,
        center_frequency: 6000.0,
        q_factor: 10.0,
    });
    extractor.add_band(spectrum_analyzer::FBandSettings {
        band_type: spectrum_analyzer::EBandType::Quadratic,
        center_frequency: 6000.0,
        q_factor: 10.0,
    });
    assert_eq!(
        spectrum_analyzer::ISpectrumBandExtractor::get_num_bands(&extractor),
        3
    );
    let complex = [1.0f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut values = Vec::new();
    spectrum_analyzer::ISpectrumBandExtractor::extract_bands(
        &mut extractor,
        &complex,
        0.0,
        &mut values,
    );
    assert_eq!(values.len(), 3);
    close(values[0], 1.0, 1.0e-5);
    assert!(values.iter().all(|value| value.is_finite()));
    Ok(())
}

/// Verify spectrum analyzer push, FFT analysis, magnitude and phase queries.
fn spectrum_analyzer() -> Result<(), String> {
    use signal_processing::spectrum_analyzer::{
        EPeakInterpolationMethod, FSpectrumAnalyzer, FSpectrumAnalyzerSettings,
    };
    let settings = FSpectrumAnalyzerSettings {
        window_type: EWindowType::None,
        fft_size: 8,
        hop_size: 1.0,
    };
    let mut analyzer =
        FSpectrumAnalyzer::with_fft(settings, 48000.0, Some(Box::new(FTestDft { size: 8 })));
    assert!(analyzer.is_initialized());
    assert_eq!(analyzer.get_settings().fft_size, 8);
    let input = [1.0f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert!(analyzer.push_audio(&input, 8));
    assert!(analyzer.perform_analysis_if_possible(false));
    assert!(
        analyzer
            .get_magnitude_for_frequency(0.0, EPeakInterpolationMethod::NearestNeighbor)
            .is_finite()
    );
    assert!(
        analyzer
            .get_phase_for_frequency(0.0, EPeakInterpolationMethod::NearestNeighbor)
            .is_finite()
    );
    assert!(
        analyzer
            .get_normalized_magnitude_for_frequency(12000.0, EPeakInterpolationMethod::Linear)
            .is_finite()
    );
    analyzer.lock_output_buffer();
    assert!(
        analyzer
            .get_magnitude_for_frequency(6000.0, EPeakInterpolationMethod::NearestNeighbor)
            .is_finite()
    );
    analyzer.unlock_output_buffer();
    Ok(())
}

/// Verify reference echo canceller framing, latency and bounded output.
fn reference_echo_canceller() -> Result<(), String> {
    use signal_processing::reference_echo_canceller::{FReferenceEchoCanceller, FSettings};
    let settings = FSettings {
        log2_fft_size: 8,
        hop_size: 64,
        ..FSettings::default()
    };
    let mut canceller =
        FReferenceEchoCanceller::with_fft(settings, Some(Box::new(FTestDft { size: 256 })));
    assert_eq!(canceller.get_latency_samples(), 255);
    assert!(canceller.is_delay_locked());
    assert_eq!(canceller.get_locked_delay_ms(), 0.0);
    assert_eq!(canceller.get_delay_confidence(), 0.0);
    let mic: Vec<f32> = (0..512).map(|index| (index as f32 * 0.01).sin()).collect();
    let reference: Vec<f32> = (0..512).map(|index| (index as f32 * 0.02).cos()).collect();
    let mut output = vec![0.0f32; 512];
    canceller.process_audio(&mic, &reference, &mut output);
    assert!(output.iter().all(|value| value.is_finite()));
    canceller.set_reference_delay_ms(5.0);
    assert!((canceller.get_locked_delay_ms() - 5.0).abs() < 1.0e-6);
    canceller.reset();
    canceller.process_audio(&vec![0.0f32; 256], &vec![0.0f32; 256], &mut output[..256]);
    assert!(output[..256].iter().all(|value| value.is_finite()));
    Ok(())
}

/// Verify LKFS analysis produces finite channel and overall results.
fn lkfs_analyzer() -> Result<(), String> {
    use signal_processing::lkfs_analyzer::{
        FLKFSAnalyzer, FLKFSAnalyzerResults, FLKFSAnalyzerSettings,
    };
    use signal_processing::loudness_analyzer::FLoudnessAnalyzerSettings;
    let settings = FLKFSAnalyzerSettings {
        loudness_analyzer_settings: FLoudnessAnalyzerSettings {
            fft_size: 64,
            window_type: EWindowType::None,
            loudness_curve_type: signal_processing::loudness_analyzer::ELoudnessCurveType::None,
            min_analysis_frequency: 0.0,
            max_analysis_frequency: 24000.0,
            window_size: 64,
            scaling_method:
                signal_processing::loudness_analyzer::ELoudnessAnalyzerScalingMethod::Corrected,
        },
        analysis_period: 0.01,
        analysis_window_duration: 0.02,
        short_term_loudness_duration: 0.05,
        integrated_loudness_analysis_period: 0.02,
        integrated_loudness_duration: 0.1,
        b_calculate_per_channel_loudness_range: false,
        b_calculate_overall_loudness_range: false,
    };
    let mut analyzer =
        FLKFSAnalyzer::with_fft(2, 8000.0, settings, Some(Box::new(FTestDft { size: 64 })));
    let mut results = FLKFSAnalyzerResults::default();
    let input = vec![0.25f32; 640];
    analyzer.analyze(&input, &mut results);
    assert_eq!(results.get_num_channels(), 2);
    assert!(!results.get_loudness_results().is_empty());
    for result in results.get_loudness_results() {
        assert!(result.loudness.is_finite());
        assert!(result.energy.is_finite() && result.energy >= 0.0);
    }
    analyzer.reset();
    results.reset();
    assert!(results.get_loudness_results().is_empty());
    Ok(())
}

/// Verify spectral pitch shifter settings and bounded processing.
fn spectral_pitch_shifter() -> Result<(), String> {
    use signal_processing::spectral_pitch_shifter::{
        EFormantMode, FSettings, FSpectralPitchShifter,
    };
    let settings = FSettings {
        sample_rate: 48000.0,
        num_channels: 1,
        window_size: 8,
        zero_pad_factor: 4,
        overlap_factor: 4,
    };
    let mut shifter =
        FSpectralPitchShifter::with_fft(settings, Some(Box::new(FTestDft { size: 32 })));
    assert_eq!(shifter.get_latency_frames(), 8);
    shifter.set_pitch_shift(12.0);
    close(shifter.get_pitch_shift_semitones(), 12.0, 1.0e-6);
    shifter.set_speed(2.0);
    close(shifter.get_speed(), 2.0, 1.0e-6);
    shifter.set_formant_mode(EFormantMode::Smoothed);
    shifter.set_formant_base_hz(220.0);
    assert_eq!(shifter.get_input_frames_needed(0), 0);
    shifter.reset();
    let input = vec![0.0f32; 32];
    let mut output = vec![0.0f32; 64];
    let result = shifter.process(&input, &mut output);
    assert!(result.num_input_frames_consumed >= 0);
    assert!(result.num_output_frames_produced >= 0);
    assert!(output.iter().all(|value| value.is_finite()));
    Ok(())
}

/// Verify loudness weighting, energy and multichannel analysis.
fn loudness_analyzer() -> Result<(), String> {
    use signal_processing::loudness_analyzer::{
        ELoudnessAnalyzerScalingMethod, ELoudnessCurveType, FLoudnessAnalyzer,
        FLoudnessAnalyzerSettings, FMultichannelLoudnessAnalyzer,
    };
    let settings = FLoudnessAnalyzerSettings {
        fft_size: 16,
        window_type: EWindowType::None,
        loudness_curve_type: ELoudnessCurveType::None,
        min_analysis_frequency: 0.0,
        max_analysis_frequency: 24000.0,
        window_size: 16,
        scaling_method: ELoudnessAnalyzerScalingMethod::Corrected,
    };
    let mut analyzer = FLoudnessAnalyzer::with_fft(
        48000.0,
        settings.clone(),
        Some(Box::new(FTestDft { size: 16 })),
    );
    assert_eq!(analyzer.get_settings().window_size, 16);
    let input = vec![0.5f32; 16];
    let energy = analyzer.calculate_perceptual_energy(&input);
    assert!(energy.is_finite() && energy > 0.0);
    assert!(analyzer.calculate_loudness(&input).is_finite());
    close(
        FLoudnessAnalyzer::convert_perceptual_energy_to_loudness(1.0),
        0.0,
        1.0e-5,
    );
    close(
        FLoudnessAnalyzer::convert_perceptual_energy_to_lkfs(1.0),
        -0.691,
        1.0e-5,
    );
    assert_eq!(
        signal_processing::loudness_analyzer::get_equal_loudness_k_weight_for_frequency(30000.0),
        0.0
    );
    let mut multichannel = FMultichannelLoudnessAnalyzer::with_fft(
        48000.0,
        settings,
        Some(Box::new(FTestDft { size: 16 })),
    );
    let stereo_input = vec![0.5f32; 32];
    let mut channel_energies = vec![0.0f32; 2];
    let overall_energy =
        multichannel.calculate_perceptual_energy(&stereo_input, 2, &mut channel_energies);
    assert!(overall_energy.is_finite() && overall_energy > 0.0);
    assert!(channel_energies.iter().all(|value| *value > 0.0));
    Ok(())
}

/// Verify STFT push, analysis/synthesis and output popping.
fn stft_processor() -> Result<(), String> {
    use signal_processing::stft_processor::FSTFTProcessor;
    let mut stft = FSTFTProcessor::new();
    assert!(stft.initialize_with_fft(4, 8, 2, 1, Some(Box::new(FTestDft { size: 8 }))));
    assert_eq!(stft.get_window_size(), 4);
    assert_eq!(stft.get_fft_size(), 8);
    assert_eq!(stft.get_hop_size(), 2);
    assert_eq!(stft.get_num_bins(), 4);
    assert_eq!(stft.get_num_channels(), 1);
    assert_eq!(stft.get_latency_frames(), 4);
    let input: Vec<f32> = (0..64).map(|index| (index as f32 * 0.1).sin()).collect();
    let pushed = stft.push_audio(&input);
    assert!(pushed > 0);
    let mut processed = 0;
    while stft.has_next_frame() && processed < 4 {
        let _ = stft.get_spectrum(0);
        stft.synthesize_frame(-1);
        processed += 1;
    }
    assert!(processed > 0);
    let mut output = vec![0.0f32; 32];
    let popped = stft.pop_output(&mut output, 16);
    assert!(popped > 0);
    assert!(
        output[..popped as usize]
            .iter()
            .all(|value| value.is_finite())
    );
    Ok(())
}

/// Verify modified real FFT forward/inverse round trip.
fn modified_real_fft() -> Result<(), String> {
    use signal_processing::modified_real_fft::FModifiedRealFFT;
    let mut fft = FModifiedRealFFT::new();
    assert!(fft.initialize_with_fft(8, Some(Box::new(FTestDft { size: 8 }))));
    assert_eq!(fft.get_fft_size(), 8);
    assert_eq!(fft.get_num_bins(), 4);
    let input = [1.0f32, 2.0, 3.0, 4.0, 0.0, 0.0, 0.0, 0.0];
    let mut complex = vec![0.0f32; 8];
    fft.forward_real_to_complex(&input, &mut complex);
    let mut output = vec![0.0f32; 8];
    fft.inverse_complex_to_real(&complex, &mut output);
    for (expected, actual) in input.iter().zip(output.iter()) {
        close(*actual, *expected, 1.0e-4);
    }
    Ok(())
}

/// Verify grain envelopes and granulator note generation.
fn granulator() -> Result<(), String> {
    use signal_processing::granulator::{EGrainEnvelopeType, FGrainEnvelope, FGranularSynth};
    use signal_processing::sample_buffer::TSampleBuffer;
    let mut envelope = FGrainEnvelope::new();
    envelope.generate_envelope(EGrainEnvelopeType::Triangle, 5);
    close(envelope.get_value(0.0), 0.0, 1.0e-5);
    close(envelope.get_value(0.5), 1.0, 1.0e-5);
    close(envelope.get_value(1.0), 0.0, 1.0e-5);
    let samples: Vec<i16> = (0..4800)
        .map(|index| ((index as f32 * 0.1).sin() * 16000.0) as i16)
        .collect();
    let buffer = TSampleBuffer::<i16>::from_buffer(&samples, 2, 48000);
    let mut synth = FGranularSynth::new();
    synth.init(48000, 4);
    synth.load_sample_buffer(&buffer);
    close(synth.get_sample_duration(), 0.05, 1.0e-4);
    synth.note_on(60, 1.0, 0.1);
    let mut output = vec![0.0f32; 256];
    synth.generate(&mut output, 128);
    assert!(output.iter().all(|value| value.is_finite()));
    assert!(synth.get_num_active_grains() >= 0);
    synth.note_off(60, true);
    Ok(())
}

/// Verify constant-Q analyzer settings, linear output and decibel scaling.
fn constant_q_analyzer() -> Result<(), String> {
    use signal_processing::audio_fft::ESpectrumType;
    use signal_processing::constant_q_analyzer::{
        EConstantQScaling, FConstantQAnalyzer, FConstantQAnalyzerSettings,
    };
    let settings = FConstantQAnalyzerSettings {
        num_bands: 4,
        num_bands_per_octave: 12.0,
        kernel_lowest_center_freq: 200.0,
        band_width_stretch: 1.0,
        normalization: signal_processing::constant_q::EPseudoConstantQNormalization::EqualEnergy,
        fft_size: 64,
        window_type: EWindowType::None,
        spectrum_type: ESpectrumType::PowerSpectrum,
        scaling: EConstantQScaling::Linear,
    };
    let mut analyzer = FConstantQAnalyzer::with_fft(
        settings.clone(),
        48000.0,
        Some(Box::new(FTestDft { size: 64 })),
    );
    assert_eq!(analyzer.get_actual_fft_size(), 64);
    assert_eq!(analyzer.get_num_useful_fft_bins(), 33);
    assert_eq!(analyzer.get_sample_rate(), 48000.0);
    assert_eq!(analyzer.get_settings().fft_size, 64);
    let mut input = vec![0.0f32; 64];
    input[0] = 1.0;
    let mut output = Vec::new();
    analyzer.calculate_cqt(&input, &mut output);
    assert_eq!(output.len(), 4);
    assert!(output.iter().all(|value| value.is_finite()));
    assert!(output.iter().any(|value| *value > 0.0));
    let decibel_settings = FConstantQAnalyzerSettings {
        scaling: EConstantQScaling::Decibel,
        ..settings
    };
    let mut decibel_analyzer = FConstantQAnalyzer::with_fft(
        decibel_settings,
        48000.0,
        Some(Box::new(FTestDft { size: 64 })),
    );
    let mut decibel_output = Vec::new();
    decibel_analyzer.calculate_cqt(&input, &mut decibel_output);
    assert_eq!(decibel_output.len(), 4);
    assert!(decibel_output.iter().all(|value| value.is_finite()));
    Ok(())
}

/// Verify sample buffer reader interpolation, mapping and clearing.
fn sample_buffer_reader() -> Result<(), String> {
    use signal_processing::sample_buffer_reader::{ESeekType, FSampleBufferReader};
    let mut reader = FSampleBufferReader::new();
    reader.init(48000);
    assert!(!reader.has_buffer());
    let buffer = [0i16, 16384, 32767, -32768, 0];
    reader.set_buffer(&buffer, 1, 48000);
    assert_eq!(reader.get_num_channels(), 1);
    assert_eq!(reader.get_num_frames(), 5);
    let mut output = vec![0.0f32; 3];
    assert!(!reader.generate(&mut output, 3, 1, false));
    close(output[0], 0.0, 1.0e-4);
    close(output[1], 16384.0 / 32767.0, 1.0e-4);
    close(output[2], 1.0, 1.0e-4);
    reader.seek_time(0.0, ESeekType::FromBeginning, false);
    let mut stereo = vec![0.0f32; 4];
    assert!(!reader.generate(&mut stereo, 2, 2, false));
    close(stereo[0], 0.0, 1.0e-4);
    close(stereo[1], 0.0, 1.0e-4);
    close(stereo[2], 16384.0 / 32767.0 * 0.5, 1.0e-4);
    close(stereo[3], 16384.0 / 32767.0 * 0.5, 1.0e-4);
    reader.clear_buffer();
    assert!(!reader.has_buffer());
    let mut zeros = [1.0f32; 4];
    assert!(!reader.generate(&mut zeros, 2, 2, false));
    assert!(zeros.iter().all(|value| *value == 0.0));
    Ok(())
}

/// Verify spectral pitch-shifter math helpers.
fn spectral_pitch_shifter_internal() -> Result<(), String> {
    let (r, i) =
        signal_processing::spectral_pitch_shifter_internal::complex_multiply(1.0, 2.0, 3.0, 4.0);
    close(r, -5.0, 1.0e-5);
    close(i, 10.0, 1.0e-5);
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::complex_multiply_conj(
        1.0, 2.0, 3.0, 4.0,
    );
    close(r, 11.0, 1.0e-5);
    close(i, 2.0, 1.0e-5);
    let mut spectrum = vec![0.0f32; 8];
    spectrum[2] = 2.0;
    spectrum[3] = 3.0;
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::read_bin(&spectrum, 4, 1);
    close(r, 2.0, 1.0e-6);
    close(i, 3.0, 1.0e-6);
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::read_bin(&spectrum, 4, -2);
    close(r, 2.0, 1.0e-6);
    close(i, -3.0, 1.0e-6);
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::get_bin(&spectrum, 4, 1.5);
    close(r, 1.0, 1.0e-6);
    close(i, 1.5, 1.0e-6);
    close(
        signal_processing::spectral_pitch_shifter_internal::get_energy(&spectrum, 4, 1.0),
        13.0,
        1.0e-5,
    );
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::generate_complex(
        4.0, 3.0, 4.0, 0.0, 0.0,
    );
    close(r, 1.2, 1.0e-5);
    close(i, 1.6, 1.0e-5);
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::generate_complex(
        4.0, 0.0, 0.0, 1.0, 0.0,
    );
    close(r, 2.0, 1.0e-5);
    close(i, 0.0, 1.0e-5);
    let (r, i) = signal_processing::spectral_pitch_shifter_internal::scale_angle(1.0, 0.0, 0.5);
    close(r, 1.0, 1.0e-5);
    close(i, 0.0, 1.0e-5);
    let mut rotations = Vec::new();
    signal_processing::spectral_pitch_shifter_internal::compute_time_shift_rotations(
        &mut rotations,
        2,
        8,
        1.0,
    );
    assert_eq!(rotations.len(), 4);
    for pair in rotations.as_chunks::<2>().0 {
        close((pair[0] * pair[0] + pair[1] * pair[1]).sqrt(), 1.0, 1.0e-5);
    }
    assert_eq!(
        signal_processing::spectral_pitch_shifter_internal::get_long_vertical_step(1024, 256),
        4
    );
    let energy = [0.0f32, 1.0, 0.0, 0.0, 0.2, 0.0, 0.0];
    let estimate =
        signal_processing::spectral_pitch_shifter_internal::estimate_fundamental_peak(&energy);
    assert_eq!(estimate.bins, 1);
    close(estimate.peak_energy, 1.0, 1.0e-6);
    assert_eq!(
        signal_processing::spectral_pitch_shifter_internal::estimate_fundamental_peak(&[0.0; 4]),
        signal_processing::spectral_pitch_shifter_internal::FFundamentalPeakEstimate::default()
    );
    Ok(())
}

/// Verify reference delay estimation locks a known impulse delay.
fn reference_delay_estimator() -> Result<(), String> {
    let settings = FSettings {
        sample_rate: 8000.0,
        max_delay_ms: 20.0,
        min_delay_ms: 1.0,
        acquire_window_seconds: 0.02,
        decimation_factor: 4,
        min_peak_to_median: 2.0,
        min_abs_ncc: 0.1,
        reattempt_interval_seconds: 0.001,
        give_up_seconds: 1.0,
    };
    let mut estimator =
        FReferenceDelayEstimator::with_fft(settings, Some(Box::new(FTestDft { size: 256 })));
    let mut reference = vec![0.0f32; 1600];
    let mut mic = vec![0.0f32; 1600];
    reference[1480] = 1.0;
    mic[1560] = 1.0;
    estimator.process_block(&mic, &reference, 1600);
    assert!(
        estimator.is_locked(),
        "Estimator did not lock: confidence {}",
        estimator.get_confidence()
    );
    close(estimator.get_locked_delay_ms(), 10.0, 0.5);
    estimator.reset();
    assert!(!estimator.is_locked());
    Ok(())
}

/// Verify block correlation auto/cross behavior and invalid-FFT fallback.
fn block_correlator() -> Result<(), String> {
    let settings = FBlockCorrelatorSettings {
        log2_num_values_in_block: 2,
        window_type: EWindowType::None,
        b_do_normalize: false,
    };
    let mut correlator = FBlockCorrelator::new(settings, Some(Box::new(FTestDft { size: 8 })));
    assert_eq!(correlator.get_num_input_values(), 4);
    assert_eq!(correlator.get_num_output_values(), 8);
    let input = [1.0f32, 0.0, 0.0, 0.0];
    let mut auto_output = vec![0.0f32; 8];
    correlator.auto_correlate(&input, &mut auto_output);
    close(auto_output[0], 1.0, 1.0e-4);
    for sample in &auto_output[1..] {
        close(*sample, 0.0, 1.0e-4);
    }
    let mut cross_output = vec![0.0f32; 8];
    correlator.cross_correlate(&input, &input, &mut cross_output);
    for (auto, cross) in auto_output.iter().zip(cross_output.iter()) {
        close(*cross, *auto, 1.0e-4);
    }
    let no_fft_settings = FBlockCorrelatorSettings {
        b_do_normalize: true,
        ..settings
    };
    let mut no_fft = FBlockCorrelator::new(no_fft_settings, None);
    let mut no_fft_output = vec![0.0f32; 8];
    no_fft.auto_correlate(&input, &mut no_fft_output);
    assert!(no_fft_output.iter().all(|sample| *sample == 0.0));
    Ok(())
}

/// Verify block IIR processing matches the direct filter paths.
fn block_iir_filter() -> Result<(), String> {
    let channels = 2usize;
    let frames = 64usize;
    let input: Vec<f32> = (0..frames * channels)
        .map(|index| ((index / channels) as f32 * 0.1).sin() * 0.25)
        .collect();
    let mut direct = FBiquadFilter::new();
    direct.init(48000.0, channels, EBiquadFilter::Lowpass, 1000.0, 1.0, 6.0);
    let mut blocked = FBiquadFilter::new();
    blocked.init(48000.0, channels, EBiquadFilter::Lowpass, 1000.0, 1.0, 6.0);
    let mut direct_output = vec![0.0f32; input.len()];
    direct.process_audio(&input, &mut direct_output);
    let mut block_output = vec![0.0f32; input.len()];
    let mut block_filter = TBlockIIRFilter::<FBiquadFilter>::default();
    block_filter.process_audio(&mut blocked, &input, input.len() as i32, &mut block_output);
    for (expected, actual) in direct_output.iter().zip(block_output.iter()) {
        close(*actual, *expected, 1.0e-3);
    }
    let mut direct_lpf = FInterpolatedLPF::new();
    direct_lpf.init(48000.0, channels);
    direct_lpf.start_frequency_interpolation(1000.0, 1);
    let mut blocked_lpf = FInterpolatedLPF::new();
    blocked_lpf.init(48000.0, channels);
    blocked_lpf.start_frequency_interpolation(1000.0, 1);
    let mut direct_lpf_output = vec![0.0f32; input.len()];
    direct_lpf.process_audio_buffer(&input, &mut direct_lpf_output, input.len());
    let mut block_lpf_output = vec![0.0f32; input.len()];
    let mut lpf_filter = TBlockIIRFilter::<FInterpolatedLPF>::default();
    lpf_filter.process_audio(
        &mut blocked_lpf,
        &input,
        input.len() as i32,
        &mut block_lpf_output,
    );
    for (expected, actual) in direct_lpf_output.iter().zip(block_lpf_output.iter()) {
        close(*actual, *expected, 1.0e-3);
    }
    let mut direct_hpf = FInterpolatedHPF::new();
    direct_hpf.init(48000.0, channels);
    direct_hpf.start_frequency_interpolation(1000.0, 1);
    let mut blocked_hpf = FInterpolatedHPF::new();
    blocked_hpf.init(48000.0, channels);
    blocked_hpf.start_frequency_interpolation(1000.0, 1);
    let mut direct_hpf_output = vec![0.0f32; input.len()];
    direct_hpf.process_audio_buffer(&input, &mut direct_hpf_output, input.len());
    let mut block_hpf_output = vec![0.0f32; input.len()];
    let mut hpf_filter = TBlockIIRFilter::<FInterpolatedHPF>::default();
    hpf_filter.process_audio(
        &mut blocked_hpf,
        &input,
        input.len() as i32,
        &mut block_hpf_output,
    );
    for (expected, actual) in direct_hpf_output.iter().zip(block_hpf_output.iter()) {
        close(*actual, *expected, 1.0e-3);
    }
    Ok(())
}

/// Verify passive-filter polynomials, frequency gain and FFT filtering.
fn passive_filter() -> Result<(), String> {
    close(
        passive_filter::evaluate_chebyshev_polynomial(1.0, 4),
        1.0,
        1.0e-6,
    );
    close(
        passive_filter::evaluate_chebyshev_polynomial(2.0, 0),
        1.0,
        1.0e-6,
    );
    close(
        passive_filter::evaluate_chebyshev_polynomial(2.0, 1),
        2.0,
        1.0e-6,
    );
    close(
        passive_filter::evaluate_chebyshev_polynomial(2.0, 2),
        7.0,
        1.0e-6,
    );
    close(
        passive_filter::evaluate_chebyshev_polynomial(2.0, 3),
        26.0,
        1.0e-6,
    );
    let params = passive_filter::FPassiveFilterParams::default();
    close(
        passive_filter::get_gain_for_frequency(0.8, &params),
        std::f32::consts::FRAC_1_SQRT_2,
        1.0e-5,
    );
    let mut signal = vec![0.25f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut fft = FTestDft { size: 8 };
    let filter_params = passive_filter::FPassiveFilterParams {
        b_scale_by_offset: false,
        ..passive_filter::FPassiveFilterParams::default()
    };
    passive_filter::filter_with_fft(&mut signal, &filter_params, &mut fft)
        .map_err(|error| format!("Passive filter: {error}"))?;
    assert!(signal.iter().all(|sample| sample.is_finite()));
    assert!(passive_filter::filter_with_fft(&mut signal[..7], &filter_params, &mut fft).is_err());
    Ok(())
}

/// Verify moving averagers, silence detection and adaptive gain behavior.
fn voice_processing() -> Result<(), String> {
    let mut moving = FMovingAverager::new(4);
    let mut output = 0.0f32;
    let mut sums = Vec::new();
    for input in [1.0f32, 2.0, 3.0, 4.0, 0.0] {
        sums.push(moving.process_input(input, &mut output));
    }
    assert_eq!(sums, vec![1.0, 3.0, 6.0, 10.0, 9.0]);
    moving.set_num_samples(2);
    let mut vector = FMovingVectorAverager::new(8);
    let mut vector_output = [0.0f32; 4];
    let amplitude = vector.process_audio([1.0, 2.0, 3.0, 4.0], &mut vector_output);
    close(amplitude, 1.25, 1.0e-6);
    assert_eq!(vector_output, [0.0; 4]);
    let amplitude = vector.process_audio([0.0; 4], &mut vector_output);
    close(amplitude, 1.25, 1.0e-6);
    assert_eq!(vector_output, [0.0; 4]);
    let amplitude = vector.process_audio([0.0; 4], &mut vector_output);
    close(amplitude, 0.0, 1.0e-6);
    assert_eq!(vector_output, [1.0, 2.0, 3.0, 4.0]);
    let mut silence = FSilenceDetection::new(0.5, 0.2, 4, 16);
    let silent_input = vec![0.0f32; 8];
    let mut silent_output = vec![0.0f32; 8];
    assert_eq!(
        silence.process_buffer(&silent_input, &mut silent_output, 8),
        0
    );
    close(silence.get_current_amplitude(), 0.0, 1.0e-6);
    let loud_input = vec![1.0f32; 8];
    let mut loud_output = vec![0.0f32; 8];
    assert_eq!(silence.process_buffer(&loud_input, &mut loud_output, 8), 4);
    assert!(silence.get_current_amplitude() > 0.5);
    let mut adaptive = FSlowAdaptiveGainControl::new(1.0, 4, 0.1, 2.0);
    let mut voice = vec![1.0f32; 4];
    let gain = adaptive.process_audio(&mut voice, 4, 1.0);
    close(gain, 1.0, 1.0e-6);
    for sample in voice {
        close(sample, 1.0, 1.0e-6);
    }
    adaptive.set_adaptive_rate(2);
    Ok(())
}

/// Verify dynamic state-variable filter shapes produce finite audio.
fn dynamic_state_variable_filter() -> Result<(), String> {
    for filter_type in [
        EDynamicFilterType::Bell,
        EDynamicFilterType::LowShelf,
        EDynamicFilterType::HighShelf,
    ] {
        let mut filter = FDynamicStateVariableFilter::default();
        filter.init(48000.0, 2);
        filter.set_filter_type(filter_type);
        filter.set_gain(6.0);
        filter.set_threshold(-30.0);
        filter.set_ratio(4.0);
        filter.set_knee(6.0);
        filter.set_dynamic_range(12.0);
        let input: Vec<f32> = (0..256)
            .map(|index| (index as f32 * 0.1).sin() * 0.25)
            .collect();
        let mut output = vec![0.0f32; input.len()];
        filter.process_audio(&input, &mut output, input.len());
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(filter.get_gain_reduction().is_finite());
        assert!(output.iter().any(|sample| sample.abs() > 1.0e-6));
    }
    Ok(())
}

/// Exercise modulation matrix source, destination and patch accumulation.
fn modulation_matrix_checks() -> Result<(), String> {
    let mut matrix = FModulationMatrix::new();
    matrix.init(1);
    let source = matrix
        .create_patch_source(0)
        .map_err(|error| format!("Create source: {error}"))?;
    let destination = matrix
        .create_patch_destination(0, 1, 2.0)
        .map_err(|error| format!("Create destination: {error}"))?;
    let patch = Rc::new(RefCell::new(FPatch::new(
        source.clone(),
        destination.clone(),
    )));
    assert!(
        matrix
            .add_patch(0, &patch)
            .map_err(|error| format!("Add patch: {error}"))?
    );
    assert_eq!(matrix.get_num_patches(0), Ok(1));
    assert!(matrix.set_source_value(0, &source, 0.5));
    matrix
        .update(0, 1)
        .map_err(|error| format!("Update matrix: {error}"))?;
    let value = matrix
        .get_destination_value(0, &destination)
        .ok_or("Destination was not written")?;
    close(value, 1.0, 1.0e-6);
    assert!(
        matrix
            .remove_patch(0, &patch)
            .map_err(|error| format!("Remove patch: {error}"))?
    );
    Ok(())
}

/// Run the Batch 1 SignalProcessing white-box parity checks.
pub fn run() -> Result<(), String> {
    dsp_helpers().map_err(|error| format!("DSP helpers: {error}"))?;
    biquad_parity().map_err(|error| format!("Biquad parity: {error}"))?;
    one_pole_filters().map_err(|error| format!("One-pole filters: {error}"))?;
    delay_lines().map_err(|error| format!("Delay lines: {error}"))?;
    envelopes().map_err(|error| format!("Envelopes: {error}"))?;
    envelope_followers().map_err(|error| format!("Envelope followers: {error}"))?;
    dynamics().map_err(|error| format!("Dynamics processor: {error}"))?;
    dynamic_state_variable_filter()
        .map_err(|error| format!("Dynamic state-variable filter: {error}"))?;
    block_iir_filter().map_err(|error| format!("Block IIR filter: {error}"))?;
    block_correlator().map_err(|error| format!("Block correlator: {error}"))?;
    reference_delay_estimator().map_err(|error| format!("Reference delay estimator: {error}"))?;
    spectral_pitch_shifter_internal()
        .map_err(|error| format!("Spectral pitch shifter internals: {error}"))?;
    sample_buffer_reader().map_err(|error| format!("Sample buffer reader: {error}"))?;
    constant_q_analyzer().map_err(|error| format!("Constant Q analyzer: {error}"))?;
    granulator().map_err(|error| format!("Granulator: {error}"))?;
    modified_real_fft().map_err(|error| format!("Modified real FFT: {error}"))?;
    stft_processor().map_err(|error| format!("STFT processor: {error}"))?;
    loudness_analyzer().map_err(|error| format!("Loudness analyzer: {error}"))?;
    spectral_pitch_shifter().map_err(|error| format!("Spectral pitch shifter: {error}"))?;
    lkfs_analyzer().map_err(|error| format!("LKFS analyzer: {error}"))?;
    reference_echo_canceller().map_err(|error| format!("Reference echo canceller: {error}"))?;
    spectrum_analyzer().map_err(|error| format!("Spectrum analyzer: {error}"))?;
    spectrum_band_extractor().map_err(|error| format!("Spectrum band extractor: {error}"))?;
    uniform_partition_convolution()
        .map_err(|error| format!("Uniform partition convolution: {error}"))?;
    wav_encoder().map_err(|error| format!("WAV encoder: {error}"))?;
    audio_file_writer().map_err(|error| format!("Audio file writer: {error}"))?;
    passive_filter().map_err(|error| format!("Passive filter: {error}"))?;
    voice_processing().map_err(|error| format!("Voice processing: {error}"))?;
    wavetable_and_distance().map_err(|error| format!("Wavetable and attenuation: {error}"))?;
    modulation_matrix_checks().map_err(|error| format!("Modulation matrix: {error}"))?;
    Ok(())
}
