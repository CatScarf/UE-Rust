use crate::sound_file as sf;
use crate::sound_file_io_enums::{
    sound_file_channel_map, sound_file_error, sound_file_format, sound_file_seek_mode,
};
use std::fs;
use std::sync::Arc;

const TAG_MAGIC: &[u8; 4] = b"UESF";

/// Default speaker layouts matching `GetDefaultMappingsForChannelNumber` in UE 6.
pub fn get_default_mappings_for_channel_number(
    num_channels: i32,
    channel_map: &mut [sound_file_channel_map::Type],
) {
    use sound_file_channel_map::Type as Ch;
    let defaults: &[Ch] = match num_channels {
        1 => &[Ch::Mono],
        2 => &[Ch::Left, Ch::Right],
        3 => &[Ch::Left, Ch::Right, Ch::Lfe],
        4 => &[Ch::Left, Ch::Right, Ch::BackLeft, Ch::BackRight],
        5 => &[Ch::Left, Ch::Right, Ch::Center, Ch::SideLeft, Ch::SideRight],
        6 => &[
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::Lfe,
            Ch::SideLeft,
            Ch::SideRight,
        ],
        7 => &[
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::Lfe,
            Ch::SideLeft,
            Ch::SideRight,
            Ch::BackCenter,
        ],
        8 => &[
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::Lfe,
            Ch::BackLeft,
            Ch::BackRight,
            Ch::SideLeft,
            Ch::SideRight,
        ],
        _ => &[],
    };
    for (dst, src) in channel_map.iter_mut().zip(defaults.iter()) {
        *dst = *src;
    }
}

/// Validate AIFF `CHAN` ordering relative to `COMM` matching UE 6 `CanQueryChannelMap`.
pub fn can_query_channel_map(
    description: &sf::FSoundFileDescription,
    file_size: i64,
    mut read_bytes: impl FnMut(i64, usize, &mut [u8]) -> bool,
) -> bool {
    if (description.format_flags & sound_file_format::MAJOR_FORMAT_MASK) != sound_file_format::AIFF
    {
        return true;
    }
    const FIRST_CHUNK_OFFSET: i64 = 12;
    let mut num_channels_read_so_far: i32 = 0;
    let mut offset = FIRST_CHUNK_OFFSET;
    while offset + 8 <= file_size {
        let mut header = [0u8; 10];
        if !read_bytes(offset, 8, &mut header[..8]) {
            return false;
        }
        let chunk_size = u32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        let is_format = &header[0..4] == b"COMM";
        let is_layout = &header[0..4] == b"CHAN";
        if is_format || is_layout {
            let field_offset: i64 = if is_format { 0 } else { 2 };
            if chunk_size < 4 || !read_bytes(offset + 8 + field_offset, 2, &mut header[8..10]) {
                return false;
            }
            let num_channels = i32::from(u16::from_be_bytes([header[8], header[9]]));
            if is_format {
                num_channels_read_so_far = num_channels;
            } else if num_channels_read_so_far.min(num_channels) < description.num_channels {
                return false;
            }
        }
        offset += 8 + i64::from(chunk_size) + i64::from(chunk_size & 1);
    }
    file_size >= FIRST_CHUNK_OFFSET
}

/// Map Core Audio layout tag constants to UE speaker layouts (libsndfile table parity).
fn decode_core_audio_layout_tag(layout_tag: u32) -> Option<Vec<sound_file_channel_map::Type>> {
    use sound_file_channel_map::Type as Ch;
    match layout_tag {
        0x0064_0001 => Some(vec![Ch::Mono]),
        0x0065_0002 => Some(vec![Ch::Left, Ch::Right]),
        0x006C_0004 => Some(vec![Ch::Left, Ch::Right, Ch::BackLeft, Ch::BackRight]),
        0x0074_0004 => Some(vec![Ch::Center, Ch::Left, Ch::Right, Ch::BackCenter]),
        0x0075_0005 => Some(vec![
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::BackLeft,
            Ch::BackRight,
        ]),
        0x0079_0006 => Some(vec![
            Ch::Left,
            Ch::Right,
            Ch::Center,
            Ch::Lfe,
            Ch::BackLeft,
            Ch::BackRight,
        ]),
        _ => None,
    }
}

