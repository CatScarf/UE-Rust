use signal_processing::audio_fft::get_power_spectrum_scaling;
use signal_processing::convolution_algorithm::{FConvolutionFactory, FConvolutionSettings};
use signal_processing::delay::FDelay;
use signal_processing::delay_stereo::{EStereoDelayMode, FDelayStereo};
use signal_processing::fft_algorithm::{EFFTScaling, FFFTFactory, FFFTSettings};
use signal_processing::filter::EBiquadFilter;
use signal_processing::interpolated_one_pole::{FInterpolatedHPF, FInterpolatedLPF};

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
/// Run all ported UE6 SignalProcessing reference checks.
pub fn run() -> Result<(), String> {
    delay_reference().map_err(|e| format!("UE6 delay reference: {e}"))?;
    interpolated_one_pole_reference()
        .map_err(|e| format!("UE6 interpolated one-pole reference: {e}"))?;
    stereo_delay_reference().map_err(|e| format!("UE6 stereo delay reference: {e}"))?;
    fft_convolution_reference().map_err(|e| format!("UE6 FFT convolution reference: {e}"))?;
    Ok(())
}
