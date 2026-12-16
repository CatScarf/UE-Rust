use crate::sound_file as sf;
use crate::sound_file_io_enums::{
    sound_file_channel_map, sound_file_error, sound_file_format, sound_file_seek_mode,
};
use crate::sound_file_io_manager::{
    FSoundFileIOManager, sound_file_io_manager_init, sound_file_io_manager_shutdown,
};
use smallvec::SmallVec;

/// Cue marker metadata passed to `create_cue_and_sample_chunks`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FWaveCue {
    pub cue_point_id: u32,
    pub position: u32,
    pub label: String,
}

/// Sample loop region metadata passed to `create_cue_and_sample_chunks`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FWaveSampleLoop {
    pub loop_id: u32,
    pub start_frame: u32,
    pub end_frame: u32,
}

/// Sound file conversion and RIFF chunk helpers matching `Audio::SoundFileUtils`.
pub mod sound_file_utils {
    use super::*;

    struct FVorbisToWavLayout {
        source_channel_for_wav_channel: &'static [usize],
        wav_channel_map: &'static [sound_file_channel_map::Type],
    }

    fn get_vorbis_to_wav_layout(desc: &sf::FSoundFileDescription) -> FVorbisToWavLayout {
        use sound_file_channel_map::Type as Ch;
        const FIVE_POINT_ONE_ORDER: [usize; 6] = [0, 2, 1, 5, 3, 4];
        const FIVE_POINT_ONE_MAP: [Ch; 6] = [
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::Lfe,
            Ch::SideLeft,
            Ch::SideRight,
        ];
        const SEVEN_POINT_ONE_ORDER: [usize; 8] = [0, 2, 1, 7, 5, 6, 3, 4];
        const SEVEN_POINT_ONE_MAP: [Ch; 8] = [
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::Lfe,
            Ch::BackLeft,
            Ch::BackRight,
            Ch::SideLeft,
            Ch::SideRight,
        ];

        let major = desc.format_flags & sound_file_format::MAJOR_FORMAT_MASK;
        let minor = desc.format_flags & sound_file_format::MINOR_FORMAT_MASK;
        if major != sound_file_format::OGG
            || (minor != sound_file_format::VORBIS && minor != sound_file_format::OPUS)
        {
            return FVorbisToWavLayout {
                source_channel_for_wav_channel: &[],
                wav_channel_map: &[],
            };
        }
        match desc.num_channels {
            6 => FVorbisToWavLayout {
                source_channel_for_wav_channel: &FIVE_POINT_ONE_ORDER,
                wav_channel_map: &FIVE_POINT_ONE_MAP,
            },
            8 => FVorbisToWavLayout {
                source_channel_for_wav_channel: &SEVEN_POINT_ONE_ORDER,
                wav_channel_map: &SEVEN_POINT_ONE_MAP,
            },
            _ => FVorbisToWavLayout {
                source_channel_for_wav_channel: &[],
                wav_channel_map: &[],
            },
        }
    }

    fn reorder_channels(interleaved: &mut [f32], source_for_dst: &[usize]) {
        let ch = source_for_dst.len();
        if ch == 0 {
            return;
        }
        let mut frame: SmallVec<[f32; 8]> = SmallVec::new();
        frame.resize(ch, 0.0);
        for chunk in interleaved.chunks_exact_mut(ch) {
            frame.copy_from_slice(chunk);
            for (dst_idx, &src_idx) in source_for_dst.iter().enumerate() {
                chunk[dst_idx] = frame[src_idx];
            }
        }
    }

    fn chunk_id_u32(tag: &[u8; 4]) -> u32 {
        u32::from_le_bytes(*tag)
    }

    fn copy_optional_wav_chunks(
        reader: &mut dyn sf::ISoundFileReader,
        in_format: i32,
        writer: &mut dyn sf::ISoundFileWriter,
        out_format: i32,
        skip_ids: &[u32],
    ) {
        if (in_format & sound_file_format::WAV) != 0 && (out_format & sound_file_format::WAV) != 0 {
            let mut optional_chunks = sf::FSoundFileChunkArray::new();
            if reader.get_optional_chunks(&mut optional_chunks, skip_ids)
                == sound_file_error::Type::None
            {
                let _ = writer.write_optional_chunks(&optional_chunks);
            }
        }
    }

    /// Initialize the underlying sound file IO manager.
    pub fn init_sound_file_io_manager() -> bool {
        sound_file_io_manager_init()
    }

    /// Shut down the underlying sound file IO manager.
    pub fn shutdown_sound_file_io_manager() -> bool {
        sound_file_io_manager_shutdown()
    }

    /// Return total sample count (`num_frames * num_channels`) of an encoded audio buffer.
    pub fn get_num_samples(in_audio_data: &[u8]) -> u32 {
        let manager = FSoundFileIOManager::new();
        let mut reader = manager.create_sound_data_reader();
        if reader.init_from_data(in_audio_data) != sound_file_error::Type::None {
            return 0;
        }
        let mut desc = sf::FSoundFileDescription::default();
        let mut map = Vec::new();
        reader.get_description(&mut desc, &mut map);
        reader.release();
        (desc.num_frames.max(0) * i64::from(desc.num_channels.max(0))) as u32
    }

