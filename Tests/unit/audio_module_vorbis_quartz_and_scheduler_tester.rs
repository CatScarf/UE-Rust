use audio_mixer::audio_mixer_clock_manager::FQuartzClockManager;
use audio_mixer::audio_mixer_module::{AUDIO_MIXER_REQUIRED_MODULES, FAudioMixerModule};
use audio_mixer::audio_render_scheduler_tester::FAudioRenderSchedulerTester;
use audio_mixer::quartz_command_impl::{
    cancel_quartz_command_handle, on_quartz_command_queued, reset_quartz_command_handle,
};
use audio_mixer::quartz_metronome::{
    EQuartzCommandQuantization, FQuartzClockSettings, FQuartzQuantizationBoundary,
    FQuartzTimeSignature,
};
use audio_mixer::quartz_quantized_commands as qcmd;
use signal_processing::i_audio_encoder::{FSoundQualityInfo, IAudioEncoder};
use signal_processing::ogg_vorbis_encoder::{FOggVorbisEncoder, OGG_VORBIS_SAMPLES_PER_ENCODE};
use signal_processing::signal_processing_module::{
    CONVOLUTION_ALGORITHM_FEATURE_NAME, FFT_ALGORITHM_FEATURE_NAME, FSignalProcessingModule,
};
use std::sync::Arc;

/// Execute unit tests completing 100% UE 6 SignalProcessing and AudioMixer module coverage.
pub fn run() -> Result<(), String> {
    test_ogg_vorbis_encoder()?;
    test_signal_processing_module()?;
    test_quartz_command_impl()?;
    test_audio_render_scheduler_tester()?;
    test_audio_mixer_module()?;
    Ok(())
}

/// Verify FOggVorbisEncoder header framing, UnrealEngine4Runtime tag, deinterleaved chunking, and EOS.
fn test_ogg_vorbis_encoder() -> Result<(), String> {
    let info = FSoundQualityInfo {
        quality: 60,
        num_channels: 2,
        sample_rate: 48_000,
        ..Default::default()
    };
    let mut enc = FOggVorbisEncoder::new(info.clone(), 512);
    if enc.get_compressed_packet_size() != 0
        || enc.samples_required_per_encode() != OGG_VORBIS_SAMPLES_PER_ENCODE
    {
        return Err("OggVorbisEncoder packet/sample contract mismatch".to_string());
    }
    let mut header_bytes = Vec::new();
    if !enc.start_file(&info, &mut header_bytes) || !enc.is_active() {
        return Err("OggVorbisEncoder StartFile failed".to_string());
    }
    if !header_bytes.starts_with(b"OggS")
        || !header_bytes
            .windows(b"UnrealEngine4Runtime".len())
            .any(|w| w == b"UnrealEngine4Runtime")
    {
        return Err(
            "OggVorbisEncoder missing OggS magic or UnrealEngine4Runtime comment".to_string(),
        );
    }

    let pcm: Vec<f32> = (0..1024).map(|i| ((i as f32) * 0.01).sin()).collect();
    let mut chunk_bytes = Vec::new();
    if !enc.encode_chunk(&pcm, &mut chunk_bytes) || !chunk_bytes.starts_with(b"OggS") {
        return Err("OggVorbisEncoder EncodeChunk failed".to_string());
    }
    if enc.encode_chunk(&vec![0.0f32; 1025], &mut chunk_bytes) {
        return Err("OggVorbisEncoder should reject chunks > 1024 samples".to_string());
    }
    let mut end_bytes = Vec::new();
    if !enc.end_file(&mut end_bytes) || enc.is_active() || !end_bytes.starts_with(b"OggS") {
        return Err("OggVorbisEncoder EndFile failed".to_string());
    }
    Ok(())
}

/// Verify FSignalProcessingModule registers and unregisters VectorFFT and UniformPartitionConvolution factories.
fn test_signal_processing_module() -> Result<(), String> {
    let mut module = FSignalProcessingModule::default();
    module.startup_module();
    if !module.is_started
        || !module.has_registered_feature(FFT_ALGORITHM_FEATURE_NAME)
        || !module.has_registered_feature(CONVOLUTION_ALGORITHM_FEATURE_NAME)
    {
        return Err("SignalProcessingModule did not register expected factories".to_string());
    }
    module.shutdown_module();
    if module.is_started || !module.registered_features.is_empty() {
        return Err("SignalProcessingModule did not unregister factories on shutdown".to_string());
    }
    Ok(())
}

