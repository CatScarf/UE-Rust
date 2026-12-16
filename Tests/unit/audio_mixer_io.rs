#[path = "audio_sound_file_io.rs"]
mod audio_sound_file_io;
use audio_mixer::audio_mixer_clock::{FQuartzClock, FQuartzClockTickRate, FQuartzTimeSignature};
use audio_mixer::bus::EBusSendType;
use audio_mixer::channel_maps;
use audio_mixer::loudness_accumulator::{
    FGatedLoudnessHistogram, FLoudnessHistogram, FLoudnessSlidingWindow, bs1770,
};
use audio_mixer::mixer_device::FMixerDevice;
use audio_mixer::sound_file_io_enums;
use audio_mixer::source_buffer::{
    ELoopingMode, FMixerSourceBuffer, FMixerSourceBufferInitArgs, FRawPCMDataBuffer,
    MONO_PCM_BUFFER_SAMPLES,
};
use audio_mixer::source_decode;
use audio_mixer::source_voice::{
    FMixerSourceSubmixSend, FMixerSourceVoice, FMixerSourceVoiceInitParams,
};
use audio_mixer::submix;
use audio_mixer::submix_effect_dynamics::{
    ESubmixEffectDynamicsKeySource, ESubmixEffectDynamicsProcessorType,
    FSubmixEffectDynamicsProcessor, FSubmixEffectDynamicsProcessorSettings,
};
use audio_mixer::submix_effect_eq::{
    FSubmixEffectEQBand, FSubmixEffectSubmixEQ, FSubmixEffectSubmixEQSettings,
};
use audio_mixer::submix_effect_reverb::{FSubmixEffectReverb, FSubmixEffectReverbSettings};
use signal_processing::buffer_vector_operations as bvo;
use signal_processing::runtime_resampler::FRuntimeResampler;
use signal_processing::sample_rate_converter::FSampleRateConverter;
use signal_processing::vector_linear_resampler::FVectorLinearResampler;
use std::sync::{Arc, Mutex};

/// Compare two floats with a small tolerance.
fn close(left: f32, right: f32) -> bool {
    (left - right).abs() <= 1.0e-5 * (1.0 + left.abs().max(right.abs()))
}

/// Verify linear sample rate conversion ratios and chunk boundaries.
fn sample_rate_conversion() -> Result<(), String> {
    let mut converter = FSampleRateConverter::new();
    converter.init(1.0, 1);
    let mut output = Vec::new();
    let frames = converter.process_chunk_f32(&[0.0, 1.0, 2.0, 3.0], 4, &mut output);
    assert_eq!(frames, 3);
    assert_eq!(output, vec![0.0, 1.0, 2.0]);

    let mut converter = FSampleRateConverter::new();
    converter.init(2.0, 1);
    let mut output = Vec::new();
    let frames =
        converter.process_full_buffer_f32(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0], &mut output);
    assert_eq!(frames, 4);
    assert_eq!(output, vec![0.0, 2.0, 4.0, 6.0]);

    let mut converter = FSampleRateConverter::new();
    converter.init(0.5, 1);
    let mut output = Vec::new();
    let frames = converter.process_full_buffer_f32(&[0.0, 1.0, 2.0, 3.0], &mut output);
    assert_eq!(frames, 6);
    let expected = [0.0f32, 0.5, 1.0, 1.5, 2.0, 2.5];
    for (actual, expected) in output.iter().zip(expected) {
        assert!(close(*actual, expected));
    }

    let mut converter = FSampleRateConverter::new();
    converter.init(1.0, 1);
    let mut output = Vec::new();
    let frames = converter.process_chunk_i16(&[0, 32767, -32768, 16384], 4, &mut output);
    assert_eq!(frames, 3);
    assert!(close(output[0], 0.0));
    assert!(close(output[1], 1.0));
    assert!(close(output[2], -32768.0 / 32767.0));
    Ok(())
}

/// Verify submix reverb parameters and stereo processing.
fn submix_reverb() -> Result<(), String> {
    let mut effect = FSubmixEffectReverb::new();
    effect.init(48000.0);
    assert!(submix::FSoundEffectSubmix::supports_default_reverb(&effect));
    assert_eq!(
        submix::FSoundEffectSubmix::get_desired_input_channel_count_override(&effect),
        Some(2)
    );
    let settings = FSubmixEffectReverbSettings {
        wet_level: 0.5,
        dry_level: 0.25,
        ..FSubmixEffectReverbSettings::default()
    };
    effect.set_settings(settings);
    assert!(!effect.get_settings().b_bypass);
    assert_eq!(effect.get_dry_level(), 0.25);
    assert!(submix::FSoundEffectSubmix::set_parameters(
        &mut effect,
        &submix::FAudioEffectParameters::Reverb(submix::FAudioReverbEffect::default())
    ));
    assert_eq!(effect.get_dry_level(), 0.0);
    let mut input = submix::FSoundEffectSubmixInputData {
        num_frames: 64,
        num_channels: 2,
        num_device_channels: 2,
        audio_clock: 0.0,
        audio_buffer: vec![0.0; 128],
    };
    for (index, sample) in input.audio_buffer.iter_mut().enumerate() {
        *sample = (index as f32 * 0.01).sin() * 0.1;
    }
    let mut output = submix::FSoundEffectSubmixOutputData {
        audio_buffer: Vec::new(),
        num_channels: 2,
    };
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert!(!output.audio_buffer.is_empty());
    assert!(output.audio_buffer.iter().all(|sample| sample.is_finite()));
    input.audio_buffer.clear();
    output.audio_buffer.clear();
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    Ok(())
}

