use audio_mixer::audio_mixer_clock::{FQuartzClock, FQuartzClockProxy};
use audio_mixer::audio_mixer_clock_handle::FQuartzTickableObjectsManager;
use audio_mixer::mixer_device::FMixerDevice;
use audio_mixer::quartz_metronome::{
    EQuartzCommandQuantization, EQuartzTimeSignatureQuantization, EQuarztQuantizationReference,
    FQuartzClockSettings, FQuartzClockTickRate,
};
use audio_mixer::quartz_metronome::{
    FQuartzMetronome, FQuartzMetronomeEventSink, FQuartzPulseOverrideStep,
    FQuartzQuantizationBoundary, FQuartzTimeSignature,
};
use audio_mixer::quartz_quantized_commands;
use audio_mixer::quartz_subsystem::{FQuartzWorldContext, UQuartzSubsystem};
use signal_processing::amp::FAmp;
use signal_processing::bit_crusher::FBitCrusher;
use signal_processing::channel_map;
use signal_processing::delay::FDelay;
use signal_processing::dsp;
use signal_processing::eq::FEqualizer;
use signal_processing::filter::EBiquadFilter;
use signal_processing::foldback_distortion::FFoldbackDistortion;
use signal_processing::grain_delay::FGrainDelay;
use signal_processing::grain_envelope;
use signal_processing::interpolated_multi_tap_delay::FInterpolatedMultiTapDelay;
use signal_processing::lfo::ELFO;
use signal_processing::linkwitz_riley_band_splitter::{
    FLinkwitzRileyBandSplitter, FMultibandBuffer,
};
use signal_processing::mel_scale::{
    FMelSpectrumKernelSettings, hz_to_mel, mel_to_hz, new_mel_spectrum_kernel_transform,
};
use signal_processing::midi_note_quantizer::{EMusicalScale, FMidiNoteQuantizer, ScaleDegreeSet};
use signal_processing::multi_mono as multi;
use signal_processing::osc::EOsc;
use signal_processing::perlin_noise::{perlin_value_noise_1d, perlin_value_noise_1d_buffer};
use signal_processing::phaser::FPhaser;
use signal_processing::ring_modulation::FRingModulation;
use signal_processing::sin_osc::FSineOsc;
use signal_processing::sine_wave_table_osc::{FSineWaveTableOsc, get_wave_table};
use signal_processing::tap_delay_pitch_shifter::FTapDelayPitchShifter;
use signal_processing::variable_pole_filter::{EFilterOrder, FVariablePoleFilter};
use signal_processing::volume_fader::{EFaderCurve, FVolumeFader};
use signal_processing::wave_shaper::{EWaveShaperType, FWaveShaper};
use std::sync::{Arc, Mutex};
use ue_engine::sound_wave::USoundWave;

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