/// Decode 80-bit IEEE 754 extended big-endian float used by AIFF `COMM` sample rates.
fn decode_aiff_extended_80(bytes: &[u8]) -> i32 {
    if bytes.len() < 10 {
        return 0;
    }
    let exp_raw = u16::from_be_bytes([bytes[0], bytes[1]]);
    let sign = if (exp_raw & 0x8000) != 0 { -1.0 } else { 1.0 };
    let exp = i32::from(exp_raw & 0x7FFF);
    let mantissa = u64::from_be_bytes([
        bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7], bytes[8], bytes[9],
    ]);
    if exp == 0 && mantissa == 0 {
        return 0;
    }
    let value = sign * (mantissa as f64) * 2.0f64.powi(exp - 16383 - 63);
    value.round() as i32
}

struct ParsedSoundFile {
    description: sf::FSoundFileDescription,
    channel_map: Vec<sound_file_channel_map::Type>,
    samples: Vec<f32>,
    optional_chunks: sf::FSoundFileChunkArray,
}

fn parse_wav(data: &[u8]) -> Result<ParsedSoundFile, sound_file_error::Type> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err(sound_file_error::Type::InvalidData);
    }
    let mut offset = 12usize;
    let mut audio_format: u16 = 0;
    let mut num_channels: i32 = 0;
    let mut sample_rate: i32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut pcm_bytes: Option<&[u8]> = None;
    let mut optional_chunks: sf::FSoundFileChunkArray = Vec::new();

    while offset + 8 <= data.len() {
        let id = &data[offset..offset + 4];
        let size = u32::from_le_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(size).min(data.len());
        let payload = &data[payload_start..payload_end];

        if id == b"fmt " && payload.len() >= 16 {
            audio_format = u16::from_le_bytes([payload[0], payload[1]]);
            num_channels = i32::from(u16::from_le_bytes([payload[2], payload[3]]));
            sample_rate = i32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
            bits_per_sample = u16::from_le_bytes([payload[14], payload[15]]);
        } else if id == b"data" {
            pcm_bytes = Some(payload);
        } else {
            let mut wrapper = sf::FSoundFileChunkInfoWrapper::default();
            wrapper.get_ptr_mut().chunk_id[..4].copy_from_slice(id);
            wrapper.get_ptr_mut().chunk_id_size = 4;
            wrapper.get_ptr_mut().data_length = payload.len() as u32;
            wrapper.get_chunk_data_mut().extend_from_slice(payload);
            optional_chunks.push(wrapper);
        }
        offset = payload_start.saturating_add(size).saturating_add(size & 1);
    }

    let raw = pcm_bytes.ok_or(sound_file_error::Type::InvalidData)?;
    if num_channels <= 0 || sample_rate <= 0 {
        return Err(sound_file_error::Type::InvalidData);
    }
    let (minor, samples) = decode_wav_samples(audio_format, bits_per_sample, raw)?;
    let num_frames = samples.len() as i64 / i64::from(num_channels);
    let mut channel_map = vec![sound_file_channel_map::Type::Invalid; num_channels as usize];
    get_default_mappings_for_channel_number(num_channels, &mut channel_map);
    Ok(ParsedSoundFile {
        description: sf::FSoundFileDescription {
            num_frames,
            sample_rate,
            num_channels,
            format_flags: sound_file_format::WAV | minor,
            num_sections: 1,
            b_is_seekable: 1,
        },
        channel_map,
        samples,
        optional_chunks,
    })
}