/// Verify source voice transport, parameter caching and send routing.
fn source_voice() -> Result<(), String> {
    let mut voice = FMixerSourceVoice::new();
    let params = FMixerSourceVoiceInitParams {
        source_id: 7,
        num_input_channels: 2,
        b_enable_base_submix: true,
        b_enable_submix_sends: true,
        ..FMixerSourceVoiceInitParams::default()
    };
    assert!(voice.init(&params));
    assert_eq!(voice.get_source_id(), 7);
    assert!(voice.set_pitch(1.25));
    assert!(!voice.set_pitch(1.25));
    assert!(voice.set_volume(0.5));
    assert!(voice.set_lpf_frequency(12000.0));
    assert!(voice.set_mod_volume(0.75));
    voice.play();
    assert!(voice.is_playing() && voice.is_active());
    voice.pause();
    assert!(voice.is_paused() && !voice.is_active());
    voice.play();
    voice.set_submix_send_info(FMixerSourceSubmixSend {
        submix_id: 3,
        send_level: 0.25,
        b_is_main_send: false,
        submix_send_stage: submix::EMixerSourceSubmixSendStage::PreDistanceAttenuation,
        filter: Default::default(),
    });
    assert_eq!(voice.submix_sends.len(), 1);
    voice.clear_submix_send_info(3);
    assert!(voice.submix_sends.is_empty());
    voice.set_audio_bus_send_info(EBusSendType::PostEffect, 9, 0.5);
    assert_eq!(voice.bus_sends.len(), 1);
    voice.clear_audio_bus_send_info(EBusSendType::PostEffect, 9);
    assert!(voice.bus_sends.is_empty());
    voice.set_output_to_bus_only(true);
    assert!(voice.b_enable_bus_sends && !voice.b_enable_base_submix);
    assert!(!voice.is_rendering_to_submixes());
    voice.stop_fade(256);
    assert_eq!(voice.stop_fade_frames, 256);
    voice.stop();
    assert!(voice.is_stop_faded_out());
    voice.release();
    assert_eq!(voice.get_source_id(), -1);
    Ok(())
}

/// Verify raw PCM queueing, looping and finish state.
fn source_buffer() -> Result<(), String> {
    let mut raw = FRawPCMDataBuffer {
        data: vec![0, 16384, -16384, 32767],
        data_size: 8,
        loop_count: 0,
        current_sample: 0,
        num_samples: 4,
    };
    let mut block = vec![0.0; 4];
    assert!(raw.get_next_buffer(&mut block, 4));
    assert!(close(block[0], 0.0));
    assert!(close(block[1], 0.5));
    assert!(close(block[2], -0.5));
    assert!(close(block[3], 32767.0 / 32768.0));

    let mut raw = FRawPCMDataBuffer {
        data: vec![0, 16384],
        data_size: 4,
        loop_count: -1,
        current_sample: 0,
        num_samples: 2,
    };
    let mut block = vec![0.0; 5];
    assert!(raw.get_next_buffer(&mut block, 5));
    let expected = [0.0f32, 0.5, 0.0, 0.5, 0.0];
    for (actual, expected) in block.iter().zip(expected) {
        assert!(close(*actual, expected));
    }

    let args = FMixerSourceBufferInitArgs {
        num_channels: 1,
        looping_mode: ELoopingMode::LOOP_Never,
        ..FMixerSourceBufferInitArgs::default()
    };
    let mut source = FMixerSourceBuffer::new(args);
    source.raw_pcm = FRawPCMDataBuffer {
        data: vec![0; MONO_PCM_BUFFER_SAMPLES + 1],
        data_size: ((MONO_PCM_BUFFER_SAMPLES + 1) * 2) as u32,
        loop_count: 0,
        current_sample: 0,
        num_samples: (MONO_PCM_BUFFER_SAMPLES + 1) as u32,
    };
    assert!(source.init());
    assert_eq!(source.get_num_buffers_queued(), 1);
    let first = source
        .get_next_buffer()
        .ok_or_else(|| "Missing first source block".to_string())?;
    assert_eq!(first.len(), MONO_PCM_BUFFER_SAMPLES);
    assert_eq!(source.get_num_buffers_queued(), 0);
    source.on_buffer_end();
    assert_eq!(source.get_num_buffers_queued(), 1);
    let second = source
        .get_next_buffer()
        .ok_or_else(|| "Missing second source block".to_string())?;
    assert_eq!(second.len(), MONO_PCM_BUFFER_SAMPLES);
    assert!(second.iter().all(|sample| *sample == 0.0));
    source.on_buffer_end();
    assert!(source.is_end_of_audio());

    let looping_args = FMixerSourceBufferInitArgs {
        num_channels: 1,
        looping_mode: ELoopingMode::LOOP_OnEnd,
        ..FMixerSourceBufferInitArgs::default()
    };
    let mut looping = FMixerSourceBuffer::new(looping_args);
    looping.raw_pcm = FRawPCMDataBuffer {
        data: vec![0, 16384, 32767],
        data_size: 6,
        loop_count: -1,
        current_sample: 0,
        num_samples: 3,
    };
    assert!(looping.init());
    assert!(!looping.did_buffer_finish());
    let _ = looping.get_next_buffer();
    looping.on_buffer_end();
    assert!(!looping.did_buffer_finish());
    Ok(())
}

