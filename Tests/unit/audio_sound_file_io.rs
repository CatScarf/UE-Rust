#[path = "audio_decoders_and_synth.rs"]
mod audio_decoders_and_synth;
#[path = "audio_module_vorbis_quartz_and_scheduler_tester.rs"]
mod audio_module_vorbis_quartz_and_scheduler_tester;

use audio_mixer::audio_mixer_blueprint_library as bp;
use audio_mixer::audio_mixer_buffer::{EBufferType, EDecompressionType, FMixerBuffer};
use audio_mixer::audio_output_watchdog::FAudioPlatformDeviceInfo;
use audio_mixer::mixer_device::FMixerDevice;
use audio_mixer::sound_file as sf;
use audio_mixer::sound_file_io::{FWaveCue, FWaveSampleLoop, sound_file_utils};
use audio_mixer::sound_file_io_enums::{
    sound_file_channel_map, sound_file_error, sound_file_format,
};
use audio_mixer::sound_file_io_manager::FSoundFileIOManager;
use audio_mixer::sound_wave_scrubber::UScrubbedSound;
use std::sync::Arc;
use ue_engine::sound_wave::USoundWave;

const LAYOUT_TAG_STEREO: u32 = (101 << 16) | 2;
const LAYOUT_TAG_MPEG40A: u32 = (116 << 16) | 4;
const LAYOUT_TAG_MPEG50A: u32 = (117 << 16) | 5;
const AIFF_TEST_FRAMES: u32 = 64;

fn append_be(bytes: &mut Vec<u8>, value: u32, num_bytes: usize) {
    for i in (0..num_bytes).rev() {
        bytes.push((value >> (i * 8)) as u8);
    }
}

fn append_aiff_chunk(bytes: &mut Vec<u8>, id: &[u8; 4], payload: &[u8]) {
    bytes.extend_from_slice(id);
    append_be(bytes, payload.len() as u32, 4);
    bytes.extend_from_slice(payload);
}

fn make_aiff(
    num_channels: u32,
    layout_tag: u32,
    layout_before_format: bool,
    second_layout_tag: Option<u32>,
    num_leading_chunks: usize,
) -> Vec<u8> {
    let mut format = Vec::new();
    append_be(&mut format, num_channels, 2);
    append_be(&mut format, AIFF_TEST_FRAMES, 4);
    append_be(&mut format, 16, 2);
    format.extend_from_slice(&[0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0]);

    let mut layout = Vec::new();
    append_be(&mut layout, layout_tag, 4);
    append_be(&mut layout, 0, 4);
    append_be(&mut layout, 0, 4);

    let mut sound_data = Vec::new();
    append_be(&mut sound_data, 0, 4);
    append_be(&mut sound_data, 0, 4);
    sound_data.resize(
        sound_data.len() + (AIFF_TEST_FRAMES * num_channels * 2) as usize,
        0,
    );

    let mut chunks = Vec::new();
    for _ in 0..num_leading_chunks {
        append_aiff_chunk(&mut chunks, b"APPL", &[0, 0]);
    }
    if layout_before_format {
        append_aiff_chunk(&mut chunks, b"CHAN", &layout);
        append_aiff_chunk(&mut chunks, b"COMM", &format);
    } else {
        append_aiff_chunk(&mut chunks, b"COMM", &format);
        append_aiff_chunk(&mut chunks, b"CHAN", &layout);
    }
    if let Some(second) = second_layout_tag {
        let mut layout2 = Vec::new();
        append_be(&mut layout2, second, 4);
        append_be(&mut layout2, 0, 4);
        append_be(&mut layout2, 0, 4);
        append_aiff_chunk(&mut chunks, b"CHAN", &layout2);
    }
    append_aiff_chunk(&mut chunks, b"SSND", &sound_data);

    let mut file = Vec::new();
    file.extend_from_slice(b"FORM");
    append_be(&mut file, (chunks.len() + 4) as u32, 4);
    file.extend_from_slice(b"AIFF");
    file.extend_from_slice(&chunks);
    file
}