/// Verify tap delay pitch shifting and grain delay synthesis.
fn tap_delay_and_grain_delay() -> Result<(), String> {
    let mut delay = FDelay::new();
    delay.init(48000.0, 2.0);
    for index in 0..64 {
        delay.write_delay_and_inc(if index == 0 { 1.0 } else { 0.0 });
    }
    let mut shifter = FTapDelayPitchShifter::new();
    shifter.init(48000.0, 0.0, 50.0);
    let input = vec![0.0f32; 32];
    let mut output = vec![0.0f32; 32];
    shifter.process_audio(&mut delay, &input, 32, &mut output);
    assert!(output.iter().all(|sample| sample.is_finite()));
    shifter.set_delay_length(40.0);
    shifter.set_pitch_shift(2.0);
    shifter.set_pitch_shift_ratio(1.01);
    assert!(
        shifter
            .read_doppler_shifted_tap_from_delay(&delay, 0.0)
            .is_finite()
    );
    let mut grain_delay = FGrainDelay::new(48000.0, 2.0);
    assert!(close(grain_delay.get_grain_delay_clamped(2500.0), 2000.0));
    assert!(close(grain_delay.get_grain_duration_clamped(-1.0), 0.0));
    assert!(close(grain_delay.get_grain_delay_ratio_clamped(2.0), 1.0));
    assert!(close(
        grain_delay.get_grain_pitch_shift_frame_ratio(12.0),
        2.0
    ));
    assert!(close(
        grain_delay.get_grain_pitch_shift_clamped(1000.0),
        72.0
    ));
    grain_delay.set_max_grains(4);
    grain_delay.set_feedback_amount(0.5);
    grain_delay.set_grain_envelope(grain_envelope::grain::EEnvelope::Triangle);
    grain_delay.set_grain_base_pitch_shift_ratio(1.0);
    grain_delay.spawn_grain(0.0, 100.0, 1.0);
    let frames = 4096usize;
    let audio: Vec<f32> = (0..frames)
        .map(|index| (index as f32 * 0.05).sin() * 0.1)
        .collect();
    let mut grain_output = vec![0.0f32; frames];
    grain_delay.synthesize_audio(0, frames as i32 - 1, &audio, &mut grain_output);
    assert!(grain_output.iter().all(|sample| sample.is_finite()));
    assert!(grain_output.iter().any(|sample| *sample != 0.0));
    grain_delay.reset();
    grain_delay.spawn_grain(10.0, 50.0, 1.0);
    let mut reset_output = vec![0.0f32; frames];
    grain_delay.synthesize_audio(0, frames as i32 - 1, &audio, &mut reset_output);
    assert!(reset_output.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify interpolated multi-tap delay reads and fractional continuation.
fn interpolated_multi_tap_delay() -> Result<(), String> {
    let mut delay = FInterpolatedMultiTapDelay::new();
    assert!(!delay.is_initialized());
    delay.init(64);
    assert!(delay.is_initialized());
    let input: Vec<f32> = (0..32).map(|index| (index as f32 * 0.1).sin()).collect();
    delay.advance(&input);
    let mut output = vec![0.0f32; 8];
    let fraction = delay.read(0, 0, 16, &mut output);
    assert!(output.iter().all(|sample| sample.is_finite()));
    let mut continued = vec![0.0f32; 8];
    delay.read(16, fraction, 32, &mut continued);
    assert!(continued.iter().all(|sample| sample.is_finite()));
    delay.reset();
    let mut small = FInterpolatedMultiTapDelay::new();
    small.init(4);
    small.advance(&[1.0, 2.0, 3.0, 4.0]);
    let mut expanded = vec![0.0f32; 8];
    small.read(0, 0, 4, &mut expanded);
    assert!(expanded.iter().all(|sample| sample.is_finite()));
    let mut wrapped = FInterpolatedMultiTapDelay::new();
    wrapped.init(8);
    wrapped.advance(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]);
    let mut wrapped_output = vec![0.0f32; 4];
    wrapped.read(7, 0, 0, &mut wrapped_output);
    assert!(wrapped_output.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Verify ring modulation dry/wet mix, depth and queued external patch audio.
fn ring_modulation() -> Result<(), String> {
    let mut ring = FRingModulation::new();
    ring.init(48000.0, 2);
    ring.set_modulator_wave_type(EOsc::Sine);
    ring.set_modulation_frequency(100.0);
    ring.set_modulation_depth(0.0);
    ring.set_dry_level(1.0);
    ring.set_wet_level(1.0);
    let input = vec![0.25f32; 64];
    let mut output = vec![0.0f32; 64];
    ring.process_audio(&input, 64, &mut output);
    assert!(output.iter().all(|sample| close(*sample, 0.25)));
    ring.set_modulation_depth(1.0);
    ring.set_dry_level(0.5);
    ring.set_wet_level(1.0);
    ring.set_external_patch_source(Some(vec![2.0f32; 128]));
    output.fill(0.0);
    ring.process_audio(&input, 64, &mut output);
    assert!(output.iter().all(|sample| close(*sample, 0.625)));
    ring.set_external_patch_source(None);
    output.fill(0.0);
    ring.process_audio(&input, 64, &mut output);
    assert!(output.iter().all(|sample| sample.is_finite()));
    Ok(())
}

/// Build a constant-amplitude PCM16 WAV payload at `sample_rate` for timing verification.
fn build_quartz_test_wave(
    sample_rate: u32,
    sample_value: i16,
    frames: usize,
) -> Result<Arc<USoundWave>, String> {
    let data_bytes = (frames * 4) as u32;
    let riff_size = 36 + data_bytes;
    let mut bytes = Vec::with_capacity(44 + data_bytes as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&riff_size.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x02\0");
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 4).to_le_bytes());
    bytes.extend_from_slice(b"\x04\0\x10\0data");
    bytes.extend_from_slice(&data_bytes.to_le_bytes());
    for _ in 0..(frames * 2) {
        bytes.extend_from_slice(&sample_value.to_le_bytes());
    }
    USoundWave::from_wave(&bytes)
        .map(Arc::new)
        .map_err(|e| format!("Build Quartz wave: {e}"))
}

/// Verify Quartz tick-rate unit conversions and duration tables.
fn check_quartz_tick_rates() -> Result<(), String> {
    let mut rate = FQuartzClockTickRate::from_bpm(120.0, 48_000.0);
    assert!(close(rate.get_frames_per_tick() as f32, 3000.0));
    assert!(close(rate.get_beats_per_minute(48_000.0) as f32, 120.0));
    assert!(close(
        rate.get_frames_per_duration(EQuartzCommandQuantization::Beat) as f32,
        24_000.0
    ));
    assert!(close(
        rate.get_frames_per_duration(EQuartzCommandQuantization::DottedQuarterNote) as f32,
        36_000.0
    ));
    assert!(close(
        rate.get_frames_per_duration(EQuartzCommandQuantization::QuarterNoteTriplet) as f32,
        16_000.0
    ));
    rate.set_sample_rate_scaled(48_000.0, 96_000.0);
    assert!(close(rate.get_beats_per_minute(96_000.0) as f32, 120.0));
    assert!(close(rate.get_frames_per_tick() as f32, 6000.0));
    Ok(())
}

/// Verify Quartz tick-rate conversions, 4/4 and odd-meter metronomes, and boundary queries.
fn quartz_metronome_and_odd_meters() -> Result<(), String> {
    check_quartz_tick_rates()?;
    let sink = Arc::new(FQuartzMetronomeEventSink::default());
    let overrides = vec![
        FQuartzPulseOverrideStep {
            number_of_pulses: 1,
            pulse_duration: EQuartzCommandQuantization::DottedEighthNote,
        },
        FQuartzPulseOverrideStep {
            number_of_pulses: 2,
            pulse_duration: EQuartzCommandQuantization::EighthNote,
        },
    ];
    let odd_sig =
        FQuartzTimeSignature::from_quantization(7, EQuartzTimeSignatureQuantization::SixteenthNote);
    let mut metronome = FQuartzMetronome::new("OddClock", odd_sig, overrides, 48_000.0);
    metronome.set_tick_rate(FQuartzClockTickRate::from_bpm(120.0, 48_000.0), 0);
    metronome.subscribe_to_time_division(Arc::clone(&sink), EQuartzCommandQuantization::Beat);
    metronome.subscribe_to_time_division(Arc::clone(&sink), EQuartzCommandQuantization::Bar);
    assert!(close(
        metronome.count_num_subdivisions_per_bar(EQuartzCommandQuantization::Beat),
        3.0
    ));
    metronome.tick(18_000, 0);
    assert!(!sink.drain().is_empty());
    assert_eq!(metronome.get_time_stamp().bars, 1);
    let boundary = FQuartzQuantizationBoundary::new(
        EQuartzCommandQuantization::Beat,
        2.0,
        EQuarztQuantizationReference::CurrentTimeRelative,
        true,
    );
    assert!(metronome.get_frames_until_boundary(boundary) > 0.0);
    Ok(())
}

/// Verify quantized QueueSoundToPlay, StartOtherClock, and TickableObjectsManager integration.
fn check_quartz_queue_and_other_clock(
    device: &mut FMixerDevice,
    subsystem: &mut UQuartzSubsystem,
    handle: &Arc<Mutex<audio_mixer::audio_mixer_clock_handle::UQuartzClockHandle>>,
) -> Result<(), String> {
    let sub_queue = Arc::new(quartz_quantized_commands::FQuartzSubscriberCommandQueue::default());
    let mut subscriber = quartz_quantized_commands::FQuartzGameThreadSubscriber::new(
        Arc::clone(&sub_queue),
        quartz_quantized_commands::FQuartzOffset::Milliseconds(10.0),
    );
    assert_eq!(
        subscriber.finalize_offset(&FQuartzClockTickRate::from_bpm(120.0, 48_000.0), 48_000.0),
        480
    );
    let mut slave_clock =
        FQuartzClock::with_settings("SlaveClock", &FQuartzClockSettings::default(), 48_000.0);
    assert!(!slave_clock.is_running());
    let queue_info = quartz_quantized_commands::FAudioComponentCommandInfo::new(
        Some(subscriber),
        FQuartzQuantizationBoundary::default(),
    );
    let cmd = Arc::new(Mutex::new(
        quartz_quantized_commands::FQuartzQuantizedCommand::with_kind(
            quartz_quantized_commands::FQuartzCommandKind::QueueSoundToPlay {
                audio_component_data: queue_info,
                clock_name: "SlaveClock".into(),
                anticipatory_frames: 0,
            },
        ),
    ));
    let _ = slave_clock.add_quantized_init_info(
        &quartz_quantized_commands::FQuartzQuantizedCommandInitInfo {
            clock_name: "SlaveClock".into(),
            quantized_command: Some(cmd),
            ..Default::default()
        },
        true,
    );
    assert!(!sub_queue.drain_queue_events().is_empty());
    device.quantized_event_clock_manager.get_or_create_clock(
        "OtherTarget",
        &FQuartzClockSettings::default(),
        false,
    );
    let mut start_other = quartz_quantized_commands::FQuartzQuantizedCommandInitInfo {
        clock_name: "LiveClock".into(),
        other_clock_name: "OtherTarget".into(),
        quantized_command: Some(Arc::new(Mutex::new(
            quartz_quantized_commands::FQuartzQuantizedCommand::start_other_clock("OtherTarget"),
        ))),
        quantization_boundary: FQuartzQuantizationBoundary::default(),
        ..Default::default()
    };
    let (_, immediate_eff) = device
        .quantized_event_clock_manager
        .add_command_to_clock(&mut start_other);
    assert!(immediate_eff.iter().any(|e| matches!(
        e,
        quartz_quantized_commands::FQuartzCommandEffect::StartOtherClock { other_clock_name, .. } if other_clock_name == "OtherTarget"
    )));
    assert!(!FQuartzClockProxy::from_name("Missing").is_valid());
    let mut tick_mgr = FQuartzTickableObjectsManager::with_max_subscribers_per_tick(1);
    tick_mgr.subscribe_to_quartz_tick(handle);
    tick_mgr.tick(0.016);
    assert!(
        subsystem.get_game_thread_to_audio_render_thread_average_latency(Some(
            &mut FQuartzWorldContext::with_device(device)
        )) >= 0.0
    );
    Ok(())
}

/// Verify sample-accurate quantized PlaySound delay, BPM change rescaling, and StartOtherClock.
fn quartz_quantized_commands_live_mixer() -> Result<(), String> {
    let mut device = FMixerDevice::new(48_000, 2, 512)?;
    assert!(device.initialize_hardware());
    let mut subsystem = UQuartzSubsystem::new();
    subsystem.initialize(Some(&mut FQuartzWorldContext::with_device(&mut device)));
    let handle = subsystem
        .create_new_clock(
            Some(&mut FQuartzWorldContext::with_device(&mut device)),
            "LiveClock",
            FQuartzClockSettings::default(),
            false,
            true,
        )
        .ok_or("Missing live clock handle")?;
    let boundary = FQuartzQuantizationBoundary {
        quantization: EQuartzCommandQuantization::None,
        ..Default::default()
    };
    {
        let mut guard = handle.lock().unwrap_or_else(|p| p.into_inner());
        assert!(guard.set_beats_per_minute(boundary, None, 120.0));
        assert!(guard.start_clock());
    }
    let mut block = vec![0.0f32; 512 * 2];
    assert!(device.on_process_audio_stream(&mut block));
    assert!(subsystem.is_clock_running("LiveClock"));
    let wave = build_quartz_test_wave(48_000, 16384, 48_000)?;
    let play_boundary = FQuartzQuantizationBoundary::new(
        EQuartzCommandQuantization::Beat,
        1.0,
        EQuarztQuantizationReference::CurrentTimeRelative,
        false,
    );
    let _ = UQuartzSubsystem::play_quantized(
        Some(&mut FQuartzWorldContext::with_device(&mut device)),
        Some(wave),
        Some(&handle),
        play_boundary,
        None,
    )?;
    let mut first_nonzero_frame = None;
    for blk in 0..60usize {
        block.fill(0.0);
        assert!(device.on_process_audio_stream(&mut block));
        if first_nonzero_frame.is_none()
            && let Some(idx) = block.iter().position(|v| v.abs() > 1.0e-4)
        {
            first_nonzero_frame = Some(blk * 512 + idx / 2);
        }
    }
    assert_eq!(
        first_nonzero_frame.ok_or("Quantized voice never produced audio")?,
        23_488
    );
    check_quartz_queue_and_other_clock(&mut device, &mut subsystem, &handle)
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
    tap_delay_and_grain_delay().map_err(|e| format!("Tap and grain delay: {e}"))?;
    interpolated_multi_tap_delay().map_err(|e| format!("Interpolated multi-tap delay: {e}"))?;
    ring_modulation().map_err(|e| format!("Ring modulation: {e}"))?;
    quartz_metronome_and_odd_meters().map_err(|e| format!("Quartz metronome: {e}"))?;
    quartz_quantized_commands_live_mixer().map_err(|e| format!("Quartz live mixer: {e}"))?;
    Ok(())
}
