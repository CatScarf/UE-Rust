#[path = "audio_ue6_mixer_parity.rs"]
mod audio_ue6_mixer_parity;
use audio_mixer::FPlaybackParameters;
use audio_mixer::audio_mixer_clock_handle::{UQuartzClockHandle, capture_quartz_script_errors};
use audio_mixer::bus::{FAudioBusKey, FSendFilterSettings};
use audio_mixer::mixer_device::{ERequiredSubmixes, FMixerDevice};
use audio_mixer::quartz_clock_handle_errors::{
    set_should_raise_clock_handle_script_errors, should_raise_clock_handle_script_errors,
};
use audio_mixer::quartz_metronome::{
    EQuartzCommandQuantization, FQuartzClockSettings, FQuartzClockTickRate,
    FQuartzQuantizationBoundary,
};
use audio_mixer::quartz_quantized_commands::FQuartzOffset;
use audio_mixer::quartz_subsystem::{
    FQuartzWorldContext, UQuartzSubsystem, set_simulate_no_audio_device, simulate_no_audio_device,
};
use audio_mixer::source_output_buffer::{
    FMixerSourceSubmixOutputBuffer, FMixerSourceSubmixOutputBufferSettings, FSpatializationParams,
    convert_cartesian_to_spherical,
};
use audio_mixer::submix::{
    EMixerSourceSubmixSendStage, FAudioEQEffect, FAudioEffectParameters, FAudioReverbEffect,
};
use signal_processing::audio_fft::get_power_spectrum_scaling;
use signal_processing::buffer_vector_operations;
use signal_processing::convolution_algorithm::{FConvolutionFactory, FConvolutionSettings};
use signal_processing::delay::FDelay;
use signal_processing::delay_stereo::{EStereoDelayMode, FDelayStereo};
use signal_processing::fft_algorithm::{EFFTScaling, FFFTFactory, FFFTSettings};
use signal_processing::filter::EBiquadFilter;
use signal_processing::float_array_math;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};
use std::sync::Arc;
use ue_engine::sound_wave::USoundWave;

/// Check one value with an explicit tolerance and descriptive label.
fn check(label: &str, actual: f32, expected: f32, tolerance: f32) -> Result<(), String> {
    if (actual - expected).abs() > tolerance {
        return Err(format!(
            "{label}: expected {expected}, got {actual} (tolerance {tolerance})"
        ));
    }
    Ok(())
}

/// Process one impulse followed by silence through a delay line.
fn run_delay_on_impulse(delay: &mut FDelay, num_samples: usize) -> Vec<f32> {
    let mut outputs = vec![0.0f32; num_samples];
    if let Some(first) = outputs.first_mut() {
        *first = delay.process_audio_sample(1.0);
    }
    for sample in outputs.iter_mut().skip(1) {
        *sample = delay.process_audio_sample(0.0);
    }
    outputs
}