/// Verify interleaved gain, mixing and downmix helpers.
fn buffer_vector_operations() -> Result<(), String> {
    let mut stereo = [1.0f32, 2.0, 3.0, 4.0];
    bvo::apply_2channel_gain(&mut stereo, &[0.5, 2.0]);
    assert_eq!(stereo, [0.5, 4.0, 1.5, 8.0]);
    let mut mono = vec![0.0; 4];
    bvo::mix_mono_to_2channels_fast(&[1.0, 2.0], &mut mono, &[0.5, 2.0]);
    assert_eq!(mono, vec![0.5, 2.0, 1.0, 4.0]);
    let mut downmixed = vec![0.0; 2];
    bvo::downmix_buffer(2, 1, &[2.0, 4.0, 6.0, 8.0], &mut downmixed, &[0.25, 0.75]);
    assert_eq!(downmixed, vec![3.5, 7.5]);
    let mut sum = vec![1.0, 1.0];
    bvo::downmix_and_sum_into_buffer(2, 1, &[2.0, 4.0], &mut sum, &[0.25, 0.75]);
    assert_eq!(sum, vec![4.5, 1.0]);
    let mut interleaved = Vec::new();
    bvo::buffer_interleave_2channel_fast(&[1.0, 3.0], &[2.0, 4.0], &mut interleaved);
    assert_eq!(interleaved, vec![1.0, 2.0, 3.0, 4.0]);
    let mut left = Vec::new();
    let mut right = Vec::new();
    bvo::buffer_deinterleave_2channel_fast(&interleaved, &mut left, &mut right);
    assert_eq!(left, vec![1.0, 3.0]);
    assert_eq!(right, vec![2.0, 4.0]);
    let mut mono_sum = Vec::new();
    bvo::buffer_sum_2channel_to_mono_fast(&interleaved, &mut mono_sum);
    assert_eq!(mono_sum, vec![3.0, 7.0]);
    Ok(())
}

/// Verify fixed-point mono and stereo linear resampling.
fn vector_linear_resampler() -> Result<(), String> {
    let mut resampler = FVectorLinearResampler::default();
    assert_eq!(resampler.source_frames_needed(4, 65536), 5);
    let mut mono = vec![0.0; 4];
    let consumed = resampler.resample_mono(4, 65536, &[0.0, 1.0, 2.0, 3.0, 4.0], &mut mono);
    assert_eq!(consumed, 3);
    assert_eq!(mono, vec![0.0, 1.0, 2.0, 3.0]);

    let mut resampler = FVectorLinearResampler::default();
    let mut stereo = vec![0.0; 8];
    let source = [0.0, 1.0, 2.0, 3.0, 10.0, 11.0, 12.0, 13.0];
    let consumed = resampler.resample_stereo(4, 65536, &source, 4, &mut stereo, 4);
    assert_eq!(consumed, 3);
    assert_eq!(&stereo[..4], &[0.0, 1.0, 2.0, 3.0]);
    assert_eq!(&stereo[4..], &[10.0, 11.0, 12.0, 13.0]);
    Ok(())
}

/// Verify Quartz transport time, beats and pause semantics.
fn audio_mixer_clock() -> Result<(), String> {
    let tick_rate = FQuartzClockTickRate {
        tick_rate: 2.0,
        samples_per_tick: 24000.0,
    };
    let signal = FQuartzTimeSignature {
        num_beats: 4,
        beat_type: 4,
    };
    let mut clock = FQuartzClock::new("Test", tick_rate, signal, 48000.0);
    assert!(clock.is_running());
    assert_eq!(clock.get_name(), "Test");
    clock.tick(48000);
    assert!(close(clock.get_estimated_run_time(), 1.0));
    assert!(close(clock.beat_count as f32, 2.0));
    let timestamp = clock.get_current_timestamp();
    assert!(close(timestamp.seconds as f32, 1.0));
    assert_eq!(timestamp.bars, 0);
    assert_eq!(timestamp.beat, 2);
    clock.pause();
    assert!(!clock.is_running());
    clock.tick(48000);
    assert!(close(clock.get_estimated_run_time(), 1.0));
    clock.resume();
    clock.tick(24000);
    assert!(close(clock.get_estimated_run_time(), 1.5));
    clock.low_resolution_tick(0.5);
    assert!(close(clock.get_estimated_run_time(), 2.0));
    clock.change_time_signature(FQuartzTimeSignature {
        num_beats: 3,
        beat_type: 4,
    });
    clock.restart(true);
    assert!(!clock.is_running());
    clock.stop(true);
    assert!(!clock.has_pending_events());
    clock.shutdown();
    assert!(clock.b_shutdown);
    Ok(())
}