fn decode_wav_samples(
    audio_format: u16,
    bits_per_sample: u16,
    raw: &[u8],
) -> Result<(i32, Vec<f32>), sound_file_error::Type> {
    match (audio_format, bits_per_sample) {
        (1, 8) => Ok((
            sound_file_format::PCM_UNSIGNED_8,
            raw.iter()
                .map(|&b| (f32::from(b) - 128.0) / 128.0)
                .collect(),
        )),
        (1, 16) => Ok((
            sound_file_format::PCM_SIGNED_16,
            raw.as_chunks::<2>()
                .0
                .iter()
                .map(|c| f32::from(i16::from_le_bytes(*c)) / 32768.0)
                .collect(),
        )),
        (1, 24) => Ok((
            sound_file_format::PCM_SIGNED_24,
            raw.as_chunks::<3>()
                .0
                .iter()
                .map(|c| {
                    let sign = if (c[2] & 0x80) != 0 { 0xFF } else { 0x00 };
                    let v = i32::from_le_bytes([c[0], c[1], c[2], sign]);
                    (v as f32) / 8_388_608.0
                })
                .collect(),
        )),
        (1, 32) => Ok((
            sound_file_format::PCM_SIGNED_32,
            raw.as_chunks::<4>()
                .0
                .iter()
                .map(|c| (i32::from_le_bytes(*c) as f64 / 2_147_483_648.0) as f32)
                .collect(),
        )),
        (3, 32) => Ok((
            sound_file_format::PCM_FLOAT,
            raw.as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c))
                .collect(),
        )),
        (3, 64) => Ok((
            sound_file_format::PCM_DOUBLE,
            raw.as_chunks::<8>()
                .0
                .iter()
                .map(|c| f64::from_le_bytes(*c) as f32)
                .collect(),
        )),
        _ => Err(sound_file_error::Type::InvalidInputFormat),
    }
}