/// Port the UE6 Delay automation test cases.
fn delay_reference() -> Result<(), String> {
    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(2.0);
    let out = run_delay_on_impulse(&mut delay, 5);
    check("integer delay output[0]", out[0], 0.0, 1.0e-6)?;
    check("integer delay output[1]", out[1], 0.0, 1.0e-6)?;
    check("integer delay output[2]", out[2], 1.0, 1.0e-6)?;
    check("integer delay output[3]", out[3], 0.0, 1.0e-6)?;

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(1.25);
    let out = run_delay_on_impulse(&mut delay, 5);
    check("fractional delay output[0]", out[0], 0.0, 1.0e-6)?;
    check("fractional delay output[1]", out[1], 0.75, 1.0e-6)?;
    check("fractional delay output[2]", out[2], 0.25, 1.0e-6)?;
    check("fractional delay output[3]", out[3], 0.0, 1.0e-6)?;
    check("fractional delay energy", out[1] + out[2], 1.0, 1.0e-6)?;

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(0.5);
    let out = run_delay_on_impulse(&mut delay, 5);
    check("sub-sample delay output[0]", out[0], 0.5, 1.0e-6)?;
    check("sub-sample delay output[1]", out[1], 0.5, 1.0e-6)?;
    check("sub-sample delay output[2]", out[2], 0.0, 1.0e-6)?;

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(0.0);
    check(
        "zero delay first",
        delay.process_audio_sample(0.5),
        0.5,
        1.0e-6,
    )?;
    check(
        "zero delay second",
        delay.process_audio_sample(-0.3),
        -0.3,
        1.0e-6,
    )?;

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(2.0);
    for _ in 0..10 {
        delay.process_audio_sample(1.0);
    }
    delay.reset();
    check(
        "reset clears state",
        delay.process_audio_sample(0.0),
        0.0,
        1.0e-6,
    )?;

    let mut delay = FDelay::new();
    delay.init(100.0, 2.0);
    delay.set_delay_samples(10.0);
    for _ in 0..50 {
        delay.process_audio_sample(1.0);
    }
    delay.reset_with_fade();
    for _ in 0..(64 + 10 + 10) {
        delay.process_audio_sample(0.0);
    }
    check(
        "reset with fade drain",
        delay.process_audio_sample(0.0),
        0.0,
        1.0e-6,
    )?;

    let mut delay_a = FDelay::new();
    delay_a.init(100.0, 0.5);
    delay_a.set_eased_delay_msec(20.0, true);
    let mut delay_b = FDelay::new();
    delay_b.init(100.0, 0.5);
    delay_b.set_delay_samples(2.0);
    let out_a = run_delay_on_impulse(&mut delay_a, 6);
    let out_b = run_delay_on_impulse(&mut delay_b, 6);
    for (index, (a, b)) in out_a.iter().zip(out_b.iter()).enumerate() {
        check(
            &format!("eased initial delay sample {index}"),
            *a,
            *b,
            1.0e-6,
        )?;
    }

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(2.0);
    delay.process_audio_sample(1.0);
    delay.process_audio_sample(0.0);
    delay.process_audio_sample(0.0);
    check("read delay 30ms", delay.read_delay_at(30.0), 1.0, 1.0e-6)?;
    check("read delay 20ms", delay.read_delay_at(20.0), 0.0, 1.0e-6)?;
    check("read delay 25ms", delay.read_delay_at(25.0), 0.5, 1.0e-6)?;

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(3.0);
    let out = run_delay_on_impulse(&mut delay, 100);
    check("wrap impulse", out[3], 1.0, 1.0e-6)?;
    for (index, sample) in out.iter().enumerate() {
        if index != 3 {
            check(&format!("wrap silence {index}"), *sample, 0.0, 1.0e-6)?;
        }
    }

    let mut delay = FDelay::new();
    delay.init(100.0, 0.5);
    delay.set_delay_samples(1.0);
    delay.set_output_attenuation_db(-20.0);
    let out = run_delay_on_impulse(&mut delay, 4);
    check("attenuation output[0]", out[0], 0.0, 1.0e-6)?;
    check("attenuation output[1]", out[1], 0.1, 1.0e-6)?;
    check("attenuation output[2]", out[2], 0.0, 1.0e-6)?;

    let input: Vec<f32> = (0..64)
        .map(|index| ((index % 7) as f32 - 3.0) * 0.1)
        .collect();
    let mut buffer_delay = FDelay::new();
    buffer_delay.init(100.0, 0.5);
    buffer_delay.set_delay_samples(1.25);
    let mut buffer_output = vec![0.0f32; input.len()];
    buffer_delay.process_audio_buffer(&input, &mut buffer_output);
    let mut sample_delay = FDelay::new();
    sample_delay.init(100.0, 0.5);
    sample_delay.set_delay_samples(1.25);
    for (index, sample) in input.iter().enumerate() {
        let expected = sample_delay.process_audio_sample(*sample);
        check(
            &format!("delay buffer matches sample loop {index}"),
            buffer_output[index],
            expected,
            1.0e-6,
        )?;
    }
    Ok(())
}

/// Run one mono filter for a block of constant input.
fn run_lpf_constant(filter: &mut FInterpolatedLPF, value: f32, samples: usize) -> f32 {
    let input = [value];
    let mut output = [0.0f32];
    for _ in 0..samples {
        filter.process_audio_frame(&input, &mut output);
    }
    output[0]
}

/// Run one mono high-pass filter for a block of constant input.
fn run_hpf_constant(filter: &mut FInterpolatedHPF, value: f32, samples: usize) -> f32 {
    let input = [value];
    let mut output = [0.0f32];
    for _ in 0..samples {
        filter.process_audio_frame(&input, &mut output);
    }
    output[0]
}