/// Verify QuartzCommandImpl OnQueued subscriber delivery, latency tracking, Cancel, and Reset.
fn test_quartz_command_impl() -> Result<(), String> {
    let mgr = FQuartzClockManager::with_audio_device(48_000.0);
    let _clock = mgr.get_or_create_clock(
        "MainClock",
        &FQuartzClockSettings {
            time_signature: FQuartzTimeSignature::default(),
            b_ignore_level_change: false,
            pulse_overrides: Vec::new(),
        },
        true,
    );

    let queue = Arc::new(qcmd::FQuartzSubscriberCommandQueue::default());
    let sub =
        qcmd::FQuartzGameThreadSubscriber::new(Arc::clone(&queue), qcmd::FQuartzOffset::default());
    let mut cmd = qcmd::FQuartzQuantizedCommand::play_sound();
    let init_info = qcmd::FQuartzQuantizedCommandInitInfo {
        clock_name: "MainClock".to_string(),
        quantization_boundary: FQuartzQuantizationBoundary {
            quantization: EQuartzCommandQuantization::Bar,
            ..Default::default()
        },
        game_thread_subscribers: vec![sub],
        game_thread_delegate_id: 7,
        sample_rate: 48_000.0,
        ..Default::default()
    };
    on_quartz_command_queued(&mut cmd, &init_info, Some(&mgr));
    let events = queue.drain_command_events();
    let received_queued = events.iter().any(|ev| {
        ev.delegate_sub_type == qcmd::EQuartzCommandDelegateSubType::CommandOnQueued
            && ev.delegate_id == 7
    });
    if !received_queued {
        return Err("Quartz OnQueued did not push CommandOnQueued delegate event".to_string());
    }

    let queued_cmd = Arc::new(std::sync::Mutex::new(
        qcmd::FQuartzQuantizedCommand::play_sound(),
    ));
    let mut queue_info = init_info;
    queue_info.quantized_command = Some(Arc::clone(&queued_cmd));
    let (mut handle, _) = mgr.add_command_to_clock(&mut queue_info);
    let (canceled, _) = cancel_quartz_command_handle(&handle, &mgr);
    if !canceled {
        return Err("QuartzCommandHandle Cancel returned false for queued command".to_string());
    }
    reset_quartz_command_handle(&mut handle);
    if handle.command_ptr.is_some() || !handle.owning_clock_name.is_empty() {
        return Err("QuartzCommandHandle Reset did not clear handle".to_string());
    }
    Ok(())
}

/// Verify FAudioRenderSchedulerTester step ordering, dependency enforcement, and dependency removal.
fn test_audio_render_scheduler_tester() -> Result<(), String> {
    let mut tester = FAudioRenderSchedulerTester::create();
    tester.add_step(1);
    tester.add_step(2);
    tester.add_step(3);
    tester.add_dependency(3, 2);
    tester.add_dependency(2, 1);
    let order = tester.run();
    if order != vec![3, 2, 1] {
        return Err(format!(
            "RenderSchedulerTester expected [3,2,1], got {order:?}"
        ));
    }
    tester.remove_dependency(3, 2);
    tester.add_dependency(1, 3);
    let order2 = tester.run();
    if order2 != vec![2, 1, 3] {
        return Err(format!(
            "RenderSchedulerTester after rewire expected [2,1,3], got {order2:?}"
        ));
    }
    Ok(())
}

/// Verify FAudioMixerModule startup dependency loading, device post-render pool reclaim, and shutdown.
fn test_audio_mixer_module() -> Result<(), String> {
    let mut module = FAudioMixerModule::default();
    module.startup_module();
    if module.loaded_modules != AUDIO_MIXER_REQUIRED_MODULES
        || !module.default_device_factory_registered
        || module.device_created_handle.is_none()
    {
        return Err("AudioMixerModule startup state mismatch".to_string());
    }
    module.on_audio_device_created(1);
    let _reclaimed = module.on_audio_device_post_render(1);
    if module.total_pool_reclaims_triggered != 1 {
        return Err("AudioMixerModule post-render reclaim did not fire".to_string());
    }
    module.shutdown_module();
    if module.device_created_handle.is_some() || !module.post_render_hooked_devices.is_empty() {
        return Err("AudioMixerModule did not clear hooks on shutdown".to_string());
    }
    Ok(())
}
