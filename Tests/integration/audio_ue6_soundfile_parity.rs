use audio_mixer::sound_file::FSoundFileDescription;
use audio_mixer::sound_file_io_enums::{sound_file_channel_map, sound_file_error};
use audio_mixer::sound_file_io_manager::FSoundFileIOManager;
use signal_processing::i_audio_encoder::{FSoundQualityInfo, IAudioEncoder};
use signal_processing::ogg_vorbis_encoder::FOggVorbisEncoder;
use signal_processing::signal_processing_module::{
    CONVOLUTION_ALGORITHM_FEATURE_NAME, FFT_ALGORITHM_FEATURE_NAME, FSignalProcessingModule,
};

const LAYOUT_TAG_STEREO: u32 = (101u32 << 16) | 2;
const LAYOUT_TAG_MPEG_4_0_A: u32 = (116u32 << 16) | 4;
const LAYOUT_TAG_MPEG_5_0_A: u32 = (117u32 << 16) | 5;
const AIFF_NUM_FRAMES: u32 = 64;

/// Execute official UE 6 `Audio.SoundFileIO.ChannelMap`, `FOggVorbisEncoder`, and `FSignalProcessingModule` white-box parity tests.
pub fn run() -> Result<(), String> {
    soundfile_aiff_channel_map_parity()?;
    ogg_vorbis_encoder_and_module_parity()?;
    Ok(())
}

/// Append big-endian `num_bytes` representation of `value` matching UE 6 `SoundFileChannelMapTest.cpp`.
fn append_be(bytes: &mut Vec<u8>, value: u32, num_bytes: usize) {
    for shift in (0..num_bytes).rev() {
        bytes.push((value >> (shift * 8)) as u8);
    }
}

/// Append an AIFF chunk header + payload matching UE 6 `AppendChunk`.
fn append_chunk(bytes: &mut Vec<u8>, chunk_id: &[u8; 4], payload: &[u8]) {
    bytes.extend_from_slice(chunk_id);
    append_be(bytes, payload.len() as u32, 4);
    bytes.extend_from_slice(payload);
}

/// Build an in-memory 16-bit 48 kHz AIFF matching UE 6 `MakeAiff`.
fn make_aiff(
    num_channels: u32,
    layout_tag: u32,
    layout_before_format: bool,
    second_layout_tag: Option<u32>,
    num_leading_chunks: usize,
) -> Vec<u8> {
    let mut format = Vec::new();
    append_be(&mut format, num_channels, 2);
    append_be(&mut format, AIFF_NUM_FRAMES, 4);
    append_be(&mut format, 16, 2);
    let sample_rate_48k: [u8; 10] = [0x40, 0x0E, 0xBB, 0x80, 0, 0, 0, 0, 0, 0];
    format.extend_from_slice(&sample_rate_48k);

    let mut layout = Vec::new();
    append_be(&mut layout, layout_tag, 4);
    append_be(&mut layout, 0, 4);
    append_be(&mut layout, 0, 4);

    let mut sound_data = Vec::new();
    append_be(&mut sound_data, 0, 4);
    append_be(&mut sound_data, 0, 4);
    sound_data.resize(
        sound_data.len() + (AIFF_NUM_FRAMES * num_channels * 2) as usize,
        0,
    );

    let mut chunks = Vec::new();
    for _ in 0..num_leading_chunks {
        append_chunk(&mut chunks, b"APPL", &[0u8, 0u8]);
    }
    if layout_before_format {
        append_chunk(&mut chunks, b"CHAN", &layout);
        append_chunk(&mut chunks, b"COMM", &format);
    } else {
        append_chunk(&mut chunks, b"COMM", &format);
        append_chunk(&mut chunks, b"CHAN", &layout);
    }
    if let Some(second_tag) = second_layout_tag {
        let mut second_layout = Vec::new();
        append_be(&mut second_layout, second_tag, 4);
        append_be(&mut second_layout, 0, 4);
        append_be(&mut second_layout, 0, 4);
        append_chunk(&mut chunks, b"CHAN", &second_layout);
    }
    append_chunk(&mut chunks, b"SSND", &sound_data);

    let mut file = Vec::new();
    file.extend_from_slice(b"FORM");
    append_be(&mut file, (chunks.len() + 4) as u32, 4);
    file.extend_from_slice(b"AIFF");
    file.extend_from_slice(&chunks);
    file
}