    /// Convert supported audio bytes into canonical 16-bit WAV with Vorbis/Opus surround channel reordering.
    pub fn convert_audio_to_wav(in_audio_data: &[u8], out_wave_data: &mut Vec<u8>) -> bool {
        let convert_format = sf::FSoundFileConvertFormat::create_default();
        let manager = FSoundFileIOManager::new();
        let mut reader = manager.create_sound_data_reader();
        if reader.init_from_data(in_audio_data) != sound_file_error::Type::None {
            return false;
        }

        let mut in_desc = sf::FSoundFileDescription::default();
        let mut channel_map = Vec::new();
        reader.get_description(&mut in_desc, &mut channel_map);

        let vorbis_layout = get_vorbis_to_wav_layout(&in_desc);
        if !vorbis_layout.wav_channel_map.is_empty() {
            channel_map = vorbis_layout.wav_channel_map.to_vec();
        }

        let new_desc = sf::FSoundFileDescription {
            num_channels: in_desc.num_channels,
            num_frames: in_desc.num_frames,
            format_flags: convert_format.format,
            sample_rate: in_desc.sample_rate,
            num_sections: in_desc.num_sections,
            b_is_seekable: in_desc.b_is_seekable,
        };
        let mut writer = manager.create_sound_file_writer();
        if writer.init(&new_desc, &channel_map, convert_format.encoding_quality)
            != sound_file_error::Type::None
        {
            return false;
        }

        copy_optional_wav_chunks(
            reader.as_mut(),
            in_desc.format_flags,
            writer.as_mut(),
            new_desc.format_flags,
            &[],
        );

        let buf_samples = (1024 * new_desc.num_channels.max(1)) as usize;
        let mut process_buf = vec![0.0f32; buf_samples];
        let mut perform_norm = convert_format.b_perform_peak_normalization;
        let mut max_val = 0.0f32;
        if perform_norm {
            loop {
                let mut read = 0;
                if reader.read_samples_f32(&mut process_buf, buf_samples as i64, &mut read)
                    != sound_file_error::Type::None
                {
                    return false;
                }
                if read == 0 {
                    break;
                }
                for &s in &process_buf[..read as usize] {
                    if s > max_val.abs() {
                        max_val = s;
                    }
                }
            }
            if max_val == 0.0 {
                perform_norm = false;
            }
            let mut seek_out = 0;
            let _ = reader.seek_frames(0, sound_file_seek_mode::Type::FromStart, &mut seek_out);
        }

        let mut total_read: i64 = 0;
        loop {
            let mut read = 0;
            if reader.read_samples_f32(&mut process_buf, buf_samples as i64, &mut read)
                != sound_file_error::Type::None
            {
                return false;
            }
            let slice = &mut process_buf[..read as usize];
            reorder_channels(slice, vorbis_layout.source_channel_for_wav_channel);
            if perform_norm {
                for s in slice.iter_mut() {
                    *s = (*s / max_val).clamp(-1.0, 1.0);
                }
            } else {
                for s in slice.iter_mut() {
                    *s = s.clamp(-1.0, 1.0);
                }
            }
            if read > 0 {
                let mut written = 0;
                if writer.write_samples_f32(slice, read, &mut written)
                    != sound_file_error::Type::None
                {
                    return false;
                }
            }
            total_read += read;
            if total_read > i64::from(i32::MAX) {
                return false;
            }
            if (read as usize) < buf_samples {
                break;
            }
        }

        reader.release();
        writer.release();
        let mut data = None;
        writer.get_data(&mut data);
        if let Some(bytes) = data {
            *out_wave_data = bytes;
            true
        } else {
            false
        }
    }

