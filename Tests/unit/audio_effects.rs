use signal_processing::amp::FAmp;
use signal_processing::bit_crusher::FBitCrusher;
use signal_processing::channel_map;
use signal_processing::dsp;
use signal_processing::eq::FEqualizer;
use signal_processing::filter::EBiquadFilter;
use signal_processing::foldback_distortion::FFoldbackDistortion;
use signal_processing::lfo::ELFO;
use signal_processing::linkwitz_riley_band_splitter::{
    FLinkwitzRileyBandSplitter, FMultibandBuffer,
};
use signal_processing::mel_scale::{
    FMelSpectrumKernelSettings, hz_to_mel, mel_to_hz, new_mel_spectrum_kernel_transform,
};
use signal_processing::midi_note_quantizer::{EMusicalScale, FMidiNoteQuantizer, ScaleDegreeSet};
use signal_processing::multi_mono as multi;
use signal_processing::perlin_noise::{perlin_value_noise_1d, perlin_value_noise_1d_buffer};
use signal_processing::phaser::FPhaser;
use signal_processing::sin_osc::FSineOsc;
use signal_processing::sine_wave_table_osc::{FSineWaveTableOsc, get_wave_table};
use signal_processing::variable_pole_filter::{EFilterOrder, FVariablePoleFilter};
use signal_processing::volume_fader::{EFaderCurve, FVolumeFader};
use signal_processing::wave_shaper::{EWaveShaperType, FWaveShaper};

/// Compare two floats with a small tolerance.
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-5 * (1.0 + left.abs().max(right.abs()))
}

/// Verify amp gain ramping, pan and velocity scaling.
fn amp_effect() -> Result<(), String> {
    let mut amp = FAmp::new();
    amp.init(0, None);
    amp.set_gain(1.0);
    amp.set_pan(0.0);
    amp.update();
    let (center_left, center_right) = dsp::get_stereo_pan(0.0);
    let mut left = 0.0;
    let mut right = 0.0;
    for _ in 0..257 {
        let (out_left, out_right) = amp.process_audio_mono(1.0);
        left = out_left;
        right = out_right;
    }
    assert!(close(left, center_left));
    assert!(close(right, center_right));
    amp.set_pan(1.0);
    amp.update();
    for _ in 0..257 {
        let (out_left, out_right) = amp.process_audio_mono(1.0);
        left = out_left;
        right = out_right;
    }
    let (left_pan, right_pan) = dsp::get_stereo_pan(1.0);
    assert!(close(left, left_pan));
    assert!(close(right, right_pan));
    let mut gains_left = 1.0;
    let mut gains_right = 1.0;
    amp.generate(&mut gains_left, &mut gains_right);
    assert!(close(gains_left, left_pan));
    assert!(close(gains_right, right_pan));
    amp.set_gain_range(0.0, 0.5);
    amp.set_gain(10.0);
    amp.set_pan(0.0);
    amp.update();
    let (limited_left, limited_right) = amp.process_audio_stereo(1.0, 1.0);
    assert!(limited_left <= 1.0 && limited_right <= 1.0);
    amp.reset();
    Ok(())
}

/// Verify bit depth and sample-rate reduction.
fn bit_crusher() -> Result<(), String> {
    let mut crusher = FBitCrusher::new();
    assert!(close(FBitCrusher::get_max_bit_depth(), 32.0));
    crusher.init(48000.0, 2);
    crusher.set_bit_depth_crush(2.0);
    crusher.set_sample_rate_crush(48000.0);
    assert!(close(crusher.get_bit_depth(), 2.0));
    let input = [0.7f32, -0.2, 0.1, 0.3];
    let mut output = [0.0f32; 4];
    crusher.process_audio(&input, &mut output);
    let expected = [0.75f32, -0.25, 0.0, 0.25];
    for (actual, expected) in output.iter().zip(expected) {
        assert!(close(*actual, expected));
    }
    Ok(())
}