/// Verify mixer device rendering, clock and submix registration.
fn mixer_device() -> Result<(), String> {
    let mut device = FMixerDevice::new(48000, 2, 512)?;
    let mut output = vec![0.0f32; 1024];
    assert!(!device.on_process_audio_stream(&mut output));
    assert!(device.initialize_hardware());
    assert!(device.on_process_audio_stream(&mut output));
    assert!(device.get_audio_time() > 0.0);
    assert_eq!(device.get_num_active_sources(), 0);
    device.fade_out();
    assert_eq!(device.master_fade_volume, 0.0);
    device.fade_in();
    assert_eq!(device.master_fade_volume, 1.0);
    let submix = Arc::new(Mutex::new(submix::FMixerSubmix::new(1, "Test".into(), 2)));
    device.submixes.add(1, submix);
    assert_eq!(device.submixes.get_keys(), vec![1]);
    assert!(device.submixes.find_ref(1).is_some());
    assert!(device.submixes.remove(1));
    assert!(device.submixes.find_ref(1).is_none());
    device.teardown_hardware();
    assert!(!device.on_process_audio_stream(&mut output));
    Ok(())
}

/// Verify runtime interleaved resampling and direct-copy behavior.
fn runtime_resampler() -> Result<(), String> {
    let mut resampler = FRuntimeResampler::new(1);
    let mut output = vec![0.0; 4];
    let (consumed, produced) =
        resampler.process_interleaved(&[0.0, 1.0, 2.0, 3.0, 4.0], &mut output);
    assert_eq!((consumed, produced), (4, 4));
    assert_eq!(output, vec![0.0, 1.0, 2.0, 3.0]);

    let mut resampler = FRuntimeResampler::new(1);
    resampler.set_frame_ratio(2.0, 0);
    let mut output = vec![0.0; 4];
    let input = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
    let (consumed, produced) = resampler.process_interleaved(&input, &mut output);
    assert_eq!(produced, 4);
    assert_eq!(consumed, 8);
    assert_eq!(output, vec![0.0, 2.0, 4.0, 6.0]);

    let mut resampler = FRuntimeResampler::new(1);
    resampler.set_frame_ratio(0.5, 0);
    let mut output = vec![0.0; 4];
    let input = [0.0, 1.0, 2.0];
    let (consumed, produced) = resampler.process_interleaved(&input, &mut output);
    assert_eq!(produced, 4);
    assert!(consumed >= 2);
    for (actual, expected) in output.iter().zip([0.0f32, 0.5, 1.0, 1.5]) {
        assert!(close(*actual, expected));
    }
    Ok(())
}

/// Verify submix equalizer pass-through and preset updates.
fn submix_eq() -> Result<(), String> {
    let mut effect = FSubmixEffectSubmixEQ::new();
    effect.init(48000.0);
    let mut input = submix::FSoundEffectSubmixInputData {
        num_frames: 16,
        num_channels: 2,
        num_device_channels: 2,
        audio_clock: 0.0,
        audio_buffer: (0..32).map(|index| index as f32 * 0.01).collect(),
    };
    let mut output = submix::FSoundEffectSubmixOutputData {
        audio_buffer: vec![0.0; 32],
        num_channels: 2,
    };
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert_eq!(output.audio_buffer, input.audio_buffer);
    effect.set_settings(FSubmixEffectSubmixEQSettings {
        eq_bands: vec![FSubmixEffectEQBand {
            frequency: 1000.0,
            bandwidth: 1.0,
            gain_db: 6.0,
            b_enabled: true,
        }],
    });
    output.audio_buffer.fill(0.0);
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert!(output.audio_buffer.iter().all(|sample| sample.is_finite()));
    assert!(submix::FSoundEffectSubmix::supports_default_eq(&effect));
    assert!(submix::FSoundEffectSubmix::set_parameters(
        &mut effect,
        &submix::FAudioEffectParameters::Eq(submix::FAudioEQEffect::default())
    ));
    input.audio_buffer.clear();
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    Ok(())
}

/// Verify submix dynamics settings, bypass and sidechain processing.
fn submix_dynamics() -> Result<(), String> {
    let mut effect = FSubmixEffectDynamicsProcessor::new();
    effect.init(48000.0);
    let mut input = submix::FSoundEffectSubmixInputData {
        num_frames: 64,
        num_channels: 2,
        num_device_channels: 2,
        audio_clock: 0.0,
        audio_buffer: (0..128).map(|index| (index as f32 * 0.1).sin()).collect(),
    };
    let mut output = submix::FSoundEffectSubmixOutputData {
        audio_buffer: vec![0.0; 128],
        num_channels: 2,
    };
    let mut settings = FSubmixEffectDynamicsProcessorSettings::default();
    effect.set_settings(&settings);
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert!(output.audio_buffer.iter().all(|sample| sample.is_finite()));
    settings.b_bypass = true;
    effect.set_settings(&settings);
    output.audio_buffer.fill(0.0);
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert_eq!(output.audio_buffer, input.audio_buffer);
    settings.b_bypass = false;
    settings.dynamics_processor_type = ESubmixEffectDynamicsProcessorType::Limiter;
    settings.key_source = ESubmixEffectDynamicsKeySource::Submix;
    settings.b_key_audition = true;
    effect.set_settings(&settings);
    effect.set_external_key(Some(vec![0.5; 128]), 2);
    output.audio_buffer.fill(0.0);
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert!(output.audio_buffer.iter().all(|sample| sample.is_finite()));
    effect.set_external_key(None, 0);
    output.audio_buffer.fill(0.0);
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    assert!(output.audio_buffer.iter().all(|sample| sample.is_finite()));
    input.audio_buffer.clear();
    submix::FSoundEffectSubmix::on_process_audio(&mut effect, &input, &mut output);
    Ok(())
}