/// Read speaker channel map from an in-memory AIFF buffer via `FSoundFileIOManager`.
fn read_channel_map_from_memory(file: &[u8]) -> Result<Vec<sound_file_channel_map::Type>, String> {
    let mgr = FSoundFileIOManager::new();
    let mut reader = mgr.create_sound_data_reader();
    if reader.init_from_data(file) != sound_file_error::Type::None {
        return Err("FSoundFileIOManager reader init_from_data failed".to_string());
    }
    let mut desc = FSoundFileDescription::default();
    let mut channel_map = Vec::new();
    let _ = reader.get_description(&mut desc, &mut channel_map);
    let _ = reader.release();
    Ok(channel_map)
}

/// Port of all 6 official UE 6 `Audio.SoundFileIO.ChannelMap` AIFF in-memory cases.
fn soundfile_aiff_channel_map_parity() -> Result<(), String> {
    use sound_file_channel_map::Type as Ch;
    let mpeg_4_0_a = vec![Ch::Center, Ch::Left, Ch::Right, Ch::BackCenter];
    let default_quad = vec![Ch::Left, Ch::Right, Ch::BackLeft, Ch::BackRight];
    let default_5_0 = vec![Ch::Left, Ch::Right, Ch::Center, Ch::SideLeft, Ch::SideRight];

    let c1 = read_channel_map_from_memory(&make_aiff(4, LAYOUT_TAG_MPEG_4_0_A, false, None, 0))?;
    if c1 != mpeg_4_0_a {
        return Err(format!("AIFF CHAN after COMM mismatch: {c1:?}"));
    }
    let c2 = read_channel_map_from_memory(&make_aiff(4, LAYOUT_TAG_MPEG_4_0_A, true, None, 0))?;
    if c2 != default_quad {
        return Err(format!("AIFF CHAN before COMM mismatch: {c2:?}"));
    }
    let c3 = read_channel_map_from_memory(&make_aiff(4, LAYOUT_TAG_MPEG_4_0_A, false, None, 70))?;
    if c3 != mpeg_4_0_a {
        return Err(format!("AIFF CHAN after 70 APPL chunks mismatch: {c3:?}"));
    }
    let c4 = read_channel_map_from_memory(&make_aiff(4, LAYOUT_TAG_STEREO, false, None, 0))?;
    if c4 != default_quad {
        return Err(format!("AIFF CHAN fewer channels mismatch: {c4:?}"));
    }
    let c5 = read_channel_map_from_memory(&make_aiff(
        4,
        LAYOUT_TAG_MPEG_4_0_A,
        false,
        Some(LAYOUT_TAG_STEREO),
        0,
    ))?;
    if c5 != default_quad {
        return Err(format!("AIFF later CHAN fewer channels mismatch: {c5:?}"));
    }
    let c6 = read_channel_map_from_memory(&make_aiff(5, LAYOUT_TAG_MPEG_5_0_A, true, None, 0))?;
    if c6 != default_5_0 {
        return Err(format!("AIFF 5ch CHAN before COMM mismatch: {c6:?}"));
    }
    Ok(())
}

/// Verify OggVorbisEncoder OggS BOS/data/EOS framing and SignalProcessingModule feature registration.
fn ogg_vorbis_encoder_and_module_parity() -> Result<(), String> {
    let info = FSoundQualityInfo {
        quality: 60,
        num_channels: 2,
        sample_rate: 48_000,
        ..Default::default()
    };
    let mut enc = FOggVorbisEncoder::new(info.clone(), 512);
    let mut header = Vec::new();
    let mut body = Vec::new();
    let mut tail = Vec::new();
    let pcm: Vec<f32> = (0..1024).map(|i| ((i as f32) * 0.02).sin()).collect();
    if !enc.start_file(&info, &mut header)
        || !header.starts_with(b"OggS")
        || !enc.encode_chunk(&pcm, &mut body)
        || !body.starts_with(b"OggS")
        || !enc.end_file(&mut tail)
        || !tail.starts_with(b"OggS")
    {
        return Err("OggVorbisEncoder BOS/body/EOS OggS framing parity failed".to_string());
    }

    let mut sp_mod = FSignalProcessingModule::default();
    sp_mod.startup_module();
    if !sp_mod.has_registered_feature(FFT_ALGORITHM_FEATURE_NAME)
        || !sp_mod.has_registered_feature(CONVOLUTION_ALGORITHM_FEATURE_NAME)
    {
        return Err("SignalProcessingModule did not register FFT/Convolution features".to_string());
    }
    sp_mod.shutdown_module();
    Ok(())
}