/// Verify foldback threshold and output gain behavior.
fn foldback_distortion() -> Result<(), String> {
    let mut distortion = FFoldbackDistortion::new();
    distortion.init(48000.0, 1);
    distortion.set_input_gain_db(0.0);
    distortion.set_output_gain_db(0.0);
    assert!(close(distortion.process_audio_sample(0.25), 0.25));
    assert!(close(distortion.process_audio_sample(0.75), 0.25));
    assert!(close(distortion.process_audio_sample(1.25), -0.25));
    assert!(close(distortion.process_audio_sample(-0.75), -0.25));
    distortion.set_threshold_db(-6.020_6);
    distortion.set_output_gain_db(6.020_6);
    let mut output = [0.0f32; 2];
    distortion.process_audio(&[0.25, 0.75], &mut output);
    assert!(output.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify wave shaper transfer functions and bias.
fn wave_shaper() -> Result<(), String> {
    let mut shaper = FWaveShaper::new();
    shaper.init(48000.0);
    shaper.set_amount(1.0);
    shaper.set_bias(0.0);
    shaper.set_output_gain_linear(1.0);
    assert!(close(shaper.process_audio(1.0), 1.0));
    assert!(close(shaper.process_audio(-1.0), -1.0));
    assert!(close(shaper.process_audio(0.0), 0.0));

    let mut input = [0.5f32];
    let mut output = [0.0f32];
    shaper.set_type(EWaveShaperType::Cubic);
    shaper.process_audio_buffer(&input, &mut output);
    assert!(close(output[0], 0.5 - 0.5 * 0.5 * 0.5 / 3.0));

    let clip_input = [2.0f32];
    let mut clip_output = [0.0f32];
    shaper.set_type(EWaveShaperType::HardClip);
    shaper.process_audio_buffer(&clip_input, &mut clip_output);
    assert!(close(clip_output[0], 1.0));

    shaper.set_type(EWaveShaperType::Sin);
    input[0] = 0.5;
    shaper.process_audio_buffer(&input, &mut output);
    assert!(close(output[0], dsp::fast_sin3(0.5)));

    shaper.set_type(EWaveShaperType::Tanh);
    shaper.process_audio_buffer(&input, &mut output);
    assert!(close(output[0], dsp::fast_tanh(0.5) / dsp::fast_tanh(1.0)));
    shaper.set_bias(0.5);
    let biased = shaper.process_audio(0.5);
    assert!(biased.is_finite());
    shaper.set_output_gain_db(0.0);
    Ok(())
}

/// Verify volume fader curves, interpolation and target tracking.
fn volume_fader() -> Result<(), String> {
    let mut fader = FVolumeFader::new();
    assert!(close(fader.get_volume(), 1.0));
    fader.set_volume(0.5);
    assert!(close(fader.get_volume(), 0.5));
    fader.start_fade(1.0, 1.0, EFaderCurve::Linear);
    assert!(fader.is_fading());
    assert!(fader.is_fading_in());
    assert!(close(fader.get_volume_after_time(0.5), 0.75));
    fader.update(0.5);
    assert!(close(fader.get_volume(), 1.0));
    assert!(!fader.is_fading());
    fader.start_fade(0.5, 1.0, EFaderCurve::Logarithmic);
    assert!(fader.is_fading_out());
    assert!(close(fader.get_target_volume(), 0.5));
    fader.update(0.5);
    assert!(fader.get_volume().is_finite());
    fader.stop_fade();
    assert!(!fader.is_fading());
    fader.set_active_duration(2.0);
    assert!(fader.is_active());
    fader.deactivate();
    assert!(!fader.is_active());
    fader.activate();
    assert!(fader.is_active());
    Ok(())
}

/// Verify equalizer band control and passthrough behavior.
fn equalizer() -> Result<(), String> {
    let mut equalizer = FEqualizer::new();
    equalizer.init(48000.0, 1, 2);
    equalizer.set_band_enabled(0, false);
    let input = [0.25f32, -0.5];
    let mut output = [0.0f32; 2];
    equalizer.process_audio_frame(&input, &mut output);
    assert!(close(output[0], input[0]));
    assert!(close(output[1], input[1]));
    equalizer.set_band_enabled(0, true);
    equalizer.set_band_params(0, 1000.0, 1.0, 6.0);
    equalizer.set_band_frequency(0, 1200.0);
    equalizer.set_band_bandwidth(0, 1.5);
    equalizer.set_band_gain_db(0, 3.0);
    let mut buffer = vec![0.0f32; 64];
    equalizer.process_audio_buffer(&[0.0; 64], &mut buffer);
    assert!(buffer.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify multi-mono channel mixing matrices.
fn multi_mono_mix() -> Result<(), String> {
    let mut stereo = [0.0f32; 4];
    multi::multi_mono_mix_up_or_down(
        &[1.0, 2.0, 10.0, 20.0],
        &mut stereo,
        2,
        &[1.0, 0.0, 0.0, 1.0],
        2,
        2,
    );
    assert_eq!(stereo, [1.0, 2.0, 10.0, 20.0]);
    let mut mono_to_stereo = [0.0f32; 4];
    multi::multi_mono_mix_up_or_down(&[1.0, 2.0], &mut mono_to_stereo, 2, &[1.0, 1.0], 1, 2);
    assert_eq!(mono_to_stereo, [1.0, 2.0, 1.0, 2.0]);
    Ok(())
}

/// Verify sine oscillator recurrence and frequency changes.
fn sine_oscillator() -> Result<(), String> {
    let mut oscillator = FSineOsc::new();
    oscillator.init(48000, 440.0, 1.0, 0.0);
    assert!(close(oscillator.get_frequency(), 440.0));
    let omega = 2.0 * std::f32::consts::PI * 440.0 / 48000.0;
    let first = oscillator.process_audio();
    assert!(close(first, -omega.sin()));
    for _ in 0..64 {
        let sample = oscillator.process_audio();
        assert!(sample.is_finite() && sample.abs() <= 1.05);
    }
    oscillator.set_frequency(880.0);
    assert!(close(oscillator.get_frequency(), 880.0));
    oscillator.set_scale(0.5);
    oscillator.set_add(0.25);
    let sample = oscillator.process_audio();
    assert!((sample - 0.25).abs() <= 0.51);
    let initialized = FSineOsc::with_params(48000, 220.0, 1.0, 0.0);
    assert!(close(initialized.get_frequency(), 220.0));
    Ok(())
}

/// Verify MIDI note quantization against scale and chord definitions.
fn midi_note_quantizer() -> Result<(), String> {
    assert!(close(
        FMidiNoteQuantizer::quantize_midi_note(60.4, 60.0, EMusicalScale::Major, false),
        60.0
    ));
    assert!(close(
        FMidiNoteQuantizer::quantize_midi_note(62.4, 60.0, EMusicalScale::Major, false),
        62.0
    ));
    assert!(close(
        FMidiNoteQuantizer::quantize_midi_note(64.9, 60.0, EMusicalScale::Major, true),
        64.0
    ));
    assert!(close(
        FMidiNoteQuantizer::quantize_value_to_scale_degree(1.4, &[0.0, 2.0, 4.0], 12.0),
        2.0
    ));
    let set = ScaleDegreeSet::new(&[0.0, 2.0, 4.0], &[0.0, 4.0]);
    assert_eq!(set.get_scale_degree_set(false), &[0.0, 2.0, 4.0]);
    assert_eq!(set.get_scale_degree_set(true), &[0.0, 4.0]);
    let whole_tone =
        signal_processing::midi_note_quantizer::scale_degree_set(EMusicalScale::WholeTone);
    assert_eq!(
        whole_tone.get_scale_degree_set(true),
        &[0.0, 4.0, 6.0, 10.0]
    );
    Ok(())
}

/// Verify phaser initialization, controls and stereo processing.
fn phaser() -> Result<(), String> {
    let mut phaser = FPhaser::new();
    phaser.init(48000.0, 2);
    phaser.set_frequency(1.5);
    phaser.set_wet_level(0.5);
    phaser.set_feedback(0.3);
    phaser.set_lfo_type(ELFO::Sine);
    phaser.set_quad_phase(true);
    let frames = 512usize;
    let mut input = vec![0.0f32; frames * 2];
    for frame in 0..frames {
        let value = (frame as f32 * 0.05).sin() * 0.2;
        input[frame * 2] = value;
        input[frame * 2 + 1] = -value;
    }
    let mut output = vec![0.0f32; input.len()];
    phaser.process_audio(&input, &mut output);
    assert!(output.iter().all(|sample| sample.is_finite()));
    assert!(output.iter().any(|sample| *sample != 0.0));
    let frame_in = [0.25f32, -0.25];
    let mut frame_out = [0.0f32; 2];
    phaser.process_audio_frame(&frame_in, &mut frame_out);
    assert!(frame_out.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify mel frequency conversion and sparse kernel construction.
fn mel_scale() -> Result<(), String> {
    assert!(close(mel_to_hz(0.0), 0.0));
    assert!(close(hz_to_mel(0.0), 0.0));
    let mel = hz_to_mel(1000.0);
    assert!(close(hz_to_mel(mel_to_hz(mel)), mel));
    let settings = FMelSpectrumKernelSettings {
        num_bands: 3,
        ..FMelSpectrumKernelSettings::default()
    };
    let kernel = new_mel_spectrum_kernel_transform(&settings, 1024, 48000.0);
    assert_eq!(kernel.get_num_in_elements(), 513);
    assert_eq!(kernel.get_num_out_elements(), 3);
    let mut input = vec![0.0f32; 513];
    for (index, value) in input.iter_mut().enumerate() {
        *value = index as f32 * 0.001;
    }
    let mut output = Vec::new();
    kernel.transform_array(&input, &mut output);
    assert_eq!(output.len(), 3);
    assert!(output.iter().all(|value| value.is_finite()));
    assert!(output.iter().any(|value| *value > 0.0));
    Ok(())
}

/// Verify octave-summed Perlin value noise and buffer output.
fn perlin_noise() -> Result<(), String> {
    for index in 0..64 {
        let value = perlin_value_noise_1d(index as f32 * 0.17, 3);
        assert!(value.is_finite());
        assert!((-1.0..=1.0).contains(&value));
    }
    assert_eq!(perlin_value_noise_1d(0.5, 0), 0.0);
    let input = [0.0f32, 0.25, 0.5, 0.75];
    let mut output = [0.0f32; 4];
    perlin_value_noise_1d_buffer(&input, 0.1, 2, &mut output);
    for (index, x) in input.iter().enumerate() {
        assert!(close(output[index], perlin_value_noise_1d(*x + 0.1, 2)));
    }
    Ok(())
}

/// Verify wave-table oscillator phase, table and interpolation.
fn sine_wave_table_oscillator() -> Result<(), String> {
    assert_eq!(get_wave_table().len(), 4096);
    let mut oscillator = FSineWaveTableOsc::new();
    oscillator.init(48000.0, 440.0, 0.25);
    let mut output = [0.0f32; 32];
    oscillator.generate(&mut output, 32);
    assert!(close(output[0], 1.0));
    assert!(output.iter().all(|sample| sample.is_finite()));
    oscillator.set_frequency_hz(880.0);
    assert!(close(oscillator.get_frequency_hz(), 880.0));
    oscillator.set_sample_rate(96000.0);
    oscillator.set_phase(0.5);
    oscillator.reset();
    let mut block = [0.0f32; 16];
    oscillator.generate(&mut block, 16);
    assert!(block.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify cascaded variable-pole filter processing.
fn variable_pole_filter() -> Result<(), String> {
    let mut filter = FVariablePoleFilter::new();
    filter.init(
        EFilterOrder::FourPole,
        48000.0,
        1,
        1000.0,
        EBiquadFilter::Lowpass,
        2.0,
        0.0,
    );
    assert_eq!(filter.get_filters().len(), 2);
    let mut frame_output = [0.0f32];
    filter.process_audio_frame(&[0.25], &mut frame_output);
    assert!(frame_output[0].is_finite());
    filter.set_params(EBiquadFilter::Highpass, 500.0, 2.0, 0.0);
    filter.reset();
    let input = vec![1.0f32; 16];
    let mut output = vec![0.0f32; 16];
    filter.process_audio_buffer(&input, &mut output, 16);
    assert!(output.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify Linkwitz-Riley band splitting and passthrough behavior.
fn linkwitz_riley_band_splitter() -> Result<(), String> {
    let mut splitter = FLinkwitzRileyBandSplitter::new();
    splitter.init(1, 48000.0, EFilterOrder::FourPole, true, &[500.0, 2000.0]);
    let mut frame_output = FMultibandBuffer::new(3, 1);
    splitter.process_audio_frame(&[1.0], &mut frame_output);
    assert!(
        frame_output
            .bands()
            .all(|band| band.len() == 1 && band[0].is_finite())
    );
    let input: Vec<f32> = (0..64).map(|index| (index as f32 * 0.2).sin()).collect();
    let mut buffer_output = FMultibandBuffer::new(3, 64);
    splitter.process_audio_buffer(&input, &mut buffer_output, 64);
    for band in buffer_output.bands() {
        assert!(band.iter().all(|sample| sample.is_finite()));
    }
    splitter.set_crossovers(&[400.0, 1800.0]);
    let mut mono = FLinkwitzRileyBandSplitter::new();
    mono.init(2, 48000.0, EFilterOrder::TwoPole, true, &[]);
    let mut passthrough = FMultibandBuffer::new(1, 2);
    mono.process_audio_frame(&[0.25, -0.5], &mut passthrough);
    assert_eq!(passthrough.band(0), &[0.25, -0.5]);
    Ok(())
}

/// Verify mono, stereo, center-only and Vorbis channel maps.
fn channel_maps() -> Result<(), String> {
    let mut mono_map = Vec::new();
    let mono_params = channel_map::FChannelMapParams {
        num_input_channels: 2,
        num_output_channels: 1,
        ..channel_map::FChannelMapParams::default()
    };
    assert!(channel_map::create_2d_channel_map(
        &mono_params,
        &mut mono_map
    ));
    assert_eq!(mono_map, vec![0.707, 0.707]);
    let mut stereo_map = Vec::new();
    let stereo_params = channel_map::FChannelMapParams {
        num_input_channels: 1,
        num_output_channels: 2,
        mono_upmix_method: channel_map::EChannelMapMonoUpmixMethod::Linear,
        ..channel_map::FChannelMapParams::default()
    };
    assert!(channel_map::create_2d_channel_map(
        &stereo_params,
        &mut stereo_map
    ));
    assert_eq!(stereo_map, vec![0.5, 0.5]);
    let mut center_map = Vec::new();
    let center_params = channel_map::FChannelMapParams {
        num_input_channels: 1,
        num_output_channels: 6,
        b_is_center_channel_only: true,
        ..channel_map::FChannelMapParams::default()
    };
    assert!(channel_map::create_2d_channel_map(
        &center_params,
        &mut center_map
    ));
    assert_eq!(center_map, vec![0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    let mut input_major_map = Vec::new();
    let input_major_params = channel_map::FChannelMapParams {
        num_input_channels: 2,
        num_output_channels: 3,
        order: channel_map::EChannelMapOrder::InputMajorOrder,
        ..channel_map::FChannelMapParams::default()
    };
    assert!(channel_map::create_2d_channel_map(
        &input_major_params,
        &mut input_major_map
    ));
    assert_eq!(input_major_map, vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let mut vorbis_map = Vec::new();
    assert!(channel_map::create_vorbis_2d_channel_map(
        2,
        channel_map::EChannelMapOrder::OutputMajorOrder,
        &mut vorbis_map
    ));
    assert_eq!(vorbis_map.len(), 12);
    assert_eq!(&vorbis_map[..4], &[1.0, 0.0, 0.707, 0.707]);
    Ok(())
}

/// Run all audio effect checks.
pub fn run() -> Result<(), String> {
    amp_effect().map_err(|e| format!("Amp: {e}"))?;
    bit_crusher().map_err(|e| format!("Bit crusher: {e}"))?;
    foldback_distortion().map_err(|e| format!("Foldback distortion: {e}"))?;
    wave_shaper().map_err(|e| format!("Wave shaper: {e}"))?;
    volume_fader().map_err(|e| format!("Volume fader: {e}"))?;
    equalizer().map_err(|e| format!("Equalizer: {e}"))?;
    multi_mono_mix().map_err(|e| format!("Multi-mono mix: {e}"))?;
    sine_oscillator().map_err(|e| format!("Sine oscillator: {e}"))?;
    midi_note_quantizer().map_err(|e| format!("MIDI note quantizer: {e}"))?;
    phaser().map_err(|e| format!("Phaser: {e}"))?;
    mel_scale().map_err(|e| format!("Mel scale: {e}"))?;
    perlin_noise().map_err(|e| format!("Perlin noise: {e}"))?;
    sine_wave_table_oscillator().map_err(|e| format!("Sine wave table oscillator: {e}"))?;
    variable_pole_filter().map_err(|e| format!("Variable pole filter: {e}"))?;
    linkwitz_riley_band_splitter().map_err(|e| format!("Linkwitz-Riley band splitter: {e}"))?;
    channel_maps().map_err(|e| format!("Channel maps: {e}"))?;
    Ok(())
}