    /// Author RIFF `cue `, `LIST`/`adtl`/`labl`, and `smpl` chunks onto WAV audio bytes.
    pub fn create_cue_and_sample_chunks(
        in_audio_data: &[u8],
        out_wave_data: &mut Vec<u8>,
        in_wave_cues: &[FWaveCue],
        in_sample_loops: &[FWaveSampleLoop],
    ) -> bool {
        let convert_format = sf::FSoundFileConvertFormat::create_default();
        let manager = FSoundFileIOManager::new();
        let mut reader = manager.create_sound_data_reader();
        if reader.init_from_data(in_audio_data) != sound_file_error::Type::None {
            return false;
        }
        let mut in_desc = sf::FSoundFileDescription::default();
        let mut channel_map = Vec::new();
        reader.get_description(&mut in_desc, &mut channel_map);

        let new_desc = sf::FSoundFileDescription {
            num_channels: in_desc.num_channels,
            num_frames: in_desc.num_frames,
            format_flags: convert_format.format,
            sample_rate: in_desc.sample_rate,
            num_sections: in_desc.num_sections,
            b_is_seekable: in_desc.b_is_seekable,
        };
        let mut writer = manager.create_sound_file_writer();
        if writer.init(&new_desc, &channel_map, convert_format.encoding_quality)
            != sound_file_error::Type::None
        {
            return false;
        }

        let mut skip_ids: SmallVec<[u32; 4]> = SmallVec::new();
        if !in_wave_cues.is_empty() {
            skip_ids.push(chunk_id_u32(b"cue "));
            skip_ids.push(chunk_id_u32(b"LIST"));
            skip_ids.push(chunk_id_u32(b"labl"));
        }
        if !in_sample_loops.is_empty() {
            skip_ids.push(chunk_id_u32(b"smpl"));
        }
        copy_optional_wav_chunks(
            reader.as_mut(),
            in_desc.format_flags,
            writer.as_mut(),
            new_desc.format_flags,
            &skip_ids,
        );

        if !in_wave_cues.is_empty() {
            let mut cues = sf::FSoundFileCues::default();
            let count = in_wave_cues.len().min(100);
            cues.cue_count = count as u32;
            for (i, wc) in in_wave_cues.iter().take(count).enumerate() {
                let mut cp = sf::FSoundFileCuePoint {
                    cue_id: wc.cue_point_id as i32,
                    position: wc.position,
                    chunk_id: chunk_id_u32(b"data") as i32,
                    chunk_start: 0,
                    block_start: 0,
                    sample_offset: wc.position,
                    name: [0; 256],
                };
                let bytes = wc.label.as_bytes();
                let copy_len = bytes.len().min(255);
                cp.name[..copy_len].copy_from_slice(&bytes[..copy_len]);
                cues.cue_points[i] = cp;
            }
            if writer.write_cue_command_data(&mut cues) != sound_file_error::Type::None {
                return false;
            }

            let mut list_chunk = build_list_adtl_chunk(in_wave_cues);
            if writer.write_byte_array_chunk(&mut list_chunk) != sound_file_error::Type::None {
                return false;
            }
        }

        if !in_sample_loops.is_empty() {
            if new_desc.sample_rate <= 0 {
                return false;
            }
            let mut smpl_chunk = build_smpl_chunk(new_desc.sample_rate, in_sample_loops);
            if writer.write_byte_array_chunk(&mut smpl_chunk) != sound_file_error::Type::None {
                return false;
            }
        }

        let buf_samples = (1024 * new_desc.num_channels.max(1)) as usize;
        let mut process_buf = vec![0.0f32; buf_samples];
        loop {
            let mut read = 0;
            if reader.read_samples_f32(&mut process_buf, buf_samples as i64, &mut read)
                != sound_file_error::Type::None
            {
                return false;
            }
            for s in &mut process_buf[..read as usize] {
                *s = s.clamp(-1.0, 1.0);
            }
            if read > 0 {
                let mut written = 0;
                if writer.write_samples_f32(&process_buf[..read as usize], read, &mut written)
                    != sound_file_error::Type::None
                {
                    return false;
                }
            }
            if (read as usize) < buf_samples {
                break;
            }
        }

        reader.release();
        writer.release();
        let mut data = None;
        writer.get_data(&mut data);
        if let Some(bytes) = data {
            *out_wave_data = bytes;
            true
        } else {
            false
        }
    }

    fn build_list_adtl_chunk(cues: &[FWaveCue]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"adtl");
        for cue in cues {
            let mut label_bytes: Vec<u8> = if cue.label.is_empty() {
                vec![0, 0]
            } else {
                let mut v = cue.label.as_bytes().to_vec();
                v.push(0);
                v
            };
            let chunk_data_size = 4 + label_bytes.len() as u32;
            body.extend_from_slice(b"labl");
            body.extend_from_slice(&chunk_data_size.to_le_bytes());
            body.extend_from_slice(&cue.cue_point_id.to_le_bytes());
            body.append(&mut label_bytes);
            if (chunk_data_size & 1) != 0 {
                body.push(0);
            }
        }
        let mut out = Vec::with_capacity(8 + body.len());
        out.extend_from_slice(b"LIST");
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn build_smpl_chunk(sample_rate: i32, loops: &[FWaveSampleLoop]) -> Vec<u8> {
        let sample_period = (1_000_000_000 / sample_rate) as u32;
        let payload_size = 36 + 24 * loops.len() as u32;
        let mut out = Vec::with_capacity(8 + payload_size as usize);
        out.extend_from_slice(b"smpl");
        out.extend_from_slice(&payload_size.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // manufacturer
        out.extend_from_slice(&0u32.to_le_bytes()); // product
        out.extend_from_slice(&sample_period.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // midi unity note
        out.extend_from_slice(&0u32.to_le_bytes()); // midi pitch fraction
        out.extend_from_slice(&0u32.to_le_bytes()); // smpte format
        out.extend_from_slice(&0u32.to_le_bytes()); // smpte offset
        out.extend_from_slice(&(loops.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // sampler data
        for lp in loops {
            out.extend_from_slice(&lp.loop_id.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // loop type
            out.extend_from_slice(&lp.start_frame.to_le_bytes());
            out.extend_from_slice(&lp.end_frame.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // fraction
            out.extend_from_slice(&0u32.to_le_bytes()); // play count
        }
        out
    }
}
