use audio_mixer::bus::{EBusSendType, FAudioBusKey, FSendFilterSettings};
use audio_mixer::channel_maps::EMonoChannelUpmixMethod;
use audio_mixer::effects_manager::FAudioMixerEffectsManager;
use audio_mixer::mixer_device::{ERequiredSubmixes, FMixerDevice};
use audio_mixer::render_scheduler::{FAudioRenderScheduler, FAudioRenderStepId};
use audio_mixer::render_step::IAudioMixerRenderStep;
use audio_mixer::source_output_buffer::{
    FMixerSourceSubmixOutputBuffer, FMixerSourceSubmixOutputBufferSettings, FSpatializationParams,
};
use audio_mixer::submix;
use audio_mixer::{FMixerSourceManager, FPlaybackParameters};
use signal_processing::ambisonics;
use signal_processing::audio_fft;
use signal_processing::chorus::FChorus;
use signal_processing::fft_algorithm::EFFTScaling;
use signal_processing::flanger::FFlanger;
use signal_processing::noise::FWhiteNoise;
use signal_processing::reverb::{FPlateReverb, FPlateReverbSettings};
use signal_processing::reverb_fast::{FPlateReverbFast, FPlateReverbFastSettings};
use std::sync::{Arc, Mutex};
use ue_engine::sound_wave::USoundWave;

struct FGainEffect {
    gain: f32,
    dry_level: f32,
    preset_id: u32,
}

impl submix::FSoundEffectSubmix for FGainEffect {
    fn get_parent_preset_id(&self) -> u32 {
        self.preset_id
    }

    fn get_dry_level(&self) -> f32 {
        self.dry_level
    }

    fn on_process_audio(
        &mut self,
        in_data: &submix::FSoundEffectSubmixInputData,
        out_data: &mut submix::FSoundEffectSubmixOutputData,
    ) {
        for (output, input) in out_data
            .audio_buffer
            .iter_mut()
            .zip(in_data.audio_buffer.iter())
        {
            *output = *input * self.gain;
        }
    }
}

struct FLoggingEffect {
    preset_id: u32,
    log: Arc<Mutex<Vec<submix::FAudioEffectParameters>>>,
    accepted: bool,
}

impl submix::FSoundEffectSubmix for FLoggingEffect {
    fn get_parent_preset_id(&self) -> u32 {
        self.preset_id
    }

    fn set_parameters(&mut self, parameters: &submix::FAudioEffectParameters) -> bool {
        self.log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(parameters.clone());
        self.accepted
    }

    fn supports_default_reverb(&self) -> bool {
        true
    }

    fn supports_default_eq(&self) -> bool {
        true
    }

    fn on_process_audio(
        &mut self,
        in_data: &submix::FSoundEffectSubmixInputData,
        out_data: &mut submix::FSoundEffectSubmixOutputData,
    ) {
        let len = out_data.audio_buffer.len();
        out_data
            .audio_buffer
            .copy_from_slice(&in_data.audio_buffer[..len]);
    }
}