/// Port the UE6 InterpolatedOnePole automation test cases.
fn interpolated_one_pole_reference() -> Result<(), String> {
    let mut lpf = FInterpolatedLPF::new();
    lpf.init(48000.0, 1);
    lpf.start_frequency_interpolation(1000.0, 1);
    let last = run_lpf_constant(&mut lpf, 1.0, 500);
    check("LPF DC passthrough", last, 1.0, 1.0e-3)?;

    let mut lpf = FInterpolatedLPF::new();
    lpf.init(48000.0, 1);
    lpf.start_frequency_interpolation(1000.0, 1);
    let _ = run_lpf_constant(&mut lpf, 1.0, 100);
    lpf.reset();
    let mut zero_out = [0.0f32];
    lpf.process_audio_frame(&[0.0], &mut zero_out);
    check("LPF reset clears memory", zero_out[0], 0.0, 1.0e-6)?;

    let input: Vec<f32> = (0..128)
        .map(|index| ((index % 7) as f32 - 3.0) * 0.1)
        .collect();
    let mut lpf_buffer = FInterpolatedLPF::new();
    lpf_buffer.init(48000.0, 1);
    lpf_buffer.start_frequency_interpolation(1000.0, 1);
    let mut buffer_out = vec![0.0f32; input.len()];
    lpf_buffer.process_audio_buffer(&input, &mut buffer_out, input.len());
    let mut lpf_frame = FInterpolatedLPF::new();
    lpf_frame.init(48000.0, 1);
    lpf_frame.start_frequency_interpolation(1000.0, 1);
    for (index, sample) in input.iter().enumerate() {
        let mut frame_out = [0.0f32];
        lpf_frame.process_audio_frame(&[*sample], &mut frame_out);
        check(
            &format!("LPF buffer frame {index}"),
            buffer_out[index],
            frame_out[0],
            1.0e-5,
        )?;
    }

    let mut lpf = FInterpolatedLPF::new();
    lpf.init(48000.0, 2);
    lpf.start_frequency_interpolation(1000.0, 1);
    let frame = [1.0f32, 0.0];
    let mut out = [0.0f32; 2];
    for _ in 0..500 {
        lpf.process_audio_frame(&frame, &mut out);
    }
    check("LPF two-channel ch0", out[0], 1.0, 1.0e-3)?;
    check("LPF two-channel ch1", out[1], 0.0, 1.0e-3)?;

    let mut snap = FInterpolatedLPF::new();
    snap.init(48000.0, 1);
    snap.start_frequency_interpolation(1000.0, 1);
    let mut long = FInterpolatedLPF::new();
    long.init(48000.0, 1);
    long.start_frequency_interpolation(1000.0, 100);
    check(
        "first frequency change instant cutoff",
        snap.get_cutoff_frequency(),
        long.get_cutoff_frequency(),
        1.0e-5,
    )?;
    let mut snap_out = [0.0f32];
    let mut long_out = [0.0f32];
    snap.process_audio_frame(&[0.5], &mut snap_out);
    long.process_audio_frame(&[0.5], &mut long_out);
    check(
        "first frequency change instant output",
        snap_out[0],
        long_out[0],
        1.0e-5,
    )?;

    let mut hpf = FInterpolatedHPF::new();
    hpf.init(48000.0, 1);
    hpf.start_frequency_interpolation(1000.0, 1);
    let last = run_hpf_constant(&mut hpf, 1.0, 500);
    check("HPF DC rejection", last, 0.0, 1.0e-3)?;

    let mut hpf = FInterpolatedHPF::new();
    hpf.init(48000.0, 1);
    hpf.start_frequency_interpolation(1000.0, 1);
    let _ = run_hpf_constant(&mut hpf, 1.0, 100);
    hpf.reset();
    let mut zero_out = [0.0f32];
    hpf.process_audio_frame(&[0.0], &mut zero_out);
    check("HPF reset clears memory", zero_out[0], 0.0, 1.0e-6)?;

    let mut hpf_buffer = FInterpolatedHPF::new();
    hpf_buffer.init(48000.0, 1);
    hpf_buffer.start_frequency_interpolation(1000.0, 1);
    let mut buffer_out = vec![0.0f32; input.len()];
    hpf_buffer.process_audio_buffer(&input, &mut buffer_out, input.len());
    let mut hpf_frame = FInterpolatedHPF::new();
    hpf_frame.init(48000.0, 1);
    hpf_frame.start_frequency_interpolation(1000.0, 1);
    for (index, sample) in input.iter().enumerate() {
        let mut frame_out = [0.0f32];
        hpf_frame.process_audio_frame(&[*sample], &mut frame_out);
        check(
            &format!("HPF buffer frame {index}"),
            buffer_out[index],
            frame_out[0],
            1.0e-5,
        )?;
    }

    let mut hpf = FInterpolatedHPF::new();
    hpf.init(48000.0, 2);
    hpf.start_frequency_interpolation(1000.0, 1);
    let frame = [1.0f32, -0.5];
    let mut out = [0.0f32; 2];
    for _ in 0..500 {
        hpf.process_audio_frame(&frame, &mut out);
    }
    check("HPF two-channel ch0", out[0], 0.0, 1.0e-3)?;
    check("HPF two-channel ch1", out[1], 0.0, 1.0e-3)?;

    let mut lpf = FInterpolatedLPF::new();
    let mut hpf = FInterpolatedHPF::new();
    lpf.init(48000.0, 1);
    hpf.init(48000.0, 1);
    lpf.start_frequency_interpolation(1000.0, 1);
    hpf.start_frequency_interpolation(1000.0, 1);
    let mut lpf_out = [0.0f32];
    let mut hpf_out = [0.0f32];
    for _ in 0..500 {
        lpf.process_audio_frame(&[1.0], &mut lpf_out);
        hpf.process_audio_frame(&[1.0], &mut hpf_out);
    }
    check("LPF and HPF complementary LPF", lpf_out[0], 1.0, 1.0e-3)?;
    check("LPF and HPF complementary HPF", hpf_out[0], 0.0, 1.0e-3)?;
    Ok(())
}