fn read_channel_map_mem(file: &[u8]) -> Result<Vec<sound_file_channel_map::Type>, String> {
    let mut data = Vec::with_capacity(file.len() + 256);
    data.extend_from_slice(file);
    let mgr = FSoundFileIOManager::new();
    let mut reader = mgr.create_sound_data_reader();
    if reader.init_from_data(&data) != sound_file_error::Type::None {
        return Err("AIFF reader init failed".to_string());
    }
    let mut desc = sf::FSoundFileDescription::default();
    let mut map = Vec::new();
    reader.get_description(&mut desc, &mut map);
    reader.release();
    Ok(map)
}

/// Port UE 6 `SoundFileChannelMapTest.cpp` (all in-memory and on-disk AIFF CHAN specs).
fn verify_sound_file_channel_map() -> Result<(), String> {
    use sound_file_channel_map::Type as Ch;
    let mpeg40a = vec![Ch::Center, Ch::Left, Ch::Right, Ch::BackCenter];
    let default_quad = vec![Ch::Left, Ch::Right, Ch::BackLeft, Ch::BackRight];
    let default_50 = vec![Ch::Left, Ch::Right, Ch::Center, Ch::SideLeft, Ch::SideRight];

    assert_eq!(
        read_channel_map_mem(&make_aiff(4, LAYOUT_TAG_MPEG40A, false, None, 0))?,
        mpeg40a
    );
    assert_eq!(
        read_channel_map_mem(&make_aiff(4, LAYOUT_TAG_MPEG40A, true, None, 0))?,
        default_quad
    );
    assert_eq!(
        read_channel_map_mem(&make_aiff(4, LAYOUT_TAG_MPEG40A, false, None, 70))?,
        mpeg40a
    );
    assert_eq!(
        read_channel_map_mem(&make_aiff(4, LAYOUT_TAG_STEREO, false, None, 0))?,
        default_quad
    );
    assert_eq!(
        read_channel_map_mem(&make_aiff(
            4,
            LAYOUT_TAG_MPEG40A,
            false,
            Some(LAYOUT_TAG_STEREO),
            0
        ))?,
        default_quad
    );
    assert_eq!(
        read_channel_map_mem(&make_aiff(5, LAYOUT_TAG_MPEG50A, true, None, 0))?,
        default_50
    );

    // On-disk checks matching the AIFF on disk spec.
    let path = std::env::temp_dir().join(format!("ue_rust_aiff_chmap_{}.aiff", std::process::id()));
    let path_str = path.to_string_lossy().into_owned();
    let mgr = FSoundFileIOManager::new();

    std::fs::write(&path, make_aiff(4, LAYOUT_TAG_MPEG40A, false, None, 0))
        .map_err(|e| format!("Write AIFF: {e}"))?;
    let mut desc = sf::FSoundFileDescription::default();
    let mut map = Vec::new();
    assert!(mgr.get_sound_file_description(&path_str, &mut desc, &mut map));
    assert_eq!(map, mpeg40a);

    std::fs::write(&path, make_aiff(4, LAYOUT_TAG_MPEG40A, true, None, 0))
        .map_err(|e| format!("Write AIFF before: {e}"))?;
    assert!(mgr.get_sound_file_description(&path_str, &mut desc, &mut map));
    assert_eq!(map, default_quad);
    let _ = std::fs::remove_file(&path);
    Ok(())
}

fn goertzel_power(samples: &[i16], num_channels: usize, channel: usize, freq: f32, sr: f32) -> f32 {
    let coeff = 2.0 * (std::f32::consts::TAU * freq / sr).cos();
    let mut prev = 0.0f32;
    let mut before_prev = 0.0f32;
    for frame in samples.chunks_exact(num_channels) {
        let cur = f32::from(frame[channel]) / 32768.0 + coeff * prev - before_prev;
        before_prev = prev;
        prev = cur;
    }
    prev * prev + before_prev * before_prev - coeff * prev * before_prev
}

fn extract_wav_pcm16(wav: &[u8]) -> Result<(usize, Vec<i16>), String> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("Invalid WAV header".to_string());
    }
    let mut offset = 12usize;
    let mut channels = 0usize;
    let mut pcm = Vec::new();
    while offset + 8 <= wav.len() {
        let id = &wav[offset..offset + 4];
        let size = u32::from_le_bytes([
            wav[offset + 4],
            wav[offset + 5],
            wav[offset + 6],
            wav[offset + 7],
        ]) as usize;
        let start = offset + 8;
        let end = (start + size).min(wav.len());
        if id == b"fmt " && end - start >= 16 {
            channels = usize::from(u16::from_le_bytes([wav[start + 2], wav[start + 3]]));
        } else if id == b"data" {
            pcm = wav[start..end]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| i16::from_le_bytes(*c))
                .collect();
        }
        offset = start + size + (size & 1);
    }
    Ok((channels, pcm))
}