/// Build a two-frame, two-channel 24 kHz wave used by the mixer fixtures.
fn fixture_wave() -> Result<Arc<USoundWave>, String> {
    let mut bytes = b"RIFF\x2c\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    bytes.extend(24000_u32.to_le_bytes());
    bytes.extend(96000_u32.to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data\x08\0\0\0");
    for value in [0_i16, 16384, 16384, -16384] {
        bytes.extend(value.to_le_bytes());
    }
    USoundWave::from_wave(&bytes)
        .map(Arc::new)
        .map_err(|e| format!("Stereo fixture: {e}"))
}

/// Exercise faders, source sends, graph routing and effect chains.
fn submix_routing() -> Result<(), String> {
    let wave = fixture_wave()?;
    let mut mixer = FMixerSourceManager::new(48000, 4).map_err(|e| format!("Create mixer: {e}"))?;
    let id = mixer
        .play(
            wave.clone(),
            FPlaybackParameters {
                looping: Some(true),
                ..Default::default()
            },
        )
        .map_err(|e| format!("Play source: {e}"))?;
    let master = mixer.get_master_submix_id();
    let child_id = mixer
        .add_submix("Child")
        .map_err(|e| format!("Add submix: {e}"))?;
    let child = mixer
        .get_submix(child_id)
        .ok_or_else(|| "Missing child submix".to_string())?;
    mixer
        .set_submix_parent(child_id, master)
        .map_err(|e| format!("Parent child submix: {e}"))?;
    mixer
        .set_submix_send(
            id,
            master,
            0.0,
            submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        )
        .map_err(|e| format!("Mute master send: {e}"))?;
    mixer
        .set_submix_send(
            id,
            child_id,
            1.0,
            submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        )
        .map_err(|e| format!("Route child send: {e}"))?;
    let mut block = [[0.0f32; 2]; 3];
    mixer.mix(&mut block);
    assert_eq!(block, [[0.0, 0.5], [0.25, 0.0], [0.5, -0.5]]);
    let effect: submix::FSoundEffectSubmixPtr = Arc::new(Mutex::new(FGainEffect {
        gain: 0.5,
        dry_level: 0.0,
        preset_id: 7,
    }));
    child
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add_sound_effect_submix(effect);
    assert_eq!(
        child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_num_effects(),
        1
    );
    let next = mixer
        .get_submix(child_id)
        .ok_or_else(|| "Missing child submix after mix".to_string())?;
    next.lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove_sound_effect_submix(7);
    assert_eq!(
        next.lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_num_effects(),
        0
    );
    Ok(())
}

/// Exercise effect insertion, dry mixing and effects-manager routing.
fn submix_effects() -> Result<(), String> {
    let wave = fixture_wave()?;
    let mut mixer = FMixerSourceManager::new(48000, 4).map_err(|e| format!("Create mixer: {e}"))?;
    let id = mixer
        .play(
            wave,
            FPlaybackParameters {
                looping: Some(true),
                ..Default::default()
            },
        )
        .map_err(|e| format!("Play source: {e}"))?;
    let master = mixer.get_master_submix_id();
    let child_id = mixer
        .add_submix("Effect")
        .map_err(|e| format!("Add submix: {e}"))?;
    let child = mixer
        .get_submix(child_id)
        .ok_or_else(|| "Missing effect submix".to_string())?;
    mixer
        .set_submix_parent(child_id, master)
        .map_err(|e| format!("Parent child submix: {e}"))?;
    mixer
        .set_submix_send(
            id,
            master,
            0.0,
            submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        )
        .map_err(|e| format!("Mute master send: {e}"))?;
    mixer
        .set_submix_send(
            id,
            child_id,
            1.0,
            submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        )
        .map_err(|e| format!("Route child send: {e}"))?;
    let effect: submix::FSoundEffectSubmixPtr = Arc::new(Mutex::new(FGainEffect {
        gain: 0.0,
        dry_level: 0.25,
        preset_id: 8,
    }));
    child
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add_sound_effect_submix(effect);
    let mut block = [[0.0f32; 2]; 3];
    mixer.mix(&mut block);
    assert_eq!(block, [[0.0, 0.125], [0.0625, 0.0], [0.125, -0.125]]);
    let reverb_submix = Arc::new(Mutex::new(submix::FMixerSubmix::new(
        100,
        "Reverb".to_string(),
        2,
    )));
    let log = Arc::new(Mutex::new(Vec::new()));
    let effect: submix::FSoundEffectSubmixPtr = Arc::new(Mutex::new(FLoggingEffect {
        preset_id: 9,
        log: log.clone(),
        accepted: true,
    }));
    reverb_submix
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add_sound_effect_submix(effect);
    let mut manager = FAudioMixerEffectsManager::new(Some(reverb_submix.clone()), None);
    manager
        .set_reverb_effect_parameters(&submix::FAudioEffectParameters::Reverb(
            submix::FAudioReverbEffect::default(),
        ))
        .map_err(|e| format!("Set reverb parameters: {e}"))?;
    assert_eq!(log.lock().unwrap_or_else(|e| e.into_inner()).len(), 1);
    assert!(matches!(
        log.lock().unwrap_or_else(|e| e.into_inner())[0],
        submix::FAudioEffectParameters::Reverb(_)
    ));
    mixer
        .get_effects_manager()
        .set_master_reverb_submix(Some(reverb_submix));
    let eq_submix = Arc::new(Mutex::new(submix::FMixerSubmix::new(
        101,
        "Eq".to_string(),
        2,
    )));
    let eq_log = Arc::new(Mutex::new(Vec::new()));
    let eq_effect: submix::FSoundEffectSubmixPtr = Arc::new(Mutex::new(FLoggingEffect {
        preset_id: 10,
        log: eq_log.clone(),
        accepted: true,
    }));
    eq_submix
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add_sound_effect_submix(eq_effect);
    manager.set_master_eq_submix(Some(eq_submix));
    manager
        .set_eq_effect_parameters(&submix::FAudioEffectParameters::Eq(
            submix::FAudioEQEffect::default(),
        ))
        .map_err(|e| format!("Set EQ parameters: {e}"))?;
    assert_eq!(eq_log.lock().unwrap_or_else(|e| e.into_inner()).len(), 1);
    let unsupported = Arc::new(Mutex::new(submix::FMixerSubmix::new(
        102,
        "Unsupported".to_string(),
        2,
    )));
    let unsupported_effect: submix::FSoundEffectSubmixPtr = Arc::new(Mutex::new(FGainEffect {
        gain: 1.0,
        dry_level: 0.0,
        preset_id: 11,
    }));
    unsupported
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .add_sound_effect_submix(unsupported_effect);
    let mut manager = FAudioMixerEffectsManager::new(Some(unsupported), None);
    assert!(
        manager
            .set_reverb_effect_parameters(&submix::FAudioEffectParameters::Reverb(
                submix::FAudioReverbEffect::default()
            ))
            .is_err()
    );
    Ok(())
}

/// Exercise busy bus accumulation, send filtering updates and removal.
fn audio_bus() -> Result<(), String> {
    let wave = fixture_wave()?;
    let mut mixer = FMixerSourceManager::new(48000, 4).map_err(|e| format!("Create mixer: {e}"))?;
    let id = mixer
        .play(
            wave,
            FPlaybackParameters {
                looping: Some(true),
                ..Default::default()
            },
        )
        .map_err(|e| format!("Play source: {e}"))?;
    let key = FAudioBusKey::default();
    mixer
        .start_audio_bus(key, 2, false)
        .map_err(|e| format!("Start bus: {e}"))?;
    mixer
        .set_bus_send_info(
            id,
            EBusSendType::PostAttenuation,
            key,
            0.5,
            FSendFilterSettings::default(),
        )
        .map_err(|e| format!("Set bus send: {e}"))?;
    let mut block = [[0.0f32; 2]; 3];
    mixer.mix(&mut block);
    let audio_bus = mixer
        .get_audio_bus(&key)
        .ok_or_else(|| "Missing audio bus".to_string())?;
    assert_eq!(
        audio_bus.get_current_bus_buffer(),
        &[0.0, 0.25, 0.125, 0.0, 0.25, -0.25]
    );
    mixer
        .clear_bus_send_info(id, EBusSendType::PostAttenuation, &key)
        .map_err(|e| format!("Clear bus send: {e}"))?;
    mixer.mix(&mut block);
    let audio_bus = mixer
        .get_audio_bus(&key)
        .ok_or_else(|| "Missing audio bus".to_string())?;
    assert!(
        audio_bus
            .get_current_bus_buffer()
            .iter()
            .all(|value| *value == 0.0)
    );
    assert!(mixer.stop_audio_bus(&key));
    Ok(())
}

/// Exercise FFT windowing, ambisonics, modulation effects and reverbs.
fn dsp_batch() -> Result<(), String> {
    let mut hann = vec![0.0f32; 16];
    audio_fft::generate_hann_window(&mut hann, 8, 2, true);
    assert!(hann[0].abs() < 1.0e-6);
    assert!((hann[8] - 1.0).abs() < 1.0e-6);
    let mut window = audio_fft::FWindow::new(audio_fft::EWindowType::Hann, 8, 2, true);
    let mut windowed = vec![1.0f32; 16];
    window.apply_to_buffer(&mut windowed);
    assert!((windowed[8] - 1.0).abs() < 1.0e-6);
    assert_eq!(
        audio_fft::get_cola_hop_size_for_window(audio_fft::EWindowType::Hann, 16),
        8
    );
    assert_eq!(audio_fft::ceil_log2(9), 4);
    assert!(
        (audio_fft::get_power_spectrum_scaling(
            1024,
            EFFTScaling::None,
            EFFTScaling::DividedByFFTSize
        ) - 1.0 / 1_048_576.0)
            .abs()
            < 1.0e-12
    );
    let mut spectrum = [1.0f32];
    audio_fft::scale_power_spectrum_in_place(
        8,
        EFFTScaling::None,
        EFFTScaling::DividedBySqrtFFTSize,
        &mut spectrum,
    );
    assert!((spectrum[0] - 0.125).abs() < 1.0e-7);
    let source = [1.0f32, 2.0];
    let mut left = [0.0f32; 2];
    let mut right = [0.0f32; 2];
    let mut destinations = [&mut left[..], &mut right[..]];
    ambisonics::encode_mono_ambisonic_mix_in(&source, &mut destinations, &[0.5, 0.25]);
    assert_eq!(left, [0.5, 1.0]);
    assert_eq!(right, [0.25, 0.5]);
    let mut decoded = [0.0f32; 2];
    ambisonics::decode_mono_ambisonic_mix_in(&[&left[..], &right[..]], &mut decoded, &[1.0, 1.0]);
    assert_eq!(decoded, [0.75, 1.5]);
    let mut noise = FWhiteNoise::new(1234);
    let mut repeated = FWhiteNoise::new(1234);
    assert_eq!(noise.generate(), repeated.generate());
    let mut chorus = FChorus::new();
    chorus
        .init(48000.0, 2, 0.06, 32)
        .map_err(|e| format!("Init chorus: {e}"))?;
    let mut chorus_out = [0.0f32; 2];
    chorus.process_audio_frame(&[1.0, 0.5], &mut chorus_out);
    assert!(chorus_out.iter().all(|value| value.is_finite()));
    assert!(chorus_out.iter().any(|value| value.abs() > 0.0));
    let mut flanger = FFlanger::new();
    flanger.init(48000.0);
    flanger.set_modulation_depth(0.0);
    flanger.set_center_delay(1.0);
    flanger.set_mix_level(1.0);
    let mut input = vec![0.0f32; 128];
    input[0] = 1.0;
    let mut output = vec![0.0f32; 128];
    flanger.process_audio(&input, 128, &mut output);
    assert!(output.iter().any(|value| value.abs() > 0.0));
    assert!(output.iter().all(|value| value.is_finite()));
    let mut plate = FPlateReverb::new();
    plate.init(48000);
    plate.enable_early_reflections(false);
    plate.enable_late_reflections(false);
    let mut output_frame = [0.0f32; 2];
    plate.process_audio_frame(&[0.25, -0.5], 2, &mut output_frame, 2);
    assert_eq!(output_frame, [0.25, -0.5]);
    let mut plate = FPlateReverb::new();
    plate.init(48000);
    let mut input_frame = [0.0f32; 2];
    input_frame[0] = 1.0;
    let mut seen = false;
    for _ in 0..4096 {
        let mut output_frame = [0.0f32; 2];
        plate.process_audio_frame(&input_frame, 2, &mut output_frame, 2);
        input_frame = [0.0; 2];
        if output_frame[0].abs() > 0.0 || output_frame[1].abs() > 0.0 {
            seen = true;
            break;
        }
    }
    assert!(seen);
    let settings = FPlateReverbFastSettings::default();
    let mut fast = FPlateReverbFast::new(48000.0, 512, &settings);
    let mut impulse = vec![0.0f32; 4096 * 2];
    impulse[0] = 1.0;
    let mut fast_output = Vec::new();
    fast.process_audio(&impulse, 2, &mut fast_output, 2);
    assert_eq!(fast_output.len(), 8192);
    assert!(
        fast_output
            .as_chunks::<2>()
            .0
            .iter()
            .skip(512)
            .any(|frame| frame[0].abs() > 0.0 || frame[1].abs() > 0.0)
    );
    fast.flush_audio();
    let zeros = vec![0.0f32; 4096 * 2];
    let mut tail = Vec::new();
    fast.process_audio(&zeros, 2, &mut tail, 2);
    assert!(tail.iter().all(|value| *value == 0.0));
    let settings = FPlateReverbSettings::default();
    assert_eq!(settings.wetness, 0.5);
    let _ = FPlateReverbFastSettings::default();
    Ok(())
}

struct FOrderStep {
    label: &'static str,
    log: Arc<Mutex<Vec<&'static str>>>,
}

impl IAudioMixerRenderStep for FOrderStep {
    fn do_render_step(&mut self) {
        self.log
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(self.label);
    }

    fn get_render_step_name(&self) -> &str {
        self.label
    }
}

/// Build an alternating stereo high-frequency fixture wave for filter attenuation tests.
fn nyquist_fixture_wave() -> Result<Arc<USoundWave>, String> {
    let mut bytes = b"RIFF\x34\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0".to_vec();
    bytes.extend(48000_u32.to_le_bytes());
    bytes.extend(192000_u32.to_le_bytes());
    bytes.extend(b"\x04\0\x10\0data\x10\0\0\0");
    for value in [
        16384_i16, 16384, -16384, -16384, 16384, 16384, -16384, -16384,
    ] {
        bytes.extend(value.to_le_bytes());
    }
    USoundWave::from_wave(&bytes)
        .map(Arc::new)
        .map_err(|e| format!("Nyquist wave: {e}"))
}

/// Exercise 2D/3D output buffer gain ramping and fallback channel maps.
fn source_output_buffer_ramps() -> Result<(), String> {
    let mut out_buf = FMixerSourceSubmixOutputBuffer::new(2, 2, 4);
    out_buf.reset(&FMixerSourceSubmixOutputBufferSettings {
        num_source_channels: 2,
        num_output_channels: 2,
        b_is_3d: true,
        b_is_vorbis: false,
        b_is_soundfield: false,
    });
    assert!(!out_buf.set_channel_map_with_device(
        &[1.0, 0.0, 0.0, 1.0],
        false,
        EMonoChannelUpmixMethod::EqualPower,
    ));
    let src = [1.0f32, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0];
    out_buf.set_post_attenuation_source_buffer(Some(&src));
    out_buf.compute_output(&FSpatializationParams::default());
    assert_eq!(out_buf.get_post_attenuation_output_buffer(), &src);

    assert!(!out_buf.set_channel_map_with_device(
        &[0.0, 1.0, 1.0, 0.0],
        false,
        EMonoChannelUpmixMethod::EqualPower,
    ));
    out_buf.compute_output(&FSpatializationParams::default());
    let ramped = out_buf.get_post_attenuation_output_buffer();
    assert!((ramped[0] - 1.0).abs() < 1.0e-6 && ramped[1].abs() < 1.0e-6);
    assert!(ramped[6].abs() < 1.0e-6 && (ramped[7] - 1.0).abs() < 1.0e-6);
    assert!(ramped[2] > 0.6 && ramped[3] > 0.3);
    assert_eq!(out_buf.get_start_gains(), &[0.0, 1.0, 1.0, 0.0]);
    assert!(out_buf.set_channel_map_with_device(
        &[1.0],
        false,
        EMonoChannelUpmixMethod::EqualPower,
    ));
    Ok(())
}

/// Exercise live submix LPF filtering and source channel matrix routing inside `FMixerSourceManager`.
fn source_manager_send_filters_and_maps() -> Result<(), String> {
    let hf_wave = nyquist_fixture_wave()?;
    let mut mixer = FMixerSourceManager::new(48000, 4)?;
    let id = mixer.play(
        hf_wave,
        FPlaybackParameters {
            looping: Some(true),
            ..Default::default()
        },
    )?;
    let master = mixer.get_master_submix_id();
    let mut dry_block = [[0.0f32; 2]; 16];
    mixer.mix(&mut dry_block);
    let dry_energy: f32 = dry_block.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum();

    mixer.set_submix_send_with_filter(
        id,
        master,
        1.0,
        submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        FSendFilterSettings::new(true, false, 300.0, 20.0),
    )?;
    let mut lpf_block = [[0.0f32; 2]; 16];
    mixer.mix(&mut lpf_block);
    let lpf_energy: f32 = lpf_block.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum();
    assert!(lpf_energy < dry_energy * 0.25);

    mixer.set_source_channel_map(id, &[0.0, 1.0, 1.0, 0.0], false, false)?;
    mixer.set_submix_send_with_filter(
        id,
        master,
        1.0,
        submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
        FSendFilterSettings::default(),
    )?;
    let _ = mixer.get_source_output_buffer(id);
    Ok(())
}

/// Exercise DAG scheduling, parallel waves, and cyclic dependency resolution.
fn render_scheduler_dag_and_cycles() -> Result<(), String> {
    let mut scheduler = FAudioRenderScheduler::new();
    let log = Arc::new(Mutex::new(Vec::new()));
    let a = FAudioRenderStepId::from_wave_instance_play_order(1);
    let b = FAudioRenderStepId::from_wave_instance_play_order(2);
    let c = FAudioRenderStepId::from_wave_instance_play_order(3);
    let d = FAudioRenderStepId::from_audio_bus_key(FAudioBusKey::with_object_id(9));
    assert_ne!(a, d);
    assert!(scheduler.add_step(
        a,
        Arc::new(Mutex::new(FOrderStep {
            label: "A",
            log: log.clone()
        }))
    ));
    assert!(!scheduler.add_step(
        a,
        Arc::new(Mutex::new(FOrderStep {
            label: "A",
            log: log.clone()
        }))
    ));
    assert!(scheduler.add_step(
        b,
        Arc::new(Mutex::new(FOrderStep {
            label: "B",
            log: log.clone()
        }))
    ));
    assert!(scheduler.add_step(
        c,
        Arc::new(Mutex::new(FOrderStep {
            label: "C",
            log: log.clone()
        }))
    ));
    assert!(scheduler.add_step(
        d,
        Arc::new(Mutex::new(FOrderStep {
            label: "D",
            log: log.clone()
        }))
    ));
    scheduler.add_dependency(a, c);
    scheduler.add_dependency(b, c);
    scheduler.add_dependency(c, d);
    scheduler.render_block(true);
    scheduler.render_block(false);
    let entries = log.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(entries.len(), 8);
    assert_eq!(entries[2], "C");
    assert_eq!(entries[3], "D");

    scheduler.add_dependency(d, a);
    scheduler.render_block(true);
    assert_eq!(scheduler.get_broken_link_count(), 1);
    scheduler.render_block(true);
    assert_eq!(scheduler.get_broken_link_count(), 1);
    assert!(scheduler.remove_dependency(d, a));
    scheduler.render_block(true);
    assert_eq!(scheduler.get_broken_link_count(), 0);
    assert!(scheduler.remove_step(b));
    assert_eq!(scheduler.get_active_step_count(), 4);
    assert!(scheduler.remove_dependency(b, c));
    assert_eq!(scheduler.get_active_step_count(), 3);
    Ok(())
}

/// Exercise AudioBusSubsystem, submix taps, patch mixer/splitter, and required submixes.
fn bus_subsystem_patches_and_required_submixes() -> Result<(), String> {
    let mut device = FMixerDevice::new(48000, 2, 8)?;
    assert!(device.initialize_hardware());
    let [main_id, base_id, reverb_id, eq_id] = device.init_required_submixes()?;
    assert_eq!(
        device.get_required_submix_id(ERequiredSubmixes::Main),
        Some(main_id)
    );
    assert_eq!(
        device.get_required_submix_id(ERequiredSubmixes::BaseDefault),
        Some(base_id)
    );
    assert_eq!(
        device.get_required_submix_id(ERequiredSubmixes::Reverb),
        Some(reverb_id)
    );
    assert_eq!(
        device.get_required_submix_id(ERequiredSubmixes::Eq),
        Some(eq_id)
    );

    let wave = fixture_wave()?;
    let sid = device.source_manager.play(
        wave,
        FPlaybackParameters {
            looping: Some(true),
            ..Default::default()
        },
    )?;
    device.source_manager.set_submix_send(
        sid,
        main_id,
        0.0,
        submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
    )?;
    device.source_manager.set_submix_send(
        sid,
        base_id,
        1.0,
        submix::EMixerSourceSubmixSendStage::PostDistanceAttenuation,
    )?;

    let bus_key = FAudioBusKey::with_object_id(77);
    device.bus_subsystem.start_audio_bus_by_id(
        77,
        "SubmixTap",
        2,
        false,
        Some(&mut device.source_manager),
    );
    device.register_audio_bus_to_submix(base_id, bus_key, 2)?;
    let tap_out = device
        .bus_subsystem
        .add_patch_output_for_audio_bus(bus_key, 16, 2, 1.0);
    let mut direct_patch_in = device
        .bus_subsystem
        .add_patch_input_for_sound_and_audio_bus(9001, bus_key, 16, 2, 1.0);
    direct_patch_in.push_audio(Some(&[0.1f32; 16]), 16);
    device
        .bus_subsystem
        .connect_patches(9001, &mut device.source_manager);

    let mut device_out = vec![0.0f32; 16];
    assert!(device.on_process_audio_stream(&mut device_out));
    assert!(device_out.iter().any(|s| s.abs() > 0.05));
    let mut tapped = vec![0.0f32; 16];
    let popped = tap_out.pop_audio(&mut tapped, 16, false);
    assert_eq!(popped, 16);
    assert!(tapped.iter().any(|s| s.abs() > 0.05));
    device.unregister_audio_bus_from_submix(base_id, bus_key)?;
    device.bus_subsystem.remove_sound(9001);
    Ok(())
}

/// Verify live mixer device wiring for loudness subsystem, device notifications, and watchdog.
fn loudness_subsystem_and_device_notifications() -> Result<(), String> {
    use audio_mixer::audio_device_notification_subsystem as notify;
    use audio_mixer::loudness_monitor::FLoudnessSegmentSettings;
    use audio_mixer::loudness_monitor_subsystem::ULoudnessMonitorSubsystem;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    let device = Rc::new(RefCell::new(FMixerDevice::new(48_000, 2, 480)?));
    {
        let mut dev = device.borrow_mut();
        dev.initialize_hardware();
        dev.loudness_config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .b_enabled = true;
        dev.output_watchdog.config_mut().b_enabled = true;
        let wave = fixture_wave()?;
        dev.source_manager.play(
            wave,
            FPlaybackParameters {
                looping: Some(true),
                volume: 0.25,
                ..Default::default()
            },
        )?;
    }

    let mut sub = ULoudnessMonitorSubsystem::new();
    sub.engine_subsystem.attach_mixer_device(Rc::clone(&device));
    assert!(sub.is_measurement_available());

    let seg = sub.begin_segment(FLoudnessSegmentSettings::default());
    assert!(seg > 0);
    let mut block = vec![0.0f32; 480 * 2];
    for i in 0..120 {
        {
            let mut dev = device.borrow_mut();
            assert!(dev.on_process_audio_stream(&mut block));
        }
        if (i + 1) % 40 == 0 {
            assert!(sub.checkpoint_segment(seg).is_some());
        }
    }
    let summary = sub
        .end_segment(seg)
        .ok_or_else(|| "Expected loudness summary from live mixer".to_string())?;
    assert!(summary.measured_sec > 0.7);
    assert!(summary.integrated_lufs.is_some());

    let mut notif = notify::UAudioDeviceNotificationSubsystem::new();
    let events = Arc::new(Mutex::new(Vec::<String>::new()));
    let ev_a = Arc::clone(&events);
    let h1 = notif.add_device_added_listener(move |id| {
        ev_a.lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(format!("Added:{id}"));
    });
    let ev_b = Arc::clone(&events);
    let h2 = notif.add_device_state_changed_listener(move |id, state| {
        ev_b.lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(format!("{id}:{state:?}"));
    });
    notif.on_device_added("Dev-1", true);
    notif.on_device_added("Capture-1", false);
    notif.on_device_state_changed("Dev-1", notify::EAudioDeviceState::Unplugged, true);
    notif.on_default_render_device_changed(notify::EAudioDeviceRole::Console, "Dev-2");
    notif.remove_listener(h1);
    notif.remove_listener(h2);
    notif.on_device_removed("Dev-1", true);
    let logged = events.lock().unwrap_or_else(|p| p.into_inner());
    assert_eq!(logged.len(), 2);
    assert_eq!(logged[0], "Added:Dev-1");
    assert_eq!(logged[1], "Dev-1:Unplugged");
    assert_eq!(notif.recorded_events().len(), 4);
    Ok(())
}

/// Run the submix, effects, bus and reverb parity checks.
pub fn run() -> Result<(), String> {
    submix_routing().map_err(|e| format!("Submix routing: {e}"))?;
    submix_effects().map_err(|e| format!("Submix effects: {e}"))?;
    audio_bus().map_err(|e| format!("Audio bus: {e}"))?;
    dsp_batch().map_err(|e| format!("DSP batch: {e}"))?;
    source_output_buffer_ramps().map_err(|e| format!("Output buffer ramps: {e}"))?;
    source_manager_send_filters_and_maps().map_err(|e| format!("Send filters & maps: {e}"))?;
    render_scheduler_dag_and_cycles().map_err(|e| format!("Render scheduler: {e}"))?;
    bus_subsystem_patches_and_required_submixes()
        .map_err(|e| format!("Bus subsystem & required submixes: {e}"))?;
    loudness_subsystem_and_device_notifications()
        .map_err(|e| format!("Loudness subsystem & notifications: {e}"))?;
    Ok(())
}