struct FTestDecodeState;

impl source_decode::ICompressedAudioInfo for FTestDecodeState {
    /// Fill the destination with alternating PCM16 test amplitudes.
    fn read_compressed_data(
        &mut self,
        destination: &mut [i16],
        _looping: bool,
        buffer_size: usize,
    ) -> bool {
        let count = (buffer_size / 2).min(destination.len());
        for (index, sample) in destination.iter_mut().take(count).enumerate() {
            *sample = if index % 2 == 0 { 32767 } else { -32767 };
        }
        false
    }

    /// Report the produced byte count for the streaming path.
    fn stream_compressed_data(
        &mut self,
        destination: &mut [i16],
        looping: bool,
        buffer_size: usize,
        out_num_bytes_streamed: &mut i32,
    ) -> bool {
        let count = (buffer_size / 2).min(destination.len());
        let finished = self.read_compressed_data(destination, looping, buffer_size);
        *out_num_bytes_streamed = (count * 2) as i32;
        finished
    }
}

/// Verify synchronous decode, PCM16 conversion and streaming output counts.
fn source_decode_task() -> Result<(), String> {
    let audio_data = Arc::new(Mutex::new(vec![0.0f32; 8]));
    let mut data = source_decode::FDecodeAudioTaskData {
        audio_data: audio_data.clone(),
        decompression_state: Some(Arc::new(Mutex::new(FTestDecodeState))),
        buffer_type: source_decode::EBufferType::Pcm,
        num_channels: 2,
        num_precache_frames: 0,
        num_frames_to_decode: 4,
        b_looping_mode: false,
        b_skip_first_buffer: false,
        b_force_sync_decode: true,
        b_block_for_chunk_loads: false,
    };
    let task = source_decode::create_decode_audio_task(&data);
    assert!(task.is_done());
    assert_eq!(task.get_type(), source_decode::EAudioTaskType::Decode);
    let results = task.get_result();
    assert_eq!(results.num_samples_written, 8);
    assert!(!results.b_is_finished_or_looped);
    {
        let guard = audio_data
            .lock()
            .map_err(|_| "Lock decoded audio".to_string())?;
        assert!(close(guard[0], 1.0));
        assert!(close(guard[1], -1.0));
    }
    data.buffer_type = source_decode::EBufferType::Streaming;
    data.b_skip_first_buffer = true;
    data.num_precache_frames = 1;
    let streaming_task = source_decode::create_decode_audio_task(&data);
    assert_eq!(streaming_task.get_result().num_samples_written, 8);
    let missing_state = source_decode::FDecodeAudioTaskData::default();
    let missing_task = source_decode::create_decode_audio_task(&missing_state);
    assert_eq!(missing_task.get_result().num_samples_written, 0);
    Ok(())
}

struct FTestGeneratorSource {
    playing: bool,
    stopped: bool,
    done: bool,
}

impl audio_mixer::generator_source::IAudioMixerGeneratorSource for FTestGeneratorSource {
    /// Mark the generator as playing.
    fn play(&mut self) {
        self.playing = true;
    }

    /// Mark the generator as stopped.
    fn stop(&mut self) {
        self.stopped = true;
    }

    /// Return whether the generator has finished.
    fn is_done(&mut self) -> bool {
        self.done
    }
}

struct FTestRenderStep {
    name: &'static str,
    count: u32,
}

impl audio_mixer::render_step::IAudioMixerRenderStep for FTestRenderStep {
    /// Increment the render count.
    fn do_render_step(&mut self) {
        self.count += 1;
    }

    /// Return the debug name.
    fn get_render_step_name(&self) -> &str {
        self.name
    }
}

struct FTestGeneratorManager {
    calls: std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>,
}

impl audio_mixer::audio_mixer_generator_source::IGeneratorSourceManager for FTestGeneratorManager {
    /// Allocate source identifier seven.
    fn allocate_generator_source(&mut self) -> i32 {
        let mut calls = self
            .calls
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        calls.push("allocate");
        7
    }

    /// Record source release.
    fn free_generator_source(&mut self, _source_id: i32) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push("free");
        }
    }

    /// Record source play.
    fn play_generator_source(&mut self, _source_id: i32) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push("play");
        }
    }

    /// Record source stop.
    fn stop_generator_source(&mut self, _source_id: i32) {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push("stop");
        }
    }

    /// Record source completion query.
    fn is_generator_source_done(&mut self, _source_id: i32) -> bool {
        if let Ok(mut calls) = self.calls.lock() {
            calls.push("is_done");
        }
        true
    }
}

struct FZeroFft {
    size: usize,
}

impl signal_processing::fft_algorithm::IFFTAlgorithm for FZeroFft {
    /// Return the transform size.
    fn size(&self) -> i32 {
        self.size as i32
    }

