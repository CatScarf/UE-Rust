use audio_mixer::file_decoder::{EAudioFileCodec, FAudioFileReader};
use audio_mixer::sound_wave_decoder::{
    FDecodingSoundSource, FDecodingSoundSourceHandle, FSoundSourceDecoder, FSourceDecodeInit,
};
use audio_mixer::synth_component as synth;
use signal_processing::i_audio_encoder::{FSoundQualityInfo, IAudioEncoder};
use signal_processing::opus_encoder as opus;
use ue_engine::sound_wave::USoundWave;

/// Build a valid little-endian PCM16 RIFF/WAV byte buffer from interleaved float samples.
fn build_pcm16_wav(sample_rate: u32, channels: u16, samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sample_rate * u32::from(channels) * 2;
    let block_align = channels * 2;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let q = (s.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        wav.extend_from_slice(&q.to_le_bytes());
    }
    wav
}

/// Verify RFC 7845 OpusHead/OpusTags, Ogg CRC-32 page framing, and round-trip audio encoding.
fn test_opus_encoder_and_file_decoder() -> Result<(), String> {
    // 1. Exact UE 6 RFC 7845 OpusHead packet check (5.1 surround)
    let head = opus::generate_opus_header_packet(6, 48_000);
    if &head[0..8] != b"OpusHead"
        || head[8] != 1
        || head[9] != 6
        || u16::from_le_bytes([head[10], head[11]]) != 3840
        || u32::from_le_bytes([head[12], head[13], head[14], head[15]]) != 48_000
        || head[18] != 5
        || head[19] != 4
        || head[20] != 2
        || head[21..27] != [0, 1, 4, 5, 2, 3]
    {
        return Err("OpusHead 5.1 layout or preskip mismatch".to_string());
    }
    let tags = opus::generate_opus_comment_packet();
    if &tags[0..8] != b"OpusTags" || tags.len() != 10 {
        return Err("OpusTags packet mismatch".to_string());
    }

    // 2. Encode stereo sine wave to .opus Ogg stream and decode via FAudioFileReader
    let info = FSoundQualityInfo {
        quality: 80,
        num_channels: 2,
        sample_rate: 48_000,
        sample_data_size: 0,
        duration: 0.05,
        b_streaming: false,
        debug_name: "Tone.opus".to_string(),
    };
    let mut enc = opus::FOpusEncoder::new(
        &info,
        960,
        opus::EOpusFrameSizes::MediumLow,
        opus::EOpusMode::File,
    );
    if enc.complexity() != 8 || !enc.uses_vbr() || enc.is_voip_mode() {
        return Err("OpusEncoder parameter initialization mismatch".to_string());
    }
    let num_frames = 480 * 4; // 40ms @ 48kHz (4 x 10ms frames)
    let mut input = Vec::with_capacity(num_frames * 2);
    for i in 0..num_frames {
        let t = i as f32 / 48_000.0;
        input.push((2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.5);
        input.push((2.0 * std::f32::consts::PI * 880.0 * t).sin() * 0.25);
    }
    if !enc.push_audio(&input, input.len() as i32, false) {
        return Err("OpusEncoder push_audio failed".to_string());
    }
    while enc.encode_if_possible() {
        if (enc.buffers_mut().uncompressed_audio_buffer.num() as i64)
            <= enc.samples_required_per_encode()
        {
            break;
        }
    }
    let remaining = enc.finalize();
    if remaining <= 0 {
        return Err("OpusEncoder produced zero bytes".to_string());
    }
    let mut ogg_bytes = vec![0u8; remaining as usize];
    let popped = enc.pop_data(&mut ogg_bytes) as usize;
    ogg_bytes.truncate(popped);

    let pages = opus::parse_ogg_pages(&ogg_bytes)?;
    if pages.len() < 4
        || (pages[0].header_type & 0x02) == 0
        || (pages[pages.len() - 1].header_type & 0x04) == 0
    {
        return Err("Ogg page BOS/EOS structure invalid".to_string());
    }

    // Decode via FAudioFileReader (.opus) and verify waveform fidelity
    let mut reader = FAudioFileReader::from_bytes("SynthTone.opus", &ogg_bytes);
    if !reader.is_valid() || reader.codec() != Some(EAudioFileCodec::Opus) {
        return Err("FAudioFileReader failed to parse Ogg Opus stream".to_string());
    }
    let decoded_info = reader.get_file_info();
    if decoded_info.num_channels != 2 || decoded_info.sample_rate != 48_000 {
        return Err("FAudioFileReader Opus metadata mismatch".to_string());
    }
    let mut out = vec![0.0f32; 960];
    let _ = reader.pop_audio(&mut out);
    let mut max_err = 0.0f32;
    for (a, b) in out.iter().zip(input.iter()) {
        max_err = max_err.max((a - b).abs());
    }
    if max_err > 1e-3 {
        return Err(format!("Opus round-trip max error {max_err} exceeds 1e-3"));
    }

    // Unknown extension cleanly returns invalid reader
    let bad = FAudioFileReader::from_bytes("unknown.xyz", &[1, 2, 3]);
    if bad.is_valid() || bad.get_file_info().num_channels != 0 {
        return Err("Unknown file extension should yield invalid reader".to_string());
    }
    Ok(())
}

/// Verify `FDecodingSoundSource` / `FSoundSourceDecoder` including DEV-008 stereo-to-mono downmix stride fix.
fn test_sound_wave_decoder_and_dev008() -> Result<(), String> {
    // Build a 16-frame stereo PCM16 wave where frame i has L = i/16, R = (i+1)/16 -> mono avg = (2i+1)/32
    let mut stereo_samples = Vec::with_capacity(32);
    for i in 0..16 {
        stereo_samples.push(i as f32 / 16.0);
        stereo_samples.push(((i + 1) as f32 / 16.0).min(0.999));
    }
    let wav_bytes = build_pcm16_wav(48_000, 2, &stereo_samples);
    let wave = USoundWave::from_wave(&wav_bytes)?;

    let mut decoder = FSoundSourceDecoder::new();
    decoder.init(48_000);
    let handle = decoder.create_source_handle("StereoRamp");
    let mut init = FSourceDecodeInit::for_wave(wave, handle.clone());
    init.b_force_sync_decode = true;
    if !decoder.init_decoding_source(init) {
        return Err("init_decoding_source failed".to_string());
    }
    decoder.update();
    decoder.update_render_thread();
    if !decoder.is_initialized(&handle) {
        return Err("Decoding source not promoted to render thread".to_string());
    }

    // Request 8 frames of MONO output -> verifies DEV-008 (advances by 2 source samples per stereo frame)
    let mut mono = Vec::new();
    if !decoder.get_source_buffer(&handle, 8, 1, &mut mono) {
        return Err("get_source_buffer mono downmix failed".to_string());
    }
    for (i, &sample) in mono.iter().enumerate() {
        let expected = 0.5 * ((i as f32 / 16.0) + ((i + 1) as f32 / 16.0));
        if (sample - expected).abs() > 1e-3 {
            return Err(format!(
                "DEV-008 stereo-to-mono downmix mismatch at frame {i}: got {sample}, expected {expected}"
            ));
        }
    }

    // Verify mono->stereo upmix (0.5 * mono on both L and R)
    let mono_wav = build_pcm16_wav(48_000, 1, &[0.8f32; 16]);
    let mono_wave = USoundWave::from_wave(&mono_wav)?;
    let mut src = FDecodingSoundSource::new(FSourceDecodeInit::for_wave(
        mono_wave,
        FDecodingSoundSourceHandle::default(),
    ));
    src.pre_init(48_000);
    src.init();
    let mut stereo = Vec::new();
    if !src.get_audio_buffer(4, 2, &mut stereo) {
        return Err("Mono->stereo upmix failed".to_string());
    }
    for pair in stereo.as_chunks::<2>().0 {
        if (pair[0] - 0.4).abs() > 1e-3 || (pair[1] - 0.4).abs() > 1e-3 {
            return Err(format!("Mono->stereo upmix mismatch: {pair:?}"));
        }
    }
    Ok(())
}

/// Simple constant-amplitude test generator for `USynthComponent`.
struct FConstGenerator {
    value: f32,
    begun: bool,
    ended: bool,
}

impl synth::ISoundGenerator for FConstGenerator {
    /// Fill buffer with constant amplitude.
    fn on_generate_audio(&mut self, out_audio: &mut [f32]) -> usize {
        out_audio.fill(self.value);
        out_audio.len()
    }

    /// Record begin callback.
    fn on_begin_generate(&mut self) {
        self.begun = true;
    }

    /// Record end callback.
    fn on_end_generate(&mut self) {
        self.ended = true;
    }
}

/// Listener counting delivered samples.
struct FCountingListener {
    total_samples: usize,
}

impl synth::IAudioBufferListener for FCountingListener {
    /// Accumulate received sample count.
    fn on_generated_buffer(&mut self, audio_buffer: &[f32], _num_channels: i32) {
        self.total_samples += audio_buffer.len();
    }
}

/// Verify `USynthComponent` lifecycle, channel clamping, fades, sends, modulation, and listeners.
fn test_synth_component() -> Result<(), String> {
    let generator = Box::new(FConstGenerator {
        value: 0.5,
        begun: false,
        ended: false,
    });
    let mut comp = synth::USynthComponent::new(12, Some(generator));
    comp.initialize(48_000);
    if comp.num_channels != 8 || !comp.b_is_initialized {
        return Err("USynthComponent must clamp channels to 1..=8".to_string());
    }

    comp.set_submix_send("ReverbSubmix", 0.6);
    comp.set_bus_send_pre_effect("SidechainBus", 0.5);
    comp.set_bus_send_post_effect("MasterBus", 0.9);
    comp.set_output_to_bus_only(true);
    comp.set_low_pass_filter_enabled(true);
    comp.set_low_pass_filter_frequency(1200.0);
    comp.set_modulation_routing(
        synth::ESynthModulationDestination::Volume,
        synth::ESynthModulationRouting::Override,
        vec!["ModVolume".to_string()],
    );
    if comp.b_enable_base_submix
        || comp.get_modulators(synth::ESynthModulationDestination::Volume) != ["ModVolume"]
    {
        return Err("USynthComponent routing or modulation mismatch".to_string());
    }

    comp.fade_in(0.01, 1.0, synth::ESynthFaderCurve::Linear);
    if !comp.is_playing() {
        return Err("fade_in must start playback".to_string());
    }
    let mut listener = FCountingListener { total_samples: 0 };
    // 240 frames at 48kHz = 5ms -> halfway through 10ms fade-in (gain = 0.5, sample = 0.5 * 0.5 = 0.25)
    let mut buf = vec![0.0f32; 240 * 8];
    let written = comp.generate_pcm_audio(&mut buf, Some(&mut listener));
    if written != 240 * 8
        || listener.total_samples != 240 * 8
        || (buf[0] - 0.25).abs() > 1e-3
        || comp.envelope_history.len() != 1
    {
        return Err(format!(
            "USynthComponent fade_in render mismatch: buf[0]={}",
            buf[0]
        ));
    }

    // Fade out to 0 over 5ms -> stops automatically on completion
    comp.fade_out(0.005, 0.0, synth::ESynthFaderCurve::Linear);
    let _ = comp.generate_pcm_audio(&mut buf, None);
    if comp.is_playing() {
        return Err("USynthComponent must stop when fade_out completes".to_string());
    }
    Ok(())
}

/// Run all Batch 13 OpusEncoder, FileDecoder, SoundWaveDecoder, and SynthComponent tests.
pub fn run() -> Result<(), String> {
    test_opus_encoder_and_file_decoder()?;
    test_sound_wave_decoder_and_dev008()?;
    test_synth_component()?;
    Ok(())
}