/// Port UE 6 `SoundFileConvertTest.cpp` (Vorbis 5.1/7.1, Opus 5.1/7.1, FLAC 5.1, plus cue/smpl chunks).
fn verify_sound_file_convert_and_chunks() -> Result<(), String> {
    const SR: usize = 48_000;
    const NUM_FRAMES: usize = 4800;
    const FREQS: [f32; 8] = [300.0, 500.0, 700.0, 60.0, 900.0, 1100.0, 1300.0, 1500.0];
    const VORBIS_51: [usize; 6] = [0, 2, 1, 5, 3, 4];
    const VORBIS_71: [usize; 8] = [0, 2, 1, 7, 5, 6, 3, 4];
    const WAV_51: [usize; 6] = [0, 1, 2, 3, 4, 5];

    assert!(sound_file_utils::init_sound_file_io_manager());
    let cases: &[(i32, &[usize])] = &[
        (
            sound_file_format::OGG | sound_file_format::VORBIS,
            &VORBIS_51,
        ),
        (
            sound_file_format::OGG | sound_file_format::VORBIS,
            &VORBIS_71,
        ),
        (sound_file_format::OGG | sound_file_format::OPUS, &VORBIS_51),
        (sound_file_format::OGG | sound_file_format::OPUS, &VORBIS_71),
        (
            sound_file_format::FLAC | sound_file_format::PCM_SIGNED_16,
            &WAV_51,
        ),
    ];

    let mgr = FSoundFileIOManager::new();
    for &(format_flags, stored_for_wav) in cases {
        let ch = stored_for_wav.len();
        let mut interleaved = vec![0.0f32; NUM_FRAMES * ch];
        for (wav_ch, &stored_ch) in stored_for_wav.iter().enumerate() {
            for frame in 0..NUM_FRAMES {
                let phase =
                    std::f64::consts::TAU * f64::from(FREQS[wav_ch]) * frame as f64 / SR as f64;
                interleaved[frame * ch + stored_ch] = 0.25 * (phase.sin() as f32);
            }
        }
        let desc = sf::FSoundFileDescription {
            num_channels: ch as i32,
            num_frames: NUM_FRAMES as i64,
            sample_rate: SR as i32,
            format_flags,
            num_sections: 1,
            b_is_seekable: 1,
        };
        let mut map = vec![sound_file_channel_map::Type::Invalid; ch];
        audio_mixer::sound_file_io_manager_impl::get_default_mappings_for_channel_number(
            ch as i32, &mut map,
        );
        let mut writer = mgr.create_sound_file_writer();
        assert_eq!(writer.init(&desc, &map, 1.0), sound_file_error::Type::None);
        let mut written = 0;
        assert_eq!(
            writer.write_samples_f32(&interleaved, interleaved.len() as i64, &mut written),
            sound_file_error::Type::None
        );
        writer.release();
        let mut encoded = None;
        writer.get_data(&mut encoded);
        let encoded_bytes = encoded.ok_or_else(|| "Missing encoded stream".to_string())?;
        assert_eq!(
            sound_file_utils::get_num_samples(&encoded_bytes),
            (NUM_FRAMES * ch) as u32
        );

        let mut wav = Vec::new();
        assert!(sound_file_utils::convert_audio_to_wav(
            &encoded_bytes,
            &mut wav
        ));
        let (wav_ch_count, pcm) = extract_wav_pcm16(&wav)?;
        assert_eq!(wav_ch_count, ch);
        for wav_ch in 0..ch {
            let mut loudest = 0usize;
            let mut best = -1.0f32;
            for (tone, &freq) in FREQS.iter().enumerate().take(ch) {
                let p = goertzel_power(&pcm, ch, wav_ch, freq, SR as f32);
                if p > best {
                    best = p;
                    loudest = tone;
                }
            }
            assert_eq!(loudest, wav_ch);
        }
    }

    // Author RIFF cue, LIST/adtl/labl, and smpl chunks onto a WAV.
    let mut base_writer = mgr.create_sound_file_writer();
    let base_desc = sf::FSoundFileDescription {
        num_channels: 1,
        num_frames: 128,
        sample_rate: 48_000,
        format_flags: sound_file_format::WAV | sound_file_format::PCM_SIGNED_16,
        num_sections: 1,
        b_is_seekable: 1,
    };
    base_writer.init(&base_desc, &[sound_file_channel_map::Type::Mono], 1.0);
    let mut written = 0;
    base_writer.write_samples_f32(&[0.25f32; 128], 128, &mut written);
    base_writer.release();
    let mut base_wav = None;
    base_writer.get_data(&mut base_wav);
    let base_bytes = base_wav.ok_or_else(|| "Base WAV missing".to_string())?;

    let cues = [
        FWaveCue {
            cue_point_id: 1,
            position: 16,
            label: "Intro".to_string(),
        },
        FWaveCue {
            cue_point_id: 2,
            position: 64,
            label: String::new(),
        },
    ];
    let loops = [FWaveSampleLoop {
        loop_id: 10,
        start_frame: 16,
        end_frame: 96,
    }];
    let mut chunked_wav = Vec::new();
    assert!(sound_file_utils::create_cue_and_sample_chunks(
        &base_bytes,
        &mut chunked_wav,
        &cues,
        &loops,
    ));
    assert!(chunked_wav.windows(4).any(|w| w == b"cue "));
    assert!(chunked_wav.windows(4).any(|w| w == b"LIST"));
    assert!(chunked_wav.windows(4).any(|w| w == b"labl"));
    assert!(chunked_wav.windows(4).any(|w| w == b"smpl"));
    assert!(sound_file_utils::shutdown_sound_file_io_manager());
    Ok(())
}