    /// Report unscaled output.
    fn forward_scaling(&self) -> signal_processing::fft_algorithm::EFFTScaling {
        signal_processing::fft_algorithm::EFFTScaling::None
    }

    /// Report unscaled inverse output.
    fn inverse_scaling(&self) -> signal_processing::fft_algorithm::EFFTScaling {
        signal_processing::fft_algorithm::EFFTScaling::None
    }

    /// Fill complex output with zeroes.
    fn forward_real_to_complex(&mut self, _in_real: &[f32], out_complex: &mut [f32]) {
        out_complex.fill(0.0);
    }

    /// Fill real output with zeroes.
    fn inverse_complex_to_real(&mut self, _in_complex: &[f32], out_real: &mut [f32]) {
        out_real.fill(0.0);
    }

    /// Process a batch of zero transforms.
    fn batch_forward_real_to_complex(
        &mut self,
        in_real: &[&[f32]],
        out_complex: &mut [&mut [f32]],
    ) {
        for (input, output) in in_real.iter().zip(out_complex.iter_mut()) {
            self.forward_real_to_complex(input, output);
        }
    }

    /// Process a batch of zero inverse transforms.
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

/// Verify loudness block metering and block callbacks.
fn loudness_block_meter() -> Result<(), String> {
    let mut meter = audio_mixer::loudness_block_meter::FLoudnessBlockMeter::with_fft(
        &[
            signal_processing::audio_channel_utils::EAudioMixerChannel::FrontLeft,
            signal_processing::audio_channel_utils::EAudioMixerChannel::FrontRight,
        ],
        1000.0,
        Some(Box::new(FZeroFft { size: 4096 })),
    );
    assert_eq!(meter.get_num_channels(), 2);
    assert_eq!(meter.get_sample_rate(), 1000.0);
    assert_eq!(meter.get_num_frames_per_block(), 100);
    let input = vec![0.5f32; 12000];
    let mut blocks = Vec::new();
    meter.process_audio(&input, |block| blocks.push(*block));
    assert!(!blocks.is_empty());
    assert!(blocks.iter().all(|block| block.peak.is_finite()));
    assert_eq!(meter.get_num_frames_in_block(), 0);
    meter.reset();
    assert_eq!(meter.get_num_frames_in_block(), 0);
    Ok(())
}

/// Verify generator source allocation, play/stop and release.
fn audio_mixer_generator_source() -> Result<(), String> {
    use std::sync::{Arc, Mutex};
    let calls = Arc::new(Mutex::new(Vec::new()));
    let manager = FTestGeneratorManager {
        calls: Arc::clone(&calls),
    };
    {
        let mut source =
            audio_mixer::audio_mixer_generator_source::FAudioMixerGeneratorSource::new(manager);
        assert_eq!(source.get_source_id(), 7);
        source.play();
        source.stop();
        assert!(source.is_done());
    }
    let calls = calls.lock().map_err(|e| format!("Lock calls: {e}"))?;
    assert_eq!(*calls, vec!["allocate", "play", "stop", "is_done", "free"]);
    Ok(())
}

/// Verify audio generator delegates and lifecycle metadata.
fn audio_generator() -> Result<(), String> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut generator = audio_mixer::audio_generator::UAudioGenerator::new();
    generator.init(48000, 2);
    assert_eq!(generator.get_sample_rate(), 48000);
    assert_eq!(generator.get_num_channels(), 2);
    assert_eq!(
        audio_mixer::audio_generator::FAudioGeneratorHandle::default().id,
        -1
    );
    let received = Arc::new(AtomicUsize::new(0));
    let callback_received = Arc::clone(&received);
    let handle = generator.add_generator_delegate(move |audio: &[f32]| {
        callback_received.store(audio.len(), Ordering::Relaxed);
    });
    generator.on_generated_audio(&[0.5, 0.25]);
    assert_eq!(received.load(Ordering::Relaxed), 2);
    generator.remove_generator_delegate(handle);
    generator.on_generated_audio(&[0.1]);
    assert_eq!(received.load(Ordering::Relaxed), 2);
    Ok(())
}

/// Verify sound file metadata structs and chunk wrapper ownership.
fn sound_file() -> Result<(), String> {
    let format = audio_mixer::sound_file::FSoundFileConvertFormat::create_default();
    assert_eq!(
        format.format,
        audio_mixer::sound_file_io_enums::sound_file_format::WAV
            | audio_mixer::sound_file_io_enums::sound_file_format::PCM_SIGNED_16
    );
    assert_eq!(format.sample_rate, 48000);
    assert!((format.encoding_quality - 1.0).abs() < f64::EPSILON);
    assert!(!format.b_perform_peak_normalization);
    let description = audio_mixer::sound_file::FSoundFileDescription::default();
    assert_eq!(description.num_frames, 0);
    assert_eq!(description.sample_rate, 0);
    let cues = audio_mixer::sound_file::FSoundFileCues::default();
    assert_eq!(cues.cue_count, 0);
    assert_eq!(cues.cue_points[0].name[0], 0);
    let mut wrapper = audio_mixer::sound_file::FSoundFileChunkInfoWrapper::default();
    wrapper.get_ptr_mut().data_length = 4;
    wrapper.allocate_chunk_data();
    assert_eq!(wrapper.get_chunk_data().len(), 4);
    assert_eq!(wrapper.get_ptr().data_length, 4);
    wrapper.get_chunk_data_mut()[0] = 7;
    assert_eq!(wrapper.get_chunk_data()[0], 7);
    Ok(())
}

