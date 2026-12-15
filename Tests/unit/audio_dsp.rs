#![allow(clippy::excessive_precision)]
use signal_processing::all_pass_fractional_delay::FAllPassFractionalDelay;
use signal_processing::audio_buffer_distance_attenuation as attenuation;
use signal_processing::audio_linear_curve::FLinearCurve;
use signal_processing::biquad::FBiquad;
use signal_processing::buffer_one_pole_lpf::FBufferOnePoleLPF;
use signal_processing::delay::FDelay;
use signal_processing::delay_stereo::FDelayStereo;
use signal_processing::dsp;
use signal_processing::dynamics_processor::FDynamicsProcessor;
use signal_processing::envelope::FEnvelope;
use signal_processing::envelope_follower as follower;
use signal_processing::filter::{EBiquadFilter, FBiquadFilter};
use signal_processing::integer_delay::FIntegerDelay;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};
use signal_processing::modulation_matrix::{FModulationMatrix, FPatch};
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
    wavetable_and_distance().map_err(|error| format!("Wavetable and attenuation: {error}"))?;
    modulation_matrix_checks().map_err(|error| format!("Modulation matrix: {error}"))?;
    Ok(())
}