/// Port UE 6 `SubmixRecordingTest.cpp` validation, live recording, and `AudioMixerBlueprintLibrary` APIs.
fn verify_blueprint_library_and_recording() -> Result<(), String> {
    assert!(bp::can_write_bounced_wav_file("Take 1", ""));
    assert!(bp::can_write_bounced_wav_file("Take_1.v2", "Session/Day 2"));
    assert!(bp::can_write_bounced_wav_file("Take", "./Session"));
    assert!(bp::can_write_bounced_wav_file("Console", ""));

    assert!(!bp::can_write_bounced_wav_file("Take", ".."));
    assert!(!bp::can_write_bounced_wav_file("Take", "Session/../.."));
    assert!(!bp::can_write_bounced_wav_file("Take", "Session\\..\\.."));
    assert!(!bp::can_write_bounced_wav_file("Take", ".. /Session"));
    assert!(!bp::can_write_bounced_wav_file("Take", "Session./Day"));
    assert!(!bp::can_write_bounced_wav_file("Take", "/Session"));
    assert!(!bp::can_write_bounced_wav_file("Take", "C:Session"));
    assert!(!bp::can_write_bounced_wav_file("Take\0Extra", ""));
    assert!(!bp::can_write_bounced_wav_file("Take\t1", ""));
    assert!(!bp::can_write_bounced_wav_file("Take", "Session\n"));
    assert!(!bp::can_write_bounced_wav_file("Session/Take", ""));
    assert!(!bp::can_write_bounced_wav_file("Session\\Take", ""));
    assert!(!bp::can_write_bounced_wav_file("Take:Stream", ""));
    assert!(!bp::can_write_bounced_wav_file("..", ""));
    assert!(!bp::can_write_bounced_wav_file("COM1", ""));
    assert!(!bp::can_write_bounced_wav_file("nul.take", ""));
    assert!(!bp::can_write_bounced_wav_file("", ""));

    // Spectral analysis band generators.
    let musical = bp::UAudioMixerBlueprintLibrary::make_musical_spectral_analysis_band_settings(
        13,
        bp::EMusicalNoteName::A,
        4,
        10,
        10,
    );
    assert_eq!(musical.len(), 13);
    assert!((musical[0].band_frequency - 440.0).abs() < 0.01);
    assert!((musical[12].band_frequency - 880.0).abs() < 0.1);

    let voice = bp::UAudioMixerBlueprintLibrary::make_preset_spectral_analysis_band_settings(
        bp::EAudioSpectrumBandPresetType::Voice,
        8,
        10,
        20,
    );
    assert_eq!(voice.len(), 8);
    assert!((voice[0].band_frequency - 300.0).abs() < 0.1);

    // Output device helpers.
    let mut devices = vec![
        bp::FAudioOutputDeviceInfo {
            name: "Speakers".to_string(),
            device_id: "dev-1".to_string(),
            num_channels: 2,
            sample_rate: 48_000,
            format: bp::EAudioMixerStreamDataFormatType::Float,
            output_channel_array: vec![
                bp::EAudioMixerChannelType::FrontLeft,
                bp::EAudioMixerChannelType::FrontRight,
            ],
            b_is_system_default: true,
            b_is_current_device: false,
        },
        bp::FAudioOutputDeviceInfo {
            name: "Headset".to_string(),
            device_id: "dev-2".to_string(),
            ..bp::FAudioOutputDeviceInfo::default()
        },
    ];
    bp::mark_current_output_device(&mut devices, "dev-1");
    assert!(devices[0].b_is_current_device && !devices[1].b_is_current_device);
    let formatted =
        bp::UAudioMixerBlueprintLibrary::conv_audio_output_device_info_to_string(&devices[0]);
    assert!(formatted.contains("Device Name: Speakers") && formatted.contains("FrontLeft"));
    assert!(bp::is_on_requested_output_device(
        &[],
        &FAudioPlatformDeviceInfo {
            b_is_system_default: true,
            ..FAudioPlatformDeviceInfo::default()
        }
    ));

    // Live FMixerDevice recording silence + pause/resume + bounced WAV write.
    let mut device = FMixerDevice::new(48_000, 2, 480)?;
    device.initialize_hardware();
    bp::UAudioMixerBlueprintLibrary::start_recording_output(&mut device, 1.0);
    let mut buf = vec![0.0f32; 480 * 2];
    for _ in 0..10 {
        assert!(device.on_process_audio_stream(&mut buf));
    }
    bp::UAudioMixerBlueprintLibrary::pause_recording_output(&mut device);
    for _ in 0..5 {
        assert!(device.on_process_audio_stream(&mut buf));
    }
    bp::UAudioMixerBlueprintLibrary::resume_recording_output(&mut device);
    for _ in 0..10 {
        assert!(device.on_process_audio_stream(&mut buf));
    }
    let bounce_dir = std::env::temp_dir().join(format!("ue_rust_bounce_{}", std::process::id()));
    let written = bp::UAudioMixerBlueprintLibrary::stop_recording_output_to_wav(
        &mut device,
        &bounce_dir,
        "SubmixSilenceTake",
        "Session",
    )?;
    let wav_bytes = std::fs::read(&written).map_err(|e| format!("Read recorded WAV: {e}"))?;
    assert_eq!(sound_file_utils::get_num_samples(&wav_bytes), 20 * 480 * 2);
    let _ = std::fs::remove_file(&written);
    let _ = std::fs::remove_dir_all(&bounce_dir);

    // Live AudioBus control via BlueprintLibrary.
    bp::UAudioMixerBlueprintLibrary::start_audio_bus(&mut device, 55, "BPBus", 2);
    assert!(bp::UAudioMixerBlueprintLibrary::is_audio_bus_active(
        &device, 55
    ));
    bp::UAudioMixerBlueprintLibrary::stop_audio_bus(&mut device, 55);
    assert!(!bp::UAudioMixerBlueprintLibrary::is_audio_bus_active(
        &device, 55
    ));
    Ok(())
}