/// Verify stereo delay routing modes and per-channel feedback biquad filtering (`DEV-006`).
fn stereo_delay_reference() -> Result<(), String> {
    let mut frame_delay = FDelayStereo::new();
    frame_delay.init(1000.0, 2, 0.25);
    frame_delay.set_mode(EStereoDelayMode::PingPong);
    frame_delay.set_delay_time_msec(2.0);
    frame_delay.set_feedback(0.5);
    frame_delay.set_dry_level(0.0);
    frame_delay.set_wet_level(1.0);
    frame_delay.set_filter_settings(EBiquadFilter::Lowpass, 150.0, 1.0);
    frame_delay.set_filter_enabled(true);

    let mut buf_delay = FDelayStereo::new();
    buf_delay.init(1000.0, 2, 0.25);
    buf_delay.set_mode(EStereoDelayMode::PingPong);
    buf_delay.set_delay_time_msec(2.0);
    buf_delay.set_feedback(0.5);
    buf_delay.set_dry_level(0.0);
    buf_delay.set_wet_level(1.0);
    buf_delay.set_filter_settings(EBiquadFilter::Lowpass, 150.0, 1.0);
    buf_delay.set_filter_enabled(true);

    let input = [
        1.0f32, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
    ];
    let mut frame_out = vec![0.0f32; input.len()];
    for i in 0..(input.len() / 2) {
        frame_delay.process_audio_frame(&input[i * 2..i * 2 + 2], &mut frame_out[i * 2..i * 2 + 2]);
    }
    let mut buf_out = vec![0.0f32; input.len()];
    buf_delay.process_audio(&input, &mut buf_out);
    for (idx, (a, b)) in frame_out.iter().zip(buf_out.iter()).enumerate() {
        check(
            &format!("stereo delay frame vs buffer[{idx}]"),
            *a,
            *b,
            1.0e-6,
        )?;
    }

    let mut cross = FDelayStereo::new();
    cross.init(1000.0, 2, 0.1);
    cross.set_mode(EStereoDelayMode::Cross);
    cross.set_delay_time_msec(2.0);
    cross.set_dry_level(0.0);
    cross.set_wet_level(1.0);
    let mut out = [0.0f32; 8];
    cross.process_audio(&[0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0], &mut out);
    check("Cross routes right input to left wet", out[4], 1.0, 1.0e-5)?;
    check("Cross right output stays silent", out[5], 0.0, 1.0e-5)?;
    Ok(())
}