/// Verify AudioMixer CVar accessors and their defaults.
fn audio_mixer_cvars() -> Result<(), String> {
    let original_scheduler = audio_mixer::audio_mixer_cvars::use_render_scheduler();
    let original_preallocate = audio_mixer::audio_mixer_cvars::pre_allocate_source_buffers();
    assert!(original_scheduler);
    assert!(!original_preallocate);
    audio_mixer::audio_mixer_cvars::set_use_render_scheduler(false);
    assert!(!audio_mixer::audio_mixer_cvars::use_render_scheduler());
    audio_mixer::audio_mixer_cvars::set_pre_allocate_source_buffers(true);
    assert!(audio_mixer::audio_mixer_cvars::pre_allocate_source_buffers());
    audio_mixer::audio_mixer_cvars::set_use_render_scheduler(original_scheduler);
    audio_mixer::audio_mixer_cvars::set_pre_allocate_source_buffers(original_preallocate);
    Ok(())
}

/// Verify mixer interface traits and Quartz clock-error configuration.
fn audio_mixer_interfaces() -> Result<(), String> {
    use audio_mixer::generator_source::IAudioMixerGeneratorSource;
    use audio_mixer::render_step::IAudioMixerRenderStep;
    let mut generator = FTestGeneratorSource {
        playing: false,
        stopped: false,
        done: false,
    };
    assert!(!generator.is_done());
    generator.play();
    assert!(generator.playing);
    generator.stop();
    assert!(generator.stopped);
    generator.done = true;
    assert!(generator.is_done());
    let mut step = FTestRenderStep {
        name: "Test",
        count: 0,
    };
    assert_eq!(step.get_render_step_name(), "Test");
    step.do_render_step();
    assert_eq!(step.count, 1);
    assert!(audio_mixer::quartz_clock_handle_errors::should_raise_clock_handle_script_errors());
    audio_mixer::quartz_clock_handle_errors::set_should_raise_clock_handle_script_errors(false);
    assert!(!audio_mixer::quartz_clock_handle_errors::should_raise_clock_handle_script_errors());
    audio_mixer::quartz_clock_handle_errors::set_should_raise_clock_handle_script_errors(true);
    Ok(())
}

/// Verify sound file error, format, channel, open-mode and state enums.
fn sound_file_io_enums() -> Result<(), String> {
    use sound_file_io_enums::sound_file_channel_map::Type as ChannelMap;
    use sound_file_io_enums::sound_file_error::Type as Error;
    use sound_file_io_enums::sound_file_format;
    use sound_file_io_enums::sound_file_open_mode::Type as OpenMode;
    use sound_file_io_enums::sound_file_seek_mode::Type as SeekMode;
    use sound_file_io_enums::sound_file_state::Type as FileState;
    assert_eq!(
        sound_file_io_enums::sound_file_error::to_string(Error::None),
        "NONE"
    );
    assert_eq!(
        sound_file_io_enums::sound_file_error::to_string(Error::InvalidSoundFile),
        "INVALID_SOUND_FILE"
    );
    assert_eq!(
        sound_file_io_enums::sound_file_error::to_string(Error::InvalidChunk),
        "UNKNOWN"
    );
    let flags = sound_file_format::WAV | sound_file_format::PCM_SIGNED_16;
    assert_eq!(sound_file_format::to_string_major(flags), "WAV");
    assert_eq!(sound_file_format::to_string_minor(flags), "PCM_SIGNED_16");
    assert_eq!(sound_file_format::to_string_major(0x030000), "INVALID");
    assert_eq!(sound_file_format::to_string_minor(0x00FF), "INVALID");
    assert_eq!(
        sound_file_io_enums::sound_file_channel_map::to_string(ChannelMap::FrontLeft),
        "FRONT_LEFT"
    );
    assert_eq!(
        sound_file_io_enums::sound_file_channel_map::to_string(ChannelMap::Invalid),
        "INVALID"
    );
    assert_eq!(OpenMode::Reading as u32, 0x10);
    assert_eq!(OpenMode::Writing as u32, 0x20);
    assert_eq!(SeekMode::FromEnd as u8 as u32, 2);
    assert_eq!(FileState::Uninitialized as u32, 0);
    Ok(())
}