/// Verify `FSoundWaveScrubber`, `UScrubbedSound`, and `FMixerBuffer` runtime parity.
fn verify_scrubber_and_mixer_buffer() -> Result<(), String> {
    // Build a 1-second 48kHz stereo sine WAV and load via USoundWave.
    let mgr = FSoundFileIOManager::new();
    let mut writer = mgr.create_sound_file_writer();
    let sr = 48_000usize;
    let mut sine = vec![0.0f32; sr * 2];
    for f in 0..sr {
        let s = 0.5 * (std::f32::consts::TAU * 440.0 * f as f32 / sr as f32).sin();
        sine[f * 2] = s;
        sine[f * 2 + 1] = s;
    }
    let desc = sf::FSoundFileDescription {
        num_channels: 2,
        num_frames: sr as i64,
        sample_rate: sr as i32,
        format_flags: sound_file_format::WAV | sound_file_format::PCM_SIGNED_16,
        num_sections: 1,
        b_is_seekable: 1,
    };
    writer.init(
        &desc,
        &[
            sound_file_channel_map::Type::Left,
            sound_file_channel_map::Type::Right,
        ],
        1.0,
    );
    let mut written = 0;
    writer.write_samples_f32(&sine, sine.len() as i64, &mut written);
    writer.release();
    let mut wav_data = None;
    writer.get_data(&mut wav_data);
    let wave = Arc::new(USoundWave::from_wave(
        &wav_data.ok_or_else(|| "Missing scrubber WAV".to_string())?,
    )?);

    // FMixerBuffer parity checks.
    let native = FMixerBuffer::init(&wave, EDecompressionType::Native, false)
        .ok_or_else(|| "Native mixer buffer failed".to_string())?;
    assert_eq!(native.get_type(), EBufferType::Pcm);
    assert_eq!(native.get_pcm_data().len(), sr * 2 * 2);
    assert!(!native.is_real_time_buffer());

    let mut forced_rt = FMixerBuffer::init(&wave, EDecompressionType::Native, true)
        .ok_or_else(|| "Forced realtime buffer failed".to_string())?;
    assert_eq!(forced_rt.get_type(), EBufferType::PcmRealTime);
    assert_eq!(forced_rt.get_type().as_str(), "PCMRealTime");
    assert!(forced_rt.is_real_time_buffer());
    assert!(forced_rt.is_real_time_source_ready());
    assert!(forced_rt.read_compressed_info(&wave));
    forced_rt.seek(0.25);
    assert_eq!(forced_rt.get_current_chunk_offset(), 12_000 * 2 * 2);

    // UScrubbedSound + FSoundWaveScrubberGenerator parity checks.
    let mut scrubbed = UScrubbedSound::new();
    scrubbed.set_sound_wave(Arc::clone(&wave));
    scrubbed.set_grain_duration_range([0.2, 0.05]);
    scrubbed.set_playhead_time(0.25);
    scrubbed.set_is_scrubbing(true);
    let gen_inst = scrubbed
        .create_sound_generator(48_000.0)
        .ok_or_else(|| "Missing scrubber generator".to_string())?;
    assert_eq!(
        gen_inst.get_desired_num_samples_to_render_per_callback(),
        512
    );
    assert!(!gen_inst.is_finished());

    let mut out = vec![0.0f32; 512];
    let mut peak = 0.0f32;
    for _ in 0..20 {
        gen_inst.on_generate_audio(&mut out);
        for &s in &out {
            peak = peak.max(s.abs());
        }
    }
    assert!(peak > 0.1, "Expected scrubbed audio energy, peak={peak}");

    // Stationary silence gating when scrub_while_stationary is false.
    gen_inst.set_is_scrubbing_while_stationary(false);
    for _ in 0..40 {
        gen_inst.on_generate_audio(&mut out);
    }
    let stationary_peak = out.iter().fold(0.0f32, |acc, &s| acc.max(s.abs()));
    assert_eq!(stationary_peak, 0.0);
    Ok(())
}

/// Run all Batch 9 SoundFileIO, Scrubber, MixerBuffer, and BlueprintLibrary parity tests.
pub fn run() -> Result<(), String> {
    verify_sound_file_channel_map().map_err(|e| format!("SoundFile channel map: {e}"))?;
    verify_sound_file_convert_and_chunks()
        .map_err(|e| format!("SoundFile convert & chunks: {e}"))?;
    verify_blueprint_library_and_recording()
        .map_err(|e| format!("Blueprint library & recording: {e}"))?;
    verify_scrubber_and_mixer_buffer().map_err(|e| format!("Scrubber & mixer buffer: {e}"))?;
    audio_decoders_and_synth::run().map_err(|e| format!("Opus/Decoders/Synth: {e}"))?;
    audio_module_vorbis_quartz_and_scheduler_tester::run()?;
    Ok(())
}