/// Compare multi-block uniform partitioned FFT convolution against direct linear convolution.
fn fft_convolution_reference() -> Result<(), String> {
    let conv_settings = FConvolutionSettings {
        b_enable_hardware_acceleration: true,
        block_num_samples: 16,
        num_input_channels: 1,
        num_output_channels: 1,
        num_impulse_responses: 1,
        max_num_impulse_response_samples: 48,
    };
    let Some(mut conv) = FConvolutionFactory::new_convolution_algorithm(
        &conv_settings,
        Some("UniformPartitionConvolutionFactory"),
    ) else {
        return Err("Failed to acquire UniformPartitionConvolutionFactory".into());
    };
    let ir: Vec<f32> = (0..24).map(|i| 1.0 / (i as f32 + 1.0)).collect();
    conv.set_impulse_response(0, &ir);
    conv.set_matrix_gain(0, 0, 0, 1.0);

    let signal: Vec<f32> = (0..64).map(|i| ((i as f32) * 0.31).sin()).collect();
    let mut actual = Vec::with_capacity(64);
    for chunk in signal.as_chunks::<16>().0 {
        let mut out = vec![vec![0.0f32; 16]];
        conv.process_audio_block(&[chunk.to_vec()], &mut out);
        actual.extend_from_slice(&out[0]);
    }
    for (n, actual_val) in actual.iter().enumerate() {
        let mut expected = 0.0f32;
        for (k, h) in ir.iter().enumerate() {
            if n >= k {
                expected += signal[n - k] * h;
            }
        }
        check(
            &format!("FFT convolution sample[{n}]"),
            *actual_val,
            expected,
            1.0e-4,
        )?;
    }

    let scale =
        get_power_spectrum_scaling(64, EFFTScaling::MultipliedBySqrtFFTSize, EFFTScaling::None);
    check("VectorFFT power scaling", scale, 1.0 / 64.0, 1.0e-6)?;
    let fft_settings = FFFTSettings {
        log2_size: 6,
        arrays_128_bit_aligned: true,
        enable_hardware_acceleration: true,
    };
    let Some(mut fft) = FFFTFactory::new_fft_algorithm(&fft_settings, None) else {
        return Err("Missing default VectorFFT implementation".into());
    };
    let mut spec = vec![0.0f32; 66];
    let mut back = vec![0.0f32; 64];
    fft.forward_real_to_complex(&signal, &mut spec);
    fft.inverse_complex_to_real(&spec, &mut back);
    for (i, (orig, rec)) in signal.iter().zip(back.iter()).enumerate() {
        check(&format!("VectorFFT roundtrip[{i}]"), *rec, *orig, 1.0e-4)?;
    }
    Ok(())
}
/// Verify UE6 Cartesian-to-spherical transform, 2xN matrix ramping, filter mix, and submix chain parity.
fn mixer_architecture_reference() -> Result<(), String> {
    let (az, el, rad) = convert_cartesian_to_spherical([0.0, 0.0, -1.0]);
    check("spherical[0,0,-1] elevation", el, 0.0, 1.0e-5)?;
    check(
        "spherical[0,0,-1] azimuth",
        az,
        std::f32::consts::FRAC_PI_2,
        1.0e-5,
    )?;
    check("spherical[0,0,-1] radius", rad, 1.0, 1.0e-5)?;
    let (_, _, r_3412) = convert_cartesian_to_spherical([3.0, 4.0, 12.0]);
    check("spherical[3,4,12] radius", r_3412, 13.0, 1.0e-5)?;

    let src = [1.0f32, 0.5, 0.25, -0.5, 0.5, 0.25];
    let mut dst_const = [0.0f32; 6];
    buffer_vector_operations::mix_2channels_to_2channels_fast(
        &src,
        &mut dst_const,
        &[0.5, 0.25, 0.75, -0.5],
    );
    check("2x2 cross L0", dst_const[0], 0.875, 1.0e-6)?;
    check("2x2 cross R0", dst_const[1], 0.0, 1.0e-6)?;

    let mut dst_ramp = [0.0f32; 6];
    buffer_vector_operations::mix_2channels_to_2channels_fast_ramped(
        &src,
        &mut dst_ramp,
        &[1.0, 0.0, 0.0, 1.0],
        &[0.0, 1.0, 1.0, 0.0],
    );
    check("2x2 ramp frame0 L", dst_ramp[0], 1.0, 1.0e-6)?;
    check("2x2 ramp frame1 L", dst_ramp[2], 0.5 * (0.25 - 0.5), 1.0e-6)?;
    check("2x2 ramp frame2 R", dst_ramp[5], 0.5, 1.0e-6)?;

    let mut lpf_a = FInterpolatedLPF::new();
    let mut hpf_a = FInterpolatedHPF::new();
    lpf_a.init(48000.0, 2);
    hpf_a.init(48000.0, 2);
    let mut lpf_b = FInterpolatedLPF::new();
    let mut hpf_b = FInterpolatedHPF::new();
    lpf_b.init(48000.0, 2);
    hpf_b.init(48000.0, 2);
    let mut out_a = vec![0.0f32; 6];
    let mut scratch = vec![0.0f32; 6];
    float_array_math::array_filter_and_mix_in(
        &src,
        &mut out_a,
        0.5,
        2,
        true,
        1200.0,
        true,
        200.0,
        &mut lpf_a,
        &mut hpf_a,
        &mut scratch,
    );
    let mut ref_buf = src.to_vec();
    lpf_b.start_frequency_interpolation(1200.0, 3);
    lpf_b.process_buffer_in_place(&mut ref_buf, 6);
    lpf_b.stop_frequency_interpolation();
    hpf_b.start_frequency_interpolation(200.0, 3);
    hpf_b.process_buffer_in_place(&mut ref_buf, 6);
    hpf_b.stop_frequency_interpolation();
    let mut out_b = vec![0.0f32; 6];
    float_array_math::array_mix_in(&ref_buf, &mut out_b, 0.5);
    for (i, (&a, &b)) in out_a.iter().zip(out_b.iter()).enumerate() {
        check(&format!("array_filter_and_mix_in[{i}]"), a, b, 1.0e-6)?;
    }

    let mut device = FMixerDevice::new(48000, 2, 16).map_err(|e| format!("Device init: {e}"))?;
    device.initialize_hardware();
    let [main_id, _, reverb_id, eq_id] = device.init_required_submixes()?;
    device
        .source_manager
        .get_effects_manager()
        .set_reverb_effect_parameters(&FAudioEffectParameters::Reverb(
            FAudioReverbEffect::default(),
        ))?;
    let eq_params = FAudioEQEffect {
        gain: [0.25, 1.0, 1.0, 1.0],
        ..Default::default()
    };
    device
        .source_manager
        .get_effects_manager()
        .set_eq_effect_parameters(&FAudioEffectParameters::Eq(eq_params))?;
    let mut bytes = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    bytes.extend(48000_u32.to_le_bytes());
    bytes.extend(192000_u32.to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data\x08\0\0\0");
    for value in [16384_i16, 16384, 16384, 16384] {
        bytes.extend(value.to_le_bytes());
    }
    let wave = Arc::new(USoundWave::from_wave(&bytes).map_err(|e| format!("Wave: {e}"))?);
    let sid = device
        .source_manager
        .play(
            wave,
            FPlaybackParameters {
                looping: Some(true),
                ..Default::default()
            },
        )
        .map_err(|e| format!("Play: {e}"))?;
    device.source_manager.set_submix_send(
        sid,
        main_id,
        0.0,
        EMixerSourceSubmixSendStage::PostDistanceAttenuation,
    )?;
    device.source_manager.set_submix_send(
        sid,
        eq_id,
        1.0,
        EMixerSourceSubmixSendStage::PostDistanceAttenuation,
    )?;
    device.source_manager.set_submix_send(
        sid,
        reverb_id,
        0.25,
        EMixerSourceSubmixSendStage::PostDistanceAttenuation,
    )?;
    let _ = device.get_required_submix_id(ERequiredSubmixes::Reverb);
    let _ = FAudioBusKey::default();
    let _ = FSendFilterSettings::default();
    let _ = FMixerSourceSubmixOutputBufferSettings::default();
    let _ = FSpatializationParams::default();
    let _ = FMixerSourceSubmixOutputBuffer::new(2, 2, 4);
    let mut stream_out = vec![0.0f32; 32];
    assert!(device.on_process_audio_stream(&mut stream_out));
    assert!(stream_out.iter().any(|v| v.abs() > 0.05));
    Ok(())
}

/// Invoke each Quartz clock handle script command labeled by UE 6 caller name.
fn invoke_all_clock_handle_commands(handle: &mut UQuartzClockHandle) -> Vec<(&'static str, bool)> {
    let b = FQuartzQuantizationBoundary::default();
    vec![
        ("StartClock", handle.start_clock()),
        ("StopClock", handle.stop_clock(false)),
        ("PauseClock", handle.pause_clock()),
        ("ResumeClock", handle.resume_clock()),
        (
            "ResetTransportQuantized",
            handle.reset_transport_quantized(b.clone(), None),
        ),
        (
            "NotifyOnQuantizationBoundary",
            handle.notify_on_quantization_boundary(b.clone(), None, 0.0),
        ),
        (
            "StartOtherClock",
            handle.start_other_clock("QuartzClockHandleSpecOther", b.clone(), None),
        ),
        (
            "SubscribeToQuantizationEvent",
            handle.subscribe_to_quantization_event(EQuartzCommandQuantization::Beat, None),
        ),
        (
            "SubscribeToAllQuantizationEvents",
            handle.subscribe_to_all_quantization_events(None),
        ),
        (
            "SetMillisecondsPerTick",
            handle.set_milliseconds_per_tick(b.clone(), None, 100.0),
        ),
        (
            "SetTicksPerSecond",
            handle.set_ticks_per_second(b.clone(), None, 10.0),
        ),
        (
            "SetSecondsPerTick",
            handle.set_seconds_per_tick(b.clone(), None, 0.25),
        ),
        (
            "SetThirtySecondNotesPerMinute",
            handle.set_thirty_second_notes_per_minute(b.clone(), None, 960.0),
        ),
        (
            "SetBeatsPerMinute",
            handle.set_beats_per_minute(b, None, 60.0),
        ),
    ]
}

/// Assert dead-clock errors across all 14 Quartz handle script commands.
fn verify_dead_clock_errors(handle: &Arc<std::sync::Mutex<UQuartzClockHandle>>, clock_name: &str) {
    let (_, dead_log) = capture_quartz_script_errors(|| {
        let mut guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        let _ = invoke_all_clock_handle_commands(&mut guard);
    });
    for (idx, name) in [
        "StartClock",
        "StopClock",
        "PauseClock",
        "ResumeClock",
        "ResetTransportQuantized",
        "NotifyOnQuantizationBoundary",
        "StartOtherClock",
        "SubscribeToQuantizationEvent",
        "SubscribeToAllQuantizationEvents",
        "SetMillisecondsPerTick",
        "SetTicksPerSecond",
        "SetSecondsPerTick",
        "SetThirtySecondNotesPerMinute",
        "SetBeatsPerMinute",
    ]
    .iter()
    .enumerate()
    {
        let expected =
            format!("UQuartzClockHandle::{name}: the clock '{clock_name}' no longer exists");
        assert!(dead_log.raised_errors[idx].contains(&expected));
    }
}

/// Construct a minimal valid PCM16 stereo `USoundWave` for script error tests.
fn minimal_quartz_wave() -> Result<Arc<USoundWave>, String> {
    let mut bytes = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    bytes.extend_from_slice(&48_000u32.to_le_bytes());
    bytes.extend_from_slice(&192_000u32.to_le_bytes());
    bytes.extend_from_slice(b"\x04\0\x10\0data\x04\0\0\0\0\0\0\0");
    USoundWave::from_wave(&bytes)
        .map(Arc::new)
        .map_err(|e| format!("Build minimal wave: {e}"))
}

/// Assert `PlayQuantized` script error reporting across invalid inputs and suppressed CVar mode.
fn verify_play_quantized_errors(
    handle: &Arc<std::sync::Mutex<UQuartzClockHandle>>,
    clock_name: &str,
) -> Result<(), String> {
    set_should_raise_clock_handle_script_errors(false);
    let wave = minimal_quartz_wave()?;
    let (_, suppressed_log) = capture_quartz_script_errors(|| {
        assert!(
            !handle
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .stop_clock(false)
        );
        let _ = UQuartzSubsystem::play_quantized(
            Some(&mut FQuartzWorldContext::headless_world()),
            Some(Arc::clone(&wave)),
            Some(handle),
            FQuartzQuantizationBoundary::default(),
            None,
        );
    });
    assert!(suppressed_log.raised_errors.is_empty());
    assert!(!suppressed_log.warnings.is_empty());

    set_should_raise_clock_handle_script_errors(true);
    let (_, play_err_log) = capture_quartz_script_errors(|| {
        let _ = UQuartzSubsystem::play_quantized(
            Some(&mut FQuartzWorldContext::headless_world()),
            None,
            Some(handle),
            FQuartzQuantizationBoundary::default(),
            None,
        );
        let _ = UQuartzSubsystem::play_quantized(
            Some(&mut FQuartzWorldContext::headless_world()),
            Some(Arc::clone(&wave)),
            None,
            FQuartzQuantizationBoundary::default(),
            None,
        );
        let _ = UQuartzSubsystem::play_quantized(
            Some(&mut FQuartzWorldContext::headless_world()),
            Some(wave),
            Some(handle),
            FQuartzQuantizationBoundary::default(),
            None,
        );
    });
    assert!(play_err_log.raised_errors[0].contains("PlayQuantized: Component must not be None"));
    assert!(play_err_log.raised_errors[1].contains("PlayQuantized: ClockHandle must not be None"));
    assert!(play_err_log.raised_errors[2].contains(&format!(
        "PlayQuantized: the clock '{clock_name}' no longer exists"
    )));
    Ok(())
}

/// Port UE 6 `Audio.Quartz.ClockHandle` automation spec assertions.
fn quartz_clock_handle_reference() -> Result<(), String> {
    let prev_sim = simulate_no_audio_device();
    let prev_raise = should_raise_clock_handle_script_errors();
    set_simulate_no_audio_device(true);
    set_should_raise_clock_handle_script_errors(true);

    let mut sub = UQuartzSubsystem::new();
    let clock_name = "QuartzClockHandleSpec_Clock";
    let handle = sub
        .create_new_clock(
            Some(&mut FQuartzWorldContext::headless_world()),
            clock_name,
            FQuartzClockSettings::default(),
            false,
            true,
        )
        .ok_or("CreateNewClock returned None")?;
    {
        let guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(guard.get_clock_name(), clock_name);
        assert!(guard.does_clock_exist());
    }
    let (_, live_log) = capture_quartz_script_errors(|| {
        let mut guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        let results = invoke_all_clock_handle_commands(&mut guard);
        assert!(results.iter().all(|(_, ok)| *ok));
    });
    assert!(live_log.raised_errors.is_empty());

    sub.delete_clock_by_name(Some(&mut FQuartzWorldContext::headless_world()), clock_name);
    assert!(
        !handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .does_clock_exist()
    );
    verify_dead_clock_errors(&handle, clock_name);

    let (_, unconnected_log) = capture_quartz_script_errors(|| {
        let unconnected = UQuartzClockHandle::new();
        assert!(!unconnected.start_clock());
        assert!(!unconnected.does_clock_exist());
    });
    assert!(
        unconnected_log.raised_errors[0].contains(
            "UQuartzClockHandle::StartClock: this clock handle isn't connected to a clock"
        )
    );
    let (_, unsub_log) = capture_quartz_script_errors(|| {
        let guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        guard.unsubscribe_from_time_division(EQuartzCommandQuantization::Beat);
        guard.unsubscribe_from_all_time_divisions();
    });
    assert!(unsub_log.raised_errors.is_empty());

    verify_play_quantized_errors(&handle, clock_name)?;
    set_should_raise_clock_handle_script_errors(prev_raise);
    set_simulate_no_audio_device(prev_sim);
    Ok(())
}

/// Assert `None` and worldless context script errors on `UQuartzSubsystem`.
fn verify_subsystem_context_errors(sub: &mut UQuartzSubsystem) {
    let (_, none_log) = capture_quartz_script_errors(|| {
        let _ = sub.create_new_clock(None, "C", FQuartzClockSettings::default(), false, true);
        sub.delete_clock_by_name(None, "C");
        sub.delete_clock_by_handle(None, None);
        let _ = sub.get_handle_for_clock(None, "C");
        let _ = sub.get_game_thread_to_audio_render_thread_average_latency(None);
        let _ = sub.get_game_thread_to_audio_render_thread_min_latency(None);
        let _ = sub.get_game_thread_to_audio_render_thread_max_latency(None);
        let _ = sub.get_round_trip_average_latency(None);
        let _ = sub.get_round_trip_min_latency(None);
        let _ = sub.get_round_trip_max_latency(None);
    });
    for (idx, fn_name) in [
        "CreateNewClock",
        "DeleteClockByName",
        "DeleteClockByHandle",
        "GetHandleForClock",
        "GetGameThreadToAudioRenderThreadAverageLatency",
        "GetGameThreadToAudioRenderThreadMinLatency",
        "GetGameThreadToAudioRenderThreadMaxLatency",
        "GetRoundTripAverageLatency",
        "GetRoundTripMinLatency",
        "GetRoundTripMaxLatency",
    ]
    .iter()
    .enumerate()
    {
        let prefix = format!("UQuartzSubsystem::{fn_name}: ");
        assert!(none_log.raised_errors[idx].starts_with(&prefix));
        assert!(none_log.raised_errors[idx].contains("WorldContextObject must not be None"));
    }
    let (_, worldless_log) = capture_quartz_script_errors(|| {
        let missing = "QuartzSubsystemSpec_Missing";
        let _ = sub.create_new_clock(
            Some(&mut FQuartzWorldContext::worldless("Transient")),
            missing,
            FQuartzClockSettings::default(),
            false,
            true,
        );
        assert!(!sub.does_clock_exist(missing));
        let _ = sub.get_handle_for_clock(
            Some(&mut FQuartzWorldContext::worldless("Transient")),
            missing,
        );
    });
    assert!(worldless_log.raised_errors[0].contains("UQuartzSubsystem::CreateNewClock: "));
    assert!(worldless_log.raised_errors[0].contains("isn't in a world"));
    assert!(worldless_log.raised_errors[1].contains("UQuartzSubsystem::GetHandleForClock: "));
    assert!(worldless_log.raised_errors[1].contains("isn't in a world"));
}

/// Port UE 6 `Audio.Quartz.Subsystem` automation spec assertions and `DEV-007` offset check.
fn quartz_subsystem_reference() -> Result<(), String> {
    let prev_sim = simulate_no_audio_device();
    set_simulate_no_audio_device(true);
    let mut sub = UQuartzSubsystem::new();
    let clock_name = "QuartzSubsystemSpec_Clock";
    let ((created, found), create_log) = capture_quartz_script_errors(|| {
        let created = sub.create_new_clock(
            Some(&mut FQuartzWorldContext::headless_world()),
            clock_name,
            FQuartzClockSettings::default(),
            false,
            true,
        );
        let found =
            sub.get_handle_for_clock(Some(&mut FQuartzWorldContext::headless_world()), clock_name);
        (created, found)
    });
    assert!(create_log.raised_errors.is_empty());
    assert!(created.is_some());
    assert_eq!(
        found
            .ok_or("GetHandleForClock returned None")?
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_clock_name(),
        clock_name
    );
    assert!(sub.does_clock_exist(clock_name));
    sub.delete_clock_by_name(Some(&mut FQuartzWorldContext::headless_world()), clock_name);

    verify_subsystem_context_errors(&mut sub);
    let offset = FQuartzOffset::Milliseconds(10.0);
    assert_eq!(
        offset
            .get_offset_in_audio_frames(&FQuartzClockTickRate::from_bpm(60.0, 48_000.0), 48_000.0),
        480
    );
    set_simulate_no_audio_device(prev_sim);
    Ok(())
}

/// Run all ported UE6 SignalProcessing reference checks.
pub fn run() -> Result<(), String> {
    delay_reference().map_err(|e| format!("UE6 delay reference: {e}"))?;
    interpolated_one_pole_reference()
        .map_err(|e| format!("UE6 interpolated one-pole reference: {e}"))?;
    stereo_delay_reference().map_err(|e| format!("UE6 stereo delay reference: {e}"))?;
    fft_convolution_reference().map_err(|e| format!("UE6 FFT convolution reference: {e}"))?;
    mixer_architecture_reference().map_err(|e| format!("UE6 mixer architecture reference: {e}"))?;
    quartz_clock_handle_reference().map_err(|e| format!("UE6 Quartz handle reference: {e}"))?;
    quartz_subsystem_reference().map_err(|e| format!("UE6 Quartz subsystem reference: {e}"))?;
    audio_ue6_mixer_parity::run().map_err(|e| format!("UE6 mixer parity: {e}"))?;
    Ok(())
}