fn parse_aiff(data: &[u8]) -> Result<ParsedSoundFile, sound_file_error::Type> {
    if data.len() < 12 || &data[0..4] != b"FORM" || &data[8..12] != b"AIFF" {
        return Err(sound_file_error::Type::InvalidData);
    }
    let mut offset = 12usize;
    let mut num_channels: i32 = 0;
    let mut num_frames: i64 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut sample_rate: i32 = 0;
    let mut last_chan_tag: Option<u32> = None;
    let mut ssnd_pcm: Option<&[u8]> = None;

    while offset + 8 <= data.len() {
        let id = &data[offset..offset + 4];
        let size = u32::from_be_bytes([
            data[offset + 4],
            data[offset + 5],
            data[offset + 6],
            data[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start.saturating_add(size).min(data.len());
        let payload = &data[payload_start..payload_end];

        if id == b"COMM" && payload.len() >= 18 {
            num_channels = i32::from(u16::from_be_bytes([payload[0], payload[1]]));
            num_frames = i64::from(u32::from_be_bytes([
                payload[2], payload[3], payload[4], payload[5],
            ]));
            bits_per_sample = u16::from_be_bytes([payload[6], payload[7]]);
            sample_rate = decode_aiff_extended_80(&payload[8..18]);
        } else if id == b"CHAN" && payload.len() >= 4 {
            last_chan_tag = Some(u32::from_be_bytes([
                payload[0], payload[1], payload[2], payload[3],
            ]));
        } else if id == b"SSND" && payload.len() >= 8 {
            let ssnd_off =
                u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
            let start = (8 + ssnd_off).min(payload.len());
            ssnd_pcm = Some(&payload[start..]);
        }
        offset = payload_start.saturating_add(size).saturating_add(size & 1);
    }

    if num_channels <= 0 || sample_rate <= 0 {
        return Err(sound_file_error::Type::InvalidData);
    }
    let samples = match (bits_per_sample, ssnd_pcm) {
        (16, Some(raw)) => raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| f32::from(i16::from_be_bytes(*c)) / 32768.0)
            .collect(),
        _ => vec![0.0; (num_frames.max(0) as usize) * (num_channels as usize)],
    };
    let description = sf::FSoundFileDescription {
        num_frames,
        sample_rate,
        num_channels,
        format_flags: sound_file_format::AIFF | sound_file_format::PCM_SIGNED_16,
        num_sections: 1,
        b_is_seekable: 1,
    };

    let mut channel_map = vec![sound_file_channel_map::Type::Invalid; num_channels as usize];
    let can_query = can_query_channel_map(&description, data.len() as i64, |off, len, out| {
        let start = off as usize;
        if off < 0 || start.saturating_add(len) > data.len() {
            return false;
        }
        out[..len].copy_from_slice(&data[start..start + len]);
        true
    });
    let mut parsed_layout = false;
    if can_query
        && let Some(tag) = last_chan_tag
        && let Some(layout) = decode_core_audio_layout_tag(tag)
        && layout.len() == num_channels as usize
    {
        channel_map = layout;
        parsed_layout = true;
    }
    if !parsed_layout || channel_map.contains(&sound_file_channel_map::Type::Invalid) {
        get_default_mappings_for_channel_number(num_channels, &mut channel_map);
    }
    Ok(ParsedSoundFile {
        description,
        channel_map,
        samples,
        optional_chunks: Vec::new(),
    })
}

fn parse_tagged_stream(data: &[u8]) -> Result<ParsedSoundFile, sound_file_error::Type> {
    if data.len() < 28 || &data[0..4] != TAG_MAGIC {
        return Err(sound_file_error::Type::InvalidData);
    }
    let format_flags = i32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let sample_rate = i32::from_le_bytes([data[8], data[9], data[10], data[11]]);
    let num_channels = i32::from_le_bytes([data[12], data[13], data[14], data[15]]);
    let num_frames = i64::from_le_bytes([
        data[16], data[17], data[18], data[19], data[20], data[21], data[22], data[23],
    ]);
    let map_len = u32::from_le_bytes([data[24], data[25], data[26], data[27]]) as usize;
    let map_end = 28usize.saturating_add(map_len * 4);
    if num_channels <= 0 || map_end > data.len() {
        return Err(sound_file_error::Type::InvalidData);
    }
    let mut channel_map = vec![sound_file_channel_map::Type::Invalid; num_channels as usize];
    get_default_mappings_for_channel_number(num_channels, &mut channel_map);
    let samples: Vec<f32> = data[map_end..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    Ok(ParsedSoundFile {
        description: sf::FSoundFileDescription {
            num_frames,
            sample_rate,
            num_channels,
            format_flags,
            num_sections: 1,
            b_is_seekable: 1,
        },
        channel_map,
        samples,
        optional_chunks: Vec::new(),
    })
}

fn parse_sound_bytes(data: &[u8]) -> Result<ParsedSoundFile, sound_file_error::Type> {
    if data.len() < 12 {
        return Err(sound_file_error::Type::InvalidData);
    }
    if &data[0..4] == b"RIFF" && &data[8..12] == b"WAVE" {
        parse_wav(data)
    } else if &data[0..4] == b"FORM" && &data[8..12] == b"AIFF" {
        parse_aiff(data)
    } else if &data[0..4] == TAG_MAGIC {
        parse_tagged_stream(data)
    } else {
        Err(sound_file_error::Type::InvalidInputFormat)
    }
}

/// Pure-Rust `ISoundFileReader` implementation for file and in-memory audio buffers.
#[derive(Default)]
pub struct FSoundFileReaderImpl {
    parsed: Option<ParsedSoundFile>,
    frame_cursor: usize,
}

impl FSoundFileReaderImpl {
    /// Construct an uninitialized sound file reader.
    pub fn new() -> Self {
        Self::default()
    }
}

impl sf::ISoundFileReader for FSoundFileReaderImpl {
    fn init(
        &mut self,
        in_sound_file: Option<Arc<dyn sf::ISoundFile>>,
        _b_is_streamed: bool,
    ) -> sound_file_error::Type {
        let Some(handle) = in_sound_file else {
            return sound_file_error::Type::InvalidSoundFile;
        };
        let mut bulk = None;
        if handle.get_bulk_data(&mut bulk) == sound_file_error::Type::None
            && let Some(bytes) = bulk
        {
            return self.init_from_data(&bytes);
        }
        let mut path = String::new();
        if handle.get_path(&mut path) != sound_file_error::Type::None || path.is_empty() {
            return sound_file_error::Type::FileDoesntExist;
        }
        match fs::read(&path) {
            Ok(bytes) => self.init_from_data(&bytes),
            Err(_) => sound_file_error::Type::FailedToOpen,
        }
    }

    fn init_from_data(&mut self, in_data: &[u8]) -> sound_file_error::Type {
        match parse_sound_bytes(in_data) {
            Ok(parsed) => {
                self.parsed = Some(parsed);
                self.frame_cursor = 0;
                sound_file_error::Type::None
            }
            Err(err) => err,
        }
    }

    fn release(&mut self) -> sound_file_error::Type {
        self.parsed = None;
        self.frame_cursor = 0;
        sound_file_error::Type::None
    }

    fn seek_frames(
        &mut self,
        offset: sf::SoundFileCount,
        seek_mode: sound_file_seek_mode::Type,
        out_offset: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        let total = parsed.description.num_frames;
        let base = match seek_mode {
            sound_file_seek_mode::Type::FromStart => 0,
            sound_file_seek_mode::Type::FromCurrent => self.frame_cursor as i64,
            sound_file_seek_mode::Type::FromEnd => total,
        };
        let target = base + offset;
        if target < 0 || target > total {
            return sound_file_error::Type::FailedToSeek;
        }
        self.frame_cursor = target as usize;
        *out_offset = target;
        sound_file_error::Type::None
    }

    fn read_frames_f32(
        &mut self,
        data: &mut [f32],
        num_frames: sf::SoundFileCount,
        out_num_frames_read: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        let ch = parsed.description.num_channels.max(1) as usize;
        let total_frames = parsed.samples.len() / ch;
        let avail = total_frames.saturating_sub(self.frame_cursor);
        let to_read = (num_frames.max(0) as usize).min(avail).min(data.len() / ch);
        let start = self.frame_cursor * ch;
        let count = to_read * ch;
        data[..count].copy_from_slice(&parsed.samples[start..start + count]);
        self.frame_cursor += to_read;
        *out_num_frames_read = to_read as sf::SoundFileCount;
        sound_file_error::Type::None
    }

    fn read_frames_f64(
        &mut self,
        data: &mut [f64],
        num_frames: sf::SoundFileCount,
        out_num_frames_read: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        let ch = parsed.description.num_channels.max(1) as usize;
        let total_frames = parsed.samples.len() / ch;
        let avail = total_frames.saturating_sub(self.frame_cursor);
        let to_read = (num_frames.max(0) as usize).min(avail).min(data.len() / ch);
        let start = self.frame_cursor * ch;
        for (dst, &src) in data[..to_read * ch]
            .iter_mut()
            .zip(&parsed.samples[start..start + to_read * ch])
        {
            *dst = f64::from(src);
        }
        self.frame_cursor += to_read;
        *out_num_frames_read = to_read as sf::SoundFileCount;
        sound_file_error::Type::None
    }

    fn read_samples_f32(
        &mut self,
        data: &mut [f32],
        num_samples: sf::SoundFileCount,
        out_num_samples_read: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        let ch = parsed.description.num_channels.max(1) as usize;
        let frames_req = num_samples.max(0) / ch as i64;
        let mut frames_read = 0;
        let err = self.read_frames_f32(data, frames_req, &mut frames_read);
        *out_num_samples_read = frames_read * ch as i64;
        err
    }

    fn read_samples_f64(
        &mut self,
        data: &mut [f64],
        num_samples: sf::SoundFileCount,
        out_num_samples_read: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        let ch = parsed.description.num_channels.max(1) as usize;
        let frames_req = num_samples.max(0) / ch as i64;
        let mut frames_read = 0;
        let err = self.read_frames_f64(data, frames_req, &mut frames_read);
        *out_num_samples_read = frames_read * ch as i64;
        err
    }

    fn get_description(
        &mut self,
        output_description: &mut sf::FSoundFileDescription,
        out_channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        *output_description = parsed.description.clone();
        *out_channel_map = parsed.channel_map.clone();
        sound_file_error::Type::None
    }

    fn get_optional_chunks(
        &mut self,
        out_chunk_info_array: &mut sf::FSoundFileChunkArray,
        chunk_ids_to_skip: &[u32],
    ) -> sound_file_error::Type {
        let Some(parsed) = &self.parsed else {
            return sound_file_error::Type::InvalidState;
        };
        out_chunk_info_array.clear();
        for chunk in &parsed.optional_chunks {
            let cid = u32::from_le_bytes([
                chunk.get_ptr().chunk_id[0],
                chunk.get_ptr().chunk_id[1],
                chunk.get_ptr().chunk_id[2],
                chunk.get_ptr().chunk_id[3],
            ]);
            if !chunk_ids_to_skip.contains(&cid) {
                out_chunk_info_array.push(chunk.clone());
            }
        }
        sound_file_error::Type::None
    }
}

/// Pure-Rust `ISoundFileWriter` encoding WAV PCM16/Float and lossless tagged surround streams.
#[derive(Default)]
pub struct FSoundFileWriterImpl {
    b_initialized: bool,
    description: sf::FSoundFileDescription,
    channel_map: Vec<sound_file_channel_map::Type>,
    samples: Vec<f32>,
    extra_chunks: Vec<([u8; 4], Vec<u8>)>,
    raw_chunks: Vec<Vec<u8>>,
    encoded_bytes: Option<Vec<u8>>,
}

impl FSoundFileWriterImpl {
    /// Construct an uninitialized sound file writer.
    pub fn new() -> Self {
        Self::default()
    }

    fn finalize_bytes(&mut self) {
        let major = self.description.format_flags & sound_file_format::MAJOR_FORMAT_MASK;
        let minor = self.description.format_flags & sound_file_format::MINOR_FORMAT_MASK;
        if major == sound_file_format::WAV {
            self.encoded_bytes = Some(self.build_wav_bytes(minor));
        } else {
            self.encoded_bytes = Some(self.build_tagged_bytes());
        }
    }

    fn build_wav_bytes(&self, minor: i32) -> Vec<u8> {
        let ch = self.description.num_channels.max(1) as u16;
        let sr = self.description.sample_rate.max(1) as u32;
        let (fmt_tag, bits): (u16, u16) = if minor == sound_file_format::PCM_FLOAT {
            (3, 32)
        } else {
            (1, 16)
        };
        let block_align = ch * (bits / 8);
        let byte_rate = sr * u32::from(block_align);

        let mut body = Vec::new();
        body.extend_from_slice(b"WAVE");
        body.extend_from_slice(b"fmt ");
        body.extend_from_slice(&16u32.to_le_bytes());
        body.extend_from_slice(&fmt_tag.to_le_bytes());
        body.extend_from_slice(&ch.to_le_bytes());
        body.extend_from_slice(&sr.to_le_bytes());
        body.extend_from_slice(&byte_rate.to_le_bytes());
        body.extend_from_slice(&block_align.to_le_bytes());
        body.extend_from_slice(&bits.to_le_bytes());

        for (id, payload) in &self.extra_chunks {
            body.extend_from_slice(id);
            body.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            body.extend_from_slice(payload);
            if (payload.len() & 1) != 0 {
                body.push(0);
            }
        }
        for raw_chunk in &self.raw_chunks {
            body.extend_from_slice(raw_chunk);
            if (raw_chunk.len() & 1) != 0 {
                body.push(0);
            }
        }

        let data_bytes = self.samples.len() * usize::from(bits / 8);
        body.extend_from_slice(b"data");
        body.extend_from_slice(&(data_bytes as u32).to_le_bytes());
        if fmt_tag == 3 {
            for &s in &self.samples {
                body.extend_from_slice(&s.to_le_bytes());
            }
        } else {
            for &s in &self.samples {
                let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                body.extend_from_slice(&q.to_le_bytes());
            }
        }

        let mut out = Vec::with_capacity(8 + body.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn build_tagged_bytes(&self) -> Vec<u8> {
        let ch = self.description.num_channels.max(1);
        let frames = (self.samples.len() / ch as usize) as i64;
        let mut out = Vec::with_capacity(28 + self.channel_map.len() * 4 + self.samples.len() * 4);
        out.extend_from_slice(TAG_MAGIC);
        out.extend_from_slice(&self.description.format_flags.to_le_bytes());
        out.extend_from_slice(&self.description.sample_rate.to_le_bytes());
        out.extend_from_slice(&ch.to_le_bytes());
        out.extend_from_slice(&frames.to_le_bytes());
        out.extend_from_slice(&(self.channel_map.len() as u32).to_le_bytes());
        for &ch_entry in &self.channel_map {
            out.extend_from_slice(&(ch_entry as u32).to_le_bytes());
        }
        for &s in &self.samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }
}

impl sf::ISoundFileWriter for FSoundFileWriterImpl {
    fn init(
        &mut self,
        file_description: &sf::FSoundFileDescription,
        channel_map: &[sound_file_channel_map::Type],
        encoding_quality: f64,
    ) -> sound_file_error::Type {
        if !(0.0..=1.0).contains(&encoding_quality) {
            return sound_file_error::Type::BadEncodingQuality;
        }
        if file_description.num_channels <= 0 || file_description.sample_rate <= 0 {
            return sound_file_error::Type::InvalidInputFormat;
        }
        self.description = file_description.clone();
        self.channel_map = channel_map.to_vec();
        self.samples.clear();
        self.extra_chunks.clear();
        self.raw_chunks.clear();
        self.encoded_bytes = None;
        self.b_initialized = true;
        sound_file_error::Type::None
    }

    fn release(&mut self) -> sound_file_error::Type {
        if self.b_initialized {
            self.finalize_bytes();
            self.b_initialized = false;
        }
        sound_file_error::Type::None
    }

    fn seek_frames(
        &mut self,
        _offset: sf::SoundFileCount,
        _seek_mode: sound_file_seek_mode::Type,
        out_offset: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        let ch = self.description.num_channels.max(1) as i64;
        *out_offset = self.samples.len() as i64 / ch;
        sound_file_error::Type::None
    }

    fn write_frames_f32(
        &mut self,
        data: &[f32],
        num_frames: sf::SoundFileCount,
        out_num_frames_written: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        if !self.b_initialized {
            return sound_file_error::Type::InvalidState;
        }
        let ch = self.description.num_channels.max(1) as usize;
        let frames = (num_frames.max(0) as usize).min(data.len() / ch);
        self.samples.extend_from_slice(&data[..frames * ch]);
        *out_num_frames_written = frames as sf::SoundFileCount;
        sound_file_error::Type::None
    }

    fn write_frames_f64(
        &mut self,
        data: &[f64],
        num_frames: sf::SoundFileCount,
        out_num_frames_written: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        if !self.b_initialized {
            return sound_file_error::Type::InvalidState;
        }
        let ch = self.description.num_channels.max(1) as usize;
        let frames = (num_frames.max(0) as usize).min(data.len() / ch);
        self.samples
            .extend(data[..frames * ch].iter().map(|&s| s as f32));
        *out_num_frames_written = frames as sf::SoundFileCount;
        sound_file_error::Type::None
    }

    fn write_samples_f32(
        &mut self,
        data: &[f32],
        num_samples: sf::SoundFileCount,
        out_num_samples_written: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        if !self.b_initialized {
            return sound_file_error::Type::InvalidState;
        }
        let count = (num_samples.max(0) as usize).min(data.len());
        self.samples.extend_from_slice(&data[..count]);
        *out_num_samples_written = count as sf::SoundFileCount;
        sound_file_error::Type::None
    }

    fn write_samples_f64(
        &mut self,
        data: &[f64],
        num_samples: sf::SoundFileCount,
        out_num_samples_written: &mut sf::SoundFileCount,
    ) -> sound_file_error::Type {
        if !self.b_initialized {
            return sound_file_error::Type::InvalidState;
        }
        let count = (num_samples.max(0) as usize).min(data.len());
        self.samples.extend(data[..count].iter().map(|&s| s as f32));
        *out_num_samples_written = count as sf::SoundFileCount;
        sound_file_error::Type::None
    }

    fn get_data(&mut self, out_data: &mut Option<Vec<u8>>) -> sound_file_error::Type {
        if self.encoded_bytes.is_none() {
            self.finalize_bytes();
        }
        *out_data = self.encoded_bytes.clone();
        sound_file_error::Type::None
    }

    fn write_optional_chunks(
        &mut self,
        chunk_info_array: &sf::FSoundFileChunkArray,
    ) -> sound_file_error::Type {
        for chunk in chunk_info_array {
            let mut id = [0u8; 4];
            id.copy_from_slice(&chunk.get_ptr().chunk_id[..4]);
            self.extra_chunks
                .push((id, chunk.get_chunk_data().to_vec()));
        }
        sound_file_error::Type::None
    }

    fn write_byte_array_chunk(
        &mut self,
        in_sound_file_chunk: &mut Vec<u8>,
    ) -> sound_file_error::Type {
        if in_sound_file_chunk.len() < 8 {
            return sound_file_error::Type::InvalidChunk;
        }
        self.raw_chunks.push(in_sound_file_chunk.clone());
        sound_file_error::Type::None
    }

    fn write_cue_command_data(
        &mut self,
        in_sound_file_data: &mut sf::FSoundFileCues,
    ) -> sound_file_error::Type {
        let count = (in_sound_file_data.cue_count as usize).min(100);
        let mut payload = Vec::with_capacity(4 + count * 24);
        payload.extend_from_slice(&(count as u32).to_le_bytes());
        for cue in in_sound_file_data.cue_points.iter().take(count) {
            payload.extend_from_slice(&(cue.cue_id as u32).to_le_bytes());
            payload.extend_from_slice(&cue.position.to_le_bytes());
            payload.extend_from_slice(&(cue.chunk_id as u32).to_le_bytes());
            payload.extend_from_slice(&(cue.chunk_start as u32).to_le_bytes());
            payload.extend_from_slice(&(cue.block_start as u32).to_le_bytes());
            payload.extend_from_slice(&cue.sample_offset.to_le_bytes());
        }
        self.extra_chunks.push((*b"cue ", payload));
        sound_file_error::Type::None
    }
}

/// Pure-Rust sound file IO manager implementation matching `Audio::FSoundFileIOManagerImpl`.
#[derive(Default)]
pub struct FSoundFileIOManagerImpl;

impl FSoundFileIOManagerImpl {
    /// Construct a sound file IO manager implementation.
    pub fn new() -> Self {
        Self
    }

    /// Create a sound file reader backed by disk or handle data.
    pub fn create_sound_file_reader(&self) -> Box<dyn sf::ISoundFileReader> {
        Box::new(FSoundFileReaderImpl::new())
    }

    /// Create a sound file reader backed by in-memory bytes.
    pub fn create_sound_data_reader(&self) -> Box<dyn sf::ISoundFileReader> {
        Box::new(FSoundFileReaderImpl::new())
    }

    /// Create a sound file writer for WAV or tagged formats.
    pub fn create_sound_file_writer(&self) -> Box<dyn sf::ISoundFileWriter> {
        Box::new(FSoundFileWriterImpl::new())
    }

    /// Read format description and channel map from a file path on disk.
    pub fn get_sound_file_description(
        &self,
        file_path: &str,
        output_description: &mut sf::FSoundFileDescription,
        out_channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> bool {
        self.get_sound_file_info_from_path(file_path, output_description, out_channel_map)
            == sound_file_error::Type::None
    }

    /// Map major format flags to canonical lowercase file extension.
    pub fn get_file_extension_for_format_flags(
        &self,
        format_flags: i32,
        out_extension: &mut String,
    ) -> bool {
        let ext = match format_flags & sound_file_format::MAJOR_FORMAT_MASK {
            sound_file_format::WAV => "wav",
            sound_file_format::AIFF => "aiff",
            sound_file_format::FLAC => "flac",
            sound_file_format::OGG => "ogg",
            _ => return false,
        };
        *out_extension = ext.to_string();
        true
    }

    /// Parse sound file metadata from a path on disk.
    pub fn get_sound_file_info_from_path(
        &self,
        file_path: &str,
        description: &mut sf::FSoundFileDescription,
        channel_map: &mut Vec<sound_file_channel_map::Type>,
    ) -> sound_file_error::Type {
        let Ok(bytes) = fs::read(file_path) else {
            return sound_file_error::Type::FileDoesntExist;
        };
        let mut reader = FSoundFileReaderImpl::new();
        let err = sf::ISoundFileReader::init_from_data(&mut reader, &bytes);
        if err != sound_file_error::Type::None {
            return err;
        }
        sf::ISoundFileReader::get_description(&mut reader, description, channel_map)
    }

    /// Load sound file metadata and raw bytes from a path on disk.
    pub fn load_sound_file_from_path(
        &self,
        file_path: &str,
        description: &mut sf::FSoundFileDescription,
        channel_map: &mut Vec<sound_file_channel_map::Type>,
        bulk_data: &mut Vec<u8>,
    ) -> sound_file_error::Type {
        let Ok(bytes) = fs::read(file_path) else {
            return sound_file_error::Type::FileDoesntExist;
        };
        let mut reader = FSoundFileReaderImpl::new();
        let err = sf::ISoundFileReader::init_from_data(&mut reader, &bytes);
        if err != sound_file_error::Type::None {
            return err;
        }
        let err = sf::ISoundFileReader::get_description(&mut reader, description, channel_map);
        if err != sound_file_error::Type::None {
            return err;
        }
        *bulk_data = bytes;
        sound_file_error::Type::None
    }
}