/// Verify loudness conversions, sliding windows, histograms and gated loudness.
fn loudness_accumulator() -> Result<(), String> {
    let mean_square = 1.0f64;
    let lufs = bs1770::mean_square_to_lufs(mean_square);
    assert!(close(lufs, -0.691));
    let round_trip = bs1770::lufs_to_mean_square(lufs);
    assert!((round_trip - mean_square).abs() < 1.0e-4);
    let mut window = FLoudnessSlidingWindow::default();
    assert!(!window.is_momentary_valid());
    for block in [1.0f64, 2.0, 3.0, 4.0] {
        window.add_block(block);
    }
    assert!(window.is_momentary_valid());
    assert!(!window.is_short_term_valid());
    assert!(close(window.get_momentary_mean_square() as f32, 2.5));
    for _ in 0..26 {
        window.add_block(0.0);
    }
    assert!(window.is_short_term_valid());
    assert!(close(
        window.get_short_term_mean_square() as f32,
        10.0 / 30.0
    ));
    let mut histogram = FLoudnessHistogram::default();
    assert_eq!(histogram.add(bs1770::lufs_to_mean_square(-80.0)), None);
    assert_eq!(histogram.get_num_measurements(), 0);
    assert_eq!(histogram.add(bs1770::lufs_to_mean_square(-60.0)), Some(100));
    assert_eq!(histogram.get_num_measurements(), 1);
    assert_eq!(histogram.add(bs1770::lufs_to_mean_square(35.0)), Some(999));
    assert!(
        histogram
            .compute_loudness_range()
            .map(|range| range.is_finite())
            .unwrap_or(false)
    );
    let mut gated = FGatedLoudnessHistogram::default();
    let constant_mean_square = bs1770::lufs_to_mean_square(-23.0);
    for _ in 0..4 {
        gated.add(constant_mean_square);
    }
    let Some(gated_loudness) = gated.compute_gated_loudness() else {
        return Err("Gated loudness was not computed".into());
    };
    assert!(close(gated_loudness, -23.0));
    Ok(())
}

/// Verify cached 2D, center-only, Vorbis and invalid channel maps.
fn channel_map_cache() -> Result<(), String> {
    let mut device = FMixerDevice::new(48000, 2, 256)
        .map_err(|e| format!("Create stereo channel map device: {e}"))?;
    device.mono_channel_upmix_method = channel_maps::EMonoChannelUpmixMethod::FullVolume;
    assert_eq!(FMixerDevice::get_channel_map_cache_id(2, 2, false), 9);
    assert_eq!(FMixerDevice::get_channel_map_cache_id(2, 2, true), 73);
    let mut stereo_map = Vec::new();
    device.get_2d_channel_map(false, 2, false, &mut stereo_map);
    assert_eq!(stereo_map, vec![1.0, 0.0, 0.0, 1.0]);
    let mut mono_map = Vec::new();
    device.get_2d_channel_map(false, 1, false, &mut mono_map);
    assert_eq!(mono_map, vec![1.0, 1.0]);
    let device_six = FMixerDevice::new(48000, 6, 256)
        .map_err(|e| format!("Create 5.1 channel map device: {e}"))?;
    let mut center_map = Vec::new();
    device_six.get_2d_channel_map(false, 1, true, &mut center_map);
    assert_eq!(center_map, vec![0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
    let mut vorbis_map = Vec::new();
    device.get_2d_channel_map(true, 6, false, &mut vorbis_map);
    assert_eq!(vorbis_map.len(), 12);
    assert_eq!(&vorbis_map[..4], &[1.0, 0.0, 0.707, 0.707]);
    let mut invalid_map = Vec::new();
    device.get_2d_channel_map(false, 9, false, &mut invalid_map);
    assert_eq!(invalid_map.len(), 64);
    assert!(invalid_map.iter().all(|sample| *sample == 0.0));
    device.initialize_channel_maps();
    device.cache_channel_map(2, 2, false);
    Ok(())
}

/// Run all audio mixer I/O checks.
pub fn run() -> Result<(), String> {
    sample_rate_conversion().map_err(|e| format!("Sample rate conversion: {e}"))?;
    submix_reverb().map_err(|e| format!("Submix reverb: {e}"))?;
    source_voice().map_err(|e| format!("Source voice: {e}"))?;
    source_buffer().map_err(|e| format!("Source buffer: {e}"))?;
    buffer_vector_operations().map_err(|e| format!("Buffer vector operations: {e}"))?;
    vector_linear_resampler().map_err(|e| format!("Vector linear resampler: {e}"))?;
    runtime_resampler().map_err(|e| format!("Runtime resampler: {e}"))?;
    audio_mixer_clock().map_err(|e| format!("Audio mixer clock: {e}"))?;
    mixer_device().map_err(|e| format!("Audio mixer device: {e}"))?;
    submix_eq().map_err(|e| format!("Submix equalizer: {e}"))?;
    submix_dynamics().map_err(|e| format!("Submix dynamics: {e}"))?;
    source_decode_task().map_err(|e| format!("Source decode: {e}"))?;
    channel_map_cache().map_err(|e| format!("Channel map cache: {e}"))?;
    loudness_accumulator().map_err(|e| format!("Loudness accumulator: {e}"))?;
    sound_file_io_enums().map_err(|e| format!("Sound file IO enums: {e}"))?;
    sound_file().map_err(|e| format!("Sound file metadata: {e}"))?;
    audio_generator().map_err(|e| format!("Audio generator: {e}"))?;
    audio_mixer_generator_source().map_err(|e| format!("Audio mixer generator source: {e}"))?;
    loudness_block_meter().map_err(|e| format!("Loudness block meter: {e}"))?;
    audio_mixer_interfaces().map_err(|e| format!("Audio mixer interfaces: {e}"))?;
    audio_mixer_cvars().map_err(|e| format!("Audio mixer CVars: {e}"))?;
    audio_sound_file_io::run().map_err(|e| format!("Audio sound file IO: {e}"))?;
    Ok(())
}
